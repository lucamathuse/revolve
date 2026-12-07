use crate::actions::{self, Action, window};
use crate::icons;
use crate::{autostart, elevation};
use crate::config::{self, Condition, Config, Slice, TapMode, TriggerInput};
use crate::{context, diagnostics};
use crate::fonts::{self, Fonts};
use crate::geometry::*;
use crate::hook::{self, CLICK_LEFT, KEY_SHIFT, MSG_CANCEL, MSG_CLICK, MSG_KEY, MSG_TRIGGER_DOWN, MSG_TRIGGER_UP};
use crate::keys;
use crate::render::{self, RingView};
use crate::surface::Surface;
use crate::theme::{self, Theme};
use crate::tray::{Command, MSG_TRAY, Tray};
use std::cell::RefCell;
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE, Sleep};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const TICK_TIMER: usize = 1;
const RELOAD_TIMER: usize = 2;
const HOLD_TIMER: usize = 3;
const HOLD_LIMIT_MS: u32 = 20_000;
const OPEN_ANIMATION_MS: f64 = 110.0;
const SHOW_DELAY_MS: f64 = 150.0;
const TAP_MS: f64 = 300.0;
const FLICK_MS: f64 = 400.0;
const NIN_SELECT: u32 = WM_USER;
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
const MAX_DEPTH: usize = 8;
const TRAIL_ALPHA: u8 = 130;

struct App {
    hwnd: HWND,
    trail: HWND,
    trail_surface: Option<Surface>,
    fonts: Fonts,
    theme: Theme,
    config: Config,
    config_path: PathBuf,
    config_text: String,
    tray: Tray,
    paused: bool,
    held: bool,
    press: Option<Press>,
    open: Option<OpenRing>,
    situation: Situation,
}

#[derive(Default)]
struct Situation {
    selection: Option<Option<bool>>,
    clipboard: Option<bool>,
}

impl Situation {
    fn allows(&mut self, condition: Condition) -> bool {
        match condition {
            Condition::Selection => self.selection.get_or_insert_with(context::text_selected).unwrap_or(true),
            Condition::Clipboard => *self.clipboard.get_or_insert_with(context::clipboard_filled),
        }
    }
}

struct Press {
    trigger: usize,
    ring: usize,
    visible: Vec<usize>,
    place: Placement,
    at: i64,
    farthest: (f32, f32),
    warped_from: Option<POINT>,
    stroke: Gesture,
    parents: Vec<usize>,
    turbo: bool,
}

impl Press {
    fn track(&mut self, offset: (f32, f32)) {
        let length = |o: (f32, f32)| o.0 * o.0 + o.1 * o.1;
        if length(offset) > length(self.farthest) {
            self.farthest = offset;
        }
    }
}

#[derive(Clone, Copy)]
struct Placement {
    origin: POINT,
    top_left: POINT,
    scale: f32,
    size: i32,
}

struct OpenRing {
    surface: Surface,
    ring: usize,
    visible: Vec<usize>,
    parents: Vec<usize>,
    images: Vec<Option<tiny_skia::Pixmap>>,
    place: Placement,
    hovered: Option<usize>,
    keyboard_at: Option<(f32, f32)>,
    opened_at: i64,
    animate: bool,
    sticky: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub fn run(replace: bool) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Some(_instance_lock) = acquire_instance(replace) else {
            if !replace {
                fail("Revolve is already running. You'll find it in the notification area.");
            }
            return Ok(());
        };
        let Some(fonts) = fonts::load() else {
            fail("Segoe UI and Segoe Fluent Icons could not be found in the Windows fonts folder.");
            return Ok(());
        };

        let config_path = config::path();
        let first_start = config::ensure_exists(&config_path);
        let config_text = std::fs::read_to_string(&config_path).unwrap_or_default();
        let config = match config::parse(&config_text) {
            Ok(config) => config,
            Err(error) => {
                diagnostics::log(&format!("couldn't start, the config has a problem: {error}"));
                fail(&format!("Your config has a problem, so Revolve can't start:\n\n{error}\n\n{}", config_path.display()));
                actions::launch(&config_path.to_string_lossy(), "");
                return Ok(());
            }
        };

        diagnostics::log(&format!("started: {}", diagnostics::summary()));
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("Revolve.ring"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("Revolve.ring"),
            w!("Revolve"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;

        let trail_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(trail_proc),
            hInstance: instance.into(),
            lpszClassName: w!("Revolve.trail"),
            ..Default::default()
        };
        RegisterClassExW(&trail_class);
        let trail = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            w!("Revolve.trail"),
            w!("Revolve"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;

        for message in [hold_message(), quit_message(), taskbar_created(), MSG_TRAY] {
            let _ = ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None);
        }
        hook::set_triggers(config.triggers.clone());
        hook::set_excluded(config.excluded_apps.clone());
        hook::start(hwnd);
        let run_as_admin = config.run_as_admin;
        let tray = Tray::new(hwnd);
        if first_start {
            tray.welcome();
        }
        let watch = config_path.parent().and_then(|folder| {
            FindFirstChangeNotificationW(&HSTRING::from(folder), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME).ok()
        });

        APP.with(|app| {
            *app.borrow_mut() = Some(App {
                hwnd,
                trail,
                trail_surface: None,
                fonts,
                theme: theme::current(),
                config,
                config_path,
                config_text,
                tray,
                paused: false,
                held: false,
                press: None,
                open: None,
                situation: Situation::default(),
            })
        });

        if run_as_admin && !elevation::is_elevated() {
            elevation::restart(true);
        } else if elevation::is_elevated() {
            autostart::sync(run_as_admin);
        }
        message_loop(watch);
        diagnostics::log("stopped");
        APP.with(|app| app.borrow_mut().take());
    }
    Ok(())
}

fn message_loop(watch: Option<HANDLE>) {
    let handles: Vec<HANDLE> = watch.into_iter().collect();
    let mut message = MSG::default();
    loop {
        let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if !handles.is_empty() && woke == WAIT_OBJECT_0 {
            unsafe {
                let _ = FindNextChangeNotification(handles[0]);
            }
            with_app(|app| unsafe {
                SetTimer(Some(app.hwnd), RELOAD_TIMER, 200, None);
            });
            continue;
        }
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                return;
            }
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        MSG_TRIGGER_DOWN => with_app(|app| app.trigger_down(wparam.0)),
        MSG_TRIGGER_UP => with_app(|app| app.trigger_up(wparam.0)),
        MSG_CLICK => with_app(|app| app.click(wparam.0 == CLICK_LEFT)),
        MSG_CANCEL => with_app(App::close),
        MSG_KEY => with_app(|app| app.key((wparam.0 & 0xFFFF) as u16, wparam.0 & KEY_SHIFT != 0)),
        MSG_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == NIN_SELECT || event == NIN_BALLOONUSERCLICK {
                open_settings();
            } else if event == WM_CONTEXTMENU {
                let (x, y) = ((wparam.0 & 0xFFFF) as i16 as i32, ((wparam.0 >> 16) & 0xFFFF) as i16 as i32);
                with_app(|app| app.tray_menu(x, y));
            }
        }
        WM_TIMER if wparam.0 == TICK_TIMER => with_app(App::tick),
        WM_TIMER if wparam.0 == RELOAD_TIMER => with_app(App::reload),
        WM_TIMER if wparam.0 == HOLD_TIMER => with_app(|app| app.hold(false)),
        _ if message == hold_message() => with_app(|app| app.hold(wparam.0 != 0)),
        _ if message == quit_message() => unsafe { PostQuitMessage(0) },
        _ if message == elevate_failed_message() => with_app(|app| {
            diagnostics::log("Windows didn't give permission to run as administrator");
            app.tray.notify(
                "Revolve still runs without administrator rights",
                "Windows didn't give permission, so apps running as administrator ignore the ring. Turn the setting off and on again to retry.",
            )
        }),
        WM_SETTINGCHANGE => with_app(|app| app.tray.set_paused(app.paused)),
        _ if message == taskbar_created() => with_app(|app| app.tray.add()),
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

extern "system" fn trail_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn with_app(action: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        if let Ok(mut app) = cell.try_borrow_mut() {
            if let Some(app) = app.as_mut() {
                action(app);
            }
        }
    });
}

impl App {
    fn trigger_down(&mut self, index: usize) {
        if self.open.is_some() || self.press.is_some() {
            self.close();
            return;
        }
        let Some(trigger) = self.config.triggers.get(index).copied() else { return };
        let (place, warped_from) = placement_at_cursor(self.config.ring_scale);
        let ring = self.ring_for(trigger.ring);
        let name = self.config.rings.get(ring).map_or("", |r| r.name.as_str());
        let app = window::foreground_app().unwrap_or_else(|| "an app Revolve can't see".into());
        diagnostics::log(&format!("opened ring \"{name}\" over {app}"));
        self.situation = Situation::default();
        let visible = self.visible(ring);
        let press = Press {
            trigger: index,
            ring,
            visible,
            place,
            at: now(),
            farthest: (0.0, 0.0),
            warped_from,
            stroke: Gesture::default(),
            parents: Vec::new(),
            turbo: false,
        };
        if matches!(trigger.input, TriggerInput::Key(_)) {
            self.show(ring, press.visible.clone(), press.place, Vec::new(), false);
        }
        self.press = Some(press);
        self.start_ticking();
    }

    fn trigger_up(&mut self, index: usize) {
        let Some(press) = self.press.as_mut() else { return };
        let Some(trigger) = self.config.triggers.get(press.trigger).copied() else { return self.close() };
        if press.trigger != index {
            return self.close();
        }
        let current = cursor_offset(&press.place);
        press.track(current);
        let quick = elapsed_ms(press.at) < FLICK_MS;
        let picked = pick_slice(current, press.farthest, press.visible.len(), press.place.scale, quick).is_some();
        let turbo = self.config.gesture_pause.is_some()
            && matches!(trigger.input, TriggerInput::Key(_))
            && trigger.modifiers != 0
            && keys::held_modifiers() & trigger.modifiers == trigger.modifiers;
        if turbo && !picked {
            press.turbo = true;
            return;
        }
        let Some(press) = self.press.take() else { return };
        self.finish(press);
    }

    fn finish(&mut self, mut press: Press) {
        let Some(trigger) = self.config.triggers.get(press.trigger).copied() else { return self.close() };
        let current = cursor_offset(&press.place);
        press.track(current);
        let held = elapsed_ms(press.at);
        let scale = press.place.scale;
        if let Some(slice) = pick_slice(current, press.farthest, press.visible.len(), scale, held < FLICK_MS) {
            let slice = press.visible[slice];
            let opens_ring = self.config.rings[press.ring].slices.get(slice).is_some_and(|s| matches!(s.action, Action::Ring(_)));
            if opens_ring && self.open.is_none() {
                self.show(press.ring, press.visible.clone(), press.place, press.parents.clone(), false);
            }
            return self.run_slice(press.ring, slice);
        }
        let nested = !press.parents.is_empty();
        let lingered = held >= TAP_MS && !press.turbo;
        if !nested && (lingered || reaches(press.farthest, TAP_SLOP, scale)) {
            return self.close();
        }
        match (trigger.tap, trigger.input) {
            (TapMode::Passthrough, TriggerInput::Mouse(button)) if !nested => {
                self.close();
                if let Some(point) = press.warped_from {
                    unsafe {
                        let _ = SetCursorPos(point.x, point.y);
                    }
                }
                keys::replay_click(button);
            }
            _ => {
                if self.open.is_none() {
                    self.show(press.ring, press.visible, press.place, press.parents, true);
                }
                if let Some(open) = self.open.as_mut() {
                    open.sticky = true;
                }
                hook::set_ring_state(true, true);
            }
        }
    }

    fn click(&mut self, left: bool) {
        let Some(open) = self.open.as_ref() else { return };
        let (ring, place, nested) = (open.ring, open.place, !open.parents.is_empty());
        match hovered_now(&open.visible, &place).map(|i| open.visible[i]) {
            Some(slice) if left => self.run_slice(ring, slice),
            None if left && nested => self.back(),
            _ => self.close(),
        }
    }

    fn key(&mut self, vk: u16, shift: bool) {
        let Some(open) = self.open.as_mut() else { return };
        let count = open.visible.len();
        if count == 0 {
            return;
        }
        let digit = match vk {
            0x30..=0x39 => Some(vk - 0x30),
            _ if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&vk) => Some(vk - VK_NUMPAD0.0),
            _ => None,
        };
        if let Some(digit) = digit {
            let index = if digit == 0 { 9 } else { digit as usize - 1 };
            if index < count {
                let (ring, slice) = (open.ring, open.visible[index]);
                self.run_slice(ring, slice);
            }
            return;
        }
        let step = match VIRTUAL_KEY(vk) {
            VK_RIGHT | VK_DOWN => 1,
            VK_LEFT => -1,
            VK_UP => if open.hovered.is_none() { 1 } else { -1 },
            VK_TAB => if shift { -1 } else { 1 },
            VK_RETURN | VK_SPACE => {
                if let Some(index) = open.hovered {
                    let (ring, slice) = (open.ring, open.visible[index]);
                    self.run_slice(ring, slice);
                }
                return;
            }
            VK_BACK => return self.back(),
            _ => return,
        };
        open.hovered = Some(match open.hovered {
            None if step > 0 => 0,
            None => count - 1,
            Some(index) => (index as isize + step).rem_euclid(count as isize) as usize,
        });
        open.keyboard_at = Some(cursor_offset(&open.place));
        self.present();
    }

    fn run_slice(&mut self, ring: usize, slice: usize) {
        let Some(action) = self.config.rings.get(ring).and_then(|r| r.slices.get(slice)).map(|s| s.action.clone()) else {
            return self.close();
        };
        if let Action::Ring(target) = action {
            return self.enter(target);
        }
        self.close();
        action.run();
    }

    fn enter(&mut self, target: usize) {
        let Some(open) = self.open.as_mut() else { return };
        if open.parents.len() >= MAX_DEPTH {
            return self.close();
        }
        let from = std::mem::replace(&mut open.ring, target);
        open.parents.push(from);
        self.switch_ring();
    }

    fn back(&mut self) {
        let Some(open) = self.open.as_mut() else { return };
        let Some(parent) = open.parents.pop() else { return };
        open.ring = parent;
        self.switch_ring();
    }

    fn switch_ring(&mut self) {
        let Some(target) = self.open.as_ref().map(|open| open.ring) else { return };
        let visible = self.visible(target);
        self.hide_trail();
        let Some(ring) = self.config.rings.get(target) else { return self.close() };
        let Some(open) = self.open.as_mut() else { return };
        open.images = icons::load_all(visible.iter().map(|&i| &ring.slices[i].icon), render::icon_pixels(open.place.scale));
        open.visible = visible;
        open.hovered = None;
        open.keyboard_at = None;
        open.sticky = true;
        open.opened_at = now();
        unsafe {
            let _ = SetCursorPos(open.place.origin.x, open.place.origin.y);
        }
        self.press = None;
        hook::set_ring_state(true, true);
        self.present();
        self.start_ticking();
    }

    fn ring_for(&self, ring: usize) -> usize {
        if !self.config.rings.iter().any(|r| r.replaces == Some(ring)) {
            return ring;
        }
        let app = window::foreground_app().unwrap_or_default();
        let title = window::foreground_title().to_lowercase();
        let mut best: Option<(usize, u8)> = None;
        for (index, candidate) in self.config.rings.iter().enumerate() {
            let app_fits = candidate.apps.is_empty() || candidate.apps.contains(&app);
            let title_fits = candidate.titles.is_empty() || candidate.titles.iter().any(|t| title.contains(t.as_str()));
            if candidate.replaces != Some(ring) || !app_fits || !title_fits {
                continue;
            }
            let score = 2 * !candidate.titles.is_empty() as u8 + !candidate.apps.is_empty() as u8;
            if best.is_none_or(|(_, top)| score > top) {
                best = Some((index, score));
            }
        }
        best.map_or(ring, |(index, _)| index)
    }

    fn visible(&mut self, ring: usize) -> Vec<usize> {
        let Some(slices) = self.config.rings.get(ring).map(|r| &r.slices) else { return Vec::new() };
        let situation = &mut self.situation;
        let shown: Vec<usize> = (0..slices.len()).filter(|&i| slices[i].when.is_none_or(|c| situation.allows(c))).collect();
        if shown.is_empty() { (0..slices.len()).collect() } else { shown }
    }

    fn show(&mut self, ring: usize, visible: Vec<usize>, place: Placement, parents: Vec<usize>, sticky: bool) {
        self.theme = theme::current();
        let Ok(surface) = Surface::new(place.size) else { return };
        let images = self.config.rings.get(ring).map_or_else(Vec::new, |r| {
            icons::load_all(visible.iter().map(|&i| &r.slices[i].icon), render::icon_pixels(place.scale))
        });
        self.open = Some(OpenRing {
            surface,
            ring,
            visible,
            parents,
            images,
            place,
            hovered: None,
            keyboard_at: None,
            opened_at: now(),
            animate: animations_enabled(),
            sticky,
        });
        self.present();
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        hook::set_ring_state(true, sticky);
        self.start_ticking();
    }

    fn close(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TICK_TIMER);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.hide_trail();
        hook::set_ring_state(false, false);
        self.open = None;
        self.press = None;
    }

    fn start_ticking(&self) {
        unsafe {
            SetTimer(Some(self.hwnd), TICK_TIMER, 10, None);
        }
    }

    fn tick(&mut self) {
        if let Some(press) = self.press.as_mut() {
            let offset = cursor_offset(&press.place);
            press.track(offset);
            press.stroke.add(offset, now_ms());
        }
        if self.turbo_released() {
            if let Some(press) = self.press.take() {
                return self.finish(press);
            }
        }
        if self.follow_stroke() {
            return;
        }
        if let (Some(press), None) = (self.press.as_ref(), self.open.as_ref()) {
            let hovering = press.parents.is_empty() && hovered_now(&press.visible, &press.place).is_some();
            if elapsed_ms(press.at) >= SHOW_DELAY_MS || hovering {
                let (ring, visible, place, parents) = (press.ring, press.visible.clone(), press.place, press.parents.clone());
                self.show(ring, visible, place, parents, false);
            }
            return;
        }
        let Some(open) = self.open.as_mut() else { return };
        let offset = cursor_offset(&open.place);
        if open.keyboard_at.is_some_and(|at| at != offset) {
            open.keyboard_at = None;
        }
        let hovered = if open.keyboard_at.is_some() { open.hovered } else { hovered_now(&open.visible, &open.place) };
        let animating = open.animate && elapsed_ms(open.opened_at) < OPEN_ANIMATION_MS + 20.0;
        if hovered != open.hovered || animating {
            open.hovered = hovered;
            self.present();
        }
    }

    fn turbo_released(&self) -> bool {
        let Some(press) = self.press.as_ref().filter(|p| p.turbo) else { return false };
        let Some(trigger) = self.config.triggers.get(press.trigger) else { return true };
        keys::held_modifiers() & trigger.modifiers != trigger.modifiers
    }

    fn follow_stroke(&mut self) -> bool {
        let Some(pause) = self.config.gesture_pause else { return false };
        let Some(press) = self.press.as_ref() else { return false };
        if press.parents.len() >= MAX_DEPTH {
            return false;
        }
        let Some(at) = press.stroke.mark(press.place.scale, pause as f64, now_ms()) else { return false };
        let Some(chosen) = slice_at(at.0, at.1, press.visible.len(), press.place.scale) else { return false };
        let slice = self.config.rings.get(press.ring).and_then(|r| r.slices.get(press.visible[chosen]));
        let Some(Action::Ring(target)) = slice.map(|s| &s.action) else { return false };
        let corner = POINT { x: press.place.origin.x + at.0.round() as i32, y: press.place.origin.y + at.1.round() as i32 };
        self.mark_into(*target, chosen, corner);
        true
    }

    fn mark_into(&mut self, target: usize, chosen: usize, corner: POINT) {
        let visible = self.visible(target);
        let place = placement_at(corner, self.config.ring_scale);
        if place.origin.x != corner.x || place.origin.y != corner.y {
            let mut cursor = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut cursor);
                let _ = SetCursorPos(cursor.x + place.origin.x - corner.x, cursor.y + place.origin.y - corner.y);
            }
        }
        let shown = self.open.is_some();
        if let Some(open) = self.open.as_mut() {
            open.hovered = Some(chosen);
            open.keyboard_at = None;
            open.animate = false;
        }
        self.present();
        if let Some(open) = self.open.take() {
            self.show_trail(open.surface, open.place);
        }
        let Some(press) = self.press.as_mut() else { return };
        press.parents.push(press.ring);
        press.ring = target;
        press.visible = visible;
        press.place = place;
        press.at = now();
        press.farthest = (0.0, 0.0);
        press.warped_from = None;
        press.stroke = Gesture::default();
        if shown {
            let (visible, parents) = (press.visible.clone(), press.parents.clone());
            self.show(target, visible, place, parents, false);
        }
    }

    fn show_trail(&mut self, surface: Surface, place: Placement) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: TRAIL_ALPHA,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let extent = SIZE { cx: surface.size, cy: surface.size };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.trail,
                None,
                Some(&place.top_left),
                Some(&extent),
                Some(surface.dc()),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = SetWindowPos(self.trail, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = ShowWindow(self.trail, SW_SHOWNOACTIVATE);
        }
        self.trail_surface = Some(surface);
    }

    fn hide_trail(&mut self) {
        if self.trail_surface.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.trail, SW_HIDE);
            }
        }
    }

    fn present(&mut self) {
        let Some(open) = self.open.as_mut() else { return };
        let Some(ring) = self.config.rings.get(open.ring) else { return };
        let progress = if open.animate { (elapsed_ms(open.opened_at) / OPEN_ANIMATION_MS).min(1.0) as f32 } else { 1.0 };
        let eased = 1.0 - (1.0 - progress).powi(3);
        let slices: Vec<&Slice> = open.visible.iter().filter_map(|&i| ring.slices.get(i)).collect();
        let view = RingView {
            slices: &slices,
            images: &open.images,
            back: !open.parents.is_empty(),
            labels: self.config.labels,
            hovered: open.hovered,
            theme: &self.theme,
            fonts: &self.fonts,
            scale: open.place.scale,
            zoom: 0.9 + 0.1 * eased,
        };
        let size = open.surface.size;
        render::draw(open.surface.pixels(), size, &view);

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255.0 * eased).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let extent = SIZE { cx: size, cy: size };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&open.place.top_left),
                Some(&extent),
                Some(open.surface.dc()),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    fn reload(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), RELOAD_TIMER);
        }
        let Ok(text) = std::fs::read_to_string(&self.config_path) else { return };
        if text == self.config_text {
            return;
        }
        self.config_text = text;
        match config::parse(&self.config_text) {
            Ok(config) => {
                self.close();
                diagnostics::log("config reloaded");
                hook::set_triggers(config.triggers.clone());
                hook::set_excluded(config.excluded_apps.clone());
                let was_admin = self.config.run_as_admin;
                self.config = config;
                if self.config.run_as_admin != was_admin {
                    apply_admin(self.config.run_as_admin);
                }
            }
            Err(error) => {
                diagnostics::log(&format!("config not reloaded: {error}"));
                self.tray.notify("Revolve couldn't read your config", &format!("{error}. The previous settings stay active."));
            }
        }
    }

    fn tray_menu(&mut self, x: i32, y: i32) {
        match self.tray.show_menu(x, y) {
            Some(Command::TogglePause) => {
                self.paused = !self.paused;
                self.close();
                hook::set_paused(self.paused || self.held);
                self.tray.set_paused(self.paused);
            }
            Some(Command::Settings) => open_settings(),
            Some(Command::Report) => diagnostics::report_problem(),
            Some(Command::Quit) => unsafe { PostQuitMessage(0) },
            None => {}
        }
    }
}

impl App {
    fn hold(&mut self, on: bool) {
        self.held = on;
        self.close();
        hook::set_paused(self.paused || on);
        unsafe {
            if on {
                SetTimer(Some(self.hwnd), HOLD_TIMER, HOLD_LIMIT_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), HOLD_TIMER);
            }
        }
    }
}

fn open_settings() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    actions::start_self("--settings");
}

fn hold_message() -> u32 {
    thread_local! {
        static ID: u32 = unsafe { RegisterWindowMessageW(w!("Revolve.hold")) };
    }
    ID.with(|id| *id)
}

fn hovered_now(visible: &[usize], place: &Placement) -> Option<usize> {
    let (dx, dy) = cursor_offset(place);
    slice_at(dx, dy, visible.len(), place.scale)
}

fn cursor_offset(place: &Placement) -> (f32, f32) {
    let mut cursor = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor);
    }
    ((cursor.x - place.origin.x) as f32, (cursor.y - place.origin.y) as f32)
}

fn placement_at_cursor(size: f32) -> (Placement, Option<POINT>) {
    let mut cursor = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor);
    }
    let place = placement_at(cursor, size);
    if (place.origin.x, place.origin.y) == (cursor.x, cursor.y) {
        return (place, None);
    }
    unsafe {
        let _ = SetCursorPos(place.origin.x, place.origin.y);
    }
    (place, Some(cursor))
}

fn placement_at(cursor: POINT, size: f32) -> Placement {
    unsafe {
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);

        let scale = dpi_x as f32 / 96.0 * size;
        let size = surface_size(scale);
        let radius = (OUTER_RADIUS * scale).ceil() as i32;
        let work = info.rcWork;
        let cx = cursor.x.clamp(work.left + radius, (work.right - radius).max(work.left + radius));
        let cy = cursor.y.clamp(work.top + radius, (work.bottom - radius).max(work.top + radius));
        let top_left = POINT { x: cx - size / 2, y: cy - size / 2 };
        Placement { origin: POINT { x: cx, y: cy }, top_left, scale, size }
    }
}

fn apply_admin(admin: bool) {
    if admin == elevation::is_elevated() {
        autostart::sync(admin);
        return;
    }
    if !admin {
        autostart::sync(false);
    }
    elevation::restart(admin);
}

fn acquire_instance(replace: bool) -> Option<HANDLE> {
    for attempt in 0..60 {
        unsafe {
            let handle = CreateMutexW(None, true, w!("Local\\Revolve.instance"));
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            match handle {
                Ok(handle) if !taken => return Some(handle),
                Ok(handle) => {
                    let _ = CloseHandle(handle);
                }
                Err(_) => {}
            }
            if !replace {
                return None;
            }
            if attempt == 0 {
                if let Ok(ring) = FindWindowW(w!("Revolve.ring"), None) {
                    let _ = PostMessageW(Some(ring), quit_message(), WPARAM(0), LPARAM(0));
                }
            }
            Sleep(100);
        }
    }
    None
}

fn quit_message() -> u32 {
    thread_local! {
        static ID: u32 = unsafe { RegisterWindowMessageW(w!("Revolve.quit")) };
    }
    ID.with(|id| *id)
}

fn elevate_failed_message() -> u32 {
    thread_local! {
        static ID: u32 = unsafe { RegisterWindowMessageW(w!("Revolve.elevate-failed")) };
    }
    ID.with(|id| *id)
}

fn taskbar_created() -> u32 {
    thread_local! {
        static ID: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    ID.with(|id| *id)
}

fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled != 0
}

fn now() -> i64 {
    let mut value = 0;
    unsafe {
        let _ = QueryPerformanceCounter(&mut value);
    }
    value
}

fn now_ms() -> f64 {
    let mut frequency = 1;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    now() as f64 * 1000.0 / frequency as f64
}

fn elapsed_ms(since: i64) -> f64 {
    let mut frequency = 1;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (now() - since) as f64 * 1000.0 / frequency as f64
}

fn fail(message: &str) {
    let text = HSTRING::from(message);
    unsafe {
        MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Revolve"), MB_OK | MB_ICONWARNING);
    }
}
