//! Where (Denial's Settings › Weather city, the coordinates weatherd already looked up), the forecast from
//! Open-Meteo (the provider weatherd uses for the lock screen), and a copy of the last one so the app opens with
//! numbers while offline.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const USER_AGENT: &str = "tetris-weather/0.1";
/// A forecast younger than this is shown without fetching again.
pub const FRESH_SECS: i64 = 15 * 60;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/home/tay".into())
}

fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache"))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Denial's weather settings: the city and the temperature unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub city: String,
    pub country: String,
    pub fahrenheit: bool,
}

impl Config {
    pub fn parse(settings: &Value) -> Self {
        let text = |a: &str, b: &str| settings.get(a).and_then(|v| v.get(b)).and_then(Value::as_str).unwrap_or("");
        Self {
            city: text("weather", "city").trim().to_string(),
            country: text("weather", "country").trim().to_ascii_uppercase(),
            fahrenheit: text("localization", "temperatureUnit") == "fahrenheit",
        }
    }

    pub fn load() -> Self {
        let text = std::fs::read_to_string(home().join(".config/denial/settings.json")).unwrap_or_default();
        Self::parse(&serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// weatherd's key for the place: `DE:göttingen`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.country, self.city.to_lowercase())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

fn place_from(v: &Value) -> Option<Place> {
    let latitude = v.get("latitude")?.as_f64().filter(|x| x.is_finite())?;
    let longitude = v.get("longitude")?.as_f64().filter(|x| x.is_finite())?;
    Some(Place { name: v.get("name")?.as_str()?.to_string(), latitude, longitude })
}

/// The coordinates weatherd cached for this city, if it looked them up.
pub fn weatherd_place(cache: &Value, config: &Config) -> Option<Place> {
    place_from(cache.get("places")?.get(config.key())?)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent(USER_AGENT).build().into()
}

fn get(url: &str) -> Result<Value, String> {
    let body = agent()
        .get(url)
        .call()
        .map_err(|e| format!("No connection ({e})"))?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn geocode(config: &Config) -> Result<Place, String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&format=json&language=en&countryCode={}",
        encode(&config.city),
        encode(&config.country)
    );
    let v = get(&url)?;
    v.get("results")
        .and_then(Value::as_array)
        .and_then(|r| {
            r.iter()
                .filter(|e| e.get("country_code").and_then(Value::as_str).is_some_and(|c| c.eq_ignore_ascii_case(&config.country)))
                .find_map(place_from)
        })
        .ok_or_else(|| format!("No city called {} in {}", config.city, config.country))
}

/// What the app shows, from Open-Meteo's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    pub place: String,
    pub fetched: i64,
    pub temp: f64,
    pub feels: f64,
    pub code: u32,
    pub is_day: bool,
    pub humidity: f64,
    pub wind: f64,
    /// The next 24 hours from this one: "17:00", °C, code, day, chance of rain in %.
    pub hours: Vec<(String, f64, u32, bool, u32)>,
    pub days: Vec<Day>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// "2026-12-15"
    pub date: String,
    pub code: u32,
    pub high: f64,
    pub low: f64,
    pub rain: u32,
    /// "08:21"
    pub sunrise: String,
    pub sunset: String,
}

fn list<'a>(v: &'a Value, group: &str, field: &str) -> &'a [Value] {
    v.get(group).and_then(|g| g.get(field)).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn clock(time: &str) -> String {
    time.split_once('T').map_or(time, |(_, t)| t).chars().take(5).collect()
}

impl Forecast {
    /// `body` is Open-Meteo's answer.
    pub fn parse(body: &Value, place: &str, fetched: i64) -> Option<Self> {
        let current = body.get("current")?;
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
        let temp = num(current, "temperature_2m").filter(|t| (-100.0..=100.0).contains(t))?;
        // This hour, as hourly writes it ("2026-12-15T17:00"), to find where the next hours start.
        let hour: String = current.get("time")?.as_str()?.chars().take(13).collect();
        let times = list(body, "hourly", "time");
        let start = times.iter().position(|t| t.as_str().is_some_and(|t| t[..13.min(t.len())] >= *hour)).unwrap_or(0);
        let at = |field: &str, i: usize| list(body, "hourly", field).get(i).and_then(Value::as_f64);
        let hours = (start..times.len().min(start + 24))
            .filter_map(|i| {
                Some((
                    clock(times[i].as_str()?),
                    at("temperature_2m", i)?,
                    at("weather_code", i)? as u32,
                    at("is_day", i).unwrap_or(1.) != 0.,
                    at("precipitation_probability", i).unwrap_or(0.) as u32,
                ))
            })
            .collect();
        let daily = |field: &str, i: usize| list(body, "daily", field).get(i).cloned().unwrap_or(Value::Null);
        let days = list(body, "daily", "time")
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                Some(Day {
                    date: d.as_str()?.to_string(),
                    code: daily("weather_code", i).as_f64()? as u32,
                    high: daily("temperature_2m_max", i).as_f64()?,
                    low: daily("temperature_2m_min", i).as_f64()?,
                    rain: daily("precipitation_probability_max", i).as_f64().unwrap_or(0.) as u32,
                    sunrise: clock(daily("sunrise", i).as_str().unwrap_or("")),
                    sunset: clock(daily("sunset", i).as_str().unwrap_or("")),
                })
            })
            .collect();
        Some(Self {
            place: place.to_string(),
            fetched,
            temp,
            feels: num(current, "apparent_temperature").unwrap_or(temp),
            code: current.get("weather_code")?.as_f64()? as u32,
            is_day: num(current, "is_day").unwrap_or(1.) != 0.,
            humidity: num(current, "relative_humidity_2m").unwrap_or(f64::NAN),
            wind: num(current, "wind_speed_10m").unwrap_or(f64::NAN),
            hours,
            days,
        })
    }

    fn cache_path() -> PathBuf {
        cache_dir().join("tetris-weather/forecast.json")
    }

    /// The last forecast, if it was for this city.
    pub fn cached(config: &Config) -> Option<Self> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(Self::cache_path()).ok()?).ok()?;
        if v.get("key")?.as_str()? != config.key() {
            return None;
        }
        Self::parse(v.get("body")?, v.get("place")?.as_str()?, v.get("fetched")?.as_i64()?)
    }

    /// Looks the city up (weatherd's coordinates first) and fetches; blocking, run it off the main thread.
    pub fn fetch(config: &Config) -> Result<Self, String> {
        if config.city.is_empty() || config.country.len() != 2 {
            return Err("Set a city in Settings › Weather".into());
        }
        let weatherd = std::fs::read_to_string(cache_dir().join("weatherd/cache.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        let place = match weatherd_place(&weatherd, config) {
            Some(p) => p,
            None => geocode(config)?,
        };
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
             &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
             &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
             &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
             &timezone=auto&forecast_days=7",
            place.latitude, place.longitude
        );
        let body = get(&url)?;
        let fetched = now();
        let forecast = Self::parse(&body, &place.name, fetched).ok_or("The forecast came back unreadable")?;
        let path = Self::cache_path();
        let tmp = path.with_extension("json.tmp");
        let text = json!({"key": config.key(), "place": place.name, "fetched": fetched, "body": body}).to_string();
        let _ = std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(&tmp, text))
            .and_then(|_| std::fs::rename(&tmp, &path));
        Ok(forecast)
    }
}

/// WMO weather code: words, and which dot glyph draws it.
pub fn describe(code: u32) -> (&'static str, Glyph) {
    match code {
        0 => ("Clear", Glyph::Clear),
        1 => ("Mostly clear", Glyph::Partly),
        2 => ("Partly cloudy", Glyph::Partly),
        3 => ("Cloudy", Glyph::Cloud),
        45 | 48 => ("Fog", Glyph::Fog),
        51 | 53 | 55 | 56 | 57 => ("Drizzle", Glyph::Rain),
        61 | 63 | 80 | 81 => ("Rain", Glyph::Rain),
        65 | 82 => ("Heavy rain", Glyph::Rain),
        66 | 67 => ("Freezing rain", Glyph::Rain),
        71 | 73 | 77 | 85 => ("Snow", Glyph::Snow),
        75 | 86 => ("Heavy snow", Glyph::Snow),
        95 | 96 | 99 => ("Thunderstorm", Glyph::Storm),
        _ => ("Unknown", Glyph::Cloud),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Clear,
    Partly,
    Cloud,
    Fog,
    Rain,
    Snow,
    Storm,
}

/// 9×9 dots: `#` white, `o` the accent (sun, lightning), `.` off. Night swaps the sun for a moon.
pub fn dots(glyph: Glyph, day: bool) -> [&'static str; 9] {
    match (glyph, day) {
        (Glyph::Clear, true) => [
            "....o....", ".o.....o.", "...ooo...", "..ooooo..", "o.ooooo.o", "..ooooo..", "...ooo...", ".o.....o.",
            "....o....",
        ],
        (Glyph::Clear, false) => [
            "...ooo...", "..oo.....", ".oo......", ".oo......", ".oo......", ".oo......", "..oo.....", "...ooo...",
            ".........",
        ],
        (Glyph::Partly, true) => [
            ".o..o....", "...ooo...", "o.ooooo..", "..o####..", ".######..", "#########", "#########", ".#######.",
            ".........",
        ],
        (Glyph::Partly, false) => [
            "..ooo....", ".oo......", ".o.####..", ".o######.", ".######..", "#########", "#########", ".#######.",
            ".........",
        ],
        (Glyph::Cloud, _) => [
            ".........", ".........", "...###...", "..#####..", ".#######.", "#########", "#########", ".#######.",
            ".........",
        ],
        (Glyph::Fog, _) => [
            ".........", "#######..", ".........", "..#######", ".........", "#######..", ".........", "..#######",
            ".........",
        ],
        (Glyph::Rain, _) => [
            "...###...", "..#####..", ".#######.", "#########", ".#######.", ".........", ".o..o..o.", "o..o..o..",
            ".........",
        ],
        (Glyph::Snow, _) => [
            "...###...", "..#####..", ".#######.", "#########", ".#######.", ".........", "#.#.#.#.#", ".#.#.#.#.",
            "#.#.#.#.#",
        ],
        (Glyph::Storm, _) => [
            "...###...", "..#####..", ".#######.", "#########", ".###o###.", "....o....", "...oo....", "....o....",
            "...o.....",
        ],
    }
}

/// A temperature in the user's unit, rounded: "9°".
pub fn degrees(celsius: f64, fahrenheit: bool) -> String {
    let t = if fahrenheit { celsius * 9. / 5. + 32. } else { celsius };
    let r = t.round();
    format!("{}°", if r == 0. { 0. } else { r }).replace('-', "−")
}

/// "Today", "Tue", … for a daily date, from today's date.
pub fn day_name(date: &str, today: &str) -> String {
    if date == today {
        return "Today".into();
    }
    match date.parse::<jiff::civil::Date>() {
        Ok(d) => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][d.weekday().to_monday_zero_offset() as usize].into(),
        Err(_) => date.into(),
    }
}

/// "Updated 12 min ago".
pub fn age(fetched: i64, now: i64) -> String {
    let m = (now - fetched).max(0) / 60;
    match m {
        0 => "Updated just now".into(),
        1..=59 => format!("Updated {m} min ago"),
        60..=1439 => format!("Updated {} h ago", m / 60),
        _ => format!("Updated {} days ago", m / 1440),
    }
}

pub fn selftest() {
    let settings = json!({"weather": {"city": " Göttingen ", "country": "de", "mode": "manual"},
        "localization": {"temperatureUnit": "fahrenheit"}});
    let c = Config::parse(&settings);
    assert_eq!((c.city.as_str(), c.country.as_str(), c.fahrenheit), ("Göttingen", "DE", true));
    assert_eq!(c.key(), "DE:göttingen");
    let wd = json!({"places": {"DE:göttingen": {"name": "Göttingen", "country_code": "DE", "latitude": 51.5, "longitude": 9.9}}});
    assert_eq!(weatherd_place(&wd, &c).map(|p| p.latitude), Some(51.5));
    assert!(weatherd_place(&json!({}), &c).is_none());
    assert_eq!(encode("Göttingen a"), "G%C3%B6ttingen%20a");
    let body = json!({
        "current": {"time": "2026-12-15T17:45", "temperature_2m": 9.6, "apparent_temperature": 6.1,
            "relative_humidity_2m": 88, "weather_code": 3, "is_day": 0, "wind_speed_10m": 14.2},
        "hourly": {"time": ["2026-12-15T16:00", "2026-12-15T17:00", "2026-12-15T18:00"],
            "temperature_2m": [10.0, 9.5, 9.0], "weather_code": [2, 3, 61], "precipitation_probability": [0, 10, 60],
            "is_day": [1, 0, 0]},
        "daily": {"time": ["2026-12-15", "2026-12-16"], "weather_code": [3, 71], "temperature_2m_max": [11.2, 4.0],
            "temperature_2m_min": [5.4, -1.6], "precipitation_probability_max": [60, 80],
            "sunrise": ["2026-12-15T08:21", "2026-12-16T08:22"], "sunset": ["2026-12-15T16:11", "2026-12-16T16:11"]}
    });
    let f = Forecast::parse(&body, "Göttingen", 100).unwrap();
    assert_eq!(f.hours.len(), 2);
    assert_eq!(f.hours[0], ("17:00".into(), 9.5, 3, false, 10));
    assert_eq!(f.days.len(), 2);
    assert_eq!((f.days[1].low, f.days[0].sunrise.as_str(), f.days[0].sunset.as_str()), (-1.6, "08:21", "16:11"));
    assert!(!f.is_day && f.code == 3 && f.humidity == 88.);
    assert!(Forecast::parse(&json!({}), "x", 0).is_none());
    assert_eq!(degrees(9.6, false), "10°");
    assert_eq!(degrees(-1.6, false), "−2°");
    assert_eq!(degrees(-0.3, false), "0°");
    assert_eq!(degrees(10., true), "50°");
    assert_eq!(day_name("2026-12-15", "2026-12-15"), "Today");
    assert_eq!(day_name("2026-12-16", "2026-12-15"), "Wed");
    assert_eq!(age(0, 30), "Updated just now");
    assert_eq!(age(0, 12 * 60), "Updated 12 min ago");
    for code in [0, 1, 2, 3, 45, 51, 61, 65, 71, 95, 7] {
        for day in [true, false] {
            assert!(dots(describe(code).1, day).iter().all(|r| r.len() == 9));
        }
    }
    assert_eq!(describe(95).0, "Thunderstorm");
}
