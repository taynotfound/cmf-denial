//! Contacts (CMF): the address book Calls and Messages read names from. A list by letter with search, a contact's
//! page with call and message buttons for each number, and a form to add or change one. The cards are vCard files
//! (store.rs), so vdirsyncer can sync them with a CardDAV server.

mod store;
mod style;

use std::process::{Command, Stdio};

use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::input::TextInput;
use denial_look_gpui::{Icon, backing, control_fill, glass_group, icon, island, say, solid};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, Font, FontWeight, Hsla, KeyBinding,
    Stateful, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions,
    div, prelude::*, px, size,
};
use gpui_platform::application;
use store::{Card, Kind};
use style::Style;

actions!(contacts, [Back]);

/// Calls and Messages: the port's restyled builds (tools/build-apps.sh) when installed, else Denial's.
fn app(name: &str) -> String {
    let ours = format!("/usr/local/lib/denial-apps/{name}");
    if std::path::Path::new(&ours).exists() { ours } else { format!("/usr/lib/denial-apps/{name}") }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    List,
    Search,
    /// A contact's page: an index into `cards`.
    Card(usize),
    /// The form: the contact changed, or None for a new one.
    Edit(Option<usize>),
}

struct Contacts {
    look: Look,
    style: Style,
    font: Font,
    focus_handle: FocusHandle,
    view: View,
    cards: Vec<Card>,
    search: Entity<TextInput>,
    name: Entity<TextInput>,
    phones: Vec<(Kind, Entity<TextInput>)>,
    emails: Vec<Entity<TextInput>>,
    problem: Option<String>,
    /// Delete was tapped once on the shown contact; a second tap deletes.
    deleting: bool,
    _subscriptions: Vec<Subscription>,
    _settings: gpui::Task<()>,
}

impl Focusable for Contacts {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Starts Calls or Messages with a number; they hand it to their running window if there is one.
fn open_with(app: &str, number: &str) -> Result<(), String> {
    let mut child = Command::new(app)
        .arg(number)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

impl Contacts {
    fn new(cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let search = cx.new(|cx| TextInput::new(say("Search contacts").to_string(), &look, 1, cx));
        let name = cx.new(|cx| TextInput::new(say("Name").to_string(), &look, 1, cx));
        let subscriptions = vec![cx.observe(&search, |_, _, cx| cx.notify()), cx.observe(&name, |_, _, cx| cx.notify())];
        Self {
            look,
            style: Style::load(),
            font,
            focus_handle: cx.focus_handle(),
            view: View::List,
            cards: store::load(&store::dir()),
            search,
            name,
            phones: vec![],
            emails: vec![],
            problem: None,
            deleting: false,
            _subscriptions: subscriptions,
            _settings: cx.spawn(async move |this, cx| {
                // Denial's look and our style afresh whenever settings.json changes.
                let Ok(mut watch) = denial_look::SettingsWatch::new() else { return };
                while watch.changed().await.is_ok() {
                    let (look, style) = cx.background_spawn(async { (Look::load(), Style::load()) }).await;
                    let taken = this.update(cx, |view, cx| {
                        view.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
                        view.look = look;
                        view.style = style;
                        cx.notify();
                    });
                    if taken.is_err() {
                        return;
                    }
                }
            }),
        }
    }

    /// `--add NUMBER`: the new-contact form with the number filled in.
    fn add(&mut self, number: String, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(None, window, cx);
        if let Some((_, field)) = self.phones.first() {
            field.update(cx, |f, cx| f.set_text(number, cx));
        }
    }

    fn reload(&mut self) {
        self.cards = store::load(&store::dir());
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.deleting = false;
        self.view = match self.view {
            View::List => return window.remove_window(),
            View::Search => {
                self.search.update(cx, |f, cx| f.clear(cx));
                View::List
            }
            View::Card(_) => self.list_view(cx),
            View::Edit(Some(i)) => View::Card(i),
            View::Edit(None) => self.list_view(cx),
        };
        if matches!(self.view, View::List | View::Search) {
            // Back on the list: read the folder again, for changes synced or made by another app.
            self.reload();
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The list, or the search when a query is still typed.
    fn list_view(&self, cx: &App) -> View {
        if self.search.read(cx).text().is_empty() { View::List } else { View::Search }
    }

    fn field(&self, placeholder: &str, text: &str, cx: &mut Context<Self>) -> Entity<TextInput> {
        let look = &self.look;
        let (placeholder, text) = (say(placeholder).to_string(), text.to_string());
        cx.new(|cx| {
            let mut f = TextInput::new(placeholder, look, 1, cx);
            f.set_text(text, cx);
            f
        })
    }

    fn edit(&mut self, which: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let card = which.and_then(|i| self.cards.get(i)).cloned();
        let name = card.as_ref().map_or(String::new(), |c| c.name.clone());
        self.name.update(cx, |f, cx| f.set_text(name, cx));
        let phones = card.as_ref().map_or(vec![], |c| c.phones.clone());
        self.phones = phones.iter().map(|(k, n)| (*k, self.field("Number", n, cx))).collect();
        if self.phones.is_empty() {
            self.phones.push((Kind::Mobile, self.field("Number", "", cx)));
        }
        let emails = card.as_ref().map_or(vec![], |c| c.emails.clone());
        self.emails = emails.iter().map(|e| self.field("E-mail", e, cx)).collect();
        self.problem = None;
        self.view = View::Edit(which);
        if which.is_none() {
            window.focus(&self.name.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Edit(which) = self.view else { return };
        let name = self.name.read(cx).text().trim().to_string();
        let phones: Vec<(Kind, String)> = self
            .phones
            .iter()
            .map(|(k, f)| (*k, f.read(cx).text().trim().to_string()))
            .filter(|(_, n)| !n.is_empty())
            .collect();
        let emails: Vec<String> =
            self.emails.iter().map(|f| f.read(cx).text().trim().to_string()).filter(|e| !e.is_empty()).collect();
        if name.is_empty() && phones.is_empty() {
            self.problem = Some(say("A contact needs a name or a number").to_string());
            return cx.notify();
        }
        let name = if name.is_empty() { phones[0].1.clone() } else { name };
        let card = which.and_then(|i| self.cards.get(i)).cloned();
        match store::save(&store::dir(), card.as_ref(), &name, &phones, &emails) {
            Ok(path) => {
                let index = card.map_or(0, |c| c.index);
                self.reload();
                let at = self.cards.iter().position(|c| c.path == path && c.index == index);
                self.view = at.map_or(View::List, View::Card);
                self.problem = None;
                window.focus(&self.focus_handle, cx);
            }
            Err(e) => self.problem = Some(format!("{}: {e}", say("Can't save"))),
        }
        cx.notify();
    }

    fn delete(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(card) = self.cards.get(i).cloned() else { return };
        match store::delete(&card) {
            Ok(()) => {
                self.reload();
                self.view = self.list_view(cx);
            }
            Err(e) => self.problem = Some(format!("{}: {e}", say("Can't delete"))),
        }
        cx.notify();
    }

    fn secondary(&self) -> Hsla {
        solid(self.look.palette.secondary)
    }

    fn round(&self, id: impl Into<gpui::ElementId>, which: Icon, size: f32, filled: bool) -> Stateful<Div> {
        div()
            .id(id.into())
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(if filled { solid(self.look.accent) } else { control_fill(&self.look) })
            .active(|d| d.opacity(0.6))
            .child(icon(
                which,
                px(size * 0.47),
                solid(if filled { self.look.on_accent } else { self.look.palette.foreground }),
            ))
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

    /// The initials in a circle: grey, accent-tinted or in Denial's colour for the name (Style (CMF) → avatars).
    fn avatar(&self, name: &str, size: f32) -> Div {
        let (tint, ink) = self.style.avatar(&self.look, name);
        div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(tint)
            .text_color(ink)
            .text_size(px(size * 0.4))
            .font_weight(FontWeight::SEMIBOLD)
            .child(store::initials(name))
    }

    fn bar(&self) -> Div {
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT))
    }

    fn group(&self) -> Div {
        glass_group(&self.look).size_full().flex().items_center().gap(px(10.))
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let back = |this: &Self, cx: &mut Context<Self>| {
            this.round("back", Icon::Back, 40., false).on_click(cx.listener(|this, _, window, cx| this.back(&Back, window, cx)))
        };
        let note = |this: &Self, text: String| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.))
                .text_color(if this.problem.is_some() { solid(this.look.accent_text) } else { this.secondary() })
                .child(this.problem.clone().unwrap_or(text))
        };
        match self.view {
            View::List => self.bar().child(
                self.group()
                    .pl(px(20.))
                    .pr(px(8.))
                    .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say("Contacts")))
                    .child(note(self, if self.cards.is_empty() { String::new() } else { self.cards.len().to_string() }))
                    .child(self.round("search", Icon::Search, 40., false).on_click(cx.listener(|this, _, window, cx| {
                        this.view = View::Search;
                        window.focus(&this.search.focus_handle(cx), cx);
                        cx.notify();
                    }))),
            ),
            View::Search => self.bar().child(
                self.group().px(px(8.)).child(back(self, cx)).child(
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
            ),
            View::Card(i) => self.bar().child(
                self.group().px(px(8.)).child(back(self, cx)).child(note(self, String::new())).child(
                    self.pill("edit", "Edit", false).on_click(cx.listener(move |this, _, window, cx| this.edit(Some(i), window, cx))),
                ),
            ),
            View::Edit(which) => self.bar().child(
                self.group()
                    .px(px(8.))
                    .child(back(self, cx))
                    .child(note(self, say(if which.is_some() { "Edit contact" } else { "New contact" }).to_string()))
                    .child(self.pill("save", "Save", true).on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))),
            ),
        }
    }

    fn row(&self, i: usize, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(("card", i))
            .w_full()
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(14.))
            .active(|d| d.opacity(0.6))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.view = View::Card(i);
                this.deleting = false;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .when(self.style.on, |d| d.py(px(10.)))
            .child(self.avatar(&card.name, if self.style.on { 48. } else { 44. }))
            .child(div().flex_1().min_w_0().truncate().text_size(px(if self.style.on { 19. } else { 18. })).child(card.name.clone()))
            .into_any_element()
    }

    /// One island per letter, the letter in its corner; while searching, the matches in one island.
    fn list(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let query = self.search.read(cx).text().trim().to_string();
        let searching = self.view == View::Search && !query.is_empty();
        let shown: Vec<(usize, &Card)> =
            self.cards.iter().enumerate().filter(|(_, c)| !searching || store::matches(c, &query)).collect();
        if shown.is_empty() {
            let text = if searching { "No one matches" } else { "No contacts yet. The plus adds one." };
            return vec![island(&self.look).w_full().p(px(20.)).text_color(self.secondary()).child(say(text).to_string()).into_any_element()];
        }
        let mut groups: Vec<(String, Vec<AnyElement>)> = vec![];
        for (i, card) in shown {
            let letter = if searching { String::new() } else { store::letter(&card.name) };
            let row = self.row(i, card, cx);
            match groups.last_mut() {
                Some((l, rows)) if *l == letter => rows.push(row),
                _ => groups.push((letter, vec![row])),
            }
        }
        if self.style.on {
            return vec![self.letter_column(groups)];
        }
        groups
            .into_iter()
            .map(|(letter, rows)| {
                island(&self.look)
                    .w_full()
                    .px(px(16.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .when(!letter.is_empty(), |d| {
                        d.child(div().pt(px(4.)).text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(solid(self.look.accent_text)).child(letter))
                    })
                    .children(rows)
                    .into_any_element()
            })
            .collect()
    }

    /// The CMF style's list: one island, each letter's contacts beside the letter, in dots when those are on.
    fn letter_column(&self, groups: Vec<(String, Vec<AnyElement>)>) -> AnyElement {
        let accent = solid(self.look.accent_text);
        let count = groups.len();
        island(&self.look)
            .w_full()
            .pl(px(14.))
            .pr(px(16.))
            .py(px(8.))
            .flex()
            .flex_col()
            .children(groups.into_iter().enumerate().map(|(n, (letter, rows))| {
                let mark = if self.style.dots { style::dot_letter(&letter, 3.4, accent) } else { None };
                let mark = mark.unwrap_or_else(|| {
                    div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(accent).child(letter)
                });
                div()
                    .flex()
                    .gap(px(12.))
                    // A hairline between letters.
                    .when(n + 1 < count, |d| d.border_b_1().border_color(gpui::Hsla { a: 0.08, ..solid(self.look.palette.foreground) }))
                    .child(div().flex_none().w(px(26.)).pt(px(19.)).flex().justify_center().child(mark))
                    .child(div().flex_1().min_w_0().flex().flex_col().children(rows))
            }))
            .into_any_element()
    }

    fn card_page(&self, i: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(card) = self.cards.get(i) else { return vec![] };
        let mut parts = vec![
            div()
                .w_full()
                .pt(px(12.))
                .pb(px(4.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .child(self.avatar(&card.name, 96.))
                .child(div().text_size(px(28.)).font_weight(FontWeight::SEMIBOLD).text_center().child(card.name.clone()))
                .into_any_element(),
        ];
        if !card.phones.is_empty() {
            parts.push(
                island(&self.look)
                    .w_full()
                    .px(px(16.))
                    .py(px(6.))
                    .flex()
                    .flex_col()
                    .children(card.phones.iter().enumerate().map(|(n, (kind, number))| {
                        let (call, text) = (number.clone(), number.clone());
                        div()
                            .w_full()
                            .py(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_size(px(18.)).truncate().child(number.clone()))
                                    .child(div().text_size(px(14.)).text_color(self.secondary()).child(say(kind.label()).to_string())),
                            )
                            .child(self.round(("message", n), Icon::Message, 48., false).on_click(cx.listener(move |this, _, _, cx| {
                                if let Err(e) = open_with(&app("messages"), &text) {
                                    this.problem = Some(e);
                                    cx.notify();
                                }
                            })))
                            .child(self.round(("call", n), Icon::Phone, 48., true).on_click(cx.listener(move |this, _, _, cx| {
                                if let Err(e) = open_with(&app("calls"), &call) {
                                    this.problem = Some(e);
                                    cx.notify();
                                }
                            })))
                    }))
                    .into_any_element(),
            );
        }
        if !card.emails.is_empty() {
            parts.push(
                island(&self.look)
                    .w_full()
                    .px(px(16.))
                    .py(px(6.))
                    .flex()
                    .flex_col()
                    .children(card.emails.iter().map(|e| {
                        div()
                            .py(px(10.))
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(18.)).truncate().child(e.clone()))
                            .child(div().text_size(px(14.)).text_color(self.secondary()).child(say("E-mail").to_string()))
                    }))
                    .into_any_element(),
            );
        }
        parts.push(
            div()
                .w_full()
                .pt(px(8.))
                .flex()
                .justify_center()
                .child(
                    self.pill("delete", if self.deleting { "Tap again to delete" } else { "Delete contact" }, self.deleting)
                        .when(!self.deleting, |d| d.text_color(solid(self.look.palette.error)))
                        .when(self.deleting, |d| d.bg(solid(denial_look::palette::DESTRUCTIVE)).text_color(solid(0xFFFFFF)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.deleting {
                                this.deleting = false;
                                this.delete(i, cx);
                            } else {
                                this.deleting = true;
                                cx.notify();
                            }
                        })),
                )
                .into_any_element(),
        );
        parts
    }

    /// A text field in a rounded well.
    fn well(&self, field: &Entity<TextInput>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .h(px(48.))
            .px(px(16.))
            .flex()
            .items_center()
            .rounded(px(14.))
            .bg(control_fill(&self.look))
            .child(div().flex_1().min_w_0().child(field.clone()))
    }

    fn form(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = self.name.read(cx).text().to_string();
        let section = |title: &str| div().pt(px(6.)).text_size(px(14.)).text_color(self.secondary()).child(say(title).to_string());
        let mut phones = island(&self.look).w_full().p(px(16.)).flex().flex_col().gap(px(10.)).child(section("Numbers"));
        for (n, (kind, field)) in self.phones.iter().enumerate() {
            phones = phones.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id(("kind", n))
                            .flex_none()
                            .w(px(86.))
                            .h(px(48.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(14.))
                            .bg(control_fill(&self.look))
                            .text_size(px(15.))
                            .text_color(solid(self.look.accent_text))
                            .active(|d| d.opacity(0.6))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = this.phones.get_mut(n) {
                                    p.0 = p.0.next();
                                }
                                cx.notify();
                            }))
                            .child(say(kind.label()).to_string()),
                    )
                    .child(self.well(field))
                    .child(self.round(("drop-phone", n), Icon::Minus, 40., false).on_click(cx.listener(move |this, _, _, cx| {
                        if n < this.phones.len() {
                            this.phones.remove(n);
                        }
                        cx.notify();
                    }))),
            );
        }
        phones = phones.child(self.pill("add-phone", "Add number", false).self_start().on_click(cx.listener(|this, _, window, cx| {
            let f = this.field("Number", "", cx);
            window.focus(&f.focus_handle(cx), cx);
            this.phones.push((Kind::Mobile, f));
            cx.notify();
        })));
        let mut emails = island(&self.look).w_full().p(px(16.)).flex().flex_col().gap(px(10.)).child(section("E-mail"));
        for (n, field) in self.emails.iter().enumerate() {
            emails = emails.child(div().flex().items_center().gap(px(8.)).child(self.well(field)).child(
                self.round(("drop-email", n), Icon::Minus, 40., false).on_click(cx.listener(move |this, _, _, cx| {
                    if n < this.emails.len() {
                        this.emails.remove(n);
                    }
                    cx.notify();
                })),
            ));
        }
        emails = emails.child(self.pill("add-email", "Add e-mail", false).self_start().on_click(cx.listener(|this, _, window, cx| {
            let f = this.field("E-mail", "", cx);
            window.focus(&f.focus_handle(cx), cx);
            this.emails.push(f);
            cx.notify();
        })));
        vec![
            div()
                .w_full()
                .pt(px(8.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .child(self.avatar(if name.trim().is_empty() { "#" } else { &name }, 80.))
                .into_any_element(),
            island(&self.look).w_full().p(px(16.)).flex().flex_col().gap(px(10.)).child(section("Name")).child(div().flex().child(self.well(&self.name))).into_any_element(),
            phones.into_any_element(),
            emails.into_any_element(),
        ]
    }

    fn add_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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
            .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx)))
            .child(icon(Icon::Plus, px(28.), solid(self.look.on_accent)))
    }
}

impl Render for Contacts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.view {
            View::List | View::Search => self.list(cx),
            View::Card(i) => self.card_page(i, cx),
            View::Edit(_) => self.form(cx),
        };
        let listing = matches!(self.view, View::List | View::Search);
        div()
            .size_full()
            .relative()
            .key_context("Contacts")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(
                div()
                    .id("page")
                    .size_full()
                    .overflow_y_scroll()
                    .px(px(INSET))
                    .pt(px(content_top() + INSET))
                    .pb(px(GESTURE_INSET + if listing { 110. } else { 40. }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(INSET))
                    .children(body.into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
            )
            .child(self.top_bar(cx))
            .when(self.view == View::List, |d| d.child(self.add_button(cx)))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--selftest") {
        store::selftest();
        style::selftest();
        return println!("contacts selftest ok");
    }
    // `--add NUMBER` (Calls' "Add to contacts"): a new instance, straight on the form.
    let add = match args.as_slice() {
        [flag, number] if flag == "--add" => Some(number.trim().to_string()),
        _ => None,
    };
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        denial_look_gpui::input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Contacts".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Contacts".into()),
                ..Default::default()
            },
            |_, cx| cx.new(Contacts::new),
        );
        cx.spawn(async move |cx| {
            let Ok(window) = open.await else { return };
            let _ = window.update(cx, |view, window, cx| match add {
                Some(number) => view.add(number, window, cx),
                None => window.focus(&view.focus_handle(cx), cx),
            });
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
