//! GPU offscreen canvas backend (`feature = "gpu"`).
//!
//! [`GpuPainter`] keeps the canvas on the GPU. Short strokes are merged into
//! batched compute dispatches when their bounding boxes fit; stamps within each
//! stroke are still applied in order inside the shader.

mod canvas;
mod context;
mod error_pipeline;
mod painter;
mod pipeline;
mod textures;

pub use canvas::GpuCanvas;
pub use context::{GpuContext, GPU_REQUIRED_FEATURES};
pub use error_pipeline::{ErrorBbox, ErrorPipeline};
pub use painter::GpuPainter;
pub use pipeline::{BatchParams, GpuStrokeRecord, StrokePipeline, StrokeParams};
pub use pipeline::{MAX_BATCH_PIXELS, MAX_STROKES_PER_DISPATCH};
pub use pipeline::StampPipeline;
