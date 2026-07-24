use crate::gpu::textures::GpuTexture;
use crate::{Error, Result};

const ERROR_UNIFORM_SIZE: u64 = 256;

/// 像素包围盒（[x0, x0+w) x [y0, y0+h)），用于把误差计算限定在笔画实际影响的区域内。
#[derive(Clone, Copy, Debug)]
pub struct ErrorBbox {
    pub x0: u32,
    pub y0: u32,
    pub w: u32,
    pub h: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ErrorParams {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub gen: u32,
    pub edge_phase_gens: u32,
    pub partial_cols: u32,
    pub partial_count: u32,
    pub bbox_x0: u32,
    pub bbox_y0: u32,
    pub bbox_w: u32,
    pub bbox_h: u32,
    pub _pad0: u32,
    pub _pad1: u32,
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

    /// 录制误差计算（error + reduce）两个 compute pass，写入内部共享的 `result_buffer`。
    /// dispatch 网格大小按 bbox 而非整幅画布计算，笔画包围盒越小，实际计算量越少。
    fn record_compute(&self, encoder: &mut wgpu::CommandEncoder, bbox: ErrorBbox) {
        let cols = bbox.w.div_ceil(8).max(1);
        let rows = bbox.h.div_ceil(8).max(1);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("error_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.error_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(cols, rows, 1);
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
    }

    fn write_params(
        &self,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        bbox: ErrorBbox,
        gen: u64,
        edge_phase_gens: u64,
    ) {
        let cols = bbox.w.div_ceil(8).max(1);
        let rows = bbox.h.div_ceil(8).max(1);
        let params = ErrorParams {
            canvas_w: width,
            canvas_h: height,
            gen: gen.min(u32::MAX as u64) as u32,
            edge_phase_gens: edge_phase_gens.min(u32::MAX as u64) as u32,
            partial_cols: cols,
            partial_count: cols * rows,
            bbox_x0: bbox.x0,
            bbox_y0: bbox.y0,
            bbox_w: bbox.w,
            bbox_h: bbox.h,
            _pad0: 0,
            _pad1: 0,
        };
        queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&params));
    }

    /// 单次同步误差计算（整幅画布）：提交 + 阻塞等待 GPU 完成 + 读回。
    /// 逐个候选调用会产生大量 CPU/GPU 同步往返，评估大批候选时请改用
    /// `dispatch_bbox_async` + `collect_results` 攒批读回，并尽量限定到笔画包围盒。
    pub fn dispatch(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        gen: u64,
        edge_phase_gens: u64,
    ) -> Result<u64> {
        let bbox = ErrorBbox { x0: 0, y0: 0, w: width, h: height };
        self.write_params(queue, width, height, bbox, gen, edge_phase_gens);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("weighted_error"),
        });
        self.record_compute(&mut encoder, bbox);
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

    /// 提交一次误差计算（限定在 `bbox` 内，笔画越小算得越少），把结果拷贝到一个新分配的
    /// readback buffer，但不等待、不 map。用于攒批评估：连续调用多次后，用 `collect_results`
    /// 一次性 poll + 读回全部结果，把 N 次阻塞同步压缩成 1 次。
    pub fn dispatch_bbox_async(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        bbox: ErrorBbox,
        gen: u64,
        edge_phase_gens: u64,
    ) -> wgpu::Buffer {
        self.write_params(queue, width, height, bbox, gen, edge_phase_gens);

        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("error_readback_batch"),
            size: 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("weighted_error_async"),
        });
        self.record_compute(&mut encoder, bbox);
        encoder.copy_buffer_to_buffer(&self.result_buffer, 0, &readback, 0, 4);
        queue.submit(Some(encoder.finish()));
        readback
    }

    /// 整幅画布版本的 `dispatch_bbox_async`（向后兼容，等价于 bbox = 全画布）。
    pub fn dispatch_async(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        gen: u64,
        edge_phase_gens: u64,
    ) -> wgpu::Buffer {
        let bbox = ErrorBbox { x0: 0, y0: 0, w: width, h: height };
        self.dispatch_bbox_async(device, queue, width, height, bbox, gen, edge_phase_gens)
    }

    /// 批量收集 `dispatch_async` 产生的 readback buffer：所有 buffer 一次性 map_async，
    /// 再仅调用一次 `device.poll(Wait)`，而不是每个都单独阻塞等待。
    pub fn collect_results(device: &wgpu::Device, buffers: Vec<wgpu::Buffer>) -> Result<Vec<u64>> {
        let mut receivers = Vec::with_capacity(buffers.len());
        for buf in &buffers {
            let (sender, receiver) = std::sync::mpsc::channel();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
            receivers.push(receiver);
        }
        device.poll(wgpu::Maintain::Wait);

        let mut out = Vec::with_capacity(buffers.len());
        for (buf, receiver) in buffers.iter().zip(receivers) {
            receiver
                .recv()
                .map_err(|_| Error::Gpu("error readback channel closed".into()))?
                .map_err(|e| Error::Gpu(e.to_string()))?;
            let mapped = buf.slice(..).get_mapped_range();
            out.push(bytemuck::pod_read_unaligned::<u32>(&mapped[..4]) as u64);
            drop(mapped);
            buf.unmap();
        }
        Ok(out)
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
    fn bbox_error_matches_full_canvas() {
        let ctx = GpuContext::new().expect("context");
        let canvas = GpuCanvas::new(&ctx.device, 32, 32);
        canvas.clear_white(&ctx.queue);

        let pixel_count = 32 * 32;
        // target 全黑，canvas 全白：每像素 SAD = 255*3 = 765，权重全 1，无边缘加权
        let target_rgb = vec![0u8; pixel_count * 3];
        let weights = vec![1u8; pixel_count];
        let edge = vec![0f32; pixel_count];

        let pipeline = ErrorPipeline::new(
            &ctx.device,
            &ctx.queue,
            &canvas.view,
            32,
            32,
            &target_rgb,
            &weights,
            &edge,
        )
        .expect("pipeline");

        let full = pipeline
            .dispatch(&ctx.device, &ctx.queue, 32, 32, 0, 0)
            .expect("full dispatch");
        assert_eq!(full, 765 * pixel_count as u64);

        // 只算左上 8x8 区域，应等于该子区域像素数 * 765
        let buf = pipeline.dispatch_bbox_async(
            &ctx.device,
            &ctx.queue,
            32,
            32,
            ErrorBbox { x0: 0, y0: 0, w: 8, h: 8 },
            0,
            0,
        );
        let results = ErrorPipeline::collect_results(&ctx.device, vec![buf]).expect("collect");
        assert_eq!(results[0], 765 * 64u64);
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
