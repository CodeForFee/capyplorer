use crate::{sta, win_err};
use cp_core::Result;
use windows::core::HSTRING;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// Decode any image Windows has a codec for (HEIC/HEIF, AVIF, RAW, JXR, DDS...)
/// to straight RGBA8. Returns (width, height, pixels).
pub fn decode(path: &str) -> Result<(u32, u32, Vec<u8>)> {
    let path = path.to_string();
    sta::imaging().run(move || unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(win_err)?;
        let dec = factory
            .CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .map_err(win_err)?;
        let frame = dec.GetFrame(0).map_err(win_err)?;
        let conv = factory.CreateFormatConverter().map_err(win_err)?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .map_err(win_err)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h).map_err(win_err)?;
        let mut px = vec![0u8; w as usize * h as usize * 4];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px).map_err(win_err)?;
        Ok((w, h, px))
    })
}
