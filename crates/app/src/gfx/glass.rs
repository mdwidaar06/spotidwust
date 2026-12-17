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
use std::collections::HashMap;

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
    pub level: f32,
    pub spectrum: [f32; 64],
    /// Blur taps per sample (Performance setting): 0 makes the glass plain frosted tint.
    pub taps: u32,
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
            level: 0.0,
            spectrum: [0.0; 64],
            taps: 12,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Mode {
    Backdrop,
    Glass { radius: f32, tint: [f32; 3], tint_amount: f32, refraction: f32, blur: f32 },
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
    spectrum: [[f32; 4]; 16],
}

/// Space around a glass element for its shadow.
const SHADOW: f32 = 26.0;

#[derive(Debug)]
pub struct GlassPrimitive {
    key: u64,
    shadow: f32,
    scene: Scene,
    mode: Mode,
    rect: Rectangle,
}

impl GlassPrimitive {
    fn uniforms(&self, viewport: &Viewport) -> Uniforms {
        let size = viewport.logical_size();
        let s = &self.scene;
        let mut spectrum = [[0.0; 4]; 16];
        for (i, v) in s.spectrum.iter().enumerate() {
            spectrum[i / 4][i % 4] = *v;
        }
        let (radius, mode, tint, tint_amount, refraction, blur) = match self.mode {
            Mode::Backdrop => (0.0, 0.0, [0.0; 3], 0.0, 0.0, 0.0),
            Mode::Glass { radius, tint, tint_amount, refraction, blur } => (radius, 1.0, tint, tint_amount, refraction, blur),
        };
        // No blur taps (Low performance): one sample, plain tint.
        let taps = s.taps.max(1) as f32;
        let blur = if s.taps == 0 { 0.0 } else { blur };
        Uniforms {
            viewport: [size.width, size.height, viewport.scale_factor(), s.time],
            rect: [self.rect.x, self.rect.y, self.rect.width, self.rect.height],
            params: [radius, mode, s.viz, tint_amount],
            album: [s.album[0], s.album[1], s.album[2], s.hue],
            tint: [tint[0], tint[1], tint[2], refraction],
            base: s.base,
            blur: [blur, taps, if s.dark { 1.0 } else { 0.35 }, s.level],
            extra: [self.shadow, if self.shadow < 12.0 { 0.55 } else { 1.0 }, 0.0, 0.0],
            spectrum,
        }
    }
}

struct Slot {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    used: bool,
}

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
        // Drop the buffers of glass elements that weren't drawn this frame.
        self.slots.retain(|_, slot| std::mem::take(&mut slot.used));
    }
}

impl Primitive for GlassPrimitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let uniforms = self.uniforms(viewport);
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
            Slot { buffer, bind_group, used: true }
        });
        slot.used = true;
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

#[derive(Default)]
struct HoverState {
    hovered: bool,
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
        if self.show == Show::Hover && !tree.state.downcast_ref::<HoverState>().hovered {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
            return;
        }
        let area = match self.mode {
            Mode::Backdrop => bounds,
            Mode::Glass { .. } => bounds.expand(self.shadow),
        };
        // A plain fill underneath, for the software renderer (no GPU). The
        // GPU path draws the primitive over it.
        let (fill, radius) = match self.mode {
            Mode::Backdrop => (iced::Color::from_rgba(self.scene.base[0], self.scene.base[1], self.scene.base[2], self.scene.base[3]), 0.0),
            Mode::Glass { radius, .. } => (iced::Color::from_rgba(0.16, 0.16, 0.19, 0.92), radius),
        };
        renderer.fill_quad(
            renderer::Quad { bounds, border: iced::Border { radius: radius.into(), ..Default::default() }, ..Default::default() },
            fill,
        );
        renderer.draw_primitive(area, GlassPrimitive { key: self.key, shadow: self.shadow, scene: self.scene, mode: self.mode, rect: bounds });
        renderer.with_layer(*viewport, |renderer| {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        });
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
        if self.show == Show::Hover {
            if let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event {
                let over = cursor.is_over(layout.bounds());
                let state = tree.state.downcast_mut::<HoverState>();
                if state.hovered != over {
                    state.hovered = over;
                    shell.request_redraw();
                }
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
