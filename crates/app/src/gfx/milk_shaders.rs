//! What MilkDrop presets with pixel shaders of their own need on the graphics
//! card: those shaders, noise to read, and blurred copies of the picture.
//!
//! All of it is made on a thread of its own when such a preset comes, as that
//! can take a while; the one before goes on until then. It's gone with the last
//! such preset. Shaders come from anywhere, so whatever is wrong with one, or
//! too much for the graphics card's driver, only means that it isn't used.
use super::milk::{corners, target, FORMAT};
use iced::futures::executor::block_on;
use iced::wgpu;
use spotidwid_core::milk::shader::{Shader, SIDES, SOLID, VALUES};
use spotidwid_core::milk::{Preset, Program};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

/// How far apart the values of two passes are in their buffer. Any graphics card can do this.
pub const APART: u64 = (size_of::<[[f32; 4]; VALUES]>() as u64).next_multiple_of(256);

/// The shaders of one preset, being made.
#[derive(Debug)]
pub struct Order {
    preset: Preset,
    begun: AtomicBool,
    /// None if they don't work.
    done: OnceLock<Option<Arc<Made>>>,
}

/// The shaders of one preset, ready to draw with.
#[derive(Debug)]
pub struct Made {
    pub program: Arc<Program>,
    pub kit: Arc<Kit>,
    pub warp: Option<wgpu::RenderPipeline>,
    pub comp: Option<wgpu::RenderPipeline>,
    /// The noises that are read, by their place in `shader::TEXTURES`.
    noise: Vec<Option<wgpu::TextureView>>,
}

/// What the drawing of plain presets has, for the thread to work with.
#[derive(Clone)]
pub struct Workshop {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// `milk.wgsl`, and how its bindings are laid out.
    pub module: wgpu::ShaderModule,
    pub layout: wgpu::PipelineLayout,
    pub screen: wgpu::TextureFormat,
    /// Shared by all presets while there are any.
    pub kit: Arc<Mutex<Weak<Kit>>>,
}

impl Order {
    /// None if the preset has no shaders, or ones that can't work here.
    pub fn new(preset: &Preset) -> Option<Arc<Self>> {
        (preset.has_shaders() && !preset.simplified()).then(|| Arc::new(Self { preset: preset.clone(), begun: AtomicBool::new(false), done: OnceLock::new() }))
    }

    pub fn preset(&self) -> &Preset {
        &self.preset
    }

    /// None while they are being made.
    pub fn done(&self) -> Option<&Option<Arc<Made>>> {
        self.done.get()
    }

    /// Starts to make them, unless that's done.
    pub fn begin(self: &Arc<Self>, workshop: impl FnOnce() -> Workshop) {
        if self.begun.swap(true, Ordering::Relaxed) {
            return;
        }
        let (order, workshop) = (self.clone(), workshop());
        // Drivers' compilers go deep.
        let thread = std::thread::Builder::new().name("milkdrop shaders".into()).stack_size(16 << 20);
        let started = thread.spawn(move || {
            let made = catch_unwind(AssertUnwindSafe(|| Made::new(&order.preset, &workshop))).unwrap_or_else(|_| Err("it panicked".into()));
            let made = made.map_err(|e| log::info!("MilkDrop preset without its shaders: {e}")).ok();
            order.done.set(made.map(Arc::new)).ok();
        });
        if started.is_err() {
            self.done.set(None).ok();
        }
    }
}

/// Does something to the device that may go wrong. Nobody else may do so at the
/// same time, or they'd hear of each other's errors.
fn careful<T>(device: &wgpu::Device, work: impl FnOnce() -> T) -> Result<T, String> {
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let filters = [wgpu::ErrorFilter::OutOfMemory, wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::Validation];
    filters.into_iter().for_each(|filter| device.push_error_scope(filter));
    let done = catch_unwind(AssertUnwindSafe(work));
    let errors = filters.map(|_| block_on(device.pop_error_scope()));
    match errors.into_iter().flatten().next() {
        Some(error) => Err(error.to_string()),
        None => done.map_err(|_| "it panicked".into()),
    }
}

impl Made {
    fn new(preset: &Preset, workshop: &Workshop) -> Result<Self, String> {
        let program = Arc::new(Program::new(preset)?);
        if program.cost() > Program::MOST {
            return Err(format!("at {:.0} it costs too much", program.cost()));
        }
        let device = &workshop.device;
        let kit = {
            let mut shared = workshop.kit.lock().unwrap_or_else(PoisonError::into_inner);
            match shared.upgrade() {
                Some(kit) => kit,
                None => {
                    let kit = Arc::new(careful(device, || Kit::new(workshop))?);
                    *shared = Arc::downgrade(&kit);
                    kit
                }
            }
        };
        let make = |shader: &Option<Shader>, corners: &[wgpu::VertexBufferLayout]| {
            let Some(shader) = shader else { return Ok(None) };
            careful(device, || {
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("milkdrop preset"), source: wgpu::ShaderSource::Wgsl(shader.code.as_str().into()) });
                pipeline(device, &kit.pipelines, &module, ["vs", "fs"], corners, FORMAT, Some(MIX))
            })
            .map(Some)
        };
        let (warp, comp) = (make(&program.warp, &corners())?, make(&program.comp, &[])?);
        let noise = careful(device, || (0..SIDES.len()).map(|i| (SIDES[i] > 0 && program.textures() >> i & 1 == 1).then(|| noise(workshop, i))).collect())?;
        Ok(Self { warp, comp, noise, kit, program })
    }

    /// What a pass of it reads: `picture`, the blurs there are, and its noises.
    /// Its values are the `slot`th in `values`.
    pub fn bindings(&self, device: &wgpu::Device, values: &wgpu::Buffer, slot: u64, picture: &wgpu::TextureView, blurs: &[&wgpu::TextureView]) -> wgpu::BindGroup {
        self.kit.bindings(device, values, slot, picture, |i| match i {
            1..=3 => blurs.get(i - 1).copied(),
            _ => self.noise[i].as_ref(),
        })
    }
}

/// What all presets with shaders use.
#[derive(Debug)]
pub struct Kit {
    layout: wgpu::BindGroupLayout,
    pipelines: wgpu::PipelineLayout,
    /// In the order of the bindings: round at the edges or not, blended, then not.
    samplers: [wgpu::Sampler; 4],
    /// Bound where nothing is read: a flat one and a solid one.
    blank: [wgpu::TextureView; 2],
    /// The two steps of a blur.
    pub blur: [wgpu::RenderPipeline; 2],
    /// `bend` and `show` for presets without a shader for that, over what the other preset drew.
    pub bend: wgpu::RenderPipeline,
    pub look: wgpu::RenderPipeline,
    /// Puts a finished picture on the screen.
    pub put: wgpu::RenderPipeline,
}

/// The second preset goes over the first, as strong as the pass is told to.
const MIX: wgpu::BlendState = {
    let part = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, operation: wgpu::BlendOperation::Add };
    wgpu::BlendState { color: part, alpha: part }
};

impl Kit {
    fn new(workshop: &Workshop) -> Self {
        let device = &workshop.device;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let mut entries = vec![entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None })];
        entries.extend((0..SIDES.len()).map(|i| {
            let view_dimension = if i < SOLID { wgpu::TextureViewDimension::D2 } else { wgpu::TextureViewDimension::D3 };
            entry(1 + i as u32, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false })
        }));
        entries.extend((11..15).map(|i| entry(i, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("milkdrop shaders"), entries: &entries });
        let pipelines = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("milkdrop shaders"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let blurs = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("milkdrop blur"), source: wgpu::ShaderSource::Wgsl(include_str!("milk_blur.wgsl").into()) });
        let sampler = |(mode, filter)| {
            let descriptor = wgpu::SamplerDescriptor { label: Some("milkdrop shaders"), address_mode_u: mode, address_mode_v: mode, address_mode_w: mode, mag_filter: filter, min_filter: filter, ..Default::default() };
            device.create_sampler(&descriptor)
        };
        let (round, stop) = (wgpu::AddressMode::Repeat, wgpu::AddressMode::ClampToEdge);
        let plain = |names, corners: &[wgpu::VertexBufferLayout], format, blend| pipeline(device, &workshop.layout, &workshop.module, names, corners, format, Some(blend));
        Self {
            samplers: [(round, wgpu::FilterMode::Linear), (stop, wgpu::FilterMode::Linear), (round, wgpu::FilterMode::Nearest), (stop, wgpu::FilterMode::Nearest)].map(sampler),
            blank: [false, true].map(|solid| filled(workshop, 1, solid, &[0; 4])),
            blur: ["fs_across", "fs_down"].map(|name| pipeline(device, &pipelines, &blurs, ["vs_blur", name], &[], FORMAT, None)),
            bend: plain(["vs_bend", "fs_bend"], &corners(), FORMAT, MIX),
            look: plain(["vs_show", "fs_look"], &[], FORMAT, MIX),
            put: plain(["vs_show", "fs_put"], &[], workshop.screen, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            layout,
            pipelines,
        }
    }

    fn bindings<'a>(&'a self, device: &wgpu::Device, values: &wgpu::Buffer, slot: u64, picture: &'a wgpu::TextureView, others: impl Fn(usize) -> Option<&'a wgpu::TextureView>) -> wgpu::BindGroup {
        let size = wgpu::BufferSize::new(size_of::<[[f32; 4]; VALUES]>() as u64);
        let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: values, offset: slot * APART, size }) }];
        entries.extend((0..SIDES.len()).map(|i| {
            let view = if i == 0 { picture } else { others(i).unwrap_or(&self.blank[usize::from(i >= SOLID)]) };
            wgpu::BindGroupEntry { binding: 1 + i as u32, resource: wgpu::BindingResource::TextureView(view) }
        }));
        entries.extend(self.samplers.iter().zip(11..).map(|(sampler, binding)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(sampler) }));
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("milkdrop shaders"), layout: &self.layout, entries: &entries })
    }
}

pub fn pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, [vertex, fragment]: [&str; 2], buffers: &[wgpu::VertexBufferLayout], format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("milkdrop shaders"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some(vertex), buffers, compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState { module, entry_point: Some(fragment), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

/// Smaller and smaller copies of the picture, each blurred from the one before.
pub struct Blurs {
    /// Halfway there, and done.
    levels: Vec<[wgpu::TextureView; 2]>,
}

impl Blurs {
    pub fn new(device: &wgpu::Device, size: [u32; 2], count: usize) -> Self {
        let side = |level: usize| size.map(|side| (side >> (level + 1)).max(16));
        Self { levels: (0..count).map(|level| [(); 2].map(|()| target(device, side(level)))).collect() }
    }

    pub fn count(&self) -> usize {
        self.levels.len()
    }

    pub fn views(&self) -> Vec<&wgpu::TextureView> {
        self.levels.iter().map(|[_, done]| done).collect()
    }

    pub fn make(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, kit: &Kit, values: &wgpu::Buffer, picture: &wgpu::TextureView) {
        let mut from = picture;
        for (level, [halfway, done]) in self.levels.iter().enumerate() {
            for (pipeline, to) in kit.blur.iter().zip([halfway, done]) {
                let bindings = kit.bindings(device, values, 0, from, |_| None);
                let mut pass = super::milk::begin(encoder, to, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &bindings, &[]);
                // Which three corners they are says which blur it is.
                let first = level as u32 * 3;
                pass.draw(first..first + 3, 0..1);
                from = to;
            }
        }
    }
}

/// A texture with these colours, a square or a cube.
fn filled(workshop: &Workshop, side: u32, solid: bool, colors: &[u8]) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: side, height: side, depth_or_array_layers: if solid { side } else { 1 } };
    let texture = workshop.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("milkdrop noise"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: if solid { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    workshop.queue.write_texture(texture.as_image_copy(), colors, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: Some(side) }, size);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The noise at this place in `shader::TEXTURES`.
fn noise(workshop: &Workshop, which: usize) -> wgpu::TextureView {
    let zoom = match which {
        5 | 9 => 4,
        6 => 8,
        _ => 1,
    };
    let (side, solid) = (SIDES[which], which >= SOLID);
    filled(workshop, side, solid, &grain(side as usize, zoom, solid))
}

/// Random colours, one every `zoom` pixels and soft slopes in between. They go
/// round at the edges.
fn grain(side: usize, zoom: usize, solid: bool) -> Vec<u8> {
    let few = side / zoom;
    let mut dice = 0x9E37_79B9_7F4A_7C15_u64 ^ (side * 64 + zoom) as u64;
    let mut roll = || {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 40 & 0xFF) as f32
    };
    let mut sizes = [few, few, if solid { few } else { 1 }];
    let mut colors: Vec<[f32; 4]> = (0..sizes.iter().product()).map(|_| std::array::from_fn(|_| roll())).collect();
    for axis in (0..if solid { 3 } else { 2 }).filter(|_| zoom > 1) {
        // How far apart two neighbours along this axis are.
        let step: usize = sizes[..axis].iter().product();
        let old = std::mem::take(&mut colors);
        sizes[axis] = side;
        colors = (0..sizes.iter().product())
            .map(|i: usize| {
                let (before, at, after) = (i % step, i / step % side, i / (step * side));
                let t = (at % zoom) as f32 / zoom as f32;
                let near = |k: usize| old[after * step * few + (at / zoom + few + k - 1) % few * step + before];
                let [a, b, c, d] = [near(0), near(1), near(2), near(3)];
                std::array::from_fn(|k| {
                    let (p, q) = (d[k] - c[k] - a[k] + b[k], c[k] - a[k]);
                    ((p * t + (a[k] - b[k] - p)) * t + q) * t + b[k]
                })
            })
            .collect();
    }
    colors.into_iter().flatten().map(|v| v.clamp(0.0, 255.0) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::wgpu::naga;

    #[test]
    fn the_blur_is_valid_and_reads_the_same_values() {
        let module = naga::front::wgsl::parse_str(include_str!("milk_blur.wgsl")).expect("the shader reads");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("the shader is valid");
    }

    #[test]
    fn noise_is_soft_where_it_should_be_and_has_no_seams() {
        let jump = |side: usize, zoom, solid| {
            let colors = grain(side, zoom, solid);
            assert_eq!(colors.len(), side.pow(if solid { 3 } else { 2 }) * 4);
            let (inside, seam): (Vec<_>, Vec<_>) = (0..side * side).map(|i| (i % side, colors[i * 4].abs_diff(colors[(i / side * side + (i + 1) % side) * 4]) as f32)).partition(|(x, _)| x + 1 < side);
            [inside, seam].map(|all| all.iter().map(|(_, d)| d).sum::<f32>() / all.len() as f32)
        };
        let ([fine, fine_seam], [soft, soft_seam], [solid, solid_seam]) = (jump(256, 1, false), jump(256, 8, false), jump(32, 4, true));
        assert!((70.0..100.0).contains(&fine) && fine_seam > 60.0 && soft < 20.0 && soft_seam < 25.0, "{fine} {fine_seam} {soft} {soft_seam}");
        assert!(solid < 35.0 && solid_seam < 45.0, "{solid} {solid_seam}");
    }
}

/// Draws presets without a window, to look at and to measure.
#[cfg(test)]
mod studio {
    use super::super::milk::{Pipeline, Shot};
    use super::*;
    use iced::advanced::graphics::Viewport;
    use iced::widget::shader::{Pipeline as _, Primitive};
    use iced::{Rectangle, Size};
    use spotidwid_core::milk::{Show, Sound};
    use std::time::Instant;

    const SCREEN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    struct Studio {
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipeline: Pipeline,
        size: [u32; 2],
    }

    impl Studio {
        fn new(size: [u32; 2]) -> Self {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
            let adapter = block_on(instance.request_adapter(&Default::default())).expect("a graphics card, or something like it");
            println!("{:?}", adapter.get_info());
            let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
            let pipeline = Pipeline::new(&device, &queue, SCREEN);
            Self { device, queue, pipeline, size }
        }

        /// Seconds it took to make a preset's shaders, and the shaders if they work.
        fn make(&self, preset: &Preset) -> (f64, Option<Arc<Made>>) {
            let start = Instant::now();
            let Some(order) = Order::new(preset) else { return (0.0, None) };
            order.begin(|| self.pipeline.workshop(&self.device, &self.queue));
            while order.done().is_none() {
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            (start.elapsed().as_secs_f64(), order.done().unwrap().clone())
        }

        fn draw(&mut self, shot: &Shot) -> wgpu::Texture {
            let [width, height] = self.size;
            let bounds = Rectangle::with_size(Size::new(width as f32, height as f32));
            shot.prepare(&mut self.pipeline, &self.device, &self.queue, &bounds, &Viewport::with_physical_size(Size::new(width, height), 1.0));
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
            let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
            let texture = self.device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: SCREEN, usage, view_formats: &[] });
            let mut encoder = self.device.create_command_encoder(&Default::default());
            shot.draw(&self.pipeline, &mut super::super::milk::begin(&mut encoder, &texture.create_view(&Default::default()), wgpu::LoadOp::Clear(wgpu::Color::BLACK)));
            self.queue.submit([encoder.finish()]);
            texture
        }

        fn read(&self, texture: &wgpu::Texture) -> image::RgbaImage {
            let [width, height] = self.size;
            let row = (width * 4).next_multiple_of(256);
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
            encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, texture.size());
            self.queue.submit([encoder.finish()]);
            buffer.map_async(wgpu::MapMode::Read, .., |done| done.unwrap());
            self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let bytes = buffer.get_mapped_range(..);
            image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(std::array::from_fn(|i| bytes[(y * row + x * 4) as usize + i])))
        }

        /// Plays a preset for some frames, and gives back the last picture, how
        /// long the processor took to work out a frame, to order it drawn, and in all.
        fn play(&mut self, preset: &Preset, made: Option<Arc<Made>>, frames: usize) -> (image::RgbaImage, [f64; 3]) {
            let given = |name: &str, usual: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual);
            let (seed, kick) = (given("MILK_SEED", 7.0), given("MILK_KICK", 0.8));
            let mut show = Show::new(preset, seed as u64);
            if let Some(made) = &made {
                show.dress(made.program.clone());
            }
            let (mut spent, mut ordered, start) = (0.0, 0.0, Instant::now());
            let mut texture = None;
            for i in 0..frames {
                let beat = 1.0 + kick * (-((i % 15) as f32) / 4.0).exp();
                let wave: Vec<f32> = (0..576).map(|k| ((k + i * 1470) as f32 * 0.031).sin() * 0.3 * beat + ((k + i * 1470) as f32 * 0.171).sin() * 0.12).collect();
                let began = Instant::now();
                let picture = show.step(1.0 / 30.0, self.size, Some(&Sound { energy: [beat, 1.0 + (beat - 1.0) * (kick - 0.8).max(0.0) * 0.5, 1.1], energy_att: [1.0 + beat * 0.1; 3], wave: &wave }));
                spent += began.elapsed().as_secs_f64();
                let shot = Shot { picture: picture.map(Arc::new), radius: 0.0, strength: 1.0, spot: crate::gfx::milk::Spot::Page, made: made.iter().cloned().collect(), order: None, seen: None };
                let began = Instant::now();
                texture = Some(self.draw(&shot));
                ordered += began.elapsed().as_secs_f64();
                self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            (self.read(&texture.unwrap()), [spent / frames as f64, ordered / frames as f64, start.elapsed().as_secs_f64()])
        }
    }

    #[test]
    #[ignore = "needs something to draw with"]
    fn what_does_not_work_and_a_new_size_do_no_harm() {
        let mut studio = Studio::new([128, 96]);
        let preset = |body: &str| Preset::read(format!("[preset00]\nob_size=0.2\nob_a=1\nob_r=1\ncomp_1=`shader_body {{ {body} }}").as_bytes()).unwrap();
        let heavy = "for (int i = 0; i < 500; i++) ret += GetPixel(uv*i);";
        for body in ["ret = nobody;", "ret = 1000/0;", heavy] {
            assert!(studio.make(&preset(body)).1.is_none(), "{body}");
        }
        let (green, plain) = (preset("ret = GetPixel(uv).yxz + GetBlur3(uv)*0;"), preset(""));
        let made = studio.make(&green).1.unwrap();
        let mut show = Show::new(&green, 1);
        show.dress(made.program.clone());
        let corner = |studio: &mut Studio, show: &mut Show, size| {
            studio.size = size;
            let picture = show.step(1.0 / 30.0, size, None).map(Arc::new);
            let texture = studio.draw(&Shot { picture, radius: 0.0, strength: 1.0, spot: crate::gfx::milk::Spot::Page, made: vec![made.clone()], order: None, seen: None });
            let [r, g, ..] = studio.read(&texture).get_pixel(3, 3).0;
            [r, g].map(|v| v / 64)
        };
        assert_eq!([[128, 96], [96, 128], [128, 96]].map(|size| corner(&mut studio, &mut show, size)), [[0, 3]; 3]);
        // Red comes back as the one without shaders takes over.
        show.change(&plain);
        let colors: Vec<_> = (0..80).map(|_| corner(&mut studio, &mut show, [128, 96])).collect();
        assert!(colors[0] == [0, 3] && colors[79] == [3, 0] && colors.contains(&[1, 2]), "{colors:?}");
    }

    /// `MILK_PRESETS` is a folder (looked through a little: every `MILK_EVERY`th
    /// file) and `MILK_OUT` one for the pictures.
    #[test]
    #[ignore = "needs a folder of presets and something to draw with"]
    fn pictures_of_presets() {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let (every, frames) = (var("MILK_EVERY").parse().unwrap_or(1), var("MILK_FRAMES").parse().unwrap_or(150));
        let size = var("MILK_SIZE").parse().unwrap_or(512);
        let mut studio = Studio::new([size, size * 9 / 16]);
        let (mut folders, mut files) = (vec![std::path::PathBuf::from(var("MILK_PRESETS"))], Vec::new());
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()) {
                if path.is_dir() { folders.push(path) } else { files.push(path) }
            }
        }
        files.sort();
        for path in files.iter().step_by(every) {
            let Some(preset) = Preset::read(&std::fs::read(path).unwrap()).filter(|preset| preset.has_shaders() && !preset.simplified()) else { continue };
            let (making, made) = studio.make(&preset);
            let cost = made.as_ref().map_or(0.0, |made| made.program.cost());
            let works = made.is_some();
            let (picture, [step, order, all]) = studio.play(&preset, made, frames);
            let levels: Vec<f32> = picture.pixels().map(|p| (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 765.0).collect();
            let mean = levels.iter().sum::<f32>() / levels.len() as f32;
            let spread = (levels.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / levels.len() as f32).sqrt();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            println!("mean {mean:.3} spread {spread:.3} cost {cost:.0} made in {:.1} ms, step {:.2} + {:.2} ms, all {all:.1} s{} | {name}", making * 1e3, step * 1e3, order * 1e3, if works { "" } else { " WITHOUT" });
            picture.save(std::path::Path::new(&var("MILK_OUT")).join(format!("{}.png", name.replace('/', "_")))).unwrap();
        }
    }
}
