use crate::{sta, win_err};
use cp_core::{Error, Result};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::ImageEncoder;
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThumbMode {
    /// Real thumbnail when the shell has one, icon otherwise.
    Thumb,
    /// Always the icon (fast; never triggers cloud downloads).
    Icon,
}

/// PNG bytes of the shell thumbnail/icon of `path`, at most `size`×`size`.
/// Uses the same thumbnail cache as Explorer, so repeat visits are instant.
pub fn thumbnail(path: &str, size: u32, mode: ThumbMode) -> Result<Vec<u8>> {
    let path = path.to_string();
    sta::imaging().run(move || unsafe { thumb_sta(&path, size, mode) })
}

unsafe fn thumb_sta(path: &str, size: u32, mode: ThumbMode) -> Result<Vec<u8>> {
    let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(win_err)?;
    let flags = match mode {
        ThumbMode::Thumb => SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
        ThumbMode::Icon => SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
    };
    let s = size.clamp(16, 1024) as i32;
    let hbmp = factory.GetImage(SIZE { cx: s, cy: s }, flags).map_err(win_err)?;
    let res = bitmap_to_png(hbmp);
    let _ = DeleteObject(hbmp.into());
    res
}

unsafe fn bitmap_to_png(hbmp: HBITMAP) -> Result<Vec<u8>> {
    let mut bm = BITMAP::default();
    if GetObjectW(hbmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
        return Err(Error::Other("GetObject failed".into()));
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(hdc, hbmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, hdc);
    if lines == 0 {
        return Err(Error::Other("GetDIBits failed".into()));
    }
    bgra_premul_to_rgba(&mut px);
    let mut out = Vec::with_capacity(px.len() / 3);
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(&px, w as u32, h as u32, image::ExtendedColorType::Rgba8)
        .map_err(Error::other)?;
    Ok(out)
}

/// Shell bitmaps are BGRA with premultiplied alpha, or alpha all zero for
/// opaque photos. Browsers want straight RGBA.
pub(crate) fn bgra_premul_to_rgba(px: &mut [u8]) {
    let opaque = px.chunks_exact(4).all(|p| p[3] == 0);
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        } else if p[3] > 0 && p[3] < 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixels() {
        let mut opaque = vec![10, 20, 30, 0];
        bgra_premul_to_rgba(&mut opaque);
        assert_eq!(opaque, [30, 20, 10, 255]);
        let mut half = vec![50, 0, 100, 128, 0, 0, 0, 255];
        bgra_premul_to_rgba(&mut half);
        assert_eq!(&half[..4], &[199, 0, 100, 128]);
    }

    #[test]
    fn real_icon() {
        let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let png = thumbnail(&format!(r"{win}\notepad.exe"), 32, ThumbMode::Icon).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
