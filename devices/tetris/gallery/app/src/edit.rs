//! The editor. Crop: drag a corner (kept to the chosen ratio) or the inside; Turn quarter-turns the picture.
//! Markup: pen, marker, arrow, box and pixelate (for hiding what should not be shared), in seven colours and three
//! sizes, drawn on the cropped picture. Undo and Redo step through whole states. Save writes a copy beside the
//! picture (paint.rs burns the edit in) and opens it in the viewer.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use denial_look::INSET;
use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT};
use denial_look_gpui::{color, glass_group, say, solid};
use gpui::{
    AnyElement, Bounds, ClickEvent, ContentMask, Context, Corners, LineCap, LineJoin, PathBuilder,
    PathStyle, Pixels, Point, RenderImage, StrokeOptions, Window, div, fill, point, prelude::*, px, size,
};
use image::RgbaImage;

use crate::paint::{self, Edit, Rect, Shape, Tool};
use crate::{Gallery, Pad, surface, to_render};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Crop,
    Markup,
}

/// Ratio chips: name, width over height (None: free; 0: the picture's own).
const RATIOS: [(&str, Option<f32>); 6] =
    [("Free", None), ("Original", Some(0.)), ("1:1", Some(1.)), ("4:5", Some(0.8)), ("16:9", Some(16. / 9.)), ("9:16", Some(9. / 16.))];
const TOOLS: [(Tool, &str); 7] = [
    (Tool::Pen, "Pen"),
    (Tool::Marker, "Marker"),
    (Tool::Arrow, "Arrow"),
    (Tool::Box, "Box"),
    (Tool::Text, "Text"),
    (Tool::Pixelate, "Pixelate"),
    (Tool::Pan, "Pan"),
];
/// Label font sizes on screen, lp, for S, M and L.
const TEXT_SIZES: [f32; 3] = [16., 26., 40.];
/// Markup zoom steps (GPUI does not recognise two-finger pinches yet).
const ZOOMS: [f32; 3] = [1., 2., 4.];
/// Colours after the accent.
const COLORS: [u32; 6] = [0xFFFFFF, 0x000000, 0xFF3B30, 0xFFD60A, 0x34C759, 0x0A84FF];
/// Pen widths on screen, lp; a marker is three times as wide.
const SIZES: [(f32, &str); 3] = [(3., "S"), (6., "M"), (12., "L")];
/// A finger this near a crop corner, lp, takes the corner.
const GRAB: f32 = 40.;
/// The crop is never smaller than this on screen, lp.
const MIN_CROP: f32 = 48.;
/// The tool rows' height above the bottom bar, lp.
const TOOLS_HEIGHT: f32 = 2. * 44. + 8.;

enum Grab {
    /// The corner held still while the other moves.
    Corner((f32, f32)),
    Move { from: (f32, f32), start: Rect },
}

pub struct Editor {
    path: PathBuf,
    original: Arc<RgbaImage>,
    /// `original` turned by `edit.turns`.
    base: Arc<RgbaImage>,
    base_turns: u8,
    render: Arc<RenderImage>,
    edit: Edit,
    history: Vec<Edit>,
    undone: Vec<Edit>,
    /// The state when the finger went down.
    before: Option<Edit>,
    mode: Mode,
    tool: Tool,
    /// 0 is the accent, then COLORS.
    color: usize,
    size: usize,
    ratio: usize,
    drawing: Option<Shape>,
    grab: Option<Grab>,
    saving: bool,
    /// Markup zoom, an index into ZOOMS, and the zoomed view's centre (picture px).
    zoom: usize,
    center: Option<(f32, f32)>,
    /// Pan: where the finger went down and the view's centre then.
    pan: Option<(Point<Pixels>, (f32, f32))>,
    /// A label being typed: its top left and font size (picture px).
    typing: Option<((f32, f32), f32)>,
}

/// Picture pixels to screen and back: the view rectangle (picture px) fitted into the bounds.
#[derive(Clone, Copy)]
struct Fit {
    view: Rect,
    ox: f32,
    oy: f32,
    scale: f32,
}

impl Fit {
    fn new(bounds: Bounds<Pixels>, view: Rect) -> Self {
        let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let scale = (bw / view.w.max(1.)).min(bh / view.h.max(1.));
        Self {
            view,
            ox: f32::from(bounds.origin.x) + (bw - view.w * scale) / 2.,
            oy: f32::from(bounds.origin.y) + (bh - view.h * scale) / 2.,
            scale,
        }
    }

    fn screen(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        point(px(self.ox + (x - self.view.x) * self.scale), px(self.oy + (y - self.view.y) * self.scale))
    }

    fn picture(&self, p: Point<Pixels>) -> (f32, f32) {
        ((f32::from(p.x) - self.ox) / self.scale + self.view.x, (f32::from(p.y) - self.oy) / self.scale + self.view.y)
    }

    fn rect(&self, r: Rect) -> Bounds<Pixels> {
        Bounds::new(self.screen((r.x, r.y)), size(px(r.w * self.scale), px(r.h * self.scale)))
    }
}

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

fn hex([r, g, b]: [u8; 3]) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

impl Editor {
    fn new(path: PathBuf, original: RgbaImage) -> Self {
        let (w, h) = original.dimensions();
        let original = Arc::new(original);
        Self {
            path,
            render: to_render(&original),
            base: original.clone(),
            original,
            base_turns: 0,
            edit: Edit::new(w, h),
            history: vec![],
            undone: vec![],
            before: None,
            mode: Mode::Crop,
            tool: Tool::Pen,
            color: 0,
            size: 1,
            ratio: 0,
            drawing: None,
            grab: None,
            saving: false,
            zoom: 0,
            center: None,
            pan: None,
            typing: None,
        }
    }

    fn dims(&self) -> (f32, f32) {
        (self.base.width() as f32, self.base.height() as f32)
    }

    /// Makes `base` match the edit's turns (after a turn, an undo or a redo).
    fn sync(&mut self) {
        if self.base_turns != self.edit.turns {
            self.base = Arc::new(paint::turn(&self.original, self.edit.turns));
            self.render = to_render(&self.base);
            self.base_turns = self.edit.turns;
        }
    }

    fn commit(&mut self, before: Edit) {
        if before != self.edit {
            self.history.push(before);
            self.undone.clear();
        }
    }

    fn change(&mut self, f: impl FnOnce(&mut Self)) {
        let before = self.edit.clone();
        f(self);
        self.commit(before);
        self.sync();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.history.pop() {
            self.undone.push(std::mem::replace(&mut self.edit, prev));
            self.sync();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.undone.pop() {
            self.history.push(std::mem::replace(&mut self.edit, next));
            self.sync();
        }
    }

    fn ratio_value(&self) -> Option<f32> {
        let (w, h) = (self.original.width() as f32, self.original.height() as f32);
        let own = if self.edit.turns % 2 == 1 { h / w } else { w / h };
        RATIOS[self.ratio].1.map(|r| if r == 0. { own } else { r })
    }

    /// The largest crop of the chosen ratio, centred.
    fn pick_ratio(&mut self, i: usize) {
        self.ratio = i;
        let Some(r) = self.ratio_value() else { return };
        let (w, h) = self.dims();
        let (cw, ch) = if w / h > r { (h * r, h) } else { (w, w / r) };
        self.change(|e| e.edit.crop = Rect { x: (w - cw) / 2., y: (h - ch) / 2., w: cw, h: ch });
    }

    fn view_rect(&self) -> Rect {
        let (w, h) = self.dims();
        match self.mode {
            Mode::Crop => Rect::full(w as u32, h as u32),
            Mode::Markup => {
                let c = self.edit.crop;
                let z = ZOOMS[self.zoom];
                if z <= 1. {
                    return c;
                }
                let (w, h) = (c.w / z, c.h / z);
                let (mx, my) = self.center.unwrap_or((c.x + c.w / 2., c.y + c.h / 2.));
                Rect { x: (mx - w / 2.).clamp(c.x, c.x + c.w - w), y: (my - h / 2.).clamp(c.y, c.y + c.h - h), w, h }
            }
        }
    }

    fn drag_corner(&mut self, anchor: (f32, f32), p: (f32, f32), scale: f32) {
        let (iw, ih) = self.dims();
        let sx = if p.0 >= anchor.0 { 1. } else { -1. };
        let sy = if p.1 >= anchor.1 { 1. } else { -1. };
        let max_w = if sx > 0. { iw - anchor.0 } else { anchor.0 };
        let max_h = if sy > 0. { ih - anchor.1 } else { anchor.1 };
        let min = MIN_CROP / scale;
        let (mut w, mut h) = ((p.0 - anchor.0).abs().max(min), (p.1 - anchor.1).abs().max(min));
        match self.ratio_value() {
            Some(r) => {
                if w / h > r {
                    w = h * r;
                } else {
                    h = w / r;
                }
                if w > max_w {
                    w = max_w;
                    h = w / r;
                }
                if h > max_h {
                    h = max_h;
                    w = h * r;
                }
            }
            None => {
                w = w.min(max_w);
                h = h.min(max_h);
            }
        }
        self.edit.crop = Rect::span(anchor, (anchor.0 + sx * w, anchor.1 + sy * h));
    }

    fn ink(&self, accent: u32) -> [u8; 3] {
        rgb(if self.color == 0 { accent } else { COLORS[self.color - 1] })
    }

    fn press(&mut self, p: (f32, f32), scale: f32, pad: Pad, accent: u32) {
        match (self.mode, pad) {
            (Mode::Crop, Pad::Down) => {
                self.before = Some(self.edit.clone());
                let c = self.edit.crop;
                let corners = [(c.x, c.y), (c.x + c.w, c.y), (c.x + c.w, c.y + c.h), (c.x, c.y + c.h)];
                let near = corners
                    .iter()
                    .enumerate()
                    .map(|(i, q)| (i, ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt()))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, d)| *d * scale < GRAB);
                self.grab = match near {
                    Some((i, _)) => Some(Grab::Corner(corners[(i + 2) % 4])),
                    None if c.contains(p) => Some(Grab::Move { from: p, start: c }),
                    None => None,
                };
            }
            (Mode::Crop, Pad::Move) => match self.grab {
                Some(Grab::Corner(anchor)) => self.drag_corner(anchor, p, scale),
                Some(Grab::Move { from, start }) => {
                    let (iw, ih) = self.dims();
                    self.edit.crop = Rect {
                        x: (start.x + p.0 - from.0).clamp(0., iw - start.w),
                        y: (start.y + p.1 - from.1).clamp(0., ih - start.h),
                        ..start
                    };
                }
                None => {}
            },
            (Mode::Crop, Pad::Up) => {
                self.grab = None;
                if let Some(b) = self.before.take() {
                    self.commit(b);
                }
            }
            // A stroke starts on the picture, not on the margin around it.
            (Mode::Markup, Pad::Down) if !self.view_rect().contains(p) => {}
            (Mode::Markup, Pad::Down) => {
                let mut width = SIZES[self.size].0 / scale;
                if self.tool == Tool::Marker {
                    width *= 3.;
                }
                self.drawing = Some(Shape {
                    tool: self.tool,
                    color: self.ink(accent),
                    width,
                    points: match self.tool {
                        Tool::Pen | Tool::Marker => vec![p],
                        _ => vec![p, p],
                    },
                    text: String::new(),
                });
            }
            (Mode::Markup, Pad::Move) => {
                if let Some(s) = &mut self.drawing {
                    match s.tool {
                        Tool::Pen | Tool::Marker => {
                            let last = *s.points.last().unwrap();
                            if ((last.0 - p.0).powi(2) + (last.1 - p.1).powi(2)).sqrt() * scale > 2. {
                                s.points.push(p);
                            }
                        }
                        _ => s.points[1] = p,
                    }
                }
            }
            (Mode::Markup, Pad::Up) => {
                if let Some(s) = self.drawing.take() {
                    let big = match s.tool {
                        Tool::Pen | Tool::Marker => true,
                        _ => {
                            let r = Rect::span(s.points[0], s.points[1]);
                            r.w.max(r.h) * scale > 8.
                        }
                    };
                    if big {
                        self.change(|e| e.edit.shapes.push(s));
                    }
                }
            }
        }
    }
}

/// Paints a shape as GPUI paths (the live version of paint.rs's raster).
fn paint_shape(window: &mut Window, cx: &mut gpui::App, fit: &Fit, base: &RgbaImage, shape: &Shape, font: &gpui::Font) {
    if shape.tool == Tool::Text {
        let size = shape.width * fit.scale;
        let run = gpui::TextRun {
            len: shape.text.len(),
            font: font.clone(),
            color: solid(hex(shape.color)),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(shape.text.clone().into(), px(size), &[run], None);
        let _ = line.paint(fit.screen(shape.points[0]), px(size * paint::LINE), gpui::TextAlign::Left, None, window, cx);
        return;
    }
    if shape.tool == Tool::Pixelate {
        let area = Rect::span(shape.points[0], shape.points[1]);
        for (x, y, w, h, c) in paint::blocks(base, area) {
            let r = fit.rect(Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 });
            window.paint_quad(fill(r, solid(hex(c))));
        }
        return;
    }
    let width = shape.width * fit.scale;
    let mut b = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.,
    }));
    let segs = paint::segments(shape);
    let mut last = None;
    for (a, z) in segs {
        if last != Some(a) {
            b.move_to(fit.screen(a));
        }
        // A dot: a line too short to see, so the round caps draw it.
        let z2 = if a == z { (z.0 + 0.01, z.1) } else { z };
        b.line_to(fit.screen(z2));
        last = Some(z);
    }
    let alpha = if shape.tool == Tool::Marker { paint::MARKER_ALPHA } else { 1. };
    if let Ok(path) = b.build() {
        window.paint_path(path, color(hex(shape.color), alpha));
    }
}

impl Gallery {
    pub(crate) fn open_editor(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.opening = Some(path.clone());
        let task = cx.background_spawn({
            let p = path.clone();
            async move { image::open(&p).map(|i| i.into_rgba8()).map_err(|e| e.to_string()) }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.opening.as_ref() != Some(&path) {
                    return;
                }
                this.opening = None;
                match r {
                    Ok(i) => this.editor = Some(Editor::new(path, i)),
                    Err(e) => this.message = Some(format!("Could not open it: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn edit_pad(this: &mut Self, at: Point<Pixels>, bounds: Bounds<Pixels>, pad: Pad, window: &mut Window, cx: &mut Context<Self>) {
        let accent = this.look.accent;
        let Some(e) = &mut this.editor else { return };
        if e.saving || e.typing.is_some() {
            return;
        }
        let fit = Fit::new(bounds, e.view_rect());
        let p = fit.picture(at);
        let mut label = false;
        match (e.mode, e.tool) {
            (Mode::Markup, Tool::Pan) => match pad {
                Pad::Down => {
                    let v = e.view_rect();
                    e.pan = Some((at, (v.x + v.w / 2., v.y + v.h / 2.)));
                }
                Pad::Move => {
                    if let Some((from, c)) = e.pan {
                        e.center = Some((
                            c.0 - f32::from(at.x - from.x) / fit.scale,
                            c.1 - f32::from(at.y - from.y) / fit.scale,
                        ));
                    }
                }
                Pad::Up => e.pan = None,
            },
            (Mode::Markup, Tool::Text) => {
                if pad == Pad::Up && e.view_rect().contains(p) {
                    let size = TEXT_SIZES[e.size] / fit.scale;
                    // The tap is the middle of the label's first line.
                    e.typing = Some(((p.0, p.1 - size * paint::LINE / 2.), size));
                    label = true;
                }
            }
            _ => e.press(p, fit.scale, pad, accent),
        }
        if label {
            this.start_text(window, cx);
        }
        cx.notify();
    }

    fn start_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| denial_look_gpui::input::TextInput::new("Your text", &self.look, 1, cx));
        cx.subscribe_in(&input, window, |this, _, _: &denial_look_gpui::input::Submitted, window, cx| {
            this.add_text(window, cx)
        })
        .detach();
        // The label shows as it is typed.
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        window.focus(&gpui::Focusable::focus_handle(input.read(cx), cx), cx);
        self.text_input = Some(input);
    }

    pub(crate) fn cancel_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.text_input = None;
        if let Some(e) = &mut self.editor {
            e.typing = None;
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn add_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text_input.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        let accent = self.look.accent;
        if let Some(e) = &mut self.editor
            && let Some((at, size)) = e.typing
            && !text.is_empty()
        {
            let shape = Shape { tool: Tool::Text, color: e.ink(accent), width: size, points: vec![at], text };
            e.change(|e| e.edit.shapes.push(shape));
        }
        self.cancel_text(window, cx);
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &mut self.editor else { return };
        if e.saving {
            return;
        }
        e.saving = true;
        let (base, edit, target) = (e.base.clone(), e.edit.clone(), paint::copy_path(&e.path));
        let family = self.font.family.to_string();
        let task = cx.background_spawn(async move {
            let out = paint::render(&base, &edit, &family);
            paint::save(&out, &target).map(|()| target)
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(saved) => {
                        this.editor = None;
                        this.view_path(&saved, cx);
                        this.message = Some(format!("Saved as {}", saved.file_name().unwrap_or_default().to_string_lossy()));
                    }
                    Err(err) => {
                        if let Some(e) = &mut this.editor {
                            e.saving = false;
                        }
                        this.message = Some(format!("Could not save: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn tool_row(&self) -> gpui::Div {
        div().h(px(44.)).w_full().flex().items_center().gap(px(8.)).px(px(4.))
    }

    pub(crate) fn editor_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(e) = &self.editor else {
            return div()
                .size_full()
                .bg(gpui::black())
                .flex()
                .items_center()
                .justify_center()
                .text_color(solid(self.look.palette.secondary))
                .child(say("Opening…"))
                .into_any_element();
        };
        let accent = self.look.accent;
        let (mode, view_rect) = (e.mode, e.view_rect());
        let (render, base, edit) = (e.render.clone(), e.base.clone(), e.edit.clone());
        // The stroke under the finger, or the label being typed.
        let typed = self.text_input.as_ref().map(|i| i.read(cx).text().to_string());
        let drawing = match (e.typing, typed) {
            (Some((at, size)), Some(text)) => Some(Shape {
                tool: Tool::Text,
                color: e.ink(accent),
                width: size,
                points: vec![at],
                text: if text.is_empty() { "|".into() } else { text },
            }),
            _ => e.drawing.clone(),
        };
        let font = self.font.clone().bold();
        let full = Rect::full(base.width(), base.height());
        let draw = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::App| {
            let fit = Fit::new(bounds, view_rect);
            let shown = fit.rect(view_rect);
            let _ = window.paint_image(shown, fit.rect(full), Corners::default(), render, 0, false);
            let mask = ContentMask { bounds: shown };
            window.with_content_mask(Some(mask), |window| {
                for s in edit.shapes.iter().chain(drawing.iter()) {
                    paint_shape(window, cx, &fit, &base, s, &font);
                }
            });
            if mode == Mode::Crop {
                let c = fit.rect(edit.crop);
                let dim = color(0x000000, 0.6);
                let (l, t, r, b) = (c.left(), c.top(), c.right(), c.bottom());
                let (sl, st, sr, sb) = (shown.left(), shown.top(), shown.right(), shown.bottom());
                for q in [
                    Bounds::from_corners(point(sl, st), point(sr, t)),
                    Bounds::from_corners(point(sl, b), point(sr, sb)),
                    Bounds::from_corners(point(sl, t), point(l, b)),
                    Bounds::from_corners(point(r, t), point(sr, b)),
                ] {
                    window.paint_quad(fill(q, dim));
                }
                let line = color(0xFFFFFF, 0.35);
                for k in 1..3 {
                    let x = l + (r - l) * (k as f32 / 3.);
                    let y = t + (b - t) * (k as f32 / 3.);
                    window.paint_quad(fill(Bounds::from_corners(point(x, t), point(x + px(1.), b)), line));
                    window.paint_quad(fill(Bounds::from_corners(point(l, y), point(r, y + px(1.))), line));
                }
                let edge = solid(0xFFFFFF);
                let w2 = px(1.5);
                for q in [
                    Bounds::from_corners(point(l, t), point(r, t + w2)),
                    Bounds::from_corners(point(l, b - w2), point(r, b)),
                    Bounds::from_corners(point(l, t), point(l + w2, b)),
                    Bounds::from_corners(point(r - w2, t), point(r, b)),
                ] {
                    window.paint_quad(fill(q, edge));
                }
                // The corners, thick and in the accent.
                let (k, th) = (px(22.), px(5.));
                let a = solid(accent);
                for (x, y, sx, sy) in [(l, t, 1., 1.), (r, t, -1., 1.), (r, b, -1., -1.), (l, b, 1., -1.)] {
                    let hx = Bounds::from_corners(point(x, y), point(x + k * sx, y + th * sy));
                    let vx = Bounds::from_corners(point(x, y), point(x + th * sx, y + k * sy));
                    for q in [hx, vx] {
                        let q = Bounds::from_corners(
                            point(q.left().min(q.right()), q.top().min(q.bottom())),
                            point(q.left().max(q.right()), q.top().max(q.bottom())),
                        );
                        window.paint_quad(fill(q, a));
                    }
                }
            }
        };
        let view = cx.weak_entity();
        let top = self.top_bar().child(
            glass_group(&self.look)
                .size_full()
                .flex()
                .items_center()
                .justify_between()
                .px(px(8.))
                .child(self.chip("cancel", "Cancel", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.editor = None;
                    cx.notify();
                })))
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            self.chip("undo", "Undo", false)
                                .when(e.history.is_empty(), |d| d.opacity(0.4))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    if let Some(e) = &mut this.editor {
                                        e.undo();
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            self.chip("redo", "Redo", false)
                                .when(e.undone.is_empty(), |d| d.opacity(0.4))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    if let Some(e) = &mut this.editor {
                                        e.redo();
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    self.chip("save", if e.saving { "Saving…" } else { "Save" }, true)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_edit(cx))),
                ),
        );
        // While a label is typed its field takes the top bar: the keyboard covers the bottom of the window.
        let top = match &self.text_input {
            Some(input) => self.top_bar().child(
                glass_group(&self.look)
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .h(px(40.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .bg(denial_look_gpui::control_fill(&self.look))
                            .child(input.clone()),
                    )
                    .child(self.chip("text-cancel", "Cancel", false).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.cancel_text(window, cx))))
                    .child(self.chip("text-add", "Add", true).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_text(window, cx)))),
            ),
            None => top,
        };
        let tools = match e.mode {
            Mode::Crop => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    self.tool_row().id("ratios").overflow_x_scroll().children(RATIOS.iter().enumerate().map(|(i, (name, _))| {
                        self.chip(("ratio", i), name, e.ratio == i).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(e) = &mut this.editor {
                                e.pick_ratio(i);
                            }
                            cx.notify();
                        }))
                    })),
                )
                .child(
                    self.tool_row()
                        .child(self.chip("turn", "Turn", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(e) = &mut this.editor {
                                let h = e.base.height();
                                e.ratio = 0;
                                e.change(|e| e.edit = e.edit.turned(h));
                            }
                            cx.notify();
                        })))
                        .child(self.chip("reset", "Reset", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(e) = &mut this.editor {
                                let (w, h) = e.original.dimensions();
                                e.ratio = 0;
                                e.change(|e| e.edit = Edit::new(w, h));
                            }
                            cx.notify();
                        }))),
                ),
            Mode::Markup => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(self.tool_row().id("tools").overflow_x_scroll().children(TOOLS.iter().map(|(tool, name)| {
                    let tool = *tool;
                    self.chip(*name, name, e.tool == tool).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(e) = &mut this.editor {
                            e.tool = tool;
                        }
                        cx.notify();
                    }))
                })))
                .child(
                    self.tool_row()
                        .children(std::iter::once(accent).chain(COLORS).enumerate().map(|(i, c)| {
                            let on = e.color == i;
                            div()
                                .id(("color", i))
                                .size(px(32.))
                                .flex_none()
                                .rounded_full()
                                .bg(solid(c))
                                .border(px(if on { 3. } else { 1. }))
                                .border_color(if on { solid(self.look.palette.foreground) } else { color(0x808080, 0.6) })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(e) = &mut this.editor {
                                        e.color = i;
                                    }
                                    cx.notify();
                                }))
                        }))
                        .child(div().flex_1())
                        .child(self.chip("zoom", ["1×", "2×", "4×"][e.zoom], e.zoom > 0).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(e) = &mut this.editor {
                                e.zoom = (e.zoom + 1) % ZOOMS.len();
                                if e.zoom == 0 {
                                    e.center = None;
                                }
                            }
                            cx.notify();
                        })))
                        .child(self.chip("size", SIZES[e.size].1, false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(e) = &mut this.editor {
                                e.size = (e.size + 1) % SIZES.len();
                            }
                            cx.notify();
                        }))),
                ),
        };
        let below = GESTURE_INSET + GROUP_HEIGHT + INSET;
        div()
            .size_full()
            .relative()
            .bg(gpui::black())
            .child(
                div()
                    .absolute()
                    .left(px(INSET))
                    .right(px(INSET))
                    .top(px(INSET + GROUP_HEIGHT + INSET))
                    .bottom(px(below + TOOLS_HEIGHT + INSET))
                    .child(surface(view, Rc::new(Self::edit_pad), draw)),
            )
            .child(top)
            .child(div().absolute().left(px(INSET)).right(px(INSET)).bottom(px(below)).h(px(TOOLS_HEIGHT)).child(tools))
            .child(self.tabs(
                "mode",
                vec![(Mode::Crop, "Crop"), (Mode::Markup, "Markup")],
                e.mode,
                cx,
                |this, mode, cx| {
                    if let Some(e) = &mut this.editor {
                        e.mode = mode;
                    }
                    cx.notify();
                },
            ))
            .when(e.saving, |d| d.child(div().absolute().inset_0().bg(color(0x000000, 0.3))))
            .into_any_element()
    }
}
