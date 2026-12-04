use super::WindowAction;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

pub fn apply(action: WindowAction) {
    let Some(window) = target() else { return };
    unsafe {
        let command = |sc: u32| {
            let _ = PostMessageW(Some(window), WM_SYSCOMMAND, WPARAM(sc as usize), LPARAM(0));
        };
        match action {
            WindowAction::Minimize => command(SC_MINIMIZE),
            WindowAction::Maximize => command(if IsZoomed(window).as_bool() { SC_RESTORE } else { SC_MAXIMIZE }),
            WindowAction::Close => command(SC_CLOSE),
            WindowAction::Topmost => {
                let topmost = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let after = if topmost { HWND_NOTOPMOST } else { HWND_TOPMOST };
                let _ = SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            WindowAction::NextMonitor => move_to_next_monitor(window),
        }
    }
}

pub fn foreground_app() -> Option<String> {
    process_name(foreground_pid())
}

pub fn foreground_title() -> String {
    let mut title = [0u16; 512];
    let len = unsafe { GetWindowTextW(GetForegroundWindow(), &mut title) } as usize;
    String::from_utf16_lossy(&title[..len])
}

pub fn foreground_pid() -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    }
    pid
}

pub fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        Some(path.rsplit('\\').next()?.to_lowercase())
    }
}

fn target() -> Option<HWND> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || IsIconic(window).as_bool() {
            return None;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class.as_str()) {
            return None;
        }
        Some(window)
    }
}

unsafe fn move_to_next_monitor(window: HWND) {
    let mut monitors: Vec<RECT> = Vec::new();
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                (*(list.0 as *mut Vec<RECT>)).push(info.rcWork);
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut monitors as *mut _ as isize));
        if monitors.len() < 2 {
            return;
        }
        monitors.sort_by_key(|r| (r.left, r.top));
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info);
        let from = info.rcWork;
        let index = monitors.iter().position(|r| *r == from).unwrap_or(0);
        let to = monitors[(index + 1) % monitors.len()];

        let maximized = IsZoomed(window).as_bool();
        if maximized {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let mut rect = RECT::default();
        let _ = GetWindowRect(window, &mut rect);
        let (width, height) = ((rect.right - rect.left).min(to.right - to.left), (rect.bottom - rect.top).min(to.bottom - to.top));
        let along = |pos: i32, from_start: i32, from_len: i32, to_start: i32, to_len: i32, size: i32| {
            let room = (from_len - size).max(1) as f32;
            let share = ((pos - from_start) as f32 / room).clamp(0.0, 1.0);
            to_start + (share * (to_len - size).max(0) as f32).round() as i32
        };
        let x = along(rect.left, from.left, from.right - from.left, to.left, to.right - to.left, width);
        let y = along(rect.top, from.top, from.bottom - from.top, to.top, to.bottom - to.top, height);
        let _ = SetWindowPos(window, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        if maximized {
            let _ = ShowWindow(window, SW_MAXIMIZE);
        }
    }
}
