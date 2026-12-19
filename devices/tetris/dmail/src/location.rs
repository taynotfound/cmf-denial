//! Location1: publishes the CMF Phone 1's GNSS fix as phonewave's `org.dmail.Location1` on the system bus.
//!
//! Droidloom's Android GNSS HAL asks `droidloom-devices`, which reads `org.dmail.Location1` (`/org/dmail`). On
//! phonewave's phones dmail, the modem service, serves it; on this phone dmail is off (it has no MediaTek modem
//! support), so Android never got a location. This reads the NMEA that `t2-gnssd` writes to
//! `/run/t2-gnss/nmea.sock` (the engine runs all the time under cmf-mnld/cmf-gnss) and serves the same properties:
//! State, Position, Accuracies, Satellites, SatellitesUsed, SatellitesTracked, and Start/Stop. As upstream dmail, the
//! engine runs only while a caller wants it (Start until Stop or until it leaves the bus): `t2-gnssd` keeps the
//! receiver on while the socket is open, so this connects only then. Kept open, it held GNSS on all day (2026-12-19).
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SOCKET: &str = "/run/t2-gnss/nmea.sock";
/// tetris-privacy's marker (devices/tetris/privacy): while it exists, Location1 says "off".
const PRIVACY_OFF: &str = "/var/lib/tetris-privacy/off/location";
use crate::PATH;

/// Bus names that called Start and not Stop.
static WANTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn wanted() -> bool {
    !WANTED.lock().unwrap().is_empty()
}

/// Drops callers that left the bus without Stop.
fn prune(conn: &zbus::blocking::Connection) {
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(conn) else { return };
    WANTED.lock().unwrap().retain(|n| {
        zbus::names::BusName::try_from(n.as_str()).ok().and_then(|b| bus.name_has_owner(b).ok()) != Some(false)
    });
}

type Position = (f64, f64, f64, f64, f64, f64, i64);
type SatelliteEntry = (String, u16, String, f64, f64, f64, f64, bool, bool, bool, bool);

#[derive(Clone, Default, PartialEq)]
struct Props {
    state: String,
    position: Option<Position>,
    vertical_accuracy: f64,
    satellites: Vec<SatelliteEntry>,
    used: u32,
    tracked: u32,
}

pub struct Location {
    props: Props,
}

impl Location {
    pub fn new() -> Self {
        Location { props: Props { state: "off".into(), ..Props::default() } }
    }
}

#[zbus::interface(name = "org.dmail.Location1")]
impl Location {
    #[zbus(property)]
    fn state(&self) -> String {
        self.props.state.clone()
    }
    #[zbus(property)]
    fn position(&self) -> Position {
        self.props.position.unwrap_or((f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN, 0))
    }
    #[zbus(property)]
    fn accuracies(&self) -> (f64, f64, f64) {
        (self.props.vertical_accuracy, f64::NAN, f64::NAN)
    }
    #[zbus(property)]
    fn satellites(&self) -> Vec<SatelliteEntry> {
        self.props.satellites.clone()
    }
    #[zbus(property)]
    fn satellites_used(&self) -> u32 {
        self.props.used
    }
    #[zbus(property)]
    fn satellites_tracked(&self) -> u32 {
        self.props.tracked
    }
    #[zbus(property)]
    fn wifi_location(&self) -> bool {
        false
    }
    fn start(&self, #[zbus(header)] header: zbus::message::Header<'_>) {
        if let Some(n) = header.sender() {
            eprintln!("tetris-dmail: location: Start from {n}");
            WANTED.lock().unwrap().insert(n.to_string());
        }
    }
    fn stop(&self, #[zbus(header)] header: zbus::message::Header<'_>) {
        if let Some(n) = header.sender() {
            eprintln!("tetris-dmail: location: Stop from {n}");
            WANTED.lock().unwrap().remove(n.as_str());
        }
    }
}

/// Collects one NMEA epoch (sentences between two GGA) into Props.
#[derive(Default)]
struct Epoch {
    gga: Option<Vec<String>>,
    rmc: Option<Vec<String>>,
    used: Vec<(&'static str, u16)>,
    sky: HashMap<(&'static str, u16, &'static str), (f64, f64, f64)>,
}

fn system(talker: &str) -> Option<&'static str> {
    Some(match talker {
        "GP" => "gps",
        "GL" => "glonass",
        "GA" => "galileo",
        "GB" | "BD" => "beidou",
        "GQ" => "qzss",
        "GI" => "navic",
        _ => return None,
    })
}

/// NMEA 4.10 system ID in GSA.
fn system_id(id: &str) -> Option<&'static str> {
    Some(match id {
        "1" => "gps",
        "2" => "glonass",
        "3" => "galileo",
        "4" => "beidou",
        "5" => "qzss",
        "6" => "navic",
        _ => return None,
    })
}

/// Band and carrier frequency for an NMEA 4.10 signal ID, named as dmail names them.
fn band(system: &str, signal: &str) -> (&'static str, f64) {
    const L1: f64 = 1_575.42e6;
    const L5: f64 = 1_176.45e6;
    match (system, signal) {
        ("gps" | "qzss", "1") => ("L1 C/A", L1),
        ("gps" | "qzss", "7" | "8") => ("L5", L5),
        ("glonass", "1") => ("G1", f64::NAN),
        ("galileo", "7") => ("E1", L1),
        ("galileo", "1") => ("E5a", L5),
        ("beidou", "1") => ("B1I", 1_561.098e6),
        ("beidou", "5") => ("B2a", L5),
        ("beidou", "3") => ("B1C", L1),
        ("navic", _) => ("L5", L5),
        _ => ("", f64::NAN),
    }
}

/// Satellite number within its constellation (GLONASS: slot, NMEA gives 65–96).
fn number(system: &str, id: u16) -> u16 {
    if system == "glonass" && id > 64 { id - 64 } else { id }
}

fn degrees(value: &str, hemi: &str) -> Option<f64> {
    let v: f64 = value.parse().ok()?;
    let d = (v / 100.0).trunc() + (v % 100.0) / 60.0;
    Some(if hemi == "S" || hemi == "W" { -d } else { d })
}

/// Unix milliseconds from RMC's hhmmss.sss and ddmmyy.
fn unix_ms(time: &str, date: &str) -> Option<i64> {
    if time.len() < 6 || date.len() != 6 {
        return None;
    }
    let n = |s: &str| s.parse::<i64>().ok();
    let (h, mi) = (n(&time[0..2])?, n(&time[2..4])?);
    let sec: f64 = time[4..].parse().ok()?;
    let (d, mo, y) = (n(&date[0..2])?, n(&date[2..4])?, 2000 + n(&date[4..6])?);
    // Days from 1970-01-01 (civil calendar, Howard Hinnant's algorithm).
    let (y2, m2) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + mi * 60) * 1000 + (sec * 1000.0).round() as i64)
}

fn get(f: &[String], i: usize) -> &str {
    f.get(i).map(String::as_str).unwrap_or("")
}

impl Epoch {
    fn add(&mut self, line: &str) {
        let line = line.trim();
        let body = line.strip_prefix('$').unwrap_or(line);
        let body = body.split('*').next().unwrap_or("");
        let f: Vec<String> = body.split(',').map(str::to_owned).collect();
        let Some(kind) = f.first().filter(|k| k.len() == 5) else { return };
        let (talker, sentence) = kind.split_at(2);
        match sentence {
            "GGA" => self.gga = Some(f.clone()),
            "RMC" => self.rmc = Some(f.clone()),
            "GSA" if f.len() >= 18 => {
                let sys = f.get(18).and_then(|s| system_id(s)).or_else(|| system(talker));
                if let Some(sys) = sys {
                    for id in &f[3..15] {
                        if let Ok(id) = id.parse::<u16>() {
                            self.used.push((sys, number(sys, id)));
                        }
                    }
                }
            }
            "GSV" if f.len() >= 4 => {
                let Some(sys) = system(talker) else { return };
                let blocks = (f.len() - 4) / 4;
                let signal = if (f.len() - 4) % 4 == 1 { f[f.len() - 1].as_str() } else { "1" };
                let (b, _) = band(sys, signal);
                for i in 0..blocks {
                    let g = |k: usize| f.get(4 + i * 4 + k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(f64::NAN);
                    let Ok(id) = f[4 + i * 4].parse::<u16>() else { continue };
                    self.sky.insert((sys, number(sys, id), b), (g(1), g(2), g(3)));
                }
            }
            _ => {}
        }
    }

    fn props(&self) -> Props {
        let gga = self.gga.as_deref().unwrap_or(&[]);
        let quality = get(gga, 6);
        let fixed = !quality.is_empty() && quality != "0";
        let mut satellites: Vec<SatelliteEntry> = self
            .sky
            .iter()
            .map(|(&(sys, n, b), &(elev, az, cn0))| {
                let signal = match b { "L1 C/A" | "G1" | "E1" | "B1I" => "1", _ => "" };
                let (_, freq) = if signal.is_empty() { (b, f64::NAN) } else { band(sys, match sys { "galileo" => "7", _ => "1" }) };
                let used = fixed && self.used.contains(&(sys, n));
                (sys.to_owned(), n, b.to_owned(), freq, cn0, elev, az, !cn0.is_nan(), used, false, false)
            })
            .collect();
        satellites.sort_by(|a, b| (&a.0, a.1, &a.2).cmp(&(&b.0, b.1, &b.2)));
        let tracked = satellites.iter().filter(|s| s.7).count() as u32;
        let used = get(gga, 7).parse().unwrap_or(0);
        let mut props = Props {
            state: if fixed { "fixed" } else { "searching" }.into(),
            position: None,
            vertical_accuracy: f64::NAN,
            satellites,
            used: if fixed { used } else { 0 },
            tracked,
        };
        if !fixed {
            return props;
        }
        let rmc = self.rmc.as_deref().unwrap_or(&[]);
        let (Some(lat), Some(lon)) = (degrees(get(gga, 2), get(gga, 3)), degrees(get(gga, 4), get(gga, 5))) else {
            props.state = "searching".into();
            return props;
        };
        let num = |s: &str| s.parse::<f64>().ok();
        let hdop = num(get(gga, 8)).unwrap_or(f64::NAN);
        // shortcut: accuracy is HDOP times a 5 m range error, not the engine's own estimate (PMTK/GNACCURACY
        // fields are undocumented); fine for apps, upgrade if an app shows a wrong circle.
        let accuracy = hdop * 5.0;
        let altitude = match (num(get(gga, 9)), num(get(gga, 11))) {
            (Some(msl), Some(sep)) => msl + sep,
            (Some(msl), None) => msl,
            _ => f64::NAN,
        };
        let valid_rmc = get(rmc, 2) == "A";
        let speed = if valid_rmc { num(get(rmc, 7)).map_or(f64::NAN, |kn| kn * 0.514_444) } else { f64::NAN };
        let heading = if valid_rmc { num(get(rmc, 8)).unwrap_or(f64::NAN) } else { f64::NAN };
        let time = unix_ms(get(rmc, 1), get(rmc, 9)).unwrap_or_else(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
        });
        props.position = Some((lat, lon, accuracy, altitude, speed, heading, time));
        props.vertical_accuracy = hdop * 7.5;
        props
    }
}

/// [props], or an empty "off" while location privacy is off.
fn gate(props: Props, off: bool) -> Props {
    if off { Props { state: "off".into(), ..Props::default() } } else { props }
}

fn privacy_off() -> bool {
    std::path::Path::new(PRIVACY_OFF).exists()
}

fn publish(conn: &zbus::blocking::Connection, props: Props) -> zbus::Result<()> {
    zbus::block_on(async {
        let iface = conn.inner().object_server().interface::<_, Location>(PATH).await?;
        let mut loc = iface.get_mut().await;
        let old = std::mem::replace(&mut loc.props, props);
        let new = &loc.props;
        let e = iface.signal_emitter();
        if old.state != new.state {
            loc.state_changed(e).await?;
        }
        if old.position.map(|p| p.6) != new.position.map(|p| p.6) {
            loc.position_changed(e).await?;
            loc.accuracies_changed(e).await?;
        }
        if old.satellites != new.satellites {
            loc.satellites_changed(e).await?;
        }
        if old.used != new.used {
            loc.satellites_used_changed(e).await?;
        }
        if old.tracked != new.tracked {
            loc.satellites_tracked_changed(e).await?;
        }
        Ok(())
    })
}

/// Follows the NMEA socket for ever; `conn` serves `Location` at `PATH`.
pub fn run(conn: zbus::blocking::Connection) -> zbus::Result<()> {
    eprintln!("tetris-dmail: Location1 from {SOCKET}");
    let mut pruned = Instant::now();
    loop {
        if pruned.elapsed() > Duration::from_secs(10) {
            prune(&conn);
            pruned = Instant::now();
        }
        if !wanted() {
            publish(&conn, Props { state: "off".into(), ..Props::default() })?;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let stream = match UnixStream::connect(SOCKET) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("tetris-dmail: location: {SOCKET}: {e}");
                if privacy_off() {
                    publish(&conn, gate(Props::default(), true))?;
                }
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
        };
        let mut epoch = Epoch::default();
        let mut last_state = String::new();
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            if pruned.elapsed() > Duration::from_secs(10) {
                prune(&conn);
                pruned = Instant::now();
            }
            if !wanted() {
                eprintln!("tetris-dmail: location: nobody wants it, engine off");
                break;
            }
            // GGA opens an epoch: publish the one before it.
            if line.get(3..6) == Some("GGA") && epoch.gga.is_some() {
                let props = gate(epoch.props(), privacy_off());
                if props.state != last_state {
                    eprintln!("tetris-dmail: location: {}", props.state);
                    last_state = props.state.clone();
                }
                publish(&conn, props)?;
                epoch = Epoch::default();
            }
            epoch.add(&line);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_with_fix() {
        let mut e = Epoch::default();
        for l in [
            "$GNGGA,063421.301,5230.0000,N,01324.0000,E,1,10,1.11,179.7,M,47.6,M,,*72",
            "$GNRMC,063421.301,A,5230.0000,N,01324.0000,E,1.944,90.00,161226,,,A,V*00",
            "$GNGSA,A,3,30,22,07,05,14,21,,,,,,,1.78,1.50,0.96,1*03",
            "$GPGSV,4,1,13,30,74,079,30.1,05,61,259,30.0,21,53,194,35.6,20,49,291,,1*72",
            "$GLGSV,3,1,10,78,66,079,27.3,68,62,102,31.5,69,58,321,,79,42,180,,1*71",
        ] {
            e.add(l);
        }
        let p = e.props();
        assert_eq!(p.state, "fixed");
        let (lat, lon, acc, alt, speed, heading, time) = p.position.unwrap();
        assert!((lat - 52.5).abs() < 1e-9 && (lon - 13.4).abs() < 1e-9);
        assert!((acc - 5.55).abs() < 1e-9 && (alt - 227.3).abs() < 1e-9);
        assert!((speed - 1.0).abs() < 0.01 && heading == 90.0);
        assert_eq!(time, 1_797_402_861_301); // 2026-12-16 06:34:21.301 UTC
        assert_eq!(p.used, 10);
        let gps30 = p.satellites.iter().find(|s| s.0 == "gps" && s.1 == 30).unwrap();
        assert!(gps30.8 && gps30.4 == 30.1 && gps30.2 == "L1 C/A");
        assert!(p.satellites.iter().any(|s| s.0 == "glonass" && s.1 == 5 && !s.7)); // 69 = slot 5, not heard
        assert_eq!(p.tracked, 3 + 2);
    }

    #[test]
    fn epoch_without_fix() {
        let mut e = Epoch::default();
        e.add("$GNGGA,063421.301,,,,,0,0,,,M,,M,,*72");
        let p = e.props();
        assert_eq!((p.state.as_str(), p.position, p.used), ("searching", None, 0));
    }

    #[test]
    fn privacy_off_hides_the_fix() {
        let mut e = Epoch::default();
        e.add("$GNGGA,063421.301,5230.0000,N,01324.0000,E,1,10,1.11,179.7,M,47.6,M,,*72");
        let p = gate(e.props(), true);
        assert_eq!((p.state.as_str(), p.position, p.used, p.satellites.len()), ("off", None, 0, 0));
        assert_eq!(gate(e.props(), false).state, "fixed");
    }
}
