//! The edit itself, in image pixels: turns, the crop and the markup, and how they are burnt into a picture when
//! it is saved. The editor paints the same shapes live with GPUI paths; this is the raster version for the file.

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Marker,
    Arrow,
    Box,
    Pixelate,
    /// A label: `points[0]` is its top left, `width` its font size.
    Text,
    /// Moves a zoomed picture; never stored.
    Pan,
}

/// A marker lets this much of its colour through.
pub const MARKER_ALPHA: f32 = 0.4;

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub tool: Tool,
    pub color: [u8; 3],
    pub width: f32,
    /// Pen and Marker: the path. Arrow, Box and Pixelate: start and end. Text: its top left.
    pub points: Vec<(f32, f32)>,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn full(w: u32, h: u32) -> Self {
        Self { x: 0., y: 0., w: w as f32, h: h as f32 }
    }

    /// From two corners in any order.
    pub fn span(a: (f32, f32), b: (f32, f32)) -> Self {
        Self { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
    }

    pub fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 <= self.x + self.w && p.1 >= self.y && p.1 <= self.y + self.h
    }

    /// Whole pixels inside `w`×`h`: x, y, width, height.
    pub fn pixels(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let x0 = self.x.round().clamp(0., w as f32) as u32;
        let y0 = self.y.round().clamp(0., h as f32) as u32;
        let x1 = (self.x + self.w).round().clamp(0., w as f32) as u32;
        let y1 = (self.y + self.h).round().clamp(0., h as f32) as u32;
        (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
    }
}

/// One state of the edit; the undo history keeps whole states.
#[derive(Clone, PartialEq, Debug)]
pub struct Edit {
    /// Quarter turns clockwise.
    pub turns: u8,
    /// In the turned picture.
    pub crop: Rect,
    /// In the turned picture, drawn in order.
    pub shapes: Vec<Shape>,
}

impl Edit {
    pub fn new(w: u32, h: u32) -> Self {
        Self { turns: 0, crop: Rect::full(w, h), shapes: vec![] }
    }

    /// The same edit a quarter turn further clockwise; `h` is the height before the turn.
    pub fn turned(&self, h: u32) -> Self {
        let t = |(x, y): (f32, f32)| (h as f32 - y, x);
        let c = self.crop;
        Self {
            turns: (self.turns + 1) % 4,
            crop: Rect::span(t((c.x, c.y)), t((c.x + c.w, c.y + c.h))),
            shapes: self
                .shapes
                .iter()
                .map(|s| Shape { points: s.points.iter().copied().map(t).collect(), ..s.clone() })
                .collect(),
        }
    }
}

pub fn turn(image: &RgbaImage, turns: u8) -> RgbaImage {
    match turns % 4 {
        1 => image::imageops::rotate90(image),
        2 => image::imageops::rotate180(image),
        3 => image::imageops::rotate270(image),
        _ => image.clone(),
    }
}

/// The side of a pixelation block for a picture this size.
pub fn block(w: u32, h: u32) -> u32 {
    (w.min(h) / 36).max(8)
}

/// The straight pieces a shape is drawn with (an arrow: its shaft and the two sides of its head).
pub fn segments(shape: &Shape) -> Vec<((f32, f32), (f32, f32))> {
    let p = &shape.points;
    match shape.tool {
        Tool::Pen | Tool::Marker => match p.len() {
            0 => vec![],
            1 => vec![(p[0], p[0])],
            _ => p.windows(2).map(|w| (w[0], w[1])).collect(),
        },
        Tool::Arrow => {
            let (a, b) = (p[0], *p.last().unwrap_or(&p[0]));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1. {
                return vec![(a, b)];
            }
            let head = (shape.width * 4.).max(len * 0.25).min(len * 0.6);
            let (ux, uy) = (dx / len, dy / len);
            let side = |s: f32| {
                let (c, n) = (0.5_f32.cos(), 0.5_f32.sin() * s); // about 29°
                (b.0 - head * (ux * c - uy * n), b.1 - head * (uy * c + ux * n))
            };
            vec![(a, b), (b, side(1.)), (b, side(-1.))]
        }
        Tool::Text | Tool::Pan => vec![],
        Tool::Box | Tool::Pixelate => {
            let r = Rect::span(p[0], *p.last().unwrap_or(&p[0]));
            let (x1, y1) = (r.x + r.w, r.y + r.h);
            vec![((r.x, r.y), (x1, r.y)), ((x1, r.y), (x1, y1)), ((x1, y1), (r.x, y1)), ((r.x, y1), (r.x, r.y))]
        }
    }
}

fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0. { 0. } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0., 1.) };
    let (cx, cy) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (cx * cx + cy * cy).sqrt()
}

/// Draws a stroked shape with round ends, antialiased; a shape covers each pixel once, so a marker does not
/// darken where its own path crosses.
fn stroke(image: &mut RgbaImage, shape: &Shape) {
    let segs = segments(shape);
    if segs.is_empty() {
        return;
    }
    let (w, h) = image.dimensions();
    let r = shape.width / 2.;
    let pad = r + 1.;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (a, b) in &segs {
        x0 = x0.min(a.0.min(b.0) - pad);
        y0 = y0.min(a.1.min(b.1) - pad);
        x1 = x1.max(a.0.max(b.0) + pad);
        y1 = y1.max(a.1.max(b.1) + pad);
    }
    let bx = x0.floor().clamp(0., w as f32) as u32;
    let by = y0.floor().clamp(0., h as f32) as u32;
    let bw = (x1.ceil().clamp(0., w as f32) as u32).saturating_sub(bx);
    let bh = (y1.ceil().clamp(0., h as f32) as u32).saturating_sub(by);
    if bw == 0 || bh == 0 {
        return;
    }
    let mut cover = vec![0f32; (bw * bh) as usize];
    for (a, b) in &segs {
        let sx0 = ((a.0.min(b.0) - pad).floor().max(bx as f32)) as u32;
        let sy0 = ((a.1.min(b.1) - pad).floor().max(by as f32)) as u32;
        let sx1 = ((a.0.max(b.0) + pad).ceil().min((bx + bw) as f32)) as u32;
        let sy1 = ((a.1.max(b.1) + pad).ceil().min((by + bh) as f32)) as u32;
        for y in sy0..sy1 {
            for x in sx0..sx1 {
                let c = (r + 0.5 - distance((x as f32 + 0.5, y as f32 + 0.5), *a, *b)).clamp(0., 1.);
                let i = ((y - by) * bw + (x - bx)) as usize;
                if c > cover[i] {
                    cover[i] = c;
                }
            }
        }
    }
    let alpha = if shape.tool == Tool::Marker { MARKER_ALPHA } else { 1. };
    for y in 0..bh {
        for x in 0..bw {
            let a = cover[(y * bw + x) as usize] * alpha;
            if a <= 0. {
                continue;
            }
            let px = image.get_pixel_mut(bx + x, by + y);
            for k in 0..3 {
                px.0[k] = (px.0[k] as f32 * (1. - a) + shape.color[k] as f32 * a).round() as u8;
            }
        }
    }
}

/// The average colour of each block of `area`, blocks counted from the area's corner: (x, y, w, h, colour).
pub fn blocks(image: &RgbaImage, area: Rect) -> Vec<(u32, u32, u32, u32, [u8; 3])> {
    let (w, h) = image.dimensions();
    let (ax, ay, aw, ah) = area.pixels(w, h);
    let side = block(w, h);
    let mut out = vec![];
    let mut y = ay;
    while y < ay + ah {
        let bh = side.min(ay + ah - y);
        let mut x = ax;
        while x < ax + aw {
            let bw = side.min(ax + aw - x);
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for yy in (y..y + bh).step_by(2) {
                for xx in (x..x + bw).step_by(2) {
                    let p = image.get_pixel(xx, yy).0;
                    for k in 0..3 {
                        sum[k] += p[k] as u64;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.push((x, y, bw, bh, [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]));
            x += bw;
        }
        y += bh;
    }
    out
}

fn pixelate(image: &mut RgbaImage, area: Rect) {
    for (x, y, bw, bh, c) in blocks(image, area) {
        for yy in y..y + bh {
            for xx in x..x + bw {
                image.put_pixel(xx, yy, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
}

/// Line height over font size, the same live and on save.
pub const LINE: f32 = 1.2;

/// Draws a label in bold `family` (the system's sans if it is not installed), antialiased.
fn text(image: &mut RgbaImage, shape: &Shape, family: &str, fonts: &mut Option<cosmic_text::FontSystem>) {
    use cosmic_text::{Attrs, Buffer, Color, Family, Metrics, Shaping, SwashCache, Weight};
    let fonts = fonts.get_or_insert_with(cosmic_text::FontSystem::new);
    let size = shape.width.max(4.);
    let mut buffer = Buffer::new(fonts, Metrics::new(size, size * LINE));
    buffer.set_size(None, None);
    let attrs = Attrs::new().family(Family::Name(family)).weight(Weight::BOLD);
    buffer.set_text(&shape.text, &attrs, Shaping::Advanced, None);
    let [r, g, b] = shape.color;
    let (ox, oy) = (shape.points[0].0.round() as i32, shape.points[0].1.round() as i32);
    let (w, h) = (image.width() as i32, image.height() as i32);
    let mut cache = SwashCache::new();
    buffer.draw(fonts, &mut cache, Color::rgb(r, g, b), |x, y, bw, bh, c| {
        let a = c.a() as f32 / 255.;
        if a <= 0. {
            return;
        }
        for yy in 0..bh as i32 {
            for xx in 0..bw as i32 {
                let (px, py) = (ox + x + xx, oy + y + yy);
                if px < 0 || py < 0 || px >= w || py >= h {
                    continue;
                }
                let p = image.get_pixel_mut(px as u32, py as u32);
                for (k, v) in [c.r(), c.g(), c.b()].into_iter().enumerate() {
                    p.0[k] = (p.0[k] as f32 * (1. - a) + v as f32 * a).round() as u8;
                }
            }
        }
    });
}

/// The finished picture: `base` (already turned) with the shapes in order, then cropped. Labels are set in
/// `family`.
pub fn render(base: &RgbaImage, edit: &Edit, family: &str) -> RgbaImage {
    let mut out = base.clone();
    let mut fonts = None;
    for shape in &edit.shapes {
        match shape.tool {
            Tool::Pixelate => pixelate(&mut out, Rect::span(shape.points[0], *shape.points.last().unwrap())),
            Tool::Text => text(&mut out, shape, family, &mut fonts),
            Tool::Pan => {}
            _ => stroke(&mut out, shape),
        }
    }
    let (w, h) = out.dimensions();
    let (x, y, cw, ch) = edit.crop.pixels(w, h);
    if (x, y, cw, ch) == (0, 0, w, h) || cw == 0 || ch == 0 {
        return out;
    }
    image::imageops::crop_imm(&out, x, y, cw, ch).to_image()
}

/// Where an edited copy of `path` goes: beside it, `<name>-edit.png`, then `-edit-2`, …
pub fn copy_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("picture");
    let stem = stem.split("-edit").next().unwrap_or(stem);
    let dir = path.parent().unwrap_or(Path::new("."));
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{stem}-edit.png") } else { format!("{stem}-edit-{n}.png") }))
        .find(|p| !p.exists())
        .unwrap()
}

/// Writes a PNG beside the target, then moves it into place, so a half-written file never shows in the gallery.
pub fn save(image: &RgbaImage, path: &Path) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let part = path.with_extension("png.part");
    let file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let encoder = PngEncoder::new_with_quality(std::io::BufWriter::new(file), CompressionType::Fast, FilterType::Adaptive);
    image.write_with_encoder(encoder).map_err(|e| e.to_string())?;
    std::fs::rename(&part, path).map_err(|e| e.to_string())
}

pub fn selftest() {
    // A quarter turn maps the top-left corner of a 10×20 picture to the top right of the 20×10 one.
    let e = Edit { turns: 0, crop: Rect { x: 0., y: 0., w: 4., h: 2. }, shapes: vec![] };
    let t = e.turned(20);
    assert_eq!(t.crop, Rect { x: 18., y: 0., w: 2., h: 4. });
    assert_eq!(e.turned(20).turned(10).turned(20).turned(10).crop, e.crop);
    // Pen and pixelate burn in, the crop cuts.
    let base = RgbaImage::from_pixel(40, 30, Rgba([255, 255, 255, 255]));
    let mut edit = Edit::new(40, 30);
    edit.shapes.push(Shape { tool: Tool::Pen, color: [255, 0, 0], width: 4., points: vec![(5., 5.), (35., 5.)], text: String::new() });
    edit.shapes.push(Shape { tool: Tool::Marker, color: [0, 0, 255], width: 6., points: vec![(5., 20.), (35., 20.), (5., 20.)], text: String::new() });
    let out = render(&base, &edit, "sans-serif");
    assert_eq!(out.get_pixel(20, 5).0, [255, 0, 0, 255]);
    assert_eq!(out.get_pixel(20, 15).0, [255, 255, 255, 255]);
    // The marker went over itself and is still 40 %.
    assert_eq!(out.get_pixel(20, 20).0[0], 153);
    edit.crop = Rect { x: 10., y: 0., w: 20., h: 10. };
    assert_eq!(render(&base, &edit, "sans-serif").dimensions(), (20, 10));
    // A label leaves ink.
    let label = Edit {
        turns: 0,
        crop: Rect::full(200, 60),
        shapes: vec![Shape { tool: Tool::Text, color: [0, 0, 0], width: 30., points: vec![(5., 5.)], text: "Hi there".into() }],
    };
    let white = RgbaImage::from_pixel(200, 60, Rgba([255, 255, 255, 255]));
    let inked = render(&white, &label, "Nimbus Sans").pixels().filter(|p| p.0[0] < 128).count();
    assert!(inked > 100, "text drew {inked} dark pixels");
    let mut px = RgbaImage::from_fn(32, 32, |x, _| if x % 2 == 0 { Rgba([0, 0, 0, 255]) } else { Rgba([200, 200, 200, 255]) });
    pixelate(&mut px, Rect::full(32, 32));
    assert_eq!(px.get_pixel(0, 0), px.get_pixel(1, 0));
    assert_eq!(segments(&Shape { tool: Tool::Arrow, color: [0; 3], width: 2., points: vec![(0., 0.), (100., 0.)], text: String::new() }).len(), 3);
    let dir = std::env::temp_dir().join(format!("tetris-gallery-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let shot = dir.join("Screenshot-1.png");
    save(&out, &shot).unwrap();
    assert_eq!(copy_path(&shot), dir.join("Screenshot-1-edit.png"));
    save(&out, &dir.join("Screenshot-1-edit.png")).unwrap();
    assert_eq!(copy_path(&dir.join("Screenshot-1-edit.png")), dir.join("Screenshot-1-edit-2.png"));
    assert_eq!(image::open(&shot).unwrap().into_rgba8(), out);
    std::fs::remove_dir_all(&dir).unwrap();
}
