//! Draws MilkDrop pictures; `spotidwid_core::milk` works out what is in them.
//!
//! A picture is made from the last one, so there are two and they take turns.
//! For each new one, the last is bent over a grid into the other and everything
//! new is painted on top, in one pass and two draw calls. What a preset's code
//! worked out is only sent here once; the shader fills in the pictures between
//! that and the next. When the window is drawn for another reason, only the
//! last step is done again, putting the picture on the screen.
//!
//! The pictures have a size of their own, whatever the size of the window. They
//! and what is drawn on them are freed soon after MilkDrop is left.
use iced::advanced::graphics::Viewport;
use iced::wgpu;
use iced::widget::shader::{self, Primitive};
use iced::Rectangle;
use spotidwid_core::milk::draw::{Drawing, Vertex, COLUMNS, ROWS};
use spotidwid_core::milk::show::{Frame, Picture};
use std::sync::Arc;

/// Fine steps, as on a fast screen each picture fades and adds very little.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Frames the pictures are kept without being drawn.
const KEEP_FRAMES: u8 = 8;

/// A picture on its way to the screen.
#[derive(Debug, Clone)]
pub struct Shot {
    /// None before the first.
    pub picture: Option<Arc<Picture>>,
    /// How round its corners are.
    pub radius: f32,
    /// How much of it there is over what is behind it, from 0 to 1.
    pub strength: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    look: [[f32; 4]; 7],
    place: [f32; 4],
    step: [f32; 4],
}

impl Primitive for Shot {
    type Pipeline = Pipeline;

    fn prepare(&self, pipeline: &mut Pipeline, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        let Some(picture) = &self.picture else { return };
        let [width, height, radius] = [bounds.width, bounds.height, self.radius].map(|v| v * viewport.scale_factor());
        let place = [width, height, radius, self.strength];
        let step = [picture.share, picture.along, picture.decay, 0.0];
        queue.write_buffer(&pipeline.uniforms, 0, bytemuck::bytes_of(&Uniforms { look: picture.look, place, step }));
        pipeline.idle = 0;
        pipeline.advance(device, queue, picture);
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(canvas) = pipeline.canvas.as_ref().filter(|_| self.picture.is_some()) {
            pass.set_pipeline(&pipeline.show);
            pass.set_bind_group(0, &canvas.groups[canvas.last], &[]);
            pass.draw(0..3, 0..1);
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
}

impl Pipeline {
    fn canvas(&self, device: &wgpu::Device, size: [u32; 2]) -> Canvas {
        let views = [0, 1].map(|_| {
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
        });
        let groups = [0, 1].map(|i: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spotidwid milkdrop bindings"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[i]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.samplers[0]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.samplers[1]) },
                ],
            })
        });
        let room = |size, usage| buffer(device, size, usage);
        let (mesh, vertices, indices) = (room(1 << 14, wgpu::BufferUsages::VERTEX), room(1 << 16, wgpu::BufferUsages::VERTEX), room(1 << 14, wgpu::BufferUsages::INDEX));
        Canvas { size, views, groups, last: 0, shows: None, holds: None, mesh, vertices, indices }
    }

    /// Makes the next picture, unless it's there already: as each is made from
    /// the one before, that has to happen exactly once.
    fn advance(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, picture: &Arc<Picture>) {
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
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("spotidwid milkdrop") });
            let (last, next) = (canvas.last, 1 - canvas.last);
            let (middle, end) = (under.indices.len() as u32, (under.indices.len() + over.indices.len()) as u32);
            if middle > 0 {
                let mut pass = begin(&mut encoder, &canvas.views[last], wgpu::LoadOp::Load);
                self.paint(&mut pass, &canvas, old.as_ref().map_or(&canvas.groups[next], |old| &old.groups[old.last]), 0..middle, 0);
            }
            let mut pass = begin(&mut encoder, &canvas.views[next], wgpu::LoadOp::Clear(wgpu::Color::BLACK));
            pass.set_pipeline(&self.bend);
            pass.set_bind_group(0, &canvas.groups[last], &[]);
            pass.set_vertex_buffer(0, canvas.mesh.slice(..));
            pass.set_index_buffer(self.grid.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..(COLUMNS * ROWS * 6) as u32, 0, 0..1);
            self.paint(&mut pass, &canvas, &canvas.groups[last], middle..end, start as i32);
            drop(pass);
            queue.submit([encoder.finish()]);
            (canvas.last, canvas.shows) = (next, Some(picture.clone()));
        }
        self.canvas = Some(canvas);
    }

    fn paint(&self, pass: &mut wgpu::RenderPass<'_>, canvas: &Canvas, picture: &wgpu::BindGroup, indices: std::ops::Range<u32>, start: i32) {
        pass.set_pipeline(&self.paint);
        pass.set_bind_group(0, picture, &[]);
        pass.set_vertex_buffer(0, canvas.vertices.slice(..));
        pass.set_index_buffer(canvas.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(indices, start, 0..1);
    }
}

fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, target: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'a> {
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
        }
    }

    fn trim(&mut self) {
        self.idle = self.idle.saturating_add(1);
        if self.idle > KEEP_FRAMES {
            self.canvas = None;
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
