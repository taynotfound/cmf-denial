//! Speaking instead of typing: pw-record takes 16 kHz mono while the mic button is on, whisper.cpp (the Recorder's
//! transcription model in /opt/tetris-transcribe) turns it into text on the phone.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

const WHISPER: &str = "/opt/tetris-transcribe/whisper-cli";
const MODEL: &str = "/opt/tetris-transcribe/models/ggml-small-q8_0.bin";

pub struct Recording {
    child: Child,
    file: PathBuf,
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into())).join("tetris-assistant-voice.wav")
}

pub fn start() -> Result<Recording, String> {
    let file = file();
    let _ = std::fs::remove_file(&file);
    let child = Command::new("pw-record")
        .args(["--rate", "16000", "--channels", "1"])
        .arg(&file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("pw-record: {e}"))?;
    Ok(Recording { child, file })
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

impl Recording {
    /// Stops recording and transcribes; blocks for a few seconds, so call it off the UI thread.
    pub fn finish(mut self) -> Result<String, String> {
        // SIGINT lets pw-record write the WAV header's lengths.
        let _ = Command::new("kill").args(["-INT", &self.child.id().to_string()]).status();
        let _ = self.child.wait();
        let out = Command::new(WHISPER)
            .args(["-m", MODEL, "-t", "4", "-l", "auto", "-nt", "-np", "-f"])
            .arg(&self.file)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("whisper: {e}"))?;
        let _ = std::fs::remove_file(&self.file);
        if !out.status.success() {
            return Err("Could not understand the recording".into());
        }
        Ok(clean(&String::from_utf8_lossy(&out.stdout)))
    }
}

pub fn selftest() {
    assert_eq!(clean("  Turn the\n torch on. "), "Turn the torch on.");
    assert_eq!(clean(" [BLANK_AUDIO]\n"), "");
    assert_eq!(clean("(music)"), "");
}
