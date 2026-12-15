//! The World, Timer and Stopwatch tabs, and the tab bar.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use denial_look::INSET;
use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT};
use denial_look_gpui::{control_fill, glass_group, island, say, solid};
use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, div, prelude::*, px};
use serde_json::json;

use crate::{Clock, SOUNDS, Tab, tell_helper};

/// The cities World offers: (IANA zone, name).
const CITIES: [(&str, &str); 20] = [
    ("Pacific/Honolulu", "Honolulu"),
    ("America/Los_Angeles", "Los Angeles"),
    ("America/Chicago", "Chicago"),
    ("America/New_York", "New York"),
    ("America/Toronto", "Toronto"),
    ("America/Sao_Paulo", "São Paulo"),
    ("Europe/London", "London"),
    ("Europe/Paris", "Paris"),
    ("Europe/Berlin", "Berlin"),
    ("Africa/Cairo", "Cairo"),
    ("Europe/Istanbul", "Istanbul"),
    ("Europe/Moscow", "Moscow"),
    ("Asia/Dubai", "Dubai"),
    ("Asia/Kolkata", "Mumbai"),
    ("Asia/Singapore", "Singapore"),
    ("Asia/Hong_Kong", "Hong Kong"),
    ("Asia/Seoul", "Seoul"),
    ("Asia/Tokyo", "Tokyo"),
    ("Australia/Sydney", "Sydney"),
    ("Pacific/Auckland", "Auckland"),
];
const TIMER_PRESETS: [u64; 7] = [1, 3, 5, 10, 15, 30, 60];
const TIMER_FILE: &str = "/run/user/1000/tetris-clock/timer.json";

fn now_unix() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// When the helper's timer ends, if one runs.
pub fn read_timer() -> Option<f64> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(TIMER_FILE).ok()?).ok()?;
    v.get("at")?.as_f64().filter(|&at| at > now_unix())
}

/// 83.456 s is "01:23.45" with hundredths; 3725 s is "1:02:05" without.
pub fn clock_text(d: Duration, hundredths: bool) -> String {
    let s = d.as_secs();
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    let mut out = if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m:02}:{sec:02}") };
    if hundredths {
        out += &format!(".{:02}", d.subsec_millis() / 10);
    }
    out
}

/// The time in `zone`: "HH:MM", the day against here ("Today", "Tomorrow", "Yesterday") and the hours ahead or behind.
pub fn zone_time(zone: &str) -> Option<(String, String)> {
    let tz = jiff::tz::TimeZone::get(zone).ok()?;
    let now = jiff::Timestamp::now();
    let there = now.to_zoned(tz);
    let here = now.to_zoned(jiff::tz::TimeZone::system());
    let day = match (there.date() - here.date()).get_days() {
        0 => "Today",
        d if d > 0 => "Tomorrow",
        _ => "Yesterday",
    };
    let diff = there.offset().seconds() - here.offset().seconds();
    let hours = diff as f64 / 3600.0;
    let ahead = if diff == 0 {
        String::new()
    } else if diff % 3600 == 0 {
        format!(", {:+}h", diff / 3600)
    } else {
        format!(", {hours:+.1}h")
    };
    Some((format!("{:02}:{:02}", there.hour(), there.minute()), format!("{day}{ahead}")))
}

impl Clock {
    pub(crate) fn tick(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            Tab::Alarms => {}
            Tab::Timer => {
                self.timer_end = read_timer();
                cx.notify();
            }
            _ => cx.notify(),
        }
    }

    pub(crate) fn tab_bar(&self, cx: &mut Context<Self>) -> Div {
        let tabs = [(Tab::Alarms, "Alarms"), (Tab::World, "World"), (Tab::Timer, "Timer"), (Tab::Stopwatch, "Stopwatch")];
        div()
            .absolute()
            .bottom(px(GESTURE_INSET))
            .left(px(INSET))
            .right(px(INSET))
            .h(px(GROUP_HEIGHT))
            .child(glass_group(&self.look).size_full().flex().items_center().px(px(6.)).gap(px(4.)).children(
                tabs.into_iter().map(|(tab, name)| {
                    let on = self.tab == tab;
                    div()
                        .id(name)
                        .flex_1()
                        .h(px(GROUP_HEIGHT - 12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .when(on, |d| d.bg(control_fill(&self.look)))
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(solid(if on { self.look.accent_text } else { self.look.palette.secondary }))
                        .child(say(name))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.tab = tab;
                            this.editing = None;
                            this.picking = false;
                            this.timer_end = read_timer();
                            cx.notify();
                        }))
                }),
            ))
    }

    fn big(&self, text: String, size: f32) -> Div {
        div().text_size(px(size)).font_weight(FontWeight::SEMIBOLD).child(text)
    }

    fn quiet(&self, text: String) -> Div {
        div().text_size(px(14.)).text_color(solid(self.look.palette.secondary)).child(text)
    }

    /// A wide button; `on` fills it with the accent.
    fn wide(&self, id: &'static str, text: &str, on: bool) -> gpui::Stateful<Div> {
        self.chip(id, say(text).to_string(), on).flex_1().h(px(56.)).text_size(px(17.))
    }

    pub(crate) fn world(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let here = jiff::Zoned::now();
        out.push(
            island(&self.look)
                .w_full()
                .p(px(20.))
                .flex()
                .flex_col()
                .items_center()
                .child(self.big(format!("{:02}:{:02}:{:02}", here.hour(), here.minute(), here.second()), 64.))
                .child(self.quiet(here.strftime("%A, %-d %B").to_string()))
                .into_any_element(),
        );
        if self.picking {
            out.push(
                island(&self.look)
                    .w_full()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(self.label("Cities"))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(CITIES.iter().enumerate().map(|(n, (zone, name))| {
                        let on = self.store.world.iter().any(|z| z == zone);
                        self.chip(("city", n), say(*name).to_string(), on).on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.change(cx, |s| {
                                    if let Some(at) = s.world.iter().position(|z| z == zone) {
                                        s.world.remove(at);
                                    } else {
                                        s.world.push(zone.to_string());
                                    }
                                })
                            },
                        ))
                    })))
                    .into_any_element(),
            );
            return out;
        }
        if self.store.world.is_empty() {
            out.push(self.quiet(say("Tap Cities to add a city.").to_string()).into_any_element());
        }
        for zone in &self.store.world {
            let name = CITIES.iter().find(|(z, _)| z == zone).map_or_else(
                || zone.rsplit('/').next().unwrap_or(zone).replace('_', " "),
                |(_, n)| say(*n).to_string(),
            );
            let Some((time, day)) = zone_time(zone) else { continue };
            out.push(
                island(&self.look)
                    .w_full()
                    .px(px(20.))
                    .py(px(14.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().child(self.big(name, 20.)).child(self.quiet(day)))
                    .child(self.big(time, 40.))
                    .into_any_element(),
            );
        }
        out
    }

    fn start_timer(&mut self, secs: u64, cx: &mut Context<Self>) {
        tell_helper(json!({"timer": secs, "sound": self.store.timer_sound}));
        self.timer_end = Some(now_unix() + secs as f64);
        self.timer_paused = None;
        cx.notify();
    }

    pub(crate) fn timer(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let left = self
            .timer_end
            .map(|end| (end - now_unix()).max(0.0).ceil() as u64)
            .or(self.timer_paused);
        if let Some(left) = left {
            let running = self.timer_end.is_some();
            out.push(
                island(&self.look)
                    .w_full()
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(self.big(clock_text(Duration::from_secs(left), false), 84.))
                    .child(self.quiet(say(if running { "Rings at the end, also when Clock is closed" } else { "Paused" }).to_string()))
                    .into_any_element(),
            );
            out.push(
                div()
                    .w_full()
                    .flex()
                    .gap(px(INSET))
                    .child(self.wide("cancel", "Cancel", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        tell_helper(json!({"timer_cancel": true}));
                        this.timer_end = None;
                        this.timer_paused = None;
                        cx.notify();
                    })))
                    .child(if running {
                        self.wide("pause", "Pause", true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            tell_helper(json!({"timer_cancel": true}));
                            this.timer_end = None;
                            this.timer_paused = Some(left.max(1));
                            cx.notify();
                        }))
                    } else {
                        self.wide("resume", "Resume", true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.start_timer(left.max(1), cx)
                        }))
                    })
                    .into_any_element(),
            );
            return out;
        }

        let secs = self.store.timer_secs;
        let step = |id: &'static str, text: &str, delta: i64| {
            self.chip(id, text.to_string(), false).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.change(cx, |s| s.timer_secs = (s.timer_secs as i64 + delta).clamp(1, 86400) as u64)
            }))
        };
        out.push(
            island(&self.look)
                .w_full()
                .p(px(20.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .child(div().flex().gap(px(6.)).child(step("m+", "+1 min", 60)).child(step("s+", "+10 s", 10)))
                .child(self.big(clock_text(Duration::from_secs(secs), false), 84.))
                .child(div().flex().gap(px(6.)).child(step("m-", "−1 min", -60)).child(step("s-", "−10 s", -10)))
                .into_any_element(),
        );
        out.push(
            island(&self.look)
                .w_full()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.label("Quick"))
                .child(div().flex().flex_wrap().gap(px(8.)).children(TIMER_PRESETS.iter().map(|&m| {
                    self.chip(("preset", m as usize), format!("{m} min"), secs == m * 60).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.change(cx, |s| s.timer_secs = m * 60),
                    ))
                })))
                .child(self.label("Sound"))
                .child(div().flex().flex_wrap().gap(px(8.)).children(SOUNDS.iter().enumerate().map(|(n, (key, name))| {
                    self.chip(("tsound", n), say(*name).to_string(), self.store.timer_sound == *key).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.change(cx, |s| s.timer_sound = key.to_string())),
                    )
                })))
                .into_any_element(),
        );
        out.push(
            div()
                .w_full()
                .flex()
                .child(self.wide("start", "Start", true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.start_timer(secs, cx)
                })))
                .into_any_element(),
        );
        out
    }

    fn elapsed(&self) -> Duration {
        self.watch_banked + self.watch_since.map_or(Duration::ZERO, |t| t.elapsed())
    }

    pub(crate) fn stopwatch(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let running = self.watch_since.is_some();
        let total = self.elapsed();
        let mut out = vec![
            island(&self.look)
                .w_full()
                .p(px(24.))
                .flex()
                .justify_center()
                .child(self.big(clock_text(total, true), 72.))
                .into_any_element(),
            div()
                .w_full()
                .flex()
                .gap(px(INSET))
                .child(if running {
                    self.wide("lap", "Lap", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let at = this.elapsed();
                        this.laps.push(at);
                        cx.notify();
                    }))
                } else {
                    self.wide("reset", "Reset", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.watch_banked = Duration::ZERO;
                        this.laps.clear();
                        cx.notify();
                    }))
                })
                .child(self.wide("go", if running { "Stop" } else { "Start" }, true).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        match this.watch_since.take() {
                            Some(since) => this.watch_banked += since.elapsed(),
                            None => this.watch_since = Some(Instant::now()),
                        }
                        cx.notify();
                    },
                )))
                .into_any_element(),
        ];
        if !self.laps.is_empty() {
            let mut list = island(&self.look).w_full().p(px(16.)).flex().flex_col().gap(px(8.));
            let mut before = Duration::ZERO;
            let mut rows = vec![];
            for (n, &at) in self.laps.iter().enumerate() {
                rows.push(
                    div()
                        .flex()
                        .justify_between()
                        .child(self.quiet(format!("{} {}", say("Lap"), n + 1)))
                        .child(div().text_size(px(17.)).child(clock_text(at - before, true)))
                        .child(self.quiet(clock_text(at, true))),
                );
                before = at;
            }
            rows.reverse(); // newest on top
            list = list.child(self.label("Laps")).children(rows);
            out.push(list.into_any_element());
        }
        out
    }
}
