//! The big cover (Now Playing panel, full-screen view) as a small 3-D
//! scene, drawn by one wgpu pipeline through iced's custom primitives (see
//! `cover3d.wgsl`). iced itself can only move and scale what it draws, so
//! the covers are textures on cards seen through a perspective camera:
//! square on, or tilted to the side over a glossy reflection like an old
//! iPod's, and changing to the next song with a fade, a carousel, a swipe
//! or a turning cube (backwards for Previous). The geometry is in `scene`.
//!
//! The pictures come from the cover cache's RGBA handles. Each is uploaded
//! once, with mipmaps so a moving cover stays clean; a handful are kept
//! (the song playing, the ones beside it in the queue), shared by every
//! window. Frames are asked for only while a change or a tilt is under way:
//! a settled cover costs nothing.
use iced::advanced::graphics::Viewport;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::wgpu;
use iced::widget::image;
use iced::widget::shader::{self, Primitive};
use iced::{Element, Event, Length, Point, Rectangle, Size};
use crate::prefs::{CoverChange, CoverStyle};
use crate::ui::spring::Spring;
use spotidwid_core::queue::Item;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub mod scene;

use scene::{Pose, FOCUS, STRIP};

/// A song's cover: which song, and its picture's address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub uri: String,
    pub image: Option<String>,
}

impl Art {
    pub fn of(item: &Item) -> Self {
        Art { uri: item.uri.clone(), image: item.image.clone() }
    }
}

/// The songs around the one playing, as the queue has them.
#[derive(Debug, Clone, Default)]
pub struct Around {
    /// Played before it, the latest first.
    pub before: Vec<Art>,
    /// Coming after it, the next first.
    pub after: Vec<Art>,
    /// The next song of the playlist or album it plays from (songs added
    /// to the queue play before it).
    pub resumes: Option<Art>,
    /// The queue is about the song playing: the queue and the player report
    /// separately, so for a moment it can be about the one before.
    pub consistent: bool,
}

/// A change waiting longer than this for its first frame (the window was
/// hidden when the song changed) is skipped.
const LATE: Duration = Duration::from_millis(1200);
/// Room around the box for the shadow and covers moving past its sides,
/// in cover widths.
const MARGIN: f32 = 0.3;
/// How far to the sides of its box the scene may draw (its shadow, which is
/// gone by there), in cover widths.
const SIDE_ROOM: f32 = 0.1;
/// The Tilted cover's reflection strength in Glass and in Clean.
const REFLECT_GLASS: f32 = 0.34;
const REFLECT_CLEAN: f32 = 0.26;
const GLOSS: f32 = 0.07;

#[derive(Debug, Clone)]
struct Change {
    /// [before, old, new, after] going forward, [before, new, old, after] back.
    strip: [Option<Art>; STRIP],
    back: bool,
    kind: CoverChange,
    born: Instant,
    start: Option<Instant>,
    /// 0..1 of its duration.
    t: f32,
}

/// What the cover remembers between frames.
struct State {
    /// Unique among covers on screen: names its GPU buffers.
    key: u64,
    shown: Option<Art>,
    /// The songs around the one shown, newest first and next first, as the
    /// queue last had them while it agreed with the player: a new song is
    /// read as Next or Previous from them.
    before: Vec<Art>,
    after: Vec<Art>,
    change: Option<Change>,
    /// 0 flat, 1 tilted.
    tilt: Spring,
    last: Option<Instant>,
}

impl State {
    fn new(shown: Option<Art>, tilted: bool) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let t = if tilted { 1.0 } else { 0.0 };
        State { key: NEXT.fetch_add(1, Ordering::Relaxed), shown, before: Vec::new(), after: Vec::new(), change: None, tilt: Spring::with(t, 200.0, 24.0), last: None }
    }

    /// Every rebuild: when the song is a new one, starts the change to it.
    fn observe(&mut self, current: Option<&Art>, around: &Around, kind: CoverChange, animate: bool, now: Instant) {
        let Around { before, after, consistent, .. } = around;
        let consistent = *consistent;
        let new_song = current.map(|a| &a.uri) != self.shown.as_ref().map(|a| &a.uri);
        if new_song {
            self.change = match (self.shown.take(), current) {
                (Some(old), Some(new)) if animate => {
                    let is = |list: &[Art], i: usize, song: &Art| list.get(i).is_some_and(|a| a.uri == song.uri);
                    // Back when the new song was the one before, or when the
                    // old one now comes next, in the queue or in its
                    // playlist (Previous within a playlist leaves no history).
                    let returns = is(after, 0, &old) || around.resumes.as_ref().is_some_and(|r| r.uri == old.uri);
                    let back = (is(&self.before, 0, new) && !is(&self.after, 0, new)) || (consistent && returns && !is(before, 0, &old));
                    // The neighbours: from the new queue when it agrees with
                    // the player, else from the one before the change (which
                    // has what came after the old song).
                    let strip = match (back, consistent) {
                        (true, true) => [before.first().cloned(), Some(new.clone()), Some(old), self.after.first().cloned()],
                        (true, false) => [self.before.get(1).cloned(), Some(new.clone()), Some(old), self.after.first().cloned()],
                        (false, true) => [before.get(1).cloned(), Some(old), Some(new.clone()), after.first().cloned()],
                        (false, false) => [self.before.first().cloned(), Some(old), Some(new.clone()), self.after.get(1).cloned()],
                    };
                    Some(Change { strip, back, kind, born: now, start: None, t: 0.0 })
                }
                _ => None,
            };
        }
        self.shown = current.cloned();
        if !animate {
            self.change = None;
        }
        // The queue and the player report separately: only a queue that
        // agrees with the player says what is before and after this song.
        if consistent {
            self.before.clone_from(before);
            self.after.clone_from(after);
        }
    }

    /// One frame. True while something still moves.
    fn step(&mut self, now: Instant) -> bool {
        let mut moving = false;
        if let Some(c) = &mut self.change {
            if c.start.is_none() && now.saturating_duration_since(c.born) > LATE {
                self.change = None;
            } else {
                let start = *c.start.get_or_insert(now);
                c.t = now.saturating_duration_since(start).as_secs_f32() / scene::duration(c.kind);
                if c.t >= 1.0 {
                    self.change = None;
                } else {
                    moving = true;
                }
            }
        }
        if !self.tilt.settled() {
            let dt = self.last.map(|l| now.saturating_duration_since(l).as_secs_f32()).unwrap_or(1.0 / 60.0).min(0.05);
            self.tilt.step(dt);
            moving |= !self.tilt.settled();
        }
        self.last = moving.then_some(now);
        moving
    }

    /// The covers to draw now, with the strip slot each shows.
    fn poses(&self) -> Vec<Pose> {
        let tilt = self.tilt.value.max(0.0);
        match &self.change {
            Some(c) => scene::poses(c.kind, c.back, c.t, tilt),
            None => scene::rest(tilt),
        }
    }

    fn strip(&self) -> [Option<&Art>; STRIP] {
        match &self.change {
            Some(c) => [c.strip[0].as_ref(), c.strip[1].as_ref(), c.strip[2].as_ref(), c.strip[3].as_ref()],
            None => {
                let mut s = [None; STRIP];
                s[FOCUS] = self.shown.as_ref();
                s
            }
        }
    }
}

/// Finds a cover's picture by its address (none: not loaded yet).
type Picture<'a> = Box<dyn Fn(&str) -> Option<image::Handle> + 'a>;

/// The big cover. `width` × `height` is its box; the cover fills it when
/// flat and stands inside it, over its reflection, when tilted.
pub struct Cover<'a, Message> {
    width: f32,
    height: f32,
    radius: f32,
    style: CoverStyle,
    change: CoverChange,
    motion: bool,
    quiet: bool,
    current: Option<Art>,
    around: Around,
    picture: Picture<'a>,
    /// Shown while the song's picture hasn't arrived.
    placeholder: Element<'a, Message>,
}

/// `picture` finds a cover's picture by its address (none: not loaded yet).
pub fn cover<'a, Message>(width: f32, height: f32, radius: f32, picture: impl Fn(&str) -> Option<image::Handle> + 'a, placeholder: impl Into<Element<'a, Message>>) -> Cover<'a, Message> {
    Cover {
        width,
        height,
        radius,
        style: CoverStyle::Flat,
        change: CoverChange::Fade,
        motion: true,
        quiet: false,
        current: None,
        around: Around::default(),
        picture: Box::new(picture),
        placeholder: placeholder.into(),
    }
}

impl<Message> Cover<'_, Message> {
    pub fn style(mut self, style: CoverStyle, change: CoverChange) -> Self {
        self.style = style;
        self.change = change;
        self
    }

    /// Animation allowed; off, songs swap at once and the tilt is still.
    pub fn motion(mut self, motion: bool) -> Self {
        self.motion = motion;
        self
    }

    /// The Clean look: no drop shadow when flat.
    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    /// The song playing and the songs around it.
    pub fn song(mut self, current: Option<Art>, around: Around) -> Self {
        self.current = current;
        self.around = around;
        self
    }

    fn picture_of(&self, art: &Art) -> Option<image::Handle> {
        art.image.as_deref().and_then(|u| (self.picture)(u))
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Cover<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.placeholder)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.placeholder));
        let state = tree.state.downcast_mut::<State>();
        state.observe(self.current.as_ref(), &self.around, self.change, self.motion, Instant::now());
        let tilt = if self.style == CoverStyle::Tilted { 1.0 } else { 0.0 };
        if self.motion {
            state.tilt.set(tilt);
        } else {
            state.tilt.snap(tilt);
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let mut state = State::new(self.current.clone(), self.style == CoverStyle::Tilted);
        if self.around.consistent {
            state.before = self.around.before.clone();
            state.after = self.around.after.clone();
        }
        tree::State::new(state)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, _limits: &layout::Limits) -> layout::Node {
        let side = self.width.min(self.height);
        let limits = layout::Limits::new(Size::ZERO, Size::new(side, side));
        let child = self.placeholder.as_widget_mut().layout(&mut tree.children[0], renderer, &limits);
        let child = child.move_to(Point::new((self.width - side) * 0.5, (self.height - side) * 0.5));
        layout::Node::with_children(Size::new(self.width, self.height), vec![child])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            if tree.state.downcast_mut::<State>().step(*now) {
                shell.request_redraw();
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::image::Renderer as _;
        use iced_wgpu::primitive::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let child = layout.children().next().unwrap();
        let current = state.shown.as_ref().and_then(|a| self.picture_of(a));
        let placeholder = |renderer: &mut iced::Renderer| {
            self.placeholder.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        };
        // Nothing to show yet: the music note on a well.
        if state.change.is_none() && current.is_none() {
            placeholder(renderer);
            return;
        }
        // The software renderer (no GPU) can't draw the scene: a flat cover.
        if crate::ui::theme::software() {
            match current {
                Some(h) => renderer.draw_image(iced::advanced::image::Image { border_radius: self.radius.into(), ..iced::advanced::image::Image::new(h) }, child.bounds(), *viewport),
                None => placeholder(renderer),
            }
            return;
        }

        let tilt = state.tilt.value.max(0.0);
        let fit = scene::fit(tilt.min(1.0), bounds.width, bounds.height);
        let margin = (MARGIN * fit.unit).ceil();
        let area = bounds.expand(margin);
        let strip = state.strip();
        let poses = state.poses();
        // Only the pictures drawn now are bound (the rest of the strip may never show).
        let mut pictures: [Option<image::Handle>; STRIP] = Default::default();
        let mut crops = [[1.0, 1.0, 0.0, 0.0]; STRIP];
        for p in &poses {
            if pictures[p.slot].is_some() {
                continue;
            }
            if let Some(h) = strip[p.slot].and_then(|a| self.picture_of(a)).filter(|h| matches!(h, image::Handle::Rgba { .. })) {
                crops[p.slot] = crop(&h);
                pictures[p.slot] = Some(h);
            }
        }
        let reflect = if self.quiet { REFLECT_CLEAN } else { REFLECT_GLASS } * tilt.min(1.0);
        let mut cards: Vec<(f32, usize, Card)> = poses
            .iter()
            .enumerate()
            .map(|(order, p)| {
                let (u, v) = scene::axes(p);
                let slot = if pictures[p.slot].is_some() { p.slot as f32 } else { -1.0 };
                let corners = scene::corners(p);
                let outline = corners.map(scene::project);
                let mirror = corners.map(|c| scene::project([c[0], 2.0 * scene::FLOOR - c[1], c[2]]));
                let card = Card {
                    center: [p.center[0], p.center[1], p.center[2], p.opacity.clamp(0.0, 1.0)],
                    u: [u[0], u[1], u[2], p.blur],
                    v: [v[0], v[1], v[2], slot],
                    uv: crops[p.slot],
                    look: [scene::brightness(p), reflect, GLOSS * tilt.min(1.0), if scene::facing(p) { 1.0 } else { 0.0 }],
                    outline_a: [outline[0][0], outline[0][1], outline[1][0], outline[1][1]],
                    outline_b: [outline[2][0], outline[2][1], outline[3][0], outline[3][1]],
                    mirror_a: [mirror[0][0], mirror[0][1], mirror[1][0], mirror[1][1]],
                    mirror_b: [mirror[2][0], mirror[2][1], mirror[3][0], mirror[3][1]],
                };
                (p.center[2], order, card)
            })
            .collect();
        // Back to front; covers level with each other keep the scene's order.
        cards.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let count = cards.len().min(MAX_CARDS);
        let mut list = [Card::default(); MAX_CARDS];
        for (slot, (_, _, card)) in list.iter_mut().zip(cards) {
            *slot = card;
        }

        // A shadow like the flat cover's box shadow, smaller and closer
        // when it stands on its reflection; none when flat in Clean.
        let k = tilt.min(1.0);
        let (strength, offset, soft) = if self.quiet { (0.22 * k, 0.02, 0.05) } else { (0.45 - 0.11 * k, 0.06 - 0.038 * k, 0.075 - 0.025 * k) };
        let well = crate::ui::theme::well();
        // Nothing spills past what holds the cover (the panel's edge), nor far
        // to the sides: room for the soft shadow, not for the next covers to
        // reach over the lyrics. The reflection below keeps its room.
        let side = (SIDE_ROOM * fit.unit).ceil();
        let band = Rectangle { x: bounds.x - side, width: bounds.width + side * 2.0, ..area };
        let across = |x: f32| (x - area.x - fit.origin[0] - margin) / fit.unit;
        let uniforms = Uniforms {
            area: [0.0; 4],
            stage: [(fit.origin[0] + margin) / area.width, (fit.origin[1] + margin) / area.height, fit.unit / area.width, fit.unit / area.height],
            camera: [scene::FOCAL, 1.0, count as f32, (self.radius / self.width.min(self.height)).clamp(0.0, 0.5)],
            floor: [scene::FLOOR, scene::REFLECTION, strength, soft],
            extra: [offset, across(band.x), across(band.x + band.width), SIDE_ROOM],
            well: [well.r * well.a, well.g * well.a, well.b * well.a, well.a],
            cards: list,
        };
        // The songs either side of this one are uploaded ahead, so a change never waits for them.
        let preload = state.after.first().into_iter().chain(state.before.first()).filter_map(|a| self.picture_of(a)).filter(|h| matches!(h, image::Handle::Rgba { .. })).collect();
        let Some(clip) = band.intersection(viewport) else { return };
        renderer.draw_primitive(area, CoverPrimitive { key: state.key, uniforms, pictures, preload, area, clip });
    }
}

impl<'a, Message: 'a> From<Cover<'a, Message>> for Element<'a, Message> {
    fn from(cover: Cover<'a, Message>) -> Self {
        Element::new(cover)
    }
}

/// The uv scale and offset that make a picture fill a square card (a
/// centred square crop, as `ContentFit::Cover`).
fn crop(handle: &image::Handle) -> [f32; 4] {
    let image::Handle::Rgba { width, height, .. } = handle else { return [1.0, 1.0, 0.0, 0.0] };
    let (w, h) = (*width as f32, *height as f32);
    if w > h {
        [h / w, 1.0, (1.0 - h / w) * 0.5, 0.0]
    } else if h > w {
        [1.0, w / h, 0.0, (1.0 - w / h) * 0.5]
    } else {
        [1.0, 1.0, 0.0, 0.0]
    }
}

// --- GPU -----------------------------------------------------------------------------

const MAX_CARDS: usize = 6;
/// Pictures kept on the GPU: the strip of a change, and the songs either
/// side of the one playing. About 2 MB each at 640 px with mipmaps.
const MAX_TEXTURES: usize = 6;
/// How many frames a cover's buffers outlive its last draw (every window
/// draws through this pipeline).
const KEEP_FRAMES: u8 = 8;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Card {
    center: [f32; 4],
    u: [f32; 4],
    v: [f32; 4],
    uv: [f32; 4],
    look: [f32; 4],
    outline_a: [f32; 4],
    outline_b: [f32; 4],
    mirror_a: [f32; 4],
    mirror_b: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    area: [f32; 4],
    stage: [f32; 4],
    camera: [f32; 4],
    floor: [f32; 4],
    extra: [f32; 4],
    well: [f32; 4],
    cards: [Card; MAX_CARDS],
}

#[derive(Debug)]
pub struct CoverPrimitive {
    key: u64,
    uniforms: Uniforms,
    pictures: [Option<image::Handle>; STRIP],
    preload: Vec<image::Handle>,
    /// The box the scene is drawn in, and the part of it that may show, both
    /// in the widget's own coordinates.
    area: Rectangle,
    clip: Rectangle,
}

struct Texture {
    view: wgpu::TextureView,
    /// The frame it was last drawn or kept ready in.
    used: u64,
}

struct Slot {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// The textures bound (0: none).
    bound: [u64; STRIP],
    idle: u8,
    /// The part of the target it may draw on: x, y, width, height in pixels.
    scissor: [u32; 4],
}

pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    blank: wgpu::TextureView,
    format: wgpu::TextureFormat,
    textures: HashMap<u64, Texture>,
    slots: HashMap<u64, Slot>,
    frame: u64,
}

/// Where the scene may draw, in the target's pixels: `clip` (in the widget's
/// own coordinates, like `area`) put where the renderer put `area`
/// (`placed`: scrolled, moved by a swipe), and kept inside it and the target.
fn scissor(area: Rectangle, clip: Rectangle, placed: Rectangle, scale: f32, target: Size<u32>) -> [u32; 4] {
    let s = if area.width > 0.0 { placed.width / area.width } else { 1.0 };
    let clip = Rectangle { x: placed.x + (clip.x - area.x) * s, y: placed.y + (clip.y - area.y) * s, width: clip.width * s, height: clip.height * s };
    let Some(shown) = clip.intersection(&placed) else { return [0; 4] };
    let x0 = (shown.x * scale).floor().clamp(0.0, target.width as f32);
    let y0 = (shown.y * scale).floor().clamp(0.0, target.height as f32);
    let x1 = ((shown.x + shown.width) * scale).ceil().clamp(x0, target.width as f32);
    let y1 = ((shown.y + shown.height) * scale).ceil().clamp(y0, target.height as f32);
    [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32]
}

/// A picture's key in the texture cache: its handle's id.
fn texture_key(handle: &image::Handle) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    handle.id().hash(&mut h);
    h.finish() | 1
}

impl Pipeline {
    /// Uploads a picture unless it is already there; returns its key.
    fn texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, handle: &image::Handle) -> Option<u64> {
        let key = texture_key(handle);
        if let Some(t) = self.textures.get_mut(&key) {
            t.used = self.frame;
            return Some(key);
        }
        let _step = crate::slow::Step::new("a big cover");
        let view = upload(device, queue, self.format, handle)?;
        self.textures.insert(key, Texture { view, used: self.frame });
        Some(key)
    }

    /// Drops the least recently used pictures beyond the few kept.
    fn evict(&mut self) {
        while self.textures.len() > MAX_TEXTURES {
            let frame = self.frame;
            let Some(oldest) = self.textures.iter().filter(|(_, t)| t.used < frame).min_by_key(|(_, t)| t.used).map(|(k, _)| *k) else { break };
            self.textures.remove(&oldest);
        }
    }
}

/// Copies a picture to a new texture with its mipmaps (made on the CPU by
/// the image crate's fast box filter).
fn upload(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, handle: &image::Handle) -> Option<wgpu::TextureView> {
    let image::Handle::Rgba { width, height, pixels, .. } = handle else { return None };
    let (width, height) = (*width, *height);
    let len = (width as usize) * (height as usize) * 4;
    if width == 0 || height == 0 || pixels.len() < len {
        return None;
    }
    let levels = 32 - width.max(height).leading_zeros();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("spotidwid cover"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let write = |level: u32, w: u32, h: u32, data: &[u8]| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    };
    write(0, width, height, &pixels[..len]);
    if levels > 1 {
        let mut img = ::image::RgbaImage::from_raw(width, height, pixels[..len].to_vec())?;
        for level in 1..levels {
            img = ::image::imageops::thumbnail(&img, (img.width() / 2).max(1), (img.height() / 2).max(1));
            write(level, img.width(), img.height(), img.as_raw());
        }
    }
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

/// The program, and how what it needs is laid out.
#[derive(Clone)]
struct Program {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

/// The program, made as the app starts: a driver takes a while over it, and
/// the first big cover may only come when the full-screen view opens.
static EARLY: Mutex<Option<Arc<OnceLock<Program>>>> = Mutex::new(None);

/// Starts on the program for big covers, on the side.
pub fn get_ready(device: &wgpu::Device, format: wgpu::TextureFormat) {
    let place = Arc::new(OnceLock::new());
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some(place.clone());
    let device = device.clone();
    super::programs::aside(move || {
        place.get_or_init(|| Program::new(&device, format));
    });
}

impl Program {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spotidwid cover"),
            source: wgpu::ShaderSource::Wgsl(include_str!("cover3d.wgsl").into()),
        });
        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spotidwid cover bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                texture_entry(2),
                texture_entry(3),
                texture_entry(4),
                texture_entry(5),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("spotidwid cover layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("spotidwid cover pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self { pipeline, layout, format }
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let _step = crate::slow::Step::new("the program for covers");
        let early = EARLY.lock().unwrap_or_else(|e| e.into_inner()).take();
        // Still being made, it's waited for: that is sooner than starting over.
        let early = early.map(|place| place.get_or_init(|| Program::new(device, format)).clone()).filter(|program| program.format == format);
        let Program { pipeline, layout, .. } = early.unwrap_or_else(|| Program::new(device, format));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spotidwid cover sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        // Pictures are stored the way the window shows colours (iced
        // blends in sRGB unless it was built for linear light).
        let texture_format = if format.is_srgb() { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
        let blank = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spotidwid cover blank"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &blank, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &[0, 0, 0, 0],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let blank = blank.create_view(&wgpu::TextureViewDescriptor::default());
        Self { pipeline, layout, sampler, blank, format: texture_format, textures: HashMap::new(), slots: HashMap::new(), frame: 0 }
    }

    fn trim(&mut self) {
        self.frame += 1;
        self.slots.retain(|_, slot| {
            slot.idle = slot.idle.saturating_add(1);
            slot.idle <= KEEP_FRAMES
        });
    }
}

impl Primitive for CoverPrimitive {
    type Pipeline = Pipeline;

    fn prepare(&self, pipeline: &mut Pipeline, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        let mut keys = [0u64; STRIP];
        for (key, picture) in keys.iter_mut().zip(&self.pictures) {
            if let Some(h) = picture {
                *key = pipeline.texture(device, queue, h).unwrap_or(0);
            }
        }
        for h in &self.preload {
            pipeline.texture(device, queue, h);
        }
        pipeline.evict();

        let mut uniforms = self.uniforms;
        uniforms.area = [bounds.x, bounds.y, bounds.width, bounds.height];
        uniforms.camera[1] = viewport.scale_factor();
        let views: [&wgpu::TextureView; STRIP] = std::array::from_fn(|i| pipeline.textures.get(&keys[i]).map_or(&pipeline.blank, |t| &t.view));
        let (layout, sampler) = (&pipeline.layout, &pipeline.sampler);
        let bind = |buffer: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spotidwid cover bind group"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(views[0]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(views[1]) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(views[2]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(views[3]) },
                ],
            })
        };
        let slot = pipeline.slots.entry(self.key).or_insert_with(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("spotidwid cover uniforms"),
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = bind(&buffer);
            Slot { buffer, bind_group, bound: keys, idle: 0, scissor: [0; 4] }
        });
        if slot.bound != keys {
            slot.bind_group = bind(&slot.buffer);
            slot.bound = keys;
        }
        slot.idle = 0;
        slot.scissor = scissor(self.area, self.clip, *bounds, viewport.scale_factor(), viewport.physical_size());
        queue.write_buffer(&slot.buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(slot) = pipeline.slots.get(&self.key) else { return true };
        let [x, y, width, height] = slot.scissor;
        if width == 0 || height == 0 {
            return true;
        }
        // Clipped here rather than in a layer of its own, which would be drawn
        // over the song's name below it.
        render_pass.set_scissor_rect(x, y, width, height);
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &slot.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_is_cut_off_where_its_clip_ends_wherever_it_is_drawn() {
        let area = Rectangle { x: 10.0, y: 20.0, width: 100.0, height: 200.0 };
        let clip = Rectangle { x: 0.0, y: 20.0, width: 120.0, height: 100.0 };
        let target = Size::new(1000, 1000);
        // Drawn where it stands, at twice the size in pixels: the clip's top half.
        assert_eq!(scissor(area, clip, area, 2.0, target), [20, 40, 200, 200]);
        // Scrolled up 30 and moved 5 to the right by a swipe: the clip goes along, and the window cuts its top off.
        let placed = Rectangle { x: 15.0, y: -10.0, ..area };
        assert_eq!(scissor(area, clip, placed, 1.0, target), [15, 0, 100, 90]);
        // Off the target: nothing.
        let gone = Rectangle { y: -500.0, ..area };
        assert_eq!(scissor(area, clip, gone, 1.0, target)[3], 0);
    }

    fn art(n: u32) -> Art {
        Art { uri: format!("spotify:track:{n}"), image: Some(format!("https://i/{n}")) }
    }

    /// A state showing song 5, with 4 and 3 before it and 6 and 7 after.
    fn playing_five() -> State {
        let mut s = State::new(Some(art(5)), false);
        s.observe(Some(&art(5)), &around(&[art(4), art(3)], &[art(6), art(7)], true), CoverChange::Carousel, true, Instant::now());
        s
    }

    fn around(before: &[Art], after: &[Art], consistent: bool) -> Around {
        Around { before: before.to_vec(), after: after.to_vec(), resumes: None, consistent }
    }

    fn strip_uris(s: &State) -> Vec<Option<String>> {
        s.change.as_ref().unwrap().strip.iter().map(|a| a.as_ref().map(|a| a.uri.clone())).collect()
    }

    #[test]
    fn next_runs_forward_with_the_neighbours() {
        let mut s = playing_five();
        s.observe(Some(&art(6)), &around(&[art(5), art(4)], &[art(7), art(8)], true), CoverChange::Carousel, true, Instant::now());
        let c = s.change.as_ref().expect("a change");
        assert!(!c.back);
        let u = |n: u32| Some(art(n).uri);
        assert_eq!(strip_uris(&s), vec![u(4), u(5), u(6), u(7)]);
        // The neighbours now are the new song's.
        assert_eq!(s.after.first(), Some(&art(7)));
    }

    #[test]
    fn previous_runs_backward() {
        let mut s = playing_five();
        s.observe(Some(&art(4)), &around(&[art(3)], &[art(5), art(6)], true), CoverChange::Cube, true, Instant::now());
        let c = s.change.as_ref().expect("a change");
        assert!(c.back && c.kind == CoverChange::Cube);
        let u = |n: u32| Some(art(n).uri);
        assert_eq!(strip_uris(&s), vec![u(3), u(4), u(5), u(6)]);
    }

    #[test]
    fn previous_within_a_playlist_runs_backward_without_history() {
        // Started at song 5 of a playlist: nothing played before it.
        let mut s = State::new(Some(art(5)), false);
        s.observe(Some(&art(5)), &around(&[], &[art(6), art(7)], true), CoverChange::Carousel, true, Instant::now());
        // Previous goes to song 4, and 5 is next again.
        s.observe(Some(&art(4)), &around(&[], &[art(5), art(6)], true), CoverChange::Carousel, true, Instant::now());
        assert!(s.change.as_ref().unwrap().back);
        let u = |n: u32| Some(art(n).uri);
        assert_eq!(strip_uris(&s), vec![None, u(4), u(5), u(6)]);
        // Picking another song further down still runs forward.
        s.change = None;
        s.observe(Some(&art(9)), &around(&[art(4)], &[art(10)], true), CoverChange::Carousel, true, Instant::now());
        assert!(!s.change.as_ref().unwrap().back);
        // With songs added to the queue, the old one comes back after them.
        s.change = None;
        let queued = Around { resumes: Some(art(9)), ..around(&[art(4)], &[art(50), art(51)], true) };
        s.observe(Some(&art(8)), &queued, CoverChange::Carousel, true, Instant::now());
        assert!(s.change.as_ref().unwrap().back);
    }

    #[test]
    fn a_queue_ahead_of_the_player_is_not_trusted() {
        let mut s = playing_five();
        // The queue already says 4 plays (before: 3), but the player still shows 5.
        s.observe(Some(&art(5)), &around(&[art(3)], &[art(5)], false), CoverChange::Swipe, true, Instant::now());
        assert!(s.change.is_none());
        // Then the player catches up: still read as Previous.
        s.observe(Some(&art(4)), &around(&[art(3)], &[art(5)], true), CoverChange::Swipe, true, Instant::now());
        assert!(s.change.as_ref().unwrap().back);
    }

    #[test]
    fn no_change_without_motion_or_on_the_first_song() {
        let mut s = State::new(None, false);
        s.observe(Some(&art(1)), &around(&[], &[], true), CoverChange::Fade, true, Instant::now());
        assert!(s.change.is_none(), "the first song just appears");
        s.observe(Some(&art(2)), &around(&[], &[], true), CoverChange::Fade, false, Instant::now());
        assert!(s.change.is_none(), "motion off: an instant swap");
        assert_eq!(s.shown, Some(art(2)));
        // The same song again (a rebuild) changes nothing.
        s.observe(Some(&art(2)), &around(&[], &[], true), CoverChange::Fade, true, Instant::now());
        assert!(s.change.is_none());
    }

    #[test]
    fn frames_run_only_while_something_moves() {
        let mut s = playing_five();
        let t0 = Instant::now();
        assert!(!s.step(t0), "settled: no frames");
        s.observe(Some(&art(6)), &around(&[art(5)], &[art(7)], true), CoverChange::Fade, true, t0);
        assert!(s.step(t0));
        assert!(s.step(t0 + Duration::from_millis(300)));
        let t = s.change.as_ref().unwrap().t;
        assert!(t > 0.4 && t < 0.6, "{t}");
        assert!(!s.step(t0 + Duration::from_millis(700)), "done after its duration");
        assert!(s.change.is_none());
        // Tilting springs over, then stops too.
        s.tilt.set(1.0);
        let mut now = t0 + Duration::from_secs(1);
        let mut frames = 0;
        while s.step(now) {
            now += Duration::from_millis(16);
            frames += 1;
            assert!(frames < 200, "the tilt never settles");
        }
        assert!(frames > 10 && (s.tilt.value - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_change_that_waited_too_long_is_skipped() {
        let mut s = playing_five();
        let born = Instant::now();
        s.observe(Some(&art(6)), &around(&[art(5)], &[art(7)], true), CoverChange::Cube, true, born);
        assert!(!s.step(born + Duration::from_secs(5)));
        assert!(s.change.is_none());
    }

    #[test]
    fn pictures_are_cropped_square() {
        let wide = image::Handle::from_rgba(200, 100, vec![0u8; 200 * 100 * 4]);
        assert_eq!(crop(&wide), [0.5, 1.0, 0.25, 0.0]);
        let square = image::Handle::from_rgba(64, 64, vec![0u8; 64 * 64 * 4]);
        assert_eq!(crop(&square), [1.0, 1.0, 0.0, 0.0]);
        assert_ne!(texture_key(&wide), texture_key(&square));
        assert_eq!(texture_key(&square), texture_key(&square.clone()));
    }

    #[test]
    fn uniforms_match_the_shader_layout() {
        // vec4s only: 9 per card, 6 before the cards.
        assert_eq!(std::mem::size_of::<Card>(), 9 * 16);
        assert_eq!(std::mem::size_of::<Uniforms>(), (6 + 9 * MAX_CARDS) * 16);
    }
}
