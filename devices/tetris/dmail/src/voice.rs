//! Voice1: the modem's calls from ModemManager, as phonewave's dmail serves them (its DESIGN.md, "D-Bus API"),
//! for Denial's Calls app (dialler, call screen, call log) and calls-manager (the ringing banner, vibration, the
//! call screen over the lock screen). dmail drives Qualcomm and Samsung modems itself; this phone's MediaTek modem
//! is ModemManager's (mtk-ccci plugin), so this follows ModemManager's calls and passes the requests on.
//!
//! Calls are read every 500 ms (Modem.Voice's Calls and each call's State, Direction and Number). A call that
//! ends goes into the log (`/var/lib/tetris-dmail/calls`, one tab-separated row per call), `CallEnded` and
//! `CallLogged` go out, and the call is deleted from ModemManager, which keeps ended calls listed otherwise.
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::blocking::Connection;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::PATH;

const MM: &str = "org.freedesktop.ModemManager1";
const MM_PATH: &str = "/org/freedesktop/ModemManager1";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const VOICE: &str = "org.freedesktop.ModemManager1.Modem.Voice";
const CALL: &str = "org.freedesktop.ModemManager1.Call";
pub const LOG: &str = "/var/lib/tetris-dmail/calls";

/// id, number (empty when withheld), direction (in, out), state, connected (Unix s, 0 until then)
pub type CallRow = (u8, String, String, String, i64);
/// id, number, direction, outcome (answered, missed, declined, unanswered), started, connected, ended
pub type LoggedCall = (u64, String, String, String, i64, i64, i64);

/// ModemManager's MMCallState as dmail names it; None for terminated (7) and unknown (0).
fn state_name(state: i32) -> Option<&'static str> {
    Some(match state {
        1 => "dialing",
        2 => "alerting",
        3 => "incoming",
        4 => "active",
        5 => "held",
        6 => "waiting",
        _ => return None,
    })
}

/// One of ModemManager's calls as read: path, MMCallState, MMCallDirection (2 outgoing), number.
pub type Seen = (String, i32, i32, String);

struct Call {
    id: u8,
    path: String,
    number: String,
    out: bool,
    state: &'static str,
    started: i64,
    connected: i64,
    declined: bool,
}

/// What happened in one reconcile, for the signals.
#[derive(Default, Debug, PartialEq)]
pub struct Changes {
    pub calls: bool,
    /// id, number, direction, connected, log id
    pub ended: Vec<(u8, String, String, i64, u64)>,
    /// ModemManager calls to delete: ended ones
    pub delete: Vec<String>,
}

/// The calls and the log, without D-Bus.
pub struct Book {
    calls: Vec<Call>,
    log: Vec<LoggedCall>,
    file: Option<PathBuf>,
}

impl Book {
    pub fn load(file: Option<PathBuf>) -> Book {
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let log = text
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let n = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok());
                Some((f.first()?.parse().ok()?, f.get(1)?.to_string(), f.get(2)?.to_string(), f.get(3)?.to_string(),
                      n(4)?, n(5)?, n(6)?))
            })
            .collect();
        Book { calls: Vec::new(), log, file }
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let text: String = self
            .log
            .iter()
            .map(|r| format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", r.0, r.1, r.2, r.3, r.4, r.5, r.6))
            .collect();
        let tmp = file.with_extension("new");
        if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, file)) {
            eprintln!("tetris-dmail: {}: {e}", file.display());
        }
    }

    pub fn rows(&self) -> Vec<CallRow> {
        self.calls
            .iter()
            .map(|c| (c.id, c.number.clone(), dir(c.out).into(), c.state.into(), c.connected))
            .collect()
    }

    fn free_id(&self) -> u8 {
        (1..=u8::MAX).find(|i| self.calls.iter().all(|c| c.id != *i)).unwrap_or(1)
    }

    fn add(&mut self, path: &str, number: &str, out: bool, state: &'static str, now: i64) -> u8 {
        let id = self.free_id();
        let connected = if state == "active" { now } else { 0 };
        self.calls.push(Call { id, path: path.into(), number: number.into(), out, state, started: now, connected, declined: false });
        id
    }

    /// Takes ModemManager's list as read at `now`.
    pub fn reconcile(&mut self, seen: &[Seen], now: i64) -> Changes {
        let mut ch = Changes::default();
        for (path, state, direction, number) in seen {
            let known = self.calls.iter_mut().find(|c| &c.path == path);
            match (known, state_name(*state)) {
                (Some(c), Some(s)) => {
                    if c.state != s {
                        c.state = s;
                        ch.calls = true;
                    }
                    if s == "active" && c.connected == 0 {
                        c.connected = now;
                        ch.calls = true;
                    }
                    if c.number.is_empty() && !number.is_empty() {
                        c.number = number.clone();
                        ch.calls = true;
                    }
                }
                (None, Some(s)) => {
                    self.add(path, number, *direction == 2, s, now);
                    ch.calls = true;
                }
                // ended, or one that ended before it was ever seen (left over from before this started)
                (_, None) if *state == 7 => ch.delete.push(path.clone()),
                _ => {}
            }
        }
        // ended in ModemManager, or gone from its list
        let (gone, kept): (Vec<Call>, Vec<Call>) = std::mem::take(&mut self.calls)
            .into_iter()
            .partition(|c| !seen.iter().any(|s| s.0 == c.path && state_name(s.1).is_some()));
        self.calls = kept;
        for c in gone {
            let outcome = match (c.connected > 0, c.out, c.declined) {
                (true, ..) => "answered",
                (false, true, _) => "unanswered",
                (false, false, true) => "declined",
                (false, false, false) => "missed",
            };
            let id = self.log.iter().map(|r| r.0).max().unwrap_or(0) + 1;
            self.log.push((id, c.number.clone(), dir(c.out).into(), outcome.into(), c.started, c.connected, now));
            ch.ended.push((c.id, c.number, dir(c.out).into(), c.connected, id));
            ch.calls = true;
        }
        if !ch.ended.is_empty() {
            self.save();
        }
        ch
    }

    fn find(&self, id: u8) -> fdo::Result<&Call> {
        self.calls.iter().find(|c| c.id == id).ok_or_else(|| fdo::Error::InvalidArgs(format!("no call {id}")))
    }
}

fn dir(out: bool) -> &'static str {
    if out { "out" } else { "in" }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn failed(e: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

/// ModemManager's modem with the Voice interface.
fn modem(mm: &Connection) -> zbus::Result<Option<String>> {
    let reply = mm.call_method(Some(MM), MM_PATH, Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &())?;
    let objects: HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> = reply.body().deserialize()?;
    Ok(objects.into_iter().find(|(_, i)| i.contains_key(VOICE)).map(|(p, _)| p.as_str().to_owned()))
}

fn call(mm: &Connection, path: &str, iface: &str, method: &str) -> zbus::Result<()> {
    mm.call_method(Some(MM), path, Some(iface), method, &())?;
    Ok(())
}

fn snapshot(mm: &Connection, modem: &str) -> zbus::Result<Vec<Seen>> {
    let reply = mm.call_method(Some(MM), modem, Some(PROPS), "Get", &(VOICE, "Calls"))?;
    let value: OwnedValue = reply.body().deserialize()?;
    let paths: Vec<OwnedObjectPath> = value.try_into()?;
    let mut seen = Vec::new();
    for p in paths {
        // a call deleted meanwhile is simply not seen
        let Ok(reply) = mm.call_method(Some(MM), p.as_str(), Some(PROPS), "GetAll", &(CALL,)) else { continue };
        let props: HashMap<String, OwnedValue> = reply.body().deserialize()?;
        let int = |k: &str| props.get(k).and_then(|v| i32::try_from(&**v).ok()).unwrap_or(0);
        let number = props.get("Number").and_then(|v| <&str>::try_from(&**v).ok()).unwrap_or("").to_owned();
        seen.push((p.as_str().to_owned(), int("State"), int("Direction"), number));
    }
    Ok(seen)
}

pub struct Voice {
    mm: Connection,
    book: Book,
}

impl Voice {
    pub fn new(mm: Connection, book: Book) -> Voice {
        Voice { mm, book }
    }

    fn modem(&self) -> fdo::Result<String> {
        modem(&self.mm).map_err(failed)?.ok_or_else(|| failed("no modem"))
    }
}

#[zbus::interface(name = "org.dmail.Voice1")]
impl Voice {
    #[zbus(property)]
    fn calls(&self) -> Vec<CallRow> {
        self.book.rows()
    }

    async fn dial(&mut self, number: &str, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<u8> {
        if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || "+*#".contains(c)) {
            return Err(fdo::Error::InvalidArgs("a number is digits, +, * and #".into()));
        }
        let modem = self.modem()?;
        let args: HashMap<&str, Value> = HashMap::from([("number", Value::from(number))]);
        let reply = self.mm.call_method(Some(MM), modem.as_str(), Some(VOICE), "CreateCall", &(args,)).map_err(failed)?;
        let path: OwnedObjectPath = reply.body().deserialize().map_err(failed)?;
        if let Err(err) = call(&self.mm, path.as_str(), CALL, "Start") {
            let _ = self.mm.call_method(Some(MM), modem.as_str(), Some(VOICE), "DeleteCall", &(&path,));
            return Err(failed(err));
        }
        let id = self.book.add(path.as_str(), number, true, "dialing", now());
        self.calls_changed(&e).await?;
        Ok(id)
    }

    fn answer(&self, id: u8) -> fdo::Result<()> {
        call(&self.mm, &self.book.find(id)?.path, CALL, "Accept").map_err(failed)
    }

    fn hangup(&mut self, id: u8) -> fdo::Result<()> {
        let c = self.book.find(id)?;
        let (path, ringing) = (c.path.clone(), matches!(c.state, "incoming" | "waiting"));
        call(&self.mm, &path, CALL, "Hangup").map_err(failed)?;
        if ringing {
            if let Some(c) = self.book.calls.iter_mut().find(|c| c.id == id) {
                c.declined = true;
            }
        }
        Ok(())
    }

    fn send_dtmf(&self, id: u8, digits: &str) -> fdo::Result<()> {
        let path = &self.book.find(id)?.path;
        self.mm.call_method(Some(MM), path.as_str(), Some(CALL), "SendDtmf", &(digits,)).map_err(failed)?;
        Ok(())
    }

    /// ModemManager has no per-call hold: HoldAndAccept (AT+CHLD=2) holds the active call, or with only a held
    /// one, brings it back.
    fn hold(&self, id: u8) -> fdo::Result<()> {
        self.swap(id, "active")
    }

    fn resume(&self, id: u8) -> fdo::Result<()> {
        self.swap(id, "held")
    }

    #[zbus(name = "ListCallLog")]
    fn list_call_log(&self, before: u64, limit: u32) -> Vec<LoggedCall> {
        let mut rows: Vec<LoggedCall> =
            self.book.log.iter().filter(|r| before == 0 || r.0 < before).cloned().collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        rows.truncate(limit as usize);
        rows
    }

    async fn delete_logged_call(&mut self, id: u64, #[zbus(signal_emitter)] e: SignalEmitter<'_>) -> fdo::Result<()> {
        let before = self.book.log.len();
        self.book.log.retain(|r| r.0 != id);
        if self.book.log.len() == before {
            return Err(fdo::Error::InvalidArgs(format!("no logged call {id}")));
        }
        self.book.save();
        Self::call_log_deleted(&e, id).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn call_ended(e: &SignalEmitter<'_>, id: u8, number: &str, direction: &str, connected: i64) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn call_logged(e: &SignalEmitter<'_>, id: u64) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn call_log_deleted(e: &SignalEmitter<'_>, id: u64) -> zbus::Result<()>;
}

impl Voice {
    fn swap(&self, id: u8, from: &str) -> fdo::Result<()> {
        if self.book.calls.iter().any(|c| c.state == "waiting") {
            // the same request would answer the waiting call
            return Err(failed("a call is waiting"));
        }
        if self.book.find(id)?.state != from {
            return Err(failed(format!("call {id} is not {from}")));
        }
        call(&self.mm, &self.modem()?, VOICE, "HoldAndAccept").map_err(failed)
    }
}

/// Follows ModemManager's calls for ever; `server` serves `Voice` at `PATH`.
pub fn run(server: Connection, mm: Connection) {
    let mut modem_path: Option<String> = None;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if modem_path.is_none() {
            modem_path = modem(&mm).ok().flatten();
        }
        let Some(m) = modem_path.clone() else { continue };
        let seen = match snapshot(&mm, &m) {
            Ok(s) => s,
            Err(_) => {
                // ModemManager restarted, or the modem went away: find it again
                modem_path = None;
                continue;
            }
        };
        let result: zbus::Result<Changes> = zbus::block_on(async {
            let iface = server.inner().object_server().interface::<_, Voice>(PATH).await?;
            let mut v = iface.get_mut().await;
            let ch = v.book.reconcile(&seen, now());
            let e = iface.signal_emitter();
            if ch.calls {
                v.calls_changed(e).await?;
            }
            for (id, number, direction, connected, log_id) in &ch.ended {
                eprintln!("tetris-dmail: call {id} ({direction}) ended, connected {}", *connected > 0);
                Voice::call_ended(e, *id, number, direction, *connected).await?;
                Voice::call_logged(e, *log_id).await?;
            }
            Ok(ch)
        });
        match result {
            Ok(ch) => {
                for path in ch.delete {
                    let _ = mm.call_method(Some(MM), m.as_str(), Some(VOICE), "DeleteCall",
                                          &(zbus::zvariant::ObjectPath::try_from(path.as_str()).unwrap(),));
                }
            }
            Err(e) => eprintln!("tetris-dmail: voice: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(path: &str, state: i32, direction: i32) -> Seen {
        (path.into(), state, direction, "+4900".into())
    }

    #[test]
    fn incoming_answered_then_ended() {
        let mut b = Book::load(None);
        let ch = b.reconcile(&[seen("/c/1", 3, 1)], 100);
        assert!(ch.calls);
        assert_eq!(b.rows(), vec![(1, "+4900".into(), "in".into(), "incoming".into(), 0)]);
        assert!(!b.reconcile(&[seen("/c/1", 3, 1)], 101).calls);
        b.reconcile(&[seen("/c/1", 4, 1)], 105);
        assert_eq!(b.rows()[0].3, "active");
        assert_eq!(b.rows()[0].4, 105);
        let ch = b.reconcile(&[seen("/c/1", 7, 1)], 160);
        assert_eq!(ch.ended, vec![(1, "+4900".into(), "in".into(), 105, 1)]);
        assert_eq!(ch.delete, vec!["/c/1".to_string()]);
        assert!(b.rows().is_empty());
        assert_eq!(b.log, vec![(1, "+4900".into(), "in".into(), "answered".into(), 100, 105, 160)]);
    }

    #[test]
    fn outcomes() {
        let mut b = Book::load(None);
        b.reconcile(&[seen("/c/1", 3, 1), seen("/c/2", 2, 2), seen("/c/3", 3, 1)], 1);
        b.calls.iter_mut().find(|c| c.path == "/c/3").unwrap().declined = true;
        // /c/1 vanished from the list, /c/2 and /c/3 terminated
        b.reconcile(&[seen("/c/2", 7, 2), seen("/c/3", 7, 1)], 9);
        let outcomes: Vec<&str> = b.log.iter().map(|r| r.3.as_str()).collect();
        assert_eq!(outcomes, ["missed", "unanswered", "declined"]);
        // ids of the log go on; call ids are free again
        b.reconcile(&[seen("/c/4", 3, 1)], 10);
        assert_eq!(b.rows()[0].0, 1);
    }

    #[test]
    fn leftover_terminated_call_is_only_deleted() {
        let mut b = Book::load(None);
        let ch = b.reconcile(&[seen("/c/0", 7, 1)], 1);
        assert_eq!(ch, Changes { calls: false, ended: vec![], delete: vec!["/c/0".into()] });
        assert!(b.log.is_empty());
    }

    #[test]
    fn log_file_round_trip() {
        let f = std::env::temp_dir().join(format!("tetris-dmail-test-{}", std::process::id()));
        let mut b = Book::load(Some(f.clone()));
        b.reconcile(&[seen("/c/1", 2, 2)], 1);
        b.reconcile(&[], 2);
        let b2 = Book::load(Some(f.clone()));
        assert_eq!(b2.log, vec![(1, "+4900".into(), "out".into(), "unanswered".into(), 1, 0, 2)]);
        let _ = std::fs::remove_file(f);
    }
}
