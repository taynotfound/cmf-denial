//! Gallery (CMF): the pictures in ~/Pictures as albums (Screenshots, Camera, All), a grid of thumbnails (cached in
//! ~/.cache/tetris-gallery), a viewer (swipe for the next one, Edit, Delete to the trash) and an editor (edit.rs):
//! crop with ratios and turning, and markup with pen, marker, arrow, box and pixelate, with undo. An edit is saved as
//! a copy beside the original.
//!
//! `tetris-gallery` opens the Screenshots grid, `tetris-gallery FILE` the viewer, `tetris-gallery --edit FILE` the
//! editor (the screenshot preview's Edit button).

mod edit;
mod instance;
mod paint;
mod wallpaper;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

use denial_look::mobile::{GESTURE_INSET, GROUP_HEIGHT, content_bottom, content_top};
use denial_look::{INSET, Look};
use denial_look_gpui::{backing, control_fill, glass_group, say, solid};
use gpui::{
    App, Bounds, ClickEvent, Context, DispatchPhase, Div, FocusHandle, Focusable, Font, FontWeight, HitboxBehavior,
    KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, RenderImage,
    TitlebarOptions, TouchDragEvent, TouchPhase, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, actions, canvas, div, img, prelude::*, px, size,
};
use gpui_platform::application;
use image::{Frame, RgbaImage};

actions!(gallery, [Back]);

const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// Side of a cached thumbnail, px.
const THUMB: u32 = 360;
/// The viewer shows pictures at most this many px on the long side.
const SCREEN: u32 = 2400;
const TILE_GAP: f32 = 2.;
/// A swipe this far turns to the next picture, lp.
const TURN: f32 = 70.;

#[derive(Clone, Copy, PartialEq)]
enum Album {
    Screenshots,
    Camera,
    All,
}

impl Album {
    fn name(self) -> &'static str {
        match self {
            Album::Screenshots => "Screenshots",
            Album::Camera => "Camera",
            Album::All => "All",
        }
    }
}

fn pictures() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/home/tay".into())).join("Pictures")
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// An album's pictures, newest first. All: ~/Pictures and the folders directly in it.
fn scan(album: Album) -> Vec<PathBuf> {
    let root = pictures();
    let dirs = match album {
        Album::Screenshots => vec![root.join("Screenshots")],
        Album::Camera => vec![root.join("Camera")],
        Album::All => {
            let mut d = vec![root.clone()];
            if let Ok(rd) = std::fs::read_dir(&root) {
                d.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            }
            d
        }
    };
    let mut found: Vec<(SystemTime, PathBuf)> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|p| p.is_file() && is_picture(p))
        .filter_map(|p| Some((modified(&p)?, p)))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Which album shows `path` best.
fn album_of(path: &Path) -> Album {
    match path.parent() {
        Some(p) if p == pictures().join("Screenshots") => Album::Screenshots,
        Some(p) if p == pictures().join("Camera") => Album::Camera,
        _ => Album::All,
    }
}

/// GPUI takes BGRA.
fn to_render(rgba: &RgbaImage) -> Arc<RenderImage> {
    let (w, h) = rgba.dimensions();
    let mut bgra = Vec::with_capacity(w as usize * h as usize * 4);
    for p in rgba.pixels() {
        let [r, g, b, a] = p.0;
        bgra.extend_from_slice(&[b, g, r, a]);
    }
    Arc::new(RenderImage::new([Frame::new(RgbaImage::from_raw(w, h, bgra).expect("image size"))]))
}

fn thumb_cache(path: &Path) -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?;
    let key: String = path.to_string_lossy().chars().map(|c| if c == '/' { '_' } else { c }).collect();
    Some(cache.join("tetris-gallery").join(format!("{key}.jpg")))
}

/// The middle square, from the cache while it is as new as the picture.
fn thumbnail(path: &Path) -> Option<Arc<RenderImage>> {
    let cached = thumb_cache(path);
    if let Some(c) = &cached
        && modified(c) >= modified(path)
        && let Ok(i) = image::open(c)
    {
        return Some(to_render(&i.into_rgba8()));
    }
    let rgb = image::open(path).ok()?.into_rgb8();
    let (w, h) = rgb.dimensions();
    let side = w.min(h);
    let square = image::imageops::crop_imm(&rgb, (w - side) / 2, (h - side) / 2, side, side).to_image();
    let small = image::imageops::thumbnail(&square, THUMB, THUMB);
    if let Some(c) = cached {
        let _ = c.parent().map(std::fs::create_dir_all);
        if let Ok(f) = std::fs::File::create(&c) {
            let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 85).encode_image(&small);
        }
    }
    Some(to_render(&image::DynamicImage::ImageRgb8(small).into_rgba8()))
}

fn screen_image(path: &Path) -> Option<(Arc<RenderImage>, (u32, u32))> {
    let i = image::open(path).ok()?;
    let dims = (i.width(), i.height());
    let i = if i.width().max(i.height()) > SCREEN { i.thumbnail(SCREEN, SCREEN) } else { i };
    Some((to_render(&i.into_rgba8()), dims))
}

/// Moves `path` to the freedesktop trash (~/.local/share/Trash), so a deleted picture can still be got back.
fn trash(path: &Path) -> std::io::Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| std::io::Error::other("no HOME"))?);
    let bin = home.join(".local/share/Trash");
    std::fs::create_dir_all(bin.join("files"))?;
    std::fs::create_dir_all(bin.join("info"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("picture").to_string();
    let target = (1..)
        .map(|n| if n == 1 { name.clone() } else { format!("{n}-{name}") })
        .find(|n| !bin.join("files").join(n).exists() && !bin.join("info").join(format!("{n}.trashinfo")).exists())
        .unwrap();
    let encoded: String = path
        .to_string_lossy()
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let now = jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S").to_string();
    std::fs::write(
        bin.join("info").join(format!("{target}.trashinfo")),
        format!("[Trash Info]\nPath={encoded}\nDeletionDate={now}\n"),
    )?;
    std::fs::rename(path, bin.join("files").join(&target))?;
    if let Some(c) = thumb_cache(path) {
        let _ = std::fs::remove_file(c);
    }
    Ok(())
}

fn when(path: &Path) -> String {
    modified(path)
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%a %d %b %Y · %H:%M").to_string())
        .unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Pad {
    Down,
    Move,
    Up,
}

pub(crate) type OnPad = Rc<dyn Fn(&mut Gallery, Point<Pixels>, Bounds<Pixels>, Pad, &mut Window, &mut Context<Gallery>)>;

/// A surface filling its parent that follows one finger (or the mouse) from press to release and claims the touch;
/// `draw` paints it.
pub(crate) fn surface(
    view: WeakEntity<Gallery>,
    on: OnPad,
    draw: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            draw(bounds, window, cx);
            let (tv, th, ton) = (view.clone(), hitbox.clone(), on.clone());
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let started = event.phase == TouchPhase::Started;
                if started && !th.is_hovered(window) {
                    return;
                }
                let pad = match event.phase {
                    TouchPhase::Started => Pad::Down,
                    TouchPhase::Ended | TouchPhase::Cancelled => Pad::Up,
                    _ => Pad::Move,
                };
                let taken = tv.update(cx, |this, cx| {
                    if started {
                        this.pressed = true;
                    } else if !this.pressed {
                        return false;
                    }
                    if pad == Pad::Up {
                        this.pressed = false;
                    }
                    ton(this, event.position, bounds, pad, window, cx);
                    true
                });
                if started && taken.unwrap_or(false) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
            let (dv, don) = (view.clone(), on.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                    let _ = dv.update(cx, |this, cx| {
                        // A touch already started this press.
                        if !this.pressed {
                            this.pressed = true;
                            don(this, event.position, bounds, Pad::Down, window, cx);
                        }
                    });
                }
            });
            let (mv, mon) = (view.clone(), on.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                    let _ = mv.update(cx, |this, cx| {
                        if this.pressed {
                            mon(this, event.position, bounds, Pad::Move, window, cx);
                        }
                    });
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left {
                    let _ = view.update(cx, |this, cx| {
                        if this.pressed {
                            this.pressed = false;
                            on(this, event.position, bounds, Pad::Up, window, cx);
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

pub(crate) struct Gallery {
    pub(crate) look: Look,
    pub(crate) font: Font,
    pub(crate) focus_handle: FocusHandle,
    /// The editor's label field, while one is typed.
    pub(crate) text_input: Option<gpui::Entity<denial_look_gpui::input::TextInput>>,
    album: Album,
    items: Vec<PathBuf>,
    thumbs: HashMap<PathBuf, Arc<RenderImage>>,
    asked: HashSet<PathBuf>,
    /// The viewer: which item.
    viewing: Option<usize>,
    /// Screen-size pictures for the viewer (the last few), with the file's own size.
    full: HashMap<PathBuf, (Arc<RenderImage>, (u32, u32))>,
    full_asked: HashSet<PathBuf>,
    bars: bool,
    confirm: bool,
    /// The viewer asks where the picture goes as wallpaper.
    wall: bool,
    /// Viewer swipe: where the finger went down, how far it has gone.
    swipe: Option<(f32, f32)>,
    pub(crate) pressed: bool,
    pub(crate) editor: Option<edit::Editor>,
    /// The picture the editor is loading.
    pub(crate) opening: Option<PathBuf>,
    pub(crate) message: Option<String>,
}

impl Focusable for Gallery {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Gallery {
    fn new(start: Start, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let mut g = Self {
            look,
            font,
            focus_handle: cx.focus_handle(),
            album: Album::Screenshots,
            items: vec![],
            thumbs: HashMap::new(),
            asked: HashSet::new(),
            viewing: None,
            full: HashMap::new(),
            full_asked: HashSet::new(),
            bars: true,
            confirm: false,
            wall: false,
            swipe: None,
            pressed: false,
            editor: None,
            opening: None,
            message: None,
            text_input: None,
        };
        g.start(start, cx);
        g
    }

    /// What a start asks for: the grid, a picture, or a picture in the editor.
    fn start(&mut self, start: Start, cx: &mut Context<Self>) {
        match start {
            Start::Grid => {
                if self.editor.is_none() && self.viewing.is_none() {
                    self.show(Album::Screenshots, cx)
                }
            }
            // An edit in progress is not thrown away: the window only comes to the front.
            Start::View(_) | Start::Edit(_) if self.editor.is_some() => {}
            Start::View(p) => self.view_path(&p, cx),
            Start::Edit(p) => {
                self.view_path(&p, cx);
                self.open_editor(p, cx);
            }
        }
    }

    fn show(&mut self, album: Album, cx: &mut Context<Self>) {
        self.album = album;
        self.items = scan(album);
        self.viewing = None;
        self.confirm = false;
        self.wall = false;
        for p in self.items.clone() {
            self.ask_thumb(p, cx);
        }
        cx.notify();
    }

    /// Opens the viewer at `path`, in the album it belongs to.
    pub(crate) fn view_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.show(album_of(path), cx);
        let i = match self.items.iter().position(|p| p == path) {
            Some(i) => i,
            None => {
                self.items.insert(0, path.to_path_buf());
                0
            }
        };
        self.view(i, cx);
    }

    fn view(&mut self, i: usize, cx: &mut Context<Self>) {
        self.viewing = Some(i);
        self.confirm = false;
        self.wall = false;
        self.bars = true;
        for j in [i, i + 1, i.wrapping_sub(1)] {
            if let Some(p) = self.items.get(j).cloned() {
                self.ask_full(p, cx);
            }
        }
        cx.notify();
    }

    fn ask_thumb(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.thumbs.contains_key(&path) || !self.asked.insert(path.clone()) {
            return;
        }
        let task = cx.background_spawn({
            let p = path.clone();
            async move { thumbnail(&p) }
        });
        cx.spawn(async move |this, cx| {
            let t = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = t {
                    this.thumbs.insert(path, t);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn ask_full(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.full.contains_key(&path) || !self.full_asked.insert(path.clone()) {
            return;
        }
        let task = cx.background_spawn({
            let p = path.clone();
            async move { screen_image(&p) }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                this.full_asked.remove(&path);
                if let Some(r) = r {
                    // Keep the shown one and its neighbours.
                    let keep: Vec<PathBuf> = this
                        .viewing
                        .map(|i| [i, i + 1, i.wrapping_sub(1)].iter().filter_map(|j| this.items.get(*j).cloned()).collect())
                        .unwrap_or_default();
                    this.full.retain(|p, _| keep.contains(p));
                    this.full.insert(path, r);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.text_input.is_some() {
            self.cancel_text(window, cx);
        } else if self.editor.is_some() || self.opening.is_some() {
            self.editor = None;
            self.opening = None;
        } else if std::mem::take(&mut self.wall) || std::mem::take(&mut self.confirm) {
        } else if self.viewing.is_some() {
            let album = self.album;
            self.show(album, cx);
        } else {
            window.remove_window();
        }
        cx.notify();
    }

    /// Sets the picture on screen as wallpaper, off the UI thread, and says how it went.
    fn set_wallpaper(&mut self, target: wallpaper::Target, cx: &mut Context<Self>) {
        self.wall = false;
        let Some(path) = self.viewing.and_then(|i| self.items.get(i).cloned()) else { return };
        let task = cx.background_spawn(async move { wallpaper::set(&path, target) });
        cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
                this.message = Some(match done {
                    Ok(()) => match target {
                        wallpaper::Target::Home => "Set as the home wallpaper".into(),
                        wallpaper::Target::Lock => "Set as the lock screen wallpaper".into(),
                        wallpaper::Target::Both => "Set on home and the lock screen".into(),
                    },
                    Err(e) => format!("Could not set the wallpaper: {e}"),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.viewing else { return };
        let Some(path) = self.items.get(i).cloned() else { return };
        match trash(&path) {
            Ok(()) => {
                self.items.remove(i);
                self.thumbs.remove(&path);
                self.asked.remove(&path);
                self.full.remove(&path);
                if self.items.is_empty() {
                    let album = self.album;
                    self.show(album, cx);
                } else {
                    self.view(i.min(self.items.len() - 1), cx);
                }
            }
            Err(e) => self.message = Some(format!("Could not delete: {e}")),
        }
        self.confirm = false;
        self.wall = false;
        cx.notify();
    }

    pub(crate) fn chip(&self, id: impl Into<gpui::ElementId>, text: &str, on: bool) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .px(px(14.))
            .h(px(40.))
            .min_w(px(40.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if on { solid(self.look.accent) } else { control_fill(&self.look) })
            .text_color(solid(if on { self.look.on_accent } else { self.look.palette.foreground }))
            .child(say(text.to_string()))
    }

    pub(crate) fn top_bar(&self) -> Div {
        div().absolute().top(px(INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT))
    }

    pub(crate) fn bottom_bar(&self) -> Div {
        div().absolute().bottom(px(GESTURE_INSET)).left(px(INSET)).right(px(INSET)).h(px(GROUP_HEIGHT))
    }

    pub(crate) fn tabs<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        tabs: Vec<(T, &'static str)>,
        current: T,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Self, T, &mut Context<Self>) + 'static,
    ) -> Div {
        let pick = Rc::new(pick);
        self.bottom_bar().child(glass_group(&self.look).size_full().flex().items_center().px(px(6.)).gap(px(4.)).children(
            tabs.into_iter().enumerate().map(|(i, (tab, name))| {
                let on = current == tab;
                let pick = pick.clone();
                div()
                    .id((id, i))
                    .flex_1()
                    .h(px(GROUP_HEIGHT - 12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .when(on, |d| d.bg(control_fill(&self.look)))
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(solid(if on { self.look.accent_text } else { self.look.palette.secondary }))
                    .child(say(name))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, tab, cx)))
            }),
        ))
    }

    fn grid(&self, window: &Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let width = f32::from(window.viewport_size().width) - 2. * INSET;
        let tile = ((width - 2. * TILE_GAP) / 3.).floor();
        let content = div()
            .id(("grid", self.album as usize))
            .size_full()
            .overflow_y_scroll()
            .px(px(INSET))
            .pt(px(content_top()))
            .pb(px(content_bottom(0.0, GROUP_HEIGHT + INSET, 0.0)))
            .child(if self.items.is_empty() {
                div()
                    .w_full()
                    .pt(px(80.))
                    .flex()
                    .justify_center()
                    .text_color(solid(self.look.palette.secondary))
                    .child(say("No pictures here yet"))
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(TILE_GAP))
                    .children(self.items.iter().enumerate().map(|(i, p)| {
                        div()
                            .id(("tile", i))
                            .size(px(tile))
                            .overflow_hidden()
                            .rounded(px(4.))
                            .bg(control_fill(&self.look))
                            .when_some(self.thumbs.get(p).cloned(), |d, t| {
                                d.child(img(t).size_full().object_fit(ObjectFit::Cover))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.view(i, cx)))
                    }))
                    .into_any_element()
            });
        let title = format!("{} · {}", self.album.name(), self.items.len());
        div()
            .size_full()
            .relative()
            .child(div().absolute().top(px(INSET)).left_0().right_0().bottom_0().child(content))
            .child(self.top_bar().child(
                glass_group(&self.look)
                    .size_full()
                    .flex()
                    .items_center()
                    .pl(px(17.))
                    .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(say(title))),
            ))
            .child(self.tabs(
                "album",
                vec![(Album::Screenshots, "Screenshots"), (Album::Camera, "Camera"), (Album::All, "All")],
                self.album,
                cx,
                |this, album, cx| this.show(album, cx),
            ))
            .into_any_element()
    }

    fn swipe_pad(this: &mut Self, at: Point<Pixels>, _: Bounds<Pixels>, pad: Pad, _: &mut Window, cx: &mut Context<Self>) {
        let x = f32::from(at.x);
        match pad {
            Pad::Down => this.swipe = Some((x, 0.)),
            Pad::Move => {
                if let Some(s) = &mut this.swipe {
                    s.1 = x - s.0;
                }
            }
            Pad::Up => {
                let dx = this.swipe.take().map_or(0., |s| s.1);
                let i = this.viewing.unwrap_or(0);
                if dx < -TURN && i + 1 < this.items.len() {
                    this.view(i + 1, cx);
                } else if dx > TURN && i > 0 {
                    this.view(i - 1, cx);
                } else if dx.abs() < 10. {
                    this.bars = !this.bars;
                }
            }
        }
        cx.notify();
    }

    fn viewer(&self, i: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let path = self.items.get(i).cloned().unwrap_or_default();
        let shown = self.full.get(&path).cloned();
        let dx = self.swipe.map_or(0., |s| s.1);
        let picture = match &shown {
            Some((r, _)) => img(r.clone()).size_full().object_fit(ObjectFit::Contain).into_any_element(),
            None => match self.thumbs.get(&path) {
                Some(t) => img(t.clone()).size_full().object_fit(ObjectFit::Contain).opacity(0.5).into_any_element(),
                None => div().into_any_element(),
            },
        };
        let dims = shown.map(|(_, (w, h))| format!("{w} × {h}")).unwrap_or_default();
        let view = cx.weak_entity();
        let mut root = div()
            .size_full()
            .relative()
            .bg(gpui::black())
            .child(div().absolute().top_0().bottom_0().left(px(dx)).w_full().child(picture))
            .child(surface(view, Rc::new(Self::swipe_pad), |_, _, _| {}));
        if self.bars {
            root = root
                .child(self.top_bar().child(
                    glass_group(&self.look)
                        .size_full()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .pl(px(8.))
                        .pr(px(17.))
                        .child(self.chip("back", "‹", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let album = this.album;
                            this.show(album, cx);
                        })))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(when(&path)))
                                .child(div().text_size(px(12.)).text_color(solid(self.look.palette.secondary)).child(dims)),
                        ),
                ))
                .child(self.bottom_bar().child(if self.wall {
                    let set = |id: &'static str, text: &'static str, target: wallpaper::Target, cx: &mut Context<Self>| {
                        self.chip(id, text, false).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_wallpaper(target, cx)))
                    };
                    glass_group(&self.look)
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_around()
                        .child(set("wall-home", "Home", wallpaper::Target::Home, cx))
                        .child(set("wall-lock", "Lock screen", wallpaper::Target::Lock, cx))
                        .child(set("wall-both", "Both", wallpaper::Target::Both, cx))
                        .child(self.chip("wall-no", "×", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.wall = false;
                            cx.notify();
                        })))
                } else if self.confirm {
                    glass_group(&self.look)
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pl(px(17.))
                        .pr(px(8.))
                        .child(div().text_size(px(15.)).child(say("Move to the trash?")))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(self.chip("no", "Cancel", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.confirm = false;
                                    cx.notify();
                                })))
                                .child(self.chip("yes", "Delete", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.delete(cx)))),
                        )
                } else {
                    glass_group(&self.look)
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_around()
                        .child(self.chip("edit", "Edit", true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(p) = this.viewing.and_then(|i| this.items.get(i).cloned()) {
                                this.open_editor(p, cx);
                            }
                        })))
                        .child(self.chip("wall", "Wallpaper", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.wall = true;
                            cx.notify();
                        })))
                        .child(self.chip("delete", "Delete", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.confirm = true;
                            cx.notify();
                        })))
                }));
        }
        root.into_any_element()
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.editor.is_some() || self.opening.is_some() {
            self.editor_view(cx)
        } else if let Some(i) = self.viewing {
            self.viewer(i, cx)
        } else {
            self.grid(window, cx)
        };
        div()
            .size_full()
            .relative()
            .key_context("Gallery")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground))
            .child(body)
            .when_some(self.message.clone(), |d, m| {
                d.child(
                    div()
                        .id("message")
                        .absolute()
                        .left(px(INSET))
                        .right(px(INSET))
                        .bottom(px(GESTURE_INSET + GROUP_HEIGHT + 2. * INSET))
                        .p(px(14.))
                        .rounded(px(18.))
                        .bg(solid(0x2a2a2a))
                        .child(m)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.message = None;
                            cx.notify();
                        })),
                )
            })
    }
}

enum Start {
    Grid,
    View(PathBuf),
    Edit(PathBuf),
}

/// What the arguments ask for. Files are made absolute: a later start may come from another directory.
fn parse(args: &[String]) -> Start {
    let abs = |f: &str| std::path::absolute(f).unwrap_or_else(|_| PathBuf::from(f));
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--edit", file] => Start::Edit(abs(file)),
        [file] if !file.starts_with("--") => Start::View(abs(file)),
        _ => Start::Grid,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--selftest"] {
        return selftest();
    }
    let abs: Vec<String> = match parse(&args) {
        Start::Grid => vec![],
        Start::View(p) => vec![p.to_string_lossy().into_owned()],
        Start::Edit(p) => vec!["--edit".into(), p.to_string_lossy().into_owned()],
    };
    let (opener, opens) = async_channel::unbounded();
    let Some(bus) = instance::claim(&abs, opener) else { return };
    let start = std::cell::Cell::new(Some(parse(&args)));
    application().with_assets(denial_look_gpui::Assets).run(move |cx: &mut App| {
        denial_look_gpui::zoom_app(denial_look::Surface::Window);
        cx.bind_keys([KeyBinding::new("back", Back, None), KeyBinding::new("escape", Back, None)]);
        denial_look_gpui::input::bind_keys(cx);
        let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
        let start = start.take().unwrap_or(Start::Grid);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Transparent,
                titlebar: Some(TitlebarOptions { title: Some("Gallery".into()), ..Default::default() }),
                app_id: Some(instance::NAME.into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Gallery::new(start, window, cx)),
        );
        cx.spawn(async move |cx| {
            // The bus name is held for as long as this connection lives.
            let _bus = bus;
            let Ok(window) = open.await else { return };
            let _ = window.update(cx, |view, window, cx| window.focus(&view.focus_handle(cx), cx));
            while let Ok((args, token)) = opens.recv().await {
                let shown = window.update(cx, |view, window, cx| {
                    view.start(parse(&args), cx);
                    if token.is_empty() {
                        window.activate_window();
                    } else {
                        window.activate_window_with_token(token);
                    }
                    window.focus(&view.focus_handle(cx), cx);
                });
                if shown.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

/// The raster edit, the album scan and the thumbnail, without a window.
fn selftest() {
    paint::selftest();
    assert!(is_picture(Path::new("/a/B.PNG")) && !is_picture(Path::new("/a/b.txt")));
    let dir = std::env::temp_dir().join(format!("tetris-gallery-thumb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("x.png");
    image::RgbaImage::from_pixel(50, 120, image::Rgba([10, 20, 30, 255])).save(&p).unwrap();
    // SAFETY: single-threaded here.
    unsafe { std::env::set_var("XDG_CACHE_HOME", &dir) };
    let t = thumbnail(&p).unwrap();
    assert!(thumb_cache(&p).unwrap().exists());
    drop(t);
    assert!(thumbnail(&p).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
    println!("gallery selftest ok");
}
