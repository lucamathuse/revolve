use crate::actions::{self, Action};
use crate::config::{self, FileConfig, FileRing, FileSlice, FileTrigger, Icon, Slice};
use crate::fonts::{self, Fonts};
use crate::icons;
use crate::geometry::surface_size;
use crate::render::{self, RingView};
use crate::theme;
use ab_glyph::Font;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Request {
    Ready,
    Save { model: Model },
    Preview { id: u32, ring: ModelRing, selected: Option<usize>, scale: f32 },
    Browse {
        id: u32,
        #[serde(default)]
        icon: bool,
    },
    Hold { on: bool },
    Autostart { on: bool },
    OpenConfig,
}

#[derive(Serialize, Deserialize)]
struct Model {
    triggers: Vec<FileTrigger>,
    rings: Vec<ModelRing>,
    #[serde(default)]
    excluded_apps: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct ModelRing {
    name: String,
    slices: Vec<FileSlice>,
    #[serde(default)]
    apps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replaces: Option<String>,
}

pub struct Bridge {
    hwnd: HWND,
    path: PathBuf,
    fonts: Option<Fonts>,
    holding: bool,
}

impl Bridge {
    pub fn new(hwnd: HWND) -> Self {
        let path = config::path();
        config::ensure_exists(&path);
        unsafe {
            if RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("ringmenu")).is_ok() {
                set_autostart(true);
            }
        }
        Bridge { hwnd, path, fonts: fonts::load(), holding: false }
    }

    pub fn handle(&mut self, message: &str) -> Option<String> {
        let request: Request = match serde_json::from_str(message) {
            Ok(request) => request,
            Err(error) => return Some(json!({ "type": "error", "error": error.to_string() }).to_string()),
        };
        let reply = match request {
            Request::Ready => self.init(),
            Request::Save { model } => self.save(model),
            Request::Preview { id, ring, selected, scale } => {
                json!({ "type": "preview", "id": id, "png": self.preview(&ring, selected, scale) })
            }
            Request::Browse { id, icon } => json!({ "type": "browsed", "id": id, "path": self.browse(icon) }),
            Request::Hold { on } => {
                self.hold(on);
                return None;
            }
            Request::Autostart { on } => {
                set_autostart(on);
                json!({ "type": "autostart", "on": autostart_enabled() })
            }
            Request::OpenConfig => {
                actions::launch(&self.path.to_string_lossy(), "");
                return None;
            }
        };
        Some(reply.to_string())
    }

    pub fn theme_message(&self) -> String {
        theme_json().to_string()
    }

    pub fn release_hold(&mut self) {
        if self.holding {
            self.hold(false);
        }
    }

    fn init(&self) -> serde_json::Value {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let (file, problem) = match config::read_file(&text) {
            Ok(file) => (file, None),
            Err(error) => (FileConfig::default(), Some(error)),
        };
        let model = Model {
            excluded_apps: file.excluded_apps,
            triggers: file.trigger,
            rings: file
                .ring
                .into_iter()
                .map(|(name, ring)| ModelRing { name, slices: ring.slice, apps: ring.apps, replaces: ring.replaces })
                .collect(),
        };
        json!({
            "type": "init",
            "model": model,
            "problem": problem,
            "theme": theme_json(),
            "icons": self.available_icons(),
            "autostart": autostart_enabled(),
            "configPath": self.path.to_string_lossy(),
            "version": env!("CARGO_PKG_VERSION"),
        })
    }

    fn save(&self, model: Model) -> serde_json::Value {
        let excluded_apps = model.excluded_apps.into_iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
        let mut file = FileConfig { trigger: model.triggers, excluded_apps, ..Default::default() };
        for ring in model.rings {
            let replaces = if ring.apps.is_empty() { None } else { ring.replaces };
            let entry = FileRing { slice: ring.slices, apps: ring.apps, replaces };
            if file.ring.insert(ring.name.clone(), entry).is_some() {
                return json!({ "type": "saved", "ok": false, "error": format!("there are two rings called \"{}\"", ring.name) });
            }
        }
        let result = config::write_file(&file).and_then(|text| {
            let temp = self.path.with_extension("toml.tmp");
            std::fs::write(&temp, text).and_then(|_| std::fs::rename(&temp, &self.path)).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => json!({ "type": "saved", "ok": true }),
            Err(error) => json!({ "type": "saved", "ok": false, "error": error }),
        }
    }

    fn preview(&self, ring: &ModelRing, selected: Option<usize>, scale: f32) -> Option<String> {
        let fonts = self.fonts.as_ref()?;
        let slices: Vec<Slice> = ring
            .slices
            .iter()
            .map(|s| Slice {
                icon: s.icon.as_deref().and_then(config::parse_icon).unwrap_or(Icon::Glyph(config::FALLBACK_ICON)),
                label: s.label.clone(),
                action: Action::Nothing,
            })
            .collect();
        let theme = theme::current();
        let scale = scale.clamp(0.5, 4.0);
        let size = surface_size(scale);
        let mut pixmap = tiny_skia::Pixmap::new(size as u32, size as u32)?;
        let images = icons::load_all(slices.iter().map(|s| &s.icon), render::icon_pixels(scale));
        let view = RingView { slices: &slices, images: &images, back: false, hovered: selected, theme: &theme, fonts, scale, zoom: 1.0 };
        render::draw(pixmap.data_mut(), size, &view);
        for pixel in pixmap.data_mut().chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let png = pixmap.encode_png().ok()?;
        Some(format!("data:image/png;base64,{}", base64(&png)))
    }

    fn available_icons(&self) -> Vec<u32> {
        let Some(fonts) = self.fonts.as_ref() else { return Vec::new() };
        (0xE700..=0xF8FF)
            .filter(|&code| char::from_u32(code).is_some_and(|c| fonts.icons.glyph_id(c).0 != 0))
            .collect()
    }

    fn browse(&self, icon: bool) -> Option<String> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let filters = if icon {
                [
                    COMDLG_FILTERSPEC { pszName: w!("Icons and images"), pszSpec: w!("*.png;*.ico;*.exe;*.dll") },
                    COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
                ]
            } else {
                [
                    COMDLG_FILTERSPEC { pszName: w!("Programs"), pszSpec: w!("*.exe;*.bat;*.cmd;*.lnk") },
                    COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
                ]
            };
            dialog.SetFileTypes(&filters).ok()?;
            dialog.SetTitle(if icon { w!("Choose an icon") } else { w!("Choose what this slice opens") }).ok()?;
            dialog.Show(Some(self.hwnd)).ok()?;
            let item = dialog.GetResult().ok()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            path
        }
    }

    fn hold(&mut self, on: bool) {
        self.holding = on;
        unsafe {
            if let Ok(ring) = FindWindowW(w!("Revolve.ring"), None) {
                let message = RegisterWindowMessageW(w!("Revolve.hold"));
                let _ = PostMessageW(Some(ring), message, WPARAM(on as usize), LPARAM(0));
            }
        }
    }
}

fn theme_json() -> serde_json::Value {
    let hex = |(r, g, b): (u8, u8, u8)| format!("#{r:02x}{g:02x}{b:02x}");
    let palette = theme::accent_palette().unwrap_or([
        (0x99, 0xEB, 0xFF),
        (0x4C, 0xC2, 0xFF),
        (0x00, 0x91, 0xF8),
        (0x00, 0x78, 0xD4),
        (0x00, 0x67, 0xC0),
        (0x00, 0x3E, 0x92),
        (0x00, 0x1A, 0x68),
    ]);
    json!({
        "type": "theme",
        "dark": !theme::is_light(),
        "accent": palette.map(hex),
    })
}

fn autostart_enabled() -> bool {
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"), RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let command = HSTRING::from(format!("\"{}\"", exe.display()));
            let bytes = std::slice::from_raw_parts(command.as_ptr().cast::<u8>(), (command.len() + 1) * 2);
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"), REG_SZ.0, Some(bytes.as_ptr().cast()), bytes.len() as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"));
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_known_values() {
        assert_eq!(super::base64(b"ring"), "cmluZw==");
        assert_eq!(super::base64(b"menu!"), "bWVudSE=");
        assert_eq!(super::base64(b"abc"), "YWJj");
    }
}
