use crate::cvid::BgrTexture;

pub struct GpuTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl GpuTexture {
    pub fn from_bgr(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, tex: &BgrTexture) -> Self {
        let size = wgpu::Extent3d {
            width: tex.width,
            height: tex.height,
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

        let rgba = bgr_to_rgba(&tex.pixels);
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
                bytes_per_row: Some(tex.width * 4),
                rows_per_image: Some(tex.height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            width: tex.width,
            height: tex.height,
        }
    }
}

fn bgr_to_rgba(bgr: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((bgr.len() / 3) * 4);
    for px in bgr.chunks_exact(3) {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    rgba
}

pub struct GpuAssetTextures {
    pub papers: Vec<GpuTexture>,
    pub grnds: Vec<GpuTexture>,
}

impl GpuAssetTextures {
    pub fn from_embedded(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        assets: &crate::assets::AssetLibrary,
    ) -> Self {
        let papers = assets
            .papers
            .iter()
            .enumerate()
            .map(|(i, tex)| {
                GpuTexture::from_bgr(device, queue, &format!("paper_{i}"), tex)
            })
            .collect();
        let grnds = assets
            .grnds
            .iter()
            .enumerate()
            .map(|(i, tex)| GpuTexture::from_bgr(device, queue, &format!("grnd_{i}"), tex))
            .collect();
        Self { papers, grnds }
    }
}
