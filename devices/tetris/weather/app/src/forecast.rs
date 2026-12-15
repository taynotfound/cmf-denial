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
    /// Style (CMF) › Weather: dot-matrix temperature, moving weather.
    pub dot_digits: bool,
    pub animate: bool,
}

/// A plugin switch (flat keys under `plugins`), on unless set off.
fn switch(settings: &Value, key: &str) -> bool {
    settings.get("plugins").and_then(|p| p.get(key)).and_then(Value::as_bool).unwrap_or(true)
}

impl Config {
    pub fn parse(settings: &Value) -> Self {
        let text = |a: &str, b: &str| settings.get(a).and_then(|v| v.get(b)).and_then(Value::as_str).unwrap_or("");
        Self {
            city: text("weather", "city").trim().to_string(),
            country: text("weather", "country").trim().to_ascii_uppercase(),
            fahrenheit: text("localization", "temperatureUnit") == "fahrenheit",
            dot_digits: switch(settings, "tetris_weather.dot_digits"),
            animate: switch(settings, "tetris_weather.animate"),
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
    /// State or region and country, for telling places with one name apart: "Lower Saxony, Germany".
    pub region: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    /// Names its cached forecast.
    pub fn key(&self) -> String {
        format!("{:.3},{:.3}", self.latitude, self.longitude)
    }

    fn to_json(&self) -> Value {
        json!({"name": self.name, "region": self.region, "latitude": self.latitude, "longitude": self.longitude})
    }
}

/// From Open-Meteo geocoding, weatherd's cache or our own list.
fn place_from(v: &Value) -> Option<Place> {
    let latitude = v.get("latitude")?.as_f64().filter(|x| x.is_finite() && x.abs() <= 90.)?;
    let longitude = v.get("longitude")?.as_f64().filter(|x| x.is_finite() && x.abs() <= 180.)?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let region = match v.get("region").and_then(Value::as_str) {
        Some(r) => r.to_string(),
        None => [text("admin1"), text("country")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
    };
    Some(Place { name: v.get("name")?.as_str()?.trim().to_string(), region, latitude, longitude })
}

fn places_path() -> PathBuf {
    home().join(".config/tetris-weather/places.json")
}

/// The places added in the app, in order.
pub fn load_places() -> Vec<Place> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(places_path()).unwrap_or_default()).unwrap_or(Value::Null);
    v.as_array().map(|a| a.iter().filter_map(place_from).collect()).unwrap_or_default()
}

pub fn save_places(places: &[Place]) {
    write_atomic(&places_path(), &Value::Array(places.iter().map(Place::to_json).collect()).to_string());
}

/// Written to a side file and renamed over, so a crash never leaves half a file.
fn write_atomic(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&tmp, text))
        .and_then(|_| std::fs::rename(&tmp, path));
}

/// Places matching what was typed, anywhere: Open-Meteo geocoding.
pub fn search(query: &str) -> Result<Vec<Place>, String> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(vec![]);
    }
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&format=json&language=en",
        encode(query)
    );
    let v = get(&url)?;
    Ok(v.get("results").and_then(Value::as_array).map(|r| r.iter().filter_map(place_from).collect()).unwrap_or_default())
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
    /// The next 24 hours from this one.
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    /// "17:00"
    pub time: String,
    pub temp: f64,
    pub code: u32,
    pub day: bool,
    /// Chance of rain, %.
    pub rain: u32,
    /// Rain, snow and showers in this hour, mm.
    pub mm: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// "2026-12-15"
    pub date: String,
    pub code: u32,
    pub high: f64,
    pub low: f64,
    /// Chance of rain, %; today's counts only the hours still to come.
    pub rain: u32,
    /// "08:21"
    pub sunrise: String,
    pub sunset: String,
    pub uv: f64,
    /// Rain, snow and showers together, mm.
    pub rain_mm: f64,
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
                Some(Hour {
                    time: clock(times[i].as_str()?),
                    temp: at("temperature_2m", i)?,
                    code: at("weather_code", i)? as u32,
                    day: at("is_day", i).unwrap_or(1.) != 0.,
                    rain: at("precipitation_probability", i).unwrap_or(0.) as u32,
                    mm: at("precipitation", i).unwrap_or(f64::NAN),
                })
            })
            .collect();
        // Today's chance from the hours still to come: the daily maximum counts the night that has passed.
        let today = &hour[..10.min(hour.len())];
        let rest_of_today = (start..times.len())
            .take_while(|&i| times[i].as_str().is_some_and(|t| t.starts_with(today)))
            .filter_map(|i| at("precipitation_probability", i))
            .fold(0., f64::max) as u32;
        let daily = |field: &str, i: usize| list(body, "daily", field).get(i).cloned().unwrap_or(Value::Null);
        let mut days: Vec<Day> = list(body, "daily", "time")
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
                    uv: daily("uv_index_max", i).as_f64().unwrap_or(f64::NAN),
                    rain_mm: daily("precipitation_sum", i).as_f64().unwrap_or(f64::NAN),
                })
            })
            .collect();
        if let Some(d) = days.first_mut().filter(|d| d.date == today) {
            d.rain = rest_of_today;
        }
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

    fn cache_path(key: &str) -> PathBuf {
        let name: String = key.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        cache_dir().join(format!("tetris-weather/forecast-{name}.json"))
    }

    /// The last forecast for `key` (Settings' city: [Config::key]; an added place: [Place::key]).
    pub fn cached(key: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(Self::cache_path(key)).ok()?).ok()?;
        Self::parse(v.get("body")?, v.get("place")?.as_str()?, v.get("fetched")?.as_i64()?)
    }

    /// Old enough to fetch again, or from before the app showed UV and rain.
    pub fn stale(&self) -> bool {
        now() - self.fetched > FRESH_SECS || self.days.first().is_some_and(|d| d.uv.is_nan())
            || self.hours.first().is_some_and(|h| h.mm.is_nan())
    }

    /// Settings' city: looks it up (weatherd's coordinates first) and fetches; blocking, run it off the main thread.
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
        Self::fetch_at(&place, &config.key())
    }

    /// The forecast at `place`, cached under `key`; blocking.
    pub fn fetch_at(place: &Place, key: &str) -> Result<Self, String> {
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
             &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
             &hourly=temperature_2m,weather_code,precipitation_probability,precipitation,is_day\
             &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset,uv_index_max,precipitation_sum\
             &timezone=auto&forecast_days=7",
            place.latitude, place.longitude
        );
        let body = get(&url)?;
        let fetched = now();
        let forecast = Self::parse(&body, &place.name, fetched).ok_or("The forecast came back unreadable")?;
        write_atomic(&Self::cache_path(key), &json!({"place": place.name, "fetched": fetched, "body": body}).to_string());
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

/// The glyph at animation step `phase` (one step every 150 ms): rain falls, snow drifts, the sun's rays twinkle,
/// stars blink by the moon, fog slides and lightning flickers. Phase 0 of a still glyph is the glyph.
pub fn frame(glyph: Glyph, day: bool, phase: u32) -> Vec<String> {
    let mut rows: Vec<Vec<char>> = dots(glyph, day).iter().map(|r| r.chars().collect()).collect();
    let set = |rows: &mut Vec<Vec<char>>, r: usize, c: usize, v: char| rows[r][c] = v;
    match (glyph, day) {
        (Glyph::Rain, _) => {
            for r in 5..9 {
                rows[r] = vec!['.'; 9];
            }
            for (k, c) in [1, 4, 7].into_iter().enumerate() {
                let k = k as u32 * 3;
                set(&mut rows, 5 + ((phase + k) % 4) as usize, c, 'o');
                set(&mut rows, 5 + ((phase + k + 2) % 4) as usize, c - 1, 'o');
            }
        }
        (Glyph::Snow, _) => {
            for r in 5..9 {
                rows[r] = vec!['.'; 9];
            }
            for (k, c) in [0, 3, 6].into_iter().enumerate() {
                let k = k as u32;
                let step = phase / 2 + k * 3;
                set(&mut rows, 5 + (step % 4) as usize, c + ((step / 2 + k) % 3) as usize, '#');
            }
        }
        (Glyph::Clear | Glyph::Partly, true) => {
            // The rays: accent dots with no accent neighbour on both sides of a line through them.
            let rays: Vec<(usize, usize)> = (0..9)
                .flat_map(|r| (0..9).map(move |c| (r, c)))
                .filter(|&(r, c)| rows[r][c] == 'o')
                .filter(|&(r, c)| {
                    let at = |dr: i32, dc: i32| {
                        let (r, c) = (r as i32 + dr, c as i32 + dc);
                        (0..9).contains(&r) && (0..9).contains(&c) && rows[r as usize][c as usize] == 'o'
                    };
                    !(at(0, -1) || at(0, 1) || at(-1, 0) || at(1, 0))
                })
                .collect();
            for (i, (r, c)) in rays.into_iter().enumerate() {
                if (phase / 3 + i as u32) % 4 == 0 {
                    rows[r][c] = '.';
                }
            }
        }
        (Glyph::Clear, false) => {
            for (i, (r, c)) in [(1, 6), (4, 7), (7, 5)].into_iter().enumerate() {
                if (phase / 4 + i as u32 * 2) % 5 != 0 {
                    set(&mut rows, r, c, '#');
                }
            }
        }
        (Glyph::Fog, _) => {
            let s = [0, 1, 2, 1][(phase / 5 % 4) as usize];
            for r in [1, 3, 5, 7] {
                let start = if r % 4 == 1 { s } else { 2 - s };
                rows[r] = (0..9).map(|c| if (start..start + 7).contains(&c) { '#' } else { '.' }).collect();
            }
        }
        (Glyph::Storm, _) => {
            if matches!(phase % 16, 1 | 3) {
                for row in rows.iter_mut() {
                    for d in row.iter_mut() {
                        if *d == 'o' {
                            *d = '.';
                        }
                    }
                }
            }
        }
        _ => {}
    }
    rows.into_iter().map(|r| r.into_iter().collect()).collect()
}

/// 5×7 dot digits (° 3 wide, − 4 wide), one dark column between characters, as rows of `#` and `.`.
pub fn dot_text(text: &str) -> Vec<String> {
    let glyph = |c: char| -> &'static [&'static str; 7] {
        match c {
            '0' => &[".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
            '1' => &["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
            '2' => &[".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
            '3' => &["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
            '4' => &["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
            '5' => &["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
            '6' => &["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
            '7' => &["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
            '8' => &[".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
            '9' => &[".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
            '°' => &[".#.", "#.#", ".#.", "...", "...", "...", "..."],
            '−' | '-' => &["....", "....", "....", "####", "....", "....", "...."],
            _ => &["", "", "", "", "", "", ""],
        }
    };
    let mut rows = vec![String::new(); 7];
    for (i, c) in text.chars().filter(|c| !glyph(*c)[0].is_empty()).enumerate() {
        for (r, row) in rows.iter_mut().enumerate() {
            if i > 0 {
                row.push('.');
            }
            row.push_str(glyph(c)[r]);
        }
    }
    rows
}

/// The UV index in words.
pub fn uv_words(uv: f64) -> &'static str {
    match uv.round() as i64 {
        ..=2 => "Low",
        3..=5 => "Moderate",
        6..=7 => "High",
        8..=10 => "Very high",
        _ => "Extreme",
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

/// Millimetres as the unit wants them: mm, or inches with °F.
pub fn amount(mm: f64, inches: bool) -> String {
    if inches { format!("{:.2} in", mm / 25.4) } else { format!("{mm:.1} mm") }
}

/// One line on the next 24 hours' rain: when it starts and how much falls.
pub fn rain_summary(hours: &[Hour], inches: bool) -> String {
    let total: f64 = hours.iter().map(|h| h.mm).filter(|m| m.is_finite()).sum();
    let likely = hours.iter().position(|h| h.rain >= 40 || h.mm >= 0.2);
    let peak = hours.iter().max_by_key(|h| h.rain);
    match (likely, peak) {
        (Some(0), _) => format!("Rain now · {} in the next 24 hours", amount(total, inches)),
        (Some(i), _) => format!("Rain likely from {} · {} in the next 24 hours", hours[i].time, amount(total, inches)),
        (None, Some(p)) if p.rain >= 10 => format!("Mostly dry · at most {}% around {}", p.rain, p.time),
        _ => "No rain expected in the next 24 hours".into(),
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
            "temperature_2m": [10.0, 9.5, 9.0], "weather_code": [2, 3, 61], "precipitation_probability": [90, 10, 60], "precipitation": [2.0, 0.0, 1.2],
            "is_day": [1, 0, 0]},
        "daily": {"time": ["2026-12-15", "2026-12-16"], "weather_code": [3, 71], "temperature_2m_max": [11.2, 4.0],
            "temperature_2m_min": [5.4, -1.6], "precipitation_probability_max": [90, 80],
            "sunrise": ["2026-12-15T08:21", "2026-12-16T08:22"], "sunset": ["2026-12-15T16:11", "2026-12-16T16:11"]}
    });
    let f = Forecast::parse(&body, "Göttingen", 100).unwrap();
    assert_eq!(f.hours.len(), 2);
    let h = &f.hours[0];
    assert_eq!((h.time.as_str(), h.temp, h.code, h.day, h.rain), ("17:00", 9.5, 3, false, 10));
    // The 16:00 hour (passed) is not today's chance; 17:00 and 18:00 are.
    assert_eq!(f.days[0].rain, 60);
    assert_eq!(rain_summary(&f.hours, false), "Rain likely from 18:00 · 1.2 mm in the next 24 hours");
    let dry = |rain, mm| Hour { time: "09:00".into(), temp: 0., code: 0, day: true, rain, mm };
    assert_eq!(rain_summary(&[dry(0, 0.), dry(15, 0.)], false), "Mostly dry · at most 15% around 09:00");
    assert_eq!(rain_summary(&[dry(3, 0.)], false), "No rain expected in the next 24 hours");
    assert_eq!(rain_summary(&[dry(50, 2.54)], true), "Rain now · 0.10 in in the next 24 hours");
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
    assert!(!c.dot_digits || c.animate);
    let off = Config::parse(&json!({"plugins": {"tetris_weather.dot_digits": false}}));
    assert!(!off.dot_digits && off.animate);
    for g in [Glyph::Clear, Glyph::Partly, Glyph::Cloud, Glyph::Fog, Glyph::Rain, Glyph::Snow, Glyph::Storm] {
        for day in [true, false] {
            for phase in 0..64 {
                let f = frame(g, day, phase);
                assert!(f.len() == 9 && f.iter().all(|r| r.chars().count() == 9), "{g:?} {phase}");
            }
        }
    }
    // Rain moves; a cloud does not.
    assert_ne!(frame(Glyph::Rain, true, 0), frame(Glyph::Rain, true, 1));
    assert_eq!(frame(Glyph::Cloud, true, 0), frame(Glyph::Cloud, true, 7));
    let t = dot_text("−10°");
    assert_eq!(t.len(), 7);
    assert_eq!(t[0].chars().count(), 4 + 1 + 5 + 1 + 5 + 1 + 3);
    assert_eq!(&t[3][..4], "####");
    let p = place_from(&json!({"name": "Paris", "admin1": "Île-de-France", "country": "France",
        "latitude": 48.85341, "longitude": 2.3488})).unwrap();
    assert_eq!((p.region.as_str(), p.key().as_str()), ("Île-de-France, France", "48.853,2.349"));
    assert_eq!(place_from(&p.to_json()), Some(p.clone()));
    assert!(place_from(&json!({"name": "x", "latitude": 91.0, "longitude": 0.0})).is_none());
    assert!(Forecast::cache_path("DE:göttingen").ends_with("forecast-DE_göttingen.json"));
    assert_eq!(search("a"), Ok(vec![]));
    assert_eq!(uv_words(0.4), "Low");
    assert_eq!(uv_words(6.2), "High");
    assert!(f.days[0].uv.is_nan());
}
