use crate::assets::{AssetLibrary, ToolKind};
use crate::canvas::{Canvas, Point};

/// sRGB color (opaque).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }
}

/// Active brush parameters: tool, paper, color, and stamp scale.
#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub tool: ToolKind,
    pub paper_index: usize,
    pub color: Rgb,
    pub scale: f32,
}

impl Brush {
    pub fn pencil(paper_index: usize) -> Self {
        Self {
            tool: ToolKind::Pencil,
            paper_index,
            color: Rgb::BLACK,
            scale: ToolKind::Pencil.default_scale(),
        }
    }

    pub fn with_color(mut self, color: Rgb) -> Self {
        self.color = color;
        self
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

/// Offscreen painter: owns assets, canvas, and current brush settings.
pub struct Painter {
    assets: AssetLibrary,
    canvas: Canvas,
    brush: Brush,
}

impl Painter {
    /// Create a painter with built-in embedded textures.
    pub fn new(width: u32, height: u32) -> crate::Result<Self> {
        Ok(Self::with_assets(AssetLibrary::embedded()?, width, height))
    }

    pub fn with_assets(assets: AssetLibrary, width: u32, height: u32) -> Self {
        Self {
            assets,
            canvas: Canvas::new_white(width, height),
            brush: Brush::pencil(0),
        }
    }

    pub fn from_path(root: impl AsRef<std::path::Path>, width: u32, height: u32) -> crate::Result<Self> {
        Ok(Self::with_assets(AssetLibrary::load(root)?, width, height))
    }

    pub fn assets(&self) -> &AssetLibrary {
        &self.assets
    }

    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub fn canvas_mut(&mut self) -> &mut Canvas {
        &mut self.canvas
    }

    pub fn brush(&self) -> Brush {
        self.brush
    }

    pub fn set_brush(&mut self, brush: Brush) {
        self.brush = brush;
    }

    pub fn set_tool(&mut self, tool: ToolKind) {
        self.brush.tool = tool;
        self.brush.scale = tool.default_scale();
    }

    pub fn set_paper_index(&mut self, index: usize) {
        self.brush.paper_index = index.min(self.assets.paper_count().saturating_sub(1));
    }

    pub fn paper_count(&self) -> usize {
        self.assets.paper_count()
    }

    pub fn next_paper(&mut self) {
        let n = self.paper_count();
        if n > 0 {
            self.brush.paper_index = (self.brush.paper_index + 1) % n;
        }
    }

    pub fn clear(&mut self) {
        self.canvas.clear_white();
    }

    /// Stamp once at `(x, y)` with the current brush.
    pub fn dot(&mut self, x: f32, y: f32) {
        let brush = self.brush;
        let paper = self.assets.paper(brush.paper_index);
        let grnd = self.assets.grnd_for_tool(brush.tool);
        self.canvas.stamp(
            x,
            y,
            brush.scale,
            brush.tool,
            paper,
            grnd,
            brush.color.to_array(),
        );
    }

    /// Draw a stroke from `from` to `to` with the current brush.
    pub fn stroke(&mut self, from: Point, to: Point) {
        let brush = self.brush;
        let paper = self.assets.paper(brush.paper_index);
        let grnd = self.assets.grnd_for_tool(brush.tool);
        let stamp_size = grnd.width.min(grnd.height) as f32 * brush.scale;
        let spacing = brush.tool.stroke_spacing(stamp_size);
        self.canvas.stroke_line(
            from,
            to,
            spacing,
            brush.scale,
            brush.tool,
            paper,
            grnd,
            brush.color.to_array(),
        );
    }

    /// RGBA tiled preview for paper at `paper_index` (does not change the active brush).
    pub fn paper_preview_rgba_at(
        &self,
        paper_index: usize,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        self.assets
            .paper(paper_index)
            .tiled_rgba_strip(width, height)
    }

    /// RGBA preview strip for the currently selected paper (tiled texture).
    pub fn paper_preview_rgba(&self, width: u32, height: u32) -> Vec<u8> {
        self.paper_preview_rgba_at(self.brush.paper_index, width, height)
    }
}
