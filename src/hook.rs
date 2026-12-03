use crate::actions::window;
use crate::config::{Trigger, TriggerInput};
use crate::keys::{self, MouseButton, ALT, INJECTED_TAG, WIN};
use std::cell::Cell;
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const MSG_TRIGGER_DOWN: u32 = WM_APP + 1;
pub const MSG_TRIGGER_UP: u32 = WM_APP + 2;
pub const MSG_CLICK: u32 = WM_APP + 3;
pub const MSG_CANCEL: u32 = WM_APP + 4;

pub const CLICK_LEFT: usize = 0;
pub const CLICK_RIGHT: usize = 1;

struct Shared {
    triggers: Vec<Trigger>,
    paused: bool,
    ring_open: bool,
    sticky: bool,
    window: isize,
    excluded: Vec<String>,
    excluded_pid: Option<(u32, bool)>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    triggers: Vec::new(),
    paused: false,
    ring_open: false,
    sticky: false,
    window: 0,
    excluded: Vec::new(),
    excluded_pid: None,
});

thread_local! {
    static ACTIVE: Cell<Option<(usize, TriggerInput)>> = const { Cell::new(None) };
}

pub fn start(window: HWND) {
    lock(|s| s.window = window.0 as isize);
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let instance = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        let _mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), instance, 0);
        let _keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), instance, 0);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {}
    });
}

pub fn set_triggers(triggers: Vec<Trigger>) {
    lock(|s| s.triggers = triggers);
}

pub fn set_excluded(apps: Vec<String>) {
    lock(|s| {
        s.excluded = apps;
        s.excluded_pid = None;
    });
}

fn excluded_in_front(shared: &mut Shared) -> bool {
    if shared.excluded.is_empty() {
        return false;
    }
    let pid = window::foreground_pid();
    match shared.excluded_pid {
        Some((cached, excluded)) if cached == pid => excluded,
        _ => {
            let excluded = window::process_name(pid).is_some_and(|name| shared.excluded.contains(&name));
            shared.excluded_pid = Some((pid, excluded));
            excluded
        }
    }
}

pub fn set_paused(paused: bool) {
    lock(|s| s.paused = paused);
}

pub fn set_ring_state(open: bool, sticky: bool) {
    lock(|s| {
        s.ring_open = open;
        s.sticky = open && sticky;
    });
}

fn lock<R: Default>(action: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.lock().map(|mut s| action(&mut s)).unwrap_or_default()
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if info.dwExtraInfo != INJECTED_TAG && handle_mouse(wparam.0 as u32, info) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn handle_mouse(message: u32, info: &MSLLHOOKSTRUCT) -> bool {
    let button = match message {
        WM_MBUTTONDOWN | WM_MBUTTONUP => Some(MouseButton::Middle),
        WM_XBUTTONDOWN | WM_XBUTTONUP if (info.mouseData >> 16) == 1 => Some(MouseButton::X1),
        WM_XBUTTONDOWN | WM_XBUTTONUP => Some(MouseButton::X2),
        _ => None,
    };
    let Ok(mut shared) = SHARED.lock() else { return false };
    if shared.paused {
        return false;
    }

    if let Some(button) = button {
        let input = TriggerInput::Mouse(button);
        let down = matches!(message, WM_MBUTTONDOWN | WM_XBUTTONDOWN);
        if down && ACTIVE.get().is_none() {
            let modifiers = keys::held_modifiers();
            let found = shared.triggers.iter().position(|t| t.input == input && t.modifiers == modifiers);
            if let Some(index) = found.filter(|_| !excluded_in_front(&mut shared)) {
                ACTIVE.set(Some((index, input)));
                post(&shared, MSG_TRIGGER_DOWN, index);
                return true;
            }
        } else if !down {
            if let Some((index, active)) = ACTIVE.get() {
                if active == input {
                    ACTIVE.set(None);
                    post(&shared, MSG_TRIGGER_UP, index);
                    return true;
                }
            }
        }
        return false;
    }

    if shared.sticky {
        match message {
            WM_LBUTTONDOWN => post(&shared, MSG_CLICK, CLICK_LEFT),
            WM_RBUTTONDOWN => post(&shared, MSG_CLICK, CLICK_RIGHT),
            WM_LBUTTONUP | WM_RBUTTONUP => {}
            _ => return false,
        }
        return true;
    }
    false
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if info.dwExtraInfo != INJECTED_TAG && handle_key(info.vkCode as u16, down) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn handle_key(vk: u16, down: bool) -> bool {
    let Ok(mut shared) = SHARED.lock() else { return false };
    if shared.paused {
        return false;
    }
    if shared.ring_open && vk == VK_ESCAPE.0 {
        if down {
            post(&shared, MSG_CANCEL, 0);
        }
        return true;
    }

    let input = TriggerInput::Key(vk);
    if let Some((index, active)) = ACTIVE.get() {
        if active == input {
            if !down {
                ACTIVE.set(None);
                post(&shared, MSG_TRIGGER_UP, index);
            }
            return true;
        }
        return false;
    }
    if !down {
        return false;
    }
    let modifiers = keys::held_modifiers();
    let Some(index) = shared.triggers.iter().position(|t| t.input == input && t.modifiers == modifiers) else {
        return false;
    };
    if excluded_in_front(&mut shared) {
        return false;
    }
    if modifiers & (ALT | WIN) != 0 {
        keys::send_mask_key();
    }
    ACTIVE.set(Some((index, input)));
    post(&shared, MSG_TRIGGER_DOWN, index);
    true
}

fn post(shared: &Shared, message: u32, param: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(shared.window as *mut _)), message, WPARAM(param), LPARAM(0));
    }
}
