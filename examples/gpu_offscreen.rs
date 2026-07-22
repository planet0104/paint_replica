//! GPU offscreen drawing example — stamps thousands of strokes on the GPU canvas.
//!
//! ```powershell
//! cargo run --example gpu_offscreen --features gpu
//! ```

use paint_replica::{Brush, GpuPainter, Point, Rgb, ToolKind};
use std::path::PathBuf;
use std::time::Instant;

fn main() -> paint_replica::Result<()> {
    let width = 640u32;
    let height = 480u32;
    let mut gpu = GpuPainter::new(width, height)?;

    gpu.set_brush(
        Brush {
            tool: ToolKind::Chalk,
            paper_index: 5,
            color: Rgb::new(126, 0, 232),
            scale: ToolKind::Chalk.default_scale(),
        }
        .with_scale(0.32),
    );

    let stroke_count = 3000usize;
    let t0 = Instant::now();
    gpu.begin_batch();
    for i in 0..stroke_count {
        let y = 20.0 + (i as f32 % 120.0);
        gpu.stroke(
            Point::new(20.0, y),
            Point::new(width as f32 - 20.0, y + 1.0),
        );
    }
    gpu.end_batch();
    let draw_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let rgba = gpu.read_rgba()?;
    let readback_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/gpu_offscreen_demo.ppm");
    write_ppm(&out, &rgba, width, height)?;
    println!("GPU strokes: {stroke_count}");
    println!("Draw + flush: {draw_ms:.1} ms");
    println!("Readback: {readback_ms:.1} ms");
    println!("Pending after batch: {}", gpu.pending_stamp_count());
    println!("Wrote {}", out.display());
    Ok(())
}

fn write_ppm(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    writeln!(file, "P6")?;
    writeln!(file, "{width} {height}")?;
    writeln!(file, "255")?;
    for px in rgba.chunks_exact(4) {
        file.write_all(&[px[0], px[1], px[2]])?;
    }
    Ok(())
}
