//! tetris-privacy: privacy switches for the CMF Phone 1. Each class (camera, microphone, location, cellular,
//! Wi-Fi, Bluetooth) is turned off below userspace permissions: the driver unbound, the radio function powered
//! off or the modem CPU stopped; `switch` (a shell script) does the work for each class and checks the result.
//! A class that is off has a marker in /var/lib/tetris-privacy/off/; the units it feeds do not start while the
//! marker is there, and the daemon applies every "off" again when it starts at boot.
//!
//! D-Bus (system bus): org.tetris.Privacy1 at /org/tetris/Privacy1, interface org.tetris.Privacy1:
//!   properties Camera, Microphone, Location, Cellular, Wifi, Bluetooth (s): "on", "off", "busy" or "error";
//!   Errors (a{ss}): class -> reason of the last failed switch; Set(s class, b on): starts the switch and
//!   returns; the outcome comes as PropertiesChanged (cellular on takes 1-3 minutes).
//! CLI: tetris-privacy daemon | status | set CLASS on|off
use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.tetris.Privacy1";
const PATH: &str = "/org/tetris/Privacy1";
const OFF_DIR: &str = "/var/lib/tetris-privacy/off";
const SWITCH: &str = "/usr/local/lib/tetris-privacy/switch";
/// CLI and marker name, D-Bus property name.
const CLASSES: [(&str, &str); 6] = [
    ("camera", "Camera"),
    ("microphone", "Microphone"),
    ("location", "Location"),
    ("cellular", "Cellular"),
    ("wifi", "Wifi"),
    ("bluetooth", "Bluetooth"),
];

// ---- the microphone controls' lock (ALSA SNDRV_CTL_IOCTL_ELEM_LOCK, held while this daemon runs) ----

#[repr(C)]
struct ElemId {
    numid: u32,
    iface: i32,
    device: u32,
    subdevice: u32,
    name: [u8; 44],
    index: u32,
}
const _: () = assert!(std::mem::size_of::<ElemId>() == 64);
const ELEM_LOCK: std::ffi::c_ulong = 0x4040_5514; // _IOW('U', 0x14, struct snd_ctl_elem_id)
const IFACE_MIXER: i32 = 2;
extern "C" {
    fn ioctl(fd: i32, request: std::ffi::c_ulong, ...) -> i32;
}

/// Open card 0's control device and lock the three mic input switches to it: writes from any other open
/// (amixer, WirePlumber, an app in group audio) fail with EPERM until the file is closed.
fn lock_mics() -> std::io::Result<File> {
    let f = std::fs::OpenOptions::new().read(true).write(true).open("/dev/snd/controlC0")?;
    for i in 0..3 {
        let mut id = ElemId { numid: 0, iface: IFACE_MIXER, device: 0, subdevice: 0, name: [0; 44], index: 0 };
        let name = format!("Mic input {i} Switch");
        id.name[..name.len()].copy_from_slice(name.as_bytes());
        if unsafe { ioctl(f.as_raw_fd(), ELEM_LOCK, &mut id as *mut ElemId) } != 0 {
            let e = std::io::Error::last_os_error();
            return Err(std::io::Error::new(e.kind(), format!("lock {name}: {e}")));
        }
    }
    Ok(f)
}

static MIC_LOCK: Mutex<Option<File>> = Mutex::new(None);

// ---- the switches ----

fn marker(class: &str) -> std::path::PathBuf {
    Path::new(OFF_DIR).join(class)
}

/// Turn one class on or off; Err carries the reason. The marker changes first, so a crash halfway leaves an
/// "off" in force at the next boot and an "on" free to start its units.
fn apply(class: &str, on: bool) -> Result<(), String> {
    if on {
        match std::fs::remove_file(marker(class)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("marker: {e}")),
            _ => {}
        }
    } else {
        std::fs::create_dir_all(OFF_DIR).and_then(|_| std::fs::write(marker(class), b"")).map_err(|e| format!("marker: {e}"))?;
    }
    if class == "microphone" && on {
        MIC_LOCK.lock().unwrap().take(); // closing the control file drops the lock
    }
    let out = Command::new(SWITCH).args([class, if on { "on" } else { "off" }]).output().map_err(|e| format!("{SWITCH}: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or("").to_owned();
        return Err(if why.is_empty() { format!("switch exited {}", out.status) } else { why });
    }
    if class == "microphone" && !on {
        *MIC_LOCK.lock().unwrap() = Some(lock_mics().map_err(|e| e.to_string())?);
    }
    Ok(())
}

// ---- D-Bus ----

struct Privacy {
    state: HashMap<&'static str, String>,
    errors: HashMap<String, String>,
}

fn failed(e: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

impl Privacy {
    fn get(&self, class: &str) -> String {
        self.state.get(class).cloned().unwrap_or_default()
    }

    async fn changed(&self, class: &str, e: &SignalEmitter<'_>) -> zbus::Result<()> {
        match class {
            "camera" => self.camera_changed(e).await,
            "microphone" => self.microphone_changed(e).await,
            "location" => self.location_changed(e).await,
            "cellular" => self.cellular_changed(e).await,
            "wifi" => self.wifi_changed(e).await,
            _ => self.bluetooth_changed(e).await,
        }
    }
}

#[zbus::interface(name = "org.tetris.Privacy1")]
impl Privacy {
    #[zbus(property)]
    fn camera(&self) -> String {
        self.get("camera")
    }
    #[zbus(property)]
    fn microphone(&self) -> String {
        self.get("microphone")
    }
    #[zbus(property)]
    fn location(&self) -> String {
        self.get("location")
    }
    #[zbus(property)]
    fn cellular(&self) -> String {
        self.get("cellular")
    }
    #[zbus(property)]
    fn wifi(&self) -> String {
        self.get("wifi")
    }
    #[zbus(property)]
    fn bluetooth(&self) -> String {
        self.get("bluetooth")
    }
    #[zbus(property)]
    fn errors(&self) -> HashMap<String, String> {
        self.errors.clone()
    }

    /// Start switching `class` on or off; the result arrives as PropertiesChanged.
    async fn set(
        &mut self,
        class: String,
        on: bool,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] e: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let class: &'static str = CLASSES.iter().map(|c| c.0).find(|c| *c == class).ok_or_else(|| failed(format!("no class {class}")))?;
        if self.get(class) == "busy" {
            return Err(failed(format!("{class} is switching")));
        }
        self.state.insert(class, "busy".into());
        self.changed(class, &e).await?;
        let conn = Connection::from(conn.clone());
        std::thread::spawn(move || {
            let result = apply(class, on);
            match &result {
                Ok(()) => eprintln!("tetris-privacy: {class} {}", if on { "on" } else { "off" }),
                Err(why) => eprintln!("tetris-privacy: {class} {}: {why}", if on { "on" } else { "off" }),
            }
            finish(&conn, class, on, result);
        });
        Ok(())
    }
}

/// Record the outcome of a switch and announce it.
fn finish(conn: &Connection, class: &'static str, on: bool, result: Result<(), String>) {
    let r: zbus::Result<()> = zbus::block_on(async {
        let iface = conn.inner().object_server().interface::<_, Privacy>(PATH).await?;
        let mut m = iface.get_mut().await;
        let e = iface.signal_emitter();
        let errors_before = m.errors.clone();
        match result {
            Ok(()) => {
                m.state.insert(class, if on { "on" } else { "off" }.into());
                m.errors.remove(class);
            }
            Err(why) => {
                m.state.insert(class, "error".into());
                m.errors.insert(class.into(), why);
            }
        }
        m.changed(class, e).await?;
        if m.errors != errors_before {
            m.errors_changed(e).await?;
        }
        Ok(())
    });
    if let Err(e) = r {
        eprintln!("tetris-privacy: announce {class}: {e}");
    }
}

fn daemon() -> zbus::Result<()> {
    let mut privacy = Privacy { state: HashMap::new(), errors: HashMap::new() };
    // Boot: put every "off" in force again before the name appears (units ordered after us see it done).
    for (class, _) in CLASSES {
        let off = marker(class).exists();
        let state = if !off {
            "on".to_owned()
        } else {
            match apply(class, false) {
                Ok(()) => "off".to_owned(),
                Err(why) => {
                    eprintln!("tetris-privacy: {class} off at start: {why}");
                    privacy.errors.insert(class.into(), why);
                    "error".to_owned()
                }
            }
        };
        privacy.state.insert(class, state);
    }
    let _conn = zbus::blocking::connection::Builder::system()?.name(NAME)?.serve_at(PATH, privacy)?.build()?;
    let off: Vec<&str> = CLASSES.iter().map(|c| c.0).filter(|c| marker(c).exists()).collect();
    eprintln!("tetris-privacy: serving {NAME}; off: {}", if off.is_empty() { "none".into() } else { off.join(", ") });
    loop {
        std::thread::park();
    }
}

// ---- CLI ----

fn props(conn: &Connection) -> zbus::Result<HashMap<String, OwnedValue>> {
    let r = conn.call_method(Some(NAME), PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(NAME,))?;
    r.body().deserialize()
}

fn json_str(s: &str) -> String {
    let mut o = String::from('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o + "\""
}

fn status(conn: &Connection) -> zbus::Result<()> {
    let p = props(conn)?;
    let errors: HashMap<String, String> = p.get("Errors").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).unwrap_or_default();
    let items: Vec<String> = CLASSES
        .iter()
        .map(|(class, prop)| {
            let state = p.get(*prop).and_then(|v| String::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
            let error = errors.get(*class).map(String::as_str).unwrap_or("");
            format!("{}:{{\"state\":{},\"error\":{}}}", json_str(class), json_str(&state), json_str(error))
        })
        .collect();
    println!("{{{}}}", items.join(","));
    Ok(())
}

fn set(conn: &Connection, class: &str, on: bool) -> zbus::Result<bool> {
    let prop = CLASSES.iter().find(|c| c.0 == class).map(|c| c.1).ok_or_else(|| zbus::Error::Failure(format!("no class {class}")))?;
    conn.call_method(Some(NAME), PATH, Some(NAME), "Set", &(class, on))?;
    let deadline = Instant::now() + Duration::from_secs(420);
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let p = props(conn)?;
        let state = p.get(prop).and_then(|v| String::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
        if state != "busy" || Instant::now() > deadline {
            let errors: HashMap<String, String> = p.get("Errors").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).unwrap_or_default();
            match errors.get(class) {
                Some(why) => println!("{class}: {state} ({why})"),
                None => println!("{class}: {state}"),
            }
            return Ok(state == if on { "on" } else { "off" });
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match args.as_slice() {
        ["daemon"] => daemon().map(|_| true),
        ["status"] => Connection::system().and_then(|c| status(&c)).map(|_| true),
        ["set", class, v @ ("on" | "off")] => Connection::system().and_then(|c| set(&c, class, *v == "on")),
        _ => {
            eprintln!("usage: tetris-privacy daemon | status | set camera|microphone|location|cellular|wifi|bluetooth on|off");
            std::process::exit(2);
        }
    };
    match r {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("tetris-privacy: {e}");
            std::process::exit(1);
        }
    }
}
