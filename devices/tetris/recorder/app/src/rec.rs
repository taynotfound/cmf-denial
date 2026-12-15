//! Recordings are Opus in Ogg files in ~/Music/Recordings. Recording runs PipeWire's pw-record (the default
//! source, 48 kHz mono) into this app, which measures the level and passes the sound on to ffmpeg's Opus encoder
//! (or drops it while paused), so the file grows as you speak. Playing runs pw-play. Deleting moves a recording
//! to the trash (~/.local/share/Trash, as file managers do).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const RATE: u64 = 48_000;
/// Levels kept for the meter, one every 50 ms.
pub const LEVELS: usize = 64;

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

pub fn dir() -> PathBuf {
    home().join("Music/Recordings")
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub path: PathBuf,
    /// Seconds since 1970, when it was made.
    pub made: i64,
    pub seconds: f64,
}

/// The recordings in `dir`, the latest first.
pub fn load(dir: &Path) -> Vec<Recording> {
    let mut all: Vec<Recording> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ogg" || x == "opus") && p.is_file())
        .map(|path| {
            let made = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let seconds = std::fs::read(&path).ok().and_then(|b| ogg_seconds(&b)).unwrap_or(0.);
            Recording { path, made, seconds }
        })
        .collect();
    all.sort_by(|a, b| b.made.cmp(&a.made).then(b.path.cmp(&a.path)));
    all
}

/// An Ogg Opus file's length: the last page's granule position less the pre-skip, at 48 kHz.
pub fn ogg_seconds(bytes: &[u8]) -> Option<f64> {
    let head = bytes.windows(8).position(|w| w == b"OpusHead")?;
    let pre_skip = u16::from_le_bytes(bytes.get(head + 10..head + 12)?.try_into().ok()?) as i64;
    let last = bytes.windows(4).rposition(|w| w == b"OggS")?;
    let granule = i64::from_le_bytes(bytes.get(last + 6..last + 14)?.try_into().ok()?);
    (granule >= 0).then(|| (granule - pre_skip).max(0) as f64 / RATE as f64)
}

/// "0:42", "12:05", "1:02:03".
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The name a recording is shown by: its time, as the list says it ("Today 18:55", "Yesterday 09:10", "12 Dec 18:55").
pub fn when(made: i64, now: i64) -> String {
    let tz = jiff::tz::TimeZone::system();
    let (Ok(at), Ok(today)) = (jiff::Timestamp::from_second(made), jiff::Timestamp::from_second(now)) else {
        return String::new();
    };
    let (at, today) = (at.to_zoned(tz.clone()), today.to_zoned(tz));
    let time = at.strftime("%H:%M");
    match (today.date() - at.date()).get_days() {
        0 => format!("Today {time}"),
        1 => format!("Yesterday {time}"),
        _ if at.year() == today.year() => at.strftime("%-d %b %H:%M").to_string(),
        _ => at.strftime("%-d %b %Y").to_string(),
    }
}

/// A file name for a new recording, "Recording 2026-12-15 18.55.02.ogg", with "-2" and on if taken.
pub fn new_path(dir: &Path, at: i64) -> PathBuf {
    let stamp = jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H.%M.%S").to_string())
        .unwrap_or_else(|_| at.to_string());
    (1..)
        .map(|n| dir.join(if n == 1 { format!("Recording {stamp}.ogg") } else { format!("Recording {stamp}-{n}.ogg") }))
        .find(|p| !p.exists())
        .unwrap()
}

/// How loud a block of 16-bit samples is (RMS), 0 at −60 dB or less to 1 at −15 dB or more: a quiet room
/// (about −53 dB here) barely shows, speech near the phone fills about half.
pub fn level(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.;
    }
    let rms = (samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt() / 32768.;
    if rms <= 0. { 0. } else { ((20. * rms.log10() as f32 + 60.) / 45.).clamp(0., 1.) }
}

#[derive(Default)]
struct Shared {
    levels: Vec<f32>,
    /// Samples written to the file.
    samples: u64,
    paused: bool,
    /// The microphone stopped (pw-record ended).
    ended: bool,
}

/// A recording being made.
pub struct Session {
    pub path: PathBuf,
    capture: Child,
    shared: Arc<Mutex<Shared>>,
    pump: Option<std::thread::JoinHandle<Option<Child>>>,
}

impl Session {
    pub fn start(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = new_path(dir, now());
        let mut encoder = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-f", "s16le", "-ar", "48000", "-ac", "1", "-i", "pipe:0"])
            .args(["-c:a", "libopus", "-b:a", "48k", "-application", "voip", "-f", "ogg", "-flush_packets", "1"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let mut capture = match Command::new("pw-record")
            // --raw: without it pw-record writes a Sun/AU file (big-endian, with a header) to stdout.
            .args(["--raw", "--rate", "48000", "--channels", "1", "--format", "s16", "--media-role", "Production", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = encoder.kill();
                let _ = std::fs::remove_file(&path);
                return Err(format!("pw-record: {e}"));
            }
        };
        let mut from = capture.stdout.take().unwrap();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let s = shared.clone();
        let pump = std::thread::spawn(move || {
            let mut to = encoder.stdin.take();
            let mut block = vec![0u8; (RATE / 20) as usize * 2];
            loop {
                if from.read_exact(&mut block).is_err() {
                    break;
                }
                let samples: Vec<i16> = block.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                let mut st = s.lock().unwrap();
                let paused = st.paused;
                st.levels.push(if paused { 0. } else { level(&samples) });
                if st.levels.len() > LEVELS {
                    st.levels.remove(0);
                }
                if !paused {
                    st.samples += samples.len() as u64;
                    drop(st);
                    if to.as_mut().is_some_and(|t| t.write_all(&block).is_err()) {
                        to = None;
                    }
                }
            }
            s.lock().unwrap().ended = true;
            drop(to); // ffmpeg sees the end and finishes the file
            Some(encoder)
        });
        Ok(Self { path, capture, shared, pump: Some(pump) })
    }

    pub fn seconds(&self) -> f64 {
        self.shared.lock().unwrap().samples as f64 / RATE as f64
    }

    pub fn levels(&self) -> Vec<f32> {
        self.shared.lock().unwrap().levels.clone()
    }

    pub fn paused(&self) -> bool {
        self.shared.lock().unwrap().paused
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.lock().unwrap().paused = paused;
    }

    /// The microphone went away (pw-record ended by itself).
    pub fn ended(&self) -> bool {
        self.shared.lock().unwrap().ended
    }

    /// Ends the recording and waits for the file to be finished. A recording under half a second is not kept.
    pub fn stop(mut self) -> Option<PathBuf> {
        let _ = self.capture.kill();
        let _ = self.capture.wait();
        if let Some(mut encoder) = self.pump.take().and_then(|p| p.join().ok()).flatten() {
            let _ = encoder.wait();
        }
        if self.seconds() < 0.5 {
            let _ = std::fs::remove_file(&self.path);
            return None;
        }
        Some(self.path.clone())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.pump.is_some() {
            let _ = self.capture.kill();
            let _ = self.capture.wait();
            if let Some(mut encoder) = self.pump.take().and_then(|p| p.join().ok()).flatten() {
                let _ = encoder.wait();
            }
        }
    }
}

/// A recording playing through pw-play; pausing stops the process where it is (SIGSTOP).
pub struct Player {
    pub path: PathBuf,
    child: Child,
    /// Time played before the last resume.
    before: Duration,
    /// Since when it has been playing, None while paused.
    since: Option<Instant>,
}

fn signal(child: &Child, which: &str) {
    let _ = Command::new("kill").args([which, &child.id().to_string()]).status();
}

impl Player {
    pub fn start(path: &Path) -> Result<Self, String> {
        let child = Command::new("pw-play")
            .args(["--media-role", "Music"])
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("pw-play: {e}"))?;
        Ok(Self { path: path.to_path_buf(), child, before: Duration::ZERO, since: Some(Instant::now()) })
    }

    pub fn seconds(&self) -> f64 {
        (self.before + self.since.map_or(Duration::ZERO, |s| s.elapsed())).as_secs_f64()
    }

    pub fn paused(&self) -> bool {
        self.since.is_none()
    }

    pub fn toggle(&mut self) {
        match self.since.take() {
            Some(s) => {
                self.before += s.elapsed();
                signal(&self.child, "-STOP");
            }
            None => {
                signal(&self.child, "-CONT");
                self.since = Some(Instant::now());
            }
        }
    }

    /// Played to the end.
    pub fn done(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        signal(&self.child, "-CONT");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Moves `path` to the trash in `trash` with the note file managers read to put it back.
pub fn trash_in(path: &Path, trash: &Path, at: i64) -> std::io::Result<()> {
    let (files, info) = (trash.join("files"), trash.join("info"));
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let free = (1..)
        .map(|n| if n == 1 { name.clone() } else { format!("{n}.{name}") })
        .find(|n| !files.join(n).exists() && !info.join(format!("{n}.trashinfo")).exists())
        .unwrap();
    let deleted = jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default();
    let original = std::path::absolute(path)?.to_string_lossy().into_owned();
    let encoded: String = original
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    std::fs::write(info.join(format!("{free}.trashinfo")), format!("[Trash Info]\nPath={encoded}\nDeletionDate={deleted}\n"))?;
    std::fs::rename(path, files.join(&free))
}

/// Where tetris-transcribe writes a recording's transcript: beside it, .txt for the extension.
pub fn transcript_path(audio: &Path) -> PathBuf {
    audio.with_extension("txt")
}

pub fn trash(path: &Path) -> std::io::Result<()> {
    trash_in(path, &home().join(".local/share/Trash"), now())
}

pub fn selftest() {
    assert_eq!(clock(0.), "0:00");
    assert_eq!(clock(42.9), "0:42");
    assert_eq!(clock(725.), "12:05");
    assert_eq!(clock(3723.), "1:02:03");
    assert_eq!(level(&[0, 0]), 0.);
    assert_eq!(level(&[i16::MIN]), 1.);
    assert!((level(&[3277, -3277]) - 0.889).abs() < 0.01); // −20 dB
    // A made-up Ogg Opus file: OpusHead with a pre-skip of 312, then a last page at granule 48 312 + 4 800.
    let mut ogg = b"OggS\0\x02".to_vec();
    ogg.extend(0i64.to_le_bytes());
    ogg.extend(b"....OpusHead\x01\x01");
    ogg.extend(312u16.to_le_bytes());
    ogg.extend(b"OggS\0\x04");
    ogg.extend((48_312i64 + 4_800).to_le_bytes());
    ogg.extend(b"rest");
    assert_eq!(ogg_seconds(&ogg), Some(1.1));
    assert_eq!(ogg_seconds(b"not ogg"), None);
    let at = jiff::civil::date(2026, 12, 15)
        .at(18, 55, 2, 0)
        .to_zoned(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_second();
    assert_eq!(when(at, at + 60), "Today 18:55");
    assert_eq!(when(at - 86_400, at), "Yesterday 18:55");
    assert_eq!(when(at - 5 * 86_400, at), "10 Dec 18:55");
    let dir = std::env::temp_dir().join(format!("tetris-recorder-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let a = new_path(&dir, at);
    assert!(a.ends_with("Recording 2026-12-15 18.55.02.ogg"));
    std::fs::write(&a, &ogg).unwrap();
    let b = new_path(&dir, at);
    assert!(b.to_string_lossy().ends_with("-2.ogg"));
    std::fs::write(dir.join("other.txt"), "x").unwrap();
    let all = load(&dir);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].seconds, 1.1);
    trash_in(&a, &dir.join("Trash"), at).unwrap();
    assert!(!a.exists() && dir.join("Trash/files").join(a.file_name().unwrap()).exists());
    let info = std::fs::read_to_string(dir.join("Trash/info/Recording 2026-12-15 18.55.02.ogg.trashinfo")).unwrap();
    assert!(info.contains("Recording%202026-12-15%2018.55.02.ogg") && info.contains("DeletionDate=2026-12-15T18:55:02"));
    std::fs::remove_dir_all(&dir).unwrap();
}
