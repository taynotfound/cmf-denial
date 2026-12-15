//! Notes (CMF): a list of notes (pinned first, then the latest), search, and an editor that saves as you type.
//! Each note is a plain text file in ~/Documents/Notes (see store.rs); the first line is its title.

mod store;

use std::path::PathBuf;
use std::time::Duration;

use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::TextInput;
use denial_look_gpui::{Icon, backing, control_fill, glass_group, icon, island, say, solid};
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, KeyBinding, Stateful, Subscription,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div, prelude::*, px,
    size,
};
use gpui_platform::application;
use store::Note;

actions!(notes, [Back]);

#[derive(Clone, Copy, PartialEq)]
enum View {
    List,
    Search,
    Edit,
}

struct Notes {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    view: View,
    notes: Vec<Note>,
    pinned: Vec<String>,
    search: Entity<TextInput>,
    editor: Entity<TextInput>,
    /// The note open in the editor; None until a new one gets its first text.
    open: Option<PathBuf>,
    /// The text last written to `open`, so a save happens only when it changed.
    saved: String,
    /// When the open note was last changed.
    edited: i64,
    /// Counts edits, so only the last one in a pause saves.
    edit_id: u64,
    /// Why the last save or delete failed.
    problem: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Notes {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Notes {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let search = cx.new(|cx| TextInput::new(say("Search notes").to_string(), &look, 1, cx));
        // Lines enough that the field never stops growing: its box (the rest of the screen) bounds it, and it
        // scrolls inside that, keeping the cursor in view above the keyboard.
        let editor = cx.new(|cx| {
            let mut field = TextInput::new(say("Write something").to_string(), &look, 100_000, cx);
            field.set_text_size(17., cx);
            field
        });
        let subscriptions = vec![
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.observe(&editor, |this, _, cx| this.edited_soon(cx)),
        ];
        // Closed from the app switcher while typing: what was typed is saved first.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = this.update(cx, |v, cx| v.save(cx));
            true
        });
        let pinned = store::load_pinned();
        Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            view: View::List,
            notes: store::load(&store::notes_dir(), &pinned),
            pinned,
            search,
            editor,
            open: None,
            saved: String::new(),
            edited: 0,
            edit_id: 0,
            problem: None,
            _subscriptions: subscriptions,
        }
    }

    fn reload(&mut self) {
        self.notes = store::load(&store::notes_dir(), &self.pinned);
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        match self.view {
            View::Edit => self.close_editor(window, cx),
            View::Search => {
                self.search.update(cx, |f, cx| f.clear(cx));
                self.view = View::List;
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            View::List => window.remove_window(),
        }
    }

    fn open_note(&mut self, note: Option<Note>, window: &mut Window, cx: &mut Context<Self>) {
        let text = note.as_ref().map_or_else(String::new, |n| n.text.clone());
        self.edited = note.as_ref().map_or_else(store::now, |n| n.modified);
        self.open = note.map(|n| n.path);
        self.saved = text.clone();
        self.problem = None;
        self.editor.update(cx, |f, cx| f.set_text(text, cx));
        self.view = View::Edit;
        if self.open.is_none() {
            // A new note: straight to typing.
            window.focus(&self.editor.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        // A note emptied out is not kept.
        if self.editor.read(cx).text().trim().is_empty() {
            if let Some(path) = self.open.take() {
                let _ = std::fs::remove_file(&path);
                self.unpin(&path);
            }
        }
        self.open = None;
        self.view = if self.search.read(cx).text().is_empty() { View::List } else { View::Search };
        self.reload();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Saves a moment after typing stops.
    fn edited_soon(&mut self, cx: &mut Context<Self>) {
        if self.view != View::Edit || self.editor.read(cx).text() == self.saved {
            return;
        }
        self.edit_id += 1;
        let id = self.edit_id;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |v, cx| {
                if v.edit_id == id {
                    v.save(cx);
                }
            });
        })
        .detach();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().to_string();
        if text == self.saved || (self.open.is_none() && text.trim().is_empty()) {
            return;
        }
        let path = self.open.get_or_insert_with(|| store::new_path(&store::notes_dir(), store::now())).clone();
        match store::write_atomic(&path, &text) {
            Ok(()) => {
                self.saved = text;
                self.edited = store::now();
                self.problem = None;
            }
            Err(e) => self.problem = Some(format!("Not saved: {e}")),
        }
        cx.notify();
    }

    fn unpin(&mut self, path: &std::path::Path) {
        let name = store::name(path);
        if self.pinned.contains(&name) {
            self.pinned.retain(|n| *n != name);
            let _ = store::save_pinned(&self.pinned);
        }
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        // A new note is saved first, so it has a file to pin.
        self.save(cx);
        let Some(path) = self.open.clone() else { return };
        let name = store::name(&path);
        if self.pinned.contains(&name) {
            self.unpin(&path);
        } else {
            self.pinned.push(name);
            if let Err(e) = store::save_pinned(&self.pinned) {
                self.problem = Some(format!("Not pinned: {e}"));
            }
        }
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.open.clone() {
            self.save(cx);
            if let Err(e) = store::trash(&path) {
                self.problem = Some(format!("Not deleted: {e}"));
                cx.notify();
                return;
            }
            self.unpin(&path);
        }
        self.open = None;
        self.saved.clear();
        self.editor.update(cx, |f, cx| f.clear(cx));
        self.close_editor(window, cx);
    }

    fn secondary(&self) -> gpui::Hsla {
        solid(self.look.palette.secondary)
    }

    /// A round button in a bar; `on` draws its icon in the accent.
    fn round(&self, id: &'static str, which: Icon, on: bool) -> Stateful<Div> {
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
            .child(icon(
                which,
                px(20.),
                solid(if on { self.look.accent_text } else { self.look.palette.foreground }),
            ))
    }

    fn bar(&self) -> Div {
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT))
    }

    fn list_bar(&self, cx: &mut Context<Self>) -> Div {
        self.bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(20.))
                .pr(px(8.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Notes")))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(15.))
                        .text_color(self.secondary())
                        .child(if self.notes.is_empty() { String::new() } else { self.notes.len().to_string() }),
                )
                .child(self.round("search", Icon::Search, false).on_click(cx.listener(|this, _, window, cx| {
                    this.view = View::Search;
                    window.focus(&this.search.focus_handle(cx), cx);
                    cx.notify();
                }))),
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
                .child(self.round("back", Icon::Back, false).on_click(cx.listener(|this, _, window, cx| this.back(&Back, window, cx))))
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
                        .child(div().flex_1().min_w_0().child(self.search.clone())),
                ),
        )
    }

    fn edit_bar(&self, cx: &mut Context<Self>) -> Div {
        let pinned = self.open.as_ref().is_some_and(|p| self.pinned.contains(&store::name(p)));
        self.bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .child(self.round("back", Icon::Back, false).on_click(cx.listener(|this, _, window, cx| this.back(&Back, window, cx))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(14.))
                        .text_color(self.secondary())
                        .truncate()
                        .child(match &self.problem {
                            Some(p) => p.clone(),
                            None if self.open.is_none() => say("New note").to_string(),
                            None => format!("{} {}", say("Edited"), store::when(self.edited, store::now())),
                        }),
                )
                .child(self.round("pin", Icon::Pin, pinned).on_click(cx.listener(|this, _, _, cx| this.toggle_pin(cx))))
                .child(self.round("delete", Icon::Delete, false).on_click(cx.listener(|this, _, window, cx| this.delete(window, cx)))),
        )
    }

    fn row(&self, i: usize, note: &Note, cx: &mut Context<Self>) -> gpui::AnyElement {
        let title = store::title(&note.text);
        let preview = store::preview(&note.text);
        let open = note.clone();
        island(&self.look)
            .id(("note", i))
            .w_full()
            .px(px(20.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .active(|d| d.opacity(0.7))
            .on_click(cx.listener(move |this, _, window, cx| this.open_note(Some(open.clone()), window, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(note.pinned, |d| d.child(icon(Icon::Pin, px(16.), solid(self.look.accent_text))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(if title.is_empty() { say("Empty note").to_string() } else { title }),
                    )
                    .child(div().text_size(px(13.)).text_color(self.secondary()).child(store::when(note.modified, store::now()))),
            )
            .when(!preview.is_empty(), |d| {
                d.child(div().text_size(px(15.)).text_color(self.secondary()).line_clamp(2).child(preview))
            })
            .into_any_element()
    }

    fn note_text(&self, text: &str) -> gpui::AnyElement {
        island(&self.look).w_full().p(px(20.)).text_color(self.secondary()).child(say(text).to_string()).into_any_element()
    }

    fn list_parts(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let query = self.search.read(cx).text().trim().to_string();
        let shown: Vec<(usize, &Note)> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| self.view != View::Search || store::matches(&n.text, &query))
            .collect();
        if shown.is_empty() {
            return vec![self.note_text(match (self.view, self.notes.is_empty()) {
                (View::Search, false) => "No note has that",
                _ => "No notes yet. The pencil starts one.",
            })];
        }
        shown.into_iter().map(|(i, n)| self.row(i, n, cx)).collect()
    }

    /// The round pencil button, bottom right, that starts a note.
    fn new_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("new")
            .absolute()
            .right(px(INSET + 14.))
            .bottom(px(GESTURE_INSET + 18.))
            .size(px(64.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(solid(self.look.accent))
            .shadow_lg()
            .active(|d| d.opacity(0.7))
            .on_click(cx.listener(|this, _, window, cx| this.open_note(None, window, cx)))
            .child(icon(Icon::New, px(26.), solid(self.look.on_accent)))
    }
}

impl Render for Notes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .size_full()
            .relative()
            .key_context("Notes")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground));
        if self.view == View::Edit {
            let field = self.editor.clone();
            return root
                .child(
                    div()
                        .size_full()
                        .px(px(INSET))
                        .pt(px(content_top() + INSET))
                        .pb(px(INSET))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            island(&self.look)
                                .id("page")
                                .w_full()
                                .max_w(px(560.))
                                .flex_1()
                                .min_h_0()
                                .px(px(20.))
                                .py(px(18.))
                                .flex()
                                .flex_col()
                                // A tap below the text still starts typing.
                                .on_click(cx.listener(move |_, _, window, cx| {
                                    window.focus(&field.focus_handle(cx), cx);
                                }))
                                .child(self.editor.clone()),
                        ),
                )
                .child(self.edit_bar(cx));
        }
        let bar = if self.view == View::Search { self.search_bar(cx) } else { self.list_bar(cx) };
        root.child(
            div()
                .id(if self.view == View::Search { "found" } else { "list" })
                .size_full()
                .overflow_y_scroll()
                .px(px(INSET))
                .pt(px(content_top() + INSET))
                .pb(px(GESTURE_INSET + 100.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(INSET))
                .children(self.list_parts(cx).into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
        )
        .child(bar)
        .when(self.view == View::List, |d| d.child(self.new_button(cx)))
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        store::selftest();
        return println!("notes selftest ok");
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
                titlebar: Some(TitlebarOptions { title: Some("Notes".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Notes".into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Notes::new(window, cx)),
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
