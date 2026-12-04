use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::CountClipboardFormats;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::EM_GETSEL;
use windows::Win32::UI::WindowsAndMessaging::*;

const ANSWER_WAIT: Duration = Duration::from_millis(150);
const PARENTS_TO_TRY: usize = 4;

pub fn clipboard_filled() -> bool {
    unsafe { CountClipboardFormats() > 0 }
}

pub fn text_selected() -> Option<bool> {
    if let Some(selected) = edit_control_selection() {
        return Some(selected);
    }
    static WORKER: OnceLock<Sender<Sender<Option<bool>>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (requests, incoming) = channel::<Sender<Option<bool>>>();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let automation: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
            for reply in incoming {
                let _ = reply.send(automation.as_ref().and_then(|a| unsafe { uia_selection(a) }));
            }
        });
        requests
    });
    let (reply, answer) = channel();
    worker.send(reply).ok()?;
    answer.recv_timeout(ANSWER_WAIT).ok().flatten()
}

fn focused_window() -> Option<HWND> {
    unsafe {
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        (!info.hwndFocus.is_invalid()).then_some(info.hwndFocus)
    }
}

fn edit_control_selection() -> Option<bool> {
    edit_selection(focused_window()?)
}

fn edit_selection(focus: HWND) -> Option<bool> {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(focus, &mut class) } as usize;
    let class = String::from_utf16_lossy(&class[..len]).to_ascii_lowercase();
    if class != "edit" && !class.starts_with("richedit") && !class.contains(".edit.") {
        return None;
    }
    let mut result = 0usize;
    let answered = unsafe {
        SendMessageTimeoutW(focus, EM_GETSEL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut result))
    };
    if answered.0 == 0 {
        return None;
    }
    Some(result & 0xFFFF != (result >> 16) & 0xFFFF)
}

unsafe fn uia_selection(automation: &IUIAutomation) -> Option<bool> {
    unsafe { selection_from(automation, automation.GetFocusedElement().ok()?) }
}

unsafe fn selection_from(automation: &IUIAutomation, mut element: IUIAutomationElement) -> Option<bool> {
    unsafe {
        let walker = automation.ControlViewWalker().ok()?;
        for _ in 0..=PARENTS_TO_TRY {
            if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                let ranges = pattern.GetSelection().ok()?;
                for index in 0..ranges.Length().ok()? {
                    let range = ranges.GetElement(index).ok()?;
                    if range.CompareEndpoints(TextPatternRangeEndpoint_Start, &range, TextPatternRangeEndpoint_End).ok()? != 0 {
                        return Some(true);
                    }
                }
                return Some(false);
            }
            element = walker.GetParentElement(&element).ok()?;
        }
        None
    }
}
