//! Recorder (CMF): voice recordings. The round button at the bottom records from the microphone; while it does,
//! the panel shows the time and the level as dot columns, with pause and stop. The list above plays a recording
//! with a tap and deletes it to the trash. Files are Opus in ~/Music/Recordings (rec.rs).

mod rec;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::{Icon, backing, control_fill, glass_group, icon, island, say, solid};
use gpui::{
    App, Bounds, Context, Div, FocusHandle, Focusable, Font, FontWeight, Hsla, KeyBinding, Task,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, canvas, div, fill,
    point, prelude::*, px, size,
};
use gpui_platform::application;
use rec::{Player, Recording, Session};

actions!(recorder, [Back]);

/// Dot glyphs for the buttons, in the dot-matrix look (the icon set has no play, pause or stop).
const PLAY: [&str; 7] = ["#....", "###..", "####.", "#####", "####.", "###..", "#...."];
const PAUSE: [&str; 7] = ["##.##", "##.##", "##.##", "##.##", "##.##", "##.##", "##.##"];
const STOP: [&str; 5] = ["#####", "#####", "#####", "#####", "#####"];
/// The meter: dots up and down from the middle row.
const METER_ROWS: usize = 11;

/// Rows of dots painted on one canvas.
fn dots(rows: Vec<String>, dot: f32, gap: f32, lit: Hsla, off: Hsla) -> Div {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0) as f32;
    let n = rows.len() as f32;
    div().flex_none().w(px(cols * (dot + gap) - gap)).h(px(n * (dot + gap) - gap)).child(
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                for (r, row) in rows.iter().enumerate() {
                    for (c, ch) in row.bytes().enumerate() {
                        let color = if ch == b'#' { lit } else { off };
                        if color.a > 0. {
                            let at = point(b.origin.x + px(c as f32 * (dot + gap)), b.origin.y + px(r as f32 * (dot + gap)));
                            window.paint_quad(fill(Bounds::new(at, size(px(dot), px(dot))), color).corner_radii(px(dot / 2.)));
                        }
                    }
                }
            },
        )
        .size_full(),
    )
}

/// A transcript as the row shows it: "Speaker 2 · 0:12" lines in the accent, the words below each.
fn transcript_view(text: &str, accent: Hsla, secondary: Hsla) -> Div {
    div().flex().flex_col().gap(px(10.)).text_size(px(16.)).children(text.split("\n\n").map(|turn| {
        let (head, body) = match turn.split_once('\n') {
            Some((h, b)) if h.starts_with("Speaker ") => (Some(h.to_string()), b.trim().to_string()),
            _ => (None, turn.trim().to_string()),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .when_some(head, |d, h| d.child(div().text_size(px(13.)).text_color(accent).child(h)))
            .child(div().text_color(secondary).child(body))
    }))
}

/// The level as columns of dots, the latest on the right; quiet columns keep their middle dot dim.
fn meter_rows(levels: &[f32]) -> Vec<String> {
    let mid = METER_ROWS / 2;
    let mut padded = vec![0.; rec::LEVELS.saturating_sub(levels.len())];
    padded.extend_from_slice(levels);
    (0..METER_ROWS)
        .map(|r| {
            padded
                .iter()
                .map(|l| {
                    let reach = (l * mid as f32).round() as usize;
                    if r.abs_diff(mid) <= reach && *l > 0.02 { '#' } else { '.' }
                })
                .collect()
        })
        .collect()
}

struct Recorder {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    recordings: Vec<Recording>,
    session: Option<Session>,
    player: Option<Player>,
    /// The recording tapped last: its row shows delete and the transcript, also once playing ends.
    open: Option<PathBuf>,
    /// tetris-transcribe running for a recording, and since when.
    transcribing: Option<(PathBuf, Child, Instant)>,
    problem: Option<String>,
    /// Redraws the time and meter while recording or playing; dropped (stopping it) otherwise.
    tick: Option<Task<()>>,
}

impl Focusable for Recorder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Recorder {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        // Closed from the app switcher while recording: the recording is finished and kept.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = this.update(cx, |v, cx| v.stop_recording(cx));
            true
        });
        Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            recordings: rec::load(&rec::dir()),
            session: None,
            player: None,
            open: None,
            transcribing: None,
            problem: None,
            tick: None,
        }
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.stop_recording(cx);
        } else if self.open.is_some() {
            self.player = None;
            self.open = None;
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    /// Keeps redrawing while something runs: 20 times a second recording (the meter), 4 times playing.
    fn ticking(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            self.tick = None;
            return;
        }
        if self.tick.is_some() {
            return;
        }
        self.tick = Some(cx.spawn(async |this, cx| {
            loop {
                let every = this.update(cx, |v, _| if v.session.is_some() { 50 } else { 250 }).unwrap_or(250);
                cx.background_executor().timer(Duration::from_millis(every)).await;
                let go = this.update(cx, |v, cx| {
                    if v.session.as_ref().is_some_and(|s| s.ended()) {
                        v.stop_recording(cx);
                        v.problem = Some(say("The microphone stopped").to_string());
                    }
                    if v.player.as_mut().is_some_and(|p| p.done()) {
                        v.player = None;
                    }
                    if let Some((_, child, _)) = &mut v.transcribing {
                        match child.try_wait() {
                            Ok(None) => {}
                            Ok(Some(st)) if st.success() => v.transcribing = None,
                            _ => {
                                v.transcribing = None;
                                v.problem = Some(say("Transcription failed").to_string());
                            }
                        }
                    }
                    cx.notify();
                    let on = v.busy();
                    if !on {
                        v.tick = None;
                    }
                    on
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn busy(&self) -> bool {
        self.session.is_some() || self.player.is_some() || self.transcribing.is_some()
    }

    fn transcribe(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(r) = self.recordings.get(i) else { return };
        if self.transcribing.is_some() {
            return;
        }
        // Lowered priority: the words take about 0.8 s of 4 cores per second of audio; the UI stays first.
        match Command::new("nice")
            .args(["-n", "10", "/usr/local/bin/tetris-transcribe"])
            .arg(&r.path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => self.transcribing = Some((r.path.clone(), child, Instant::now())),
            Err(e) => self.problem = Some(format!("{}: {e}", say("Can't transcribe"))),
        }
        self.ticking(cx);
        cx.notify();
    }

    fn record(&mut self, cx: &mut Context<Self>) {
        self.player = None;
        self.open = None;
        match Session::start(&rec::dir()) {
            Ok(s) => {
                self.session = Some(s);
                self.problem = None;
            }
            Err(e) => self.problem = Some(e),
        }
        self.ticking(cx);
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session.take() {
            s.stop();
            self.recordings = rec::load(&rec::dir());
        }
        self.ticking(cx);
        cx.notify();
    }

    fn pause_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.session {
            s.set_paused(!s.paused());
        }
        cx.notify();
    }

    /// A tap on a recording: plays it, or pauses and resumes the one playing.
    fn play(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(r) = self.recordings.get(i) else { return };
        self.open = Some(r.path.clone());
        match &mut self.player {
            Some(p) if p.path == r.path => p.toggle(),
            _ => match Player::start(&r.path) {
                Ok(p) => {
                    self.player = Some(p);
                    self.problem = None;
                }
                Err(e) => self.problem = Some(e),
            },
        }
        self.ticking(cx);
        cx.notify();
    }

    fn delete(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(r) = self.recordings.get(i).cloned() else { return };
        if self.player.as_ref().is_some_and(|p| p.path == r.path) {
            self.player = None;
        }
        if let Some((p, child, _)) = &mut self.transcribing
            && *p == r.path
        {
            let _ = child.kill();
            let _ = child.wait();
            self.transcribing = None;
        }
        let text = rec::transcript_path(&r.path);
        if let Err(e) = rec::trash(&r.path).and_then(|_| if text.exists() { rec::trash(&text) } else { Ok(()) }) {
            self.problem = Some(format!("{}: {e}", say("Can't delete")));
        }
        self.recordings = rec::load(&rec::dir());
        self.ticking(cx);
        cx.notify();
    }

    fn secondary(&self) -> Hsla {
        solid(self.look.palette.secondary)
    }

    fn dim(&self) -> Hsla {
        let mut c = solid(self.look.palette.secondary);
        c.a *= 0.25;
        c
    }

    fn glyph(&self, rows: &[&str], color: Hsla) -> Div {
        dots(rows.iter().map(|r| r.to_string()).collect(), 3.5, 1.5, color, gpui::transparent_black())
    }

    fn bar(&self) -> Div {
        let count = self.recordings.len();
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT)).child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(20.))
                .pr(px(20.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Recorder")))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(15.))
                        .text_color(self.secondary())
                        .child(if count == 0 { String::new() } else { count.to_string() }),
                ),
        )
    }

    fn row(&self, i: usize, r: &Recording, cx: &mut Context<Self>) -> gpui::AnyElement {
        let playing = self.player.as_ref().filter(|p| p.path == r.path);
        let open = self.open.as_ref() == Some(&r.path);
        let transcript = if open { std::fs::read_to_string(rec::transcript_path(&r.path)).ok() } else { None };
        let running = self.transcribing.as_ref().filter(|t| t.0 == r.path).map(|t| t.2.elapsed().as_secs_f64());
        let accent = solid(self.look.accent);
        let fg = solid(self.look.palette.foreground);
        let progress = playing.map(|p| if r.seconds > 0. { (p.seconds() / r.seconds).clamp(0., 1.) as f32 } else { 0. });
        let time = match playing {
            Some(p) => format!("{} / {}", rec::clock(p.seconds().min(r.seconds.max(p.seconds()))), rec::clock(r.seconds)),
            None => rec::clock(r.seconds),
        };
        island(&self.look)
            .id(("rec", i))
            .w_full()
            .px(px(16.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .active(|d| d.opacity(0.8))
            .on_click(cx.listener(move |this, _, _, cx| this.play(i, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .size(px(44.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(if playing.is_some() { accent } else { control_fill(&self.look) })
                            .child(if playing.is_some_and(|p| !p.paused()) {
                                self.glyph(&PAUSE, solid(self.look.on_accent))
                            } else {
                                self.glyph(&PLAY, if playing.is_some() { solid(self.look.on_accent) } else { fg })
                                    .ml(px(3.))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(rec::when(r.made, rec::now())),
                            )
                            .child(div().text_size(px(14.)).text_color(self.secondary()).child(time)),
                    )
                    .when(open, |d| {
                        d.child(
                            div()
                                .id(("delete", i))
                                .size(px(40.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(control_fill(&self.look))
                                .active(|d| d.opacity(0.6))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.delete(i, cx)
                                }))
                                .child(icon(Icon::Delete, px(20.), fg)),
                        )
                    }),
            )
            .when(open && transcript.is_none(), |d| {
                d.child(
                    div()
                        .id(("transcribe", i))
                        .self_start()
                        .px(px(16.))
                        .py(px(9.))
                        .rounded_full()
                        .bg(control_fill(&self.look))
                        .text_size(px(15.))
                        .when(running.is_none(), |d| {
                            d.active(|d| d.opacity(0.6)).on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.transcribe(i, cx)
                            }))
                        })
                        .text_color(if running.is_some() { self.secondary() } else { fg })
                        .child(match running {
                            Some(s) => format!("{} {}", say("Transcribing"), rec::clock(s)),
                            None => say("Transcribe").to_string(),
                        }),
                )
            })
            .when_some(transcript, |d, t| {
                d.child(transcript_view(&t, accent, self.secondary()))
            })
            .when_some(progress, |d, p| {
                d.child(
                    div()
                        .w_full()
                        .h(px(4.))
                        .rounded_full()
                        .bg(control_fill(&self.look))
                        .child(div().h_full().w(gpui::relative(p)).rounded_full().bg(accent)),
                )
            })
            .into_any_element()
    }

    /// Bottom: the record button, or while recording the time, the meter, pause and stop.
    fn panel(&self, cx: &mut Context<Self>) -> Div {
        let accent = solid(self.look.accent);
        let on_accent = solid(self.look.on_accent);
        let fg = solid(self.look.palette.foreground);
        let base = div()
            .absolute()
            .left(px(INSET))
            .right(px(INSET))
            .bottom(px(GESTURE_INSET + INSET))
            .flex()
            .justify_center();
        let Some(s) = &self.session else {
            return base.child(
                div()
                    .id("record")
                    .size(px(76.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(accent)
                    .shadow_lg()
                    .active(|d| d.opacity(0.7))
                    .on_click(cx.listener(|this, _, _, cx| this.record(cx)))
                    .child(div().size(px(26.)).rounded_full().bg(on_accent)),
            );
        };
        let paused = s.paused();
        base.child(
            island(&self.look)
                .w_full()
                .max_w(px(560.))
                .px(px(20.))
                .py(px(20.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().size(px(10.)).rounded_full().bg(if paused { self.secondary() } else { accent }))
                        .child(
                            div()
                                .text_size(px(15.))
                                .text_color(self.secondary())
                                .child(say(if paused { "Paused" } else { "Recording" }).to_string()),
                        ),
                )
                .child(div().text_size(px(52.)).font_weight(FontWeight::MEDIUM).child(rec::clock(s.seconds())))
                .child(dots(meter_rows(&s.levels()), 5., 2.6, accent, self.dim()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(28.))
                        .child(
                            div()
                                .id("pause")
                                .size(px(60.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(control_fill(&self.look))
                                .active(|d| d.opacity(0.6))
                                .on_click(cx.listener(|this, _, _, cx| this.pause_recording(cx)))
                                .child(if paused {
                                    self.glyph(&["..###..", ".#####.", "#######", "#######", "#######", ".#####.", "..###.."], accent)
                                } else {
                                    self.glyph(&PAUSE, fg)
                                }),
                        )
                        .child(
                            div()
                                .id("stop")
                                .size(px(76.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(accent)
                                .active(|d| d.opacity(0.7))
                                .on_click(cx.listener(|this, _, _, cx| this.stop_recording(cx)))
                                .child(self.glyph(&STOP, on_accent)),
                        ),
                ),
        )
    }
}

impl Render for Recorder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut parts: Vec<gpui::AnyElement> = vec![];
        if let Some(p) = &self.problem {
            parts.push(island(&self.look).w_full().p(px(20.)).text_color(solid(self.look.accent_text)).child(p.clone()).into_any_element());
        }
        if self.recordings.is_empty() {
            parts.push(
                island(&self.look)
                    .w_full()
                    .p(px(20.))
                    .text_color(self.secondary())
                    .child(say("No recordings yet. The round button starts one.").to_string())
                    .into_any_element(),
            );
        }
        let rows: Vec<_> = self.recordings.iter().enumerate().map(|(i, r)| self.row(i, r, cx)).collect();
        parts.extend(rows);
        let bottom = if self.session.is_some() { 420. } else { 120. };
        div()
            .size_full()
            .relative()
            .key_context("Recorder")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(
                div()
                    .id("list")
                    .size_full()
                    .overflow_y_scroll()
                    .px(px(INSET))
                    .pt(px(content_top() + INSET))
                    .pb(px(GESTURE_INSET + bottom))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(INSET))
                    .children(parts.into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
            )
            .child(self.bar())
            .child(self.panel(cx))
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        rec::selftest();
        assert_eq!(meter_rows(&[1.0])[0].len(), rec::LEVELS);
        assert_eq!(meter_rows(&[1.0]).iter().filter(|r| r.ends_with('#')).count(), METER_ROWS);
        assert_eq!(meter_rows(&[0.0]).iter().filter(|r| r.ends_with('#')).count(), 0);
        return println!("recorder selftest ok");
    }
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Recorder".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Recorder".into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Recorder::new(window, cx)),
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
