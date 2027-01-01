//! The window's backdrop and its floating surfaces, drawn with wgpu through
//! iced's custom primitives (see `glass.wgsl`).
//!
//! `Glass` wraps any element: it draws the backdrop or a surface in the
//! current layer and the content in a new layer above it (iced draws custom
//! primitives after quads within a layer, so the content needs its own).
//!
//! In the Glass and Acrylic looks a surface shows what really lies under it:
//! it ends iced's render pass, copies its part of the frame, blurs the copy
//! and draws itself from that. The window's texture has to allow copying,
//! which stock iced doesn't ask for (`vendor/iced_wgpu` does, where the system
//! supports it); elsewhere a surface is a plain piece of the backdrop.
use super::programs::Programs;
use super::viz;
use crate::live::{self, Values};
use crate::prefs::{Background, Look, VisualiserStyle};
use crate::ui::spring::Spring;
use crate::ui::theme;
use iced::advanced::graphics::Viewport;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use futures::FutureExt;
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::wgpu;
use iced::widget::shader::{self, Primitive};
use iced::{Element, Event, Length, Rectangle, Size, Vector};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// What is behind the glass. Copied into every glass element as the window is
/// built; what moves with the music comes from [`live`] as it is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub album: [f32; 3],
    /// How strongly the cover's colours show (0..1).
    pub hue: f32,
    pub base: [f32; 4],
    /// The window is light: the colours behind it are pale, and what is written dark.
    pub light: bool,
    /// How the backdrop moves.
    pub background: Background,
    /// 0 hides the visualiser behind the player bar.
    pub viz: f32,
    pub viz_style: VisualiserStyle,
    /// It is blurred, like light behind frosted glass (else sharp).
    pub viz_soft: Option<f32>,
    /// How strongly the visualiser and the pulse colour the background, 0..2.
    pub viz_light: f32,
    /// The visualiser runs from the bass on the left (else mirrored, bass in the middle).
    pub bass_left: bool,
    /// A picture of a moment in some song, rather than what plays.
    pub still: bool,
    /// Surfaces show what is under them, blurred (off: Low performance).
    pub blur: bool,
    /// The blur setting: 1 is the standard frost, 0 clear glass, 2 twice as soft.
    pub blur_scale: f32,
    /// The two other colours of the backdrop.
    pub palette: [[f32; 3]; 2],
    /// How hard the backdrop swells with the bass: 0 not at all, 1 gently, 2 wildly.
    pub pulse: f32,
    pub look: Look,
    /// Animation allowed (beads fade in with a spring rather than appearing).
    pub motion: bool,
    /// The size the backdrop is laid out for, in logical px (none: the
    /// window's). A window that grows and shrinks keeps its colours in place.
    pub canvas: Option<[f32; 2]>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            album: [0.98, 0.18, 0.28],
            hue: 0.35,
            base: [0.055, 0.055, 0.07, 1.0],
            light: false,
            background: Background::Flow,
            viz: 0.0,
            viz_style: VisualiserStyle::Liquid,
            viz_soft: Some(1.0),
            viz_light: 1.0,
            bass_left: false,
            still: false,
            blur: true,
            blur_scale: 1.0,
            palette: [[0.55, 0.2, 0.75], [0.95, 0.45, 0.3]],
            pulse: 0.0,
            look: Look::Glass,
            motion: true,
            canvas: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Mode {
    /// The window's background.
    Backdrop,
    /// A floating surface: `refraction` is how far its rim bends what is
    /// under it, `blur` how soft that is (both in px).
    Glass { radius: f32, tint: [f32; 3], tint_amount: f32, refraction: f32, blur: f32 },
    /// A small, quiet disc behind an icon button, or behind a chosen option.
    Bead { radius: f32, tint: [f32; 3], tint_amount: f32 },
    /// The backdrop of a whole window in small, visualiser and all.
    Picture { radius: f32 },
    /// What is behind the content goes soft, more and more from its edge
    /// inwards over `fade` px. Nothing where the frame can't be copied.
    Haze { fade: f32 },
    /// Over the content: only the light a pane of glass catches along its edge,
    /// as on the player bar. For panels, which have a fill of their own.
    Rim { radius: f32 },
    /// Over the content: its bright parts glow, and take on the colours near them.
    Shine { fade: f32 },
}

/// How far the haze and the shine blur, in px.
const HAZE: f32 = 16.0;
const SHINE: f32 = 13.0;

/// How wide the window in a picture is, in its own px.
const PICTURED: f32 = 640.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    viewport: [f32; 4],
    rect: [f32; 4],
    params: [f32; 4],
    album: [f32; 4],
    tint: [f32; 4],
    base: [f32; 4],
    extra: [f32; 4],
    palette_a: [f32; 4],
    palette_b: [f32; 4],
    style: [f32; 4],
    region: [f32; 4],
    capture: [f32; 4],
    centres: [[f32; 4]; 2],
    viz: viz::Block,
}

/// Where the gradient's four colour fields are at time `t`, in a square the
/// size of the canvas's longer side (`aspect` is the canvas over that side).
/// They circle the middle on slow orbits of different speeds.
fn centres(t: f32, aspect: [f32; 2]) -> [[f32; 4]; 2] {
    let at = |x: f32, y: f32, reach: f32| [aspect[0] * (0.5 + x * reach), aspect[1] * (0.5 + y * reach)];
    let c1 = at((t * 0.11).cos(), (t * 0.13).sin(), 0.34);
    let c2 = at((t * 0.09 + 2.1).cos(), (t * 0.12 + 2.1).sin(), 0.38);
    let c3 = at((t * 0.07 + 4.2).cos(), (t * 0.10 + 4.2).sin(), 0.32);
    let c4 = at((t * 0.05).sin(), (t * 0.06).cos(), 0.14);
    [[c1[0], c1[1], c2[0], c2[1]], [c3[0], c3[1], c4[0], c4[1]]]
}

/// How far the backdrop's colours swell with the bass, and how much brighter
/// they get, when it pulses this hard (0..2).
///
/// Up to 1 both only ever swell and ebb. Above that the shapes follow the kick
/// itself, while the light mostly stays with the slow swell: a window that
/// lights up with every beat flashes.
fn pulse(v: &Values, hard: f32) -> [f32; 2] {
    let more = (hard - 1.0).clamp(0.0, 1.0);
    let hard = hard.clamp(0.0, 1.0);
    let size = (v.bass + (v.thump - v.bass) * more * 0.85) * (1.0 + 1.5 * more);
    [hard * size, hard * (v.bass * (1.0 + 0.8 * more) + v.thump * 0.25 * more)]
}

/// How to blur by about `spread` px (the standard deviation, as in a Gaussian
/// blur): how many times the copy is halved, and how far each pass reaches.
/// Measured: `spread` is 0.96 · 2ⁿ · reach^0.72.
fn blur_passes(spread: f32) -> (usize, f32) {
    if spread < 0.5 {
        return (0, 0.0);
    }
    // Seven are enough for 200 px: the widest blur on a screen at 200 %.
    let halvings = (spread / 1.55).log2().ceil().clamp(1.0, 7.0);
    let reach = (spread / (0.96 * halvings.exp2())).powf(1.0 / 0.72).clamp(0.5, 2.0);
    (halvings as usize, reach)
}

/// The part of a `frame` px frame that a surface needs to see: `area` (in
/// px) with `margin` around it, on whole pixels. None when it is off screen.
fn seen(area: Rectangle, margin: f32, frame: Size<u32>) -> Option<Rectangle<u32>> {
    let (w, h) = (frame.width as f32, frame.height as f32);
    let left = (area.x - margin).floor().clamp(0.0, w);
    let top = (area.y - margin).floor().clamp(0.0, h);
    let right = (area.x + area.width + margin).ceil().clamp(0.0, w);
    let bottom = (area.y + area.height + margin).ceil().clamp(0.0, h);
    let on_screen = area.x < w && area.y < h && area.x + area.width > 0.0 && area.y + area.height > 0.0;
    (on_screen && right - left >= 1.0 && bottom - top >= 1.0).then_some(Rectangle {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

/// Space around a glass element for its shadow.
const SHADOW: f32 = 26.0;

#[derive(Debug)]
pub struct GlassPrimitive {
    key: u64,
    shadow: f32,
    scene: Scene,
    values: Values,
    mode: Mode,
    /// The surface, as laid out.
    rect: Rectangle,
    /// The area handed to the renderer, as laid out (the surface and its shadow).
    area: Rectangle,
    /// There is nothing of ours under it: it is a piece of the backdrop.
    painted: bool,
}

/// Where a slab laid out at `rect` lands on screen, given that the area
/// around it laid out at `drawn` landed at `placed`: inside a scrolled list
/// or a scaling sheet the renderer moves and scales what it draws, and the
/// shader has to draw the slab where it shows.
fn place(rect: Rectangle, drawn: Rectangle, placed: Rectangle) -> (Rectangle, f32) {
    let scale = if drawn.width > 0.0 { placed.width / drawn.width } else { 1.0 };
    let rect = Rectangle {
        x: placed.x + (rect.x - drawn.x) * scale,
        y: placed.y + (rect.y - drawn.y) * scale,
        width: rect.width * scale,
        height: rect.height * scale,
    };
    (rect, scale)
}

impl GlassPrimitive {
    /// Whether the surface is drawn from a copy of what is under it.
    fn sees(&self) -> bool {
        matches!(self.mode, Mode::Glass { .. } | Mode::Haze { .. } | Mode::Shine { .. }) && self.scene.blur && !self.painted && COPIES.load(Ordering::Relaxed)
    }

    /// It only changes what is there already.
    fn adds(&self) -> bool {
        matches!(self.mode, Mode::Haze { .. } | Mode::Shine { .. })
    }

    /// The blur's spread, in the window's px.
    fn spread(&self, scale_factor: f32) -> f32 {
        match self.mode {
            Mode::Glass { blur, .. } => blur * self.scene.blur_scale.clamp(0.0, 2.0) * scale_factor,
            Mode::Haze { .. } => HAZE * scale_factor,
            Mode::Shine { .. } => SHINE * scale_factor,
            _ => 0.0,
        }
    }

    fn uniforms(&self, viewport: &Viewport, placed: &Rectangle, copy: Option<&Copied>) -> Uniforms {
        let (rect, scale) = place(self.rect, self.area, *placed);
        let (s, v) = (&self.scene, &self.values);
        let picture = matches!(self.mode, Mode::Picture { .. });
        let size = match s.canvas {
            _ if picture => Size::new(PICTURED, PICTURED * rect.height / rect.width.max(1.0)),
            Some([width, height]) => Size::new(width, height),
            None => viewport.logical_size(),
        };
        let (radius, mode, tint, tint_amount, refraction) = match self.mode {
            Mode::Glass { radius, tint, tint_amount, refraction, .. } => (radius, 1.0, tint, tint_amount, refraction),
            Mode::Picture { radius } => (radius, 2.0, [0.0; 3], 0.0, 0.0),
            // As strong as the player bar's, which is weaker without blur.
            Mode::Rim { radius } => (radius, 1.0, [0.0; 3], if s.blur { 1.0 } else { 0.6 }, 0.0),
            Mode::Haze { fade } | Mode::Shine { fade } => (fade, 1.0, [0.0; 3], 0.0, 0.0),
            _ => (0.0, 0.0, [0.0; 3], 0.0, 0.0),
        };
        // It is a part of what lies behind the app. Surfaces show it through
        // their glass, the player bar too, and soften it as they do all else.
        let strength = match self.mode {
            Mode::Picture { .. } | Mode::Backdrop => s.viz,
            _ => 0.0,
        } * s.viz_light;
        let px = viewport.scale_factor() * if picture { rect.width / PICTURED } else { 1.0 };
        let viz = if strength > 0.001 {
            // Along the bottom edge. The blurred one glows on far above its
            // highest point; the sharp one rises well over the player bar.
            let (high, reach) = s.viz_soft.map_or((360.0, 200.0), |blur| (400.0, 200.0 - 30.0 * blur));
            let stage = Rectangle::new(iced::Point::new(0.0, size.height - high), Size::new(size.width, high));
            // A picture of a theme is in that theme's colours, not in the ones in use.
            let ramp = if picture { [theme::rgb(s.album); 3] } else { theme::ramp(theme::key(s.album)) };
            viz::Show { kind: s.viz_style.into(), place: viz::Place::Behind { reach, strength, soft: s.viz_soft }, ramp, bass_middle: !s.bass_left, still: s.still }.block(stage, px)
        } else {
            viz::Block::none()
        };
        let [size_pulse, light_pulse] = pulse(v, s.pulse).map(|p| p * s.viz_light);
        let long = size.width.max(size.height).max(1.0);
        let (region, capture) = copy.map_or(([0.0; 4], [1.0, 1.0, 0.0, 0.0]), |c| {
            let r = c.region;
            ([r.x as f32, r.y as f32, r.width as f32, r.height as f32], [c.size.width as f32, c.size.height as f32, c.reach, 0.0])
        });
        Uniforms {
            viewport: [size.width, size.height, viewport.scale_factor(), v.time],
            rect: [rect.x, rect.y, rect.width, rect.height],
            params: [radius * scale, mode, 0.0, tint_amount],
            album: [s.album[0], s.album[1], s.album[2], s.hue],
            tint: [tint[0], tint[1], tint[2], refraction * scale],
            base: s.base,
            extra: [self.shadow * scale, if self.shadow < 12.0 { 0.55 } else { 1.0 }, px, v.level],
            palette_a: [s.palette[0][0], s.palette[0][1], s.palette[0][2], size_pulse],
            palette_b: [s.palette[1][0], s.palette[1][1], s.palette[1][2], light_pulse],
            style: [
                if s.light { 1.0 } else { 0.0 },
                // The shader knows them by their number.
                s.background as u8 as f32,
                if s.look == Look::Acrylic { 1.0 } else { 0.0 },
                theme::if_fresh(1.0, 0.0),
            ],
            region,
            capture,
            centres: centres(v.time, [size.width / long, size.height / long]),
            viz,
        }
    }
}

/// Whether the window's frame can be copied. Cleared for good the first time
/// it turns out not to be (OpenGL, some drivers).
static COPIES: AtomicBool = AtomicBool::new(true);

/// A surface's copy of what is under it, and the textures that blur it.
struct Copied {
    texture: wgpu::Texture,
    /// The textures' size; the copy fills their top left corner.
    size: Size<u32>,
    /// The part of the frame that is copied, in px.
    region: Rectangle<u32>,
    /// How far each blur pass reaches, in texels.
    reach: f32,
    /// Each step's texture, from the copy itself down to the smallest: what
    /// the blur draws into, and what the next pass reads.
    steps: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    /// The copy and its blur, for the surface to draw from.
    both: wgpu::BindGroup,
}

struct Slot {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    copied: Option<Copied>,
    program: Program,
    /// Frames drawn since this element was last in one.
    idle: u8,
}

/// How many frames a glass element's buffer outlives its last draw. Every
/// window draws through this one pipeline, so while the pop-out player is
/// open the main window's surfaces sit out its frames, and the other way round.
const KEEP_FRAMES: u8 = 8;

/// What a program draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// The backdrop, and surfaces that don't see what is under them.
    Plain,
    Lens,
    Acrylic,
    Haze,
    Shine,
    Rim,
    /// A blur pass to half the size, and one back up.
    Down,
    Up,
}

/// What tells the programs apart: the part, and the visualiser in it.
type Program = (Part, Option<viz::Kind>);

/// What it takes to make a program, wherever that is done.
#[derive(Clone)]
struct Maker {
    device: wgpu::Device,
    uniforms: wgpu::BindGroupLayout,
    /// One texture for a blur pass; two for a surface.
    one: wgpu::BindGroupLayout,
    two: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

pub struct Pipeline {
    programs: Programs<Program>,
    maker: Maker,
    sampler: wgpu::Sampler,
    slots: HashMap<u64, Slot>,
}

/// The blurred steps keep more than 8 bits a channel, so soft dark gradients don't band.
const BLUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

impl Maker {
    fn make(&self, (part, viz): Program) -> wgpu::RenderPipeline {
        let (label, fragment, textures, format, blend) = match part {
            Part::Plain => ("spotidwid backdrop", "fs_main", None, self.format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            Part::Lens => ("spotidwid glass", "fs_lens", Some(&self.two), self.format, None),
            Part::Acrylic => ("spotidwid acrylic", "fs_acrylic", Some(&self.two), self.format, None),
            Part::Haze => ("spotidwid haze", "fs_haze", Some(&self.two), self.format, None),
            Part::Shine => ("spotidwid shine", "fs_shine", Some(&self.two), self.format, None),
            Part::Rim => ("spotidwid rim", "fs_rim", None, self.format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            Part::Down => ("spotidwid blur down", "fs_down", Some(&self.one), BLUR_FORMAT, None),
            Part::Up => ("spotidwid blur up", "fs_up", Some(&self.one), BLUR_FORMAT, None),
        };
        let label = Some(label);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label, source: wgpu::ShaderSource::Wgsl(viz::shapes(viz, include_str!("glass.wgsl")).into()) });
        let groups: Vec<_> = std::iter::once(&self.uniforms).chain(textures).collect();
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label, bind_group_layouts: &groups, push_constant_ranges: &[] });
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some(if part == Part::Rim { "vs_rim" } else { "vs_main" }), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries });
        let uniforms = layout("spotidwid glass uniforms", &[entry(0, uniform)]);
        let one = layout("spotidwid glass blur", &[entry(0, texture), entry(1, sampler)]);
        let two = layout("spotidwid glass surface", &[entry(0, texture), entry(1, sampler), entry(2, texture)]);
        super::cover3d::get_ready(device, format);
        let maker = Maker { device: device.clone(), uniforms, one, two, format };
        let mut programs = Programs::default();
        // An old OpenGL driver may not draw into the blur's format. Then
        // surfaces go without a copy of what is under them.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        for part in [Part::Down, Part::Up] {
            programs.need((part, None), || maker.make((part, None)));
        }
        if let Some(e) = device.pop_error_scope().now_or_never().flatten() {
            log::warn!("no blur on this graphics card: glass shows the backdrop only ({e})");
            COPIES.store(false, Ordering::Relaxed);
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spotidwid glass"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { programs, maker, sampler, slots: HashMap::new() }
    }

    fn trim(&mut self) {
        // Drop the buffers of glass elements that haven't been drawn lately.
        self.slots.retain(|_, slot| {
            slot.idle = slot.idle.saturating_add(1);
            slot.idle <= KEEP_FRAMES
        });
    }
}

impl Pipeline {
    /// Textures for a copy of `region`, blurred in `halvings` steps: the ones
    /// from the last frame if they are still the right size.
    fn copied(&self, device: &wgpu::Device, last: Option<Copied>, region: Rectangle<u32>, halvings: usize, reach: f32) -> Copied {
        // In steps, so a surface that grows open doesn't need new textures
        // every frame. A multiple of 128 halves evenly as often as it has to.
        let most = device.limits().max_texture_dimension_2d;
        let size = Size::new(region.width.next_multiple_of(128).min(most), region.height.next_multiple_of(128).min(most));
        if let Some(last) = last {
            if last.size == size && last.steps.len() == halvings + 1 {
                return Copied { region, reach, ..last };
            }
        }
        let texture = |label, size: Size<u32>, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.width.max(1), height: size.height.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let step = |texture: &wgpu::Texture| {
            let view = texture.create_view(&Default::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spotidwid glass blur"),
                layout: &self.maker.one,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            (view, bind_group)
        };
        let copy = texture("spotidwid glass copy", size, self.maker.format, wgpu::TextureUsages::COPY_DST);
        let mut steps = vec![step(&copy)];
        for i in 1..=halvings {
            let size = Size::new(size.width >> i, size.height >> i);
            steps.push(step(&texture("spotidwid glass blur", size, BLUR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT)));
        }
        let both = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spotidwid glass surface"),
            layout: &self.maker.two,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&steps[0].0) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                // The last pass leaves the blur at half size. Without a blur: the copy itself.
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&steps[halvings.min(1)].0) },
            ],
        });
        Copied { texture: copy, size, region, reach, steps, both }
    }

    /// The program to draw `part` with: without the visualiser while the one
    /// with it is still being made.
    fn program(&mut self, part: Part, viz: Option<viz::Kind>) -> Program {
        let (plain, whole) = ((part, None), (part, viz));
        if matches!(part, Part::Haze | Part::Shine | Part::Rim) {
            // The picture does without it until it's there.
            let maker = self.maker.clone();
            self.programs.want(plain, move || maker.make(plain));
            return plain;
        }
        self.programs.need(plain, || self.maker.make(plain));
        let maker = self.maker.clone();
        if viz.is_some() && self.programs.want(whole, move || maker.make(whole)) { whole } else { plain }
    }

    /// One pass over the top left `width` × `height` px of `target`, or over `clip` of it.
    fn pass(&self, encoder: &mut wgpu::CommandEncoder, program: Program, groups: &[&wgpu::BindGroup], target: &wgpu::TextureView, clip: Rectangle<u32>, keep: bool) {
        let Some(program) = self.programs.get(&program) else { return };
        let load = if keep { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spotidwid glass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(program);
        for (i, group) in groups.iter().enumerate() {
            pass.set_bind_group(i as u32, *group, &[]);
        }
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.draw(0..3, 0..1);
    }
}

impl Copied {
    /// The part of step `i`'s texture in use.
    fn used(&self, i: usize) -> Rectangle<u32> {
        let part = |used: u32, size: u32| (used.div_ceil(1 << i) + 1).min((size >> i).max(1));
        Rectangle { x: 0, y: 0, width: part(self.region.width, self.size.width), height: part(self.region.height, self.size.height) }
    }

    fn fits(&self, frame: &wgpu::Texture) -> bool {
        self.region.x + self.region.width <= frame.width() && self.region.y + self.region.height <= frame.height()
    }
}

impl Primitive for GlassPrimitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let (buffer, bind_group, last) = match pipeline.slots.remove(&self.key) {
            Some(slot) => (slot.buffer, slot.bind_group, slot.copied),
            None => {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("spotidwid glass uniforms"),
                    size: std::mem::size_of::<Uniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("spotidwid glass bind group"),
                    layout: &pipeline.maker.uniforms,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
                });
                (buffer, bind_group, None)
            }
        };
        let scale = viewport.scale_factor();
        let spread = self.spread(scale);
        // Room for the blur to draw on beyond the surface's edges.
        let region = if self.sees() { seen(*bounds * scale, (spread * 2.0).ceil() + 2.0, viewport.physical_size()) } else { None };
        let copied = region.map(|region| {
            let (halvings, reach) = blur_passes(spread);
            pipeline.copied(device, last, region, halvings, reach)
        });
        let uniforms = self.uniforms(viewport, bounds, copied.as_ref());
        let part = match copied {
            None if matches!(self.mode, Mode::Rim { .. }) => Part::Rim,
            None => Part::Plain,
            Some(_) if matches!(self.mode, Mode::Haze { .. }) => Part::Haze,
            Some(_) if matches!(self.mode, Mode::Shine { .. }) => Part::Shine,
            Some(_) if self.scene.look == Look::Acrylic => Part::Acrylic,
            Some(_) => Part::Lens,
        };
        let program = pipeline.program(part, uniforms.viz.shows().then(|| if self.scene.viz_soft.is_some() { viz::Kind::Soft } else { self.scene.viz_style.into() }));
        queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&uniforms));
        pipeline.slots.insert(self.key, Slot { buffer, bind_group, copied, program, idle: 0 });
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(slot) = pipeline.slots.get(&self.key) else { return true };
        if slot.copied.is_some() {
            // It needs what has been drawn so far: see `render`.
            return false;
        }
        if self.adds() {
            return true;
        }
        if let Some(program) = pipeline.programs.get(&slot.program) {
            render_pass.set_pipeline(program);
            render_pass.set_bind_group(0, &slot.bind_group, &[]);
            // The rim is a frame of eight triangles; what's inside it isn't touched.
            render_pass.draw(if slot.program.0 == Part::Rim { 0..24 } else { 0..3 }, 0..1);
        }
        true
    }

    fn render(&self, pipeline: &Pipeline, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, clip: &Rectangle<u32>) {
        let Some(Slot { bind_group, copied: Some(copied), program, .. }) = pipeline.slots.get(&self.key) else { return };
        let frame = target.texture();
        if !frame.usage().contains(wgpu::TextureUsages::COPY_SRC) || !copied.fits(frame) {
            if !frame.usage().contains(wgpu::TextureUsages::COPY_SRC) && COPIES.swap(false, Ordering::Relaxed) {
                log::info!("this window's frame can't be copied: glass shows the backdrop only");
            }
            if !self.adds() {
                pipeline.pass(encoder, (Part::Plain, None), &[bind_group], target, *clip, true);
            }
            return;
        }
        let from = copied.region;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo { texture: frame, mip_level: 0, origin: wgpu::Origin3d { x: from.x, y: from.y, z: 0 }, aspect: wgpu::TextureAspect::All },
            copied.texture.as_image_copy(),
            wgpu::Extent3d { width: from.width, height: from.height, depth_or_array_layers: 1 },
        );
        // Down to the smallest step, then back up to the half-size one.
        let steps = &copied.steps;
        for i in 1..steps.len() {
            pipeline.pass(encoder, (Part::Down, None), &[bind_group, &steps[i - 1].1], &steps[i].0, copied.used(i), false);
        }
        for i in (1..steps.len().saturating_sub(1)).rev() {
            pipeline.pass(encoder, (Part::Up, None), &[bind_group, &steps[i + 1].1], &steps[i].0, copied.used(i), false);
        }
        pipeline.pass(encoder, *program, &[bind_group, &copied.both], target, *clip, true);
    }
}

/// The backdrop or a surface behind `content`.
pub struct Glass<'a, Message> {
    key: u64,
    mode: Mode,
    scene: Scene,
    content: Element<'a, Message>,
    show: Show,
    shadow: f32,
    see_through: bool,
    painted: bool,
    /// Between the backdrop and the content, over all of it.
    under: Option<Element<'a, Message>>,
}

/// When it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Always,
    /// Only while the pointer is over it (icon buttons): a glass bead appears.
    Hover,
}

/// Hover state of a `Show::Hover` slab, with a spring so a bead fades in
/// rather than popping on.
struct HoverState {
    hovered: bool,
    fade: Spring,
    last: Option<Instant>,
}

impl Default for HoverState {
    fn default() -> Self {
        Self { hovered: false, fade: Spring::with(0.0, 420.0, 34.0), last: None }
    }
}

pub fn backdrop<'a, Message>(scene: Scene, content: impl Into<Element<'a, Message>>) -> Glass<'a, Message> {
    Glass { key: 0, mode: Mode::Backdrop, scene, content: content.into(), show: Show::Always, shadow: 0.0, see_through: false, painted: false, under: None }
}

/// `key` must be unique among the glass elements on screen at once.
pub fn glass<'a, Message>(key: u64, mode: Mode, scene: Scene, content: impl Into<Element<'a, Message>>) -> Glass<'a, Message> {
    Glass { key, mode, scene, content: content.into(), show: Show::Always, shadow: SHADOW, see_through: false, painted: false, under: None }
}

/// The glass edge of the player bar, round a panel that `content` fills.
pub fn rim<'a, Message>(key: u64, radius: f32, scene: Scene, content: impl Into<Element<'a, Message>>) -> Glass<'a, Message> {
    glass(key, Mode::Rim { radius }, scene, content).shadow(0.0)
}

impl<'a, Message> Glass<'a, Message> {
    pub fn show(mut self, show: Show) -> Self {
        self.show = show;
        self
    }
    /// Something of its own on top of the backdrop.
    pub fn under(mut self, under: Option<Element<'a, Message>>) -> Self {
        self.under = under;
        self
    }
    /// Room around the slab for its shadow, in px.
    pub fn shadow(mut self, px: f32) -> Self {
        self.shadow = px;
        self
    }
    /// Lets the visualiser behind the app through where a look has no glass (the player bar).
    pub fn see_through(mut self) -> Self {
        self.see_through = true;
        self
    }
    /// Nothing of ours lies under it (the pop-out player's see-through
    /// window): it shows its piece of the backdrop instead.
    pub fn painted(mut self) -> Self {
        self.painted = true;
        self
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Glass<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.content).chain(&self.under).map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&std::iter::once(&self.content).chain(&self.under).collect::<Vec<_>>());
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HoverState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(HoverState::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let size = child.size();
        let mut children = vec![child];
        if let Some(under) = &mut self.under {
            children.push(under.as_widget_mut().layout(&mut tree.children[1], renderer, &layout::Limits::new(size, size)));
        }
        layout::Node::with_children(size, children)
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
        use iced::advanced::Renderer as _;
        use iced_wgpu::primitive::Renderer as _;
        let bounds = layout.bounds();
        let child = layout.children().next().unwrap();
        let opacity = match self.show {
            Show::Always => 1.0,
            Show::Hover => tree.state.downcast_ref::<HoverState>().fade.value.clamp(0.0, 1.0),
        };
        let content = |renderer: &mut iced::Renderer| {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        };
        let adds = matches!(self.mode, Mode::Haze { .. } | Mode::Shine { .. });
        // Words on a light window have no light of their own to spill.
        let dull = self.scene.light && matches!(self.mode, Mode::Shine { .. });
        if opacity < 0.01 || dull || adds && (theme::software() || !self.scene.blur) {
            content(renderer);
            return;
        }
        if let Mode::Rim { .. } = self.mode {
            content(renderer);
            // Only where the player bar has one: the other looks draw a line.
            if self.scene.look == Look::Glass && !theme::fresh() && !theme::software() {
                let surface = GlassPrimitive { key: self.key, shadow: 0.0, scene: self.scene, values: live::values(), mode: self.mode, rect: bounds, area: bounds, painted: false };
                renderer.with_layer(*viewport, |renderer| renderer.draw_primitive(bounds, surface));
            }
            return;
        }
        let quad = |renderer: &mut iced::Renderer, style: iced::widget::container::Style| {
            renderer.fill_quad(
                renderer::Quad { bounds, border: style.border, shadow: style.shadow, ..Default::default() },
                style.background.unwrap_or(iced::Color::TRANSPARENT.into()),
            );
        };
        // The software renderer (no GPU) can't draw the primitive.
        let software = theme::software();
        let flat = match self.mode {
            Mode::Bead { radius, tint, tint_amount } => Some(theme::bead(radius, theme::rgb(tint), tint_amount, opacity)),
            Mode::Glass { radius, tint, tint_amount, .. } if !self.scene.look.floats() || software => {
                // The player bar shows the visualiser behind it.
                Some(theme::raised(radius, theme::rgb(tint), tint_amount, self.see_through && !software, self.shadow))
            }
            Mode::Backdrop | Mode::Picture { .. } if software => {
                let [r, g, b, a] = self.scene.base;
                let radius = if let Mode::Picture { radius } = self.mode { radius } else { 0.0 };
                Some(theme::rounded(radius, iced::Color::from_rgba(r, g, b, a))(theme))
            }
            _ => None,
        };
        if let Some(style) = flat {
            quad(renderer, style);
            content(renderer);
            return;
        }
        let area = if matches!(self.mode, Mode::Glass { .. }) { bounds.expand(self.shadow) } else { bounds };
        let values = if self.scene.still { live::sample() } else { live::values() };
        let surface = GlassPrimitive { key: self.key, shadow: self.shadow, scene: self.scene, values, mode: self.mode, rect: bounds, area, painted: self.painted };
        if let Mode::Shine { .. } = self.mode {
            renderer.with_layer(*viewport, content);
            renderer.with_layer(*viewport, |renderer| renderer.draw_primitive(area, surface));
            return;
        }
        renderer.draw_primitive(area, surface);
        if let Some((under, layout)) = self.under.as_ref().zip(layout.children().nth(1)) {
            under.as_widget().draw(&tree.children[1], renderer, theme, style, layout, cursor, viewport);
        }
        renderer.with_layer(*viewport, content);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        {
            let state = tree.state.downcast_mut::<HoverState>();
            let hover = self.show == Show::Hover;
            match event {
                // Followed while the slab is held on too (an active bead), so that
                // when it lets go the bead matches where the pointer is now.
                Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                    let over = cursor.is_over(layout.bounds());
                    if state.hovered != over {
                        state.hovered = over;
                        let target = if over { 1.0 } else { 0.0 };
                        if self.scene.motion && hover {
                            state.fade.set(target);
                            state.last = None;
                        } else {
                            state.fade.snap(target);
                        }
                        // Held on, the fade isn't drawn: no frame for it.
                        if hover {
                            shell.request_redraw();
                        }
                    }
                }
                Event::Window(iced::window::Event::RedrawRequested(now)) if hover && !state.fade.settled() => {
                    // Step the fade only while it moves; settled beads cost nothing.
                    let dt = state.last.map(|t| now.saturating_duration_since(t).as_secs_f32()).unwrap_or(1.0 / 60.0).min(0.05);
                    state.last = Some(*now);
                    state.fade.step(dt);
                    if !state.fade.settled() {
                        shell.request_redraw();
                    }
                }
                _ => {}
            }
        }
        if let Some((under, layout)) = self.under.as_mut().zip(layout.children().nth(1)) {
            under.as_widget_mut().update(&mut tree.children[1], event, layout, cursor, renderer, clipboard, shell, viewport);
        }
        let child = layout.children().next().unwrap();
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let child = layout.children().next().unwrap();
        self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Glass<'a, Message>> for Element<'a, Message> {
    fn from(glass: Glass<'a, Message>) -> Self {
        Element::new(glass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slab_is_drawn_where_the_renderer_puts_it() {
        let rect = Rectangle { x: 120.0, y: 900.0, width: 80.0, height: 24.0 };
        // In place: unchanged.
        assert_eq!(place(rect, rect, rect), (rect, 1.0));
        // Scrolled 600 px down a list: the slab moves up with its area.
        let area = rect.expand(10.0);
        let scrolled = Rectangle { y: area.y - 600.0, ..area };
        assert_eq!(place(rect, area, scrolled).0, Rectangle { y: 300.0, ..rect });
        // In a sheet scaled to 0.9 about some point: scaled with it, and kept
        // at the same spot inside its area.
        let scaled = Rectangle { x: 50.0, y: 40.0, width: area.width * 0.9, height: area.height * 0.9 };
        let (placed, scale) = place(rect, area, scaled);
        assert!((scale - 0.9).abs() < 1e-6);
        assert!((placed.x - 59.0).abs() < 1e-4 && (placed.y - 49.0).abs() < 1e-4);
        assert!((placed.width - 72.0).abs() < 1e-4 && (placed.height - 21.6).abs() < 1e-4);
    }

    #[test]
    fn the_pulse_goes_from_none_to_wild_and_never_flashes() {
        use spotidwid_core::{listen::{Heard, BANDS}, meters::Meters};
        // 126 kicks a minute: the light and the size at each strength, and their largest step.
        let run = |hard: f32| {
            let mut m = Meters::default();
            let kick = Heard { spectrum: [0.9; BANDS], level: 0.9, beat: 1.0, ..Heard::default() };
            let between = Heard { spectrum: [0.35; BANDS], level: 0.6, ..Heard::default() };
            let (mut last, mut most, mut step) = ([0.0f32; 2], [0.0f32; 2], [0.0f32; 2]);
            for frame in 0..360 {
                m.step(Some(if frame % 14 < 4 { &kick } else { &between }), 1.0 / 30.0);
                let now = pulse(&Values { time: 0.0, level: m.level, bass: m.swell, thump: m.thump }, hard);
                if frame < 60 {
                    // As strong as today at 100 %, which is the slow swell alone.
                    assert!(hard != 1.0 || now == [m.swell; 2]);
                } else {
                    for i in 0..2 {
                        (most[i], step[i]) = (most[i].max(now[i]), step[i].max((now[i] - last[i]).abs()));
                    }
                }
                last = now;
            }
            (most, step)
        };
        assert_eq!(run(0.0).0, [0.0; 2]);
        let (half, usual, wild) = (run(0.5), run(1.0), run(2.0));
        assert!((half.0[0] - usual.0[0] / 2.0).abs() < 1e-4);
        assert!(wild.0[0] > 2.0 * usual.0[0] && wild.1[0] > 3.0 * usual.1[0], "bigger and faster: {wild:?} {usual:?}");
        // The light is a quarter of a pixel's brightness at most, so a step of
        // this size changes it by less than a twentieth.
        assert!(usual.1[1] < 0.06 && wild.1[1] < 0.2, "{usual:?} {wild:?}");
    }

    #[test]
    fn the_blur_reaches_as_far_as_asked() {
        assert_eq!(blur_passes(0.0), (0, 0.0));
        let mut last = 0;
        for i in 1..=400 {
            let spread = i as f32 * 0.5;
            let (halvings, reach) = blur_passes(spread);
            assert!((1..=7).contains(&halvings) && halvings >= last, "{spread} px");
            last = halvings;
            // Within the reach that looks smooth, and as wide as asked.
            assert!((0.5..=2.0).contains(&reach), "{spread} px reaches {reach}");
            let made = 0.96 * (halvings as f32).exp2() * reach.powf(0.72);
            assert!(spread < 1.5 || (made - spread).abs() < spread * 0.05, "{spread} px came out as {made}");
        }
    }

    #[test]
    fn a_surface_sees_the_frame_around_it_and_no_further() {
        let frame = Size::new(1000, 600);
        let at = |x, y, width, height| Rectangle { x, y, width, height };
        assert_eq!(seen(at(100.4, 50.0, 200.0, 40.0), 10.0, frame), Some(Rectangle { x: 90, y: 40, width: 221, height: 60 }));
        // Cut off at the window's edges.
        assert_eq!(seen(at(-20.0, 560.0, 1100.0, 60.0), 10.0, frame), Some(Rectangle { x: 0, y: 550, width: 1000, height: 50 }));
        // Off screen, or scrolled away: nothing to see.
        assert_eq!(seen(at(1200.0, 0.0, 50.0, 50.0), 10.0, frame), None);
        assert_eq!(seen(at(0.0, -90.0, 50.0, 50.0), 60.0, frame), None);
    }

    /// The shader and its uniforms can only be checked by a compiler: here,
    /// by the one wgpu uses.
    #[test]
    fn the_shader_compiles_and_matches_the_uniforms() {
        for kind in viz::tests::KINDS.map(Some).into_iter().chain([Some(viz::Kind::Soft), None]) {
            let sizes = viz::tests::checked(&viz::shapes(kind, include_str!("glass.wgsl")));
            assert_eq!(sizes["Uniforms"], std::mem::size_of::<Uniforms>(), "{kind:?}");
        }
    }

    #[test]
    fn the_colour_fields_circle_the_middle_of_the_canvas() {
        // At t = 0 the first field sits right of the middle, the fourth just below it.
        let [a, b] = centres(0.0, [1.0, 0.5]);
        assert!((a[0] - (0.5 + 0.34)).abs() < 1e-6 && (a[1] - 0.25).abs() < 1e-6);
        assert!((b[2] - 0.5).abs() < 1e-6 && (b[3] - 0.5 * (0.5 + 0.14)).abs() < 1e-6);
        // Always within the canvas, whenever it is.
        for t in 0..2000 {
            let [a, b] = centres(t as f32 * 0.37, [1.0, 0.62]);
            for c in [[a[0], a[1]], [a[2], a[3]], [b[0], b[1]], [b[2], b[3]]] {
                assert!((0.0..=1.0).contains(&c[0]) && (0.0..=0.62).contains(&c[1]));
            }
        }
    }
}
