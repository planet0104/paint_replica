mod fonts {
    use std::path::Path;

    pub fn setup_chinese_fonts(ctx: &egui::Context) {
        let candidates = [
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\msyhbd.ttc",
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\simsun.ttc",
            r"C:\Windows\Fonts\msjh.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        ];

        let mut font_data = None;
        for path in candidates {
            let p = Path::new(path);
            if p.exists() {
                if let Ok(bytes) = std::fs::read(p) {
                    font_data = Some(bytes);
                    break;
                }
            }
        }

        let Some(bytes) = font_data else {
            return;
        };

        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "cjk".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );

        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "cjk".to_owned());
        }

        ctx.set_fonts(fonts);
    }
}

use eframe::egui;
use paint_replica::{Brush, Point, Rgb, ToolKind};

#[cfg(not(feature = "gpu"))]
use paint_replica::Painter;

#[cfg(feature = "gpu")]
use paint_replica::{GpuContext, GpuPainter};

const CANVAS_W: u32 = 640;
const CANVAS_H: u32 = 480;
const PAPER_PREVIEW_W: u32 = 200;
const PAPER_PREVIEW_H: u32 = 28;

fn rgba_to_color_image(width: u32, height: u32, rgba: &[u8]) -> egui::ColorImage {
    let pixels = rgba
        .chunks_exact(4)
        .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    egui::ColorImage {
        size: [width as usize, height as usize],
        pixels,
    }
}

/// 调用 `paper_preview_rgba_at` 生成侧栏纸纹预览条纹理。
#[cfg(not(feature = "gpu"))]
fn paper_strip_color_image(painter: &Painter, paper_index: usize) -> egui::ColorImage {
    let rgba = painter.paper_preview_rgba_at(paper_index, PAPER_PREVIEW_W, PAPER_PREVIEW_H);
    rgba_to_color_image(PAPER_PREVIEW_W, PAPER_PREVIEW_H, &rgba)
}

#[cfg(feature = "gpu")]
fn paper_strip_color_image(painter: &GpuPainter, paper_index: usize) -> egui::ColorImage {
    let rgba = painter.paper_preview_rgba_at(paper_index, PAPER_PREVIEW_W, PAPER_PREVIEW_H);
    rgba_to_color_image(PAPER_PREVIEW_W, PAPER_PREVIEW_H, &rgba)
}

#[cfg(not(feature = "gpu"))]
struct PaintApp {
    painter: Painter,
    texture: Option<egui::TextureHandle>,
    paper_preview: Option<egui::TextureHandle>,
    paper_preview_for: Option<usize>,
    color: egui::Color32,
    last_pos: Option<Point>,
}

#[cfg(feature = "gpu")]
struct PaintApp {
    painter: GpuPainter,
    render_state: eframe::egui_wgpu::RenderState,
    canvas_texture: egui::TextureId,
    paper_preview: Option<egui::TextureHandle>,
    paper_preview_for: Option<usize>,
    color: egui::Color32,
    last_pos: Option<Point>,
    gpu_name: String,
}

#[cfg(not(feature = "gpu"))]
impl PaintApp {
    fn new(painter: Painter) -> Self {
        Self {
            painter,
            texture: None,
            paper_preview: None,
            paper_preview_for: None,
            color: egui::Color32::BLACK,
            last_pos: None,
        }
    }

    fn backend_label(&self) -> &'static str {
        "CPU"
    }

    fn resource_label(&self) -> String {
        if self.painter.assets().is_embedded() {
            "内置".to_owned()
        } else {
            self.painter.assets().root.display().to_string()
        }
    }

    fn refresh_canvas(&mut self, ctx: &egui::Context) {
        let canvas = self.painter.canvas();
        let image = rgba_to_color_image(canvas.width(), canvas.height(), canvas.rgba_bytes());
        match &mut self.texture {
            Some(tex) => tex.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture = Some(ctx.load_texture(
                    "canvas",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
        }
    }

    fn draw_canvas(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let tex = self.texture.as_ref().unwrap();
        ui.painter().image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

#[cfg(feature = "gpu")]
impl PaintApp {
    fn new(
        painter: GpuPainter,
        render_state: eframe::egui_wgpu::RenderState,
        canvas_texture: egui::TextureId,
        gpu_name: String,
    ) -> Self {
        Self {
            painter,
            render_state,
            canvas_texture,
            paper_preview: None,
            paper_preview_for: None,
            color: egui::Color32::BLACK,
            last_pos: None,
            gpu_name,
        }
    }

    fn backend_label(&self) -> &'static str {
        "GPU"
    }

    fn resource_label(&self) -> String {
        format!("内置 / {}", self.gpu_name)
    }

    fn refresh_canvas(&mut self, _ctx: &egui::Context) {}

    fn draw_canvas(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        ui.painter().image(
            self.canvas_texture,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

impl PaintApp {
    fn refresh_paper_preview(&mut self, ctx: &egui::Context) {
        let index = self.painter.brush().paper_index;
        if self.paper_preview_for == Some(index) {
            return;
        }
        let image = paper_strip_color_image(&self.painter, index);
        match &mut self.paper_preview {
            Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
            None => {
                self.paper_preview = Some(ctx.load_texture(
                    "paper_preview",
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        self.paper_preview_for = Some(index);
    }

    fn paper_picker(
        ui: &mut egui::Ui,
        preview: &egui::TextureHandle,
        index: usize,
        total: usize,
    ) -> bool {
        ui.label("纸张材质");
        ui.label(format!("点击切换 ({}/{})", index + 1, total));
        let size = egui::vec2(PAPER_PREVIEW_W as f32, PAPER_PREVIEW_H as f32);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let clicked = response.clicked();

        ui.painter().rect_stroke(
            rect.expand(1.0),
            2.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(120)),
            egui::StrokeKind::Outside,
        );
        ui.painter().image(
            preview.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        clicked
    }

    fn sync_brush_color(&mut self) {
        let brush = self.painter.brush();
        self.painter.set_brush(Brush {
            color: Rgb::new(self.color.r(), self.color.g(), self.color.b()),
            ..brush
        });
    }
}

impl eframe::App for PaintApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(feature = "gpu")]
        {
            let _ = self.painter.flush();
            self.render_state
                .renderer
                .write()
                .free_texture(&self.canvas_texture);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.refresh_paper_preview(ctx);

        egui::SidePanel::left("tools")
            .default_width(240.0)
            .show(ctx, |ui| {
                ui.heading("金山画王 材质复刻");
                ui.label(format!("后端: {}", self.backend_label()));
                ui.label(format!("资源: {}", self.resource_label()));
                ui.separator();

                ui.label("工具");
                let mut brush = self.painter.brush();
                for t in ToolKind::ALL {
                    if ui.selectable_value(&mut brush.tool, t, t.label()).clicked() {
                        brush.scale = t.default_scale();
                        self.painter.set_brush(brush);
                        self.last_pos = None;
                    }
                }
                self.painter.set_brush(brush);

                ui.separator();
                let total = self.painter.paper_count();
                let paper_index = self.painter.brush().paper_index;
                if let Some(preview) = self.paper_preview.as_ref() {
                    if Self::paper_picker(ui, preview, paper_index, total) {
                        self.painter.next_paper();
                        self.paper_preview_for = None;
                    }
                }

                ui.separator();
                ui.label("颜色");
                egui::color_picker::color_picker_color32(
                    ui,
                    &mut self.color,
                    egui::color_picker::Alpha::Opaque,
                );
                self.sync_brush_color();

                ui.separator();
                ui.label("笔刷大小");
                let mut brush = self.painter.brush();
                if ui
                    .add(egui::Slider::new(&mut brush.scale, 0.1..=1.5).step_by(0.02))
                    .changed()
                {
                    self.painter.set_brush(brush);
                }

                ui.separator();
                if ui.button("清空画布").clicked() {
                    self.painter.clear();
                    self.last_pos = None;
                }

                ui.separator();
                ui.label("在右侧白色画布上拖动绘制。");
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.refresh_canvas(ctx);

            let tex_size = egui::vec2(CANVAS_W as f32, CANVAS_H as f32);
            let (rect, response) = ui.allocate_exact_size(tex_size, egui::Sense::drag());
            self.draw_canvas(ui, rect);

            if let Some(pointer) = response.interact_pointer_pos() {
                let local = Point::new(pointer.x - rect.min.x, pointer.y - rect.min.y);
                if rect.contains(pointer) {
                    self.sync_brush_color();
                    if let Some(last) = self.last_pos {
                        self.painter.stroke(last, local);
                    } else {
                        self.painter.dot(local.x, local.y);
                    }
                    self.last_pos = Some(local);
                    ctx.request_repaint();
                }
            }

            if response.drag_stopped() || ctx.input(|i| !i.pointer.primary_down()) {
                self.last_pos = None;
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(feature = "gpu")]
    let options = gpu_native_options();

    #[cfg(not(feature = "gpu"))]
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 720.0])
            .with_title("Paint Replica - 金山画王材质"),
        ..Default::default()
    };

    eframe::run_native(
        "paint_replica",
        options,
        Box::new(|cc| {
            fonts::setup_chinese_fonts(&cc.egui_ctx);

            #[cfg(feature = "gpu")]
            {
                let render_state = cc
                    .wgpu_render_state
                    .as_ref()
                    .expect("eframe wgpu render state");
                let gpu_ctx = GpuContext::from_parts(
                    render_state.device.clone(),
                    render_state.queue.clone(),
                    render_state.adapter.clone(),
                );
                let gpu_name = gpu_ctx.adapter_label();
                let painter =
                    GpuPainter::with_context(gpu_ctx, CANVAS_W, CANVAS_H).expect("gpu painter");
                let canvas_texture = render_state.renderer.write().register_native_texture(
                    &render_state.device,
                    painter.canvas_texture_view(),
                    wgpu::FilterMode::Nearest,
                );
                return Ok(Box::new(PaintApp::new(
                    painter,
                    render_state.clone(),
                    canvas_texture,
                    gpu_name,
                )));
            }

            #[cfg(not(feature = "gpu"))]
            {
                use paint_replica::Painter;
                use std::path::PathBuf;

                let painter = if let Some(root) = std::env::args().nth(1).map(PathBuf::from) {
                    Painter::from_path(&root, CANVAS_W, CANVAS_H).unwrap_or_else(|e| {
                        eprintln!("Failed to load assets from {}: {e}", root.display());
                        eprintln!("Usage: paint_replica [path/to/assets]");
                        std::process::exit(1);
                    })
                } else {
                    Painter::new(CANVAS_W, CANVAS_H).expect("embedded assets")
                };
                Ok(Box::new(PaintApp::new(painter)))
            }
        }),
    )
}

#[cfg(feature = "gpu")]
fn gpu_native_options() -> eframe::NativeOptions {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
    use paint_replica::GPU_REQUIRED_FEATURES;
    use std::sync::Arc;

    let mut wgpu_options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.device_descriptor = Arc::new(|adapter| {
            let base_limits = if adapter.get_info().backend == wgpu::Backend::Gl {
                wgpu::Limits::downlevel_webgl2_defaults()
            } else {
                wgpu::Limits::default()
            };
            wgpu::DeviceDescriptor {
                label: Some("egui wgpu device"),
                required_features: GPU_REQUIRED_FEATURES,
                required_limits: wgpu::Limits {
                    max_texture_dimension_2d: 8192,
                    ..base_limits
                },
                memory_hints: wgpu::MemoryHints::default(),
            }
        });
    }

    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 720.0])
            .with_title("Paint Replica - 金山画王材质 (GPU)"),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    }
}
