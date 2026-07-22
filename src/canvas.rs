use crate::assets::ToolKind;
use crate::cvid::BgrTexture;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Top-down RGBA pixel buffer (R, G, B, A byte order).
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    pub fn new_white(width: u32, height: u32) -> Self {
        let pixels = vec![255u8; (width * height * 4) as usize];
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn clear_white(&mut self) {
        for px in self.pixels.chunks_mut(4) {
            px[0] = 255;
            px[1] = 255;
            px[2] = 255;
            px[3] = 255;
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Raw RGBA bytes, length `width * height * 4`.
    pub fn rgba_bytes(&self) -> &[u8] {
        &self.pixels
    }

    pub fn rgba_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    fn sample_paper_bgr(paper: &BgrTexture, x: i32, y: i32) -> [u8; 3] {
        let w = paper.width as i32;
        let h = paper.height as i32;
        let tx = x.rem_euclid(w) as u32;
        let ty = y.rem_euclid(h) as u32;
        let i = ((ty * paper.width + tx) * 3) as usize;
        [
            paper.pixels[i],
            paper.pixels[i + 1],
            paper.pixels[i + 2],
        ]
    }

    fn sample_grnd_bgr(grnd: &BgrTexture, u: f32, v: f32) -> [u8; 3] {
        let x = (u * grnd.width as f32).clamp(0.0, grnd.width as f32 - 1.0);
        let y = (v * grnd.height as f32).clamp(0.0, grnd.height as f32 - 1.0);
        let x0 = x.floor() as u32;
        let y0 = y.floor() as u32;
        let x1 = (x0 + 1).min(grnd.width - 1);
        let y1 = (y0 + 1).min(grnd.height - 1);
        let tx = x - x0 as f32;
        let ty = y - y0 as f32;

        let mut out = [0u8; 3];
        for c in 0u32..3 {
            let p00 = grnd.pixels[((y0 * grnd.width + x0) * 3 + c) as usize] as f32;
            let p10 = grnd.pixels[((y0 * grnd.width + x1) * 3 + c) as usize] as f32;
            let p01 = grnd.pixels[((y1 * grnd.width + x0) * 3 + c) as usize] as f32;
            let p11 = grnd.pixels[((y1 * grnd.width + x1) * 3 + c) as usize] as f32;
            let top = p00 * (1.0 - tx) + p10 * tx;
            let bot = p01 * (1.0 - tx) + p11 * tx;
            out[c as usize] = (top * (1.0 - ty) + bot * ty).round() as u8;
        }
        out
    }

    /// Standard source-over: out = src*opacity + dst*(255-opacity)
    #[inline]
    fn blend_channel(dst: u8, src: u8, opacity: u8) -> u8 {
        if opacity == 0 {
            return dst;
        }
        if opacity >= 255 {
            return src;
        }
        let o = opacity as u16;
        let inv = 255 - o;
        ((src as u16 * o + dst as u16 * inv + 127) / 255) as u8
    }

    fn stamp_opacity(tool: ToolKind, grnd_bgr: [u8; 3], paper_bgr: [u8; 3]) -> u8 {
        let lum = (grnd_bgr[0] as u16 + grnd_bgr[1] as u16 + grnd_bgr[2] as u16) / 3;
        let paper_lum = (paper_bgr[0] as u16 + paper_bgr[1] as u16 + paper_bgr[2] as u16) / 3;

        // grnd 是颗粒纹理：越暗表示墨越多（原版 grnd 并非白底 alpha 图）
        let grain = (255u16.saturating_sub(lum as u16)).min(255);

        let strength = match tool {
            ToolKind::Pencil => 220u16,
            ToolKind::Brush => 160u16,
            ToolKind::Chalk => 120u16,
        };

        // 纸张纹理影响着墨量（GetMyPixel 式调制），但不把黑色乘成 0
        let paper_factor = (paper_lum * 200 / 255 + 55).min(255);

        ((grain as u32 * strength as u32 * paper_factor as u32) / (255 * 255)).min(255) as u8
    }

    fn stamp_src_color(color: [u8; 3], grnd_bgr: [u8; 3], tool: ToolKind) -> [u8; 3] {
        let mix = match tool {
            ToolKind::Pencil => 0.15,
            ToolKind::Brush => 0.35,
            ToolKind::Chalk => 0.55,
        };
        [
            Self::mix_channel(color[0], grnd_bgr[2], mix),
            Self::mix_channel(color[1], grnd_bgr[1], mix),
            Self::mix_channel(color[2], grnd_bgr[0], mix),
        ]
    }

    fn mix_channel(base: u8, tex: u8, mix: f32) -> u8 {
        let b = base as f32;
        let t = tex as f32;
        (b * (1.0 - mix) + t * mix).round().clamp(0.0, 255.0) as u8
    }

    pub fn stamp(
        &mut self,
        cx: f32,
        cy: f32,
        scale: f32,
        tool: ToolKind,
        paper: &BgrTexture,
        grnd: &BgrTexture,
        color: [u8; 3],
    ) {
        let sw = (grnd.width as f32 * scale).max(2.0);
        let sh = (grnd.height as f32 * scale).max(2.0);
        let half_w = sw * 0.5;
        let half_h = sh * 0.5;
        let x0 = (cx - half_w).floor() as i32;
        let y0 = (cy - half_h).floor() as i32;
        let x1 = x0 + sw.ceil() as i32;
        let y1 = y0 + sh.ceil() as i32;

        for y in y0..y1 {
            if y < 0 || y >= self.height as i32 {
                continue;
            }
            for x in x0..x1 {
                if x < 0 || x >= self.width as i32 {
                    continue;
                }

                let u = (x as f32 + 0.5 - (cx - half_w)) / sw;
                let v = (y as f32 + 0.5 - (cy - half_h)) / sh;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    continue;
                }

                // 圆形软边，避免 128×128 方形边界
                let du = u - 0.5;
                let dv = v - 0.5;
                let edge = (1.0 - (du * du + dv * dv).sqrt() * 2.0).clamp(0.0, 1.0);
                let edge = edge * edge;

                let grnd_bgr = Self::sample_grnd_bgr(grnd, u, v);
                let paper_bgr = Self::sample_paper_bgr(paper, x, y);
                let mut opacity = Self::stamp_opacity(tool, grnd_bgr, paper_bgr);
                opacity = ((opacity as f32 * edge).round() as u32).min(255) as u8;
                if opacity < 4 {
                    continue;
                }

                let src = Self::stamp_src_color(color, grnd_bgr, tool);
                let pi = ((y as u32 * self.width + x as u32) * 4) as usize;

                self.pixels[pi] = Self::blend_channel(self.pixels[pi], src[0], opacity);
                self.pixels[pi + 1] = Self::blend_channel(self.pixels[pi + 1], src[1], opacity);
                self.pixels[pi + 2] = Self::blend_channel(self.pixels[pi + 2], src[2], opacity);
                self.pixels[pi + 3] = 255;
            }
        }
    }

    pub fn stroke_line(
        &mut self,
        from: Point,
        to: Point,
        spacing: f32,
        scale: f32,
        tool: ToolKind,
        paper: &BgrTexture,
        grnd: &BgrTexture,
        color: [u8; 3],
    ) {
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < 0.01 {
            self.stamp(from.x, from.y, scale, tool, paper, grnd, color);
            return;
        }
        let steps = (dist / spacing.max(0.25)).ceil() as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.stamp(
                from.x + dx * t,
                from.y + dy * t,
                scale,
                tool,
                paper,
                grnd,
                color,
            );
        }
    }
}
