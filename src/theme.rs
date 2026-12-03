use tiny_skia::Color;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

pub struct Theme {
    pub background: Color,
    pub border: Color,
    pub shadow: Color,
    pub hover_fill: Color,
    pub center_fill: Color,
    pub center_border: Color,
    pub text: Color,
    pub accent: Color,
}

pub fn current() -> Theme {
    let light = is_light();
    let accent = accent_palette()
        .map(|p| {
            let (r, g, b) = if light { p[4] } else { p[1] };
            rgb(r, g, b)
        })
        .unwrap_or(if light { rgb(0x00, 0x5F, 0xB8) } else { rgb(0x60, 0xCD, 0xFF) });

    if light {
        Theme {
            background: rgb(0xF9, 0xF9, 0xF9),
            border: rgba(0, 0, 0, 0.0578),
            shadow: rgba(0, 0, 0, 0.16),
            hover_fill: rgba(0, 0, 0, 0.0373),
            center_fill: rgba(0, 0, 0, 0.0241),
            center_border: rgba(0, 0, 0, 0.0578),
            text: rgba(0, 0, 0, 0.8956),
            accent,
        }
    } else {
        Theme {
            background: rgb(0x2C, 0x2C, 0x2C),
            border: rgba(255, 255, 255, 0.0837),
            shadow: rgba(0, 0, 0, 0.30),
            hover_fill: rgba(255, 255, 255, 0.0605),
            center_fill: rgba(255, 255, 255, 0.0326),
            center_border: rgba(255, 255, 255, 0.0698),
            text: rgb(0xFF, 0xFF, 0xFF),
            accent,
        }
    }
}

pub fn is_light() -> bool {
    reg_dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"))
        .map_or(false, |value| value != 0)
}

pub fn accent_palette() -> Option<[(u8, u8, u8); 7]> {
    let mut palette = [0u8; 32];
    let mut size = palette.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(palette.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() || size < 32 {
        return None;
    }
    Some(std::array::from_fn(|i| (palette[i * 4], palette[i * 4 + 1], palette[i * 4 + 2])))
}

fn reg_dword(subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a).unwrap()
}
