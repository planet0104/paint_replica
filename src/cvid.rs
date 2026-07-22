//! Decompress Kingsoft Paint cvid (Cinepak-in-BMP) textures from paper/*.dat and grnd/*.pcx.

const BMP_HEADER: usize = 54;
const CVID_FOURCC: u32 = 0x6469_7663;
const STRIP_OFFSET: usize = 22;

fn rb16(data: &[u8], pos: usize) -> u16 {
    ((data[pos] as u16) << 8) | data[pos + 1] as u16
}

fn rb24(data: &[u8], pos: usize) -> i32 {
    ((data[pos] as i32) << 16) | ((data[pos + 1] as i32) << 8) | data[pos + 2] as i32
}

fn clip_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

struct Strip {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    v4: Vec<[u8; 12]>,
    v1: Vec<[u8; 12]>,
}

impl Strip {
    fn new() -> Self {
        Self {
            x1: 0,
            y1: 0,
            x2: 0,
            y2: 0,
            v4: vec![[0u8; 12]; 256],
            v1: vec![[0u8; 12]; 256],
        }
    }
}

fn put_pixel(frame: &mut [u8], stride: usize, x: i32, y: i32, w: i32, h: i32, b: u8, g: u8, r: u8) {
    if (0..w).contains(&x) && (0..h).contains(&y) {
        let o = (y as usize) * stride + (x as usize) * 3;
        frame[o] = b;
        frame[o + 1] = g;
        frame[o + 2] = r;
    }
}

fn decode_codebook(codebook: &mut [[u8; 12]], chunk_id: u8, data: &[u8]) {
    let n = if chunk_id & 0x04 != 0 { 4usize } else { 6usize };
    let mut pos = 0usize;
    let eod = data.len();
    let mut flag = 0u32;
    let mut mask = 0u32;

    for entry in codebook.iter_mut() {
        if chunk_id & 0x01 != 0 {
            mask >>= 1;
            if mask == 0 {
                if pos + 4 > eod {
                    break;
                }
                flag = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                pos += 4;
                mask = 0x8000_0000;
            }
        }

        if chunk_id & 0x01 == 0 || flag & mask != 0 {
            if pos + n > eod {
                break;
            }
            if n == 4 {
                for k in 0..4 {
                    let y = data[pos];
                    pos += 1;
                    entry[k * 3] = y;
                    entry[k * 3 + 1] = y;
                    entry[k * 3 + 2] = y;
                }
            } else {
                let ys = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
                pos += 4;
                let u = data[pos] as i8;
                pos += 1;
                let v = data[pos] as i8;
                pos += 1;
                for (k, y) in ys.iter().enumerate() {
                    let y = *y as i32;
                    let u = i32::from(u);
                    let v = i32::from(v);
                    let r = clip_u8(y + v * 2);
                    let g = clip_u8(y - u / 2 - v);
                    let b = clip_u8(y + u * 2);
                    entry[k * 3] = b;
                    entry[k * 3 + 1] = g;
                    entry[k * 3 + 2] = r;
                }
            }
        }
    }
}

fn decode_vectors(frame: &mut [u8], width: i32, height: i32, strip: &Strip, chunk_id: u8, data: &[u8]) {
    let stride = (width * 3) as usize;
    let mut pos = 0usize;
    let eod = data.len();
    let mut flag = 0u32;
    let mut mask = 0u32;
    let (x1, y1, x2, y2) = (strip.x1, strip.y1, strip.x2, strip.y2);

    let mut y = y1;
    while y < y2 {
        let mut x = x1;
        while x < x2 {
            if chunk_id & 0x01 != 0 {
                mask >>= 1;
                if mask == 0 {
                    if pos + 4 > eod {
                        return;
                    }
                    flag = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    mask = 0x8000_0000;
                }
            }

            if chunk_id & 0x01 == 0 || flag & mask != 0 {
                if chunk_id & 0x02 == 0 {
                    mask >>= 1;
                    if mask == 0 {
                        if pos + 4 > eod {
                            return;
                        }
                        flag = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                        mask = 0x8000_0000;
                    }
                }

                if chunk_id & 0x02 != 0 || flag & mask == 0 {
                    if pos >= eod {
                        return;
                    }
                    let idx = data[pos] as usize;
                    pos += 1;
                    let p = strip.v1[idx];
                    let row_pairs = [(0, 3), (0, 3), (6, 9), (6, 9)];
                    for (dy, (o0, o1)) in row_pairs.into_iter().enumerate() {
                        for px in 0..2 {
                            put_pixel(
                                frame,
                                stride,
                                x + px,
                                y + dy as i32,
                                width,
                                height,
                                p[o0],
                                p[o0 + 1],
                                p[o0 + 2],
                            );
                        }
                        for px in 0..2 {
                            put_pixel(
                                frame,
                                stride,
                                x + 2 + px,
                                y + dy as i32,
                                width,
                                height,
                                p[o1],
                                p[o1 + 1],
                                p[o1 + 2],
                            );
                        }
                    }
                } else {
                    if pos + 4 > eod {
                        return;
                    }
                    let cb0 = strip.v4[data[pos] as usize];
                    let cb1 = strip.v4[data[pos + 1] as usize];
                    let cb2 = strip.v4[data[pos + 2] as usize];
                    let cb3 = strip.v4[data[pos + 3] as usize];
                    pos += 4;
                    let rows = [
                        (&cb0, 0, &cb1, 0),
                        (&cb0, 6, &cb1, 6),
                        (&cb2, 0, &cb3, 0),
                        (&cb2, 6, &cb3, 6),
                    ];
                    for (dy, (left, loff, right, roff)) in rows.into_iter().enumerate() {
                        let loff = loff as usize;
                        let roff = roff as usize;
                        for px in 0usize..2 {
                            let i = loff + px * 3;
                            put_pixel(
                                frame,
                                stride,
                                x + px as i32,
                                y + dy as i32,
                                width,
                                height,
                                left[i],
                                left[i + 1],
                                left[i + 2],
                            );
                        }
                        for px in 0usize..2 {
                            let i = roff + px * 3;
                            put_pixel(
                                frame,
                                stride,
                                x + 2 + px as i32,
                                y + dy as i32,
                                width,
                                height,
                                right[i],
                                right[i + 1],
                                right[i + 2],
                            );
                        }
                    }
                }
            }
            x += 4;
        }
        y += 4;
    }
}

fn decode_strip(frame: &mut [u8], width: i32, height: i32, strip: &mut Strip, data: &[u8]) -> Result<(), String> {
    if strip.x2 > width || strip.y2 > height {
        return Err("strip out of range".into());
    }
    let mut pos = 0usize;
    let eod = data.len();
    while pos + 4 <= eod {
        let chunk_id = data[pos];
        let chunk_size = rb24(data, pos + 1) - 4;
        pos += 4;
        if chunk_size < 0 {
            return Err("bad chunk size".into());
        }
        let end = (pos + chunk_size as usize).min(eod);
        let chunk = &data[pos..end];
        pos = end;

        if matches!(chunk_id, 0x20 | 0x21 | 0x24 | 0x25) {
            decode_codebook(&mut strip.v4, chunk_id, chunk);
        } else if matches!(chunk_id, 0x22 | 0x23 | 0x26 | 0x27) {
            decode_codebook(&mut strip.v1, chunk_id, chunk);
        } else if matches!(chunk_id, 0x30 | 0x31 | 0x32) {
            decode_vectors(frame, width, height, strip, chunk_id, chunk);
            return Ok(());
        }
    }
    Ok(())
}

fn cinepak_decode(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if data.len() < STRIP_OFFSET {
        return Err("payload too short".into());
    }
    let width = width as i32;
    let height = height as i32;
    let width4 = (width + 3) & !3;
    let height4 = (height + 3) & !3;
    let mut frame = vec![0u8; (width4 * height4 * 3) as usize];
    let mut strip = Strip::new();
    strip.x2 = width4;
    strip.y2 = height4;
    decode_strip(&mut frame, width4, height4, &mut strip, &data[STRIP_OFFSET..])?;

    let mut out = vec![0u8; (width * height * 3) as usize];
    for y in 0..height {
        let src = (y * width4 * 3) as usize;
        let dst = ((height - 1 - y) * width * 3) as usize;
        let len = (width * 3) as usize;
        out[dst..dst + len].copy_from_slice(&frame[src..src + len]);
    }
    Ok(out)
}

pub struct BgrTexture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl BgrTexture {
    fn sample_bgr(&self, x: u32, y: u32) -> [u8; 3] {
        let i = (((y % self.height) * self.width + x % self.width) * 3) as usize;
        [
            self.pixels[i + 2],
            self.pixels[i + 1],
            self.pixels[i],
        ]
    }

    /// Flat tiled RGBA strip (for UI previews or thumbnails).
    pub fn tiled_rgba_strip(&self, strip_w: u32, strip_h: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((strip_w * strip_h * 4) as usize);
        for y in 0..strip_h {
            for x in 0..strip_w {
                let [r, g, b] = self.sample_bgr(x, y);
                out.extend_from_slice(&[r, g, b, 255]);
            }
        }
        out
    }
}

pub fn decompress_cvid_file(data: &[u8]) -> Result<BgrTexture, String> {
    if data.len() < BMP_HEADER || &data[0..2] != b"BM" {
        return Err("not a BMP file".into());
    }
    let width = i32::from_le_bytes(data[18..22].try_into().unwrap()).unsigned_abs();
    let height = i32::from_le_bytes(data[22..26].try_into().unwrap()).unsigned_abs();
    let comp = u32::from_le_bytes(data[30..34].try_into().unwrap());
    if comp != CVID_FOURCC {
        return Err(format!("unsupported compression {comp:#x}"));
    }
    let pixels = cinepak_decode(&data[BMP_HEADER..], width, height)?;
    Ok(BgrTexture {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn decompress_paper1() {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("assets/paper/paper1.dat");
        if !path.exists() {
            return;
        }
        let data = std::fs::read(path).unwrap();
        let tex = decompress_cvid_file(&data).unwrap();
        assert_eq!(tex.width, 128);
        assert_eq!(tex.height, 128);
        assert_eq!(tex.pixels.len(), 128 * 128 * 3);
    }
}
