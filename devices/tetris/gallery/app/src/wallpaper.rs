//! Set as wallpaper: the same files and settings Denial's Settings writes (apps/settings/src/wallpaper.rs and
//! settings/wallpapers.rs), so its Wallpaper page shows the choice afterwards.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    /// Home: Denial draws the picture (Home clock (CMF) > Wallpaper: Picture).
    Home,
    /// The lock screen, with the depth cut-out.
    Lock,
    /// The lock screen, and home shows the lock photo (Wallpaper: Lock photo).
    Both,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// One request to deniald's control socket, as Settings sends it.
fn call(method: &str, params: Option<Value>) -> Result<Value, String> {
    let socket = std::env::var_os("DENIAL_SOCKET").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join("denial/control.sock")
    });
    let mut stream = UnixStream::connect(&socket).map_err(|e| format!("Denial is not reachable: {e}"))?;
    let mut request = json!({"version": 1, "id": 1, "method": method});
    if let Some(params) = params {
        request["params"] = params;
    }
    let mut line = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    line.push(b'\n');
    stream.write_all(&line).map_err(|e| e.to_string())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).map_err(|e| e.to_string())?;
    let mut answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    if answer["ok"] == true {
        Ok(answer["result"].take())
    } else {
        Err(answer["error"]["message"].as_str().or(answer["error"]["code"].as_str()).unwrap_or("refused").to_owned())
    }
}

fn put(document: &mut Value, path: &str, value: Value) {
    let target = path.split('.').fold(document, |value, key| {
        if !value.is_object() {
            *value = json!({});
        }
        &mut value[key]
    });
    *target = value;
}

/// Home clock (CMF) > Wallpaper: plugin options are flat keys under `plugins`.
fn plugin(document: &mut Value, wallpaper: &str) {
    if !document["plugins"].is_object() {
        document["plugins"] = json!({});
    }
    document["plugins"]["tetris_home.wallpaper"] = json!(wallpaper);
}

/// Changes Denial's settings document, again on a fresh copy when another change got there first.
fn edit(change: impl Fn(&mut Value)) -> Result<(), String> {
    for _ in 0..3 {
        let read = call("settings.document.get", None)?;
        let mut document: Value =
            serde_json::from_str(read["document"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
        change(&mut document);
        let document = serde_json::to_string(&document).map_err(|e| e.to_string())?;
        match call("settings.document.apply", Some(json!({"expected_revision": read["revision"], "document": document}))) {
            Err(e) if e.contains("conflict") => continue,
            done => return done.map(drop),
        }
    }
    Err("the settings kept changing".into())
}

/// The picture in ~/Pictures/Wallpapers, copied there unless it already is, so Settings lists it.
fn keep(picture: &Path) -> Result<PathBuf, String> {
    let folder = home().join("Pictures/Wallpapers");
    if picture.parent() == Some(folder.as_path()) {
        return Ok(picture.to_path_buf());
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let name = picture.file_name().ok_or("no file name")?;
    let kept = folder.join(name);
    if !kept.exists() {
        std::fs::copy(picture, &kept).map_err(|e| format!("Could not copy it: {e}"))?;
    }
    Ok(kept)
}

/// Denial's home wallpaper file (~/.local/state/denial/wallpaper), the picture centred and unzoomed.
fn write_home(resource: &str) -> Result<(), String> {
    let path = home().join(".local/state/denial/wallpaper");
    let mut state = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({"version": 5}));
    state["all"] = json!(resource);
    if let Some(outputs) = state["outputs"].as_object_mut() {
        outputs.clear();
    }
    state["alignmentX"] = json!(0.0);
    state["alignmentY"] = json!(0.0);
    state["horizontalAlignment"] = json!("center");
    state["verticalAlignment"] = json!("center");
    state["zoom"] = json!(1.0);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, serde_json::to_vec(&state).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&temporary, &path).map_err(|e| e.to_string())
}

/// The lock screen's depth mask, at the lowest priority; it runs on after the Gallery closes.
fn make_depth(file: &Path) {
    if let Ok(mut child) = Command::new("nice")
        .args(["-n", "19", "wallpaper-depth", "mask"])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || child.wait());
    }
}

/// Sets `picture` as the wallpaper of `target`. Blocks: call it off the UI thread.
pub fn set(picture: &Path, target: Target) -> Result<(), String> {
    let kept = keep(picture)?;
    let resource = format!("file:{}", kept.display());
    if target == Target::Home {
        write_home(&resource)?;
        return edit(|d| plugin(d, "picture"));
    }
    edit(|d| {
        put(d, "lockScreen.wallpaper", json!(resource));
        // false, as on the phone now with the lock photo showing (Settings itself writes true).
        put(d, "lockScreen.useSystemWallpaper", json!(false));
        if target == Target::Both {
            plugin(d, "lock");
        }
    })?;
    make_depth(&kept);
    Ok(())
}
