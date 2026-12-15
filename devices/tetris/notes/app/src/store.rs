//! Notes are plain text files in ~/Documents/Notes (.md or .txt, any made elsewhere too); the first line is the
//! title. Which are pinned is kept by file name in ~/.config/tetris-notes/pinned.json. Deleting moves a note to
//! the trash (~/.local/share/Trash, as file managers do), so it can be brought back.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    pub text: String,
    /// Seconds since 1970.
    pub modified: i64,
    pub pinned: bool,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

pub fn notes_dir() -> PathBuf {
    home().join("Documents/Notes")
}

fn pinned_path() -> PathBuf {
    home().join(".config/tetris-notes/pinned.json")
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn load_pinned() -> Vec<String> {
    std::fs::read_to_string(pinned_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .map_or_else(Vec::new, |a| a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect())
}

pub fn save_pinned(names: &[String]) -> std::io::Result<()> {
    write_atomic(&pinned_path(), &serde_json::to_string_pretty(names).unwrap_or_default())
}

pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The notes in `dir`, pinned first, then the latest changed first.
pub fn load(dir: &Path, pinned: &[String]) -> Vec<Note> {
    let mut notes: Vec<Note> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md" || x == "txt") && p.is_file())
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            let modified = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let pinned = pinned.contains(&name(&path));
            Some(Note { path, text, modified, pinned })
        })
        .collect();
    notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.modified.cmp(&a.modified)).then(a.path.cmp(&b.path)));
    notes
}

/// The first line with text, without Markdown's heading marks.
pub fn title(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.trim_start_matches('#').trim().chars().take(80).collect()
}

/// The lines after the title, run together.
pub fn preview(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.next();
    lines.collect::<Vec<_>>().join("  ").chars().take(160).collect()
}

/// A file name for a new note from its time, "2026-12-15 18.22.05.md", with "-2" and on if taken.
pub fn new_path(dir: &Path, at: i64) -> PathBuf {
    let stamp = jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H.%M.%S").to_string())
        .unwrap_or_else(|_| at.to_string());
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{stamp}.md") } else { format!("{stamp}-{n}.md") }))
        .find(|p| !p.exists())
        .unwrap()
}

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Moves `path` to the trash in `trash` (normally ~/.local/share/Trash) with the note file managers read to put it back.
pub fn trash_in(path: &Path, trash: &Path, at: i64) -> std::io::Result<()> {
    let (files, info) = (trash.join("files"), trash.join("info"));
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let stem = name(path);
    let free = (1..)
        .map(|n| if n == 1 { stem.clone() } else { format!("{n}.{stem}") })
        .find(|n| !files.join(n).exists() && !info.join(format!("{n}.trashinfo")).exists())
        .unwrap();
    let deleted = jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default();
    let original = std::path::absolute(path)?;
    std::fs::write(
        info.join(format!("{free}.trashinfo")),
        format!("[Trash Info]\nPath={}\nDeletionDate={deleted}\n", encode_path(&original.to_string_lossy())),
    )?;
    std::fs::rename(path, files.join(&free))
}

pub fn trash(path: &Path) -> std::io::Result<()> {
    trash_in(path, &home().join(".local/share/Trash"), now())
}

/// The trash spec's URL escaping of a path: `/` stays.
fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// When a note was changed, as the list shows it: "18:20" today, "Yesterday", "12 Dec", "12 Dec 2025".
pub fn when(modified: i64, now: i64) -> String {
    let tz = jiff::tz::TimeZone::system();
    let (Ok(at), Ok(today)) = (jiff::Timestamp::from_second(modified), jiff::Timestamp::from_second(now)) else {
        return String::new();
    };
    let (at, today) = (at.to_zoned(tz.clone()), today.to_zoned(tz));
    let days = (today.date() - at.date()).get_days();
    if days == 0 {
        at.strftime("%H:%M").to_string()
    } else if days == 1 {
        "Yesterday".into()
    } else if at.year() == today.year() {
        at.strftime("%-d %b").to_string()
    } else {
        at.strftime("%-d %b %Y").to_string()
    }
}

/// Whether every word of `query` is in the note, case aside.
pub fn matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| text.contains(w))
}

pub fn selftest() {
    assert_eq!(title("\n  # Shopping \nmilk\n\neggs"), "Shopping");
    assert_eq!(preview("\n  # Shopping \nmilk\n\neggs"), "milk  eggs");
    assert_eq!(title(""), "");
    assert_eq!(preview("one line"), "");
    assert!(matches("Buy Milk and eggs", "milk EGGS") && !matches("Buy milk", "bread"));
    assert_eq!(encode_path("/home/a b/ä.md"), "/home/a%20b/%C3%A4.md");
    let now = jiff::civil::date(2026, 12, 15)
        .at(18, 20, 0, 0)
        .to_zoned(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_second();
    assert_eq!(when(now - 60, now), "18:19");
    assert_eq!(when(now - 86_400, now), "Yesterday");
    assert_eq!(when(now - 5 * 86_400, now), "10 Dec");
    assert_eq!(when(now - 400 * 86_400, now), "10 Nov 2025");

    let dir = std::env::temp_dir().join(format!("tetris-notes-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let notes = dir.join("Notes");
    let a = new_path(&notes, now);
    write_atomic(&a, "First\nbody").unwrap();
    let b = new_path(&notes, now);
    assert_ne!(a, b);
    assert!(name(&b).ends_with("-2.md"));
    write_atomic(&b, "Second").unwrap();
    std::fs::write(notes.join("other.png"), "x").unwrap();
    let listed = load(&notes, &[name(&a)]);
    assert_eq!(listed.len(), 2);
    assert!(listed[0].pinned && listed[0].path == a);
    trash_in(&a, &dir.join("Trash"), now).unwrap();
    trash_in(&b, &dir.join("Trash"), now).unwrap();
    assert!(!a.exists() && dir.join("Trash/files").join(name(&a)).exists());
    let info = std::fs::read_to_string(dir.join("Trash/info").join(format!("{}.trashinfo", name(&a)))).unwrap();
    assert!(info.starts_with("[Trash Info]\nPath=/") && info.contains("DeletionDate=2026-12-15T18:20:00"));
    assert!(load(&notes, &[]).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}
