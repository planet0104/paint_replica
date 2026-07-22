//! Offscreen drawing example — no window, no egui.
//!
//! ```powershell
//! cargo run --example offscreen
//! ```

use paint_replica::{Brush, Painter, Point, Rgb, ToolKind};
use std::path::PathBuf;

fn main() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut painter = Painter::from_path(&assets, 640, 480).expect("load assets");

    for (tool, color, from, to) in [
        (
            ToolKind::Pencil,
            Rgb::BLACK,
            Point::new(40.0, 40.0),
            Point::new(600.0, 120.0),
        ),
        (
            ToolKind::Brush,
            Rgb::new(180, 40, 40),
            Point::new(40.0, 160.0),
            Point::new(600.0, 240.0),
        ),
        (
            ToolKind::Chalk,
            Rgb::new(40, 80, 200),
            Point::new(40.0, 280.0),
            Point::new(600.0, 360.0),
        ),
    ] {
        painter.set_brush(
            Brush {
                tool,
                paper_index: 0,
                color,
                scale: tool.default_scale(),
            }
            .with_scale(tool.default_scale()),
        );
        painter.stroke(from, to);
    }

    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/offscreen_demo.ppm");
    write_ppm(&out, painter.canvas().rgba_bytes(), 640, 480).expect("write ppm");
    println!("Wrote {}", out.display());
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
