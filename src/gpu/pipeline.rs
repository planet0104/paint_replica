use crate::gpu::textures::GpuTexture;

pub const MAX_STROKES_PER_DISPATCH: usize = 64;
pub const MAX_BATCH_PIXELS: u32 = 256 * 256;

const BATCH_UNIFORM_SIZE: u64 = 256;
const STROKE_RECORD_SIZE: u64 = 40;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuStrokeRecord {
    pub stroke_from: [f32; 2],
    pub stroke_to: [f32; 2],
    pub step_count: u32,
    pub bbox_x0: f32,
    pub bbox_y0: f32,
    pub bbox_w: u32,
    pub bbox_h: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BatchParams {
    pub half_w: f32,
    pub half_h: f32,
    pub sw: f32,
    pub sh: f32,
    pub color_r: f32,
    pub color_g: f32,
    pub color_b: f32,
    pub tool: u32,
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub batch_x0: f32,
    pub batch_y0: f32,
    pub batch_w: u32,
    pub batch_h: u32,
    pub stroke_count: u32,
}

/// Legacy alias kept for API stability.
pub type StrokeParams = BatchParams;

pub struct StrokePipeline {
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub batch_buffer: wgpu::Buffer,
    pub strokes_buffer: wgpu::Buffer,
}

impl StrokePipeline {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stroke_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stroke.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stroke_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: Some(
                            std::num::NonZeroU64::new(BATCH_UNIFORM_SIZE).unwrap(),
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::ReadWrite,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stroke_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("stroke_pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let batch_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stroke_batch_params"),
            size: BATCH_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let strokes_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stroke_records"),
            size: STROKE_RECORD_SIZE * MAX_STROKES_PER_DISPATCH as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            bind_group_layout,
            batch_buffer,
            strokes_buffer,
        }
    }

    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        canvas_view: &wgpu::TextureView,
        grnd: &GpuTexture,
        paper: &GpuTexture,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stroke_bind_group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.batch_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&grnd.view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&paper.view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.strokes_buffer.as_entire_binding(),
                },
            ],
        })
    }

    pub fn dispatch_batch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        batch_w: u32,
        batch_h: u32,
    ) {
        if batch_w == 0 || batch_h == 0 {
            return;
        }
        let groups_x = batch_w.div_ceil(8);
        let groups_y = batch_h.div_ceil(8);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("stroke_batch_pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.dispatch_workgroups(groups_x, groups_y, 1);
    }
}

pub type StampPipeline = StrokePipeline;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::context::GpuContext;

    #[test]
    fn compile_shader_module() {
        let ctx = GpuContext::new().expect("context");
        let _shader = ctx.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stroke_shader_test"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stroke.wgsl").into()),
        });
    }

    #[test]
    fn create_compute_pipeline() {
        let ctx = GpuContext::new().expect("context");
        let _pipeline = StrokePipeline::new(&ctx.device);
    }
}
