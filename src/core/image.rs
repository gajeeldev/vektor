//! Imagen en memoria, decodificación, recorte, composición y codificación.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use rune::image::{self, ImageLimits};
use rune::Pixels;

/// Lado máximo que Rune decodifica. Una imagen mayor se abre reducida.
const MAX_SIDE: u32 = 8192;
const MAX_FILE: u64 = 256 * 1024 * 1024;

#[derive(Clone)]
pub struct Img {
    pub w: u32,
    pub h: u32,
    pub rgba: Arc<[u8]>,
    pub pixels: Pixels,
    /// El archivo original era mayor que lo que se muestra.
    pub reduced: bool,
}

impl Img {
    pub fn new(w: u32, h: u32, rgba: Vec<u8>) -> Self {
        let rgba: Arc<[u8]> = rgba.into();
        Img { w, h, pixels: Pixels::from_shared(w, h, rgba.clone()), rgba, reduced: false }
    }

    /// Recorta a `[x, y, w, h]` en píxeles, ajustado a los límites. `None` si queda vacío.
    pub fn crop(&self, rect: [f32; 4]) -> Option<(Img, [u32; 2])> {
        let clamp = |v: f32, max: u32| v.round().clamp(0.0, max as f32) as u32;
        let (x0, y0) = (clamp(rect[0], self.w), clamp(rect[1], self.h));
        let (x1, y1) = (clamp(rect[0] + rect[2], self.w), clamp(rect[1] + rect[3], self.h));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for y in y0..y1 {
            let start = (y as usize * self.w as usize + x0 as usize) * 4;
            out.extend_from_slice(&self.rgba[start..start + w as usize * 4]);
        }
        let mut img = Img::new(w, h, out);
        img.reduced = self.reduced;
        Some((img, [x0, y0]))
    }
}

pub fn load(path: &Path) -> Result<Img, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("el archivo supera los 256 MB".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let limits = ImageLimits::new()
        .with_first_frame_only(true)
        .with_max_source_side(32_768)
        .with_max_source_pixels(268_435_456)
        .with_max_source_alloc(1 << 30);
    let info = image::probe_raster(&bytes, limits).map_err(|e| e.0)?;
    let (w, h, rgba) = image::raster_rgba_contain(&bytes, MAX_SIDE, MAX_SIDE, limits).map_err(|e| e.0)?;
    let mut img = Img::new(w, h, rgba);
    img.reduced = info.encoded_size.into_iter().max() > Some(w.max(h));
    Ok(img)
}

/// Pone `over` (alfa directo) encima de `base`. Donde `over` es transparente, `base` no cambia.
pub fn composite(base: &[u8], over: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    for (dst, src) in out.chunks_exact_mut(4).zip(over.chunks_exact(4)) {
        let sa = u32::from(src[3]);
        if sa == 0 {
            continue;
        }
        let da = u32::from(dst[3]);
        // Alfas en 0..=255*255.
        let back = da * (255 - sa);
        let total = sa * 255 + back;
        for i in 0..3 {
            let mixed = u32::from(src[i]) * sa * 255 + u32::from(dst[i]) * back;
            dst[i] = ((mixed + total / 2) / total) as u8;
        }
        dst[3] = ((total + 127) / 255) as u8;
    }
    out
}

/// Extensiones en las que Vektor sabe escribir.
pub fn can_write(path: &Path) -> bool {
    matches!(super::folder::ext(path).as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp")
}

fn encode(ext: &str, w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    match ext {
        "png" => image::encode_png_rgba8(w, h, rgba).map_err(|e| e.0),
        "webp" => image::encode_webp_lossless(w, h, rgba).map_err(|e| e.0),
        "jpg" | "jpeg" => image::encode_jpeg_rgb8(w, h, &over_white(rgba), 92).map_err(|e| e.0),
        "bmp" => Ok(encode_bmp(w, h, &over_white(rgba))),
        other => Err(format!("no se puede guardar como «{other}»")),
    }
}

fn over_white(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|p| {
            let a = u32::from(p[3]);
            [p[0], p[1], p[2]].map(|c| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8)
        })
        .collect()
}

/// BMP de 24 bits, sin compresión, de abajo arriba.
fn encode_bmp(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let row = w as usize * 3;
    let stride = row.div_ceil(4) * 4;
    let data = stride * h as usize;
    let mut out = Vec::with_capacity(54 + data);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(54 + data as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(data as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&[0; 8]);
    for line in rgb.chunks_exact(row).rev() {
        out.extend(line.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0]]));
        out.resize(out.len() + stride - row, 0);
    }
    out
}

/// Escribe en un temporal al lado y lo renombra, para no dejar a medias el original.
pub fn save(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let bytes = encode(&super::folder::ext(path), w, h, rgba)?;
    let mut name = path.file_name().ok_or("ruta sin nombre de archivo")?.to_os_string();
    name.push(format!(".vektor-{}.tmp", std::process::id()));
    let tmp = path.with_file_name(name);
    let written = fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, path));
    written.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Img {
        let rgba = (0..5 * 3u32).flat_map(|i| [i as u8 * 10, 255 - i as u8, 7, 255]).collect();
        Img::new(5, 3, rgba)
    }

    #[test]
    fn crop_takes_the_right_pixels_and_clamps() {
        let (c, at) = sample().crop([3.0, 1.0, 50.0, 50.0]).unwrap();
        assert_eq!((c.w, c.h, at), (2, 2, [3, 1]));
        assert_eq!(&c.rgba[..4], &sample().rgba[8 * 4..9 * 4]);
        assert!(sample().crop([9.0, 9.0, 4.0, 4.0]).is_none());
    }

    #[test]
    fn composite_keeps_untouched_pixels_and_blends() {
        let base = [10, 20, 30, 255, 0, 0, 0, 255, 9, 9, 9, 0];
        let over = [0, 0, 0, 0, 255, 255, 255, 128, 200, 100, 50, 255];
        assert_eq!(composite(&base, &over), [10, 20, 30, 255, 128, 128, 128, 255, 200, 100, 50, 255]);
    }

    #[test]
    fn every_format_round_trips() {
        let dir = std::env::temp_dir().join(format!("vektor-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let img = sample();
        for ext in ["png", "webp", "bmp", "jpg"] {
            let path = dir.join(format!("a.{ext}"));
            save(&path, img.w, img.h, &img.rgba).unwrap();
            let back = load(&path).unwrap();
            assert_eq!((back.w, back.h, back.reduced), (5, 3, false), "{ext}");
            if ext != "jpg" {
                assert_eq!(back.rgba, img.rgba, "{ext}");
            }
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4, "quedan temporales");
        assert!(save(&dir.join("a.gif"), 5, 3, &img.rgba).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_huge_image_opens_reduced() {
        let path = std::env::temp_dir().join(format!("vektor-huge-{}.png", std::process::id()));
        save(&path, 9000, 10, &[200; 9000 * 10 * 4]).unwrap();
        let img = load(&path);
        fs::remove_file(path).unwrap();
        let img = img.unwrap();
        assert!(img.reduced && img.w == MAX_SIDE, "{}", img.w);
    }
}
