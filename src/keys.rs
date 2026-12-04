use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;

pub const INJECTED_TAG: usize = 0x524D_454E;

const MASK_KEY: u16 = 0xE8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseButton {
    Middle,
    X1,
    X2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chord {
    pub modifiers: u8,
    pub vk: Option<u16>,
}

pub fn parse_chord(text: &str) -> Result<Chord, String> {
    let mut chord = Chord { modifiers: 0, vk: None };
    for part in text.split('+').map(str::trim) {
        if let Some(bit) = modifier_from_name(part) {
            chord.modifiers |= bit;
        } else if chord.vk.is_some() {
            return Err(format!("\"{text}\" has more than one main key"));
        } else {
            chord.vk = Some(vk_from_name(part).ok_or_else(|| format!("unknown key \"{part}\" in \"{text}\""))?);
        }
    }
    if chord.modifiers == 0 && chord.vk.is_none() {
        return Err("empty shortcut".into());
    }
    Ok(chord)
}

pub fn parse_sequence(text: &str) -> Result<Vec<Chord>, String> {
    text.split_whitespace().map(parse_chord).collect()
}

pub fn parse_mouse(text: &str) -> Result<(u8, MouseButton), String> {
    let mut modifiers = 0;
    let mut button = None;
    for part in text.split('+').map(str::trim) {
        if let Some(bit) = modifier_from_name(part) {
            modifiers |= bit;
        } else {
            button = Some(match part.to_ascii_lowercase().as_str() {
                "middle" | "mbutton" => MouseButton::Middle,
                "x1" | "back" => MouseButton::X1,
                "x2" | "forward" => MouseButton::X2,
                _ => return Err(format!("unknown mouse button \"{part}\" (use Middle, X1 or X2)")),
            });
        }
    }
    button.map(|b| (modifiers, b)).ok_or_else(|| format!("\"{text}\" names no mouse button"))
}

fn modifier_from_name(name: &str) -> Option<u8> {
    match name.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(CTRL),
        "alt" => Some(ALT),
        "shift" => Some(SHIFT),
        "win" | "windows" | "meta" => Some(WIN),
        _ => None,
    }
}

fn vk_from_name(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if bytes.len() == 1 && (bytes[0].is_ascii_alphabetic() || bytes[0].is_ascii_digit()) {
        return Some(bytes[0].to_ascii_uppercase() as u16);
    }
    if let Some(n) = lower.strip_prefix("num").and_then(|n| n.parse::<u16>().ok()) {
        return (n <= 9).then(|| VK_NUMPAD0.0 + n);
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| VK_F1.0 + n - 1);
    }
    let vk = match lower.as_str() {
        "space" => VK_SPACE,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" => VK_PRIOR,
        "pagedown" | "pgdn" => VK_NEXT,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "printscreen" | "prtsc" => VK_SNAPSHOT,
        "pause" => VK_PAUSE,
        "apps" | "menu" => VK_APPS,
        "plus" => VK_OEM_PLUS,
        "minus" => VK_OEM_MINUS,
        "comma" => VK_OEM_COMMA,
        "period" => VK_OEM_PERIOD,
        "volumeup" => VK_VOLUME_UP,
        "volumedown" => VK_VOLUME_DOWN,
        "volumemute" | "mute" => VK_VOLUME_MUTE,
        "mediaplaypause" | "playpause" => VK_MEDIA_PLAY_PAUSE,
        "medianext" | "nexttrack" | "medianexttrack" => VK_MEDIA_NEXT_TRACK,
        "mediaprev" | "prevtrack" | "mediaprevtrack" | "mediaprevioustrack" => VK_MEDIA_PREV_TRACK,
        "mediastop" => VK_MEDIA_STOP,
        "browserback" => VK_BROWSER_BACK,
        "browserforward" => VK_BROWSER_FORWARD,
        "browserrefresh" => VK_BROWSER_REFRESH,
        _ => return None,
    };
    Some(vk.0)
}

pub fn held_modifiers() -> u8 {
    let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0;
    let mut bits = 0;
    if down(VK_CONTROL) {
        bits |= CTRL;
    }
    if down(VK_MENU) {
        bits |= ALT;
    }
    if down(VK_SHIFT) {
        bits |= SHIFT;
    }
    if down(VK_LWIN) || down(VK_RWIN) {
        bits |= WIN;
    }
    bits
}

pub fn send_chords(chords: &[Chord]) {
    release_held_modifiers();
    for chord in chords {
        let mut inputs = Vec::with_capacity(10);
        let modifiers = modifier_keys(chord.modifiers);
        inputs.extend(modifiers.iter().map(|&vk| key(vk, false)));
        if let Some(vk) = chord.vk {
            inputs.push(key(VIRTUAL_KEY(vk), false));
            inputs.push(key(VIRTUAL_KEY(vk), true));
        }
        inputs.extend(modifiers.iter().rev().map(|&vk| key(vk, true)));
        send(&inputs);
    }
}

pub fn send_text(text: &str) {
    release_held_modifiers();
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for c in text.chars() {
        match c {
            '\n' => inputs.extend([key(VK_RETURN, false), key(VK_RETURN, true)]),
            '\r' => {}
            '\t' => inputs.extend([key(VK_TAB, false), key(VK_TAB, true)]),
            _ => {
                let mut units = [0u16; 2];
                for &unit in c.encode_utf16(&mut units).iter() {
                    inputs.push(unicode(unit, false));
                    inputs.push(unicode(unit, true));
                }
            }
        }
    }
    send(&inputs);
}

pub fn release_held_modifiers() {
    let held: Vec<VIRTUAL_KEY> = [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .filter(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
        .collect();
    if held.is_empty() {
        return;
    }
    let mut inputs = vec![key(VIRTUAL_KEY(MASK_KEY), false), key(VIRTUAL_KEY(MASK_KEY), true)];
    inputs.extend(held.into_iter().map(|vk| key(vk, true)));
    send(&inputs);
}

pub fn send_mask_key() {
    send(&[key(VIRTUAL_KEY(MASK_KEY), false), key(VIRTUAL_KEY(MASK_KEY), true)]);
}

pub fn replay_click(button: MouseButton) {
    let (down, up, data) = match button {
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        MouseButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        MouseButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    let click = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { mouseData: data, dwFlags: flags, dwExtraInfo: INJECTED_TAG, ..Default::default() },
        },
    };
    send(&[click(down), click(up)]);
}

fn modifier_keys(bits: u8) -> Vec<VIRTUAL_KEY> {
    [(CTRL, VK_LCONTROL), (ALT, VK_LMENU), (SHIFT, VK_LSHIFT), (WIN, VK_LWIN)]
        .into_iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, vk)| vk)
        .collect()
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: INJECTED_TAG },
        },
    }
}

fn unicode(unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: INJECTED_TAG },
        },
    }
}

fn is_extended(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_INSERT | VK_DELETE | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN
            | VK_LWIN | VK_RWIN | VK_RCONTROL | VK_RMENU | VK_APPS | VK_SNAPSHOT | VK_DIVIDE | VK_NUMLOCK
            | VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE | VK_MEDIA_PLAY_PAUSE | VK_MEDIA_NEXT_TRACK
            | VK_MEDIA_PREV_TRACK | VK_MEDIA_STOP | VK_BROWSER_BACK | VK_BROWSER_FORWARD | VK_BROWSER_REFRESH
    )
}

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
        if (sent as usize) < inputs.len() {
            crate::diagnostics::log(&format!(
                "Windows took {sent} of {} key presses. The app in front may run as administrator.",
                inputs.len()
            ));
        }
    }
}
