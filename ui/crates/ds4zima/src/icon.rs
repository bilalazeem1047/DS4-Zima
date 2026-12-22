//! The app icon (the controller from the core's DS4W.ico), for the window and
//! the tray, and the white controller glyph the tray shows by default.

const ICO: &[u8] = include_bytes!("../../../../DS4Windows/DS4W.ico");

pub struct Rgba {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The `size` pixel, 32-bit bitmap entry of the icon.
pub fn app_icon(size: u8) -> Option<Rgba> {
    decode(ICO, size)
}

/// A white DS4 on a transparent background, drawn for exactly `size` pixels
/// (16, 20, 24 and 32 are what Windows asks for at 100 to 200 %).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn white_icon(size: u32) -> Rgba {
    const SUB: u32 = 8;
    let size = size.clamp(16, 256);
    let px = size as f32 / 32.0; // the drawing is on a 32 unit grid
    // edges of the cut-outs sit on whole pixels, so they stay sharp
    let snap = |u: f32| (u * px).round() / px;
    let pixel = 1.0 / px;
    let bar = (2.0 * px).round().max(2.0) / px;
    let arm = (6.0 * px).round().max(4.0) / px;
    let (dx, dy) = (snap(9.0 - bar / 2.0), snap(13.0 - bar / 2.0));
    let (cx, cy) = (dx + bar / 2.0, dy + bar / 2.0);
    let dpad = |x: f32, y: f32| {
        let (ax, ay) = ((x - cx).abs(), (y - cy).abs());
        (ax <= bar / 2.0 && ay <= arm / 2.0) || (ay <= bar / 2.0 && ax <= arm / 2.0)
    };
    let face = |x: f32, y: f32| {
        let (fx, fy) = (32.0 - cx, cy);
        if size < 32 {
            // four dots would blur into one; a single round button reads better
            (x - fx).hypot(y - fy) <= arm / 2.0 - pixel * 0.25
        } else {
            [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)].iter().any(|(ox, oy)| (x - fx - ox * 3.0).hypot(y - fy - oy * 3.0) <= 1.45)
        }
    };
    // the DS4's touchpad, a slot under the top edge; no room for it below 24 px
    let (pad_l, pad_t, pad_b) = (snap(13.0), snap(9.0), snap(14.0));
    let touchpad = |x: f32, y: f32| size >= 24 && x >= pad_l && x <= 32.0 - pad_l && y >= pad_t && y <= pad_b;
    let body = |x: f32, y: f32| {
        // left and right halves mirror each other
        let x = x.min(32.0 - x);
        let shoulders = capsule(x, y, (8.0, 12.5), (16.0, 12.5), 6.5);
        let grip = tapered(x, y, (8.0, 13.0), (4.5, 23.5), 6.5, 3.5);
        shoulders || grip
    };
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for col in 0..size {
            let mut hit = 0u32;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let x = (col as f32 + (sx as f32 + 0.5) / SUB as f32) / px;
                    let y = (row as f32 + (sy as f32 + 0.5) / SUB as f32) / px;
                    if body(x, y) && !dpad(x, y) && !face(x, y) && !touchpad(x, y) {
                        hit += 1;
                    }
                }
            }
            data.extend_from_slice(&[255, 255, 255, ((hit * 255) / (SUB * SUB)) as u8]);
        }
    }
    Rgba { data, width: size, height: size }
}

/// Within `r` of the segment from `a` to `b`.
fn capsule(x: f32, y: f32, a: (f32, f32), b: (f32, f32), r: f32) -> bool {
    tapered(x, y, a, b, r, r)
}

/// A capsule whose radius goes from `ra` at `a` to `rb` at `b`.
fn tapered(x: f32, y: f32, a: (f32, f32), b: (f32, f32), ra: f32, rb: f32) -> bool {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * vx + (y - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    (x - a.0 - vx * t).hypot(y - a.1 - vy * t) <= ra + (rb - ra) * t
}

fn decode(ico: &[u8], size: u8) -> Option<Rgba> {
    let count = u16::from_le_bytes([*ico.get(4)?, *ico.get(5)?]) as usize;
    let entry = (0..count).filter_map(|i| ico.get(6 + 16 * i..22 + 16 * i)).find(|e| e[0] == size)?;
    let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
    let header = ico.get(offset..offset + 40)?;
    // a BITMAPINFOHEADER with 32 bits per pixel; PNG entries are not handled
    if header[0..4] != 40u32.to_le_bytes() || header[14..16] != 32u16.to_le_bytes() {
        return None;
    }
    let side = usize::from(size);
    let pixels = ico.get(offset + 40..offset + 40 + side * side * 4)?;
    // rows run bottom-up, pixels are BGRA
    let data = pixels
        .chunks_exact(side * 4)
        .rev()
        .flat_map(|row| row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]))
        .collect();
    Some(Rgba { data, width: u32::from(size), height: u32::from(size) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_icon_decodes() {
        let icon = app_icon(64).expect("a 64 px bitmap entry");
        assert_eq!(icon.data.len(), 64 * 64 * 4);
        assert!(icon.data.chunks_exact(4).any(|p| p[3] == 255), "has opaque pixels");
        assert!(app_icon(7).is_none());
    }

    #[test]
    fn the_white_icon_is_white_on_nothing() {
        for size in [16, 20, 24, 32] {
            let icon = white_icon(size);
            assert_eq!((icon.width, icon.height, icon.data.len()), (size, size, (size * size * 4) as usize));
            assert!(icon.data.chunks_exact(4).all(|p| p[..3] == [255, 255, 255]));
            assert_eq!(icon.data[3], 0, "transparent corner");
            let alpha = |x: u32, y: u32| icon.data[((y * size + x) * 4 + 3) as usize];
            assert!((0..size).all(|y| (0..size).all(|x| alpha(x, y).abs_diff(alpha(size - 1 - x, y)) < 200 || y < size / 2 + 2)), "body is symmetric");
            let solid = icon.data.chunks_exact(4).filter(|p| p[3] == 255).count();
            assert!(solid as u32 > size * size / 5, "{size}: {solid} solid pixels");
        }
    }

    /// `DS4ZIMA_TRAY_PNG=dir cargo test dump_white_icon` writes raw RGBA to look at.
    #[test]
    fn dump_white_icon() {
        let Some(dir) = std::env::var_os("DS4ZIMA_TRAY_PNG") else { return };
        for size in [16, 20, 24, 32] {
            std::fs::write(std::path::Path::new(&dir).join(format!("tray{size}.rgba")), white_icon(size).data).unwrap();
        }
    }
}
