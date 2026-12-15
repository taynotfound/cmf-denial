//! Contacts are vCard files in ~/.local/share/contacts (and one folder down, as vdirsyncer keeps collections),
//! the folder Calls and Messages read names from (denial-contacts). New contacts get a file of their own,
//! `<UID>.vcf`. Editing rewrites only a card's name, numbers and e-mail lines and keeps the rest (photo,
//! addresses, anything another app wrote); a card in a file with others is edited in place.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mobile,
    Home,
    Work,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Mobile, Kind::Home, Kind::Work, Kind::Other];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Mobile => "Mobile",
            Kind::Home => "Home",
            Kind::Work => "Work",
            Kind::Other => "Other",
        }
    }

    pub fn next(self) -> Kind {
        Kind::ALL[(Kind::ALL.iter().position(|k| *k == self).unwrap_or(0) + 1) % Kind::ALL.len()]
    }

    fn vcard(self) -> &'static str {
        match self {
            Kind::Mobile => "CELL",
            Kind::Home => "HOME",
            Kind::Work => "WORK",
            Kind::Other => "VOICE",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub path: PathBuf,
    /// Which card in the file, counted from 0.
    pub index: usize,
    pub uid: Option<String>,
    pub name: String,
    pub phones: Vec<(Kind, String)>,
    pub emails: Vec<String>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from).join("contacts")
}

/// Continuation lines joined, line ends dropped.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(line)) => line.push_str(rest),
            _ => lines.push(raw.to_string()),
        }
    }
    lines
}

/// `group.NAME;P=a;b:value` as (NAME upper case, the parameters upper case, value).
fn property(line: &str) -> Option<(String, String, &str)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    let head = &line[..colon.0];
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    let name = name.rsplit('.').next().unwrap_or(name);
    Some((name.to_ascii_uppercase(), params.to_ascii_uppercase(), &line[colon.0 + 1..]))
}

fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace(',', "\\,").replace(';', "\\;").replace('\n', "\\n")
}

/// Byte ranges of each BEGIN:VCARD .. END:VCARD in `text`, line ends included.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut start = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim().to_ascii_uppercase();
        if t == "BEGIN:VCARD" {
            start = Some(at);
        } else if t == "END:VCARD"
            && let Some(s) = start.take()
        {
            out.push(s..at + line.len());
        }
        at += line.len();
    }
    out
}

fn parse_card(block: &str, path: &Path, index: usize) -> Option<Card> {
    let (mut name, mut n, mut uid, mut phones, mut emails) = (String::new(), String::new(), None, vec![], vec![]);
    for line in unfold(block) {
        let Some((key, params, value)) = property(&line) else { continue };
        match key.as_str() {
            "FN" => name = unescape(value).trim().to_string(),
            "N" => {
                // family;given;additional;prefix;suffix
                let parts: Vec<String> = value.split(';').map(|p| unescape(p).trim().to_string()).collect();
                let at = |i: usize| parts.get(i).cloned().unwrap_or_default();
                n = [at(3), at(1), at(2), at(0), at(4)].iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            }
            "UID" => uid = Some(unescape(value).trim().to_string()).filter(|u| !u.is_empty()),
            "TEL" => {
                let number = unescape(value.trim_start_matches("tel:")).trim().to_string();
                let kind = if params.contains("CELL") {
                    Kind::Mobile
                } else if params.contains("HOME") {
                    Kind::Home
                } else if params.contains("WORK") {
                    Kind::Work
                } else {
                    Kind::Other
                };
                if !number.is_empty() {
                    phones.push((kind, number));
                }
            }
            "EMAIL" => {
                let e = unescape(value).trim().to_string();
                if !e.is_empty() {
                    emails.push(e);
                }
            }
            _ => {}
        }
    }
    if name.is_empty() {
        name = n;
    }
    if name.is_empty() {
        name = phones.first().map(|p| p.1.clone()).or_else(|| emails.first().cloned())?;
    }
    Some(Card { path: path.to_path_buf(), index, uid, name, phones, emails })
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let list = |d: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| !e.file_name().as_encoded_bytes().starts_with(b"."))
            .map(|e| e.path())
            .collect()
    };
    let mut out: Vec<PathBuf> = list(dir)
        .into_iter()
        .flat_map(|p| if p.is_dir() { list(&p) } else { vec![p] })
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vcf")))
        .collect();
    out.sort();
    out
}

/// Every card in `dir`, by name; a UID seen before (the same contact in another collection) is skipped.
pub fn load(dir: &Path) -> Vec<Card> {
    let mut seen = std::collections::HashSet::new();
    let mut cards: Vec<Card> = files(dir)
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            blocks(&text).into_iter().enumerate().filter_map(|(i, r)| parse_card(&text[r], path, i)).collect::<Vec<_>>()
        })
        .filter(|c| c.uid.as_ref().is_none_or(|u| seen.insert(u.clone())))
        .collect();
    cards.sort_by_key(|c| (c.name.to_lowercase(), c.path.clone(), c.index));
    cards
}

/// The card's text with its name, numbers and e-mails set and every other line of `old` kept.
pub fn render(old: Option<&str>, uid: &str, name: &str, phones: &[(Kind, String)], emails: &[String]) -> String {
    let mut ours = vec![format!("FN:{}", escape(name))];
    let mut words: Vec<&str> = name.split_whitespace().collect();
    let family = if words.len() > 1 { words.pop().unwrap_or("") } else { "" };
    ours.push(format!("N:{};{};;;", escape(family), escape(&words.join(" "))));
    ours.extend(phones.iter().map(|(k, n)| format!("TEL;TYPE={}:{}", k.vcard(), escape(n))));
    ours.extend(emails.iter().map(|e| format!("EMAIL:{}", escape(e))));
    let mut lines = vec!["BEGIN:VCARD".to_string()];
    let mut kept = vec![];
    let mut version = "3.0".to_string();
    let mut has_uid = false;
    for line in unfold(old.unwrap_or("")) {
        let Some((key, _, value)) = property(&line) else { continue };
        match key.as_str() {
            "BEGIN" | "END" | "FN" | "N" | "TEL" | "EMAIL" => {}
            "VERSION" => version = value.trim().to_string(),
            _ => {
                has_uid |= key == "UID";
                kept.push(line);
            }
        }
    }
    lines.push(format!("VERSION:{version}"));
    if !has_uid {
        lines.push(format!("UID:{uid}"));
    }
    lines.extend(kept);
    lines.extend(ours);
    lines.push("END:VCARD".into());
    lines.join("\r\n") + "\r\n"
}

pub fn new_uid() -> String {
    let t = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("tetris-{t:x}-{:x}", std::process::id())
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("vcf.tmp~");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Saves a contact: over `card` when editing, else as a new file in `dir`. Gives the file written.
pub fn save(dir: &Path, card: Option<&Card>, name: &str, phones: &[(Kind, String)], emails: &[String]) -> std::io::Result<PathBuf> {
    match card {
        None => {
            let uid = new_uid();
            let path = dir.join(format!("{uid}.vcf"));
            write_atomic(&path, &render(None, &uid, name, phones, emails))?;
            Ok(path)
        }
        Some(c) => {
            let text = std::fs::read_to_string(&c.path)?;
            let r = blocks(&text).get(c.index).cloned().ok_or_else(|| std::io::Error::other("the card moved"))?;
            let uid = c.uid.clone().unwrap_or_else(new_uid);
            let card = render(Some(&text[r.clone()]), &uid, name, phones, emails);
            write_atomic(&c.path, &format!("{}{card}{}", &text[..r.start], &text[r.end..]))?;
            Ok(c.path.clone())
        }
    }
}

/// Deletes a contact: its file goes to the trash; a card sharing a file with others is cut out of it.
pub fn delete(card: &Card) -> std::io::Result<()> {
    let text = std::fs::read_to_string(&card.path)?;
    let all = blocks(&text);
    if all.len() <= 1 {
        return trash_in(&card.path, &home().join(".local/share/Trash"), now());
    }
    // shortcut: a card cut from a shared file is not kept in the trash; fine while phone-made cards have files of their own.
    let r = all.get(card.index).cloned().ok_or_else(|| std::io::Error::other("the card moved"))?;
    write_atomic(&card.path, &format!("{}{}", &text[..r.start], &text[r.end..]))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Moves `path` into the freedesktop trash at `trash`, with the info file that puts it back.
fn trash_in(path: &Path, trash: &Path, at: i64) -> std::io::Result<()> {
    let (files, info) = (trash.join("files"), trash.join("info"));
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let stem = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let free = (1..)
        .map(|n| if n == 1 { stem.clone() } else { format!("{n}.{stem}") })
        .find(|n| !files.join(n).exists() && !info.join(format!("{n}.trashinfo")).exists())
        .unwrap();
    let deleted = jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default();
    let original: String = std::path::absolute(path)?
        .to_string_lossy()
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    std::fs::write(info.join(format!("{free}.trashinfo")), format!("[Trash Info]\nPath={original}\nDeletionDate={deleted}\n"))?;
    std::fs::rename(path, files.join(&free))
}

/// Up to two letters for the avatar: the first of the first and last word.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| w.chars().next().is_some_and(char::is_alphanumeric)).collect();
    let first = |w: &&str| w.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    match words.as_slice() {
        [] => "#".into(),
        [one] => first(one),
        [a, .., b] => first(a) + &first(b),
    }
}

/// The list's section: the name's first letter, or # for anything else.
pub fn letter(name: &str) -> String {
    match name.chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().collect(),
        _ => "#".into(),
    }
}

/// Whether every word of `query` is in the name, or its digits are in a number.
pub fn matches(card: &Card, query: &str) -> bool {
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    let name = card.name.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| name.contains(w))
        || (digits.len() >= 3 && card.phones.iter().any(|(_, n)| n.chars().filter(char::is_ascii_digit).collect::<String>().contains(&digits)))
        || card.emails.iter().any(|e| e.to_lowercase().contains(&query.to_lowercase().trim().to_string()))
}

pub fn selftest() {
    assert_eq!(initials("Ada  Lovelace King"), "AK");
    assert_eq!(initials("bob"), "B");
    assert_eq!(initials(""), "#");
    assert_eq!(letter("émile"), "É");
    assert_eq!(letter("+49 30"), "#");
    assert_eq!(Kind::Other.next(), Kind::Mobile);
    let (p, s, v) = property("item1.TEL;TYPE=\"cell,voice\":+49 151").unwrap();
    assert_eq!((p.as_str(), s.contains("CELL"), v), ("TEL", true, "+49 151"));

    let dir = std::env::temp_dir().join(format!("tetris-contacts-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // A file from elsewhere with two cards, folded lines, N only, a photo line to keep.
    let other = "BEGIN:VCARD\r\nVERSION:4.0\r\nUID:x-1\r\nN:Lovelace;Ada;;;\r\nTEL;TYPE=cell:+44 20\r\n 7946 0000\r\nPHOTO:data:abc\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:3.0\r\nFN:Zed\\, Z\r\nTEL;HOME:555\r\nEMAIL:z@x.org\r\nEND:VCARD\r\n";
    std::fs::create_dir_all(dir.join("coll")).unwrap();
    std::fs::write(dir.join("coll/all.vcf"), other).unwrap();
    let new = save(&dir, None, "Bob Builder", &[(Kind::Work, "030 123".into())], &[]).unwrap();
    let cards = load(&dir);
    let names: Vec<&str> = cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Ada Lovelace", "Bob Builder", "Zed, Z"]);
    assert_eq!(cards[0].phones, [(Kind::Mobile, "+44 207946 0000".to_string())]);
    assert_eq!(cards[2].emails, ["z@x.org"]);
    assert!(matches(&cards[0], "ada") && matches(&cards[0], "7946") && !matches(&cards[0], "bob"));
    // Editing the first card of the shared file keeps its photo, UID and version and leaves Zed alone.
    save(&dir, Some(&cards[0]), "Ada King", &[(Kind::Home, "1; 2".into())], &["a@k.uk".into()]).unwrap();
    let text = std::fs::read_to_string(dir.join("coll/all.vcf")).unwrap();
    assert!(text.contains("PHOTO:data:abc") && text.contains("UID:x-1") && text.contains("VERSION:4.0"));
    assert!(text.contains("FN:Ada King\r\nN:King;Ada;;;\r\nTEL;TYPE=HOME:1\\; 2\r\nEMAIL:a@k.uk\r\nEND:VCARD"));
    assert!(text.ends_with("FN:Zed\\, Z\r\nTEL;HOME:555\r\nEMAIL:z@x.org\r\nEND:VCARD\r\n"));
    let cards = load(&dir);
    assert_eq!(cards[0].name, "Ada King");
    assert_eq!(cards[0].phones, [(Kind::Home, "1; 2".to_string())]);
    // Deleting: cut from the shared file; a file of its own goes to the trash.
    delete(&cards[2]).unwrap();
    assert_eq!(blocks(&std::fs::read_to_string(dir.join("coll/all.vcf")).unwrap()).len(), 1);
    trash_in(&new, &dir.join("Trash"), now()).unwrap();
    assert!(!new.exists() && dir.join("Trash/files").join(new.file_name().unwrap()).exists());
    assert_eq!(load(&dir).len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
