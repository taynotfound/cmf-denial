//! Weather (CMF): now (a dot glyph, the temperature, feels like, high and low), the next 24 hours, the week, and
//! humidity, wind, sunrise and sunset, for the city set in Settings › Weather, in Settings' temperature unit.
//! Opens with the last forecast and fetches a new one when it is older than 15 minutes; ↻ fetches now.

mod forecast;

use denial_look::mobile::{GESTURE_INSET, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::{backing, color, control_fill, island, say, solid};
use forecast::{Config, Forecast, age, day_name, degrees, describe, dots};
use gpui::{
    App, Bounds, Context, Div, FocusHandle, Focusable, Font, FontWeight, KeyBinding, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use gpui_platform::application;

actions!(weather, [Back]);

struct Weather {
    look: Look,
    font: Font,
    focus_handle: FocusHandle,
    config: Config,
    forecast: Option<Forecast>,
    /// Why the last fetch failed.
    problem: Option<String>,
    loading: bool,
}

impl Focusable for Weather {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Weather {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let config = Config::load();
        let forecast = Forecast::cached(&config);
        let mut this = Self { look, font, focus_handle: cx.focus_handle(), config, forecast, problem: None, loading: false };
        if this.forecast.as_ref().is_none_or(|f| forecast::now() - f.fetched > forecast::FRESH_SECS) {
            this.refresh(cx);
        }
        this
    }

    fn back(&mut self, _: &Back, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        // The city or unit may have changed in Settings since the app opened.
        self.config = Config::load();
        let config = self.config.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { Forecast::fetch(&config) }).await;
            let _ = this.update(cx, |v, cx| {
                v.loading = false;
                match result {
                    Ok(f) => {
                        v.forecast = Some(f);
                        v.problem = None;
                    }
                    Err(e) => v.problem = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A weather glyph in dots: `dot` across each, the accent for sun and lightning, the rest faintly lit.
    fn glyph(&self, code: u32, day: bool, dot: f32) -> Div {
        let rows = dots(describe(code).1, day);
        let lit = solid(self.look.palette.foreground);
        let accent = solid(self.look.accent);
        let off = color(self.look.palette.foreground, 0.07);
        div().flex().flex_col().gap(px(dot * 0.45)).children(rows.iter().map(|row| {
            div().flex().gap(px(dot * 0.45)).children(row.chars().map(|c| {
                div().size(px(dot)).rounded_full().bg(match c {
                    '#' => lit,
                    'o' => accent,
                    _ => off,
                })
            }))
        }))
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

    fn now_part(&self, f: &Forecast, cx: &mut Context<Self>) -> Div {
        let unit = self.config.fahrenheit;
        let today = f.days.first();
        let mut line = vec![format!("Feels like {}", degrees(f.feels, unit))];
        if let Some(d) = today {
            line.push(format!("H {}  L {}", degrees(d.high, unit), degrees(d.low, unit)));
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pt(px(24.))
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).child(f.place.clone()))
                    .child(self.refresh_button(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(104.))
                            .line_height(px(112.))
                            .font_weight(FontWeight::LIGHT)
                            .child(degrees(f.temp, unit)),
                    )
                    .child(self.glyph(f.code, f.is_day, 11.)),
            )
            .child(div().text_size(px(22.)).font_weight(FontWeight::MEDIUM).child(say(describe(f.code).0)))
            .child(div().text_size(px(16.)).text_color(self.secondary()).child(line.join("  ·  ")))
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("refresh")
            .size(px(44.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(control_fill(&self.look))
            .text_size(px(22.))
            .text_color(solid(self.look.accent_text))
            .when(self.loading, |d| d.opacity(0.4))
            .active(|d| d.opacity(0.6))
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
            .child("↻")
    }

    fn hours_part(&self, f: &Forecast) -> Div {
        let unit = self.config.fahrenheit;
        island(&self.look).w_full().py(px(16.)).flex().flex_col().gap(px(12.)).child(self.label("Next 24 hours").px(px(20.))).child(
            // The hours are the scroller's own children: it measures its scroll range from them.
            div().id("hours").w_full().flex().px(px(12.)).overflow_x_scroll().children(
                f.hours.iter().enumerate().map(|(i, (time, temp, code, day, rain))| {
                    div()
                        .w(px(58.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .child(div().text_size(px(13.)).text_color(self.secondary()).child(if i == 0 {
                            say("Now").to_string()
                        } else {
                            time.clone()
                        }))
                        .child(self.glyph(*code, *day, 3.))
                        .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(degrees(*temp, unit)))
                        .child(
                            div()
                                .h(px(14.))
                                .text_size(px(12.))
                                .text_color(solid(self.look.accent_text))
                                .child(if *rain >= 20 { format!("{rain}%") } else { String::new() }),
                        )
                }),
            ),
        )
    }

    fn days_part(&self, f: &Forecast) -> Div {
        let unit = self.config.fahrenheit;
        let today = f.days.first().map(|d| d.date.clone()).unwrap_or_default();
        island(&self.look).w_full().py(px(16.)).px(px(20.)).flex().flex_col().gap(px(10.)).child(self.label("This week")).children(
            f.days.iter().map(|d| {
                div()
                    .w_full()
                    .h(px(40.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(div().w(px(64.)).text_size(px(17.)).font_weight(FontWeight::MEDIUM).child(say(day_name(&d.date, &today))))
                    .child(self.glyph(d.code, true, 3.))
                    .child(
                        div()
                            .w(px(44.))
                            .text_size(px(13.))
                            .text_color(solid(self.look.accent_text))
                            .child(if d.rain >= 20 { format!("{}%", d.rain) } else { String::new() }),
                    )
                    .child(div().flex_1())
                    .child(div().w(px(48.)).text_right().text_size(px(17.)).text_color(self.secondary()).child(degrees(d.low, unit)))
                    .child(div().w(px(48.)).text_right().text_size(px(17.)).font_weight(FontWeight::MEDIUM).child(degrees(d.high, unit)))
            }),
        )
    }

    fn details_part(&self, f: &Forecast) -> Div {
        let today = f.days.first();
        let wind = if self.config.fahrenheit { format!("{:.0} mph", f.wind / 1.609) } else { format!("{:.0} km/h", f.wind) };
        let cells = [
            ("Humidity", if f.humidity.is_finite() { format!("{:.0}%", f.humidity) } else { "–".into() }),
            ("Wind", if f.wind.is_finite() { wind } else { "–".into() }),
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
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(INSET))
            .child(div().flex().gap(px(INSET)).child(cell(&cells[0])).child(cell(&cells[1])))
            .child(div().flex().gap(px(INSET)).child(cell(&cells[2])).child(cell(&cells[3])))
    }

    fn note(&self, text: String) -> Div {
        island(&self.look).w_full().p(px(20.)).text_color(self.secondary()).child(text)
    }
}

impl Render for Weather {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut parts: Vec<gpui::AnyElement> = vec![];
        match self.forecast.clone() {
            Some(f) => {
                parts.push(self.now_part(&f, cx).into_any_element());
                if let Some(p) = &self.problem {
                    parts.push(self.note(format!("{p}. Showing the last forecast.")).into_any_element());
                }
                parts.push(self.hours_part(&f).into_any_element());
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
                parts.push(
                    div()
                        .w_full()
                        .pt(px(24.))
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).child(say("Weather")))
                        .child(self.refresh_button(cx))
                        .into_any_element(),
                );
                let text = match (&self.problem, self.loading) {
                    (_, true) => say("Getting the forecast…").to_string(),
                    (Some(p), _) => p.clone(),
                    (None, _) => say("No forecast yet").to_string(),
                };
                parts.push(self.note(text).into_any_element());
            }
        }
        div()
            .size_full()
            .key_context("Weather")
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
                    .pt(px(content_top()))
                    .pb(px(GESTURE_INSET + INSET))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(INSET))
                    .children(parts.into_iter().map(|p| div().w_full().max_w(px(560.)).child(p))),
            )
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        forecast::selftest();
        return println!("weather selftest ok");
    }
    application().with_assets(denial_look_gpui::Assets).run(|cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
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
