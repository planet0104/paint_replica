use crate::gpu::textures::GpuTexture;
use crate::{Error, Result};

const ERROR_UNIFORM_SIZE: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ErrorParams {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub gen: u32,
    pub edge_phase_gens: u32,
    pub partial_cols: u32,
    pub _pad: u32,
}

pub struct ErrorPipeline {
    error_pipeline: wgpu::ComputePipeline,
    reduce_pipeline: wgpu::ComputePipeline,
    params_buffer: wgpu::Buffer,
    target_texture: GpuTexture,
    weights_buffer: wgpu::Buffer,
    edge_buffer: wgpu::Buffer,
    partial_buffer: wgpu::Buffer,
    result_buffer: wgpu::Buffer,
    readback_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl ErrorPipeline {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        canvas_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        target_rgb: &[u8],
        weights: &[u8],
        edge: &[f32],
    ) -> Result<Self> {
        let pixel_count = (width * height) as usize;
        if target_rgb.len() != pixel_count * 3 {
            return Err(Error::Gpu(format!(
                "target_rgb length mismatch: got {} want {}",
                target_rgb.len(),
                pixel_count * 3
            )));
        }
        if weights.len() != pixel_count {
            return Err(Error::Gpu(format!(
                "weights length mismatch: got {} want {pixel_count}",
                weights.len()
            )));
        }
        if edge.len() != pixel_count {
            return Err(Error::Gpu(format!(
                "edge length mismatch: got {} want {pixel_count}",
                edge.len()
            )));
        }

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("error_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("error.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("error_bind_group_layout"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                texture_entry(2),
                storage_read_entry(3),
                storage_read_entry(4),
                storage_rw_entry(5),
                storage_rw_entry(6),
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("error_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let error_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("error_pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("error_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let reduce_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("error_reduce_pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("reduce_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_params"),
            size: ERROR_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let target_texture =
            upload_rgb_texture(device, queue, "error_target", width, height, target_rgb)?;

        let weights_u32: Vec<u32> = weights.iter().map(|&w| w as u32).collect();
        let weights_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_weights"),
            size: (weights_u32.len() * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&weights_buffer, 0, bytemuck::cast_slice(&weights_u32));

        let edge_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_edge"),
            size: (edge.len() * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&edge_buffer, 0, bytemuck::cast_slice(edge));

        let partial_cols = width.div_ceil(8);
        let partial_rows = height.div_ceil(8);
        let partial_count = partial_cols * partial_rows;
        let partial_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_partial_sums"),
            size: partial_count as u64 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let result_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_result"),
            size: 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let readback_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_readback"),
            size: 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("error_bind_group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&target_texture.view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: weights_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: edge_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: partial_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: result_buffer.as_entire_binding(),
                },
            ],
        });

        Ok(Self {
            error_pipeline,
            reduce_pipeline,
            params_buffer,
            target_texture,
            weights_buffer,
            edge_buffer,
            partial_buffer,
            result_buffer,
            readback_buffer,
            bind_group,
        })
    }

    pub fn dispatch(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        gen: u64,
        edge_phase_gens: u64,
    ) -> Result<u64> {
        let partial_cols = width.div_ceil(8);
        let params = ErrorParams {
            canvas_w: width,
            canvas_h: height,
            gen: gen.min(u32::MAX as u64) as u32,
            edge_phase_gens: edge_phase_gens.min(u32::MAX as u64) as u32,
            partial_cols,
            _pad: 0,
        };
        queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&params));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("weighted_error"),
        });

        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("error_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.error_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(partial_cols, height.div_ceil(8), 1);
        }

        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("error_reduce_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.reduce_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }

        queue.submit(Some(encoder.finish()));

        let mut copy_encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("error_readback_copy"),
        });
        copy_encoder.copy_buffer_to_buffer(&self.result_buffer, 0, &self.readback_buffer, 0, 4);
        queue.submit(Some(copy_encoder.finish()));

        let buffer_slice = self.readback_buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(|_| Error::Gpu("error readback channel closed".into()))?
            .map_err(|e| Error::Gpu(e.to_string()))?;

        let mapped = buffer_slice.get_mapped_range();
        let value = bytemuck::pod_read_unaligned::<u32>(&mapped[..4]);
        drop(mapped);
        self.readback_buffer.unmap();
        Ok(value as u64)
    }
}

fn upload_rgb_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgb: &[u8],
) -> Result<GpuTexture> {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for px in rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Ok(GpuTexture {
        texture,
        view,
        width,
        height,
    })
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: Some(std::num::NonZeroU64::new(ERROR_UNIFORM_SIZE).unwrap()),
        },
        count: None,
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_read_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_rw_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::canvas::GpuCanvas;
    use crate::gpu::context::GpuContext;

    #[test]
    fn compile_error_shader() {
        let ctx = GpuContext::new().expect("context");
        let _shader = ctx.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("error_shader_test"),
            source: wgpu::ShaderSource::Wgsl(include_str!("error.wgsl").into()),
        });
    }

    #[test]
    fn weighted_error_white_canvas() {
        let ctx = GpuContext::new().expect("context");
        let canvas = GpuCanvas::new(&ctx.device, 64, 64);
        canvas.clear_white(&ctx.queue);

        let pixel_count = 64 * 64;
        let target_rgb = vec![255u8; pixel_count * 3];
        let weights = vec![1u8; pixel_count];
        let edge = vec![0f32; pixel_count];

        let pipeline = ErrorPipeline::new(
            &ctx.device,
            &ctx.queue,
            &canvas.view,
            64,
            64,
            &target_rgb,
            &weights,
            &edge,
        )
        .expect("pipeline");

        let err = pipeline
            .dispatch(&ctx.device, &ctx.queue, 64, 64, 0, 0)
            .expect("dispatch");
        assert_eq!(err, 0);
    }
}
