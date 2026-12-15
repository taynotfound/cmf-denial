//! Talking back: Piper (/opt/tetris-tts, an English and a German voice) reads the answer as Claude writes it, one
//! sentence at a time into one Piper process whose sound goes straight to one pw-cat. Keeping both open for the
//! whole answer leaves only Piper's own short pause between sentences (a process per sentence loaded the voice
//! each time: a long gap after every full stop).

use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use async_channel::Sender;

const PIPER: &str = "/opt/tetris-tts/piper";
const ENGLISH: &str = "/opt/tetris-tts/voices/en_US-lessac-medium.onnx";
const GERMAN: &str = "/opt/tetris-tts/voices/de_DE-thorsten-medium.onnx";
/// Seconds of quiet Piper puts after each sentence (its default is 0.2).
const PAUSE: &str = "0.12";

/// Whether a reply reads as German.
pub fn german(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase());
    if t.contains(['ä', 'ö', 'ü', 'ß']) {
        return true;
    }
    let words = [" ich ", " ist ", " und ", " nicht ", " die ", " der ", " das ", " du ", " ein ", " eine ", " für ", " mit "];
    words.iter().filter(|w| t.contains(*w)).count() >= 2
}

/// What is read aloud: no markdown marks, no links, one line.
pub fn spoken(text: &str) -> String {
    let t: String = text.chars().filter(|c| !matches!(c, '*' | '`' | '#' | '_' | '|' | '>')).collect();
    t.split_whitespace().filter(|w| !w.starts_with("http")).collect::<Vec<_>>().join(" ")
}

/// Splits finished sentences off the front of `pending`.
pub fn sentences(pending: &mut String) -> Vec<String> {
    let mut out = vec![];
    loop {
        let cut = pending.char_indices().zip(pending.chars().skip(1)).find_map(|((i, c), next)| {
            (matches!(c, '.' | '!' | '?' | ':' | '\n') && next.is_whitespace()).then_some(i + c.len_utf8())
        });
        let Some(cut) = cut.or_else(|| pending.find('\n').map(|i| i + 1)) else { break };
        let s = pending[..cut].trim().to_string();
        pending.replace_range(..cut, "");
        if !s.is_empty() {
            out.push(s);
        }
    }
    out
}

/// One answer being read: Piper's input, and both processes to stop it.
struct Reading {
    input: Option<ChildStdin>,
    piper: Child,
    cat: Child,
    generation: u64,
}

#[derive(Default)]
struct State {
    reading: Option<Reading>,
    generation: u64,
}

#[derive(Clone)]
pub struct Speaker {
    state: Arc<Mutex<State>>,
    /// true when speaking starts, false when it all has been said or was stopped.
    talking: Sender<bool>,
}

fn start(german: bool) -> Option<(Child, Child)> {
    let mut piper = Command::new(PIPER)
        .args(["-m", if german { GERMAN } else { ENGLISH }, "--output_raw", "-q", "--sentence_silence", PAUSE])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = piper.stdout.take()?;
    match Command::new("pw-cat")
        .args(["--playback", "--raw", "--rate", "22050", "--channels", "1", "--format", "s16", "--media-role", "Assistant", "-"])
        .stdin(out)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(cat) => Some((piper, cat)),
        Err(_) => {
            let _ = piper.kill();
            let _ = piper.wait();
            None
        }
    }
}

impl Speaker {
    pub fn new(talking: Sender<bool>) -> Self {
        Speaker { state: Arc::default(), talking }
    }

    /// Reads `text` after what is being read; the first sentence of an answer picks the voice.
    pub fn say(&self, text: &str, german: bool) {
        let text = spoken(text);
        if text.is_empty() {
            return;
        }
        let mut s = self.state.lock().unwrap();
        if s.reading.is_none() {
            let Some((mut piper, cat)) = start(german) else { return };
            let input = piper.stdin.take();
            s.reading = Some(Reading { input, piper, cat, generation: s.generation });
            let _ = self.talking.send_blocking(true);
            let me = self.clone();
            let generation = s.generation;
            std::thread::spawn(move || me.wait(generation));
        }
        if let Some(input) = s.reading.as_mut().and_then(|r| r.input.as_mut()) {
            let _ = writeln!(input, "{text}");
            let _ = input.flush();
        }
    }

    /// The answer is complete: the voice stops once it has read it all.
    pub fn finish(&self) {
        if let Some(r) = self.state.lock().unwrap().reading.as_mut() {
            r.input = None;
        }
    }

    /// Waits for the player to end, outside the lock so stop() can kill it.
    fn wait(&self, generation: u64) {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let mut s = self.state.lock().unwrap();
            let Some(r) = s.reading.as_mut().filter(|r| r.generation == generation) else { return };
            if r.cat.try_wait().ok().flatten().is_none() {
                continue;
            }
            let mut r = s.reading.take().unwrap();
            let _ = r.piper.kill();
            let _ = r.piper.wait();
            drop(s);
            let _ = self.talking.send_blocking(false);
            return;
        }
    }

    pub fn stop(&self) {
        let mut s = self.state.lock().unwrap();
        s.generation += 1;
        if let Some(mut r) = s.reading.take() {
            r.input = None;
            let _ = r.piper.kill();
            let _ = r.cat.kill();
            let _ = (r.piper.wait(), r.cat.wait());
            drop(s);
            let _ = self.talking.send_blocking(false);
        }
    }
}

pub fn selftest() {
    let mut p = String::from("The torch is on. I set a timer for 2.5 min");
    assert_eq!(sentences(&mut p), vec!["The torch is on.".to_string()]);
    assert_eq!(p, " I set a timer for 2.5 min");
    let mut p = String::from("Done!\nNext");
    assert_eq!(sentences(&mut p), vec!["Done!".to_string()]);
    assert!(german("Die Taschenlampe ist an.") && german("Ich habe einen Wecker gestellt und er ist an."));
    assert!(!german("The torch is on and the timer runs."));
    assert_eq!(spoken("**Done**, see https://x.y now"), "Done, see now");
}
