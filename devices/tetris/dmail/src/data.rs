//! Data1: the phone's mobile data session, from NetworkManager's modem device (NetworkManager brings the
//! session up through ModemManager, profile `mobile`). dmail only follows it every 1.5 s and keeps the switch:
//! SetEnabled is saved in `/var/lib/tetris-dmail/data` (absent: on) and applied to the device (its runtime
//! Autoconnect, Disconnect and ActivateConnection), and the poll puts the device back in line when it
//! returns after a modem restart. Since is when dmail first saw the session up. Logs carry no addresses.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::blocking::Connection;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::PATH;

pub const FILE: &str = "/var/lib/tetris-dmail/data";

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";

// NMDeviceState
const DISCONNECTED: u32 = 30;
const PREPARE: u32 = 40;
const ACTIVATED: u32 = 100;
const FAILED: u32 = 120;

pub fn load_enabled(path: &str) -> bool {
    std::fs::read_to_string(path).map(|s| s.trim() != "0").unwrap_or(true)
}

fn save_enabled(path: &str, on: bool) -> std::io::Result<()> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, if on { "1\n" } else { "0\n" })
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn failed(e: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

/// Data1.State from the switch, NetworkManager's device state (None: no modem device) and whether
/// Modem1 is registered.
fn data_state(enabled: bool, device: Option<u32>, registered: bool) -> &'static str {
    match (enabled, device) {
        (false, _) => "off",
        (true, Some(ACTIVATED)) => "connected",
        (true, Some(PREPARE..=90)) => "connecting",
        (true, Some(FAILED)) => "failed",
        (true, Some(DISCONNECTED)) => "connecting",
        (true, _) if registered => "connecting",
        (true, _) => "off",
    }
}

fn cidr(address: &str, prefix: u32) -> String {
    format!("{address}/{prefix}")
}

/// A NetworkManager object's property.
fn get(nm: &Connection, path: &str, iface: &str, name: &str) -> zbus::Result<OwnedValue> {
    let r = nm.call_method(Some(NM), path, Some(PROPS), "Get", &(iface, name))?;
    Ok(r.body().deserialize::<OwnedValue>()?)
}

fn get_str(nm: &Connection, path: &str, iface: &str, name: &str) -> String {
    get(nm, path, iface, name).ok().and_then(|v| String::try_from(v).ok()).unwrap_or_default()
}

fn get_u32(nm: &Connection, path: &str, iface: &str, name: &str) -> u32 {
    get(nm, path, iface, name).ok().and_then(|v| u32::try_from(v).ok()).unwrap_or(0)
}

fn get_path(nm: &Connection, path: &str, iface: &str, name: &str) -> Option<String> {
    let v = get(nm, path, iface, name).ok()?;
    let p = OwnedObjectPath::try_from(v).ok()?;
    (p.as_str() != "/").then(|| p.as_str().to_owned())
}

/// The modem device (NMDeviceType 8).
fn find_device(nm: &Connection) -> zbus::Result<Option<String>> {
    let r = nm.call_method(Some(NM), NM_PATH, Some(NM), "GetDevices", &())?;
    let devices: Vec<OwnedObjectPath> = r.body().deserialize()?;
    Ok(devices.into_iter().map(|p| p.as_str().to_owned()).find(|p| get_u32(nm, p, DEVICE, "DeviceType") == 8))
}

struct Device {
    path: String,
    state: u32,
    reason: u32,
    autoconnect: bool,
    interface: String,
    apn: String,
    address: String,
    dns: Vec<String>,
    mtu: u32,
    connection: Option<String>,
}

fn read_device(nm: &Connection, path: &str) -> zbus::Result<Device> {
    let state = u32::try_from(get(nm, path, DEVICE, "State")?).unwrap_or(0);
    let (reason, _): (u32, u32) = <(u32, u32)>::try_from(get(nm, path, DEVICE, "StateReason")?).unwrap_or((0, 0));
    let autoconnect = bool::try_from(get(nm, path, DEVICE, "Autoconnect")?).unwrap_or(true);
    let mut interface = get_str(nm, path, DEVICE, "IpInterface");
    if interface.is_empty() {
        interface = get_str(nm, path, DEVICE, "Interface");
    }
    let connection = get_path(nm, path, DEVICE, "ActiveConnection")
        .and_then(|a| get_path(nm, &a, "org.freedesktop.NetworkManager.Connection.Active", "Connection"))
        .or_else(|| {
            let v = get(nm, path, DEVICE, "AvailableConnections").ok()?;
            Vec::<OwnedObjectPath>::try_from(v).ok()?.first().map(|p| p.as_str().to_owned())
        });
    let apn = connection
        .as_deref()
        .and_then(|c| nm.call_method(Some(NM), c, Some(CONNECTION), "GetSettings", &()).ok())
        .and_then(|r| r.body().deserialize::<HashMap<String, HashMap<String, OwnedValue>>>().ok())
        .and_then(|s| s.get("gsm")?.get("apn").and_then(|v| String::try_from(v.try_clone().ok()?).ok()))
        .unwrap_or_default();
    let (mut address, mut dns, mut mtu) = (String::new(), Vec::new(), 0);
    if state == ACTIVATED {
        mtu = get_u32(nm, path, DEVICE, "Mtu");
        if let Some(ip) = get_path(nm, path, DEVICE, "Ip4Config") {
            let rows = |name: &str| -> Vec<HashMap<String, OwnedValue>> {
                get(nm, &ip, IP4, name).ok().and_then(|v| Vec::try_from(v).ok()).unwrap_or_default()
            };
            let text = |m: &HashMap<String, OwnedValue>, k: &str| m.get(k).and_then(|v| String::try_from(v.try_clone().ok()?).ok());
            if let Some(a) = rows("AddressData").first() {
                let prefix = a.get("prefix").and_then(|v| u32::try_from(v.try_clone().ok()?).ok()).unwrap_or(32);
                address = text(a, "address").map(|s| cidr(&s, prefix)).unwrap_or_default();
            }
            dns = rows("NameserverData").iter().filter_map(|n| text(n, "address")).collect();
        }
    }
    Ok(Device { path: path.to_owned(), state, reason, autoconnect, interface, apn, address, dns, mtu, connection })
}

fn call(nm: &Connection, path: &str, iface: &str, method: &str) -> zbus::Result<()> {
    nm.call_method(Some(NM), path, Some(iface), method, &())?;
    Ok(())
}

fn activate(nm: &Connection, d: &Device) -> zbus::Result<()> {
    let Some(c) = &d.connection else { return Ok(()) };
    let (c, dev) = (ObjectPath::try_from(c.as_str())?, ObjectPath::try_from(d.path.as_str())?);
    nm.call_method(Some(NM), NM_PATH, Some(NM), "ActivateConnection", &(c, dev, ObjectPath::try_from("/")?))?;
    Ok(())
}

fn set_autoconnect(nm: &Connection, d: &Device, on: bool) -> zbus::Result<()> {
    nm.call_method(Some(NM), d.path.as_str(), Some(PROPS), "Set", &(DEVICE, "Autoconnect", Value::from(on)))?;
    Ok(())
}

/// Puts the device in line with the switch. `force`: bring a disconnected device up whatever its autoconnect.
fn ensure(nm: &Connection, d: &Device, on: bool, force: bool) -> zbus::Result<()> {
    if !on {
        if d.autoconnect {
            set_autoconnect(nm, d, false)?;
        }
        if (PREPARE..=ACTIVATED).contains(&d.state) {
            call(nm, &d.path, DEVICE, "Disconnect")?;
        }
        return Ok(());
    }
    if !d.autoconnect {
        set_autoconnect(nm, d, true)?;
    }
    if d.state == DISCONNECTED && (force || !d.autoconnect) {
        activate(nm, d)?;
    }
    Ok(())
}

/// What Data1 reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    state: String,
    interface: String,
    apn: String,
    address: String,
    dns: Vec<String>,
    mtu: u32,
    since: i64,
    drops: u32,
    last_failure: (String, i64),
}

pub struct Data {
    info: Info,
    enabled: Arc<AtomicBool>,
    nm: Connection,
}

impl Data {
    pub fn new(nm: Connection, enabled: Arc<AtomicBool>) -> Data {
        let state = if enabled.load(Ordering::Relaxed) { "connecting" } else { "off" };
        Data { info: Info { state: state.into(), ..Info::default() }, enabled, nm }
    }

    fn device(&self) -> fdo::Result<Device> {
        let path = find_device(&self.nm).map_err(failed)?.ok_or_else(|| failed("no modem device in NetworkManager"))?;
        read_device(&self.nm, &path).map_err(failed)
    }
}

#[zbus::interface(name = "org.dmail.Data1")]
impl Data {
    #[zbus(property)]
    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.info.state.clone()
    }

    #[zbus(property)]
    fn interface(&self) -> String {
        self.info.interface.clone()
    }

    #[zbus(property)]
    fn apn(&self) -> String {
        self.info.apn.clone()
    }

    #[zbus(property)]
    fn address(&self) -> String {
        self.info.address.clone()
    }

    #[zbus(property)]
    fn dns(&self) -> Vec<String> {
        self.info.dns.clone()
    }

    #[zbus(property)]
    fn mtu(&self) -> u32 {
        self.info.mtu
    }

    #[zbus(property)]
    fn since(&self) -> i64 {
        self.info.since
    }

    /// NetworkManager retries by itself; no time is known.
    #[zbus(property)]
    fn retry_at(&self) -> i64 {
        0
    }

    #[zbus(property)]
    fn drops(&self) -> u32 {
        self.info.drops
    }

    #[zbus(property)]
    fn last_failure(&self) -> (String, i64) {
        self.info.last_failure.clone()
    }

    async fn set_enabled(&mut self, enabled: bool, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        save_enabled(FILE, enabled).map_err(|err| failed(format!("store: {err}")))?;
        let was = self.enabled.swap(enabled, Ordering::Relaxed);
        if let Ok(d) = self.device() {
            ensure(&self.nm, &d, enabled, true).map_err(failed)?;
        }
        // the poll catches up; answer with what the switch means now
        let state = if enabled { "connecting" } else { "off" };
        if self.info.state != state {
            self.info.state = state.into();
            self.state_changed(&e).await?;
        }
        if was != enabled {
            self.enabled_changed(&e).await?;
        }
        Ok(())
    }

    /// A new session: down, then up again.
    fn reconnect(&self) -> fdo::Result<()> {
        if !self.enabled.load(Ordering::Relaxed) {
            return Err(failed("mobile data is off"));
        }
        let d = self.device()?;
        if (PREPARE..=ACTIVATED).contains(&d.state) {
            call(&self.nm, &d.path, DEVICE, "Disconnect").map_err(failed)?;
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(200));
                if get_u32(&self.nm, &d.path, DEVICE, "State") <= DISCONNECTED {
                    break;
                }
            }
        }
        let d = read_device(&self.nm, &d.path).map_err(failed)?;
        ensure(&self.nm, &d, true, true).map_err(failed)
    }
}

/// Follows NetworkManager for ever: keeps Data1 current and the device in line with the switch.
pub fn run(server: Connection, nm: Connection, enabled: Arc<AtomicBool>) {
    let mut path: Option<String> = None;
    let (mut since, mut drops, mut last_failure) = (0i64, 0u32, (String::new(), 0i64));
    let (mut previous, mut logged) = (String::new(), String::new());
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        let on = enabled.load(Ordering::Relaxed);
        if path.is_none() {
            path = find_device(&nm).ok().flatten();
        }
        let device = path.as_deref().and_then(|p| read_device(&nm, p).ok());
        if device.is_none() {
            path = None;
        }
        if let Some(d) = &device {
            match ensure(&nm, d, on, false) {
                Ok(()) => logged.clear(),
                Err(e) if logged != e.to_string() => {
                    eprintln!("tetris-dmail: data: {e}");
                    logged = e.to_string();
                }
                Err(_) => {}
            }
        }
        let state = data_state(on, device.as_ref().map(|d| d.state), crate::messages::registered(&server));
        if state == "connected" {
            if since == 0 {
                since = now();
            }
        } else {
            since = 0;
        }
        if on && previous == "connected" && state != "connected" {
            drops += 1;
            last_failure = ("the session ended".into(), now());
        }
        if state == "failed" && previous != "failed" {
            let reason = device.as_ref().map_or(0, |d| d.reason);
            last_failure = (format!("the connection failed (NetworkManager reason {reason})"), now());
        }
        previous = state.to_owned();
        let info = match device {
            Some(d) => Info {
                state: state.into(),
                interface: d.interface,
                apn: d.apn,
                address: d.address,
                dns: d.dns,
                mtu: d.mtu,
                since,
                drops,
                last_failure: last_failure.clone(),
            },
            None => Info { state: state.into(), drops, last_failure: last_failure.clone(), ..Info::default() },
        };
        update(&server, info);
    }
}

fn update(server: &Connection, info: Info) {
    let result: zbus::Result<()> = zbus::block_on(async {
        let iface = server.inner().object_server().interface::<_, Data>(PATH).await?;
        let mut m = iface.get_mut().await;
        if m.info == info {
            return Ok(());
        }
        let old = std::mem::replace(&mut m.info, info);
        let e = iface.signal_emitter();
        if old.state != m.info.state {
            m.state_changed(e).await?;
        }
        if old.interface != m.info.interface {
            m.interface_changed(e).await?;
        }
        if old.apn != m.info.apn {
            m.apn_changed(e).await?;
        }
        if old.address != m.info.address {
            m.address_changed(e).await?;
        }
        if old.dns != m.info.dns {
            m.dns_changed(e).await?;
        }
        if old.mtu != m.info.mtu {
            m.mtu_changed(e).await?;
        }
        if old.since != m.info.since {
            m.since_changed(e).await?;
        }
        if old.drops != m.info.drops {
            m.drops_changed(e).await?;
        }
        if old.last_failure != m.info.last_failure {
            m.last_failure_changed(e).await?;
        }
        Ok(())
    });
    if let Err(e) = result {
        eprintln!("tetris-dmail: data: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states() {
        assert_eq!(data_state(false, Some(100), true), "off");
        assert_eq!(data_state(true, Some(100), true), "connected");
        assert_eq!(data_state(true, Some(40), true), "connecting");
        assert_eq!(data_state(true, Some(70), true), "connecting");
        assert_eq!(data_state(true, Some(120), true), "failed");
        assert_eq!(data_state(true, Some(30), true), "connecting");
        assert_eq!(data_state(true, Some(20), false), "off");
        assert_eq!(data_state(true, None, true), "connecting");
        assert_eq!(data_state(true, None, false), "off");
    }

    #[test]
    fn address_and_switch_file() {
        assert_eq!(cidr("10.1.2.3", 30), "10.1.2.3/30");
        assert!(load_enabled("/nonexistent/tetris-dmail-data"));
        let f = std::env::temp_dir().join(format!("tetris-dmail-data-{}", std::process::id()));
        let p = f.to_str().unwrap();
        save_enabled(p, false).unwrap();
        assert!(!load_enabled(p));
        save_enabled(p, true).unwrap();
        assert!(load_enabled(p));
        let _ = std::fs::remove_file(f);
    }
}
