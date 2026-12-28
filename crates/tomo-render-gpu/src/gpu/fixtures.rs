use wgpu::*;

pub struct Fixtures {
    groups: Vec<BindGroup>,
    image: Texture,
}

impl Fixtures {
    pub fn new(device: &Device, pipes: [&RenderPipeline; 2], count: u32) -> Self {
        let image = device.create_texture(&TextureDescriptor {
            label: Some("Architectural light fixtures"),
            size: Extent3d {
                width: 4,
                height: count,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba32Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = image.create_view(&Default::default());
        let groups = pipes
            .iter()
            .map(|pipe| {
                device.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &pipe.get_bind_group_layout(3),
                    entries: &[BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(&view),
                    }],
                })
            })
            .collect();
        Self { groups, image }
    }

    pub fn count(&self) -> u32 {
        self.image.height()
    }
    pub fn group(&self, pipe: usize) -> &BindGroup {
        &self.groups[pipe]
    }
    pub fn write(&self, queue: &Queue, data: &[f32]) {
        let rows = if data.is_empty() { &[0.; 16] } else { data };
        queue.write_texture(
            self.image.as_image_copy(),
            bytemuck::cast_slice(rows),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(64),
                rows_per_image: None,
            },
            self.image.size(),
        );
    }
}
