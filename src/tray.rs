use crate::render;
use std::ffi::c_void;
use tiny_skia::{Color, Pixmap, Transform};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCSTR, w};

pub const MSG_TRAY: u32 = WM_APP + 10;
const TRAY_ID: u32 = 1;

pub enum Command {
    Settings,
    TogglePause,
    Report,
    Quit,
}

const CMD_SETTINGS: usize = 1;
const CMD_PAUSE: usize = 2;
const CMD_QUIT: usize = 3;
const CMD_REPORT: usize = 4;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    paused: bool,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        allow_dark_menus();
        let mut tray = Tray { hwnd, icon: draw_icon(false), paused: false };
        tray.add();
        tray
    }

    pub fn add(&mut self) {
        let mut data = self.data(NIF_ICON | NIF_MESSAGE | NIF_TIP);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        let old = std::mem::replace(&mut self.icon, draw_icon(paused));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data(NIF_ICON | NIF_TIP));
            let _ = DestroyIcon(old);
        }
    }

    pub fn notify(&self, title: &str, message: &str) {
        self.balloon(title, message, NIIF_WARNING);
    }

    pub fn welcome(&self) {
        self.balloon(
            "Revolve is running",
            "Hold the forward mouse button or press Ctrl+Alt+Space to open the ring. Click here to set it up.",
            NIIF_NONE,
        );
    }

    fn balloon(&self, title: &str, message: &str, flags: NOTIFY_ICON_INFOTIP_FLAGS) {
        let mut data = self.data(NIF_INFO);
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, message);
        data.dwInfoFlags = flags;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    pub fn show_menu(&self, x: i32, y: i32) -> Option<Command> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let pause_flags = if self.paused { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, w!("Settings"));
            let _ = SetMenuDefaultItem(menu, CMD_SETTINGS as u32, 0);
            let _ = AppendMenuW(menu, pause_flags, CMD_PAUSE, w!("Pause"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_REPORT, w!("Report a problem"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, w!("Quit Revolve"));

            let _ = SetForegroundWindow(self.hwnd);
            let picked = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0, x, y, self.hwnd, None);
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            match picked.0 as usize {
                CMD_SETTINGS => Some(Command::Settings),
                CMD_PAUSE => Some(Command::TogglePause),
                CMD_REPORT => Some(Command::Report),
                CMD_QUIT => Some(Command::Quit),
                _ => None,
            }
        }
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: flags | NIF_SHOWTIP,
            uCallbackMessage: MSG_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        copy_wide(&mut data.szTip, if self.paused { "Revolve (paused)" } else { "Revolve" });
        data
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data(NIF_ICON));
            let _ = DestroyIcon(self.icon);
        }
    }
}

fn draw_icon(paused: bool) -> HICON {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let light_taskbar = reg_dword(w!("SystemUsesLightTheme")).unwrap_or(0) != 0;
    let shade = if light_taskbar { 0.0 } else { 1.0 };
    let alpha = if paused { 0.45 } else { 1.0 };
    ring_icon(size, Color::from_rgba(shade, shade, shade, alpha).unwrap())
}

pub fn window_icon(size: i32) -> HICON {
    let (r, g, b) = crate::theme::accent_palette().map_or((0x00, 0x78, 0xD4), |p| p[3]);
    ring_icon(size, Color::from_rgba8(r, g, b, 255))
}

fn ring_icon(size: i32, color: Color) -> HICON {
    let mut pixmap = Pixmap::new(size as u32, size as u32).unwrap();
    let s = size as f32 / 16.0;
    let ts = Transform::from_scale(s, s).post_translate(size as f32 / 2.0, size as f32 / 2.0);
    render::stroke_rgba(&mut pixmap.as_mut(), &render::circle(0.0, 0.0, 6.0), color, 1.25, ts);
    if let Some(arc) = render::arc_path(5.0, -0.55, 0.55) {
        render::stroke_rgba(&mut pixmap.as_mut(), &arc, color, 3.0, ts);
    }

    let mut bgra = Vec::with_capacity((size * size * 4) as usize);
    for pixel in pixmap.pixels() {
        let c = pixel.demultiply();
        bgra.extend([c.blue(), c.green(), c.red(), c.alpha()]);
    }
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(color_bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return HICON::default();
        };
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast(), bgra.len());
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color_bitmap,
        })
        .unwrap_or_default();
        let _ = DeleteObject(color_bitmap.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn allow_dark_menus() {
    unsafe {
        let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(set_mode) = GetProcAddress(uxtheme, PCSTR(135 as *const u8)) {
            let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
            set_mode(1);
        }
        if let Some(flush) = GetProcAddress(uxtheme, PCSTR(136 as *const u8)) {
            let flush: extern "system" fn() = std::mem::transmute(flush);
            flush();
        }
    }
}

fn reg_dword(value: windows::core::PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

fn copy_wide(target: &mut [u16], text: &str) {
    let mut len = 0;
    let room = target.len() - 1;
    for (slot, unit) in target.iter_mut().zip(text.encode_utf16()).take(room) {
        *slot = unit;
        len += 1;
    }
    target[len] = 0;
}
