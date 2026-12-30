//! Archivos compatibles de una carpeta, en el orden natural del Explorador.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
pub const VIDEOS: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm"];

pub fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_video(path: &Path) -> bool { VIDEOS.contains(&ext(path).as_str()) }

pub fn is_media(path: &Path) -> bool { is_video(path) || IMAGES.contains(&ext(path).as_str()) }

/// Los archivos hermanos de `path`, con él incluido.
pub fn siblings(path: &Path) -> Vec<PathBuf> {
    let Some(entries) = path.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return vec![path.to_path_buf()];
    };
    let mut files: Vec<PathBuf> =
        entries.flatten().map(|e| e.path()).filter(|p| is_media(p) && p.is_file()).collect();
    files.sort_by(|a, b| natural(&name(a), &name(b)));
    files
}

pub fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Compara sin mayúsculas y con los números por su valor: `foto2` va antes que `foto10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (la.as_str(), lb.as_str());
    loop {
        let (Some(cx), Some(cy)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if cx.is_ascii_digit() && cy.is_ascii_digit() {
            let split = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let ((nx, rx), (ny, ry)) = (x.split_at(split(x)), y.split_at(split(y)));
            let (tx, ty) = (nx.trim_start_matches('0'), ny.trim_start_matches('0'));
            let order = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
            if order != Ordering::Equal {
                return order;
            }
            (x, y) = (rx, ry);
        } else {
            if cx != cy {
                return cx.cmp(&cy);
            }
            (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_by_value() {
        let mut v = ["foto10.png", "Foto2.png", "foto1.png", "año.png", "foto02b.png"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["año.png", "foto1.png", "Foto2.png", "foto02b.png", "foto10.png"]);
    }

    #[test]
    fn kinds_ignore_case() {
        assert!(is_video(Path::new("a.MKV")) && is_media(Path::new("b.JpG")));
        assert!(!is_media(Path::new("c.txt")) && !is_media(Path::new("png")));
    }
}
