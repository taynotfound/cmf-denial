//! Clock (CMF): four tabs. Alarms (tetris-clock.service rings them: a list with switches; tap one to edit its time,
//! days and sound), World (the time in other cities), Timer (rung by the helper, so it ends on time while the app
//! is closed or the phone sleeps) and Stopwatch (with laps). Alarms, cities and the timer's settings are saved to
//! ~/.config/tetris-clock/alarms.json as they change; the helper reads the file again within two seconds.

mod tabs;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use denial_look::mobile::{GROUP_HEIGHT, content_bottom, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::TextInput;
use denial_look_gpui::{backing, control_fill, glass_group, island, say, solid};
use gpui::{
    App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, KeyBinding,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div,
    prelude::*, px, size,
};
use gpui_platform::application;
use serde_json::{Value, json};

actions!(clock, [Back]);

/// Our sounds (tetris-rice), as the helper names them.
const SOUNDS: [(&str, &str); 8] = [
    ("dots", "Dots"),
    ("rise", "Rise"),
    ("bells", "Bells"),
    ("classic", "Classic"),
    ("gentle", "Gentle"),
    ("sunrise", "Sunrise"),
    ("groove", "Groove"),
    ("chip", "Chip"),
];
const DAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
const SNOOZES: [u64; 4] = [5, 10, 15, 20];

#[derive(Clone, Debug, PartialEq)]
struct Alarm {
    id: String,
    hour: u32,
    minute: u32,
    /// 0 is Monday; none rings once.
    days: Vec<u32>,
    enabled: bool,
    label: String,
    sound: String,
}

impl Alarm {
    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            id: v.get("id")?.as_str()?.to_string(),
            hour: v.get("hour")?.as_u64()?.min(23) as u32,
            minute: v.get("minute")?.as_u64()?.min(59) as u32,
            days: v
                .get("days")
                .and_then(Value::as_array)
                .map(|d| d.iter().filter_map(Value::as_u64).filter(|d| *d < 7).map(|d| d as u32).collect())
                .unwrap_or_default(),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            label: v.get("label").and_then(Value::as_str).unwrap_or("").to_string(),
            sound: v.get("sound").and_then(Value::as_str).unwrap_or("dots").to_string(),
        })
    }

    fn to_json(&self) -> Value {
        json!({"id": self.id, "hour": self.hour, "minute": self.minute, "days": self.days,
               "enabled": self.enabled, "label": self.label, "sound": self.sound})
    }

    fn days_text(&self) -> String {
        let mut d = self.days.clone();
        d.sort();
        match d.as_slice() {
            [] => "Once".into(),
            [0, 1, 2, 3, 4, 5, 6] => "Every day".into(),
            [0, 1, 2, 3, 4] => "Weekdays".into(),
            [5, 6] => "Weekends".into(),
            _ => {
                const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                d.iter().map(|&i| NAMES[i as usize]).collect::<Vec<_>>().join(" ")
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Store {
    snooze: u64,
    alarms: Vec<Alarm>,
    /// World tab: IANA zone names.
    world: Vec<String>,
    /// Timer tab: the length last set, in seconds, and its sound.
    timer_secs: u64,
    timer_sound: String,
}

impl Store {
    fn path() -> PathBuf {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/home/tay".into());
        home.join(".config/tetris-clock/alarms.json")
    }

    fn parse(text: &str) -> Self {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        Self {
            snooze: v.get("snooze").and_then(Value::as_u64).unwrap_or(10).clamp(1, 60),
            alarms: v
                .get("alarms")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Alarm::from_json).collect())
                .unwrap_or_default(),
            world: v
                .get("world")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_else(|| vec!["Europe/London".into(), "America/New_York".into(), "Asia/Tokyo".into()]),
            timer_secs: v.get("timer_secs").and_then(Value::as_u64).unwrap_or(300).clamp(1, 86400),
            timer_sound: v.get("timer_sound").and_then(Value::as_str).unwrap_or("chip").to_string(),
        }
    }

    fn load() -> Self {
        Self::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default())
    }

    fn text(&self) -> String {
        let alarms: Vec<Value> = self.alarms.iter().map(Alarm::to_json).collect();
        serde_json::to_string_pretty(&json!({"snooze": self.snooze, "alarms": alarms,
            "world": self.world, "timer_secs": self.timer_secs, "timer_sound": self.timer_sound})).unwrap()
    }

    /// Written to a side file and renamed over, so the helper never reads half a file.
    fn save(&self) {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        let done = std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(&tmp, self.text()))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(error) = done {
            eprintln!("clock: saving {}: {error}", path.display());
        }
    }

    fn new_id(&self) -> String {
        let n = (1..).find(|n| !self.alarms.iter().any(|a| a.id == format!("a{n}"))).unwrap();
        format!("a{n}")
    }
}

/// Files in ~/Music/Alarms, offered as "own:NAME".
fn own_sounds() -> Vec<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/home/tay".into());
    let mut names: Vec<String> = std::fs::read_dir(home.join("Music/Alarms"))
        .map(|dir| {
            dir.filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Sends one request to the helper's socket (a test ring); its answer is not needed.
fn tell_helper(request: Value) {
    use std::io::Write;
    let path = "/run/user/1000/tetris-clock/sock";
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(mut s) => {
            let _ = s.write_all(format!("{request}\n").as_bytes());
        }
        Err(error) => eprintln!("clock: {path}: {error}"),
    }
}

struct Clock {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    store: Store,
    /// The alarm being edited, by index.
    editing: Option<usize>,
    own: Vec<String>,
    /// The alarm editor's label, saved as it is typed.
    label_field: Entity<TextInput>,
    tab: Tab,
    /// World tab: the city list is open to add or remove cities.
    picking: bool,
    /// Timer tab: when the helper's timer ends (Unix seconds), from timer.json; or the seconds left while paused.
    timer_end: Option<f64>,
    timer_paused: Option<u64>,
    /// Stopwatch: running since, time banked before, laps (total at each).
    watch_since: Option<Instant>,
    watch_banked: Duration,
    laps: Vec<Duration>,
    _tick: gpui::Task<()>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Alarms,
    World,
    Timer,
    Stopwatch,
}

impl Focusable for Clock {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Clock {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        // Redraws while something on screen counts: often for the stopwatch, each second otherwise.
        let tick = cx.spawn(async |this, cx| {
            loop {
                let fast = this.update(cx, |v, _| v.tab == Tab::Stopwatch && v.watch_since.is_some()).unwrap_or(false);
                async_io::Timer::after(Duration::from_millis(if fast { 40 } else { 500 })).await;
                if this.update(cx, |v, cx| v.tick(cx)).is_err() {
                    return;
                }
            }
        });
        let label_field = cx.new(|cx| TextInput::new(say("Label, shown when it rings").to_string(), &look, 1, cx));
        cx.observe(&label_field, |this: &mut Self, field, cx| {
            let text = field.read(cx).text().to_string();
            let i = this.editing;
            if i.and_then(|i| this.store.alarms.get(i)).is_some_and(|a| a.label != text) {
                this.edit(cx, |a| a.label = text);
            }
        })
        .detach();
        Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            store: Store::load(),
            editing: None,
            own: own_sounds(),
            label_field,
            tab: Tab::Alarms,
            picking: false,
            timer_end: tabs::read_timer(),
            timer_paused: None,
            watch_since: None,
            watch_banked: Duration::ZERO,
            laps: vec![],
            _tick: tick,
        }
    }

    fn open_alarm(&mut self, i: usize, cx: &mut Context<Self>) {
        let label = self.store.alarms.get(i).map(|a| a.label.clone()).unwrap_or_default();
        // Set before `editing`, so the field's own change is not taken for an edit.
        self.editing = None;
        self.label_field.update(cx, |f, cx| f.set_text(label, cx));
        self.editing = Some(i);
        self.own = own_sounds();
        cx.notify();
    }

    /// Back leaves the editor first, then closes the window.
    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() || std::mem::take(&mut self.picking) {
            cx.notify();
        } else if self.tab != Tab::Alarms {
            self.tab = Tab::Alarms;
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Store)) {
        f(&mut self.store);
        self.store.save();
        cx.notify();
    }

    fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Alarm)) {
        if let Some(i) = self.editing {
            self.change(cx, |s| {
                if let Some(a) = s.alarms.get_mut(i) {
                    f(a);
                    a.enabled = true;
                }
            });
        }
    }

    fn label(&self, text: &str) -> Div {
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(solid(self.look.accent_text))
            .child(say(text.to_string()).to_uppercase())
    }

    /// A round or pill button; `on` fills it with the accent.
    fn chip(&self, id: impl Into<gpui::ElementId>, text: String, on: bool) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .px(px(14.))
            .h(px(40.))
            .min_w(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if on { solid(self.look.accent) } else { control_fill(&self.look) })
            .text_color(solid(if on { self.look.on_accent } else { self.look.palette.foreground }))
            .child(text)
    }

    fn switch(&self, on: bool) -> Div {
        div()
            .w(px(52.))
            .h(px(30.))
            .rounded_full()
            .p(px(3.))
            .flex()
            .when(on, |d| d.justify_end())
            .bg(if on { solid(self.look.accent) } else { control_fill(&self.look) })
            .child(div().size(px(24.)).rounded_full().bg(solid(if on {
                self.look.on_accent
            } else {
                self.look.palette.secondary
            })))
    }

    fn top_group(&self, cx: &mut Context<Self>) -> Div {
        let title = match (self.tab, self.editing.is_some()) {
            (Tab::Alarms, true) => "Edit alarm",
            (Tab::Alarms, false) => "Alarms",
            (Tab::World, _) => "World clock",
            (Tab::Timer, _) => "Timer",
            (Tab::Stopwatch, _) => "Stopwatch",
        };
        let button = if self.tab == Tab::World {
            self.chip("pick", say(if self.picking { "Done" } else { "Cities" }).to_string(), self.picking)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.picking = !this.picking;
                    cx.notify();
                }))
        } else if self.tab != Tab::Alarms {
            div().id("none")
        } else if self.editing.is_some() {
            self.chip("done", say("Done").to_string(), true)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.editing = None;
                    cx.notify();
                }))
        } else {
            self.chip("add", "+".into(), true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let id = this.store.new_id();
                this.change(cx, |s| {
                    s.alarms.push(Alarm {
                        id,
                        hour: 7,
                        minute: 0,
                        days: vec![],
                        enabled: true,
                        label: String::new(),
                        sound: "sunrise".into(),
                    })
                });
                this.open_alarm(this.store.alarms.len() - 1, cx);
            }))
        };
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT)).child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .justify_between()
                .pl(px(17.))
                .pr(px(8.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say(title)))
                .child(button),
        )
    }

    fn list(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut out = vec![];
        if self.store.alarms.is_empty() {
            out.push(
                island(&self.look)
                    .w_full()
                    .p(px(20.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say("No alarms. Tap + to add one."))
                    .into_any_element(),
            );
        }
        for (i, a) in self.store.alarms.iter().enumerate() {
            let sub = [a.days_text(), a.label.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>();
            let row = island(&self.look)
                .w_full()
                .px(px(20.))
                .py(px(14.))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id(("open", i))
                        .flex_1()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open_alarm(i, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(44.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(solid(if a.enabled {
                                    self.look.palette.foreground
                                } else {
                                    self.look.palette.secondary
                                }))
                                .child(format!("{:02}:{:02}", a.hour, a.minute)),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(solid(self.look.palette.secondary))
                                .child(sub.join(" · ")),
                        ),
                )
                .child(div().id(("on", i)).child(self.switch(a.enabled)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.change(cx, |s| s.alarms[i].enabled = !s.alarms[i].enabled);
                    },
                )));
            out.push(row.into_any_element());
        }
        let snooze = self.store.snooze;
        out.push(
            island(&self.look)
                .w_full()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.label("Snooze"))
                .child(div().flex().flex_wrap().gap(px(8.)).children(SNOOZES.iter().map(|&m| {
                    self.chip(("snooze", m as usize), format!("{m} min"), m == snooze).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.change(cx, |s| s.snooze = m),
                    ))
                })))
                .into_any_element(),
        );
        out
    }

    fn editor(&self, i: usize, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let Some(a) = self.store.alarms.get(i) else { return vec![] };
        // A column of +, the number, -; each step wraps.
        let stepper = |name: &'static str, value: u32, steps: [i32; 2], modulo: u32, hour: bool| {
            let tap = move |delta: i32| {
                move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.edit(cx, |a| {
                        let field = if hour { &mut a.hour } else { &mut a.minute };
                        *field = (*field as i32 + delta).rem_euclid(modulo as i32) as u32;
                    })
                }
            };
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(self.chip((name, 0usize), format!("+{}", steps[1]), false).on_click(cx.listener(tap(steps[1]))))
                        .when(steps[0] != steps[1], |d| {
                            d.child(self.chip((name, 1usize), format!("+{}", steps[0]), false).on_click(cx.listener(tap(steps[0]))))
                        }),
                )
                .child(div().text_size(px(72.)).font_weight(FontWeight::SEMIBOLD).child(format!("{value:02}")))
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(self.chip((name, 2usize), format!("−{}", steps[1]), false).on_click(cx.listener(tap(-steps[1]))))
                        .when(steps[0] != steps[1], |d| {
                            d.child(self.chip((name, 3usize), format!("−{}", steps[0]), false).on_click(cx.listener(tap(-steps[0]))))
                        }),
                )
        };
        let time = island(&self.look)
            .w_full()
            .p(px(16.))
            .flex()
            .justify_center()
            .items_center()
            .gap(px(18.))
            .child(stepper("hour", a.hour, [1, 1], 24, true))
            .child(div().text_size(px(72.)).font_weight(FontWeight::SEMIBOLD).child(":"))
            .child(stepper("minute", a.minute, [1, 5], 60, false));

        let label = island(&self.look)
            .w_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.label("Label"))
            .child(
                div()
                    .h(px(48.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .rounded(px(14.))
                    .bg(control_fill(&self.look))
                    .child(div().flex_1().min_w_0().child(self.label_field.clone())),
            );

        let days = island(&self.look)
            .w_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.label("Repeat"))
            .child(div().flex().justify_between().children(DAYS.iter().enumerate().map(|(d, name)| {
                let d = d as u32;
                self.chip(("day", d as usize), name.to_string(), a.days.contains(&d)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.edit(cx, |a| {
                            if let Some(at) = a.days.iter().position(|x| *x == d) {
                                a.days.remove(at);
                            } else {
                                a.days.push(d);
                                a.days.sort();
                            }
                        })
                    },
                ))
            })))
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(a.days_text()),
            );

        let mut choices: Vec<(String, String)> =
            SOUNDS.iter().map(|(k, n)| (k.to_string(), say(*n).to_string())).collect();
        choices.extend(self.own.iter().map(|f| (format!("own:{f}"), f.clone())));
        let sound = island(&self.look)
            .w_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.label("Sound"))
            .child(div().flex().flex_wrap().gap(px(8.)).children(choices.into_iter().enumerate().map(
                |(n, (key, name))| {
                    let on = key == a.sound;
                    self.chip(("sound", n), name, on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let key = key.clone();
                        this.edit(cx, |a| a.sound = key);
                    }))
                },
            )))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say("Own sounds: put files in Music/Alarms.")),
            );

        let actions = div()
            .w_full()
            .flex()
            .gap(px(INSET))
            .child(
                self.chip("try", say("Try it").to_string(), false).flex_1().h(px(52.)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, _| {
                        if let Some(a) = this.store.alarms.get(i) {
                            tell_helper(json!({"test": 1, "sound": a.sound}));
                        }
                    },
                )),
            )
            .child(
                self.chip("delete", say("Delete").to_string(), false).flex_1().h(px(52.)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.editing = None;
                        this.change(cx, |s| {
                            if i < s.alarms.len() {
                                s.alarms.remove(i);
                            }
                        });
                    },
                )),
            );
        vec![time.into_any_element(), label.into_any_element(), days.into_any_element(), sound.into_any_element(), actions.into_any_element()]
    }
}

impl Render for Clock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let islands = match (self.tab, self.editing) {
            (Tab::Alarms, Some(i)) => self.editor(i, cx),
            (Tab::Alarms, None) => self.list(cx),
            (Tab::World, _) => self.world(cx),
            (Tab::Timer, _) => self.timer(cx),
            (Tab::Stopwatch, _) => self.stopwatch(cx),
        };
        let content = div()
            .id(match (self.tab, self.editing) {
                (Tab::Alarms, Some(_)) => "editor",
                (Tab::Alarms, None) => "list",
                (Tab::World, _) => "world",
                (Tab::Timer, _) => "timer",
                (Tab::Stopwatch, _) => "stopwatch",
            })
            .size_full()
            .overflow_y_scroll()
            .px(px(INSET))
            .pt(px(content_top()))
            .pb(px(content_bottom(0.0, GROUP_HEIGHT + INSET, 0.0)))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(INSET))
            .children(islands.into_iter().map(|i| div().w_full().max_w(px(560.)).child(i)));
        div()
            .size_full()
            .relative()
            .key_context("Clock")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(div().absolute().top(px(INSET)).left_0().right_0().bottom_0().child(content))
            .child(self.top_group(cx))
            .when(self.editing.is_none(), |d| d.child(self.tab_bar(cx)))
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        return selftest();
    }
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        denial_look_gpui::input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let open = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: WindowBackgroundAppearance::Transparent,
                    titlebar: Some(TitlebarOptions { title: Some("Clock".into()), ..Default::default() }),
                    app_id: Some("dev.tetris.Clock".into()),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Clock::new(window, cx)),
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

/// The file round trip and the day names, without a window.
fn selftest() {
    let text = r#"{"snooze": 5, "alarms": [{"id": "a1", "hour": 6, "minute": 30, "days": [0,1,2,3,4],
        "enabled": false, "label": "Work", "sound": "own:x.mp3"}, {"id": "a2", "hour": 99, "minute": 0}]}"#;
    let s = Store::parse(text);
    assert_eq!(s.snooze, 5);
    assert_eq!(s.alarms.len(), 2);
    assert_eq!(s.alarms[0].days_text(), "Weekdays");
    assert_eq!(s.alarms[1].hour, 23);
    assert_eq!(s.alarms[1].days_text(), "Once");
    assert_eq!(Store::parse(&s.text()), s);
    assert_eq!(s.new_id(), "a3");
    assert_eq!(Store::parse("garbage").alarms.len(), 0);
    assert_eq!(s.world.len(), 3);
    assert_eq!(s.timer_secs, 300);
    assert_eq!(tabs::clock_text(Duration::from_millis(83_456), true), "01:23.45");
    assert_eq!(tabs::clock_text(Duration::from_secs(3_725), false), "1:02:05");
    assert!(tabs::zone_time("Asia/Tokyo").is_some());
    println!("clock selftest ok");
}
