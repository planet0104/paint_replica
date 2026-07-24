use crate::assets::{AssetLibrary, ToolKind};
use crate::canvas::Point;
use crate::gpu::canvas::GpuCanvas;
use crate::gpu::context::GpuContext;
use crate::gpu::error_pipeline::{ErrorBbox, ErrorPipeline};
use crate::gpu::pipeline::{
    BatchParams, GpuStrokeRecord, StrokePipeline, MAX_BATCH_PIXELS, MAX_STROKES_PER_DISPATCH,
};
use crate::gpu::textures::GpuAssetTextures;
use crate::painter::Brush;
use crate::{Error, Result};

struct BrushGeometry {
    half_w: f32,
    half_h: f32,
    sw: f32,
    sh: f32,
    spacing: f32,
}

struct PendingStroke {
    from: [f32; 2],
    to: [f32; 2],
    step_count: u32,
    bbox_x0: f32,
    bbox_y0: f32,
    bbox_w: u32,
    bbox_h: u32,
}

struct DispatchBatch {
    records: Vec<GpuStrokeRecord>,
    batch_x0: f32,
    batch_y0: f32,
    batch_w: u32,
    batch_h: u32,
}

/// GPU offscreen painter: batched serial stroke dispatches.
///
/// Multiple short strokes may share one compute dispatch when their bounding
/// boxes fit in a batch tile. Strokes inside a batch and stamps inside a stroke
/// are still applied in order for correct source-over blending.
pub struct GpuPainter {
    context: GpuContext,
    canvas: GpuCanvas,
    assets: GpuAssetTextures,
    cpu_assets: AssetLibrary,
    pipeline: StrokePipeline,
    bind_group: wgpu::BindGroup,
    brush: Brush,
    geom: BrushGeometry,
    pending: Vec<PendingStroke>,
    batch_depth: u32,
    last_dispatch_count: usize,
    error_pipeline: Option<ErrorPipeline>,
    /// 画布快照（用于增量加笔：restore + 画一笔 + eval）
    canvas_snapshot: Option<wgpu::Texture>,
    /// 最近一次 flush 的单笔包围盒（像素坐标，用于限定误差计算范围）
    last_stroke_bbox: Option<(u32, u32, u32, u32)>,
}

impl GpuPainter {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        Self::with_context(GpuContext::new()?, width, height)
    }

    pub fn with_context(context: GpuContext, width: u32, height: u32) -> Result<Self> {
        let cpu_assets = AssetLibrary::embedded()?;
        let canvas = GpuCanvas::new(&context.device, width, height);
        canvas.clear_white(&context.queue);

        let gpu_assets =
            GpuAssetTextures::from_embedded(&context.device, &context.queue, &cpu_assets);
        let pipeline = StrokePipeline::new(&context.device);
        let brush = Brush::pencil(0);
        let geom = Self::geometry_for_brush(&brush, &cpu_assets);
        let bind_group = Self::make_bind_group(
            &context.device,
            &pipeline,
            &canvas,
            &gpu_assets,
            brush.paper_index,
            brush.tool,
        );

        Ok(Self {
            context,
            canvas,
            assets: gpu_assets,
            cpu_assets,
            pipeline,
            bind_group,
            brush,
            geom,
            pending: Vec::new(),
            batch_depth: 0,
            last_dispatch_count: 0,
            error_pipeline: None,
            canvas_snapshot: None,
            last_stroke_bbox: None,
        })
    }

    pub fn context(&self) -> &GpuContext {
        &self.context
    }

    pub fn canvas_texture_view(&self) -> &wgpu::TextureView {
        &self.canvas.view
    }

    pub fn width(&self) -> u32 {
        self.canvas.width
    }

    pub fn height(&self) -> u32 {
        self.canvas.height
    }

    pub fn brush(&self) -> Brush {
        self.brush
    }

    pub fn paper_count(&self) -> usize {
        self.cpu_assets.paper_count()
    }

    pub fn pending_stroke_count(&self) -> usize {
        self.pending.len()
    }

    pub fn pending_stamp_count(&self) -> usize {
        self.pending
            .iter()
            .map(|s| s.step_count as usize + 1)
            .sum()
    }

    pub fn pending_dispatch_count(&self) -> usize {
        pack_strokes(&self.pending).len()
    }

    pub fn last_dispatch_count(&self) -> usize {
        self.last_dispatch_count
    }

    pub fn set_brush(&mut self, brush: Brush) {
        let paper_changed = brush.paper_index != self.brush.paper_index;
        let tool_changed = brush.tool != self.brush.tool;
        self.brush = brush;
        self.geom = Self::geometry_for_brush(&self.brush, &self.cpu_assets);
        if paper_changed || tool_changed {
            self.rebuild_bind_group();
        }
    }

    pub fn set_tool(&mut self, tool: ToolKind) {
        let mut brush = self.brush;
        brush.tool = tool;
        brush.scale = tool.default_scale();
        self.set_brush(brush);
    }

    pub fn set_paper_index(&mut self, index: usize) {
        let mut brush = self.brush;
        brush.paper_index = index.min(self.paper_count().saturating_sub(1));
        self.set_brush(brush);
    }

    pub fn begin_batch(&mut self) {
        self.batch_depth += 1;
    }

    pub fn end_batch(&mut self) -> usize {
        if self.batch_depth == 0 {
            return 0;
        }
        self.batch_depth -= 1;
        if self.batch_depth == 0 {
            self.flush()
        } else {
            0
        }
    }

    pub fn dot(&mut self, x: f32, y: f32) {
        self.enqueue_stroke(Point::new(x, y), Point::new(x, y));
        if self.batch_depth == 0 {
            self.flush();
        }
    }

    pub fn stroke(&mut self, from: Point, to: Point) {
        self.enqueue_stroke(from, to);
        if self.batch_depth == 0 {
            self.flush();
        }
    }

    pub fn next_paper(&mut self) {
        let n = self.paper_count();
        if n > 0 {
            self.set_paper_index((self.brush.paper_index + 1) % n);
        }
    }

    /// RGBA tiled preview for paper at `paper_index` (does not change the active brush).
    pub fn paper_preview_rgba_at(
        &self,
        paper_index: usize,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        self.cpu_assets
            .paper(paper_index)
            .tiled_rgba_strip(width, height)
    }

    /// RGBA preview strip for the currently selected paper (tiled texture).
    pub fn paper_preview_rgba(&self, width: u32, height: u32) -> Vec<u8> {
        self.paper_preview_rgba_at(self.brush.paper_index, width, height)
    }

    pub fn flush(&mut self) -> usize {
        let stroke_count = self.pending.len();
        if self.pending.is_empty() {
            self.last_dispatch_count = 0;
            return 0;
        }

        let batches = pack_strokes(&self.pending);
        self.last_dispatch_count = batches.len();

        let params_base = BatchParams {
            half_w: self.geom.half_w,
            half_h: self.geom.half_h,
            sw: self.geom.sw,
            sh: self.geom.sh,
            color_r: self.brush.color.r as f32,
            color_g: self.brush.color.g as f32,
            color_b: self.brush.color.b as f32,
            tool: tool_id(self.brush.tool),
            canvas_w: self.canvas.width,
            canvas_h: self.canvas.height,
            batch_x0: 0.0,
            batch_y0: 0.0,
            batch_w: 0,
            batch_h: 0,
            stroke_count: 0,
        };

        let mut encoder = self
            .context
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("gpu_stroke_batches"),
            });

        for batch in &batches {
            let params = BatchParams {
                batch_x0: batch.batch_x0,
                batch_y0: batch.batch_y0,
                batch_w: batch.batch_w,
                batch_h: batch.batch_h,
                stroke_count: batch.records.len() as u32,
                ..params_base
            };
            self.context.queue.write_buffer(
                &self.pipeline.batch_buffer,
                0,
                bytemuck::bytes_of(&params),
            );
            self.context.queue.write_buffer(
                &self.pipeline.strokes_buffer,
                0,
                bytemuck::cast_slice(&batch.records),
            );
            self.pipeline.dispatch_batch(
                &mut encoder,
                &self.bind_group,
                batch.batch_w,
                batch.batch_h,
            );
        }

        self.context.queue.submit(Some(encoder.finish()));
        self.pending.clear();
        stroke_count
    }

    pub fn clear(&mut self) {
        let _ = self.flush();
        self.canvas.clear_white(&self.context.queue);
    }

    pub fn read_rgba(&mut self) -> Result<Vec<u8>> {
        let _ = self.flush();
        self.canvas
            .read_rgba(&self.context.device, &self.context.queue)
    }

    /// 将当前画布复制到内部快照（需先 flush 完成绘制）。
    pub fn snapshot_canvas(&mut self) -> Result<()> {
        let _ = self.flush();
        self.ensure_canvas_snapshot()?;
        Self::copy_texture(
            &self.context.device,
            &self.context.queue,
            &self.canvas.texture,
            self.canvas_snapshot.as_ref().unwrap(),
            self.canvas.width,
            self.canvas.height,
        );
        Ok(())
    }

    /// 从内部快照恢复画布（用于增量加笔评估）。
    pub fn restore_canvas(&mut self) -> Result<()> {
        let snapshot = self.canvas_snapshot.as_ref().ok_or_else(|| {
            Error::Gpu("canvas snapshot missing; call snapshot_canvas first".into())
        })?;
        Self::copy_texture(
            &self.context.device,
            &self.context.queue,
            snapshot,
            &self.canvas.texture,
            self.canvas.width,
            self.canvas.height,
        );
        Ok(())
    }

    fn ensure_canvas_snapshot(&mut self) -> Result<()> {
        if self.canvas_snapshot.is_some() {
            return Ok(());
        }
        let tex = self.context.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gpu_canvas_snapshot"),
            size: wgpu::Extent3d {
                width: self.canvas.width,
                height: self.canvas.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.canvas_snapshot = Some(tex);
        Ok(())
    }

    fn copy_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        width: u32,
        height: u32,
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpu_canvas_copy"),
        });
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: src,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: dst,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
    }

    /// Upload target RGB and per-pixel guide buffers for GPU-side weighted SAD.
    pub fn set_weighted_error_reference(
        &mut self,
        target_rgb: &[u8],
        weights: &[u8],
        edge: &[f32],
    ) -> Result<()> {
        self.error_pipeline = Some(ErrorPipeline::new(
            &self.context.device,
            &self.context.queue,
            &self.canvas.view,
            self.canvas.width,
            self.canvas.height,
            target_rgb,
            weights,
            edge,
        )?);
        Ok(())
    }

    /// Compute weighted SAD on GPU after the canvas has been flushed.
    pub fn weighted_error(&mut self, gen: u64, edge_phase_gens: u64) -> Result<u64> {
        let _ = self.flush();
        let pipeline = self.error_pipeline.as_ref().ok_or_else(|| {
            Error::Gpu(
                "weighted error reference not configured; call set_weighted_error_reference"
                    .into(),
            )
        })?;
        pipeline.dispatch(
            &self.context.device,
            &self.context.queue,
            self.canvas.width,
            self.canvas.height,
            gen,
            edge_phase_gens,
        )
    }

    /// 提交一次误差计算但不等待结果，返回待读取的 handle。
    /// 用于连续攒批多个候选评估，最后统一调用 `collect_weighted_errors`，
    /// 把 N 次阻塞的 CPU/GPU 同步压缩成 1 次，是评估大量候选笔画时的关键优化。
    pub fn weighted_error_async(&mut self, gen: u64, edge_phase_gens: u64) -> Result<wgpu::Buffer> {
        let _ = self.flush();
        let pipeline = self.error_pipeline.as_ref().ok_or_else(|| {
            Error::Gpu(
                "weighted error reference not configured; call set_weighted_error_reference"
                    .into(),
            )
        })?;
        Ok(pipeline.dispatch_async(
            &self.context.device,
            &self.context.queue,
            self.canvas.width,
            self.canvas.height,
            gen,
            edge_phase_gens,
        ))
    }

    /// 批量收集 `weighted_error_async` 产生的结果（一次 poll，而非逐个阻塞等待）。
    pub fn collect_weighted_errors(&self, buffers: Vec<wgpu::Buffer>) -> Result<Vec<u64>> {
        ErrorPipeline::collect_results(&self.context.device, buffers)
    }

    /// 最近一次入队笔画的像素包围盒（用于把误差计算限定到笔画影响范围内）。
    pub fn last_stroke_bbox(&self) -> Option<(u32, u32, u32, u32)> {
        self.last_stroke_bbox
    }

    /// 按当前画笔几何计算给定端点的像素包围盒，不入队/不绘制。
    /// 用于在画笔画之前先知道其影响范围，以便对"画之前"的画布状态做同样区域的误差计算。
    pub fn stroke_bbox_for(&self, from: Point, to: Point) -> (u32, u32, u32, u32) {
        let (x0, y0, w, h) = stroke_bbox(
            from,
            to,
            self.geom.half_w,
            self.geom.half_h,
            self.canvas.width,
            self.canvas.height,
        );
        (x0.max(0.0) as u32, y0.max(0.0) as u32, w, h)
    }

    /// 与 `weighted_error_async` 相同，但只在 `bbox` 范围内计算误差（不等待）。
    /// 笔画通常远小于整幅画布，限定范围能大幅减少每个候选实际要算的像素数。
    pub fn weighted_error_bbox_async(
        &mut self,
        bbox: (u32, u32, u32, u32),
        gen: u64,
        edge_phase_gens: u64,
    ) -> Result<wgpu::Buffer> {
        let _ = self.flush();
        let pipeline = self.error_pipeline.as_ref().ok_or_else(|| {
            Error::Gpu(
                "weighted error reference not configured; call set_weighted_error_reference"
                    .into(),
            )
        })?;
        let (x0, y0, w, h) = bbox;
        Ok(pipeline.dispatch_bbox_async(
            &self.context.device,
            &self.context.queue,
            self.canvas.width,
            self.canvas.height,
            ErrorBbox { x0, y0, w, h },
            gen,
            edge_phase_gens,
        ))
    }

    fn enqueue_stroke(&mut self, from: Point, to: Point) {
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let dist = (dx * dx + dy * dy).sqrt();
        let step_count = if dist < 0.01 {
            0
        } else {
            (dist / self.geom.spacing.max(0.25)).ceil() as u32
        };

        let (bbox_x0, bbox_y0, bbox_w, bbox_h) = stroke_bbox(
            from,
            to,
            self.geom.half_w,
            self.geom.half_h,
            self.canvas.width,
            self.canvas.height,
        );
        self.last_stroke_bbox = Some((bbox_x0.max(0.0) as u32, bbox_y0.max(0.0) as u32, bbox_w, bbox_h));

        self.pending.push(PendingStroke {
            from: [from.x, from.y],
            to: [to.x, to.y],
            step_count,
            bbox_x0,
            bbox_y0,
            bbox_w,
            bbox_h,
        });
    }

    fn geometry_for_brush(brush: &Brush, assets: &AssetLibrary) -> BrushGeometry {
        let grnd = assets.grnd_for_tool(brush.tool);
        let sw = (grnd.width as f32 * brush.scale).max(2.0);
        let sh = (grnd.height as f32 * brush.scale).max(2.0);
        let stamp_size = grnd.width.min(grnd.height) as f32 * brush.scale;
        let spacing = brush.tool.stroke_spacing(stamp_size);
        BrushGeometry {
            half_w: sw * 0.5,
            half_h: sh * 0.5,
            sw,
            sh,
            spacing,
        }
    }

    fn rebuild_bind_group(&mut self) {
        self.bind_group = Self::make_bind_group(
            &self.context.device,
            &self.pipeline,
            &self.canvas,
            &self.assets,
            self.brush.paper_index,
            self.brush.tool,
        );
    }

    fn make_bind_group(
        device: &wgpu::Device,
        pipeline: &StrokePipeline,
        canvas: &GpuCanvas,
        assets: &GpuAssetTextures,
        paper_index: usize,
        tool: ToolKind,
    ) -> wgpu::BindGroup {
        let paper_idx = paper_index.min(assets.papers.len().saturating_sub(1));
        let grnd_idx = (tool.grnd_index() as usize).saturating_sub(1);
        pipeline.create_bind_group(
            device,
            &canvas.view,
            &assets.grnds[grnd_idx.min(assets.grnds.len().saturating_sub(1))],
            &assets.papers[paper_idx],
        )
    }
}

fn pack_strokes(strokes: &[PendingStroke]) -> Vec<DispatchBatch> {
    let mut batches = Vec::new();
    let mut index = 0;
    while index < strokes.len() {
        let mut records = vec![to_gpu_record(&strokes[index])];
        let (mut bx0, mut by0, mut bx1, mut by1) = stroke_rect(&strokes[index]);
        index += 1;

        while index < strokes.len() && records.len() < MAX_STROKES_PER_DISPATCH {
            let (nx0, ny0, nx1, ny1) = stroke_rect(&strokes[index]);
            let merged = (
                bx0.min(nx0),
                by0.min(ny0),
                bx1.max(nx1),
                by1.max(ny1),
            );
            let merged_pixels = (merged.2 - merged.0) * (merged.3 - merged.1);
            if merged_pixels > MAX_BATCH_PIXELS as i32 && records.len() >= 1 {
                break;
            }
            records.push(to_gpu_record(&strokes[index]));
            bx0 = merged.0;
            by0 = merged.1;
            bx1 = merged.2;
            by1 = merged.3;
            index += 1;
        }

        let batch_w = (bx1 - bx0).max(0) as u32;
        let batch_h = (by1 - by0).max(0) as u32;
        batches.push(DispatchBatch {
            records,
            batch_x0: bx0 as f32,
            batch_y0: by0 as f32,
            batch_w,
            batch_h,
        });
    }
    batches
}

fn stroke_rect(stroke: &PendingStroke) -> (i32, i32, i32, i32) {
    let x0 = stroke.bbox_x0.floor() as i32;
    let y0 = stroke.bbox_y0.floor() as i32;
    let x1 = x0 + stroke.bbox_w as i32;
    let y1 = y0 + stroke.bbox_h as i32;
    (x0, y0, x1, y1)
}

fn to_gpu_record(stroke: &PendingStroke) -> GpuStrokeRecord {
    GpuStrokeRecord {
        stroke_from: stroke.from,
        stroke_to: stroke.to,
        step_count: stroke.step_count,
        bbox_x0: stroke.bbox_x0,
        bbox_y0: stroke.bbox_y0,
        bbox_w: stroke.bbox_w,
        bbox_h: stroke.bbox_h,
        _pad: 0,
    }
}

fn stroke_bbox(
    from: Point,
    to: Point,
    half_w: f32,
    half_h: f32,
    canvas_w: u32,
    canvas_h: u32,
) -> (f32, f32, u32, u32) {
    let min_x = from.x.min(to.x) - half_w;
    let max_x = from.x.max(to.x) + half_w;
    let min_y = from.y.min(to.y) - half_h;
    let max_y = from.y.max(to.y) + half_h;

    let x0 = min_x.floor().max(0.0) as i32;
    let y0 = min_y.floor().max(0.0) as i32;
    let x1 = max_x.ceil().min(canvas_w as f32) as i32;
    let y1 = max_y.ceil().min(canvas_h as f32) as i32;

    let w = (x1 - x0).max(0) as u32;
    let h = (y1 - y0).max(0) as u32;
    (x0 as f32, y0 as f32, w, h)
}

fn tool_id(tool: ToolKind) -> u32 {
    match tool {
        ToolKind::Pencil => 0,
        ToolKind::Brush => 1,
        ToolKind::Chalk => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Point;

    #[test]
    fn gpu_create_and_dot() {
        let mut gpu = GpuPainter::new(64, 64).expect("create");
        gpu.dot(10.0, 10.0);
        let rgba = gpu.read_rgba().expect("readback");
        assert_eq!(rgba.len(), 64 * 64 * 4);
    }

    #[test]
    fn gpu_dot_changes_pixels() {
        let mut gpu = GpuPainter::new(64, 64).expect("create");
        gpu.dot(32.0, 32.0);
        let rgba = gpu.read_rgba().expect("readback");
        let changed = rgba
            .chunks_exact(4)
            .filter(|p| p[0] != 255 || p[1] != 255 || p[2] != 255)
            .count();
        assert!(changed > 0, "dot should modify canvas pixels, got {changed} changed");
    }

    #[test]
    fn gpu_stroke_batch() {
        let mut gpu = GpuPainter::new(640, 480).expect("create");
        gpu.begin_batch();
        for i in 0..10 {
            gpu.stroke(Point::new(10.0, 10.0 + i as f32), Point::new(100.0, 10.0 + i as f32));
        }
        gpu.end_batch();
        let rgba = gpu.read_rgba().expect("readback");
        assert_eq!(rgba.len(), 640 * 480 * 4);
    }

    #[test]
    fn pack_nearby_strokes() {
        let strokes: Vec<PendingStroke> = (0..8)
            .map(|i| PendingStroke {
                from: [10.0, 10.0 + i as f32],
                to: [50.0, 10.0 + i as f32],
                step_count: 5,
                bbox_x0: 0.0,
                bbox_y0: 10.0 + i as f32,
                bbox_w: 60,
                bbox_h: 20,
            })
            .collect();
        let batches = pack_strokes(&strokes);
        assert!(batches.len() < strokes.len());
    }
}
