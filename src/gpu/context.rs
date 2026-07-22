use crate::{Error, Result};

/// Device features required for GPU stroke compute (storage read/write canvas).
pub const GPU_REQUIRED_FEATURES: wgpu::Features =
    wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;

/// Shared wgpu device for one or more GPU canvases.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    adapter: wgpu::Adapter,
    _owned_instance: Option<wgpu::Instance>,
}

impl GpuContext {
    pub fn new() -> Result<Self> {
        Self::new_with_power_preference(wgpu::PowerPreference::HighPerformance)
    }

    pub fn new_with_power_preference(power_preference: wgpu::PowerPreference) -> Result<Self> {
        pollster::block_on(Self::new_async_with_power_preference(power_preference))
    }

    pub async fn new_async() -> Result<Self> {
        Self::new_async_with_power_preference(wgpu::PowerPreference::HighPerformance).await
    }

    pub async fn new_async_with_power_preference(
        power_preference: wgpu::PowerPreference,
    ) -> Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| Error::Gpu("no compatible gpu adapter".into()))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("paint_replica_gpu"),
                    required_features: GPU_REQUIRED_FEATURES,
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|e| Error::Gpu(e.to_string()))?;

        Ok(Self {
            device,
            queue,
            adapter,
            _owned_instance: Some(instance),
        })
    }

    /// Reuse an existing wgpu device, for example from `eframe` / `egui-wgpu`.
    pub fn from_parts(device: wgpu::Device, queue: wgpu::Queue, adapter: wgpu::Adapter) -> Self {
        Self {
            device,
            queue,
            adapter,
            _owned_instance: None,
        }
    }

    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.adapter.get_info()
    }

    pub fn adapter_label(&self) -> String {
        let info = self.adapter_info();
        if info.name.is_empty() {
            format!("{:?}", info.device_type)
        } else {
            info.name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_context() {
        let ctx = GpuContext::new().expect("gpu context");
        assert!(!ctx.adapter_label().is_empty());
    }
}
