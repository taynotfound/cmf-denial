//! Weather (CMF): now (a dot glyph, the temperature, feels like, high and low), the next 24 hours, the week, and
//! humidity, wind, UV, rain, sunrise and sunset, in Settings' temperature unit. The first place is the city set
//! in Settings › Weather; more are added in Places (search) and swiped through. Each place opens with its last
//! forecast and fetches a new one when that is older than 15 minutes; the Retry button fetches now.
//! Style (CMF) › Weather switches the dot-matrix temperature and the moving glyph.

mod forecast;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, TOUCH, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::{Submitted, TextInput};
use denial_look_gpui::{Icon, backing, color, control_fill, glass_group, icon, island, say, solid};
use forecast::{
    Config, Forecast, Glyph, Place, age, amount, day_name, degrees, describe, dot_text, dots, frame, rain_summary, uv_words,
};
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, Hsla, KeyBinding, ScrollEvent,
    Subscription, Task, TitlebarOptions, TouchPhase, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, canvas, div, fill, point, prelude::*, px,
    relative, size,
};
use gpui_platform::application;

actions!(weather, [Back]);

/// The colours of a dot grid: `#` lit, `o` accent, `d` dim accent, `.` unlit (left out when see-through).
#[derive(Clone, Copy)]
struct Ink {
    lit: Hsla,
    accent: Hsla,
    dim: Hsla,
    off: Hsla,
}

/// Rows of dots painted on one canvas: a div per dot (thousands on the page) made scrolling lag.
/// `stretch` spreads the columns across the width it is given.
fn dot_grid(rows: Vec<String>, dot: f32, gap: f32, ink: Ink, stretch: bool) -> Div {
    let cols = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0) as f32;
    let n = rows.len() as f32;
    let grid = div().flex_none().h(px(n * dot + (n - 1.).max(0.) * gap));
    let grid = if stretch { grid.w_full() } else { grid.w(px(cols * dot + (cols - 1.).max(0.) * gap)) };
    grid.child(
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let step = if stretch && cols > 1. { (f32::from(b.size.width) - dot) / (cols - 1.) } else { dot + gap };
                for (r, row) in rows.iter().enumerate() {
                    for (c, ch) in row.chars().enumerate() {
                        let color = match ch {
                            '#' => ink.lit,
                            'o' => ink.accent,
                            'd' => ink.dim,
                            _ => ink.off,
                        };
                        if color.a > 0. {
                            let at = point(b.origin.x + px(c as f32 * step), b.origin.y + px(r as f32 * (dot + gap)));
                            window.paint_quad(fill(Bounds::new(at, size(px(dot), px(dot))), color).corner_radii(px(dot / 2.)));
                        }
                    }
                }
            },
        )
        .size_full(),
    )
}

/// The big moving glyph. GPUI redraws the whole window on any change, so it asks for a redraw only when its
/// next frame differs (a cloud never moves) and the forecast is on screen.
struct Moving {
    glyph: Glyph,
    day: bool,
    phase: u32,
    rows: Vec<String>,
    shown: bool,
    ink: Ink,
    _tick: Task<()>,
}

impl Moving {
    fn new(ink: Ink, cx: &mut Context<Self>) -> Self {
        let tick = cx.spawn(async |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let alive = this.update(cx, |m, cx| {
                    m.phase = m.phase.wrapping_add(1);
                    let rows = frame(m.glyph, m.day, m.phase);
                    if m.shown && rows != m.rows {
                        m.rows = rows;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        });
        Self { glyph: Glyph::Cloud, day: true, phase: 0, rows: vec![], shown: false, ink, _tick: tick }
    }

    /// Called as the page draws: what to show, and whether it is on screen.
    fn set(&mut self, glyph: Glyph, day: bool, shown: bool) {
        self.shown = shown;
        if (glyph, day) != (self.glyph, self.day) || self.rows.is_empty() {
            (self.glyph, self.day) = (glyph, day);
            self.rows = frame(glyph, day, self.phase);
        }
    }
}

impl Render for Moving {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        dot_grid(self.rows.clone(), 11., 11. * 0.45, self.ink, false)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Forecast,
    Places,
    Search,
}

struct Weather {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    config: Config,
    /// Places added here; page 0 is Settings' city, page i is `places[i - 1]`.
    places: Vec<Place>,
    page: usize,
    forecasts: HashMap<String, Forecast>,
    /// Why the last fetch for a place failed.
    problems: HashMap<String, String>,
    loading: HashSet<String>,
    /// The big glyph while moving weather is on.
    moving: Option<Entity<Moving>>,
    view: View,
    field: Entity<TextInput>,
    results: Vec<Place>,
    /// Counts searches, so an answer to an older query is dropped.
    search_id: u64,
    searching: bool,
    search_problem: Option<String>,
    /// How far a pan over the big part has gone sideways, and whether it already changed the place.
    swipe_x: f32,
    swiped: bool,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Weather {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Weather {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let config = Config::load();
        let ink = Ink {
            lit: solid(look.palette.foreground),
            accent: solid(look.accent),
            dim: color(look.accent, 0.55),
            off: color(look.palette.foreground, 0.07),
        };
        let moving = config.animate.then(|| cx.new(|cx| Moving::new(ink, cx)));
        let field = cx.new(|cx| TextInput::new(say("City").to_string(), &look, 1, cx));
        let subscriptions = vec![
            cx.observe(&field, |this, _, cx| this.search_soon(cx)),
            cx.subscribe_in(&field, window, |this, _, _: &Submitted, _, cx| this.search_now(cx)),
        ];
        let mut this = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            config,
            places: forecast::load_places(),
            page: 0,
            forecasts: HashMap::new(),
            problems: HashMap::new(),
            loading: HashSet::new(),
            moving,
            view: View::Forecast,
            field,
            results: vec![],
            search_id: 0,
            searching: false,
            search_problem: None,
            swipe_x: 0.,
            swiped: false,
            _subscriptions: subscriptions,
        };
        this.load(0, false, cx);
        this
    }

    fn pages(&self) -> usize {
        1 + self.places.len()
    }

    fn key(&self, page: usize) -> String {
        match page {
            0 => self.config.key(),
            i => self.places[i - 1].key(),
        }
    }

    /// Shows the cached forecast for `page` and fetches a new one when it is stale (or `now`).
    fn load(&mut self, page: usize, now: bool, cx: &mut Context<Self>) {
        let key = self.key(page);
        if !self.forecasts.contains_key(&key) {
            if let Some(f) = Forecast::cached(&key) {
                self.forecasts.insert(key.clone(), f);
            }
        }
        if !now && self.forecasts.get(&key).is_some_and(|f| !f.stale()) {
            return;
        }
        if !self.loading.insert(key.clone()) {
            return;
        }
        if page == 0 {
            // The city or unit may have changed in Settings since the app opened.
            self.config = Config { animate: self.config.animate, ..Config::load() };
        }
        let config = self.config.clone();
        let place = page.checked_sub(1).map(|i| self.places[i].clone());
        cx.spawn(async move |this, cx| {
            let k = key.clone();
            let result = cx
                .background_spawn(async move {
                    match place {
                        Some(p) => Forecast::fetch_at(&p, &k),
                        None => Forecast::fetch(&config),
                    }
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.loading.remove(&key);
                match result {
                    Ok(f) => {
                        v.forecasts.insert(key.clone(), f);
                        v.problems.remove(&key);
                    }
                    Err(e) => {
                        v.problems.insert(key, e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn go(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page.min(self.pages() - 1);
        self.view = View::Forecast;
        self.load(self.page, false, cx);
        cx.notify();
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        match self.view {
            View::Search => self.open_places(cx),
            View::Places => {
                self.view = View::Forecast;
                cx.notify();
            }
            View::Forecast => window.remove_window(),
        }
    }

    fn open_places(&mut self, cx: &mut Context<Self>) {
        self.view = View::Places;
        for page in 0..self.pages() {
            self.load(page, false, cx);
        }
        cx.notify();
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Search;
        self.field.update(cx, |f, cx| f.clear(cx));
        self.results.clear();
        self.search_problem = None;
        window.focus(&self.field.focus_handle(cx), cx);
        cx.notify();
    }

    /// Searches a moment after typing stops.
    fn search_soon(&mut self, cx: &mut Context<Self>) {
        self.search_id += 1;
        let id = self.search_id;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |v, cx| {
                if v.search_id == id {
                    v.search_now(cx);
                }
            });
        })
        .detach();
    }

    fn search_now(&mut self, cx: &mut Context<Self>) {
        self.search_id += 1;
        let id = self.search_id;
        let query = self.field.read(cx).text().to_string();
        self.searching = true;
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { forecast::search(&query) }).await;
            let _ = this.update(cx, |v, cx| {
                if v.search_id != id {
                    return;
                }
                v.searching = false;
                match result {
                    Ok(r) => {
                        v.results = r;
                        v.search_problem = None;
                    }
                    Err(e) => v.search_problem = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn add(&mut self, place: Place, cx: &mut Context<Self>) {
        let page = match self.places.iter().position(|p| p.key() == place.key()) {
            Some(i) => i + 1,
            None => {
                self.places.push(place);
                forecast::save_places(&self.places);
                self.places.len()
            }
        };
        self.go(page, cx);
    }

    fn remove(&mut self, i: usize, cx: &mut Context<Self>) {
        self.places.remove(i);
        forecast::save_places(&self.places);
        if self.page > i + 1 || self.page == i + 1 {
            self.page -= 1;
        }
        cx.notify();
    }

    /// A sideways pan over the big part goes to the next or the last place. GPUI turns touch pans into
    /// scrolls, so a press and release never reach it: the pan's sideways scroll is added up instead.
    fn swipe(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let d = e.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        if dx.abs() > dy.abs() {
            self.swipe_x += dx;
        }
        if !self.swiped && self.swipe_x.abs() > 80. {
            self.swiped = true;
            // The pan's delta follows the finger: to the left is the next place.
            let page = if self.swipe_x < 0. { self.page + 1 } else { self.page.wrapping_sub(1) };
            if page < self.pages() {
                self.go(page, cx);
            }
        }
        if matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.swipe_x = 0.;
            self.swiped = false;
        }
    }

    /// Rows of `#` (lit), `o` (accent), `d` (dim accent) and `.` (unlit, at `off` alpha) as dots `dot` across.
    fn matrix(&self, rows: Vec<String>, dot: f32, gap: f32, off: f32) -> Div {
        dot_grid(rows, dot, gap, self.ink(off), false)
    }

    fn ink(&self, off: f32) -> Ink {
        Ink {
            lit: solid(self.look.palette.foreground),
            accent: solid(self.look.accent),
            dim: color(self.look.accent, 0.55),
            off: color(self.look.palette.foreground, off),
        }
    }

    /// A weather glyph in dots: the accent for sun and lightning, the rest faintly lit.
    fn glyph(&self, code: u32, day: bool, dot: f32) -> Div {
        self.matrix(dots(describe(code).1, day).iter().map(|r| r.to_string()).collect(), dot, dot * 0.45, 0.07)
    }

    fn label(&self, text: &str) -> Div {
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(solid(self.look.accent_text))
            .child(say(text.to_string()).to_uppercase())
    }

    fn secondary(&self) -> gpui::Hsla {
        solid(self.look.palette.secondary)
    }

    /// A round button in a bar.
    fn round(&self, id: impl Into<gpui::ElementId>, which: Icon) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .size(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(control_fill(&self.look))
            .active(|d| d.opacity(0.6))
            .child(icon(which, px(20.), solid(self.look.palette.foreground)))
    }

    fn bar(&self) -> Div {
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT))
    }

    /// The big part at the top, its text lined up with the islands' (20 px in). Swipe it for the next place.
    fn now_part(&self, f: &Forecast, cx: &mut Context<Self>) -> impl IntoElement {
        let unit = self.config.fahrenheit;
        let mut line = vec![format!("Feels like {}", degrees(f.feels, unit))];
        if let Some(d) = f.days.first() {
            line.push(format!("H {}  L {}", degrees(d.high, unit), degrees(d.low, unit)));
        }
        div()
            .id("now")
            .w_full()
            .px(px(20.))
            .pt(px(28.))
            .pb(px(20.))
            .flex()
            .items_center()
            .justify_between()
            .on_scroll(cx.listener(Self::swipe))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(if self.config.dot_digits {
                        // Lit dots only: unlit ones between the digits made them hard to read.
                        div().pt(px(8.)).pb(px(16.)).child(self.matrix(dot_text(&degrees(f.temp, unit)), 10., 4., 0.))
                    } else {
                        div()
                            .text_size(px(104.))
                            .line_height(px(108.))
                            .font_weight(FontWeight::LIGHT)
                            .child(degrees(f.temp, unit))
                    })
                    .child(div().text_size(px(22.)).font_weight(FontWeight::MEDIUM).child(say(describe(f.code).0)))
                    .child(div().text_size(px(16.)).text_color(self.secondary()).child(line.join("  ·  "))),
            )
            .child(match &self.moving {
                Some(m) => m.clone().into_any_element(),
                None => self.glyph(f.code, f.is_day, 11.).into_any_element(),
            })
    }

    /// Forecast's bar: where (tap for Places, dots for which place of how many), and fetch again.
    fn forecast_bar(&self, cx: &mut Context<Self>) -> Div {
        let key = self.key(self.page);
        let name = match (self.page, self.forecasts.get(&key)) {
            (0, Some(f)) => f.place.clone(),
            (0, None) if !self.config.city.is_empty() => self.config.city.clone(),
            (0, None) => say("Weather").to_string(),
            (i, _) => self.places[i - 1].name.clone(),
        };
        let pages = self.pages();
        let dots = (pages > 1).then(|| {
            div().flex().gap(px(5.)).children((0..pages).map(|i| {
                div().size(px(6.)).rounded_full().bg(if i == self.page {
                    solid(self.look.accent)
                } else {
                    color(self.look.palette.foreground, 0.25)
                })
            }))
        });
        let loading = self.loading.contains(&key);
        self.bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .justify_between()
                .pl(px(17.))
                .pr(px(8.))
                .gap(px(10.))
                .child(
                    div()
                        .id("places")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .active(|d| d.opacity(0.6))
                        .on_click(cx.listener(|this, _, _, cx| this.open_places(cx)))
                        .child(icon(
                            if self.page == 0 { Icon::Location } else { Icon::Pin },
                            px(20.),
                            solid(self.look.accent_text),
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).truncate().child(name))
                                .children(dots),
                        )
                        .child(icon(Icon::Chevron, px(16.), self.secondary())),
                )
                .child(
                    self.round("refresh", Icon::Retry)
                        .when(loading, |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let page = this.page;
                            this.load(page, true, cx)
                        })),
                ),
        )
    }

    fn hours_part(&self, f: &Forecast) -> Div {
        let unit = self.config.fahrenheit;
        let any_rain = f.hours.iter().any(|h| h.rain >= 20);
        island(&self.look).w_full().py(px(16.)).flex().flex_col().gap(px(12.)).child(self.label("Next 24 hours").px(px(20.))).child(
            // The hours are the scroller's own children: it measures its scroll range from them.
            div().id("hours").w_full().flex().px(px(12.)).overflow_x_scroll().children(
                f.hours.iter().enumerate().map(|(i, h)| {
                    div()
                        .w(px(58.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .when(i == 0, |d| d.font_weight(FontWeight::SEMIBOLD))
                                .text_color(if i == 0 { solid(self.look.palette.foreground) } else { self.secondary() })
                                .child(if i == 0 { say("Now").to_string() } else { h.time.clone() }),
                        )
                        .child(self.glyph(h.code, h.day, 3.))
                        .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(degrees(h.temp, unit)))
                        .when(any_rain, |d| {
                            d.child(
                                div()
                                    .h(px(14.))
                                    .text_size(px(12.))
                                    .text_color(solid(self.look.accent_text))
                                    .child(if h.rain >= 20 { format!("{}%", h.rain) } else { String::new() }),
                            )
                        })
                }),
            ),
        )
    }

    /// The next 24 hours' chance of rain as columns of dots (each lit dot is 12.5%), the hours with rain
    /// expected (0.1 mm or more) fully lit, the rest dimmer; under it the hours, above it when and how much.
    fn rain_part(&self, f: &Forecast) -> Div {
        const DOTS: u32 = 8;
        // Column per hour, top row first: `o` where rain is expected (0.1 mm or more), `d` where it is only likely.
        let rows: Vec<String> = (0..DOTS)
            .rev()
            .map(|row| {
                f.hours
                    .iter()
                    .map(|h| {
                        let lit = ((h.rain as f32 / 100. * DOTS as f32).round() as u32).min(DOTS);
                        if row >= lit { '.' } else if h.mm >= 0.1 { 'o' } else { 'd' }
                    })
                    .collect()
            })
            .collect();
        island(&self.look)
            .w_full()
            .py(px(16.))
            .px(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.label("Rain"))
            .child(div().text_size(px(16.)).child(say(rain_summary(&f.hours, self.config.fahrenheit))))
            .child(dot_grid(rows, 7., 3., self.ink(0.08), true))
            // Each label sits under its hour's column: 24 equal cells, the same spread as the dots.
            .child(div().w_full().flex().text_size(px(12.)).text_color(self.secondary()).children(
                f.hours.iter().enumerate().map(|(i, h)| {
                    div().flex_1().min_w_0().flex().justify_center().whitespace_nowrap().when(i % 6 == 0, |d| {
                        d.child(if i == 0 { say("Now").to_string() } else { h.time.clone() })
                    })
                }),
            ))
    }

    fn days_part(&self, f: &Forecast) -> Div {
        let unit = self.config.fahrenheit;
        let today = f.days.first().map(|d| d.date.clone()).unwrap_or_default();
        // The week's lowest and highest: each day's bar is its part of that range.
        let low = f.days.iter().map(|d| d.low).fold(f64::INFINITY, f64::min);
        let span = (f.days.iter().map(|d| d.high).fold(f64::NEG_INFINITY, f64::max) - low).max(1.);
        island(&self.look).w_full().py(px(16.)).px(px(20.)).flex().flex_col().gap(px(10.)).child(self.label("This week")).children(
            f.days.iter().map(|d| {
                div()
                    .w_full()
                    .h(px(40.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(div().w(px(58.)).text_size(px(17.)).font_weight(FontWeight::MEDIUM).child(say(day_name(&d.date, &today))))
                    // Today's own code counts the night that has passed: it shows the weather now instead.
                    .child(if d.date == today { self.glyph(f.code, f.is_day, 3.) } else { self.glyph(d.code, true, 3.) })
                    .child(
                        div()
                            .w(px(36.))
                            .text_size(px(13.))
                            .text_color(solid(self.look.accent_text))
                            .child(if d.rain >= 5 { format!("{}%", d.rain) } else { String::new() }),
                    )
                    .child(div().w(px(36.)).text_right().text_size(px(17.)).text_color(self.secondary()).child(degrees(d.low, unit)))
                    .child(
                        div().flex_1().h(px(6.)).rounded_full().bg(control_fill(&self.look)).relative().child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(relative(((d.low - low) / span) as f32))
                                .w(relative(((d.high - d.low) / span).max(0.04) as f32))
                                .rounded_full()
                                .bg(solid(self.look.accent)),
                        ),
                    )
                    .child(div().w(px(36.)).text_right().text_size(px(17.)).font_weight(FontWeight::MEDIUM).child(degrees(d.high, unit)))
            }),
        )
    }

    fn details_part(&self, f: &Forecast) -> Div {
        let today = f.days.first();
        let wind = if self.config.fahrenheit { format!("{:.0} mph", f.wind / 1.609) } else { format!("{:.0} km/h", f.wind) };
        let uv = today.map(|d| d.uv).filter(|u| u.is_finite());
        let rain = today.map(|d| d.rain_mm).filter(|r| r.is_finite());
        let cells = [
            ("Humidity", if f.humidity.is_finite() { format!("{:.0}%", f.humidity) } else { "–".into() }),
            ("Wind", if f.wind.is_finite() { wind } else { "–".into() }),
            ("UV index", uv.map_or("–".into(), |u| format!("{:.0} · {}", u, say(uv_words(u))))),
            ("Rain today", rain.map_or("–".into(), |r| amount(r, self.config.fahrenheit))),
            ("Sunrise", today.map_or("–".into(), |d| d.sunrise.clone())),
            ("Sunset", today.map_or("–".into(), |d| d.sunset.clone())),
        ];
        let cell = |(name, value): &(&str, String)| {
            island(&self.look)
                .flex_1()
                .p(px(18.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(self.label(name))
                .child(div().text_size(px(24.)).font_weight(FontWeight::MEDIUM).child(value.clone()))
        };
        div().w_full().flex().flex_col().gap(px(INSET)).children(cells.chunks(2).map(|pair| {
            div().flex().gap(px(INSET)).child(cell(&pair[0])).child(cell(&pair[1]))
        }))
    }

    fn note(&self, text: String) -> Div {
        island(&self.look).w_full().p(px(20.)).text_color(self.secondary()).child(text)
    }

    fn forecast_parts(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let key = self.key(self.page);
        let problem = self.problems.get(&key);
        let mut parts: Vec<gpui::AnyElement> = vec![];
        match self.forecasts.get(&key).cloned() {
            Some(f) => {
                parts.push(self.now_part(&f, cx).into_any_element());
                if let Some(p) = problem {
                    parts.push(self.note(format!("{p}. Showing the last forecast.")).into_any_element());
                }
                parts.push(self.hours_part(&f).into_any_element());
                parts.push(self.rain_part(&f).into_any_element());
                parts.push(self.days_part(&f).into_any_element());
                parts.push(self.details_part(&f).into_any_element());
                parts.push(
                    div()
                        .w_full()
                        .text_center()
                        .text_size(px(13.))
                        .text_color(self.secondary())
                        .child(format!("{} · Open-Meteo", age(f.fetched, forecast::now())))
                        .into_any_element(),
                );
            }
            None => {
                let text = match (problem, self.loading.contains(&key)) {
                    (_, true) => say("Getting the forecast…").to_string(),
                    (Some(p), _) => p.clone(),
                    (None, _) => say("No forecast yet").to_string(),
                };
                parts.push(self.note(text).into_any_element());
            }
        }
        parts
    }

    /// A place in the Places list: name, region, and its temperature and glyph if a forecast is cached.
    fn place_row(&self, page: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let key = self.key(page);
        let f = self.forecasts.get(&key);
        let (name, region) = match page {
            0 => (
                f.map_or_else(|| self.config.city.clone(), |f| f.place.clone()),
                say("Settings › Weather").to_string(),
            ),
            i => (self.places[i - 1].name.clone(), self.places[i - 1].region.clone()),
        };
        let name = if name.is_empty() { say("No city set").to_string() } else { name };
        island(&self.look)
            .id(("place", page))
            .w_full()
            .h(px(84.))
            .pl(px(20.))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            .when(page == self.page, |d| d.border_2().border_color(solid(self.look.accent)))
            .active(|d| d.opacity(0.7))
            .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(page == 0, |d| d.child(icon(Icon::Location, px(16.), solid(self.look.accent_text))))
                            .child(div().text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).truncate().child(name)),
                    )
                    .child(div().text_size(px(13.)).text_color(self.secondary()).truncate().child(region)),
            )
            .children(f.map(|f| self.glyph(f.code, f.is_day, 3.5)))
            .children(f.map(|f| {
                div()
                    .w(px(64.))
                    .text_right()
                    .text_size(px(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(degrees(f.temp, self.config.fahrenheit))
            }))
            .when(page > 0, |d| {
                d.child(self.round(("remove", page), Icon::Close).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.remove(page - 1, cx)
                })))
            })
            .into_any_element()
    }

    fn places_bar(&self, cx: &mut Context<Self>) -> Div {
        self.bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .child(self.round("back", Icon::Back).on_click(cx.listener(|this, _, _, cx| {
                    this.view = View::Forecast;
                    cx.notify();
                })))
                .child(div().flex_1().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Places")))
                .child(self.round("add", Icon::Search).on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx)))),
        )
    }

    fn search_bar(&self, cx: &mut Context<Self>) -> Div {
        self.bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .child(self.round("back", Icon::Back).on_click(cx.listener(|this, _, _, cx| this.open_places(cx))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(40.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(control_fill(&self.look))
                        .child(div().flex_1().min_w_0().child(self.field.clone())),
                ),
        )
    }

    fn search_parts(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let typed = self.field.read(cx).text().trim().chars().count();
        if let Some(p) = &self.search_problem {
            return vec![self.note(p.clone()).into_any_element()];
        }
        if self.results.is_empty() {
            let text = if typed < 2 {
                "Type a city's name"
            } else if self.searching {
                "Searching…"
            } else {
                "No place found"
            };
            return vec![self.note(say(text).to_string()).into_any_element()];
        }
        vec![
            island(&self.look)
                .w_full()
                .py(px(6.))
                .flex()
                .flex_col()
                .children(self.results.iter().enumerate().map(|(i, p)| {
                    let place = p.clone();
                    div()
                        .id(("result", i))
                        .w_full()
                        .min_h(px(TOUCH + 12.))
                        .px(px(20.))
                        .py(px(8.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .active(|d| d.bg(control_fill(&self.look)))
                        .on_click(cx.listener(move |this, _, _, cx| this.add(place.clone(), cx)))
                        .child(div().text_size(px(18.)).font_weight(FontWeight::MEDIUM).child(p.name.clone()))
                        .child(div().text_size(px(13.)).text_color(self.secondary()).child(p.region.clone()))
                }))
                .into_any_element(),
        ]
    }
}

impl Render for Weather {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let (Some(m), Some(f)) = (&self.moving, self.forecasts.get(&self.key(self.page))) {
            let (glyph, day, shown) = (describe(f.code).1, f.is_day, self.view == View::Forecast);
            m.update(cx, |m, _| m.set(glyph, day, shown));
        }
        let (parts, bar, id) = match self.view {
            View::Forecast => (self.forecast_parts(cx), self.forecast_bar(cx), "forecast"),
            View::Places => {
                let mut rows: Vec<gpui::AnyElement> = (0..self.pages()).map(|p| self.place_row(p, cx)).collect();
                rows.push(
                    div()
                        .w_full()
                        .pt(px(4.))
                        .text_center()
                        .text_size(px(13.))
                        .text_color(self.secondary())
                        .child(say("Swipe the temperature to go from place to place"))
                        .into_any_element(),
                );
                (rows, self.places_bar(cx), "places")
            }
            View::Search => (self.search_parts(cx), self.search_bar(cx), "search"),
        };
        div()
            .size_full()
            .relative()
            .key_context("Weather")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(
                div()
                    .id(id)
                    .size_full()
                    .overflow_y_scroll()
                    // Else a sideways pan (the swipe between places) scrolls the page down.
                    .restrict_scroll_to_axis()
                    .px(px(INSET))
                    .pt(px(content_top() + INSET))
                    .pb(px(GESTURE_INSET + INSET))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(INSET))
                    .children(parts.into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
            )
            .child(bar)
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        forecast::selftest();
        return println!("weather selftest ok");
    }
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        denial_look_gpui::input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Weather".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Weather".into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Weather::new(window, cx)),
        );
        cx.spawn(async move |cx| {
            let Ok(window) = open.await else { return };
            let _ = window.update(cx, |view, window, cx| window.focus(&view.focus_handle(cx), cx));
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
