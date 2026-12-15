//! Listening: pw-record streams 16 kHz mono, a loudness gate finds where speech starts and ends (it stops by itself
//! after 1.2 s of quiet), and whisper.cpp (the Recorder's model in /opt/tetris-transcribe) writes it down, all on
//! the phone.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_channel::{Receiver, Sender};

const WHISPER: &str = "/opt/tetris-transcribe/whisper-cli";
const MODEL: &str = "/opt/tetris-transcribe/models/ggml-small-q8_0.bin";
const RATE: usize = 16000;
/// One loudness step: 100 ms.
const CHUNK: usize = RATE / 10;

#[derive(Debug)]
pub enum Heard {
    /// Loudness 0..1, ten times a second while listening.
    Level(f32),
    /// Speech ended; whisper is writing it down.
    Writing,
    /// The words, empty when nothing was said.
    Text(Result<String, String>),
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into())).join("tetris-assistant-voice.wav")
}

/// Decides, per 100 ms of sound, whether someone is speaking and when they finished.
pub struct Gate {
    noise: f32,
    loud: usize,
    quiet: usize,
    pub started: bool,
    chunks: usize,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Go,
    /// Speech then 1.2 s of quiet.
    Finished,
    /// 7 s without speech.
    Nothing,
}

impl Gate {
    pub fn new() -> Self {
        Gate { noise: 0., loud: 0, quiet: 0, started: false, chunks: 0 }
    }

    pub fn step(&mut self, rms: f32) -> Step {
        self.chunks += 1;
        if self.chunks <= 3 {
            // The first 300 ms set the room's noise floor.
            self.noise = self.noise.max(rms);
            return Step::Go;
        }
        let speech = rms > (self.noise * 2.5).max(250.);
        if speech {
            self.loud += 1;
            self.quiet = 0;
            if self.loud >= 2 {
                self.started = true;
            }
        } else {
            self.loud = 0;
            self.quiet += 1;
            self.noise = self.noise * 0.95 + rms * 0.05;
        }
        match () {
            _ if self.started && self.quiet >= 12 => Step::Finished,
            _ if !self.started && self.chunks >= 70 => Step::Nothing,
            _ if self.chunks >= 300 => Step::Finished,
            _ => Step::Go,
        }
    }
}

fn wav(samples: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + samples.len());
    let n = samples.len() as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + n).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&(RATE as u32).to_le_bytes());
    out.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(samples);
    out
}

/// Starts listening on a thread. Setting the returned flag ends listening now (the mic button), keeping what was
/// said so far.
pub fn listen() -> (Arc<AtomicBool>, Receiver<Heard>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = async_channel::unbounded();
    let flag = stop.clone();
    std::thread::spawn(move || {
        let result = record(&flag, &tx);
        let _ = tx.send_blocking(Heard::Text(result));
    });
    (stop, rx)
}

fn record(stop: &AtomicBool, tx: &Sender<Heard>) -> Result<String, String> {
    let mut child = Command::new("pw-record")
        .args(["--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "--media-role", "Communication", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("pw-record: {e}"))?;
    let mut from = child.stdout.take().unwrap();
    let mut all = Vec::new();
    let mut block = vec![0u8; CHUNK * 2];
    let mut gate = Gate::new();
    let mut said = false;
    while !stop.load(Ordering::Relaxed) {
        if from.read_exact(&mut block).is_err() {
            break;
        }
        let samples: Vec<f32> = block.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32).collect();
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        let _ = tx.send_blocking(Heard::Level((rms / 4000.).min(1.)));
        all.extend_from_slice(&block);
        match gate.step(rms) {
            Step::Go => {}
            Step::Finished => {
                said = true;
                break;
            }
            Step::Nothing => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    // Stopped by hand: whatever was recorded counts.
    if !said && !gate.started && !stop.load(Ordering::Relaxed) {
        return Ok(String::new());
    }
    let _ = tx.send_blocking(Heard::Writing);
    let path = file();
    std::fs::write(&path, wav(&all)).map_err(|e| e.to_string())?;
    let out = Command::new(WHISPER)
        .args(["-m", MODEL, "-t", "4", "-l", "auto", "-nt", "-np", "-f"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("whisper: {e}"))?;
    let _ = std::fs::remove_file(&path);
    if !out.status.success() {
        return Err("Could not understand the recording".into());
    }
    Ok(clean(&String::from_utf8_lossy(&out.stdout)))
}

/// Words whisper puts in for silence or noise.
fn clean(text: &str) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim();
    if t.is_empty() || (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('(') && t.ends_with(')')) {
        return String::new();
    }
    t.to_string()
}

pub fn selftest() {
    assert_eq!(clean("  Turn the\n torch on. "), "Turn the torch on.");
    assert_eq!(clean(" [BLANK_AUDIO]\n"), "");
    assert_eq!(clean("(music)"), "");
    // Quiet room, a word, then quiet: finishes 1.2 s after the word.
    let mut g = Gate::new();
    let mut steps = vec![];
    for rms in [100., 120., 90., 110., 3000., 3500., 2800., 100.].into_iter().chain([100.; 11]) {
        steps.push(g.step(rms));
    }
    assert_eq!(steps.last(), Some(&Step::Finished));
    assert!(steps[..steps.len() - 1].iter().all(|s| *s == Step::Go));
    // Nothing said for 7 s.
    let mut g = Gate::new();
    assert!((0..70).map(|_| g.step(100.)).any(|s| s == Step::Nothing));
    assert_eq!(wav(&[0, 0]).len(), 46);
}
