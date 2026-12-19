//! The window backdrop and the liquid glass, as one wgpu pipeline drawn
//! through iced's custom primitives (see `glass.wgsl`).
//!
//! `Glass` wraps any element: it draws the backdrop or a glass slab in the
//! current layer and the content in a new layer above it (iced draws custom
//! primitives after quads within a layer, so the content needs its own).
use iced::advanced::graphics::Viewport;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::wgpu;
use iced::widget::shader::{self, Primitive};
use iced::{Element, Event, Length, Rectangle, Size, Vector};
use crate::prefs::VisualiserStyle;
use crate::ui::spring::Spring;
use crate::ui::theme;
use std::collections::HashMap;
use std::time::Instant;

/// Everything behind the glass that changes over time. Copied into every
/// glass element each frame it is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    /// Seconds, for the slow hue drift. Advances only while motion is on.
    pub time: f32,
    pub album: [f32; 3],
    /// How visible the album hue is (0..1).
    pub hue: f32,
    pub base: [f32; 4],
    pub dark: bool,
    /// 0 hides the liquid visualiser.
    pub viz: f32,
    /// How the visualiser behind the bar is drawn.
    pub viz_style: VisualiserStyle,
    /// The visualiser runs from the bass on the left (else mirrored, bass in the middle).
    pub bass_left: bool,
    pub level: f32,
    pub spectrum: [f32; 64],
    /// Blur taps per sample (Performance setting): 0 makes the glass plain frosted tint.
    pub taps: u32,
    /// The blur setting: 1 is the standard frost, 0 clear glass, 2 twice as soft.
    pub blur_scale: f32,
    /// The two other colours of the album gradient.
    pub palette: [[f32; 3]; 2],
    /// Smoothed bass (0..1) for the pulse; 0 when the pulse is off.
    pub bass: f32,
    /// The Clean look: no glass, flat surfaces.
    pub clean: bool,
    /// Animation allowed (beads fade in with a spring rather than appearing).
    pub motion: bool,
    /// The size the gradient is laid out for, in logical px (none: the
    /// window's). A window that grows and shrinks keeps its colours in place.
    pub canvas: Option<[f32; 2]>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            time: 0.0,
            album: [0.98, 0.18, 0.28],
            hue: 0.35,
            base: [0.055, 0.055, 0.07, 1.0],
            dark: true,
            viz: 0.0,
            viz_style: VisualiserStyle::Liquid,
            bass_left: false,
            level: 0.0,
            spectrum: [0.0; 64],
            taps: 12,
            blur_scale: 1.0,
            palette: [[0.55, 0.2, 0.75], [0.95, 0.45, 0.3]],
            bass: 0.0,
            clean: false,
            motion: true,
            canvas: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Mode {
    Backdrop,
    Glass { radius: f32, tint: [f32; 3], tint_amount: f32, refraction: f32, blur: f32 },
    /// A small, quiet frosted disc behind an icon button: no refraction, no shadow.
    Bead { radius: f32, tint: [f32; 3], tint_amount: f32 },
}

impl Mode {
    pub fn glass(radius: f32) -> Self {
        Mode::Glass { radius, tint: [1.0, 1.0, 1.0], tint_amount: 0.07, refraction: 22.0, blur: 16.0 }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    viewport: [f32; 4],
    rect: [f32; 4],
    params: [f32; 4],
    album: [f32; 4],
    tint: [f32; 4],
    base: [f32; 4],
    blur: [f32; 4],
    extra: [f32; 4],
    palette_a: [f32; 4],
    palette_b: [f32; 4],
    spectrum: [[f32; 4]; 16],
    centres: [[f32; 4]; 2],
    disc: [[f32; 4]; 16],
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

/// `taps` points spread evenly over a unit disc (a Vogel spiral), two to a row.
fn disc(taps: usize) -> [[f32; 4]; 16] {
    const GOLDEN: f32 = 2.399_963_2;
    let mut out = [[0.0; 4]; 16];
    let n = taps.clamp(1, 32);
    for i in 0..n {
        let fi = i as f32 + 0.5;
        let (r, a) = ((fi / n as f32).sqrt(), fi * GOLDEN);
        out[i / 2][(i % 2) * 2] = a.cos() * r;
        out[i / 2][(i % 2) * 2 + 1] = a.sin() * r;
    }
    out
}

/// Space around a glass element for its shadow.
const SHADOW: f32 = 26.0;

#[derive(Debug)]
pub struct GlassPrimitive {
    key: u64,
    shadow: f32,
    scene: Scene,
    mode: Mode,
    /// The slab, as laid out.
    rect: Rectangle,
    /// The area handed to the renderer, as laid out (the slab and its shadow).
    area: Rectangle,
    opacity: f32,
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
    fn uniforms(&self, viewport: &Viewport, placed: &Rectangle) -> Uniforms {
        let (rect, scale) = place(self.rect, self.area, *placed);
        let s = &self.scene;
        let size = s.canvas.map_or_else(|| viewport.logical_size(), |[width, height]| Size::new(width, height));
        let mut spectrum = [[0.0; 4]; 16];
        for (i, v) in s.spectrum.iter().enumerate() {
            spectrum[i / 4][i % 4] = *v;
        }
        let (radius, mode, tint, tint_amount, refraction, blur) = match self.mode {
            Mode::Backdrop => (0.0, 0.0, [0.0; 3], 0.0, 0.0, 0.0),
            Mode::Glass { radius, tint, tint_amount, refraction, blur } => (radius, 1.0, tint, tint_amount, refraction, blur),
            Mode::Bead { radius, tint, tint_amount } => (radius, 2.0, tint, tint_amount, 0.0, 10.0),
        };
        let radius = radius * scale;
        let viz_style = match s.viz_style {
            VisualiserStyle::Liquid => 0.0,
            VisualiserStyle::Bars => 1.0,
            VisualiserStyle::Spectrum => 2.0,
        };
        // No blur taps (Low performance): one sample, plain tint. A softer
        // blur reaches further, so it takes more taps to stay smooth.
        let scale = s.blur_scale.clamp(0.0, 2.0);
        let taps = if s.taps == 0 { 1.0 } else { (s.taps as f32 * scale.max(1.0)).round().min(32.0) };
        let blur = if s.taps == 0 { 0.0 } else { blur * scale };
        // A bead blurs with half the taps (see the shader).
        let disc_taps = if matches!(self.mode, Mode::Bead { .. }) { (taps as usize / 2).max(1) } else { taps as usize };
        let long = size.width.max(size.height).max(1.0);
        Uniforms {
            viewport: [size.width, size.height, viewport.scale_factor(), s.time],
            rect: [rect.x, rect.y, rect.width, rect.height],
            params: [radius, mode, s.viz, tint_amount],
            album: [s.album[0], s.album[1], s.album[2], s.hue],
            tint: [tint[0], tint[1], tint[2], refraction],
            base: s.base,
            blur: [blur, taps, if s.dark { 1.0 } else { 0.35 }, s.level],
            extra: [self.shadow * scale, if self.shadow < 12.0 { 0.55 } else { 1.0 }, self.opacity, viz_style],
            palette_a: [s.palette[0][0], s.palette[0][1], s.palette[0][2], s.bass],
            palette_b: [s.palette[1][0], s.palette[1][1], s.palette[1][2], if s.bass_left { 1.0 } else { 0.0 }],
            spectrum,
            centres: centres(s.time, [size.width / long, size.height / long]),
            disc: disc(disc_taps),
        }
    }
}

struct Slot {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// Frames drawn since this element was last in one.
    idle: u8,
}

/// How many frames a glass element's buffer outlives its last draw. Every
/// window draws through this one pipeline, so while the pop-out player is
/// open the main window's slabs sit out its frames, and the other way round.
const KEEP_FRAMES: u8 = 8;

pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    slots: HashMap<u64, Slot>,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spotidwid glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spotidwid glass uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("spotidwid glass layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("spotidwid glass pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self { pipeline, layout, slots: HashMap::new() }
    }

    fn trim(&mut self) {
        // Drop the buffers of glass elements that haven't been drawn lately.
        self.slots.retain(|_, slot| {
            slot.idle = slot.idle.saturating_add(1);
            slot.idle <= KEEP_FRAMES
        });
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
        let uniforms = self.uniforms(viewport, bounds);
        let layout = &pipeline.layout;
        let slot = pipeline.slots.entry(self.key).or_insert_with(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("spotidwid glass uniforms"),
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spotidwid glass bind group"),
                layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            Slot { buffer, bind_group, idle: 0 }
        });
        slot.idle = 0;
        queue.write_buffer(&slot.buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(slot) = pipeline.slots.get(&self.key) else { return true };
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &slot.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

/// A backdrop or glass slab behind `content`.
pub struct Glass<'a, Message> {
    key: u64,
    mode: Mode,
    scene: Scene,
    content: Element<'a, Message>,
    show: Show,
    shadow: f32,
}

/// When a glass slab is drawn.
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
    Glass { key: 0, mode: Mode::Backdrop, scene, content: content.into(), show: Show::Always, shadow: 0.0 }
}

/// `key` must be unique among the glass elements on screen at once.
pub fn glass<'a, Message>(key: u64, mode: Mode, scene: Scene, content: impl Into<Element<'a, Message>>) -> Glass<'a, Message> {
    Glass { key, mode, scene, content: content.into(), show: Show::Always, shadow: SHADOW }
}

impl<Message> Glass<'_, Message> {
    pub fn show(mut self, show: Show) -> Self {
        self.show = show;
        self
    }
    /// Room around the slab for its shadow, in px.
    pub fn shadow(mut self, px: f32) -> Self {
        self.shadow = px;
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
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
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
        layout::Node::with_children(size, vec![child])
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
        if opacity < 0.01 {
            content(renderer);
            return;
        }
        let quad = |renderer: &mut iced::Renderer, radius: f32, fill: iced::Color, border: iced::Color| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: iced::Border { radius: radius.into(), width: if border.a > 0.0 { 1.0 } else { 0.0 }, color: border },
                    ..Default::default()
                },
                fill,
            );
        };
        let base = iced::Color::from_rgba(self.scene.base[0], self.scene.base[1], self.scene.base[2], self.scene.base[3]);
        if self.scene.clean {
            // Clean: flat, opaque surfaces and 1 px dividers. No shader at all.
            match self.mode {
                Mode::Backdrop => quad(renderer, 0.0, base, iced::Color::TRANSPARENT),
                Mode::Glass { radius, .. } => quad(renderer, radius, theme::CLEAN_PANEL, theme::CLEAN_DIVIDER),
                Mode::Bead { radius, tint, tint_amount } => {
                    let t = (tint_amount * 2.0).min(1.0);
                    let r = theme::CLEAN_BEAD;
                    let fill = iced::Color::from_rgba(
                        r.r + (tint[0] * 0.5 - r.r) * t * 0.35,
                        r.g + (tint[1] * 0.5 - r.g) * t * 0.35,
                        r.b + (tint[2] * 0.5 - r.b) * t * 0.35,
                        opacity,
                    );
                    quad(renderer, radius, fill, iced::Color::TRANSPARENT);
                }
            }
            content(renderer);
            return;
        }
        let area = match self.mode {
            Mode::Backdrop => bounds,
            Mode::Glass { .. } => bounds.expand(self.shadow),
            Mode::Bead { .. } => bounds,
        };
        // The software renderer (no GPU) can't draw the primitive: give it a
        // plain fill instead.
        if matches!(renderer, iced::Renderer::Secondary(_)) {
            match self.mode {
                Mode::Backdrop => quad(renderer, 0.0, base, iced::Color::TRANSPARENT),
                Mode::Glass { radius, .. } => quad(renderer, radius, iced::Color::from_rgba(0.16, 0.16, 0.19, 0.92), theme::border()),
                Mode::Bead { radius, .. } => {
                    quad(renderer, radius, iced::Color::from_rgba(1.0, 1.0, 1.0, 0.08 * opacity), iced::Color::from_rgba(1.0, 1.0, 1.0, 0.1 * opacity))
                }
            }
            content(renderer);
            return;
        }
        renderer.draw_primitive(
            area,
            GlassPrimitive { key: self.key, shadow: self.shadow, scene: self.scene, mode: self.mode, rect: bounds, area, opacity },
        );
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
    fn the_blur_taps_spread_over_the_unit_disc() {
        for taps in [1usize, 6, 12, 24, 32] {
            let d = disc(taps);
            let points: Vec<[f32; 2]> = (0..32).map(|i| [d[i / 2][(i % 2) * 2], d[i / 2][(i % 2) * 2 + 1]]).collect();
            for (i, p) in points.iter().enumerate() {
                let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
                if i < taps {
                    // The spiral steps outward: tap i sits at radius sqrt((i + 0.5) / taps).
                    assert!((r - ((i as f32 + 0.5) / taps as f32).sqrt()).abs() < 1e-5, "{taps} taps, tap {i}");
                } else {
                    assert_eq!(r, 0.0, "unused taps stay empty");
                }
            }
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
