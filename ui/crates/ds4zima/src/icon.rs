//! The app icon (the controller from the core's DS4W.ico), for the window and
//! the tray.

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
}
