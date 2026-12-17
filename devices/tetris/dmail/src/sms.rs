//! The SMS store behind Messages1: no D-Bus here, so it can be tested on the host.
//!
//! Messages, archived peers, blocked numbers and the delivery-report switch live in one text file
//! (`/var/lib/tetris-dmail/sms`), rewritten whole through a temporary file and a rename on every change. One
//! record per line, fields separated by tabs; backslash, tab, newline and carriage return in a field are
//! written `\\`, `\t`, `\n`, `\r`. Peers follow phonewave's dmail: phone numbers are the same peer when their
//! last 9 digits agree (both at least 7 digits long), sender names only when equal.
//!
//!   N next-id | R delivery-reports(0/1) | A archived-peer | B blocked-number
//!   M id peer outgoing time state read blocked text
use std::io;
use std::path::PathBuf;

pub const FILE: &str = "/var/lib/tetris-dmail/sms";
const MATCH_DIGITS: usize = 9;
const MIN_DIGITS: usize = 7;

/// peer, last text, time, last outgoing, unread
pub type ConversationRow = (String, String, i64, bool, u32);
/// id, outgoing, text, time, state
pub type MessageRow = (u64, bool, String, i64, String);
/// peer, then a MessageRow
pub type FoundRow = (String, u64, bool, String, i64, String);
/// id, sender, text, time
pub type BlockedRow = (u64, String, String, i64);

#[derive(Clone, Debug, PartialEq)]
struct Msg {
    id: u64,
    peer: String,
    out: bool,
    time: i64,
    state: String,
    read: bool,
    blocked: bool,
    text: String,
}

/// What an incoming message became.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// id, and the conversation peer unless the sender is blocked
    New(u64, Option<String>),
    /// the same message is stored already (ModemManager's copy was not deleted last time)
    Duplicate,
}

#[derive(Default)]
pub struct Store {
    file: Option<PathBuf>,
    next: u64,
    msgs: Vec<Msg>,
    archived: Vec<String>,
    blocked: Vec<String>,
    delivery: bool,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

fn phone_digits(peer: &str) -> Option<&str> {
    let d = peer.strip_prefix('+').unwrap_or(peer);
    (!d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).then_some(d)
}

fn same_peer(a: &str, b: &str) -> bool {
    match (phone_digits(a), phone_digits(b)) {
        (Some(a), Some(b)) => {
            if a.len().min(b.len()) < MIN_DIGITS {
                return a == b;
            }
            let n = a.len().min(b.len()).min(MATCH_DIGITS);
            a[a.len() - n..] == b[b.len() - n..]
        }
        _ => a == b,
    }
}

fn before_or_newest(before: i64) -> i64 {
    if before <= 0 { i64::MAX } else { before }
}

impl Store {
    /// Reads `file` (an absent or damaged file is an empty store; damaged lines are skipped). A message that
    /// was still sending when dmail stopped is failed: nobody knows whether it went.
    pub fn load(file: Option<PathBuf>) -> Store {
        let mut s = Store { file: file.clone(), next: 1, ..Store::default() };
        let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok()) else { return s };
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[0] {
                "N" if f.len() == 2 => s.next = f[1].parse().unwrap_or(1),
                "R" if f.len() == 2 => s.delivery = f[1] == "1",
                "A" if f.len() == 2 => s.archived.push(unesc(f[1])),
                "B" if f.len() == 2 => s.blocked.push(unesc(f[1])),
                "M" if f.len() == 9 => {
                    let (Ok(id), Ok(time)) = (f[1].parse(), f[4].parse()) else { continue };
                    let state = if f[5] == "sending" { "failed" } else { f[5] };
                    s.msgs.push(Msg {
                        id,
                        peer: unesc(f[2]),
                        out: f[3] == "1",
                        time,
                        state: state.into(),
                        read: f[6] == "1",
                        blocked: f[7] == "1",
                        text: unesc(f[8]),
                    });
                }
                _ => {}
            }
        }
        let top = s.msgs.iter().map(|m| m.id + 1).max().unwrap_or(1);
        s.next = s.next.max(top);
        s
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        let b = |v: bool| if v { "1" } else { "0" };
        let mut out = format!("N\t{}\nR\t{}\n", self.next, b(self.delivery));
        for p in &self.archived {
            out += &format!("A\t{}\n", esc(p));
        }
        for n in &self.blocked {
            out += &format!("B\t{}\n", esc(n));
        }
        for m in &self.msgs {
            out += &format!(
                "M\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                m.id, esc(&m.peer), b(m.out), m.time, m.state, b(m.read), b(m.blocked), esc(&m.text)
            );
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("tmp");
        let mut f = std::fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, out.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, file)
    }

    /// Applies `change`, saves, and puts the old state back if the save failed.
    fn commit<T>(&mut self, change: impl FnOnce(&mut Store) -> T) -> io::Result<T> {
        let backup = (self.next, self.msgs.clone(), self.archived.clone(), self.blocked.clone(), self.delivery);
        let r = change(self);
        if let Err(e) = self.save() {
            (self.next, self.msgs, self.archived, self.blocked, self.delivery) = backup;
            return Err(e);
        }
        Ok(r)
    }

    /// The conversation `peer` belongs to: itself if it has messages, else one with the same number, else new.
    fn conversation_peer(&self, peer: &str) -> String {
        let peers = || self.msgs.iter().filter(|m| !m.blocked).map(|m| m.peer.as_str());
        if peers().any(|p| p == peer) {
            return peer.into();
        }
        peers().find(|p| same_peer(p, peer)).unwrap_or(peer).into()
    }

    fn is_blocked(&self, sender: &str) -> bool {
        self.blocked.iter().any(|b| same_peer(b, sender))
    }

    pub fn delivery_reports(&self) -> bool {
        self.delivery
    }

    pub fn set_delivery_reports(&mut self, on: bool) -> io::Result<()> {
        self.commit(|s| s.delivery = on)
    }

    pub fn import(&mut self, sender: &str, text: &str, time: i64) -> io::Result<Incoming> {
        if self.msgs.iter().any(|m| !m.out && m.peer_is(sender, self) && m.time == time && m.text == text) {
            return Ok(Incoming::Duplicate);
        }
        self.commit(|s| {
            let blocked = s.is_blocked(sender);
            let peer = if blocked { sender.to_owned() } else { s.conversation_peer(sender) };
            let id = s.next;
            s.next += 1;
            s.msgs.push(Msg { id, peer: peer.clone(), out: false, time, state: "received".into(), read: blocked, blocked, text: text.into() });
            if blocked {
                return Incoming::New(id, None);
            }
            s.archived.retain(|a| *a != peer);
            Incoming::New(id, Some(peer))
        })
    }

    pub fn add_outgoing(&mut self, peer: &str, text: &str, now: i64) -> io::Result<u64> {
        self.commit(|s| {
            let peer = s.conversation_peer(peer);
            let id = s.next;
            s.next += 1;
            s.archived.retain(|a| *a != peer);
            s.msgs.push(Msg { id, peer, out: true, time: now, state: "sending".into(), read: true, blocked: false, text: text.into() });
            id
        })
    }

    /// Whether the state changed.
    pub fn set_state(&mut self, id: u64, state: &str) -> io::Result<bool> {
        if !self.msgs.iter().any(|m| m.id == id && m.state != state) {
            return Ok(false);
        }
        self.commit(|s| {
            if let Some(m) = s.msgs.iter_mut().find(|m| m.id == id) {
                m.state = state.into();
            }
            true
        })
    }

    fn rows(&self, archived: bool) -> Vec<ConversationRow> {
        let mut peers: Vec<&str> = Vec::new();
        for m in self.msgs.iter().filter(|m| !m.blocked) {
            if !peers.contains(&m.peer.as_str()) {
                peers.push(&m.peer);
            }
        }
        let mut rows: Vec<ConversationRow> = peers
            .into_iter()
            .filter(|p| self.archived.iter().any(|a| a == p) == archived)
            .filter_map(|p| {
                let mine = || self.msgs.iter().filter(move |m| !m.blocked && m.peer == p);
                let last = mine().max_by_key(|m| (m.time, m.id))?;
                let unread = mine().filter(|m| !m.out && !m.read).count() as u32;
                Some((p.to_owned(), last.text.clone(), last.time, last.out, unread))
            })
            .collect();
        rows.sort_by(|a, b| b.2.cmp(&a.2));
        rows
    }

    pub fn conversations(&self, archived: bool) -> Vec<ConversationRow> {
        self.rows(archived)
    }

    pub fn messages(&self, peer: &str, before: i64, limit: u32) -> Vec<MessageRow> {
        let peer = self.conversation_peer(peer);
        let before = before_or_newest(before);
        let mut v: Vec<&Msg> = self.msgs.iter().filter(|m| !m.blocked && m.peer == peer && m.time < before).collect();
        v.sort_by_key(|m| std::cmp::Reverse((m.time, m.id)));
        v.into_iter().take(limit as usize).map(|m| (m.id, m.out, m.text.clone(), m.time, m.state.clone())).collect()
    }

    /// Returns the conversation's peer.
    pub fn mark_read(&mut self, peer: &str) -> io::Result<String> {
        let peer = self.conversation_peer(peer);
        self.commit(|s| {
            for m in s.msgs.iter_mut().filter(|m| !m.blocked && m.peer == peer) {
                m.read = true;
            }
            peer
        })
    }

    pub fn delete(&mut self, id: u64) -> io::Result<bool> {
        if !self.msgs.iter().any(|m| m.id == id) {
            return Ok(false);
        }
        self.commit(|s| s.msgs.retain(|m| m.id != id)).map(|_| true)
    }

    /// Returns the peer, or None if there was no such conversation.
    pub fn delete_conversation(&mut self, peer: &str) -> io::Result<Option<String>> {
        let peer = self.conversation_peer(peer);
        if !self.msgs.iter().any(|m| !m.blocked && m.peer == peer) {
            return Ok(None);
        }
        self.commit(|s| {
            s.msgs.retain(|m| m.blocked || m.peer != peer);
            s.archived.retain(|a| *a != peer);
            Some(peer)
        })
    }

    /// Returns the peer, or None if there was no such conversation.
    pub fn set_archived(&mut self, peer: &str, archived: bool) -> io::Result<Option<String>> {
        let peer = self.conversation_peer(peer);
        if !self.msgs.iter().any(|m| !m.blocked && m.peer == peer) {
            return Ok(None);
        }
        self.commit(|s| {
            s.archived.retain(|a| *a != peer);
            if archived {
                s.archived.push(peer.clone());
            }
            Some(peer)
        })
    }

    /// Messages with a word starting with each word of `text`, newest first.
    pub fn search(&self, text: &str, limit: u32) -> Vec<FoundRow> {
        let want: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        if want.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<&Msg> = self
            .msgs
            .iter()
            .filter(|m| !m.blocked)
            .filter(|m| {
                let have: Vec<String> = m.text.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect();
                want.iter().all(|w| have.iter().any(|h| h.starts_with(w.as_str())))
            })
            .collect();
        v.sort_by_key(|m| std::cmp::Reverse((m.time, m.id)));
        v.into_iter().take(limit as usize).map(|m| (m.peer.clone(), m.id, m.out, m.text.clone(), m.time, m.state.clone())).collect()
    }

    /// Whether anything changed.
    pub fn block(&mut self, number: &str) -> io::Result<bool> {
        if self.is_blocked(number) {
            return Ok(false);
        }
        self.commit(|s| s.blocked.push(number.into())).map(|_| true)
    }

    /// The sender's blocked messages go back to its conversation, read. Whether anything changed.
    pub fn unblock(&mut self, number: &str) -> io::Result<bool> {
        if !self.blocked.iter().any(|b| same_peer(b, number)) {
            return Ok(false);
        }
        self.commit(|s| {
            s.blocked.retain(|b| !same_peer(b, number));
            let moved: Vec<usize> = (0..s.msgs.len()).filter(|&i| s.msgs[i].blocked && same_peer(&s.msgs[i].peer, number)).collect();
            for i in moved {
                let peer = s.conversation_peer(&s.msgs[i].peer.clone());
                let m = &mut s.msgs[i];
                m.blocked = false;
                m.read = true;
                m.peer = peer;
            }
        })
        .map(|_| true)
    }

    pub fn list_blocked(&self) -> Vec<String> {
        let mut v = self.blocked.clone();
        v.sort();
        v
    }

    pub fn blocked_messages(&self, before: i64, limit: u32) -> Vec<BlockedRow> {
        let before = before_or_newest(before);
        let mut v: Vec<&Msg> = self.msgs.iter().filter(|m| m.blocked && m.time < before).collect();
        v.sort_by_key(|m| std::cmp::Reverse((m.time, m.id)));
        v.into_iter().take(limit as usize).map(|m| (m.id, m.peer.clone(), m.text.clone(), m.time)).collect()
    }
}

impl Msg {
    /// For the duplicate check: this message's peer is the sender, or the conversation the sender maps to.
    fn peer_is(&self, sender: &str, s: &Store) -> bool {
        if self.blocked { same_peer(&self.peer, sender) } else { self.peer == s.conversation_peer(sender) }
    }
}

/// Unix seconds from ModemManager's ISO 8601 timestamp (`2024-05-01T12:00:00+02`, also `+02:00`, `Z`, a
/// fraction). None if it does not parse.
pub fn parse_timestamp(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once('T')?;
    let mut d = date.split('-');
    let (y, mo, da): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    let at = rest.find(['+', '-', 'Z']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(at);
    let mut c = clock.split(':');
    let (h, mi): (i64, i64) = (c.next()?.parse().ok()?, c.next()?.parse().ok()?);
    let sec: i64 = c.next().and_then(|x| x.split('.').next()?.parse().ok()).unwrap_or(0);
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let z = zone[1..].replace(':', "");
            let hh: i64 = z.get(0..2)?.parse().ok()?;
            let mm: i64 = z.get(2..4).and_then(|x| x.parse().ok()).unwrap_or(0);
            (hh * 3600 + mm * 60) * if sign == '+' { 1 } else { -1 }
        }
        _ => 0,
    };
    // days from civil (Howard Hinnant)
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + da - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + sec - offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AWKWARD: &str = "tab\there\nnew\r\nline \\n back\\slash ünï 🎉 \\";

    #[test]
    fn round_trip_with_awkward_text() {
        let dir = std::env::temp_dir().join(format!("tetris-dmail-sms-{}", std::process::id()));
        let file = dir.join("sms");
        let mut s = Store::load(Some(file.clone()));
        s.import("+4915112345678", AWKWARD, 100).unwrap();
        let out = s.add_outgoing("Tab\tName", AWKWARD, 200).unwrap();
        s.set_state(out, "sent").unwrap();
        s.set_archived("Tab\tName", true).unwrap();
        s.block("+49 000\\n").unwrap();
        s.set_delivery_reports(true).unwrap();
        let t = Store::load(Some(file));
        assert_eq!(t.messages("4915112345678", 0, 9), vec![(1, false, AWKWARD.into(), 100, "received".into())]);
        assert_eq!(t.messages("Tab\tName", 0, 9)[0], (out, true, AWKWARD.into(), 200, "sent".into()));
        assert_eq!(t.conversations(true).len(), 1);
        assert_eq!(t.list_blocked(), vec!["+49 000\\n".to_string()]);
        assert!(t.delivery_reports());
        assert_eq!(t.next, 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sending_at_load_is_failed() {
        let dir = std::env::temp_dir().join(format!("tetris-dmail-sms-f{}", std::process::id()));
        let file = dir.join("sms");
        let mut s = Store::load(Some(file.clone()));
        let id = s.add_outgoing("123456789", "x", 5).unwrap();
        assert_eq!(s.messages("123456789", 0, 1)[0].4, "sending");
        assert_eq!(Store::load(Some(file)).messages("123456789", 0, 1)[0], (id, true, "x".into(), 5, "failed".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn conversations_order_unread_and_same_number() {
        let mut s = Store::load(None);
        s.import("+4915112345678", "a", 10).unwrap();
        s.import("015112345678", "b", 20).unwrap(); // same last 9 digits
        s.import("Bank", "c", 30).unwrap();
        s.add_outgoing("4915112345678", "d", 40).unwrap();
        let rows = s.conversations(false);
        assert_eq!(rows[0], ("+4915112345678".into(), "d".into(), 40, true, 2));
        assert_eq!(rows[1], ("Bank".into(), "c".into(), 30, false, 1));
        assert_eq!(rows.len(), 2);
        s.mark_read("015112345678").unwrap();
        assert_eq!(s.conversations(false)[0].4, 0);
    }

    #[test]
    fn short_numbers_match_whole() {
        assert!(!same_peer("12345", "612345"));
        assert!(same_peer("+4915112345678", "015112345678"));
        assert!(!same_peer("Bank", "bank"));
    }

    #[test]
    fn archive_returns_on_new_message_and_delete() {
        let mut s = Store::load(None);
        s.import("Bank", "a", 1).unwrap();
        s.import("Shop", "b", 2).unwrap();
        assert_eq!(s.set_archived("Bank", true).unwrap().as_deref(), Some("Bank"));
        assert_eq!(s.conversations(false).len(), 1);
        assert_eq!(s.conversations(true)[0].0, "Bank");
        s.import("Bank", "c", 3).unwrap();
        assert_eq!(s.conversations(true).len(), 0);
        assert_eq!(s.delete_conversation("Bank").unwrap().as_deref(), Some("Bank"));
        assert_eq!(s.delete_conversation("Bank").unwrap(), None);
        assert!(s.delete(2).unwrap());
        assert!(!s.delete(2).unwrap());
    }

    #[test]
    fn paging_by_before() {
        let mut s = Store::load(None);
        for t in 1..=5 {
            s.import("Bank", &format!("m{t}"), t * 10).unwrap();
        }
        let p1 = s.messages("Bank", 0, 2);
        assert_eq!(p1.iter().map(|m| m.3).collect::<Vec<_>>(), [50, 40]);
        let p2 = s.messages("Bank", p1[1].3, 2);
        assert_eq!(p2.iter().map(|m| m.3).collect::<Vec<_>>(), [30, 20]);
        assert_eq!(s.messages("Bank", 10, 9).len(), 0);
    }

    #[test]
    fn blocked_senders_and_unblock() {
        let mut s = Store::load(None);
        s.import("+4915112345678", "hi", 1).unwrap();
        assert!(s.block("015112345678").unwrap());
        assert!(!s.block("+4915112345678").unwrap());
        assert_eq!(s.import("+4915112345678", "spam", 2).unwrap(), Incoming::New(2, None));
        assert_eq!(s.blocked_messages(0, 9), vec![(2, "+4915112345678".into(), "spam".into(), 2)]);
        assert_eq!(s.conversations(false)[0].1, "hi");
        assert!(s.search("spam", 9).is_empty());
        assert!(s.unblock("+4915112345678").unwrap());
        assert!(s.blocked_messages(0, 9).is_empty());
        let c = s.conversations(false);
        assert_eq!((c[0].1.as_str(), c[0].4), ("spam", 1));
    }

    #[test]
    fn import_twice_is_a_duplicate() {
        let mut s = Store::load(None);
        assert_eq!(s.import("Bank", "a", 1).unwrap(), Incoming::New(1, Some("Bank".into())));
        assert_eq!(s.import("Bank", "a", 1).unwrap(), Incoming::Duplicate);
        assert_eq!(s.import("Bank", "a", 2).unwrap(), Incoming::New(2, Some("Bank".into())));
    }

    #[test]
    fn search_words_by_prefix() {
        let mut s = Store::load(None);
        s.import("Bank", "Your Code is 1234", 1).unwrap();
        s.import("Shop", "code later", 2).unwrap();
        assert_eq!(s.search("cod 12", 9).len(), 1);
        assert_eq!(s.search("CODE", 9).len(), 2);
        assert_eq!(s.search("  ", 9).len(), 0);
    }

    #[test]
    fn failed_save_leaves_store_unchanged() {
        let mut s = Store::load(Some("/proc/nope/sms".into()));
        assert!(s.import("Bank", "a", 1).is_err());
        assert!(s.messages("Bank", 0, 9).is_empty());
        assert_eq!(s.next, 1);
    }

    #[test]
    fn timestamps() {
        assert_eq!(parse_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_timestamp("2024-05-01T12:00:00+02"), Some(1714557600));
        assert_eq!(parse_timestamp("2024-05-01T12:00:00+02:00"), Some(1714557600));
        assert_eq!(parse_timestamp("2024-05-01T10:00:00.5-00:30"), Some(1714557600 + 1800));
        assert_eq!(parse_timestamp("junk"), None);
    }
}
