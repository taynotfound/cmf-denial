//! Messages1 and Modem1: the phone's SMS from ModemManager, as phonewave's dmail serves them (its DESIGN.md,
//! "D-Bus API"), for Denial's Messages app and messages-notifier. dmail drives the modem itself elsewhere; here
//! the modem is ModemManager's, so received SMS are read from its Modem.Messaging, kept in dmail's own store
//! (`sms`, `/var/lib/tetris-dmail/sms`) and only then deleted from ModemManager (and the SIM). SMS already
//! on the SIM at start are imported the same way. ModemManager joins multipart SMS; only a complete one
//! (State received) is taken. Sending stores the message as `sending`, hands it to ModemManager from a thread
//! and settles it as `sent` or `failed`. No MMS: ListParts and ListConversationParts are empty, OpenPart fails.
//!
//! Modem1 follows Modem, Modem.Modem3gpp and the SIM presence every 1.5 s: State, Technology, Signal,
//! Operator, Roaming, PinRetries, Number, Attached and RadioPowered; SimSlot is always 1, Ims off, LastReject
//! empty. Methods: UnlockPin (SIM.SendPin), SetRadioPower and RestartRadio (Modem.Enable); Restart is refused.
//! Logs carry no numbers or text.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::blocking::Connection;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::sms::{self, BlockedRow, ConversationRow, FoundRow, Incoming, MessageRow, Store};
use crate::PATH;

const MM: &str = "org.freedesktop.ModemManager1";
const MM_PATH: &str = "/org/freedesktop/ModemManager1";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const MESSAGING: &str = "org.freedesktop.ModemManager1.Modem.Messaging";
const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const MODEM3GPP: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp";
const SMS: &str = "org.freedesktop.ModemManager1.Sms";

pub type Shared = Arc<Mutex<Store>>;

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn failed(e: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

fn lock(s: &Shared) -> MutexGuard<'_, Store> {
    s.lock().unwrap_or_else(|p| p.into_inner())
}

/// ModemManager's modem (its Messaging interface only exists once the SIM is unlocked).
fn modem(mm: &Connection) -> zbus::Result<Option<String>> {
    let reply = mm.call_method(Some(MM), MM_PATH, Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &())?;
    let objects: HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> = reply.body().deserialize()?;
    Ok(objects.into_iter().find(|(_, i)| i.contains_key(MODEM)).map(|(p, _)| p.as_str().to_owned()))
}

fn get_all(mm: &Connection, path: &str, iface: &str) -> zbus::Result<HashMap<String, OwnedValue>> {
    mm.call_method(Some(MM), path, Some(PROPS), "GetAll", &(iface,))?.body().deserialize()
}

fn uint(p: &HashMap<String, OwnedValue>, k: &str) -> u32 {
    p.get(k).and_then(|v| u32::try_from(&**v).ok()).unwrap_or(0)
}

fn string(p: &HashMap<String, OwnedValue>, k: &str) -> String {
    p.get(k).and_then(|v| <&str>::try_from(&**v).ok()).unwrap_or("").to_owned()
}

fn validate(peer: &str) -> fdo::Result<()> {
    if peer.is_empty() || !peer.chars().all(|c| c.is_ascii_digit() || "+*#".contains(c)) {
        return Err(fdo::Error::InvalidArgs("a number is digits, +, * and #".into()));
    }
    Ok(())
}

/// Create, Send and delete one SMS in ModemManager.
fn transmit(mm: &Connection, peer: &str, text: &str, report: bool) -> Result<(), String> {
    let modem = modem(mm).map_err(|e| e.to_string())?.ok_or("no modem")?;
    let mut args: HashMap<&str, Value> = HashMap::new();
    args.insert("number", Value::from(peer));
    args.insert("text", Value::from(text));
    if report {
        args.insert("delivery-report-request", Value::from(true));
    }
    let reply = mm.call_method(Some(MM), modem.as_str(), Some(MESSAGING), "Create", &(args,)).map_err(|e| e.to_string())?;
    let path: OwnedObjectPath = reply.body().deserialize().map_err(|e| e.to_string())?;
    let sent = mm.call_method(Some(MM), path.as_str(), Some(SMS), "Send", &()).map(|_| ()).map_err(|e| e.to_string());
    // the store has the message; ModemManager's copy would only fill the SIM
    let _ = mm.call_method(Some(MM), modem.as_str(), Some(MESSAGING), "Delete", &(&path,));
    sent
}

pub struct Messages {
    store: Shared,
    mm: Connection,
}

impl Messages {
    pub fn new(mm: Connection, store: Shared) -> Messages {
        Messages { store, mm }
    }
}

fn io(e: std::io::Error) -> fdo::Error {
    failed(format!("store: {e}"))
}

#[zbus::interface(name = "org.dmail.Messages1")]
impl Messages {
    #[zbus(property)]
    fn delivery_reports(&self) -> bool {
        lock(&self.store).delivery_reports()
    }

    async fn set_delivery_reports(&self, enabled: bool, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        lock(&self.store).set_delivery_reports(enabled).map_err(io)?;
        self.delivery_reports_changed(&e).await?;
        Ok(())
    }

    fn list_conversations(&self) -> Vec<ConversationRow> {
        lock(&self.store).conversations(false)
    }

    fn list_archived_conversations(&self) -> Vec<ConversationRow> {
        lock(&self.store).conversations(true)
    }

    fn list_messages(&self, peer: &str, before: i64, limit: u32) -> Vec<MessageRow> {
        lock(&self.store).messages(peer, before, limit)
    }

    async fn send(&self, peer: &str, text: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<u64> {
        validate(peer)?;
        if text.is_empty() {
            return Err(fdo::Error::InvalidArgs("no text".into()));
        }
        let (id, report) = {
            let mut s = lock(&self.store);
            (s.add_outgoing(peer, text, now()).map_err(io)?, s.delivery_reports())
        };
        let (store, mm, conn) = (self.store.clone(), self.mm.clone(), e.connection().clone());
        let (peer, text) = (peer.to_owned(), text.to_owned());
        std::thread::spawn(move || {
            let result = transmit(&mm, &peer, &text, report);
            if let Err(why) = &result {
                eprintln!("tetris-dmail: sms {id} not sent: {why}");
            }
            let state = if result.is_ok() { "sent" } else { "failed" };
            if lock(&store).set_state(id, state).unwrap_or(false) {
                if let Ok(em) = SignalEmitter::new(&conn, PATH) {
                    let _ = zbus::block_on(Messages::message_changed(&em, id, state));
                }
            }
        });
        Ok(id)
    }

    async fn mark_read(&self, peer: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        let peer = lock(&self.store).mark_read(peer).map_err(io)?;
        Self::conversation_read(&e, &peer).await?;
        Ok(())
    }

    fn delete(&self, id: u64) -> fdo::Result<()> {
        lock(&self.store).delete(id).map_err(io)?;
        Ok(())
    }

    async fn delete_conversation(&self, peer: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        let gone = lock(&self.store).delete_conversation(peer).map_err(io)?;
        if let Some(peer) = gone {
            Self::conversation_deleted(&e, &peer).await?;
        }
        Ok(())
    }

    async fn set_archived(&self, peer: &str, archived: bool, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        let done = lock(&self.store).set_archived(peer, archived).map_err(io)?;
        if let Some(peer) = done {
            Self::conversation_archived(&e, &peer, archived).await?;
        }
        Ok(())
    }

    fn search(&self, text: &str, limit: u32) -> Vec<FoundRow> {
        lock(&self.store).search(text, limit)
    }

    async fn block(&self, number: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        if number.is_empty() {
            return Err(fdo::Error::InvalidArgs("no number".into()));
        }
        if lock(&self.store).block(number).map_err(io)? {
            Self::blocked_changed(&e).await?;
        }
        Ok(())
    }

    async fn unblock(&self, number: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        if lock(&self.store).unblock(number).map_err(io)? {
            Self::blocked_changed(&e).await?;
        }
        Ok(())
    }

    fn list_blocked(&self) -> Vec<String> {
        lock(&self.store).list_blocked()
    }

    fn list_blocked_messages(&self, before: i64, limit: u32) -> Vec<BlockedRow> {
        lock(&self.store).blocked_messages(before, limit)
    }

    /// No MMS here.
    fn list_parts(&self, _id: u64) -> Vec<(String, String, u64)> {
        Vec::new()
    }

    fn list_conversation_parts(&self, _peer: &str) -> Vec<(u64, u32, String, String, u64)> {
        Vec::new()
    }

    fn open_part(&self, _id: u64, _index: u32) -> fdo::Result<zbus::zvariant::OwnedFd> {
        Err(fdo::Error::NotSupported("no MMS on this phone".into()))
    }

    #[zbus(signal)]
    async fn message_received(e: &SignalEmitter<'_>, id: u64, peer: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn message_changed(e: &SignalEmitter<'_>, id: u64, state: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn conversation_read(e: &SignalEmitter<'_>, peer: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn conversation_deleted(e: &SignalEmitter<'_>, peer: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn conversation_archived(e: &SignalEmitter<'_>, peer: &str, archived: bool) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn blocked_changed(e: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// What Modem1 reports.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    state: &'static str,
    technology: &'static str,
    signal: u8,
    operator: String,
    roaming: bool,
    pin_retries: u32,
    number: String,
    attached: bool,
    radio_powered: bool,
}

impl Default for Info {
    fn default() -> Info {
        Info {
            state: "starting",
            technology: "none",
            signal: 0,
            operator: String::new(),
            roaming: false,
            pin_retries: 0,
            number: String::new(),
            attached: false,
            radio_powered: true,
        }
    }
}

/// ModemManager's MMModemState, failed reason (2: SIM missing), whether a SIM is there and the 3GPP
/// registration state (1 home, 5 roaming, 6-7 SMS only, 9-10 CSFB) as dmail names the state.
fn state_name(state: i32, reason: u32, sim: bool, registration: u32) -> &'static str {
    match state {
        -1 if reason == 2 => "no-sim",
        -1 => "failed",
        0..=1 | 5 => "starting",
        2 => "locked",
        3..=4 if !sim => "no-sim",
        3..=4 => "off",
        6..=7 if !sim => "no-sim",
        6..=7 if matches!(registration, 1 | 5 | 6 | 7 | 9 | 10) => "registered",
        6..=7 => "searching",
        8..=11 => "registered",
        _ => "failed",
    }
}

/// ModemManager's MMModemAccessTechnology bits.
fn technology(bits: u32) -> &'static str {
    match bits {
        b if b & (1 << 15) != 0 => "5g",
        b if b & (0b111 << 14) != 0 => "4g",
        b if b & 0b11_1111_1110_0000 != 0 => "3g",
        b if b & 0b1_1110 != 0 => "2g",
        _ => "none",
    }
}

/// PIN tries left: none once the SIM asks for the PUK (MMModemLock 4), else ModemManager's count for the
/// SIM PIN (lock 2); the shell reads 0 while locked as "PUK needed".
fn pin_retries(required: u32, retries: &HashMap<u32, u32>) -> u32 {
    if required == 4 {
        return 0;
    }
    retries.get(&2).copied().unwrap_or(0)
}

/// Registered, and the packet service is not reported detached (MMModem3gppPacketServiceState 1).
fn attached(registered: bool, packet_service: u32) -> bool {
    registered && packet_service != 1
}

fn read_info(mm: &Connection, modem: &str) -> zbus::Result<Info> {
    let m = get_all(mm, modem, MODEM)?;
    let g = get_all(mm, modem, MODEM3GPP).unwrap_or_default();
    let sim = m.get("Sim").and_then(|v| <ObjectPath>::try_from(&**v).ok()).is_some_and(|p| p.as_str() != "/");
    let state = m.get("State").and_then(|v| i32::try_from(&**v).ok()).unwrap_or(0);
    let registration = uint(&g, "RegistrationState");
    let (quality, _): (u32, bool) = m.get("SignalQuality").and_then(|v| <(u32, bool)>::try_from(v.try_clone().ok()?).ok()).unwrap_or((0, false));
    let name = state_name(state, uint(&m, "StateFailedReason"), sim, registration);
    let registered = name == "registered";
    let retries: HashMap<u32, u32> = m.get("UnlockRetries").and_then(|v| HashMap::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    let number: Vec<String> = m.get("OwnNumbers").and_then(|v| Vec::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    Ok(Info {
        state: name,
        technology: if registered { technology(uint(&m, "AccessTechnologies")) } else { "none" },
        signal: if registered { quality.min(100) as u8 } else { 0 },
        operator: if registered { string(&g, "OperatorName") } else { String::new() },
        roaming: registered && matches!(registration, 5 | 7 | 10),
        pin_retries: pin_retries(uint(&m, "UnlockRequired"), &retries),
        number: number.into_iter().next().unwrap_or_default(),
        attached: attached(registered, uint(&g, "PacketServiceState")),
        radio_powered: !matches!(state, 3 | 4),
    })
}

/// Whether Modem1 says the modem is registered (Data1 uses it).
pub fn registered(server: &Connection) -> bool {
    zbus::block_on(async {
        let iface = server.inner().object_server().interface::<_, Modem>(PATH).await.ok()?;
        let m = iface.get().await;
        Some(m.info.state == "registered")
    })
    .unwrap_or(false)
}

pub struct Modem {
    info: Info,
    mm: Connection,
}

impl Modem {
    pub fn new(mm: Connection) -> Modem {
        Modem { info: Info::default(), mm }
    }

    fn enable(&self, on: bool) -> fdo::Result<()> {
        let m = modem(&self.mm).map_err(failed)?.ok_or_else(|| failed("no modem"))?;
        self.mm.call_method(Some(MM), m.as_str(), Some(MODEM), "Enable", &(on,)).map_err(failed)?;
        Ok(())
    }
}

#[zbus::interface(name = "org.dmail.Modem1")]
impl Modem {
    #[zbus(property)]
    fn state(&self) -> String {
        self.info.state.into()
    }

    #[zbus(property)]
    fn technology(&self) -> String {
        self.info.technology.into()
    }

    #[zbus(property)]
    fn signal(&self) -> u8 {
        self.info.signal
    }

    #[zbus(property)]
    fn operator(&self) -> String {
        self.info.operator.clone()
    }

    #[zbus(property)]
    fn roaming(&self) -> bool {
        self.info.roaming
    }

    #[zbus(property)]
    fn pin_retries(&self) -> u32 {
        self.info.pin_retries
    }

    /// This phone has one SIM slot in use.
    #[zbus(property)]
    fn sim_slot(&self) -> u8 {
        1
    }

    /// The SIM's own number as it holds it; empty if none.
    #[zbus(property)]
    fn number(&self) -> String {
        self.info.number.clone()
    }

    #[zbus(property)]
    fn attached(&self) -> bool {
        self.info.attached
    }

    /// No VoLTE registration is reported here.
    #[zbus(property)]
    fn ims(&self) -> String {
        "off".into()
    }

    /// False in airplane mode (ModemManager's modem disabled).
    #[zbus(property)]
    fn radio_powered(&self) -> bool {
        self.info.radio_powered
    }

    /// Not known to ModemManager: empty and 0.
    #[zbus(property)]
    fn last_reject(&self) -> (String, i64) {
        (String::new(), 0)
    }

    fn set_sim_slot(&self, slot: u8) -> fdo::Result<()> {
        if slot != 1 {
            return Err(fdo::Error::InvalidArgs("only SIM slot 1".into()));
        }
        Ok(())
    }

    /// Airplane mode: the modem disabled (radio off) or enabled.
    fn set_radio_power(&self, powered: bool) -> fdo::Result<()> {
        self.enable(powered)
    }

    /// Radio off and on; answers once it is back on.
    fn restart_radio(&self) -> fdo::Result<()> {
        self.enable(false)?;
        self.enable(true)
    }

    /// A modem restart is tetris-modem's, not this service's.
    fn restart(&self) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("restart the tetris-modem service instead".into()))
    }

    /// One attempt, to ModemManager's SIM. The PIN is never logged or kept.
    fn unlock_pin(&self, pin: &str) -> fdo::Result<()> {
        if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
            return Err(fdo::Error::InvalidArgs("a PIN is 4 to 8 digits".into()));
        }
        let m = modem(&self.mm).map_err(failed)?.ok_or_else(|| failed("no modem"))?;
        let sim = get_all(&self.mm, &m, MODEM).map_err(failed)?;
        let sim = sim.get("Sim").and_then(|v| <ObjectPath>::try_from(&**v).ok()).map(|p| p.as_str().to_owned()).filter(|p| p != "/");
        let sim = sim.ok_or_else(|| failed("no SIM"))?;
        self.mm
            .call_method(Some(MM), sim.as_str(), Some("org.freedesktop.ModemManager1.Sim"), "SendPin", &(pin,))
            .map_err(|_| failed("the SIM refused the PIN"))?;
        Ok(())
    }
}

/// Reads one received SMS of ModemManager's: sender, text, time. None if it is not a complete received SMS
/// with text (status reports, sent copies, partial ones are left alone).
fn read_sms(mm: &Connection, path: &str) -> Option<(String, String, i64)> {
    let p = get_all(mm, path, SMS).ok()?;
    // MMSmsState 3 received; MMSmsPduType 1 deliver (0 unknown)
    if uint(&p, "State") != 3 || !matches!(uint(&p, "PduType"), 0 | 1) {
        return None;
    }
    let text = string(&p, "Text");
    if text.is_empty() {
        return None;
    }
    let time = [string(&p, "Timestamp"), string(&p, "DiscoveryTimestamp")]
        .iter()
        .find_map(|t| sms::parse_timestamp(t))
        .unwrap_or_else(now);
    Some((string(&p, "Number"), text, time))
}

/// Follows ModemManager for ever: imports received SMS, keeps Modem1 current.
pub fn run(server: Connection, mm: Connection, store: Shared) {
    let mut modem_path: Option<String> = None;
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        if modem_path.is_none() {
            modem_path = modem(&mm).ok().flatten();
        }
        let Some(m) = modem_path.clone() else {
            update_info(&server, Info::default());
            continue;
        };
        match read_info(&mm, &m) {
            Ok(info) => update_info(&server, info),
            Err(_) => {
                // ModemManager restarted, or the modem went away: find it again
                modem_path = None;
                continue;
            }
        }
        let paths: Vec<OwnedObjectPath> = match mm
            .call_method(Some(MM), m.as_str(), Some(PROPS), "Get", &(MESSAGING, "Messages"))
            .and_then(|r| Ok(r.body().deserialize::<OwnedValue>()?))
            .and_then(|v| Ok(Vec::<OwnedObjectPath>::try_from(v)?))
        {
            Ok(p) => p,
            Err(_) => continue,
        };
        for p in paths {
            let Some((sender, text, time)) = read_sms(&mm, p.as_str()) else { continue };
            let stored = lock(&store).import(&sender, &text, time);
            match stored {
                Ok(Incoming::New(id, peer)) => {
                    eprintln!("tetris-dmail: sms {id} stored{}", if peer.is_none() { " (blocked sender)" } else { "" });
                    if let (Some(peer), Ok(em)) = (peer, SignalEmitter::new(server.inner(), PATH)) {
                        let _ = zbus::block_on(Messages::message_received(&em, id, &peer));
                    }
                }
                Ok(Incoming::Duplicate) => {}
                Err(e) => {
                    // not stored: leave it in ModemManager and try again
                    eprintln!("tetris-dmail: sms not stored: {e}");
                    continue;
                }
            }
            let _ = mm.call_method(Some(MM), m.as_str(), Some(MESSAGING), "Delete", &(&p,));
        }
    }
}

fn update_info(server: &Connection, info: Info) {
    let result: zbus::Result<()> = zbus::block_on(async {
        let iface = server.inner().object_server().interface::<_, Modem>(PATH).await?;
        let mut m = iface.get_mut().await;
        if m.info == info {
            return Ok(());
        }
        let old = std::mem::replace(&mut m.info, info);
        let e = iface.signal_emitter();
        if old.state != m.info.state {
            m.state_changed(e).await?;
        }
        if old.technology != m.info.technology {
            m.technology_changed(e).await?;
        }
        if old.signal != m.info.signal {
            m.signal_changed(e).await?;
        }
        if old.operator != m.info.operator {
            m.operator_changed(e).await?;
        }
        if old.roaming != m.info.roaming {
            m.roaming_changed(e).await?;
        }
        if old.pin_retries != m.info.pin_retries {
            m.pin_retries_changed(e).await?;
        }
        if old.number != m.info.number {
            m.number_changed(e).await?;
        }
        if old.attached != m.info.attached {
            m.attached_changed(e).await?;
        }
        if old.radio_powered != m.info.radio_powered {
            m.radio_powered_changed(e).await?;
        }
        Ok(())
    });
    if let Err(e) = result {
        eprintln!("tetris-dmail: modem: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modem_states() {
        assert_eq!(state_name(-1, 2, false, 0), "no-sim");
        assert_eq!(state_name(-1, 1, true, 0), "failed");
        assert_eq!(state_name(2, 0, true, 0), "locked");
        assert_eq!(state_name(3, 0, false, 0), "no-sim");
        assert_eq!(state_name(3, 0, true, 0), "off");
        assert_eq!(state_name(7, 0, true, 2), "searching");
        assert_eq!(state_name(6, 0, true, 1), "registered");
        assert_eq!(state_name(6, 0, true, 3), "searching");
        assert_eq!(state_name(11, 0, true, 1), "registered");
    }

    #[test]
    fn pin_and_attach() {
        let r: HashMap<u32, u32> = [(2, 3), (4, 10)].into();
        assert_eq!(pin_retries(2, &r), 3);
        assert_eq!(pin_retries(4, &r), 0);
        assert_eq!(pin_retries(1, &HashMap::new()), 0);
        assert!(attached(true, 0) && attached(true, 2) && !attached(true, 1) && !attached(false, 2));
    }

    #[test]
    fn technologies() {
        assert_eq!(technology(1 << 14), "4g");
        assert_eq!(technology((1 << 14) | (1 << 15)), "5g");
        assert_eq!(technology(1 << 9), "3g");
        assert_eq!(technology(1 << 4), "2g");
        assert_eq!(technology(0), "none");
    }
}
