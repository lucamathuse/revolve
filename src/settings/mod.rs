mod bridge;

use crate::theme;
use crate::tray;
use bridge::Bridge;
use std::cell::RefCell;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};
use windows62::Win32::Foundation as f62;

const PAGE: &str = include_str!("page.html");
const STYLE: &str = include_str!("style.css");
const SCRIPT: &str = include_str!("app.js");
const ICON_NAMES: &str = include_str!("icons.js");

const WIDTH: f32 = 1240.0;
const HEIGHT: f32 = 800.0;

struct Host {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    bridge: Bridge,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Ok(existing) = FindWindowW(w!("ringmenu.settings"), None) {
            let _ = ShowWindow(existing, SW_RESTORE);
            let _ = SetForegroundWindow(existing);
            return Ok(());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: tray::window_icon(32),
            hIconSm: tray::window_icon(16),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("ringmenu.settings"),
            ..Default::default()
        };
        RegisterClassExW(&class);

        let (x, y, width, height) = initial_rect();
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("ringmenu.settings"),
            w!("ringmenu settings"),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        apply_backdrop(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);

        if let Err(error) = attach_webview(hwnd) {
            let text = HSTRING::from(format!(
                "The settings window needs the Microsoft Edge WebView2 Runtime, which comes with Windows 11.\n\n{error:?}"
            ));
            MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), w!("ringmenu"), MB_OK | MB_ICONWARNING);
            let _ = DestroyWindow(hwnd);
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        HOST.with(|host| {
            if let Some(mut host) = host.borrow_mut().take() {
                host.bridge.release_hold();
                let _ = host.controller.Close();
            }
        });
    }
    Ok(())
}

fn attach_webview(hwnd: HWND) -> std::result::Result<(), webview2_com::Error> {
    let data_folder = std::env::var("LOCALAPPDATA").map(|d| format!("{d}\\ringmenu\\WebView2")).unwrap_or_default();
    let (tx, rx) = std::sync::mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                windows62::core::PCWSTR::null(),
                &windows62::core::HSTRING::from(data_folder),
                None::<&ICoreWebView2EnvironmentOptions>,
                &handler,
            )
            .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error, environment| {
            error?;
            tx.send(environment).map_err(|_| windows62::core::Error::from(f62::E_UNEXPECTED))
        }),
    )?;
    let environment = rx.recv().map_err(|_| webview2_com::Error::SendError)?.ok_or(webview2_com::Error::TaskCanceled)?;

    let (tx, rx) = std::sync::mpsc::channel();
    let parent = f62::HWND(hwnd.0);
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            environment.CreateCoreWebView2Controller(parent, &handler).map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error, controller| {
            error?;
            tx.send(controller).map_err(|_| windows62::core::Error::from(f62::E_UNEXPECTED))
        }),
    )?;
    let controller = rx.recv().map_err(|_| webview2_com::Error::SendError)?.ok_or(webview2_com::Error::TaskCanceled)?;

    unsafe {
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        controller.SetBounds(to_rect62(client))?;
        if let Ok(controller2) = windows62::core::Interface::cast::<ICoreWebView2Controller2>(&controller) {
            controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
        }
        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetAreDevToolsEnabled(cfg!(debug_assertions))?;
        if let Ok(settings3) = windows62::core::Interface::cast::<ICoreWebView2Settings3>(&settings) {
            settings3.SetAreBrowserAcceleratorKeysEnabled(cfg!(debug_assertions))?;
        }

        let mut token = 0i64;
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(|webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else { return Ok(()) };
                let mut json = windows62::core::PWSTR::null();
                args.WebMessageAsJson(&mut json)?;
                let request = take_pwstr(json);
                let reply = HOST.with(|host| host.borrow_mut().as_mut().and_then(|h| h.bridge.handle(&request)));
                if let Some(reply) = reply {
                    webview.PostWebMessageAsJson(&windows62::core::HSTRING::from(reply))?;
                }
                Ok(())
            })),
            &mut token,
        )?;

        let page = PAGE.replace("/*STYLE*/", STYLE).replace("/*ICONS*/", ICON_NAMES).replace("/*SCRIPT*/", SCRIPT);
        webview.NavigateToString(&windows62::core::HSTRING::from(page))?;
        controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;

        HOST.with(|host| *host.borrow_mut() = Some(Host { controller, webview, bridge: Bridge::new(hwnd) }));
    }
    Ok(())
}

extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_SIZE => with_host(|host| {
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let _ = host.controller.SetBounds(to_rect62(client));
            }),
            WM_SETFOCUS => with_host(|host| {
                let _ = host.controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }),
            WM_DPICHANGED => {
                let suggested = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            WM_SETTINGCHANGE => {
                apply_backdrop(hwnd);
                with_host(|host| {
                    let reply = host.bridge.theme_message();
                    let _ = host.webview.PostWebMessageAsJson(&windows62::core::HSTRING::from(reply));
                });
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
                info.ptMinTrackSize = POINT { x: (560.0 * scale) as i32, y: (480.0 * scale) as i32 };
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn with_host(action: impl FnOnce(&mut Host)) {
    HOST.with(|cell| {
        if let Ok(mut host) = cell.try_borrow_mut() {
            if let Some(host) = host.as_mut() {
                action(host);
            }
        }
    });
}

fn apply_backdrop(hwnd: HWND) {
    let dark: i32 = (!theme::is_light()).into();
    let mica = DWMSBT_MAINWINDOW;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const i32).cast(), 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&mica as *const DWM_SYSTEMBACKDROP_TYPE).cast(), 4);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
    }
}

fn initial_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut unused) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let scale = dpi as f32 / 96.0;
        let width = ((WIDTH * scale) as i32).min(work.right - work.left);
        let height = ((HEIGHT * scale) as i32).min(work.bottom - work.top);
        (work.left + (work.right - work.left - width) / 2, work.top + (work.bottom - work.top - height) / 2, width, height)
    }
}

fn to_rect62(r: RECT) -> f62::RECT {
    f62::RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}
