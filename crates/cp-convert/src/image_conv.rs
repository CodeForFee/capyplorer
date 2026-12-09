use crate::{output_path, BatchResult};
use cp_core::{Cancel, Error, Progress, Result};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use serde::Deserialize;
use std::io::BufWriter;
use std::path::Path;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ImgFormat {
    Png,
    Jpeg,
    Webp,
    Avif,
    Ico,
    Bmp,
    Tiff,
    Gif,
}

impl ImgFormat {
    fn ext(self) -> &'static str {
        match self {
            ImgFormat::Png => "png",
            ImgFormat::Jpeg => "jpg",
            ImgFormat::Webp => "webp",
            ImgFormat::Avif => "avif",
            ImgFormat::Ico => "ico",
            ImgFormat::Bmp => "bmp",
            ImgFormat::Tiff => "tiff",
            ImgFormat::Gif => "gif",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageOpts {
    pub format: ImgFormat,
    /// 1-100, for JPEG/WebP/AVIF.
    #[serde(default = "default_quality")]
    pub quality: u8,
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
    #[serde(default)]
    pub out_dir: Option<String>,
}

fn default_quality() -> u8 {
    85
}

/// Decode with EXIF orientation applied. Falls back to Windows codecs (WIC)
/// for formats the Rust decoders don't handle: HEIC, camera RAW, JXR...
/// Re-encoding from pixels also drops all metadata (EXIF/GPS) from the output.
pub fn load(path: &Path) -> Result<DynamicImage> {
    let native = (|| -> std::result::Result<DynamicImage, image::ImageError> {
        let mut dec = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = dec.orientation()?;
        let mut img = DynamicImage::from_decoder(dec)?;
        img.apply_orientation(orientation);
        Ok(img)
    })();
    match native {
        Ok(img) => Ok(img),
        Err(_) => {
            let (w, h, px) = cp_shell::wic_decode(&path.to_string_lossy())?;
            RgbaImage::from_raw(w, h, px).map(DynamicImage::ImageRgba8).ok_or_else(|| Error::Other("bad image buffer".into()))
        }
    }
}

pub fn convert_one(src: &Path, opts: &ImageOpts) -> Result<String> {
    let mut img = load(src)?;
    let (mw, mh) = (opts.max_width.unwrap_or(u32::MAX), opts.max_height.unwrap_or(u32::MAX));
    if img.width() > mw || img.height() > mh {
        img = img.resize(mw.min(img.width()), mh.min(img.height()), image::imageops::FilterType::Lanczos3);
    }
    if opts.format == ImgFormat::Ico && (img.width() > 256 || img.height() > 256) {
        img = img.resize(256, 256, image::imageops::FilterType::Lanczos3);
    }
    let out = output_path(src, opts.out_dir.as_deref(), opts.format.ext());
    let q = opts.quality.clamp(1, 100);
    let write = |bytes: &[u8]| std::fs::write(&out, bytes).map_err(Error::from);
    match opts.format {
        ImgFormat::Jpeg => {
            let mut w = BufWriter::new(std::fs::File::create(&out)?);
            JpegEncoder::new_with_quality(&mut w, q).encode_image(&img.to_rgb8()).map_err(Error::other)?;
        }
        ImgFormat::Webp => {
            let rgba = img.to_rgba8();
            let mem = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height()).encode(q as f32);
            write(&mem)?;
        }
        ImgFormat::Avif => {
            use rgb::FromSlice;
            let rgba = img.to_rgba8();
            let (w, h) = (rgba.width() as usize, rgba.height() as usize);
            let enc = ravif::Encoder::new().with_quality(q as f32).with_speed(7);
            let res = enc.encode_rgba(ravif::Img::new(rgba.as_raw().as_rgba(), w, h)).map_err(Error::other)?;
            write(&res.avif_file)?;
        }
        f => {
            let fmt = match f {
                ImgFormat::Png => ImageFormat::Png,
                ImgFormat::Ico => ImageFormat::Ico,
                ImgFormat::Bmp => ImageFormat::Bmp,
                ImgFormat::Tiff => ImageFormat::Tiff,
                _ => ImageFormat::Gif,
            };
            // BMP/GIF/ICO encoders want 8-bit RGBA
            let img = DynamicImage::ImageRgba8(img.to_rgba8());
            let mut w = BufWriter::new(std::fs::File::create(&out)?);
            img.write_to(&mut w, fmt).map_err(Error::other)?;
        }
    }
    Ok(out.to_string_lossy().into_owned())
}

pub fn convert(paths: &[String], opts: &ImageOpts, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> BatchResult {
    let mut r = BatchResult::default();
    for (i, p) in paths.iter().enumerate() {
        if cancel.is_cancelled() {
            r.errors.push("cancelled".into());
            break;
        }
        progress(Progress { done: i as u64, total: paths.len() as u64, message: p.clone() });
        match convert_one(Path::new(p), opts) {
            Ok(o) => r.outputs.push(o),
            Err(e) => r.errors.push(format!("{p}: {e}")),
        }
    }
    progress(Progress { done: paths.len() as u64, total: paths.len() as u64, message: String::new() });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_formats() {
        let d = std::env::temp_dir().join(format!("cpconv-img-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("src.png");
        let img = RgbaImage::from_fn(300, 200, |x, y| image::Rgba([x as u8, y as u8, 128, 255]));
        img.save(&src).unwrap();
        for f in [ImgFormat::Png, ImgFormat::Jpeg, ImgFormat::Webp, ImgFormat::Avif, ImgFormat::Ico, ImgFormat::Bmp, ImgFormat::Tiff, ImgFormat::Gif] {
            let o = convert_one(&src, &ImageOpts { format: f, quality: 70, max_width: Some(150), max_height: None, out_dir: None }).unwrap();
            assert!(std::fs::metadata(&o).unwrap().len() > 0, "{f:?}");
            if !matches!(f, ImgFormat::Avif) {
                let back = image::open(&o).unwrap();
                assert_eq!(back.width(), 150, "{f:?} resized keeping aspect");
                assert_eq!(back.height(), 100);
            }
        }
        // second PNG conversion does not overwrite the first
        let o = convert_one(&src, &ImageOpts { format: ImgFormat::Png, quality: 85, max_width: None, max_height: None, out_dir: None }).unwrap();
        assert!(o.ends_with("src (2).png") || o.ends_with("src (3).png"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
