//! Calculator (CMF): a keypad, the sum as typed, and its answer under it as you type. = makes the answer the new
//! sum; the last sum stays above it. Parentheses, percent (of the number before: 200 + 10 % is 220) and a sign key.

mod sum;

use denial_look::mobile::{GESTURE_INSET, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::{backing, control_fill, solid};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, Font, FontWeight, KeyBinding, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use gpui_platform::application;

actions!(calculator, [Back]);

/// The keypad, row by row: what the key shows.
const KEYS: [[&str; 4]; 5] = [
    ["AC", "( )", "%", "÷"],
    ["7", "8", "9", "×"],
    ["4", "5", "6", "−"],
    ["1", "2", "3", "+"],
    ["±", "0", ".", "="],
];

struct Calculator {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    /// The sum being typed, as shown.
    sum: String,
    /// The sum before the last =, with its answer, shown small above.
    last: Option<String>,
    /// The sum is an answer from =: a digit starts a new sum, an operator goes on from it.
    answered: bool,
}

impl Focusable for Calculator {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Calculator {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        Self { look, font, focus_handle: cx.focus_handle(), sum: String::new(), last: None, answered: false }
    }

    fn back(&mut self, _: &Back, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn press(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "AC" => {
                if self.sum.is_empty() {
                    self.last = None;
                }
                self.sum.clear();
            }
            "⌫" => {
                self.sum.pop();
            }
            "=" => {
                if let Ok(value) = sum::eval(&self.sum) {
                    let answer = sum::show(value);
                    if answer != self.sum {
                        self.last = Some(format!("{} = {answer}", self.sum));
                        self.sum = answer;
                        self.answered = true;
                    }
                }
                cx.notify();
                return;
            }
            "±" => self.sum = sum::flip_sign(&self.sum),
            "( )" => {
                if self.answered {
                    self.sum.clear();
                }
                self.sum.push(sum::paren(&self.sum));
            }
            _ => {
                if self.answered && key.chars().all(|c| c.is_ascii_digit() || c == '.') {
                    self.sum.clear();
                }
                sum::push(&mut self.sum, key);
            }
        }
        self.answered = false;
        cx.notify();
    }

    fn key(&self, label: &'static str, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let operator = matches!(label, "÷" | "×" | "−" | "+" | "%" | "( )");
        let equals = label == "=";
        let clear = label == "AC";
        let shown = if clear && !self.sum.is_empty() { "C" } else { label };
        div()
            .id(label)
            .flex_1()
            .h(px(76.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(if (operator || equals) && label != "( )" && label != "%" { 40. } else { 28. }))
            .font_weight(if equals || operator { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .bg(if equals { solid(self.look.accent) } else { control_fill(&self.look) })
            .text_color(solid(if equals {
                self.look.on_accent
            } else if operator || clear {
                self.look.accent_text
            } else {
                self.look.palette.foreground
            }))
            .active(|d| d.opacity(0.6))
            .on_click(cx.listener(move |this, _, _, cx| this.press(label, cx)))
            .child(shown)
    }

    fn display(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = match sum::eval(&self.sum) {
            Ok(v) if !self.answered && sum::has_operator(&self.sum) => sum::show(v),
            Err(sum::Error::DivideByZero) => "Can't divide by 0".into(),
            _ => String::new(),
        };
        let shown = if self.sum.is_empty() { "0".to_string() } else { self.sum.clone() };
        // Long sums get smaller, then wrap.
        let big = (84. - (shown.chars().count() as f32 - 7.).max(0.) * 5.).clamp(40., 84.);
        div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .justify_end()
            .items_end()
            .gap(px(6.))
            .px(px(8.))
            .pb(px(18.))
            .when_some(self.last.clone(), |d, last| {
                d.child(div().text_size(px(20.)).text_color(solid(self.look.palette.secondary)).child(last))
            })
            .child(
                div()
                    .text_size(px(big))
                    .line_height(px(big * 1.15))
                    .font_weight(FontWeight::MEDIUM)
                    .text_right()
                    .child(shown),
            )
            .child(
                div()
                    .h(px(44.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(div().text_size(px(28.)).text_color(solid(self.look.palette.secondary)).child(preview))
                    .child(
                        div()
                            .id("backspace")
                            .h(px(44.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .text_size(px(34.))
                            .text_color(solid(self.look.accent_text))
                            .active(|d| d.opacity(0.6))
                            .on_click(cx.listener(|this, _, _, cx| this.press("⌫", cx)))
                            .child("⌫"),
                    ),
            )
    }
}

impl Render for Calculator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = vec![];
        for row in KEYS {
            let keys: Vec<_> = row.into_iter().map(|k| self.key(k, cx)).collect();
            rows.push(div().w_full().flex().gap(px(12.)).children(keys));
        }
        div()
            .size_full()
            .key_context("Calculator")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .flex()
            .flex_col()
            .items_center()
            .px(px(INSET))
            .pt(px(content_top()))
            .pb(px(GESTURE_INSET + INSET))
            .child(
                div()
                    .size_full()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(self.display(cx))
                    .children(rows),
            )
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        sum::selftest();
        return println!("calculator selftest ok");
    }
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Calculator".into()), ..Default::default() }),
                app_id: Some("dev.tetris.Calculator".into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Calculator::new(window, cx)),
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
