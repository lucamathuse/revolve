use crate::actions::{Action, WindowAction};
use crate::keys::{self, MouseButton};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DEFAULT_CONFIG: &str = r#"# Revolve configuration
# Save this file and Revolve picks up your changes straight away.

# How big the ring is: "small", "normal" or "large". labels = false hides the name in the centre.
# ring_size = "normal"
# labels = true

# Hold the trigger and drag to a slice that opens another ring, then turn or pause to open it right there
# and keep going in one stroke. gesture_pause is how long a pause takes: "short", "normal" or "long".
# gestures = false turns this off.
# gesture_pause = "normal"

# Apps where Revolve stays out of the way, so its buttons and keys work as usual there:
# excluded_apps = ["game.exe", "mstsc.exe"]

# What opens a ring.
#   mouse = "X2"              a mouse button: Middle, X1 or X2, optionally with modifiers ("Ctrl+Middle")
#   keys  = "Ctrl+Alt+Space"  a keyboard shortcut
#   ring  = "default"         which ring to open
#   tap   = "passthrough"     what a quick press without moving does (mouse only):
#                             "passthrough" sends the normal click, so X2 still works as "forward",
#                             "sticky" keeps the ring open so you can click a slice.
# Keyboard shortcuts always open a sticky ring when tapped.

[[trigger]]
mouse = "X2"
ring = "default"
tap = "passthrough"

[[trigger]]
keys = "Ctrl+Alt+Space"
ring = "default"

# A ring has up to 12 slices. The first one sits at the top, the rest follow clockwise.
# Every slice has a label, an icon and one action:
#   icon   = "E8C8"           a Segoe Fluent Icons code, see
#                             https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font
#   keys   = "Ctrl+Shift+T"   presses a shortcut (separate several with spaces: "Ctrl+K Ctrl+C")
#   text   = "Kind regards"   types the text
#   launch = "notepad.exe"    opens an app, file, folder or URL; add args = "..." if needed
#   run    = "git pull"       runs a command hidden; add console = true to see its window
#   admin  = true             with launch or run: start it as administrator
#   window = "minimize"       minimize, maximize, close, topmost or next-monitor for the app in front
#   ring   = "media"          opens another ring; click its centre to go back
#   steps  = [{ launch = "notepad.exe" }, { wait = 500 }, { text = "Hello" }]
#                             does several things in a row; wait is in milliseconds
#   when   = "selection"      only shows the slice while text is selected
#   when   = "clipboard"      only shows the slice while there is something to paste
# If Revolve can't tell, the slice shows. If no slice would be left, they all show.
# An icon can also be a file: "C:\\icons\\mail.png", an .ico, or an .exe/.dll ("shell32.dll,4" picks its 5th icon).
#
# A ring with apps = ["chrome.exe", "msedge.exe"] opens instead of the ring named in replaces = "default"
# whenever one of those apps is in front. Add titles = ["YouTube"] to also require one of those words
# in the window title, or use titles on its own for any app.

[ring.default]
slice = [
    { label = "Copy",         icon = "E8C8", keys = "Ctrl+C" },
    { label = "Paste",        icon = "E77F", keys = "Ctrl+V" },
    { label = "Cut",          icon = "E8C6", keys = "Ctrl+X" },
    { label = "Redo",         icon = "E7A6", keys = "Ctrl+Y" },
    { label = "Play / Pause", icon = "E768", keys = "MediaPlayPause" },
    { label = "Lock",         icon = "E72E", launch = "rundll32.exe", args = "user32.dll,LockWorkStation" },
    { label = "Screenshot",   icon = "E722", keys = "Win+Shift+S" },
    { label = "Undo",         icon = "E7A7", keys = "Ctrl+Z" },
]
"#;

const MAX_SLICES: usize = 12;
pub const FALLBACK_ICON: char = '\u{E734}';

pub struct Config {
    pub triggers: Vec<Trigger>,
    pub rings: Vec<Ring>,
    pub excluded_apps: Vec<String>,
    pub run_as_admin: bool,
    pub ring_scale: f32,
    pub labels: bool,
    pub gesture_pause: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trigger {
    pub input: TriggerInput,
    pub modifiers: u8,
    pub ring: usize,
    pub tap: TapMode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TriggerInput {
    Mouse(MouseButton),
    Key(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TapMode {
    Passthrough,
    Sticky,
}

pub struct Ring {
    pub name: String,
    pub slices: Vec<Slice>,
    pub apps: Vec<String>,
    pub titles: Vec<String>,
    pub replaces: Option<usize>,
}

pub struct Slice {
    pub icon: Icon,
    pub label: String,
    pub action: Action,
    pub when: Option<Condition>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Condition {
    Selection,
    Clipboard,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Icon {
    Glyph(char),
    File(String),
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    #[serde(default, skip_serializing_if = "is_false")]
    pub run_as_admin: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gestures: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gesture_pause: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_apps: Vec<String>,
    #[serde(default)]
    pub trigger: Vec<FileTrigger>,
    #[serde(default)]
    pub ring: BTreeMap<String, FileRing>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileTrigger {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mouse: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileRing {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    #[serde(default)]
    pub slice: Vec<FileSlice>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileSlice {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<FileStep>>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct FileStep {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<u32>,
}

#[derive(Deserialize, Serialize, Default)]
pub struct RingFile {
    #[serde(default)]
    pub ring: BTreeMap<String, FileRing>,
}

const RING_FILE_HEADER: &str = "# A Revolve ring. To use it, open Revolve Settings, go to Rings and choose Import.

";

pub fn write_ring_file(file: &RingFile) -> Result<String, String> {
    Ok(format!("{RING_FILE_HEADER}{}", toml::to_string(file).map_err(|e| e.to_string())?))
}

pub fn read_ring_file(text: &str) -> Result<RingFile, String> {
    let file: FileConfig = read_file(text)?;
    if file.ring.is_empty() {
        return Err("there is no ring in this file".into());
    }
    let first = file.ring.keys().next().cloned().unwrap_or_default();
    let check = FileConfig {
        trigger: vec![FileTrigger { keys: Some("Ctrl+Alt+F24".into()), ring: Some(first), ..Default::default() }],
        ring: file.ring.iter().map(|(name, ring)| (name.clone(), FileRing { apps: Vec::new(), titles: Vec::new(), replaces: None, ..ring.clone() })).collect(),
        ..Default::default()
    };
    let text = toml::to_string(&check).map_err(|e| e.to_string())?;
    parse(&text)?;
    Ok(RingFile { ring: file.ring })
}

fn is_false(value: &bool) -> bool {
    !value
}

const WRITTEN_HEADER: &str = "# Revolve configuration, written by Revolve Settings.
# You can still edit it by hand; Revolve picks up changes when you save.

";

pub fn read_file(text: &str) -> Result<FileConfig, String> {
    toml::from_str(text).map_err(|e| e.message().to_string())
}

pub fn write_file(file: &FileConfig) -> Result<String, String> {
    let text = format!("{WRITTEN_HEADER}{}", toml::to_string(file).map_err(|e| e.to_string())?);
    parse(&text)?;
    Ok(text)
}

pub fn path() -> PathBuf {
    if let Some(portable) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("config.toml"))) {
        if portable.exists() {
            return portable;
        }
    }
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    appdata.join("Revolve").join("config.toml")
}

pub fn ensure_exists(path: &Path) -> bool {
    if path.exists() {
        return false;
    }
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let old = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("ringmenu").join("config.toml"));
    if old.is_some_and(|old| std::fs::copy(old, path).is_ok()) {
        return false;
    }
    std::fs::write(path, DEFAULT_CONFIG).is_ok()
}

pub fn ring_scale(size: Option<&str>) -> Result<f32, String> {
    match size.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("normal") => Ok(1.0),
        Some("small") => Ok(0.8),
        Some("large") => Ok(1.25),
        Some(other) => Err(format!("ring_size = \"{other}\" should be \"small\", \"normal\" or \"large\"")),
    }
}

pub fn gesture_pause(gestures: Option<bool>, pause: Option<&str>) -> Result<Option<u32>, String> {
    let ms = match pause.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("normal") => 250,
        Some("short") => 150,
        Some("long") => 400,
        Some(other) => return Err(format!("gesture_pause = \"{other}\" should be \"short\", \"normal\" or \"long\"")),
    };
    Ok(if gestures == Some(false) { None } else { Some(ms) })
}

pub fn parse(text: &str) -> Result<Config, String> {
    let file = read_file(text)?;
    let ring_scale = ring_scale(file.ring_size.as_deref())?;
    let labels = file.labels.unwrap_or(true);
    let gesture_pause = gesture_pause(file.gestures, file.gesture_pause.as_deref())?;
    let names: Vec<String> = file.ring.keys().cloned().collect();
    let find = |name: &str| names.iter().position(|n| n == name);

    let mut rings = Vec::new();
    for (index, (name, ring)) in file.ring.into_iter().enumerate() {
        if ring.slice.is_empty() || ring.slice.len() > MAX_SLICES {
            return Err(format!("ring \"{name}\" needs between 1 and {MAX_SLICES} slices"));
        }
        let slices = ring
            .slice
            .into_iter()
            .map(|s| parse_slice(s, &find).map_err(|e| format!("ring \"{name}\": {e}")))
            .collect::<Result<Vec<_>, _>>()?;
        let apps = app_names(&ring.apps);
        let titles: Vec<String> = ring.titles.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
        let replaces = match (apps.is_empty() && titles.is_empty(), ring.replaces.as_deref()) {
            (true, _) => None,
            (false, target) => {
                let target = target.unwrap_or("default");
                let found = find(target).filter(|&i| i != index);
                Some(found.ok_or_else(|| format!("ring \"{name}\" replaces \"{target}\", which isn't another ring"))?)
            }
        };
        rings.push(Ring { name, slices, apps, titles, replaces });
    }

    let mut triggers = Vec::new();
    for entry in file.trigger {
        let ring_name = entry.ring.as_deref().unwrap_or("default");
        let ring = rings
            .iter()
            .position(|r| r.name == ring_name)
            .ok_or_else(|| format!("a trigger points to ring \"{ring_name}\", which doesn't exist"))?;
        triggers.push(parse_trigger(&entry, ring)?);
    }
    if triggers.is_empty() {
        return Err("there is no [[trigger]], so no ring can be opened".into());
    }
    Ok(Config { triggers, rings, excluded_apps: app_names(&file.excluded_apps), run_as_admin: file.run_as_admin, ring_scale, labels, gesture_pause })
}

pub fn app_names(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| {
            let name = entry.trim().trim_matches('"').rsplit(['\\', '/']).next()?.to_lowercase();
            match name.as_str() {
                "" => None,
                _ if name.contains('.') => Some(name),
                _ => Some(format!("{name}.exe")),
            }
        })
        .collect()
}

fn parse_trigger(entry: &FileTrigger, ring: usize) -> Result<Trigger, String> {
    let tap = match entry.tap.as_deref().map(str::to_ascii_lowercase).as_deref() {
        None | Some("passthrough") => TapMode::Passthrough,
        Some("sticky") => TapMode::Sticky,
        Some(other) => return Err(format!("tap = \"{other}\" should be \"passthrough\" or \"sticky\"")),
    };
    match (&entry.mouse, &entry.keys) {
        (Some(mouse), None) => {
            let (modifiers, button) = keys::parse_mouse(mouse)?;
            Ok(Trigger { input: TriggerInput::Mouse(button), modifiers, ring, tap })
        }
        (None, Some(text)) => {
            let chord = keys::parse_chord(text)?;
            let vk = chord.vk.ok_or_else(|| format!("\"{text}\" needs a key besides the modifiers"))?;
            Ok(Trigger { input: TriggerInput::Key(vk), modifiers: chord.modifiers, ring, tap: TapMode::Sticky })
        }
        _ => Err("each [[trigger]] needs either mouse = \"...\" or keys = \"...\"".into()),
    }
}

const MAX_WAIT_MS: u32 = 60_000;

fn filled(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

fn step_actions(step: FileStep) -> Vec<Result<Action, String>> {
    let admin = step.admin.unwrap_or(false);
    [
        filled(step.keys).map(|k| keys::parse_sequence(&k).map(Action::Keys)),
        filled(step.text).map(|text| Ok(Action::Text(text))),
        filled(step.launch).map(|target| Ok(Action::Launch { target, args: step.args.unwrap_or_default(), admin })),
        filled(step.run).map(|command| Ok(Action::Run { command, console: step.console.unwrap_or(false), admin })),
        filled(step.window).map(|w| WindowAction::parse(&w).map(Action::Window)),
        step.wait.map(|ms| match ms {
            0..=MAX_WAIT_MS => Ok(Action::Wait(ms)),
            _ => Err(format!("wait = {ms} is longer than a minute")),
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn parse_steps(steps: Vec<FileStep>) -> Result<Action, String> {
    let mut parsed = Vec::with_capacity(steps.len());
    for (number, step) in (1..).zip(steps) {
        let mut actions = step_actions(step);
        match actions.len() {
            0 => return Err(format!("step {number} does nothing")),
            1 => parsed.push(actions.remove(0).map_err(|e| format!("step {number}: {e}"))?),
            _ => return Err(format!("step {number} can only have one of keys, text, launch, run, window or wait")),
        }
    }
    Ok(Action::Steps(parsed))
}

fn parse_slice(entry: FileSlice, find: &impl Fn(&str) -> Option<usize>) -> Result<Slice, String> {
    let FileSlice { label, icon, keys, text, launch, args, run, console, admin, window, ring, when, steps } = entry;
    let mut actions = step_actions(FileStep { keys, text, launch, args, run, console, admin, window, wait: None });
    if let Some(r) = filled(ring) {
        actions.push(find(&r).map(Action::Ring).ok_or(format!("ring \"{r}\" doesn't exist")));
    }
    if let Some(steps) = steps.filter(|s| !s.is_empty()) {
        actions.push(parse_steps(steps));
    }
    let action = match actions.len() {
        0 => Action::Nothing,
        1 => actions.remove(0).map_err(|e| format!("\"{label}\": {e}"))?,
        _ => return Err(format!("\"{label}\" can only have one of keys, text, launch, run, window, ring or steps")),
    };
    let icon = match icon {
        None => Icon::Glyph(FALLBACK_ICON),
        Some(icon) => parse_icon(&icon).ok_or_else(|| format!("\"{label}\": icon \"{icon}\" isn't a valid code or file"))?,
    };
    let when = match when.as_deref().map(|w| w.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("always") => None,
        Some("selection") => Some(Condition::Selection),
        Some("clipboard") => Some(Condition::Clipboard),
        Some(other) => return Err(format!("\"{label}\": when = \"{other}\" should be \"selection\" or \"clipboard\"")),
    };
    Ok(Slice { icon, label, action, when })
}

pub fn parse_icon(icon: &str) -> Option<Icon> {
    let icon = icon.trim();
    let mut chars = icon.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Icon::Glyph(c));
    }
    if icon.contains(['\\', '/', '.']) {
        return Some(Icon::File(icon.to_string()));
    }
    let hex = icon.trim_start_matches("U+").trim_start_matches("u+").trim_start_matches("0x");
    char::from_u32(u32::from_str_radix(hex, 16).ok()?).map(Icon::Glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses() {
        let config = parse(DEFAULT_CONFIG).unwrap();
        assert_eq!(config.triggers.len(), 2);
        assert_eq!(config.rings[0].slices.len(), 8);
        assert_eq!(config.triggers[0].input, TriggerInput::Mouse(MouseButton::X2));
        assert_eq!(config.triggers[1].modifiers, keys::CTRL | keys::ALT);
    }

    #[test]
    fn written_config_round_trips() {
        let file = read_file(DEFAULT_CONFIG).unwrap();
        let text = write_file(&file).unwrap();
        let again = parse(&text).unwrap();
        assert_eq!(again.rings[0].slices.len(), 8);
        assert_eq!(again.triggers.len(), 2);
    }

    #[test]
    fn bad_key_names_the_slice() {
        let error = parse("[[trigger]]\nkeys = \"F13\"\n[ring.default]\nslice = [{ label = \"X\", keys = \"Ctlr+C\" }]")
            .err()
            .unwrap();
        assert!(error.contains("\"X\"") && error.contains("Ctlr"), "{error}");
    }

    const M2: &str = r#"
[[trigger]]
mouse = "X2"
[ring.default]
slice = [
    { label = "Media", icon = "E768", ring = "media" },
    { label = "Min", window = "minimise" },
    { label = "Pull", run = "git pull", console = true },
    { label = "Mail", icon = "C:\\icons\\mail.png" },
]
[ring.media]
slice = [{ label = "Play", keys = "MediaPlayPause" }]
[ring.browser]
apps = ["Chrome.exe"]
slice = [{ label = "Tab", keys = "Ctrl+T" }]
"#;

    #[test]
    fn m2_slices_parse() {
        let config = parse(M2).unwrap();
        let default = config.rings.iter().find(|r| r.name == "default").unwrap();
        let media = config.rings.iter().position(|r| r.name == "media").unwrap();
        assert!(matches!(default.slices[0].action, Action::Ring(i) if i == media));
        assert!(matches!(default.slices[1].action, Action::Window(WindowAction::Minimize)));
        assert!(matches!(default.slices[2].action, Action::Run { console: true, .. }));
        assert_eq!(default.slices[3].icon, Icon::File("C:\\icons\\mail.png".into()));
        assert_eq!(default.slices[0].icon, Icon::Glyph('\u{E768}'));
    }

    #[test]
    fn app_ring_replaces_default() {
        let config = parse(M2).unwrap();
        let browser = config.rings.iter().find(|r| r.name == "browser").unwrap();
        let default = config.rings.iter().position(|r| r.name == "default").unwrap();
        assert_eq!(browser.apps, ["chrome.exe"]);
        assert_eq!(browser.replaces, Some(default));
        assert!(config.rings.iter().find(|r| r.name == "media").unwrap().replaces.is_none());
    }

    #[test]
    fn bad_references_are_reported() {
        let missing = M2.replace("ring = \"media\"", "ring = \"nope\"");
        assert!(parse(&missing).err().unwrap().contains("\"nope\""));
        let two = M2.replace("window = \"minimise\"", "window = \"minimise\", keys = \"A\"");
        assert!(parse(&two).err().unwrap().contains("only have one"));
        let own = M2.replace("apps = [\"Chrome.exe\"]", "apps = [\"a.exe\"]\nreplaces = \"browser\"");
        assert!(parse(&own).is_err());
    }

    #[test]
    fn excluded_apps_are_normalised() {
        let text = format!("excluded_apps = [\"Game\", 'C:\\Games\\Foo.EXE', \" \"]
{M2}");
        let config = parse(&text).unwrap();
        assert_eq!(config.excluded_apps, ["game.exe", "foo.exe"]);
        let written = write_file(&read_file(&text).unwrap()).unwrap();
        assert_eq!(parse(&written).unwrap().excluded_apps, ["game.exe", "foo.exe"]);
    }

    #[test]
    fn admin_options_parse_and_round_trip() {
        let text = format!("run_as_admin = true\n{}", M2.replace("run = \"git pull\", console = true", "run = \"git pull\", console = true, admin = true"));
        let config = parse(&text).unwrap();
        assert!(config.run_as_admin);
        let admin_slices = config.rings.iter().flat_map(|r| &r.slices).filter(|s| matches!(s.action, Action::Run { admin: true, .. })).count();
        assert_eq!(admin_slices, 1);
        let again = parse(&write_file(&read_file(&text).unwrap()).unwrap()).unwrap();
        assert!(again.run_as_admin);
        assert!(!parse(M2).unwrap().run_as_admin);
    }

    #[test]
    fn conditions_parse_and_round_trip() {
        let text = M2.replace("keys = \"MediaPlayPause\"", "keys = \"MediaPlayPause\", when = \"selection\"")
            .replace("keys = \"Ctrl+T\"", "keys = \"Ctrl+T\", when = \"Clipboard\"");
        let config = parse(&text).unwrap();
        let when = |ring: &str| config.rings.iter().find(|r| r.name == ring).unwrap().slices[0].when;
        assert_eq!(when("media"), Some(Condition::Selection));
        assert_eq!(when("browser"), Some(Condition::Clipboard));
        assert_eq!(when("default"), None);
        assert!(parse(&write_file(&read_file(&text).unwrap()).unwrap()).is_ok());
        assert!(parse(&M2.replace("window = \"minimise\"", "window = \"minimise\", when = \"sometimes\"")).err().unwrap().contains("sometimes"));
    }

    #[test]
    fn ring_files_round_trip_and_are_checked() {
        let file = read_file(M2).unwrap();
        let ring = RingFile { ring: file.ring.into_iter().filter(|(name, _)| name != "browser").collect() };
        let text = write_ring_file(&ring).unwrap();
        assert!(!text.contains("trigger"));
        assert_eq!(read_ring_file(&text).unwrap().ring.len(), 2);
        let without_media = RingFile { ring: ring.ring.into_iter().filter(|(name, _)| name == "default").collect() };
        assert!(read_ring_file(&write_ring_file(&without_media).unwrap()).err().unwrap().contains("media"));
        assert!(read_ring_file("").is_err());
        let browser = M2.replace("[ring.default]", "[ring.unused]").replace("[ring.media]", "[ring.media2]").replace("ring = \"media\"", "ring = \"media2\"");
        assert!(read_ring_file(&browser).is_ok());
    }

    #[test]
    fn appearance_options_parse_and_round_trip() {
        let config = parse(M2).unwrap();
        assert_eq!((config.ring_scale, config.labels), (1.0, true));
        let text = format!("ring_size = \"Large\"
labels = false
{M2}");
        let again = parse(&write_file(&read_file(&text).unwrap()).unwrap()).unwrap();
        assert_eq!((again.ring_scale, again.labels), (1.25, false));
        assert!(parse(&format!("ring_size = \"huge\"
{M2}")).err().unwrap().contains("huge"));
    }

    #[test]
    fn gesture_options_parse_and_round_trip() {
        assert_eq!(parse(M2).unwrap().gesture_pause, Some(250));
        let text = format!("gesture_pause = \"Long\"
{M2}");
        assert_eq!(parse(&write_file(&read_file(&text).unwrap()).unwrap()).unwrap().gesture_pause, Some(400));
        let off = format!("gestures = false
gesture_pause = \"short\"
{M2}");
        assert_eq!(parse(&write_file(&read_file(&off).unwrap()).unwrap()).unwrap().gesture_pause, None);
        assert!(parse(&format!("gesture_pause = \"slow\"
{M2}")).err().unwrap().contains("slow"));
    }

    #[test]
    fn steps_parse_round_trip_and_are_checked() {
        let text = M2.replace(
            "{ label = \"Pull\", run = \"git pull\", console = true },",
            "{ label = \"Pull\", steps = [{ launch = \"wt.exe\" }, { wait = 800 }, { text = \"git pull\" }, { keys = \"Enter\" }] },",
        );
        let config = parse(&text).unwrap();
        let default = config.rings.iter().find(|r| r.name == "default").unwrap();
        let Action::Steps(steps) = &default.slices[2].action else { panic!("not steps") };
        assert_eq!(steps.len(), 4);
        assert!(matches!(steps[1], Action::Wait(800)));
        assert!(parse(&write_file(&read_file(&text).unwrap()).unwrap()).is_ok());
        let error = |from: &str, to: &str| parse(&text.replace(from, to)).err().unwrap();
        assert!(error("{ wait = 800 }", "{ wait = 800, text = \"x\" }").contains("step 2"));
        assert!(error("{ wait = 800 }", "{ wait = 90000 }").contains("minute"));
        assert!(error("{ wait = 800 }", "{}").contains("does nothing"));
        assert!(error("{ keys = \"Enter\" }", "{ keys = \"Entr\" }").contains("step 4"));
        assert!(error("steps = [", "keys = \"A\", steps = [").contains("only have one"));
    }

    #[test]
    fn titles_make_a_ring_replace_another() {
        let text = M2.replace("apps = [\"Chrome.exe\"]", "titles = [\" YouTube \"]");
        let config = parse(&text).unwrap();
        let browser = config.rings.iter().find(|r| r.name == "browser").unwrap();
        assert_eq!(browser.titles, ["youtube"]);
        assert!(browser.apps.is_empty() && browser.replaces.is_some());
        let again = parse(&write_file(&read_file(&text).unwrap()).unwrap()).unwrap();
        assert_eq!(again.rings.iter().find(|r| r.name == "browser").unwrap().titles, ["youtube"]);
    }

    #[test]
    fn media_key_names_from_the_readme_parse() {
        for name in ["MediaNextTrack", "MediaNext", "MediaPrevTrack", "MediaPrev", "VolumeUp", "MediaStop"] {
            assert!(keys::parse_sequence(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn written_m2_config_round_trips() {
        let text = write_file(&read_file(M2).unwrap()).unwrap();
        let again = parse(&text).unwrap();
        assert_eq!(again.rings.len(), 3);
        assert_eq!(again.rings.iter().find(|r| r.name == "browser").unwrap().apps, ["chrome.exe"]);
    }
}
