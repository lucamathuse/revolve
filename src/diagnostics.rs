use crate::{actions, config, elevation};
use std::io::Write;
use std::path::PathBuf;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

const MAX_LOG_BYTES: u64 = 256 * 1024;
const LINES_IN_REPORT: usize = 40;
const MAX_REPORT_CHARS: usize = 5000;
const NEW_ISSUE: &str = "https://github.com/lucamathuse/revolve/issues/new";

pub fn log_path() -> PathBuf {
    config::path().with_file_name("revolve.log")
}

pub fn log(message: &str) {
    let path = log_path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = std::fs::rename(&path, path.with_file_name("revolve.old.log"));
    }
    let time = unsafe { GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {message}\r\n",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    );
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn log_panics() {
    std::panic::set_hook(Box::new(|info| log(&format!("crashed: {info}"))));
}

pub fn summary() -> String {
    format!(
        "Revolve {} on Windows {}, {}",
        env!("CARGO_PKG_VERSION"),
        windows_version(),
        if elevation::is_elevated() { "running as administrator" } else { "running without administrator rights" }
    )
}

pub fn report_problem() {
    actions::launch(&issue_url(), "");
}

fn issue_url() -> String {
    let text = std::fs::read_to_string(log_path()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut recent = lines[lines.len().saturating_sub(LINES_IN_REPORT)..].join("\n");
    if recent.len() > MAX_REPORT_CHARS {
        let cut = recent.len() - MAX_REPORT_CHARS;
        let start = (cut..recent.len()).find(|&i| recent.is_char_boundary(i)).unwrap_or(recent.len());
        recent = recent[start..].to_string();
    }
    let body = format!(
        "**What happened?**\n\n\n**What did you expect instead?**\n\n\n**How can I make it happen too?**\n\n\n---\n{}\n\n<details><summary>Recent log</summary>\n\n```\n{}\n```\n</details>\n",
        summary(),
        anonymize(&recent)
    );
    format!("{NEW_ISSUE}?body={}", encode(&body))
}

fn anonymize(text: &str) -> String {
    let mut text = text.to_string();
    if let Ok(home) = std::env::var("USERPROFILE") {
        if !home.is_empty() {
            text = text.replace(&home, "%USERPROFILE%");
        }
    }
    if let Ok(user) = std::env::var("USERNAME") {
        if user.len() > 2 {
            text = text.replace(&user, "<user>");
        }
    }
    text
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn windows_version() -> String {
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let build = registry_text(key, w!("CurrentBuild")).unwrap_or_else(|| "?".into());
    let update = registry_number(key, w!("UBR")).map(|n| format!(".{n}")).unwrap_or_default();
    let release = registry_text(key, w!("DisplayVersion")).map(|v| format!(" ({v})")).unwrap_or_default();
    format!("build {build}{update}{release}")
}

fn registry_text(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 128];
    let mut size = (buffer.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key, value, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..len]))
}

fn registry_number(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key, value, RRF_RT_REG_DWORD, None, Some((&mut data as *mut u32).cast()), Some(&mut size)).ok().ok()?;
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_text_is_encoded_and_anonymized() {
        assert_eq!(encode("a b&c\n✓"), "a%20b%26c%0A%E2%9C%93");
        if let Ok(home) = std::env::var("USERPROFILE") {
            assert_eq!(anonymize(&format!("{home}\\x")), "%USERPROFILE%\\x");
        }
        assert!(windows_version().starts_with("build "));
    }
}
