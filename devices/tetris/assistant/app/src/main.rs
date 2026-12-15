//! Assistant (CMF): Claude Code as the phone's assistant. Started from the launcher it is a small panel floating
//! over whatever is on screen (a layer-shell surface) that listens at once, stops when you stop talking, writes it
//! down with whisper on the phone, sends it to Claude and reads the answer aloud with Piper (voice.rs, speak.rs).
//! The expand button (or `--chat`) opens the whole conversation as a chat to read and type in. Claude acts on the
//! phone only through `tetris-do` (torch, alarms, timer, notes, contacts, opening apps) and searches the web
//! (claude.rs). One conversation until New chat, kept in ~/.local/share/tetris-assistant (chat.json for the
//! screen, the session id for Claude Code). A second start does not open another window: it tells the running one
//! to listen (instance socket). Signing in is the owner's: Sign in opens `claude auth login` in a terminal.

mod claude;
mod speak;
mod voice;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use claude::Event;
use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::{Submitted, TextInput};
use denial_look_gpui::{Icon, backing, control_fill, glass_group, icon, island, say, solid};
use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, Hsla, KeyBinding,
    ScrollHandle, Stateful, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, actions, canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size,
};
use gpui_platform::application;
use serde_json::{Value, json};

actions!(assistant, [Back]);

/// The sheet's surface: the screen under the status bar (the phone shell centres a system overlay between the
/// status bar and the bottom, so filling it puts the sheet at the bottom); above the sheet it is see-through and
/// a tap there closes it.
/// Measured on the phone: the shell's band is 1146 of its units (48 to 1194) and 1 unit here draws as 0.784 there.
const SURFACE_HEIGHT: f32 = 1460.;
const SHEET_HEIGHT: f32 = 640.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    You,
    Claude,
    Action,
    Problem,
}

impl Who {
    fn key(self) -> &'static str {
        match self {
            Who::You => "you",
            Who::Claude => "claude",
            Who::Action => "action",
            Who::Problem => "problem",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        [Who::You, Who::Claude, Who::Action, Who::Problem].into_iter().find(|w| w.key() == k)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Clone, Copy, PartialEq)]
enum Mic {
    Off,
    Listening,
    Writing,
}

struct Assistant {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    /// The floating panel (else the full chat).
    panel: bool,
    chat: Vec<(Who, String)>,
    field: Entity<TextInput>,
    session: String,
    resume: bool,
    turn: Option<Child>,
    mic: Mic,
    stop_listening: Option<Arc<AtomicBool>>,
    level: f32,
    speaker: speak::Speaker,
    talking: bool,
    /// The reply being read aloud: text not yet a whole sentence.
    unsaid: String,
    /// Whether this turn's answer is read aloud (it was asked by voice).
    aloud: bool,
    signed_out: bool,
    scroll: ScrollHandle,
    /// Index into claude::MODELS.
    model: usize,
    /// Whether spoken questions get spoken answers (the speaker button).
    voice: bool,
    /// The orb's clock, and whether its repaint loop runs.
    started: Instant,
    animating: bool,
    /// Swiping the sheet down: where the finger went down, and how far the sheet follows it.
    pull: Option<f32>,
    pulled: f32,
    /// The sheet sliding: from, to, since, how long (ms), and whether the app ends when it arrives.
    slide: Option<(f32, f32, Instant, f32, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Assistant {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn load_chat() -> Vec<(Who, String)> {
    let text = std::fs::read_to_string(claude::folder().join("chat.json")).unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((Who::from_key(m["who"].as_str()?)?, m["text"].as_str()?.to_string())))
        .collect()
}

fn save_chat(chat: &[(Who, String)]) {
    let v: Vec<Value> = chat.iter().map(|(w, t)| json!({"who": w.key(), "text": t})).collect();
    let path = claude::folder().join("chat.json");
    let _ = std::fs::create_dir_all(claude::folder());
    let _ = std::fs::write(path.with_extension("tmp"), serde_json::to_string(&v).unwrap())
        .and_then(|_| std::fs::rename(path.with_extension("tmp"), &path));
}

/// The owner's first name for the greeting: the login name, capitalised.
fn name() -> String {
    let user = std::env::var("USER").unwrap_or_default();
    let mut c = user.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn socket() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into())).join("tetris-assistant.sock")
}

impl Assistant {
    fn new(panel: bool, calls: async_channel::Receiver<String>, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let field = cx.new(|cx| TextInput::new(say("Ask, or tell it what to do").to_string(), &look, 1, cx));
        let subscriptions = vec![
            cx.observe(&field, |_, _, cx| cx.notify()),
            cx.subscribe(&field, |this: &mut Self, _, _: &Submitted, cx| this.send_field(cx)),
        ];
        let (session, resume) = match claude::saved_session() {
            Some(id) => (id, true),
            None => (claude::new_session(), false),
        };
        let (talk_tx, talk_rx) = async_channel::unbounded::<bool>();
        cx.spawn(async move |this, cx| {
            while let Ok(talking) = talk_rx.recv().await {
                if this
                    .update(cx, |this, cx| {
                        this.talking = talking;
                        this.touch(cx);
                    })
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        // Another start of the app asked to listen.
        cx.spawn(async move |this, cx| {
            while let Ok(call) = calls.recv().await {
                if this
                    .update(cx, |this, cx| {
                        // Started again (launcher, the left edge bar) while open: listen again if idle.
                        if call == "listen" && this.turn.is_none() && this.mic == Mic::Off {
                            this.speaker.stop();
                            this.listen(cx);
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        let scroll = ScrollHandle::new();
        scroll.scroll_to_bottom();
        let mut this = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            panel,
            chat: load_chat(),
            field,
            session,
            resume,
            turn: None,
            mic: Mic::Off,
            stop_listening: None,
            level: 0.,
            speaker: speak::Speaker::new(talk_tx),
            talking: false,
            unsaid: String::new(),
            aloud: false,
            signed_out: false,
            scroll,
            model: claude::setting("model")
                .and_then(|m| claude::MODELS.iter().position(|(id, _)| *id == m))
                .unwrap_or(0),
            voice: claude::setting("voice").as_deref() != Some("off"),
            started: Instant::now(),
            animating: false,
            pull: None,
            // It comes up from below.
            pulled: SHEET_HEIGHT,
            slide: Some((SHEET_HEIGHT, 0., Instant::now(), 380., false)),
            _subscriptions: subscriptions,
        };
        // Opened to talk: it listens at once (the mic button stops it).
        if panel && !this.signed_out {
            this.listen(cx);
        }
        this
    }

    fn secondary(&self) -> Hsla {
        solid(self.look.palette.secondary)
    }

    fn back(&mut self, _: &Back, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn touch(&mut self, cx: &mut Context<Self>) {
        self.animate(cx);
        cx.notify();
    }

    /// Slides the sheet down and away, then ends.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        if let Some(stop) = &self.stop_listening {
            stop.store(true, Ordering::Relaxed);
        }
        self.slide_to(SHEET_HEIGHT + 40., true);
        cx.notify();
    }

    fn slide_to(&mut self, to: f32, quit: bool) {
        if self.slide.is_some_and(|s| s.4) {
            return;
        }
        let ms = if quit { 240. } else { 260. };
        self.slide = Some((self.pulled, to, Instant::now(), ms, quit));
    }

    /// Moves the sheet one frame along its slide; true while it still moves.
    fn step_slide(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((from, to, since, ms, quit)) = self.slide else { return false };
        let t = (since.elapsed().as_secs_f32() * 1000. / ms).min(1.);
        let eased = if quit { denial_look::ease_in(t) } else { denial_look::decelerate(t) };
        self.pulled = from + (to - from) * eased;
        if t >= 1. {
            self.slide = None;
            if quit {
                cx.quit();
            }
            return false;
        }
        true
    }

    fn push(&mut self, who: Who, text: String, cx: &mut Context<Self>) {
        self.chat.push((who, text));
        self.scroll.scroll_to_bottom();
        self.touch(cx);
    }

    fn send_field(&mut self, cx: &mut Context<Self>) {
        let text = self.field.read(cx).text().trim().to_string();
        if text.is_empty() || self.turn.is_some() {
            return;
        }
        self.field.update(cx, |f, cx| f.clear(cx));
        self.send(text, false, cx);
    }

    /// Reads the finished sentences of the reply so far aloud; `all` reads the rest too.
    fn say_more(&mut self, all: bool) {
        let mut parts = speak::sentences(&mut self.unsaid);
        if all && !self.unsaid.trim().is_empty() {
            parts.push(std::mem::take(&mut self.unsaid));
        }
        let reply = self.chat.iter().rev().take_while(|(w, _)| *w != Who::You).map(|(_, t)| t.as_str()).collect::<String>();
        let german = speak::german(&reply);
        for p in parts {
            self.speaker.say(&p, german);
        }
    }

    fn send(&mut self, text: String, aloud: bool, cx: &mut Context<Self>) {
        self.signed_out = false;
        self.speaker.stop();
        self.aloud = aloud && self.voice;
        self.unsaid.clear();
        self.push(Who::You, text.clone(), cx);
        let (tx, rx) = async_channel::unbounded();
        match claude::ask(&text, &self.session, self.resume, claude::MODELS[self.model].0, tx) {
            Ok(child) => self.turn = Some(child),
            Err(e) => return self.push(Who::Problem, e, cx),
        }
        cx.spawn(async move |this, cx| {
            let mut answered = false;
            while let Ok(event) = rx.recv().await {
                let gone = this
                    .update(cx, |this, cx| {
                        match event {
                            Event::TextStart => {
                                answered = true;
                                if this.aloud {
                                    this.say_more(true);
                                }
                                this.push(Who::Claude, String::new(), cx);
                            }
                            Event::Text(t) => {
                                answered = true;
                                if this.aloud {
                                    this.unsaid.push_str(&t);
                                }
                                match this.chat.last_mut() {
                                    Some((Who::Claude, last)) => last.push_str(&t),
                                    _ => this.chat.push((Who::Claude, t)),
                                }
                                if this.aloud {
                                    this.say_more(false);
                                }
                                this.scroll.scroll_to_bottom();
                                cx.notify();
                            }
                            Event::Action(a) => {
                                answered = true;
                                this.push(Who::Action, a, cx);
                            }
                            Event::Done(error) => {
                                if let Some(mut child) = this.turn.take() {
                                    let _ = child.wait();
                                }
                                if this.aloud {
                                    this.say_more(true);
                                    this.speaker.finish();
                                }
                                // A session Claude answered in exists now: later turns resume it.
                                if answered && !this.resume {
                                    this.resume = true;
                                    claude::save_session(&this.session);
                                } else if !this.resume {
                                    // Claude Code may keep the id of a first turn that failed: the next one starts anew.
                                    this.session = claude::new_session();
                                }
                                // Empty replies (only tools) leave an empty paragraph behind.
                                this.chat.retain(|(w, t)| *w != Who::Claude || !t.trim().is_empty());
                                if let Some(e) = error {
                                    if claude::needs_login(&e) {
                                        this.signed_out = true;
                                    } else {
                                        this.push(Who::Problem, e, cx);
                                    }
                                }
                                save_chat(&this.chat);
                                this.touch(cx);
                            }
                        }
                    })
                    .is_err();
                if gone {
                    return;
                }
            }
        })
        .detach();
    }

    /// Stops whatever runs: the answer being written, the voice reading it, listening.
    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(child) = &self.turn {
            // The reader thread then reports Done.
            let _ = Command::new("kill").args(["-INT", &child.id().to_string()]).status();
        }
        self.aloud = false;
        self.unsaid.clear();
        self.speaker.stop();
        self.touch(cx);
    }

    fn new_chat(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.chat.clear();
        save_chat(&self.chat);
        self.session = claude::new_session();
        self.resume = false;
        let _ = std::fs::remove_file(claude::folder().join("session"));
        cx.notify();
    }

    fn listen(&mut self, cx: &mut Context<Self>) {
        self.speaker.stop();
        let (stop, heard) = voice::listen();
        self.stop_listening = Some(stop);
        self.mic = Mic::Listening;
        self.level = 0.;
        self.touch(cx);
        cx.spawn(async move |this, cx| {
            while let Ok(h) = heard.recv().await {
                let gone = this
                    .update(cx, |this, cx| match h {
                        voice::Heard::Level(l) => {
                            this.level = l;
                            cx.notify();
                        }
                        voice::Heard::Writing => {
                            this.mic = Mic::Writing;
                            this.touch(cx);
                        }
                        voice::Heard::Text(result) => {
                            this.mic = Mic::Off;
                            this.stop_listening = None;
                            match result {
                                Ok(text) if !text.is_empty() => this.send(text, true, cx),
                                Ok(_) => this.touch(cx),
                                Err(e) => this.push(Who::Problem, e, cx),
                            }
                        }
                    })
                    .is_err();
                if gone {
                    return;
                }
            }
        })
        .detach();
    }

    /// The mic button: listen, or end listening now, or cut the voice short.
    fn mic_button(&mut self, cx: &mut Context<Self>) {
        match self.mic {
            Mic::Listening => {
                if let Some(stop) = &self.stop_listening {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            Mic::Writing => {}
            Mic::Off if self.turn.is_some() || self.talking => self.stop(cx),
            Mic::Off => self.listen(cx),
        }
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let claude = std::env::var("HOME").unwrap_or_default() + "/.local/bin/claude";
        match Command::new("kitty")
            .args(["--title", "Sign in to Claude", "-e", &claude, "auth", "login"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.push(Who::Problem, format!("kitty: {e}"), cx),
        }
    }

    /// From the panel to the whole chat: a window of its own (the panel is a layer surface), so this one hands over
    /// its instance socket and goes.
    fn expand(&mut self, cx: &mut Context<Self>) {
        self.speaker.stop();
        if let Some(stop) = &self.stop_listening {
            stop.store(true, Ordering::Relaxed);
        }
        let _ = std::fs::remove_file(socket());
        let me = std::env::current_exe().unwrap_or_else(|_| "tetris-assistant".into());
        let _ = Command::new(me).arg("--chat").stdin(Stdio::null()).spawn();
        cx.quit();
    }

    fn status(&self) -> &'static str {
        match self.mic {
            Mic::Listening => "Listening…",
            Mic::Writing => "Writing down…",
            Mic::Off if self.turn.is_some() => "Thinking…",
            Mic::Off if self.talking => "Speaking…",
            Mic::Off => "",
        }
    }

    fn round(&self, id: &'static str, size: f32, filled: bool) -> Stateful<Div> {
        div()
            .id(id)
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(if filled { solid(self.look.accent) } else { control_fill(&self.look) })
            .active(|d| d.opacity(0.6))
    }

    /// A microphone drawn from boxes (Denial's icons have none): a capsule on a stand; a square to stop.
    fn mic_glyph(&self, color: Hsla, scale: f32, stop: bool) -> Div {
        if stop {
            return div().size(px(14. * scale)).rounded(px(3. * scale)).bg(color);
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(div().w(px(10. * scale)).h(px(15. * scale)).rounded_full().bg(color))
            .child(
                div()
                    .mt(px(2. * scale))
                    .w(px(16. * scale))
                    .h(px(5. * scale))
                    .border_b_2()
                    .border_l_2()
                    .border_r_2()
                    .border_color(color)
                    .rounded_b(px(8. * scale)),
            )
            .child(div().w(px(2. * scale)).h(px(3. * scale)).bg(color))
    }

    fn pill(&self, id: &'static str, label: &str, accent: bool) -> Stateful<Div> {
        div()
            .id(id)
            .flex_none()
            .h(px(40.))
            .px(px(18.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(if accent { solid(self.look.accent) } else { control_fill(&self.look) })
            .text_color(solid(if accent { self.look.on_accent } else { self.look.palette.foreground }))
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .active(|d| d.opacity(0.6))
            .child(say(label).to_string())
    }

    fn sign_in_card(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().text_size(px(17.)).child(say("Claude Code isn't signed in on this phone yet.")))
            .child(div().text_size(px(14.)).text_color(self.secondary()).child(say(
                "Sign in opens a terminal: follow the link it shows, then come back and ask again.",
            )))
            .child(self.pill("signin", "Sign in", true).self_start().on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))))
    }

    // ---- The sheet ----

    /// What the orb shows.
    fn mood(&self) -> Mood {
        match self.mic {
            Mic::Listening => Mood::Listening,
            Mic::Writing => Mood::Thinking,
            Mic::Off if self.talking => Mood::Speaking,
            Mic::Off if self.turn.is_some() => Mood::Thinking,
            Mic::Off => Mood::Idle,
        }
    }

    /// Repaints the orb about 15 times a second while it moves; nothing runs while it rests.
    fn animate(&mut self, cx: &mut Context<Self>) {
        if self.animating || self.mood() == Mood::Idle {
            return;
        }
        self.animating = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(66)).await;
            let go = this
                .update(cx, |this, cx| {
                    cx.notify();
                    this.animating = this.mood() != Mood::Idle;
                    this.animating
                })
                .unwrap_or(false);
            if !go {
                return;
            }
        })
        .detach();
    }

    /// The CMF orb: a disc of dots in the accent colour. It rests as a ring, swells with your voice, sweeps
    /// round while thinking and ripples while speaking.
    fn orb(&self, side: f32) -> impl IntoElement {
        let mood = self.mood();
        let t = self.started.elapsed().as_secs_f32();
        let level = self.level;
        let lit = solid(self.look.accent);
        let mut faint = solid(self.look.palette.foreground);
        faint.a = 0.10;
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                const N: i32 = 13;
                let pitch = bounds.size.width.as_f32() / N as f32;
                let r = (N as f32 - 1.) / 2.;
                for y in 0..N {
                    for x in 0..N {
                        let (dx, dy) = (x as f32 - r, y as f32 - r);
                        let d = (dx * dx + dy * dy).sqrt();
                        if d > r + 0.3 {
                            continue;
                        }
                        let on = match mood {
                            Mood::Idle => ((d - (r - 0.6)).abs() < 0.75) as u8 as f32,
                            Mood::Listening => {
                                let reach = 1.5 + level.sqrt() * (r - 1.) + (t * 3.).sin() * 0.4;
                                if d <= reach { 1. - (d / (reach + 1.)) * 0.5 } else { 0. }
                            }
                            Mood::Thinking => {
                                let a = dy.atan2(dx);
                                let behind = (t * 4. - a).rem_euclid(std::f32::consts::TAU);
                                if d > r - 2.2 { (1. - behind / 2.6).max(0.) } else { 0. }
                            }
                            Mood::Speaking => (0.5 + 0.5 * (d * 1.1 - t * 7.).sin()).powf(2.),
                        };
                        let mut c = if on > 0.05 { lit } else { faint };
                        if on > 0.05 {
                            c.a = 0.25 + 0.75 * on.min(1.);
                        }
                        let dot = pitch * 0.72;
                        let o = point(
                            bounds.origin.x + px(x as f32 * pitch + (pitch - dot) / 2.),
                            bounds.origin.y + px(y as f32 * pitch + (pitch - dot) / 2.),
                        );
                        window.paint_quad(fill(Bounds { origin: o, size: size(px(dot), px(dot)) }, c).corner_radii(px(dot / 2.)));
                    }
                }
            },
        )
        .size(px(side))
        .flex_none()
    }

    fn round_icon(&self, id: &'static str, which: Icon, side: f32, on: bool) -> Stateful<Div> {
        self.round(id, side, false).child(icon(
            which,
            px(side * 0.42),
            solid(if on { self.look.palette.foreground } else { self.look.palette.secondary }),
        ))
    }

    fn sheet(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mood = self.mood();
        let last_you = if self.mic == Mic::Off { self.chat.iter().rposition(|(w, _)| *w == Who::You) } else { None };
        let asked = last_you.map(|i| self.chat[i].1.clone()).unwrap_or_default();
        let answer: Vec<(Who, String)> = last_you.map(|i| self.chat[i + 1..].to_vec()).unwrap_or_default();
        let answered = answer.iter().any(|(w, _)| *w != Who::Action);
        let fg = solid(self.look.palette.foreground);

        // The middle: the orb and what it is doing, or the answer under a small orb.
        let mut middle = div().flex_1().min_h_0().w_full().flex().flex_col().items_center().gap(px(18.));
        if self.signed_out {
            middle = middle.justify_center().px(px(28.)).child(self.orb(96.)).child(self.sign_in_card(cx));
        } else if answered || (mood == Mood::Thinking && !asked.is_empty()) {
            let mut text = div()
                .id("answer")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(px(28.))
                .flex()
                .flex_col()
                .gap(px(10.));
            text = text.child(div().text_size(px(16.)).text_color(self.secondary()).child(format!("“{asked}”")));
            for (w, t) in &answer {
                text = text.child(match w {
                    Who::Claude => div().text_size(px(21.)).line_height(px(30.)).child(t.clone()),
                    Who::Action => div().text_size(px(14.)).text_color(self.secondary()).child(format!("› {}", t.trim_start_matches("tetris-do "))),
                    _ => div().text_size(px(15.)).text_color(solid(self.look.accent_text)).child(t.clone()),
                });
            }
            middle = middle.pt(px(4.)).child(self.orb(64.)).child(text);
        } else {
            let (title, hint) = match mood {
                Mood::Listening => (say("Listening…").to_string(), say("Stop talking when you're done, or tap the mic").to_string()),
                Mood::Thinking => (say("Writing down…").to_string(), String::new()),
                _ => (format!("{}, {}", say("Hi"), name()), say("Tap the mic and ask, or tell it what to do").to_string()),
            };
            middle = middle
                .justify_center()
                .child(self.orb(150.))
                .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).text_center().child(title))
                .child(div().h(px(22.)).text_size(px(15.)).text_color(self.secondary()).text_center().child(hint));
        }

        // The mic: listen, done talking, or stop what it is saying or thinking.
        let listening = self.mic == Mic::Listening;
        let stops = listening || self.turn.is_some() || self.talking;
        let mic = self
            .round("mic", 78., listening)
            .when(self.mic == Mic::Writing, |d| d.opacity(0.5))
            .on_click(cx.listener(|this, _, _, cx| this.mic_button(cx)))
            .child(self.mic_glyph(if listening { solid(self.look.on_accent) } else { fg }, 1.5, stops));

        let model = claude::MODELS[self.model].1;
        let mut top = solid(self.look.palette.canvas);
        top.a = 0.;
        let mut floor = solid(self.look.accent);
        floor.l = 0.16;
        floor.s *= 0.6;
        floor.a = 1.;
        div()
            .id("sheet")
            .w_full()
            .h(px(SHEET_HEIGHT))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .rounded_t(px(34.))
            .relative()
            .top(px(self.pulled))
            .bg(solid(self.look.palette.canvas))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_t(px(34.))
                    .bg(linear_gradient(180., linear_color_stop(top, 0.35), linear_color_stop(floor, 1.))),
            )
            .font(self.font.clone())
            .text_color(fg)
            // A tap on the sheet itself does nothing (above it closes).
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().mt(px(10.)).w(px(40.)).h(px(5.)).rounded_full().bg(control_fill(&self.look)))
            .child(
                div().w_full().h(px(48.)).px(px(16.)).flex().justify_end().child(
                    self.round_icon("expand", Icon::FitScreen, 44., true)
                        .bg(gpui::transparent_black())
                        .on_click(cx.listener(|this, _, _, cx| this.expand(cx))),
                ),
            )
            .child(middle)
            .child(div().pt(px(12.)).pb(px(6.)).child(mic))
            .child(
                div()
                    .w_full()
                    .px(px(24.))
                    .pb(px(GESTURE_INSET + 14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("model")
                            .h(px(52.))
                            .px(px(22.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded_full()
                            .bg(control_fill(&self.look))
                            .text_size(px(17.))
                            .active(|d| d.opacity(0.6))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model = (this.model + 1) % claude::MODELS.len();
                                claude::set_setting("model", claude::MODELS[this.model].0);
                                cx.notify();
                            }))
                            .child(model)
                            .child(icon(Icon::Chevron, px(14.), self.secondary())),
                    )
                    .child(div().flex_1())
                    .child(self.round_icon("voice", if self.voice { Icon::Speaker } else { Icon::Mute }, 52., self.voice).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.voice = !this.voice;
                            claude::set_setting("voice", if this.voice { "on" } else { "off" });
                            if !this.voice {
                                this.speaker.stop();
                                this.aloud = false;
                            }
                            cx.notify();
                        }),
                    ))
                    .child(
                        self.round("close", 52., false)
                            .bg(fg)
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                            .child(icon(Icon::Close, px(22.), solid(self.look.palette.canvas))),
                    ),
            )
    }

    // ---- The chat ----

    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT)).child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(20.))
                .pr(px(8.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Assistant")))
                .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).text_color(solid(self.look.accent_text)).child(say(self.status()).to_string()))
                .when(!self.chat.is_empty(), |d| {
                    d.child(self.pill("new", "New chat", false).on_click(cx.listener(|this, _, _, cx| this.new_chat(cx))))
                }),
        )
    }

    fn bubble(&self, who: Who, text: &str) -> AnyElement {
        match who {
            Who::You => {
                let mut tint = solid(self.look.accent);
                tint.a = 0.22;
                div()
                    .w_full()
                    .flex()
                    .justify_end()
                    .child(div().max_w(px(420.)).px(px(16.)).py(px(10.)).rounded(px(20.)).bg(tint).text_size(px(17.)).child(text.to_string()))
                    .into_any_element()
            }
            Who::Claude => island(&self.look).w_full().px(px(18.)).py(px(14.)).text_size(px(17.)).child(text.to_string()).into_any_element(),
            Who::Action => div()
                .w_full()
                .px(px(18.))
                .flex()
                .gap(px(8.))
                .text_size(px(14.))
                .text_color(self.secondary())
                .child(div().text_color(solid(self.look.accent_text)).child("›"))
                .child(div().flex_1().min_w_0().child(text.trim_start_matches("tetris-do ").to_string()))
                .into_any_element(),
            Who::Problem => div()
                .w_full()
                .px(px(18.))
                .text_size(px(14.))
                .text_color(solid(self.look.accent_text))
                .child(text.to_string())
                .into_any_element(),
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = vec![];
        if self.chat.is_empty() && !self.signed_out {
            out.push(
                island(&self.look)
                    .w_full()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(say("Ask anything, or tell it what to do.")))
                    .child(div().text_size(px(15.)).text_color(self.secondary()).child(say(
                        "“Torch on” · “Wake me at 6:45 for the gym” · “Timer 10 minutes” · “Note: buy milk” · \
                         “What's Ada's number?” · “Weather this weekend?”",
                    )))
                    .child(div().text_size(px(13.)).text_color(self.secondary()).child(say(
                        "Claude Code, on this phone. It can only use the phone's assistant actions and the web.",
                    )))
                    .into_any_element(),
            );
        }
        out.extend(self.chat.iter().map(|(w, t)| self.bubble(*w, t)));
        if self.signed_out {
            out.push(island(&self.look).w_full().p(px(20.)).child(self.sign_in_card(cx)).into_any_element());
        }
        out
    }

    fn input_bar(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.turn.is_some() || self.talking;
        let mic_on = self.mic == Mic::Listening;
        div().absolute().left(px(INSET)).right(px(INSET)).bottom(px(GESTURE_INSET + 8.)).h(px(GROUP_HEIGHT + 8.)).child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(44.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(control_fill(&self.look))
                        .child(div().flex_1().min_w_0().child(self.field.clone())),
                )
                .child(
                    self.round("mic", 44., mic_on)
                        .when(self.mic == Mic::Writing || busy, |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.turn.is_none() && !this.talking {
                                this.mic_button(cx);
                            }
                        }))
                        .child(self.mic_glyph(solid(if mic_on { self.look.on_accent } else { self.look.palette.foreground }), 1., mic_on)),
                )
                .child(
                    self.round("send", 44., true)
                        .on_click(cx.listener(|this, _, _, cx| if this.turn.is_some() || this.talking { this.stop(cx) } else { this.send_field(cx) }))
                        .child(icon(if busy { Icon::Close } else { Icon::Send }, px(22.), solid(self.look.on_accent))),
                ),
        )
    }
}

impl Render for Assistant {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.panel {
            if self.step_slide(cx) {
                window.request_animation_frame();
            }
            return div()
                .size_full()
                .key_context("Assistant")
                .track_focus(&self.focus_handle)
                .on_action(cx.listener(|this, _: &Back, _, cx| this.close(cx)))
                // A finger pulling the sheet down moves it; let go a quarter down (or flick) and it closes.
                .on_scroll(cx.listener(|this, e: &gpui::ScrollEvent, _, cx| {
                    let dy = e.delta.pixel_delta(px(20.)).y.as_f32();
                    match e.touch_phase {
                        // Only a pull that starts on the sheet; the whole surface listens, as the sheet moves away
                        // from where the finger went down.
                        gpui::TouchPhase::Started if e.position.y.as_f32() < SURFACE_HEIGHT - SHEET_HEIGHT => {}
                        gpui::TouchPhase::Started => {
                            this.slide = None;
                            this.pull = Some(0.);
                        }
                        gpui::TouchPhase::Moved => {
                            let Some(last) = this.pull.as_mut() else { return };
                            *last = dy;
                            this.pulled = (this.pulled + dy).max(0.);
                        }
                        gpui::TouchPhase::Ended | gpui::TouchPhase::Cancelled => {
                            let Some(last) = this.pull.take() else { return };
                            if this.pulled > SHEET_HEIGHT / 4. || last > 18. {
                                this.close(cx);
                            } else {
                                this.slide_to(0., false);
                            }
                        }
                    }
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .child(div().id("outside").flex_1().w_full().on_click(cx.listener(|this, _, _, cx| this.close(cx))))
                .child(self.sheet(cx))
                .into_any_element();
        }
        let body = self.body(cx);
        div()
            .size_full()
            .relative()
            .key_context("Assistant")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(
                div()
                    .id("chat")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(INSET))
                    .pt(px(content_top() + INSET))
                    .pb(px(GESTURE_INSET + GROUP_HEIGHT + 40.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .children(body.into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
            )
            .child(self.top_bar(cx))
            .child(self.input_bar(cx))
            .into_any_element()
    }
}

/// One Assistant at a time: a later start asks the running one to listen and exits; else this one takes the
/// socket, and what arrives on it comes out of the returned channel.
fn instance() -> Option<async_channel::Receiver<String>> {
    if let Ok(mut s) = UnixStream::connect(socket()) {
        let _ = s.write_all(b"listen\n");
        return None;
    }
    let _ = std::fs::remove_file(socket());
    let (tx, rx) = async_channel::unbounded();
    if let Ok(listener) = UnixListener::bind(socket()) {
        std::thread::spawn(move || {
            for s in listener.incoming().map_while(Result::ok) {
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    let _ = tx.send_blocking(line);
                }
            }
        });
    }
    Some(rx)
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        claude::selftest();
        voice::selftest();
        speak::selftest();
        assert_eq!(Who::from_key(Who::Action.key()), Some(Who::Action));
        return println!("assistant selftest ok");
    }
    let panel = std::env::args().nth(1).as_deref() != Some("--chat");
    let Some(calls) = instance() else { return };
    application().with_assets(denial_look_gpui::Assets).run(move |cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        denial_look_gpui::input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let options = if panel {
            WindowOptions {
                titlebar: None,
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(540.), px(SURFACE_HEIGHT)),
                })),
                app_id: Some("dev.tetris.Assistant".into()),
                window_background: WindowBackgroundAppearance::Transparent,
                kind: WindowKind::LayerShell(LayerShellOptions {
                    // Denial's phone shell shows an overlay whose namespace (its app id) starts with dev.denial.
                    // as a system overlay: centred over the dimmed screen, frosted, given the touches there and
                    // Back. Any other overlay layer it does not draw at all.
                    namespace: "dev.denial.tetris-assistant".into(),
                    layer: Layer::Overlay,
                    anchor: Anchor::LEFT | Anchor::RIGHT | Anchor::BOTTOM,
                    keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    ..Default::default()
                }),
                ..Default::default()
            }
        } else {
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(540.), px(1100.)), cx))),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Assistant".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Assistant".into()),
                ..Default::default()
            }
        };
        let open = cx.open_window(options, move |_, cx| cx.new(|cx| Assistant::new(panel, calls, cx)));
        cx.spawn(async move |cx| {
            let Ok(window) = open.await else { return };
            let _ = window.update(cx, |view, window, cx| window.focus(&view.focus_handle(cx), cx));
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
    // The socket is left behind: after an expand it is the chat's. A stale one fails to connect and is replaced.
}
