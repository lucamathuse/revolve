use crate::actions::{self, Action, window};
use crate::{autostart, diagnostics, elevation};
use crate::config::{self, FileConfig, FileRing, FileSlice, FileTrigger, Icon, RingFile, Slice};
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
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, w};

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
    RunningApps { id: u32 },
    ExportRings { id: u32, rings: Vec<ModelRing> },
    ReportProblem,
    OpenLog,
    OpenProject,
    ImportRings { id: u32 },
}

#[derive(Serialize, Deserialize)]
struct Model {
    #[serde(default)]
    run_as_admin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ring_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    labels: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gestures: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gesture_pause: Option<String>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    titles: Vec<String>,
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
        autostart::migrate_old_name();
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
                let admin = std::fs::read_to_string(&self.path).ok().and_then(|text| config::read_file(&text).ok()).is_some_and(|file| file.run_as_admin);
                autostart::set(on, admin);
                json!({ "type": "autostart", "on": autostart::enabled() })
            }
            Request::RunningApps { id } => json!({ "type": "runningApps", "id": id, "apps": running_apps() }),
            Request::ExportRings { id, rings } => {
                let error = self.export(rings).err();
                json!({ "type": "exported", "id": id, "error": error })
            }
            Request::ImportRings { id } => match self.import() {
                Ok(rings) => json!({ "type": "imported", "id": id, "rings": rings }),
                Err(error) => json!({ "type": "imported", "id": id, "error": error }),
            },
            Request::ReportProblem => {
                diagnostics::report_problem();
                return None;
            }
            Request::OpenLog => {
                let path = diagnostics::log_path();
                if !path.exists() {
                    diagnostics::log(&format!("log started: {}", diagnostics::summary()));
                }
                actions::launch(&path.to_string_lossy(), "");
                return None;
            }
            Request::OpenProject => {
                actions::launch(env!("CARGO_PKG_REPOSITORY"), "");
                return None;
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
            run_as_admin: file.run_as_admin,
            ring_size: file.ring_size,
            labels: file.labels,
            gestures: file.gestures,
            gesture_pause: file.gesture_pause,
            excluded_apps: file.excluded_apps,
            triggers: file.trigger,
            rings: file
                .ring
                .into_iter()
                .map(|(name, ring)| ModelRing { name, slices: ring.slice, apps: ring.apps, titles: ring.titles, replaces: ring.replaces })
                .collect(),
        };
        json!({
            "type": "init",
            "model": model,
            "problem": problem,
            "theme": theme_json(),
            "icons": self.available_icons(),
            "autostart": autostart::enabled(),
            "elevated": elevation::is_elevated(),
            "configPath": self.path.to_string_lossy(),
            "logPath": diagnostics::log_path().to_string_lossy(),
            "version": env!("CARGO_PKG_VERSION"),
        })
    }

    fn save(&self, model: Model) -> serde_json::Value {
        let excluded_apps = model.excluded_apps.into_iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
        let ring_size = model.ring_size.filter(|s| s != "normal");
        let labels = model.labels.filter(|on| !on);
        let gestures = model.gestures.filter(|on| !on);
        let gesture_pause = model.gesture_pause.filter(|s| s != "normal");
        let mut file = FileConfig {
            run_as_admin: model.run_as_admin,
            ring_size,
            labels,
            gestures,
            gesture_pause,
            trigger: model.triggers,
            excluded_apps,
            ..Default::default()
        };
        for ring in model.rings {
            let replaces = if ring.apps.is_empty() && ring.titles.is_empty() { None } else { ring.replaces };
            let entry = FileRing { slice: ring.slices, apps: ring.apps, titles: ring.titles, replaces };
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
                when: None,
            })
            .collect();
        let slices: Vec<&Slice> = slices.iter().collect();
        let theme = theme::current();
        let scale = scale.clamp(0.5, 4.0);
        let size = surface_size(scale);
        let mut pixmap = tiny_skia::Pixmap::new(size as u32, size as u32)?;
        let images = icons::load_all(slices.iter().map(|s| &s.icon), render::icon_pixels(scale));
        let view = RingView { slices: &slices, images: &images, back: false, labels: true, hovered: selected, theme: &theme, fonts, scale, zoom: 1.0 };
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
                    COMDLG_FILTERSPEC { pszName: w!("Icons and images"), pszSpec: w!("*.png;*.ico;*.exe;*.dll;*.lnk") },
                    COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
                ]
            } else {
                [
                    COMDLG_FILTERSPEC { pszName: w!("Programs"), pszSpec: w!("*.exe;*.bat;*.cmd;*.lnk") },
                    COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
                ]
            };
            dialog.SetFileTypes(&filters).ok()?;
            if icon {
                let options = dialog.GetOptions().ok()?;
                dialog.SetOptions(options | FOS_NODEREFERENCELINKS).ok()?;
            }
            dialog.SetTitle(if icon { w!("Choose an icon") } else { w!("Choose what this slice opens") }).ok()?;
            dialog.Show(Some(self.hwnd)).ok()?;
            let item = dialog.GetResult().ok()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            match path {
                Some(path) if icon && path.to_ascii_lowercase().ends_with(".lnk") => shortcut_icon(&path).or(Some(path)),
                path => path,
            }
        }
    }

    fn export(&self, rings: Vec<ModelRing>) -> Result<(), Option<String>> {
        let name = rings.first().map(|r| r.name.clone()).unwrap_or_default();
        let file = RingFile {
            ring: rings.into_iter().map(|r| (r.name, FileRing { slice: r.slices, apps: r.apps, titles: r.titles, replaces: r.replaces })).collect(),
        };
        let text = config::write_ring_file(&file).map_err(Some)?;
        let path = ring_dialog(self.hwnd, Some(&format!("{name}.toml"))).ok_or(None)?;
        std::fs::write(path, text).map_err(|e| Some(e.to_string()))
    }

    fn import(&self) -> Result<Vec<ModelRing>, Option<String>> {
        let path = ring_dialog(self.hwnd, None).ok_or(None)?;
        let text = std::fs::read_to_string(&path).map_err(|e| Some(e.to_string()))?;
        let file = config::read_ring_file(&text).map_err(Some)?;
        Ok(file
            .ring
            .into_iter()
            .map(|(name, ring)| ModelRing { name, slices: ring.slice, apps: ring.apps, titles: ring.titles, replaces: ring.replaces })
            .collect())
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

fn ring_dialog(owner: HWND, save_as: Option<&str>) -> Option<String> {
    unsafe {
        let dialog: IFileDialog = match save_as {
            Some(_) => CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?,
            None => CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?,
        };
        dialog
            .SetFileTypes(&[
                COMDLG_FILTERSPEC { pszName: w!("Revolve rings"), pszSpec: w!("*.toml") },
                COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
            ])
            .ok()?;
        dialog.SetDefaultExtension(w!("toml")).ok()?;
        if let Some(name) = save_as {
            let name: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
            dialog.SetFileName(&HSTRING::from(name)).ok()?;
        }
        dialog.SetTitle(if save_as.is_some() { w!("Export ring") } else { w!("Import a ring") }).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

fn shortcut_icon(path: &str) -> Option<String> {
    let text = |buffer: &[u16]| String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(0)]);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buffer = [0u16; 1024];
        let mut index = 0;
        link.GetIconLocation(&mut buffer, &mut index).ok()?;
        let mut location = text(&buffer);
        if location.is_empty() {
            buffer = [0u16; 1024];
            link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
            location = text(&buffer);
            index = 0;
        }
        match (location.is_empty(), index) {
            (true, _) => None,
            (false, 0) => Some(location),
            (false, index) => Some(format!("{location},{index}")),
        }
    }
}

fn running_apps() -> Vec<serde_json::Value> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(list.0 as *mut Vec<(String, String)>);
            let tool = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            if !IsWindowVisible(hwnd).as_bool() || tool || cloaked != 0 || owned {
                return BOOL(1);
            }
            let mut title = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut title) as usize;
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if let (true, Some(name)) = (len > 0, window::process_name(pid)) {
                list.push((name, String::from_utf16_lossy(&title[..len])));
            }
        }
        BOOL(1)
    }
    let mut found: Vec<(String, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
    }
    let own = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()));
    found.retain(|(name, _)| Some(name) != own.as_ref() && name != "applicationframehost.exe" && name != "explorer.exe");
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    found.into_iter().map(|(name, title)| json!({ "name": name, "title": title })).collect()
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
