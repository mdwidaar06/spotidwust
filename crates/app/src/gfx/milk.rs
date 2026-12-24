//! Draws MilkDrop pictures; `spotidwid_core::milk` works out what is in them.
//!
//! A picture is made from the last one, so there are two and they take turns.
//! For each new one, the last is bent over a grid into the other and everything
//! new is painted on top, in one pass and two draw calls. What a preset's code
//! worked out is only sent here once; the shader fills in the pictures between
//! that and the next. When the window is drawn for another reason, only the
//! last step is done again, putting the picture on the screen.
//!
//! Presets with shaders of their own (`milk_shaders`) bend the picture with
//! those, may read blurred copies of it, and have another shader for the last
//! step. That can be a lot of work, so it's done once for each picture, at the
//! picture's size, and only the result is put on the screen.
//!
//! The pictures have a size of their own, whatever the size of the window. They
//! and what is drawn on them are freed soon after MilkDrop is left.
use super::milk_shaders::{Blurs, Kit, Made, Order, Workshop, APART};
use iced::advanced::graphics::Viewport;
use iced::wgpu;
use iced::widget::shader::{self, Primitive};
use iced::Rectangle;
use spotidwid_core::milk::draw::{Drawing, Vertex, COLUMNS, ROWS};
use spotidwid_core::milk::show::{Frame, Picture};
use spotidwid_core::color::{pick_colors, Rgb};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Fine steps, as on a fast screen each picture fades and adds very little.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Frames the pictures are kept without being drawn.
const KEEP_FRAMES: u8 = 8;

/// Where in the window a picture is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Behind the whole window.
    Window,
    /// Behind the full-screen view, which rises over the window.
    Sheet,
    /// In the full-screen view, by itself.
    Page,
}

/// A picture on its way to the screen.
#[derive(Debug, Clone)]
pub struct Shot {
    /// None before the first.
    pub picture: Option<Arc<Picture>>,
    /// How round its corners are.
    pub radius: f32,
    /// How much of it there is over what is behind it, from 0 to 1.
    pub strength: f32,
    pub spot: Spot,
    /// The shaders of the presets it's made with, and those that are needed next.
    pub made: Vec<Arc<Made>>,
    pub order: Option<Arc<Order>>,
    /// Where to put the colours there are to see, if someone wants them.
    pub seen: Option<Seen>,
}

/// The colours of a picture, on their way back from the graphics card.
pub type Seen = Arc<Mutex<Option<Vec<Rgb>>>>;

/// How often they are looked at.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// The picture is made this small for it. A row is as long as one has to be to be copied.
const SMALL: [u32; 2] = [64, 36];


#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    look: [[f32; 4]; 7],
    step: [f32; 4],
    /// For each spot.
    places: [[f32; 4]; 3],
}

impl Primitive for Shot {
    type Pipeline = Pipeline;

    fn prepare(&self, pipeline: &mut Pipeline, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        if let Some(order) = &self.order {
            order.begin(|| pipeline.workshop(device, queue));
        }
        let Some(picture) = &self.picture else { return };
        let [width, height, radius] = [bounds.width, bounds.height, self.radius].map(|v| v * viewport.scale_factor());
        let place = [width, height, radius, self.strength];
        let step = [picture.share, picture.along, picture.decay, 0.0];
        queue.write_buffer(&pipeline.uniforms, 0, bytemuck::cast_slice(&[&picture.look[..], &[step]].concat()));
        let spot = std::mem::offset_of!(Uniforms, places) + self.spot as usize * size_of_val(&place);
        queue.write_buffer(&pipeline.uniforms, spot as u64, bytemuck::bytes_of(&place));
        pipeline.idle = 0;
        pipeline.advance(device, queue, picture, &self.made);
        if let Some(seen) = &self.seen {
            pipeline.look_at(device, queue, seen);
        }
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(canvas) = pipeline.canvas.as_ref().filter(|_| self.picture.is_some()) {
            let (put, picture) = match &canvas.extra {
                Some(extra) => (&extra.kit.put, &extra.group),
                None => (&pipeline.show, &canvas.groups[canvas.last]),
            };
            pass.set_pipeline(put);
            pass.set_bind_group(0, picture, &[]);
            let spot = self.spot as u32;
            pass.draw(0..3, spot..spot + 1);
        }
        true
    }
}

/// The two pictures, and room for what goes into them.
struct Canvas {
    size: [u32; 2],
    views: [wgpu::TextureView; 2],
    /// For reading either.
    groups: [wgpu::BindGroup; 2],
    /// Which one is the latest, and what it shows.
    last: usize,
    shows: Option<Arc<Picture>>,
    /// What is in the buffers.
    holds: Option<Arc<Frame>>,
    mesh: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Only while a preset with shaders shows.
    extra: Option<Extra>,
}

/// What presets with shaders need besides.
struct Extra {
    kit: Arc<Kit>,
    /// The picture as it's shown, and for reading it.
    done: wgpu::TextureView,
    group: wgpu::BindGroup,
    /// What the shaders can read, for two presets.
    values: wgpu::Buffer,
    blurs: Blurs,
}

pub struct Pipeline {
    bend: wgpu::RenderPipeline,
    paint: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    samplers: [wgpu::Sampler; 2],
    uniforms: wgpu::Buffer,
    grid: wgpu::Buffer,
    canvas: Option<Canvas>,
    idle: u8,
    module: wgpu::ShaderModule,
    pipelines: wgpu::PipelineLayout,
    screen: wgpu::TextureFormat,
    kit: Arc<Mutex<Weak<Kit>>>,
    /// Only while someone wants the colours.
    small: Option<Small>,
}

/// A small copy of the picture, which the processor can read. It never waits
/// for it: it looks whether it has come when the next picture is drawn.
struct Small {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    /// For a picture that still gets its last changes, and for a finished one.
    pipelines: [wgpu::RenderPipeline; 2],
    /// When the last copy was asked for, whether it's still to come, and whether it's there.
    asked: Option<Instant>,
    waiting: bool,
    there: Arc<AtomicBool>,
}


impl Pipeline {
    fn canvas(&self, device: &wgpu::Device, size: [u32; 2]) -> Canvas {
        let views = [0, 1].map(|_| target(device, size));
        let groups = [0, 1].map(|i: usize| self.group(device, &views[i]));
        let room = |size, usage| buffer(device, size, usage);
        let (mesh, vertices, indices) = (room(1 << 14, wgpu::BufferUsages::VERTEX), room(1 << 16, wgpu::BufferUsages::VERTEX), room(1 << 14, wgpu::BufferUsages::INDEX));
        Canvas { size, views, groups, last: 0, shows: None, holds: None, mesh, vertices, indices, extra: None }
    }

    /// For reading a picture.
    fn group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spotidwid milkdrop bindings"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.samplers[0]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.samplers[1]) },
            ],
        })
    }

    pub fn workshop(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Workshop {
        Workshop { device: device.clone(), queue: queue.clone(), module: self.module.clone(), layout: self.pipelines.clone(), screen: self.screen, kit: self.kit.clone() }
    }

    /// Makes room for what the shaders of a frame need, and sends them their values.
    fn extra(&self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2], old: Option<Extra>, frame: &Frame, kit: &Arc<Kit>) -> Extra {
        let count = frame.passes.iter().filter_map(|pass| pass.program.as_ref()).map(|program| program.blurs()).max().unwrap_or(0);
        let mut extra = old.filter(|old| Arc::ptr_eq(&old.kit, kit)).unwrap_or_else(|| {
            let done = target(device, size);
            Extra { kit: kit.clone(), group: self.group(device, &done), done, values: buffer(device, APART * 2, wgpu::BufferUsages::UNIFORM), blurs: Blurs::new(device, size, count) }
        });
        if extra.blurs.count() != count {
            extra.blurs = Blurs::new(device, size, count);
        }
        for (pass, slot) in frame.passes.iter().zip(0..2) {
            queue.write_buffer(&extra.values, slot * APART, bytemuck::cast_slice(&pass.values[..]));
        }
        extra
    }

    /// Makes the next picture, unless it's there already: as each is made from
    /// the one before, that has to happen exactly once.
    fn advance(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, picture: &Arc<Picture>, made: &[Arc<Made>]) {
        let old = self.canvas.take_if(|canvas| canvas.size != picture.size);
        let mut canvas = self.canvas.take().unwrap_or_else(|| self.canvas(device, picture.size));
        if canvas.shows.as_ref().is_none_or(|shown| !Arc::ptr_eq(shown, picture)) {
            let frame = &picture.frame;
            // At a new size it starts from the picture as it was, stretched.
            let print = old.as_ref().map(|_| Drawing::print());
            let (under, over) = (print.as_ref().unwrap_or(&frame.under), &frame.over);
            let start = under.vertices.len();
            if canvas.holds.as_ref().is_none_or(|held| !Arc::ptr_eq(held, frame)) {
                fill(device, queue, &mut canvas.mesh, &[bytemuck::cast_slice(&frame.mesh)]);
                fill(device, queue, &mut canvas.vertices, &[bytemuck::cast_slice(&under.vertices), bytemuck::cast_slice(&over.vertices)]);
                fill(device, queue, &mut canvas.indices, &[bytemuck::cast_slice(&under.indices), bytemuck::cast_slice(&over.indices)]);
                canvas.holds = print.is_none().then(|| frame.clone());
            }
            // Whose shaders are used, one after the other; none if there are none.
            let shaders: Vec<Option<&Arc<Made>>> = frame.passes.iter().map(|pass| made.iter().find(|made| pass.program.as_ref().is_some_and(|program| Arc::ptr_eq(program, &made.program)))).collect();
            let kit = shaders.iter().flatten().next().map(|made| made.kit.clone());
            canvas.extra = kit.map(|kit| self.extra(device, queue, picture.size, canvas.extra.take(), frame, &kit));
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spotidwid milkdrop") });
            let (last, next) = (canvas.last, 1 - canvas.last);
            let (middle, end) = (under.indices.len() as u32, (under.indices.len() + over.indices.len()) as u32);
            if middle > 0 {
                let mut pass = begin(&mut encoder, &canvas.views[last], wgpu::LoadOp::Load);
                self.paint(&mut pass, &canvas, old.as_ref().map_or(&canvas.groups[next], |old| &old.groups[old.last]), 0..middle, 0);
            }
            let mut pass = begin(&mut encoder, &canvas.views[next], wgpu::LoadOp::Clear(wgpu::Color::BLACK));
            pass.set_vertex_buffer(0, canvas.mesh.slice(..));
            pass.set_index_buffer(self.grid.slice(..), wgpu::IndexFormat::Uint16);
            let corners = (COLUMNS * ROWS * 6) as u32;
            if let Some(extra) = &canvas.extra {
                self.layers(device, &mut pass, extra, &shaders, frame.mix, false, (&canvas.views[last], &canvas.groups[last]), |pass| pass.draw_indexed(0..corners, 0, 0..1));
            } else {
                pass.set_pipeline(&self.bend);
                pass.set_bind_group(0, &canvas.groups[last], &[]);
                pass.draw_indexed(0..corners, 0, 0..1);
            }
            self.paint(&mut pass, &canvas, &canvas.groups[last], middle..end, start as i32);
            drop(pass);
            if let Some(extra) = &canvas.extra {
                extra.blurs.make(device, &mut encoder, &extra.kit, &extra.values, &canvas.views[next]);
                let mut pass = begin(&mut encoder, &extra.done, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
                self.layers(device, &mut pass, extra, &shaders, frame.mix, true, (&canvas.views[next], &canvas.groups[next]), |pass| pass.draw(0..3, 0..1));
            }
            queue.submit([encoder.finish()]);
            (canvas.last, canvas.shows) = (next, Some(picture.clone()));
        }
        self.canvas = Some(canvas);
    }

    fn small(&self, device: &wgpu::Device) -> Small {
        const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spotidwid milkdrop colours"),
            size: wgpu::Extent3d { width: SMALL[0], height: SMALL[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Small {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
            buffer: device.create_buffer(&wgpu::BufferDescriptor { label: Some("spotidwid milkdrop colours"), size: u64::from(SMALL[0] * SMALL[1] * 4), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            pipelines: ["fs_look", "fs_plain"].map(|name| super::milk_shaders::pipeline(device, &self.pipelines, &self.module, ["vs_show", name], &[], FORMAT, None)),
            asked: None,
            waiting: false,
            there: Arc::default(),
        }
    }

    /// Takes the colours of the last copy if it has come, and asks for another when it's time.
    fn look_at(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, seen: &Seen) {
        let mut small = self.small.take().unwrap_or_else(|| self.small(device));
        if small.waiting && small.there.swap(false, Ordering::Acquire) {
            small.waiting = false;
            let colours = pick_colors(&small.buffer.slice(..).get_mapped_range());
            small.buffer.unmap();
            if let Ok(mut seen) = seen.lock() {
                *seen = Some(colours);
            }
        }
        if let Some(canvas) = self.canvas.as_ref().filter(|_| !small.waiting && small.asked.is_none_or(|asked| asked.elapsed() >= LOOK_EVERY)) {
            let (pipeline, picture) = match &canvas.extra {
                Some(extra) => (&small.pipelines[1], &extra.group),
                None => (&small.pipelines[0], &canvas.groups[canvas.last]),
            };
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spotidwid milkdrop colours") });
            let mut pass = begin(&mut encoder, &small.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, picture, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SMALL[0] * 4), rows_per_image: None };
            encoder.copy_texture_to_buffer(small.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &small.buffer, layout }, small.texture.size());
            queue.submit([encoder.finish()]);
            let there = small.there.clone();
            // If it fails there won't be any more, and the colours stay as they are.
            small.buffer.slice(..).map_async(wgpu::MapMode::Read, move |done| there.store(done.is_ok(), Ordering::Release));
            (small.asked, small.waiting) = (Some(Instant::now()), true);
        }
        self.small = Some(small);
    }

    /// One step of a frame with shaders, the first preset's and over it the
    /// second's: bending the picture, or the last changes to it.
    #[allow(clippy::too_many_arguments)]
    fn layers(&self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>, extra: &Extra, shaders: &[Option<&Arc<Made>>], mix: f32, last: bool, (picture, group): (&wgpu::TextureView, &wgpu::BindGroup), draw: impl Fn(&mut wgpu::RenderPass<'_>)) {
        let blurs = extra.blurs.views();
        for (slot, made) in shaders.iter().enumerate() {
            let strength = if slot == 0 { 1.0 } else { f64::from(mix) };
            pass.set_blend_constant(wgpu::Color { r: strength, g: strength, b: strength, a: strength });
            let own = made.and_then(|made| Some((made, if last { made.comp.as_ref() } else { made.warp.as_ref() }?)));
            match own {
                Some((made, pipeline)) => {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &made.bindings(device, &extra.values, slot as u64, picture, &blurs), &[]);
                }
                None => {
                    pass.set_pipeline(if last { &extra.kit.look } else { &extra.kit.bend });
                    pass.set_bind_group(0, group, &[]);
                }
            }
            draw(pass);
        }
    }

    fn paint(&self, pass: &mut wgpu::RenderPass<'_>, canvas: &Canvas, picture: &wgpu::BindGroup, indices: std::ops::Range<u32>, start: i32) {
        pass.set_pipeline(&self.paint);
        pass.set_bind_group(0, picture, &[]);
        pass.set_vertex_buffer(0, canvas.vertices.slice(..));
        pass.set_index_buffer(canvas.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(indices, start, 0..1);
    }
}

/// A picture to draw to and read from.
pub fn target(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("spotidwid milkdrop picture"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// How the corners of the grid are laid out.
pub fn corners() -> [wgpu::VertexBufferLayout<'static>; 1] {
    const FROM: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x4];
    [wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes: &FROM }]
}

pub fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, target: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("spotidwid milkdrop"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("spotidwid milkdrop"), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

/// Copies the parts into a buffer one after the other, in a larger one if they don't fit.
fn fill(device: &wgpu::Device, queue: &wgpu::Queue, room: &mut wgpu::Buffer, parts: &[&[u8]]) {
    let size = parts.iter().map(|part| part.len() as u64).sum::<u64>();
    if room.size() < size {
        *room = buffer(device, size.next_power_of_two(), room.usage());
    }
    let mut at = 0;
    for part in parts {
        queue.write_buffer(room, at, part);
        at += part.len() as u64;
    }
}

/// The grid's triangles. Their long sides go round the middle in every
/// quarter, as in the original, so what flies outwards stays even.
fn grid() -> Vec<u16> {
    let corner = |i: usize, j: usize| (j * (COLUMNS + 1) + i) as u16;
    let cells = (0..ROWS).flat_map(|j| (0..COLUMNS).map(move |i| (i, j)));
    cells
        .flat_map(|(i, j)| {
            let [a, b, c, d] = [corner(i, j), corner(i + 1, j), corner(i, j + 1), corner(i + 1, j + 1)];
            if (i < COLUMNS / 2) == (j < ROWS / 2) { [a, b, c, c, b, d] } else { [a, b, d, a, d, c] }
        })
        .collect()
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("spotidwid milkdrop"), source: wgpu::ShaderSource::Wgsl(include_str!("milk.wgsl").into()) });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spotidwid milkdrop bindings"),
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pipelines = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("spotidwid milkdrop"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = |name: &str, format, blend, stride, attributes: &[wgpu::VertexAttribute]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("spotidwid milkdrop"),
                layout: Some(&pipelines),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(&format!("vs_{name}")),
                    buffers: &[wgpu::VertexBufferLayout { array_stride: stride, step_mode: wgpu::VertexStepMode::Vertex, attributes }][usize::from(stride == 0)..],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(&format!("fs_{name}")),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let indices = grid();
        let grid = buffer(device, indices.len() as u64 * 2, BufferUsages::INDEX);
        queue.write_buffer(&grid, 0, bytemuck::cast_slice(&indices));
        Self {
            bend: pipeline("bend", FORMAT, None, 16, &wgpu::vertex_attr_array![0 => Float32x4]),
            paint: pipeline("paint", FORMAT, over, size_of::<Vertex>() as u64, &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x4]),
            show: pipeline("show", format, over, 0, &[]),
            layout,
            samplers: [wgpu::AddressMode::Repeat, wgpu::AddressMode::ClampToEdge].map(|mode| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("spotidwid milkdrop"),
                    address_mode_u: mode,
                    address_mode_v: mode,
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                })
            }),
            uniforms: buffer(device, size_of::<Uniforms>() as u64, BufferUsages::UNIFORM),
            grid,
            canvas: None,
            idle: 0,
            module,
            pipelines,
            screen: format,
            kit: Arc::default(),
            small: None,
        }
    }

    fn trim(&mut self) {
        self.idle = self.idle.saturating_add(1);
        if self.idle > KEEP_FRAMES {
            self.canvas = None;
            self.small = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::wgpu::naga;

    #[test]
    fn the_shader_is_valid_and_fits_what_is_sent_to_it() {
        let module = naga::front::wgsl::parse_str(include_str!("milk.wgsl")).expect("the shader reads");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("the shader is valid");
        let size = module.types.iter().find_map(|(_, ty)| match ty.inner {
            naga::TypeInner::Struct { span, .. } if ty.name.as_deref() == Some("Uniforms") => Some(span as usize),
            _ => None,
        });
        assert_eq!(size, Some(size_of::<Uniforms>()));
    }

    #[test]
    fn the_grid_covers_the_picture_once() {
        let grid = grid();
        let at = |i: u16| [(i as usize % (COLUMNS + 1)) as f32, (i as usize / (COLUMNS + 1)) as f32];
        let area = |t: &[u16; 3]| {
            let [a, b, c] = t.map(at);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        };
        assert_eq!(grid.as_chunks().0.iter().map(area).sum::<f32>(), (COLUMNS * ROWS) as f32);
    }
}
