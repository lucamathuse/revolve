use crate::config::Icon;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn load_all<'a>(icons: impl Iterator<Item = &'a Icon>, size: u32) -> Vec<Option<Pixmap>> {
    icons
        .map(|icon| match icon {
            Icon::File(path) => load(path, size),
            Icon::Glyph(_) => None,
        })
        .collect()
}

pub fn load(spec: &str, size: u32) -> Option<Pixmap> {
    let spec = expand(spec.trim().trim_matches('"'));
    let (path, index) = match spec.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => (path.trim().to_string(), index.trim().parse().unwrap()),
        _ => (spec, 0),
    };
    let mut pixmap = if path.to_ascii_lowercase().ends_with(".png") {
        resize(Pixmap::load_png(&path).ok()?, size)?
    } else {
        extract(&path, index, size)?
    };
    for pixel in pixmap.data_mut().chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(pixmap)
}

fn resize(mut image: Pixmap, size: u32) -> Option<Pixmap> {
    while image.width() >= size * 4 && image.height() >= size * 4 {
        image = scaled(&image, image.width() / 2, image.height() / 2, FilterQuality::Bilinear)?;
    }
    let fit = size as f32 / image.width().max(image.height()) as f32;
    let (w, h) = ((image.width() as f32 * fit).round() as u32, (image.height() as f32 * fit).round() as u32);
    let inner = scaled(&image, w.max(1), h.max(1), FilterQuality::Bicubic)?;
    let mut out = Pixmap::new(size, size)?;
    out.draw_pixmap(((size - inner.width()) / 2) as i32, ((size - inner.height()) / 2) as i32, inner.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(out)
}

fn scaled(image: &Pixmap, width: u32, height: u32, quality: FilterQuality) -> Option<Pixmap> {
    let mut out = Pixmap::new(width, height)?;
    let ts = Transform::from_scale(width as f32 / image.width() as f32, height as f32 / image.height() as f32);
    out.draw_pixmap(0, 0, image.as_ref(), &PixmapPaint { quality, ..Default::default() }, ts, None);
    Some(out)
}

fn extract(path: &str, index: i32, size: u32) -> Option<Pixmap> {
    let mut name = [0u16; 260];
    let wide: Vec<u16> = path.encode_utf16().collect();
    if wide.len() >= name.len() {
        return None;
    }
    name[..wide.len()].copy_from_slice(&wide);
    let mut icon = HICON::default();
    unsafe {
        let found = PrivateExtractIconsW(&name, index, size as i32, size as i32, Some(std::slice::from_mut(&mut icon)), None, 0);
        if found == 0 || found == u32::MAX || icon.is_invalid() {
            return None;
        }
        let pixmap = icon_pixels(icon, size);
        let _ = DestroyIcon(icon);
        pixmap
    }
}

unsafe fn icon_pixels(icon: HICON, size: u32) -> Option<Pixmap> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let dc = CreateCompatibleDC(None);
        let read = |bitmap: HBITMAP| {
            let mut header = BITMAPINFO::default();
            header.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits = vec![0u8; (size * size * 4) as usize];
            let rows = GetDIBits(dc, bitmap, 0, size, Some(bits.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
            (rows == size as i32).then_some(bits)
        };
        let color = if info.hbmColor.is_invalid() { None } else { read(info.hbmColor) };
        let mask = read(info.hbmMask);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());

        let mut bgra = color?;
        if bgra.chunks_exact(4).all(|p| p[3] == 0) {
            let mask = mask?;
            for (pixel, m) in bgra.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                pixel[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        let mut pixmap = Pixmap::new(size, size)?;
        for (out, p) in pixmap.data_mut().chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
            let a = p[3] as u32;
            let premultiply = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            out.copy_from_slice(&[premultiply(p[2]), premultiply(p[1]), premultiply(p[0]), p[3]]);
        }
        Some(pixmap)
    }
}

fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) => out.push_str(&value),
            Err(_) => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn png_icon_is_fitted_and_swapped() {
        let mut source = tiny_skia::Pixmap::new(64, 32).unwrap();
        source.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let path = std::env::temp_dir().join("ringmenu-icon-test.png");
        source.save_png(&path).unwrap();
        let icon = super::load(path.to_str().unwrap(), 20).unwrap();
        assert_eq!((icon.width(), icon.height()), (20, 20));
        let middle = &icon.data()[(10 * 20 + 10) * 4..][..4];
        assert_eq!(middle, [0, 0, 255, 255]);
        assert_eq!(icon.data()[3], 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn exe_icon_extracts() {
        let windir = std::env::var("WINDIR").unwrap();
        let icon = super::load(&format!("{windir}\\explorer.exe"), 32).unwrap();
        assert!(icon.data().chunks_exact(4).any(|p| p[3] == 255));
    }

    #[test]
    fn env_vars_expand() {
        let windir = std::env::var("WINDIR").unwrap();
        assert_eq!(super::expand("%WINDIR%\\x.png"), format!("{windir}\\x.png"));
        assert_eq!(super::expand("100% sure"), "100% sure");
    }
}
