//! The icon of a program, for games without images.

use std::fs;
use std::io;
use std::path::Path;

use image::{ImageFormat, RgbaImage};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HBITMAP,
    ReleaseDC,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};
use windows::core::{HSTRING, Result};

const SIDE: i32 = 256;

/// Writes the icon as a PNG. Slow the first time, so not for the main loop.
pub fn save(program: &Path, file: &Path) -> io::Result<()> {
    let icon = icon(program).map_err(|error| io::Error::from_raw_os_error(error.code().0))?;
    let mut data = io::Cursor::new(Vec::new());
    icon.write_to(&mut data, ImageFormat::Png)
        .map_err(io::Error::other)?;
    let new = file.with_extension("new");
    fs::write(&new, data.into_inner())?;
    fs::rename(new, file)
}

fn icon(program: &Path) -> Result<RgbaImage> {
    unsafe {
        // It fails if the thread already has COM of another kind, which also works.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(program), None)?;
        let size = SIZE { cx: SIDE, cy: SIDE };
        let bitmap = item.GetImage(size, SIIGBF_ICONONLY)?;
        let image = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        image
    }
}

/// Copies the pixels of a square bitmap of the size asked for.
unsafe fn pixels(bitmap: HBITMAP) -> Result<RgbaImage> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE,
            // Negative, to get the top row first.
            biHeight: -SIDE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut data = vec![0u8; (SIDE * SIDE * 4) as usize];
    let lines = unsafe {
        let screen = GetDC(None);
        let buffer = data.as_mut_ptr().cast();
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            SIDE as u32,
            Some(buffer),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    if lines == 0 {
        return Err(windows::core::Error::from_thread());
    }
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        // The colors come already multiplied by the transparency.
        let alpha = u32::from(pixel[3]);
        for color in &mut pixel[..3] {
            let full = (u32::from(*color) * 255).checked_div(alpha);
            *color = full.unwrap_or(0).min(255) as u8;
        }
    }
    let side = SIDE as u32;
    Ok(RgbaImage::from_raw(side, side, data).expect("the buffer has the size of the image"))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_of_notepad_has_256_pixels() {
        let file = std::env::temp_dir().join(format!("tv-icon-{}.png", std::process::id()));
        save(Path::new(r"C:\Windows\System32\notepad.exe"), &file).unwrap();
        let icon = image::open(&file).unwrap().into_rgba8();
        fs::remove_file(&file).unwrap();
        assert_eq!(icon.dimensions(), (256, 256));
        assert!(icon.pixels().any(|pixel| pixel.0[3] == 255));
        assert!(icon.pixels().any(|pixel| pixel.0[3] == 0));
    }
}
