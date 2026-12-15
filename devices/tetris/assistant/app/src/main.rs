//! Assistant (CMF): Claude Code as the phone's assistant. Ask by typing or by voice (the mic button; whisper on the
//! phone turns it into text); Claude answers and can act on the phone through `tetris-do` (torch, alarms, timer,
//! notes, contacts, opening apps) and search the web (claude.rs). One conversation until New chat; it is kept in
//! ~/.local/share/tetris-assistant (chat.json for the screen, the session id for Claude Code). Signing in is the
//! owner's: Sign in opens `claude auth login` in a terminal.

mod claude;
mod voice;

use std::process::{Child, Command, Stdio};

use claude::Event;
use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::{Submitted, TextInput};
use denial_look_gpui::{Icon, backing, control_fill, glass_group, icon, island, say, solid};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, Hsla, KeyBinding,
    ScrollHandle, Stateful, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, actions, div, prelude::*, px, size,
};
use gpui_platform::application;
use serde_json::{Value, json};

actions!(assistant, [Back]);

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

struct Assistant {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    chat: Vec<(Who, String)>,
    field: Entity<TextInput>,
    session: String,
    resume: bool,
    turn: Option<Child>,
    recording: Option<voice::Recording>,
    listening: bool,
    signed_out: bool,
    scroll: ScrollHandle,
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

impl Assistant {
    fn new(cx: &mut Context<Self>) -> Self {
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
        let scroll = ScrollHandle::new();
        scroll.scroll_to_bottom();
        Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            chat: load_chat(),
            field,
            session,
            resume,
            turn: None,
            recording: None,
            listening: false,
            signed_out: false,
            scroll,
            _subscriptions: subscriptions,
        }
    }

    fn secondary(&self) -> Hsla {
        solid(self.look.palette.secondary)
    }

    fn back(&mut self, _: &Back, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn push(&mut self, who: Who, text: String, cx: &mut Context<Self>) {
        self.chat.push((who, text));
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn send_field(&mut self, cx: &mut Context<Self>) {
        let text = self.field.read(cx).text().trim().to_string();
        if text.is_empty() || self.turn.is_some() {
            return;
        }
        self.field.update(cx, |f, cx| f.clear(cx));
        self.send(text, cx);
    }

    fn send(&mut self, text: String, cx: &mut Context<Self>) {
        self.signed_out = false;
        self.push(Who::You, text.clone(), cx);
        let (tx, rx) = async_channel::unbounded();
        match claude::ask(&text, &self.session, self.resume, tx) {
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
                                this.push(Who::Claude, String::new(), cx);
                            }
                            Event::Text(t) => {
                                answered = true;
                                match this.chat.last_mut() {
                                    Some((Who::Claude, last)) => last.push_str(&t),
                                    _ => this.chat.push((Who::Claude, t)),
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
                                cx.notify();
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

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(child) = &self.turn {
            // The reader thread then reports Done.
            let _ = Command::new("kill").args(["-INT", &child.id().to_string()]).status();
        }
        cx.notify();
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

    fn mic(&mut self, cx: &mut Context<Self>) {
        if self.listening || self.turn.is_some() {
            return;
        }
        let Some(recording) = self.recording.take() else {
            match voice::start() {
                Ok(r) => self.recording = Some(r),
                Err(e) => self.push(Who::Problem, e, cx),
            }
            return cx.notify();
        };
        self.listening = true;
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(recording.finish());
        });
        cx.spawn(async move |this, cx| {
            let heard = rx.recv().await.unwrap_or_else(|_| Err("whisper stopped".into()));
            let _ = this.update(cx, |this, cx| {
                this.listening = false;
                match heard {
                    Ok(text) if !text.is_empty() => this.send(text, cx),
                    Ok(_) => this.push(Who::Problem, say("Didn't catch that").to_string(), cx),
                    Err(e) => this.push(Who::Problem, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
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

    fn round(&self, id: &'static str, filled: bool) -> Stateful<Div> {
        div()
            .id(id)
            .size(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(if filled { solid(self.look.accent) } else { control_fill(&self.look) })
            .active(|d| d.opacity(0.6))
    }

    /// A microphone drawn from boxes (Denial's icons have none): a capsule on a stand; a square while recording.
    fn mic_glyph(&self, color: Hsla) -> Div {
        if self.recording.is_some() {
            return div().size(px(14.)).rounded(px(3.)).bg(color);
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(div().w(px(10.)).h(px(15.)).rounded_full().bg(color))
            .child(div().mt(px(2.)).w(px(16.)).h(px(5.)).border_b_2().border_l_2().border_r_2().border_color(color).rounded_b(px(8.)))
            .child(div().w(px(2.)).h(px(3.)).bg(color))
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

    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let status = if self.recording.is_some() {
            "Listening…"
        } else if self.listening {
            "Writing down…"
        } else if self.turn.is_some() {
            "Thinking…"
        } else {
            ""
        };
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT)).child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(20.))
                .pr(px(8.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Assistant")))
                .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).text_color(solid(self.look.accent_text)).child(say(status).to_string()))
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
            out.push(
                island(&self.look)
                    .w_full()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().text_size(px(17.)).child(say("Claude Code isn't signed in on this phone yet.")))
                    .child(div().text_size(px(14.)).text_color(self.secondary()).child(say(
                        "Sign in opens a terminal: follow the link it shows, then come back and ask again.",
                    )))
                    .child(self.pill("signin", "Sign in", true).self_start().on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))))
                    .into_any_element(),
            );
        }
        out
    }

    fn input_bar(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.turn.is_some();
        let mic_on = self.recording.is_some();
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
                    self.round("mic", mic_on)
                        .when(self.listening || busy, |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| this.mic(cx)))
                        .child(self.mic_glyph(solid(if mic_on { self.look.on_accent } else { self.look.palette.foreground }))),
                )
                .child(
                    self.round("send", true)
                        .on_click(cx.listener(|this, _, _, cx| if this.turn.is_some() { this.stop(cx) } else { this.send_field(cx) }))
                        .child(icon(if busy { Icon::Close } else { Icon::Send }, px(22.), solid(self.look.on_accent))),
                ),
        )
    }
}

impl Render for Assistant {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        claude::selftest();
        voice::selftest();
        assert_eq!(Who::from_key(Who::Action.key()), Some(Who::Action));
        return println!("assistant selftest ok");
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
                titlebar: Some(TitlebarOptions { title: Some("Assistant".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Assistant".into()),
                ..Default::default()
            },
            |_, cx| cx.new(Assistant::new),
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
