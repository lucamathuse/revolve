use crate::actions;
use crate::elevation;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn enabled() -> bool {
    run_value_exists() || task_exists()
}

pub fn set(on: bool, admin: bool) {
    let elevated = elevation::is_elevated();
    if admin && elevated {
        delete_run_value();
        if on {
            create_task();
        } else {
            delete_task();
        }
        return;
    }
    if on {
        set_run_value();
    } else {
        delete_run_value();
    }
    if elevated || !admin {
        delete_task();
    }
}

pub fn sync(admin: bool) {
    if enabled() {
        set(true, admin);
    }
}

pub fn migrate_old_name() {
    unsafe {
        if RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("ringmenu")).is_ok() {
            set_run_value();
        }
    }
}

fn run_value_exists() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

fn set_run_value() {
    let Ok(exe) = std::env::current_exe() else { return };
    let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(value.as_ptr().cast(), value.len() * 2) };
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"), REG_SZ.0, Some(bytes.as_ptr().cast()), bytes.len() as u32);
    }
}

fn delete_run_value() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Revolve"));
    }
}

fn task_name() -> String {
    format!("Revolve ({})", std::env::var("USERNAME").unwrap_or_default())
}

fn schtasks(args: &str) -> bool {
    let system = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    actions::run_and_wait(&format!("\"{system}\\System32\\schtasks.exe\" {args}")) == Some(0)
}

fn task_exists() -> bool {
    schtasks(&format!("/Query /TN \"{}\"", task_name()))
}

fn delete_task() {
    if task_exists() {
        schtasks(&format!("/Delete /TN \"{}\" /F", task_name()));
    }
}

fn create_task() {
    let Ok(exe) = std::env::current_exe() else { return };
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = task_xml(&exe.to_string_lossy(), &user);
    let file = std::env::temp_dir().join("revolve-task.xml");
    let bytes: Vec<u8> = std::iter::once(0xFEFFu16).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    if std::fs::write(&file, bytes).is_ok() {
        schtasks(&format!("/Create /TN \"{}\" /XML \"{}\" /F", task_name(), file.display()));
        let _ = std::fs::remove_file(&file);
    }
}

fn task_xml(exe: &str, user: &str) -> String {
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, user) = (escape(exe), escape(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Revolve with administrator rights when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command></Exec></Actions>
</Task>"#
    )
}
