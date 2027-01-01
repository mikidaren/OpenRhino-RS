mod detail;
use super::emission;
use super::packed_stream::packed_rows;
use super::field::{self, SIDE};
use wasm_bindgen::prelude::*;
use wgpu::{util::DeviceExt, *};
mod fixtures;
mod instances;

#[wasm_bindgen]
pub struct Renderer {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    frame: Buffer,
    atmosphere: Buffer,
    emitters: Buffer,
    detail: detail::Detail,
    fixtures: fixtures::Fixtures,
    view: Vec<BindGroup>,
    images: Vec<BindGroup>,
    field: Texture,
    light_matrix: Option<[f32; 16]>,
    shadow: TextureView,
    shadow_size: u32,
    shadows_enabled: bool,
    sky_texture: Option<Texture>,
    environment_views: Option<(TextureView, TextureView)>,
    z: TextureView,
    sky: RenderPipeline,
    opaque: RenderPipeline,
    glass: RenderPipeline,
    sun: RenderPipeline,
    accumulate: RenderPipeline,
    present: RenderPipeline,
    history: History,
    panes: Option<(super::glass::Panes, Buffer)>,
    mesh: Option<Buffer>,
    draws: Option<instances::Draws>,
    proxy: bool,
    solid: u32,
    count: u32,
}
struct History {
    sample: TextureView,
    average: TextureView,
    read_sample: BindGroup,
    read_average: BindGroup,
}
fn history(
    d: &Device,
    format: TextureFormat,
    frame: &Buffer,
    pipes: [&RenderPipeline; 2],
    w: u32,
    h: u32,
) -> History {
    let make = |pipe: &RenderPipeline| {
        let image = texture(
            d,
            w,
            h,
            format,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&image),
                },
            ],
        });
        (image, bind)
    };
    let (sample, read_sample) = make(pipes[0]);
    let (average, read_average) = make(pipes[1]);
    History {
        sample,
        average,
        read_sample,
        read_average,
    }
}
fn texture(d: &Device, w: u32, h: u32, format: TextureFormat, usage: TextureUsages) -> Texture {
    d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
const DEPTH: TextureFormat = TextureFormat::Depth24Plus;
fn depth(d: &Device, w: u32, h: u32) -> TextureView {
    texture(
        d,
        w,
        h,
        DEPTH,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
    )
    .create_view(&Default::default())
}
fn pipeline(
    d: &Device,
    shader: &ShaderModule,
    vs: &str,
    fs: &str,
    format: TextureFormat,
    blend: bool,
) -> RenderPipeline {
    let buffers = [VertexBufferLayout {
        array_stride: 88,
        step_mode: VertexStepMode::Vertex,
        attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x4,3=>Float32x2,4=>Float32x3,5=>Float32x3,6=>Float32x4],
    }, VertexBufferLayout {
        array_stride: 64,
        step_mode: VertexStepMode::Instance,
        attributes: &vertex_attr_array![7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4],
    }];
    let targets = [Some(ColorTargetState {
        format,
        blend: blend.then_some(BlendState::ALPHA_BLENDING),
        write_mask: ColorWrites::ALL,
    })];
    d.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(vs),
        layout: None,
        vertex: VertexState {
            module: shader,
            entry_point: Some(vs),
            buffers: if vs == "sky" { &[] } else { &buffers },
            compilation_options: Default::default(),
        },
        primitive: PrimitiveState::default(),
        multisample: Default::default(),
        multiview: None,
        cache: None,
        depth_stencil: (fs != "resolve" && fs != "present").then_some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: !blend && vs != "sky",
            depth_compare: CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: if vs == "depth" {
                DepthBiasState {
                    constant: 2,
                    slope_scale: 2.,
                    clamp: 0.,
                }
            } else {
                Default::default()
            },
        }),
        fragment: (!fs.is_empty()).then_some(FragmentState {
            module: shader,
            entry_point: Some(fs),
            targets: if vs == "depth" { &[] } else { &targets },
            compilation_options: Default::default(),
        }),
    })
}
#[wasm_bindgen]
pub async fn open(canvas: web_sys::HtmlCanvasElement, webgpu: bool) -> Result<Renderer, JsValue> {
    std::panic::set_hook(Box::new(|e| {
        web_sys::console::error_1(&e.to_string().into())
    }));
    let instance = Instance::new(&InstanceDescriptor {
        backends: if webgpu {
            Backends::BROWSER_WEBGPU
        } else {
            Backends::GL
        },
        ..Default::default()
    });
    let surface = instance
        .create_surface(SurfaceTarget::Canvas(canvas))
        .map_err(|e| e.to_string())?;
    let adapter = instance
        .request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .ok_or("WebGPU / WebGL2 unavailable")?;
    let (device, queue) = adapter
        .request_device(
            &DeviceDescriptor {
                // Every pass writes a single color target, including accumulation.
                required_limits: Limits {
                    max_color_attachments: 1,
                    ..Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
                },
                ..Default::default()
            },
            None,
        )
        .await
        .map_err(|e| e.to_string())?;
    let config = surface
        .get_default_config(&adapter, 1, 1)
        .ok_or("No surface format")?;
    surface.configure(&device, &config);
    let shader = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(super::SHADER.into()),
    });
    let sky = pipeline(&device, &shader, "sky", "background", config.format, false);
    let opaque = pipeline(&device, &shader, "model", "shade", config.format, false);
    let glass = pipeline(&device, &shader, "model", "shade", config.format, true);
    let sun = pipeline(&device, &shader, "depth", "depthMask", config.format, false);
    let frame = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 288,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let view = [&sky, &opaque, &glass, &sun]
        .iter()
        .map(|p| {
            device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &p.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                }],
            })
        })
        .collect();
    let fixtures = fixtures::Fixtures::new(&device, [&opaque, &glass], 1);
    fixtures.write(&queue, &[]);
    let z = depth(&device, 1, 1);
    let shadow_size = 2048.min(device.limits().max_texture_dimension_2d);
    let shadow = depth(&device, shadow_size, shadow_size);
    let accumulate = pipeline(&device, &shader, "sky", "resolve", config.format, true);
    let present = pipeline(&device, &shader, "sky", "present", config.format, false);
    let history = history(
        &device,
        config.format,
        &frame,
        [&accumulate, &present],
        1,
        1,
    );
    let field = device.create_texture(&TextureDescriptor {
        label: Some("Local surface field"),
        size: Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: SIDE as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let atmosphere = device.create_buffer(&BufferDescriptor {
        label: Some("White balance, sun and aerial perspective"),
        size: 48,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let emitters = device.create_buffer(&BufferDescriptor {
        label: Some("Emissive surface patches"),
        size: (emission::FLOATS * 4) as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut r = Renderer {
        emitters,
        detail: detail::Detail::new(&device, &queue, [&opaque, &glass], &[]),
        atmosphere,
        field,
        light_matrix: None,
        accumulate,
        present,
        history,
        surface,
        config,
        device,
        queue,
        frame,
        view,
        images: vec![],
        shadow,
        shadow_size,
        shadows_enabled: true,
        sky_texture: None,
        environment_views: None,
        z,
        sky,
        opaque,
        glass,
        sun,
        panes: None,
        fixtures,
        mesh: None,
        draws: None,
        proxy: false,
        solid: 0,
        count: 0,
    };
    r.environment(1, 1, &[78, 87, 98, 255], &[], 0);
    Ok(r)
}
fn clear(view: &TextureView) -> Option<RenderPassDepthStencilAttachment<'_>> {
    Some(RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Clear(1.),
            store: StoreOp::Store,
        }),
        stencil_ops: None,
    })
}
#[wasm_bindgen]
impl Renderer {
    pub fn set_fixtures(&mut self, rows: &[f32]) {
        let count = (rows.len() / 16).max(1) as u32;
        if self.fixtures.count() != count {
            self.fixtures = fixtures::Fixtures::new(&self.device, [&self.opaque, &self.glass], count);
        }
        self.fixtures.write(&self.queue, rows);
    }
    pub fn finish_maps(&mut self, pixels: &[u8]) {
        self.detail = detail::Detail::new(&self.device, &self.queue, [&self.opaque, &self.glass], pixels);
    }
    pub fn finish_gains(&self, gains: &[u8]) {
        self.detail.update(&self.queue, gains);
    }
    pub fn grade(&self, settings: &[f32]) {
        let mut values = [0_f32; 12];
        values[..settings.len()].copy_from_slice(settings);
        self.queue.write_buffer(&self.atmosphere, 0, bytemuck::cast_slice(&values));
    }

    pub fn environment(&mut self, width: u32, height: u32, pixels: &[u8], atlas: &[u8], asset_base: u32) {
        self.queue.write_buffer(&self.frame, 276, bytemuck::bytes_of(&(asset_base as f32)));
        self.upload_sky(width, height, pixels);
        let d = &self.device;
        let (side, layers, bytes) = if atlas.is_empty() {
            (1, 1, &[255u8; 4][..])
        } else {
            (super::FINISH_SIDE as u32, (atlas.len() / super::FINISH_BYTES) as u32, atlas)
        };
        let finishes = d.create_texture(&TextureDescriptor {
            label: Some("Architectural finish layers"),
            size: Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: crate::finish_capacity(layers),
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            finishes.as_image_copy(),
            bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 4),
                rows_per_image: Some(side),
            },
            Extent3d { depth_or_array_layers: layers, ..finishes.size() },
        );
        let swatches = finishes.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        });
        let image = self.sky_texture.as_ref().unwrap().create_view(&Default::default());
        self.environment_views = Some((image, swatches));
        self.light_matrix = None;
        self.bind_environment();
    }
    /// Update only the equirectangular sky and its integrated irradiance.
    /// Same-size animation frames reuse the GPU texture and bind groups;
    /// resizing replaces only the sky view, never finishes or shadow depth.
    pub fn sky_environment(&mut self, width: u32, height: u32, pixels: &[u8]) -> Result<(), JsValue> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > limit || height > limit
            || (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) != Some(pixels.len())
        {
            return Err(JsValue::from_str("Invalid sky texture dimensions"));
        }
        if self.upload_sky(width, height, pixels) {
            let (image, _) = self.environment_views.as_mut().expect("initial environment");
            *image = self.sky_texture.as_ref().unwrap().create_view(&Default::default());
            self.bind_environment();
        }
        Ok(())
    }

    fn upload_sky(&mut self, width: u32, height: u32, pixels: &[u8]) -> bool {
        let sky = super::skylight(width as usize, height as usize, pixels);
        self.queue.write_buffer(&self.frame, 240, bytemuck::cast_slice(&sky));
        let resized = self.sky_texture.as_ref().is_none_or(|t| t.width() != width || t.height() != height);
        if resized {
            self.sky_texture = Some(texture(
                &self.device, width, height, TextureFormat::Rgba8Unorm,
                TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            ));
        }
        let sky = self.sky_texture.as_ref().unwrap();
        self.queue.write_texture(
            sky.as_image_copy(), pixels,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
            sky.size(),
        );
        resized
    }

    /// Solar shadow visibility only; direct sunlight is still evaluated.
    pub fn set_shadows_enabled(&mut self, enabled: bool) {
        if self.shadows_enabled != enabled {
            self.shadows_enabled = enabled;
            // Zero is the legacy/default enabled state. This fourth presentation
            // component is outside the camera parameter prefix written by draw.
            self.queue.write_buffer(&self.frame, 284, bytemuck::bytes_of(&(u32::from(!enabled) as f32)));
        }
    }

    // Only a depth map changes across shadow quality tiers. Keep real
    // environment and finishes texture views resident; no atlas re-upload.
    pub fn set_shadow_resolution(&mut self, requested: u32) -> u32 {
        // One depth texture capped to 64 MiB (Depth24Plus may occupy 4 bytes).
        // Also respect the actual active adapter/device dimension capability.
        let size = requested.clamp(256, 4096).min(self.device.limits().max_texture_dimension_2d);
        if size != self.shadow_size {
            self.shadow = depth(&self.device, size, size);
            self.shadow_size = size;
            self.light_matrix = None;
            self.bind_environment();
        }
        self.shadow_size
    }
    fn bind_environment(&mut self) {
        let d = &self.device;
        let Some((image, swatches)) = &self.environment_views else { return; };
        let linear = d.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let repeat = d.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let pcf = d.create_sampler(&SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let field_view = self.field.create_view(&Default::default());
        let entries = [
            BindingResource::TextureView(image),
            BindingResource::Sampler(&linear),
            BindingResource::TextureView(&self.shadow),
            BindingResource::Sampler(&pcf),
            BindingResource::TextureView(&field_view),
            BindingResource::TextureView(swatches),
        ];
        self.images = [&self.sky, &self.opaque, &self.glass, &self.sun]
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i == 3 {
                    return d.create_bind_group(&BindGroupDescriptor {
                        label: Some("Cutout shadows"),
                        layout: &p.get_bind_group_layout(1),
                        entries: &[
                            BindGroupEntry { binding: 5, resource: entries[5].clone() },
                            BindGroupEntry { binding: 7, resource: BindingResource::Sampler(&repeat) },
                        ],
                    });
                }
                let mut rows: Vec<_> = entries
                    .iter()
                    .take(if i == 0 { 2 } else { 6 })
                    .enumerate()
                    .map(|(j, x)| BindGroupEntry {
                        binding: j as u32,
                        resource: x.clone(),
                    })
                    .collect();
                rows.push(BindGroupEntry {
                    binding: 6,
                    resource: self.atmosphere.as_entire_binding(),
                });
                if i != 0 {
                    rows.push(BindGroupEntry {
                        binding: 7,
                        resource: BindingResource::Sampler(&repeat),
                    });
                    rows.push(BindGroupEntry {
                        binding: 8,
                        resource: self.emitters.as_entire_binding(),
                    });
                }
                d.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &p.get_bind_group_layout(1),
                    entries: &rows,
                })
            })
            .collect();
    }
    fn refresh_scene(&mut self, vertices: &[f32], solid: u32, tiles: &[f32], emission: &[f32], maps: &[u8], finishes: &[u8], runs: &[crate::instances::Run]) {
        self.count = (vertices.len() / 12) as u32;
        self.solid = solid;
        self.light_matrix = None;
        self.panes = (solid < self.count).then(|| {
            (
                super::glass::Panes::new(&vertices[solid as usize * 12..]),
                self.device.create_buffer(&BufferDescriptor {
                    label: Some("Glass draw order"),
                    size: u64::from(self.count - solid) * 4,
                    usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            )
        });
        let emitters = emission::patches(vertices, emission);
        self.queue
            .write_buffer(&self.emitters, 0, bytemuck::cast_slice(&emitters));
        let field = field::build(&vertices[..solid as usize * 12], runs, crate::trace::finish::Masks { tiles, maps, finishes });
        self.queue
            .write_buffer(&self.frame, 256, bytemuck::cast_slice(&field.origin_scale));
        self.queue.write_texture(
            self.field.as_image_copy(),
            &field.texels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * SIDE as u32),
                rows_per_image: Some(SIDE as u32),
            },
            self.field.size(),
        );
    }
    pub fn upload(&mut self, vertices: &[f32], solid: u32, tiles: &[f32], emission: &[f32], maps: &[u8], finishes: &[u8], placements: &[f32]) {
        let runs: Vec<_> = crate::instances::runs(placements).collect();
        self.refresh_scene(vertices, solid, tiles, emission, maps, finishes, &runs);
        self.draws = None;
        self.mesh = (!vertices.is_empty()).then(|| {
            let mut stream = packed_rows(vertices, tiles, emission, 0..self.count as usize);
            self.draws = Some(instances::Draws::new(&self.device, solid, &runs, &mut stream));
            self.device.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&stream),
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            })
        });
    }
    /// Replace only changed vertex ranges in an unchanged plain stream. The
    /// exact shadow/light field and sorted glass are refreshed from the complete
    /// current geometry; instance matrices use the normal draw planner.
    pub fn patch_upload(&mut self, vertices: &[f32], solid: u32, tiles: &[f32], emission: &[f32], placements: &[f32], dirty: &[u32]) {
        let runs: Vec<_> = crate::instances::runs(placements).collect();
        let compatible = self.mesh.is_some() && self.draws.as_ref().is_some_and(|d| !d.has_proxy)
            && self.count as usize * 12 == vertices.len() && self.solid == solid
            && !runs.iter().any(|r| r.proxy) && dirty.len() % 2 == 0
            && dirty.chunks_exact(2).all(|r| r[0] % 3 == 0 && r[1] % 3 == 0 && r[0].checked_add(r[1]).is_some_and(|end| end <= self.count));
        if !compatible {
            self.upload(vertices, solid, tiles, emission, &[], &[], placements);
            return;
        }
        self.refresh_scene(vertices, solid, tiles, emission, &[], &[], &runs);
        let buffer = self.mesh.as_ref().unwrap();
        for range in dirty.chunks_exact(2) {
            if range[1] == 0 { continue; }
            let start = range[0] as usize;
            let stream = packed_rows(vertices, tiles, emission, start..start + range[1] as usize);
            self.queue.write_buffer(buffer, start as u64 * 88, bytemuck::cast_slice(&stream));
        }
        // Without motion proxies Draws never appends geometry; retain the
        // existing vertex buffer but publish the latest native placements.
        self.draws = Some(instances::Draws::new(&self.device, solid, &runs, &mut Vec::new()));
    }
    pub fn draw(
        &mut self,
        w: u32,
        h: u32,
        params: &mut [f32],
        moving: bool,
        style: u8,
        metres: f32,
    ) -> Result<(), JsValue> {
        self.queue.write_buffer(&self.frame, 272, bytemuck::bytes_of(&(style as f32)));
        self.queue.write_buffer(&self.frame, 280, bytemuck::bytes_of(&metres));
        if (self.config.width, self.config.height) != (w, h) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            self.z = depth(&self.device, w, h);
            self.history = history(
                &self.device,
                self.config.format,
                &self.frame,
                [&self.accumulate, &self.present],
                w,
                h,
            );
        }
        if let Some((panes, indices)) = &mut self.panes {
            // The VP depth row points into the scene in either projection.
            if let Some(order) = panes.back_to_front([params[2], params[6], params[10]], self.solid)
            {
                self.queue
                    .write_buffer(indices, 0, bytemuck::cast_slice(order));
            }
        }
        params[58] = if self.config.format.is_srgb() {
            1.
        } else {
            1. / 2.2
        };
        self.queue.write_buffer(
            &self.frame,
            252,
            bytemuck::bytes_of(&(moving as u32 as f32)),
        );
        self.queue
            .write_buffer(&self.frame, 0, bytemuck::cast_slice(params));
        let output = self
            .surface
            .get_current_texture()
            .map_err(|e| e.to_string())?;
        let target = output.texture.create_view(&Default::default());
        let mut cmd = self.device.create_command_encoder(&Default::default());
        // Camera changes do not invalidate light-space depth.
        let light: [f32; 16] = params[32..48].try_into().unwrap();
        let proxy = moving && self.draws.as_ref().is_some_and(|d| d.has_proxy);
        if self.shadows_enabled && (self.light_matrix != Some(light) || self.proxy != proxy) {
            self.proxy = proxy;
            self.light_matrix = Some(light);
            let mut pass = cmd.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: clear(&self.shadow),
                ..Default::default()
            });
            if let Some(mesh) = &self.mesh {
                pass.set_pipeline(&self.sun);
                pass.set_bind_group(0, &self.view[3], &[]);
                pass.set_bind_group(1, &self.images[3], &[]);
                pass.set_vertex_buffer(0, mesh.slice(..));
                self.draws.as_ref().unwrap().opaque(&mut pass, proxy);
            }
        }
        {
            let mut pass = cmd.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &self.history.sample,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: clear(&self.z),
                ..Default::default()
            });
            for (i, (pipe, range)) in [
                (&self.sky, 0..3),
                (&self.opaque, 0..self.solid),
                (&self.glass, self.solid..self.count),
            ]
            .into_iter()
            .enumerate()
            {
                if range.is_empty() {
                    continue;
                }
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, &self.view[i], &[]);
                pass.set_bind_group(1, &self.images[i], &[]);
                if i > 0 {
                    pass.set_bind_group(2, &self.detail.groups[i - 1], &[]);
                    pass.set_bind_group(3, self.fixtures.group(i - 1), &[]);
                }
                if let Some(mesh) = &self.mesh {
                    if i > 0 {
                        pass.set_vertex_buffer(0, mesh.slice(..));
                    }
                }
                if i == 1 {
                    self.draws.as_ref().unwrap().opaque(&mut pass, proxy);
                } else if i == 2 {
                    self.draws.as_ref().unwrap().identity(&mut pass);
                    let (_, indices) = self.panes.as_ref().unwrap();
                    pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
                    pass.draw_indexed(0..self.count - self.solid, 0, 0..1);
                } else {
                    pass.draw(range, 0..1);
                }
            }
        }
        for (view, pipe, source, load) in [
            (
                &self.history.average,
                &self.accumulate,
                &self.history.read_sample,
                if params[59] == 1. {
                    LoadOp::Clear(Color::BLACK)
                } else {
                    LoadOp::Load
                },
            ),
            (
                &target,
                &self.present,
                &self.history.read_average,
                LoadOp::Clear(Color::BLACK),
            ),
        ] {
            let mut pass = cmd.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: Operations {
                        load,
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([cmd.finish()]);
        output.present();
        Ok(())
    }
}
