//! Benchmark: 10_000 varied strokes on the GPU offscreen canvas.
//!
//! ```powershell
//! cargo run --example gpu_benchmark --features gpu --release
//! ```

use paint_replica::{Brush, GpuPainter, Point, Rgb, ToolKind};
use std::time::Instant;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const STROKE_COUNT: usize = 10_000;

fn main() -> paint_replica::Result<()> {
    let mut gpu = GpuPainter::new(WIDTH, HEIGHT)?;
    println!("GPU adapter: {}", gpu.context().adapter_label());

    gpu.set_brush(
        Brush {
            tool: ToolKind::Chalk,
            paper_index: 5,
            color: Rgb::new(126, 0, 232),
            scale: ToolKind::Chalk.default_scale(),
        }
        .with_scale(0.32),
    );

    let t0 = Instant::now();
    gpu.begin_batch();
    for i in 0..STROKE_COUNT {
        let (from, to) = varied_stroke(i, WIDTH as f32, HEIGHT as f32);
        gpu.stroke(from, to);
    }
    let stamp_count = gpu.pending_stamp_count();
    let stroke_count = gpu.pending_stroke_count();
    let dispatch_count = gpu.pending_dispatch_count();
    let queue_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let flushed_strokes = gpu.end_batch();
    let flush_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let flushed_dispatches = gpu.last_dispatch_count();

    let t2 = Instant::now();
    let _rgba = gpu.read_rgba()?;
    let readback_ms = t2.elapsed().as_secs_f64() * 1000.0;

    println!("Strokes: {STROKE_COUNT}");
    println!("Stamps (estimated): {stamp_count}");
    println!("Queued strokes: {stroke_count}");
    println!("Planned dispatches: {dispatch_count}");
    println!("Flushed strokes: {flushed_strokes}");
    println!("Flushed dispatches: {flushed_dispatches}");
    println!("Queue strokes: {queue_ms:.1} ms");
    println!("GPU flush: {flush_ms:.1} ms");
    println!("Readback: {readback_ms:.1} ms");
    println!("Total draw (queue + flush): {:.1} ms", queue_ms + flush_ms);
    Ok(())
}

fn varied_stroke(index: usize, width: f32, height: f32) -> (Point, Point) {
    let i = index as f32;
    let y = 10.0 + (i * 17.0) % (height - 20.0);
    let length = 20.0 + (i * 29.0) % (width * 0.75);
    let x0 = 10.0 + (i * 23.0) % (width - length - 20.0);
    let dy = (i * 7.0) % 11.0 - 5.0;
    (
        Point::new(x0, y),
        Point::new(x0 + length, (y + dy).clamp(10.0, height - 10.0)),
    )
}
