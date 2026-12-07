use std::path::Path;

use image::ImageEncoder;

use crate::error::AppError;

pub const THUMB_MAX_SIDE: u32 = 512;
const JPEG_QUALITY: u8 = 85;

fn key_for(src: &Path, max_side: u32, ext: &str) -> Result<String, AppError> {
    let meta = std::fs::metadata(src)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut hasher = blake3::Hasher::new();
    hasher.update(src.to_string_lossy().as_bytes());
    hasher.update(&modified.to_le_bytes());
    hasher.update(&meta.len().to_le_bytes());
    hasher.update(&max_side.to_le_bytes());
    Ok(format!("{}.{ext}", &hasher.finalize().to_hex()[..16]))
}

pub fn ensure_thumb(cache_dir: &Path, src: &Path, max_side: u32) -> Result<String, AppError> {
    let key = key_for(src, max_side, "jpg")?;
    let target = cache_dir.join(&key);
    if target.is_file() {
        return Ok(key);
    }
    let img = image::open(src).map_err(|e| AppError::Format(format!("{}: {e}", src.display())))?;
    let rgb = img.thumbnail(max_side, max_side).to_rgb8();
    let tmp = cache_dir.join(format!("{key}.tmp"));
    {
        let file = std::fs::File::create(&tmp)?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            JPEG_QUALITY,
        );
        encoder
            .encode_image(&rgb)
            .map_err(|e| AppError::Format(format!("{}: {e}", src.display())))?;
    }
    std::fs::rename(&tmp, &target)?;
    Ok(key)
}

/// Like `ensure_thumb`, but keeps the alpha channel by storing a PNG (track outlines are
/// white lines on a transparent background).
pub fn ensure_outline_thumb(
    cache_dir: &Path,
    src: &Path,
    max_side: u32,
) -> Result<String, AppError> {
    let key = key_for(src, max_side, "png")?;
    let target = cache_dir.join(&key);
    if target.is_file() {
        return Ok(key);
    }
    let img = image::open(src).map_err(|e| AppError::Format(format!("{}: {e}", src.display())))?;
    let rgba = img.thumbnail(max_side, max_side).to_rgba8();
    let tmp = cache_dir.join(format!("{key}.tmp"));
    {
        let file = std::fs::File::create(&tmp)?;
        image::codecs::png::PngEncoder::new(std::io::BufWriter::new(file))
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| AppError::Format(format!("{}: {e}", src.display())))?;
    }
    std::fs::rename(&tmp, &target)?;
    Ok(key)
}

pub fn content_type(key: &str) -> &'static str {
    if key.ends_with(".png") {
        "image/png"
    } else {
        "image/jpeg"
    }
}

pub fn is_valid_key(key: &str) -> bool {
    match key
        .strip_suffix(".jpg")
        .or_else(|| key.strip_suffix(".png"))
    {
        Some(hex) => {
            hex.len() == 16
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }
        None => false,
    }
}

pub fn read_thumb(cache_dir: &Path, key: &str) -> Option<Vec<u8>> {
    if !is_valid_key(key) {
        return None;
    }
    std::fs::read(cache_dir.join(key)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    #[test]
    fn creates_downscaled_jpeg_and_reuses_it() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let cache = tmp.path().join("thumbs");
        std::fs::create_dir_all(&cache).unwrap();
        let src = ac.root.join("content/tracks/spa/ui/preview.png");

        let key = ensure_thumb(&cache, &src, 64).unwrap();
        assert!(is_valid_key(&key), "{key}");
        let img = image::open(cache.join(&key)).unwrap();
        assert_eq!((img.width(), img.height()), (64, 36));

        let modified = std::fs::metadata(cache.join(&key))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(ensure_thumb(&cache, &src, 64).unwrap(), key);
        assert_eq!(
            std::fs::metadata(cache.join(&key))
                .unwrap()
                .modified()
                .unwrap(),
            modified
        );
    }

    #[test]
    fn key_changes_with_size_parameter() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let src = ac.root.join("content/tracks/spa/ui/preview.png");
        assert_ne!(
            ensure_thumb(tmp.path(), &src, 64).unwrap(),
            ensure_thumb(tmp.path(), &src, 32).unwrap()
        );
    }

    #[test]
    fn unreadable_image_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("bad.jpg");
        std::fs::write(&src, b"not an image").unwrap();
        assert!(ensure_thumb(tmp.path(), &src, 64).is_err());
    }

    #[test]
    fn key_validation_blocks_traversal() {
        assert!(is_valid_key("0123456789abcdef.jpg"));
        assert!(is_valid_key("0123456789abcdef.png"));
        assert_eq!(content_type("0123456789abcdef.png"), "image/png");
        assert_eq!(content_type("0123456789abcdef.jpg"), "image/jpeg");
        for bad in [
            "../secret.jpg",
            "../secret.png",
            "0123456789abcdef.gif",
            "x/0123456789abcdef.png",
            "0123456789ABCDEF.jpg",
            "",
            "x/0123456789abcdef.jpg",
        ] {
            assert!(!is_valid_key(bad), "{bad}");
        }
        assert!(read_thumb(Path::new("."), "../Cargo.toml").is_none());
    }

    #[test]
    fn outline_thumb_is_png_with_transparency() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let cache = tmp.path().join("thumbs");
        std::fs::create_dir_all(&cache).unwrap();
        let src = ac.root.join("content/tracks/spa/ui/outline.png");

        let key = ensure_outline_thumb(&cache, &src, 64).unwrap();
        assert!(key.ends_with(".png") && is_valid_key(&key), "{key}");
        let bytes = read_thumb(&cache, &key).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
        let img = image::load_from_memory(&bytes).unwrap();
        assert!(img.color().has_alpha());
        let rgba = img.to_rgba8();
        assert!(rgba.pixels().any(|p| p.0[3] == 0), "no transparent pixel");
        assert!(rgba.pixels().any(|p| p.0[3] == 255), "no opaque pixel");
    }
}
