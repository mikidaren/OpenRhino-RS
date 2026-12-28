use super::*;

// Independent from the HDRI and color array. A slider edit writes one
// RGBA8 row of percentages, leaving the linear map array resident.
pub(super) struct Detail {
    gains: Texture,
    pub groups: [BindGroup; 2],
}

impl Detail {
    pub fn new(d: &Device, q: &Queue, pipelines: [&RenderPipeline; 2], pixels: &[u8]) -> Self {
        let count = (pixels.len() / crate::FINISH_BYTES) as u32;
        let side = if count == 0 { 1 } else { crate::FINISH_SIDE as u32 };
        let maps = d.create_texture(&TextureDescriptor {
            label: Some("Linear finish normal XY and roughness"),
            size: Extent3d { width: side, height: side, depth_or_array_layers: crate::finish_capacity(count) },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if count > 0 {
            q.write_texture(
                maps.as_image_copy(), pixels,
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * side), rows_per_image: Some(side) },
                Extent3d { depth_or_array_layers: count, ..maps.size() },
            );
        }
        let gains = texture(d, count.max(1), 1, TextureFormat::Rgba8Uint,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let settings = gains.create_view(&Default::default());
        let data = maps.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        });
        let repeat = d.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let groups = pipelines.map(|pipeline| d.create_bind_group(&BindGroupDescriptor {
            label: Some("Surface detail"),
            layout: &pipeline.get_bind_group_layout(2),
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&data) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&repeat) },
                BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&settings) },
            ],
        }));
        Self { gains, groups }
    }

    pub fn update(&self, q: &Queue, settings: &[u8]) {
        q.write_texture(self.gains.as_image_copy(), settings,
            TexelCopyBufferLayout::default(), self.gains.size());
    }
}
