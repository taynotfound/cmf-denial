//! One turn of the conversation: `claude -p` in stream-json mode, as tay, in an empty folder of its own. Claude may
//! run `tetris-do` (the phone actions) and search and read the web; everything else is denied, as there is nobody
//! to ask in print mode. The conversation is one Claude Code session, kept by id until New chat.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use async_channel::Sender;
use serde_json::Value;

const PROMPT: &str = "/usr/local/share/tetris-assistant/phone.md";

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A new reply paragraph starts.
    TextStart,
    /// More of the reply being written.
    Text(String),
    /// Claude runs something: the command, as it reads.
    Action(String),
    /// The turn ended; the error text if it failed.
    Done(Option<String>),
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/home/tay".into()))
}

/// Where Claude works (nothing in it) and where the session id is kept.
pub fn folder() -> PathBuf {
    home().join(".local/share/tetris-assistant")
}

pub fn saved_session() -> Option<String> {
    std::fs::read_to_string(folder().join("session")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A fresh session id; kept (save_session) once Claude has answered in it.
pub fn new_session() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap_or_default().trim().to_string()
}

/// The models the panel offers, by Claude Code's aliases; the first is the default (quick answers).
pub const MODELS: [(&str, &str); 3] = [("sonnet", "Sonnet"), ("haiku", "Haiku"), ("opus", "Opus")];

/// A small setting kept next to the conversation (the model, whether answers are read aloud).
pub fn setting(name: &str) -> Option<String> {
    std::fs::read_to_string(folder().join(name)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn set_setting(name: &str, value: &str) {
    let _ = std::fs::create_dir_all(folder());
    let _ = std::fs::write(folder().join(name), value);
}

pub fn save_session(id: &str) {
    let _ = std::fs::create_dir_all(folder());
    let _ = std::fs::write(folder().join("session"), id);
}

/// What one line of stream-json output means here; None for the rest.
pub fn parse(line: &str) -> Vec<Event> {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![] };
    match v["type"].as_str() {
        Some("stream_event") => {
            let e = &v["event"];
            match (e["type"].as_str(), e["content_block"]["type"].as_str(), e["delta"]["type"].as_str()) {
                (Some("content_block_start"), Some("text"), _) => vec![Event::TextStart],
                (Some("content_block_delta"), _, Some("text_delta")) => {
                    vec![Event::Text(e["delta"]["text"].as_str().unwrap_or_default().to_string())]
                }
                _ => vec![],
            }
        }
        // Whole messages repeat the streamed text; only the tools they call are new.
        Some("assistant") => v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| {
                let input = &b["input"];
                Event::Action(match b["name"].as_str().unwrap_or("tool") {
                    "Bash" => input["command"].as_str().unwrap_or_default().to_string(),
                    "WebSearch" => format!("Searching: {}", input["query"].as_str().unwrap_or_default()),
                    "WebFetch" => format!("Reading {}", input["url"].as_str().unwrap_or_default()),
                    other => other.to_string(),
                })
            })
            .collect(),
        Some("result") => {
            let failed = v["is_error"].as_bool().unwrap_or(false) || v["subtype"] != "success";
            vec![Event::Done(failed.then(|| v["result"].as_str().unwrap_or("Claude stopped").to_string()))]
        }
        _ => vec![],
    }
}

/// Whether an error asks for signing in.
pub fn needs_login(error: &str) -> bool {
    let e = error.to_lowercase();
    e.contains("login") || e.contains("log in") || e.contains("api key") || e.contains("not logged") || e.contains("authenticat")
}

/// Starts one turn; its events go to `events`, ending with Done. The child is returned so New chat can stop it.
pub fn ask(text: &str, session: &str, resume: bool, model: &str, events: Sender<Event>) -> Result<Child, String> {
    let prompt = std::fs::read_to_string(PROMPT).unwrap_or_default();
    let _ = std::fs::create_dir_all(folder());
    let path = format!("{}:/usr/local/bin:/usr/bin:/bin", home().join(".local/bin").display());
    let mut child = Command::new(home().join(".local/bin/claude"))
        .args(["-p", text, "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args([if resume { "--resume" } else { "--session-id" }, session])
        .args(["--model", model])
        .args(["--append-system-prompt", &prompt])
        .args(["--allowedTools", "Bash(tetris-do:*)", "WebSearch", "WebFetch"])
        .args(["--disallowedTools", "Edit", "Write", "NotebookEdit"])
        .current_dir(folder())
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Claude Code did not start: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut done = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            for e in parse(&line) {
                done |= matches!(e, Event::Done(_));
                let _ = events.send_blocking(e);
            }
        }
        if !done {
            let mut err = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok).take(20) {
                err.push_str(&line);
                err.push('\n');
            }
            let err = err.trim();
            let _ = events.send_blocking(Event::Done(Some(if err.is_empty() { "Claude stopped".into() } else { err.into() })));
        }
    });
    Ok(child)
}

pub fn selftest() {
    let start = r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#;
    assert_eq!(parse(start), vec![Event::TextStart]);
    let delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}}"#;
    assert_eq!(parse(delta), vec![Event::Text("Hi".into())]);
    let tool = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"x"},{"type":"tool_use","name":"Bash","input":{"command":"tetris-do torch on"}}]}}"#;
    assert_eq!(parse(tool), vec![Event::Action("tetris-do torch on".into())]);
    let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"Done"}"#;
    assert_eq!(parse(ok), vec![Event::Done(None)]);
    let bad = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#;
    assert_eq!(parse(bad), vec![Event::Done(Some("Not logged in · Please run /login".into()))]);
    assert!(needs_login("Not logged in · Please run /login") && !needs_login("overloaded"));
    assert_eq!(parse("not json"), vec![]);
}
