//! tetris-callaudio: `org.callaudio.CallAudio1` (session bus) for Denial's Calls app on the CMF Phone 1.
//! phonewave's callaudio needs a UCM `Voice Call` verb this card lacks. Muted, Speaker and Volume go to
//! t2-speechd's socket (`mute`, `device`, `volume`); a call ending resets speaker and mute. During a call on
//! the speaker a silent 44.1 kHz stream plays through PipeWire (pinned to 44.1 kHz in 51-tetris-audio.conf),
//! as cmf-mainline does, so the AW88261 amplifier keeps its clock while the modem speech runs at 48 kHz.
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use zbus::fdo;

const SOCK: &str = "/run/t2-speechd.sock";
const PATH: &str = "/org/callaudio";
const VOLUME_MAX: u32 = 6;

/// One speechd command; the reply is every line up to `ok` (error: any other last line).
fn speechd(cmd: &str) -> fdo::Result<String> {
    let fail = |e: std::io::Error| fdo::Error::Failed(format!("t2-speechd: {e}"));
    let mut s = UnixStream::connect(SOCK).map_err(fail)?;
    s.set_read_timeout(Some(Duration::from_secs(5))).map_err(fail)?;
    writeln!(s, "{cmd}").map_err(fail)?;
    let mut out = String::new();
    for line in BufReader::new(s).lines() {
        let line = line.map_err(fail)?;
        if line == "ok" {
            return Ok(out);
        }
        if line.starts_with("error") {
            return Err(fdo::Error::Failed(line));
        }
        out += &line;
        out.push('\n');
    }
    Err(fdo::Error::Failed("t2-speechd: no reply".into()))
}

struct CallAudio {
    active: bool,
    volume: u32,
    muted: bool,
    speaker: bool,
    clock: Option<Child>,
}

impl CallAudio {
    fn stop_clock(&mut self) {
        if let Some(mut c) = self.clock.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn start_clock(&mut self) {
        if let Some(c) = &mut self.clock {
            if c.try_wait().ok().flatten().is_none() {
                return;
            }
        }
        self.clock = std::fs::File::open("/dev/zero").ok().and_then(|z| {
            Command::new("pw-cat")
                .args(["-p", "--rate", "44100", "--format", "s16", "--channels", "2", "-"])
                .stdin(z)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        });
    }

    fn route(&mut self, speaker: bool) -> fdo::Result<()> {
        if speaker && self.active {
            self.start_clock(); // before the route moves, so the amplifier has its clock
        }
        speechd(if speaker { "device speaker" } else { "device earpiece" })?;
        if !(speaker && self.active) {
            self.stop_clock();
        }
        self.speaker = speaker;
        Ok(())
    }
}

#[zbus::interface(name = "org.callaudio.CallAudio1")]
impl CallAudio {
    #[zbus(property)]
    fn active(&self) -> bool {
        self.active
    }

    #[zbus(property)]
    fn volume(&self) -> u32 {
        self.volume
    }

    #[zbus(property)]
    fn set_volume(&mut self, v: u32) -> fdo::Result<()> {
        let v = v.min(VOLUME_MAX);
        speechd(&format!("volume {v}"))?;
        self.volume = v;
        Ok(())
    }

    #[zbus(property)]
    fn volume_max(&self) -> u32 {
        VOLUME_MAX
    }

    #[zbus(property)]
    fn muted(&self) -> bool {
        self.muted
    }

    #[zbus(property)]
    fn set_muted(&mut self, m: bool) -> fdo::Result<()> {
        speechd(if m { "mute on" } else { "mute off" })?;
        self.muted = m;
        Ok(())
    }

    #[zbus(property)]
    fn speaker(&self) -> bool {
        self.speaker
    }

    #[zbus(property)]
    fn set_speaker(&mut self, s: bool) -> fdo::Result<()> {
        self.route(s)
    }
}

fn main() -> zbus::Result<()> {
    let volume = speechd("status")
        .ok()
        .and_then(|s| s.split("volume=").nth(1)?.split_whitespace().next()?.parse().ok())
        .unwrap_or(4);
    let state = CallAudio { active: false, volume, muted: false, speaker: false, clock: None };
    let conn = zbus::blocking::connection::Builder::session()?
        .name("org.callaudio")?
        .serve_at(PATH, state)?
        .build()?;
    eprintln!("tetris-callaudio: serving org.callaudio");
    // no SIGTERM handler: systemd stops the whole cgroup, pw-cat included
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let Ok(status) = speechd("status") else { continue };
        let active = status.contains("call=on");
        let r: zbus::Result<()> = zbus::block_on(async {
            let iface = conn.inner().object_server().interface::<_, CallAudio>(PATH).await?;
            let mut c = iface.get_mut().await;
            let e = iface.signal_emitter();
            if active != c.active {
                let was = c.active;
                c.active = active;
                c.active_changed(e).await?;
                if active && c.speaker {
                    c.start_clock();
                }
                if was {
                    // call ended: each call starts on the earpiece, unmuted
                    let had = (c.speaker, c.muted);
                    if c.route(false).is_ok() && had.0 {
                        c.speaker_changed(e).await?;
                    }
                    if speechd("mute off").is_ok() && had.1 {
                        c.muted = false;
                        c.muted_changed(e).await?;
                    }
                }
            }
            Ok(())
        });
        if let Err(e) = r {
            eprintln!("tetris-callaudio: {e}");
        }
    }
}
