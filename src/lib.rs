//! Kingsoft Paint (金山画王) style offscreen brush renderer.
//!
//! CPU-only drawing: load `paper/*.dat` and `grnd/A-*.pcx` assets, stamp strokes
//! onto an RGBA buffer. No GUI dependency required.
//!
//! # Quick start
//!
//! ```no_run
//! use paint_replica::{AssetLibrary, Brush, Painter, Point, Rgb, ToolKind};
//!
//! let assets = AssetLibrary::load("assets").expect("load assets");
//! let mut painter = Painter::new(assets, 640, 480);
//! painter.set_brush(Brush {
//!     tool: ToolKind::Pencil,
//!     paper_index: 0,
//!     color: Rgb::BLACK,
//!     scale: ToolKind::Pencil.default_scale(),
//! });
//! painter.stroke(Point { x: 10.0, y: 10.0 }, Point { x: 200.0, y: 180.0 });
//! let rgba = painter.canvas().rgba_bytes();
//! ```

pub mod assets;
pub mod canvas;
pub mod cvid;
pub mod painter;

pub use assets::{AssetLibrary, ToolKind};
pub use canvas::{Canvas, Point};
pub use cvid::{decompress_cvid_file, BgrTexture};
pub use painter::{Brush, Painter, Rgb};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub enum Error {
    Io(String),
    Decode(String),
    MissingAsset(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io error: {e}"),
            Error::Decode(e) => write!(f, "decode error: {e}"),
            Error::MissingAsset(e) => write!(f, "missing asset: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value.to_string())
    }
}
