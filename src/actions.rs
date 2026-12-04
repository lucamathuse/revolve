use crate::elevation;
use crate::keys::{self, Chord};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Threading::*;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::core::{HSTRING, PCWSTR, PWSTR};

pub mod window;

#[derive(Clone, Debug)]
pub enum Action {
    Nothing,
    Keys(Vec<Chord>),
    Text(String),
    Launch { target: String, args: String, admin: bool },
    Run { command: String, console: bool, admin: bool },
    Window(WindowAction),
    Ring(usize),
    Steps(Vec<Action>),
    Wait(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowAction {
    Minimize,
    Maximize,
    Close,
    Topmost,
    NextMonitor,
}

impl WindowAction {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.trim().to_ascii_lowercase().replace([' ', '_'], "-").as_str() {
            "minimize" | "minimise" => Ok(Self::Minimize),
            "maximize" | "maximise" => Ok(Self::Maximize),
            "close" => Ok(Self::Close),
            "topmost" | "on-top" | "always-on-top" => Ok(Self::Topmost),
            "next-monitor" | "next-screen" => Ok(Self::NextMonitor),
            other => Err(format!("window = \"{other}\" should be minimize, maximize, close, topmost or next-monitor")),
        }
    }
}

impl Action {
    pub fn run(&self) {
        match self {
            Action::Nothing | Action::Ring(_) => {}
            Action::Keys(chords) => keys::send_chords(chords),
            Action::Text(text) => keys::send_text(text),
            Action::Launch { target, args, admin } => launch_as(target, args, *admin),
            Action::Run { command, console, admin } => run_command(command, *console, *admin),
            Action::Window(action) => window::apply(*action),
            Action::Wait(ms) => std::thread::sleep(std::time::Duration::from_millis(*ms as u64)),
            Action::Steps(steps) => {
                let steps = steps.clone();
                let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || steps.iter().for_each(Action::run));
            }
        }
    }
}

fn run_command(command: &str, console: bool, admin: bool) {
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
    let (switch, flags) = if console { ("/k", CREATE_NEW_CONSOLE) } else { ("/c", CREATE_NO_WINDOW) };
    let home = std::env::var("USERPROFILE").ok();
    if admin != elevation::is_elevated() {
        elevation::start(admin, &comspec, &format!("{switch} {command}"), home.as_deref().unwrap_or(""), console);
        return;
    }
    start_in(&format!("\"{comspec}\" {switch} {command}"), flags, home.as_deref());
}

pub fn launch(target: &str, args: &str) {
    launch_as(target, args, false);
}

fn launch_as(target: &str, args: &str, admin: bool) {
    let target = expand(target.trim());
    let lower = target.to_ascii_lowercase();
    let is_program = [".exe", ".com", ".bat", ".cmd"].iter().any(|ext| lower.ends_with(ext));
    if admin != elevation::is_elevated() {
        let file = if is_program { resolve(&target) } else { target };
        elevation::start(admin, &file, &expand(args), "", true);
        return;
    }

    let command = if is_program || !args.is_empty() {
        let program = if is_program { resolve(&target) } else { target.clone() };
        format!("\"{program}\" {}", expand(args))
    } else {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        format!("\"{windir}\\explorer.exe\" \"{target}\"")
    };
    start(&command);
}

pub fn start_self(args: &str) {
    if let Ok(exe) = std::env::current_exe() {
        start(&format!("\"{}\" {args}", exe.display()));
    }
}

fn start(command: &str) {
    start_in(command, PROCESS_CREATION_FLAGS(0), None);
}

pub fn run_and_wait(command: &str) -> Option<u32> {
    let mut line: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(PCWSTR::null(), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, PCWSTR::null(), &startup, &mut process).ok()?;
        let finished = WaitForSingleObject(process.hProcess, 15_000) == WAIT_OBJECT_0;
        let mut code = 1;
        let _ = GetExitCodeProcess(process.hProcess, &mut code);
        let _ = CloseHandle(process.hProcess);
        let _ = CloseHandle(process.hThread);
        finished.then_some(code)
    }
}

fn start_in(command: &str, flags: PROCESS_CREATION_FLAGS, folder: Option<&str>) {
    let mut line: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    let folder = folder.map(HSTRING::from);
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    unsafe {
        if CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_DEFAULT_ERROR_MODE | flags,
            None,
            folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
            &startup,
            &mut process,
        )
        .is_ok()
        {
            let _ = CloseHandle(process.hProcess);
            let _ = CloseHandle(process.hThread);
        } else {
            let error = windows::core::Error::from_thread();
            crate::diagnostics::log(&format!("couldn't start {command}: {}", error.message()));
        }
    }
}

fn resolve(program: &str) -> String {
    if program.contains('\\') || program.contains('/') {
        return program.to_string();
    }
    let name: Vec<u16> = program.encode_utf16().chain(Some(0)).collect();
    let mut buffer = [0u16; 1024];
    let len = unsafe { SearchPathW(PCWSTR::null(), PCWSTR(name.as_ptr()), PCWSTR::null(), Some(&mut buffer), None) };
    if len == 0 || len as usize > buffer.len() {
        program.to_string()
    } else {
        String::from_utf16_lossy(&buffer[..len as usize])
    }
}

fn expand(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let source: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let mut buffer = vec![0u16; 2048];
    let len = unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut buffer)) } as usize;
    if len == 0 || len > buffer.len() {
        text.to_string()
    } else {
        String::from_utf16_lossy(&buffer[..len - 1])
    }
}
