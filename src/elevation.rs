use crate::actions;
use std::sync::OnceLock;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, HSTRING, Interface, PCWSTR, w};

pub fn is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    })
}

pub fn start(admin: bool, file: &str, params: &str, folder: &str, show: bool) {
    let mode = if admin { "admin" } else { "user" };
    actions::start_self(&format!("--start {mode} {} {} {} {}", show as u8, hex(file), hex(params), hex(folder)));
}

pub fn restart(admin: bool) {
    if let Ok(exe) = std::env::current_exe() {
        start(admin, &exe.to_string_lossy(), "--replace", "", true);
    }
}

pub fn helper(args: &[String]) {
    let [mode, show, file, params, folder] = args else { return };
    let (Some(file), Some(params), Some(folder)) = (unhex(file), unhex(params), unhex(folder)) else { return };
    let show = show == "1";
    if mode == "admin" {
        let started = start_admin(&file, &params, &folder, show);
        let ours = std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().eq_ignore_ascii_case(&file));
        if !started && ours {
            unsafe {
                if let Ok(ring) = FindWindowW(w!("Revolve.ring"), None) {
                    let _ = PostMessageW(Some(ring), RegisterWindowMessageW(w!("Revolve.elevate-failed")), WPARAM(0), LPARAM(0));
                }
            }
        }
    } else if start_user(&file, &params, &folder, show).is_err() {
        let _ = start_admin(&file, &params, &folder, show);
    }
}

fn start_admin(file: &str, params: &str, folder: &str, show: bool) -> bool {
    let (file, params, folder) = (HSTRING::from(file), HSTRING::from(params), HSTRING::from(folder));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: if is_elevated() { PCWSTR::null() } else { w!("runas") },
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: if folder.is_empty() { PCWSTR::null() } else { PCWSTR(folder.as_ptr()) },
        nShow: if show { SW_SHOWNORMAL.0 } else { SW_HIDE.0 },
        ..Default::default()
    };
    let result = unsafe { ShellExecuteExW(&mut info) };
    if let Err(error) = &result {
        crate::diagnostics::log(&format!("couldn't start {} as administrator: {}", file.to_string_lossy(), error.message()));
    }
    result.is_ok()
}

fn start_user(file: &str, params: &str, folder: &str, show: bool) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let empty = VARIANT::default();
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let provider: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let folder_view: IShellFolderViewDual = background.cast()?;
        let shell: IShellDispatch2 = folder_view.Application()?.cast()?;
        shell.ShellExecute(
            &BSTR::from(file),
            &VARIANT::from(BSTR::from(params)),
            &VARIANT::from(BSTR::from(folder)),
            &VARIANT::from(BSTR::new()),
            &VARIANT::from(if show { SW_SHOWNORMAL.0 } else { SW_HIDE.0 }),
        )?;
    }
    Ok(())
}

fn hex(text: &str) -> String {
    std::iter::once("x".to_string()).chain(text.bytes().map(|b| format!("{b:02x}"))).collect()
}

fn unhex(text: &str) -> Option<String> {
    let digits = text.strip_prefix('x')?.as_bytes();
    let bytes: Option<Vec<u8>> = digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        for text in ["", "C:\\Program Files\\App\\app.exe", "/c echo \"hi\" & pause", "äöü ✓"] {
            assert_eq!(unhex(&hex(text)).as_deref(), Some(text));
        }
    }
}
