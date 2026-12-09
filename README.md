<div align="center">

# Revolve

A radial menu for Windows that uses about 1 MB of memory.

Hold a mouse button, flick toward an action and let go.

[Features](#features) · [Getting started](#getting-started) · [Configuration](#configuration) · [Roadmap](#roadmap) · [FAQ](#faq)

</div>

## Why I built this

I liked Logitech's Action Ring the moment I tried it. A ring of shortcuts appears under your cursor, you flick toward one and it runs. But it comes with Logi Options+, which runs several background processes, and it only works with Logitech hardware.

I looked at the open-source options next. Kando is the best pie menu I found and I borrowed a few ideas from it, but it's an Electron app and uses 150 MB or more. Fly-Pie is GNOME only, and the Surface Dial menu needs a Surface Dial.

So I set myself a limit before writing any code: the ring process gets 10 MB of memory at most, whether it's idle or open. It currently uses about 1 MB. It's written in Rust against the plain Win32 API and draws everything on the CPU, so the graphics driver never gets loaded into the process.

I also wanted it to look like something Microsoft shipped with Windows 11. It uses the WinUI 3 colours, the Segoe Fluent icons and your accent colour, and it follows dark and light mode.

## Features

### The ring

- Hold your trigger, flick toward a slice and release to run it. Releasing in the middle cancels. After a few days your hand knows where everything is and you stop looking at the ring.
- Only the direction of the flick matters once you leave the centre, so you can overshoot as far as you like. That's the trick that makes marking menus fast. For very quick flicks Revolve uses the farthest point the cursor reached, so a fast flick still counts.
- A short press without moving can do one of two things. It can pass the normal click through, so X2 still works as Forward in your browser. Or it can keep the ring open so you can click a slice at your own pace (Esc or a right click closes it).
- A ring holds up to 12 slices, each with a label and an icon. The label of the slice you're pointing at shows in the centre.
- A slice can open another ring. Click it and the new ring appears in the same spot, with a Back button in the centre.
- You don't have to stop to open it, though. While you hold the trigger, drag onto that slice and then turn or pause: the next ring opens right where the cursor is and you just keep going. Office, then Excel, then Paste values becomes one zigzag. The ring you came from stays faded in the background so you can see the path you took.
- With a keyboard shortcut you can do the same without holding a key down the whole time. Tap the shortcut, keep holding Ctrl, Alt or Win, move the mouse, and let go of them to run the slice you're on.
- Rings can be tied to apps. Give a ring a list like `chrome.exe, msedge.exe` and it opens instead of your usual ring whenever one of those apps is in front. Add words like `YouTube` and it only takes over while the window title contains one of them, so YouTube and Gmail can have their own rings in the same browser.
- A slice can show up only when it's useful: Copy only while text is selected, Paste only while there's something on the clipboard. The other slices close the gap. When Revolve can't tell whether text is selected, the slice shows anyway.
- The keyboard works too. Once the ring stays open, the arrow keys or Tab move around it, Enter runs the slice, Backspace goes back to the previous ring and Esc closes it. The number keys run a slice straight away: 1 is the top one, then clockwise.
- If you open the ring in a corner, it shifts inward and the cursor jumps to its centre so you can still flick in every direction.
- The ring never takes focus, so a shortcut goes to the app you were working in.
- It fades in over about 100 ms, and skips that if you've turned off animation effects in Windows. It stays sharp on any display scaling, including mixed setups like a 100 % laptop next to a 150 % monitor.

### Actions

| Action | What it does | Example |
|---|---|---|
| Press a shortcut | Sends a key combination, or several in a row | `Ctrl+Shift+T`, `Win+Shift+S`, `Ctrl+K Ctrl+C` |
| Type text | Types a snippet into the focused app | your email signature |
| Open something | Opens an app, file, folder or website, with optional arguments | `notepad.exe`, `https://github.com`, `%USERPROFILE%\Downloads` |
| Run a command | Runs a command in the background, or in a console window if you want to watch it | `git pull` |
| Change the window | Minimizes, maximizes or closes the window in front, pins it on top, or moves it to the next monitor | `next-monitor` |
| Do several things | Runs steps one after another, with optional waits in between | open Slack, wait, press `Ctrl+K`, type "standup" |
| Open another ring | Swaps in another ring, so you can group things | a media ring |

Media keys work too, like `MediaPlayPause` and `VolumeUp`.

### Triggers

You can open a ring with Middle, X1 or X2, optionally combined with a modifier (`Ctrl+Middle`). Keyboard shortcuts work as well, including F13 to F24. Those keys are useful because you can assign them to a gesture button or macro key in your mouse or keyboard software and then use that as the trigger.

You can set up as many triggers as you want, and each one can open its own ring. I use X2 for an everyday ring and `Ctrl+Alt+Space` for a second one with apps and folders.

### Settings

The settings window lives in the tray menu and is modelled on the Windows 11 Settings app, Mica background included. You can:

- edit rings with a live preview, drawn by the same code that draws the real ring (click a slice in the preview to select it)
- add, remove and rename slices and rings, and drag slices around in the preview to reorder them
- start a new ring from a ready-made one: browser, media, window management, Office, VS Code or File Explorer
- search the Segoe Fluent icon set for an icon, or use a PNG, an ICO, the icon of any program or the icon of a shortcut
- tie a ring to specific apps, or pick them from the apps that are open right now
- export a ring to a file and import rings other people made (rings it opens come along, and you see which slices start programs before anything is added)
- record a trigger or shortcut by pressing it instead of typing it out
- turn on Start with Windows
- make the ring smaller or larger, or hide the label in its centre

Changes save as you make them. The settings window runs as a separate process and exits completely when you close it, so it never adds to the ring's memory.

### The rest

The tray icon has Settings, Pause, Report a problem and Quit. Pause helps with games that don't like global input hooks, and for apps you never want Revolve in, add them under General > Excluded apps.

Revolve keeps a short log next to its config file: when it started, which ring opened over which app, and anything that went wrong. Report a problem opens a new GitHub issue with your Revolve and Windows version and the end of that log filled in, with your user folder and name taken out. Nothing is sent until you press Submit on GitHub yourself.

The config is a plain TOML file and reloads as soon as you save it. If you break it, Revolve keeps the last working version and shows a notification with the error.

If you put a `config.toml` next to `revolve.exe`, Revolve uses that file instead of the one in AppData, which makes it easy to carry around on a USB stick.

## Getting started

> [!NOTE]
> Revolve is still early and there are no prebuilt releases yet. You'll need to build it yourself for now.

You need Windows 10 or 11 and [Rust](https://rustup.rs) (stable).

```powershell
git clone https://github.com/lucamathuse/revolve.git
cd revolve
cargo build --release
.\target\release\revolve.exe
```

A ring icon appears in the tray. Hold X2 (the forward side button) or press `Ctrl+Alt+Space` to open the default ring. It has copy, paste, cut, undo, redo, play/pause, screenshot and lock.

The settings window needs the WebView2 runtime. Windows 11 has it, and so does any Windows 10 machine that's been updated in the last few years.

## Configuration

Everything can be done in the settings window. If you'd rather edit by hand, the config is at `%APPDATA%\Revolve\config.toml` and gets created on first start.

```toml
# Hold X2 for the default ring. A quick tap still clicks "Forward".
[[trigger]]
mouse = "X2"
ring = "default"
tap = "passthrough"

# Ctrl+Alt+Space opens a second ring.
[[trigger]]
keys = "Ctrl+Alt+Space"
ring = "work"

# The first slice sits at the top, the rest follow clockwise.
[ring.default]
slice = [
    { label = "Copy",       icon = "E8C8", keys = "Ctrl+C", when = "selection" },
    { label = "Paste",      icon = "E77F", keys = "Ctrl+V", when = "clipboard" },
    { label = "Screenshot", icon = "E722", keys = "Win+Shift+S" },
    { label = "Undo",       icon = "E7A7", keys = "Ctrl+Z" },
]

[ring.work]
slice = [
    { label = "Terminal",  icon = "E756", launch = "wt.exe" },
    { label = "Downloads", icon = "E896", launch = "%USERPROFILE%\\Downloads" },
    { label = "Signature", icon = "E8BD", text = "Best regards,\nAlex" },
    { label = "Media",     icon = "E768", ring = "media" },
]

[ring.media]
slice = [
    { label = "Play / Pause", icon = "E768", keys = "MediaPlayPause" },
    { label = "Next",         icon = "E893", keys = "MediaNextTrack" },
    { label = "Spotify",      icon = "%APPDATA%\\Spotify\\Spotify.exe", launch = "spotify:" },
]

# While Chrome or Edge is in front, X2 opens this ring instead of the default one.
[ring.browser]
apps = ["chrome.exe", "msedge.exe"]
replaces = "default"
slice = [
    { label = "Reopen tab",  icon = "E728", keys = "Ctrl+Shift+T" },
    { label = "Next screen", icon = "E7F4", window = "next-monitor" },
]
```

Icons are either character codes from [Segoe Fluent Icons](https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font) or a path to a PNG, ICO, EXE or DLL. For a DLL with many icons, add the number after a comma, like `shell32.dll,4`. You don't need to look any of this up if you use the icon picker in the settings window.

Window actions are `minimize`, `maximize`, `close`, `topmost` and `next-monitor`. A `run` command runs hidden unless you add `console = true`. Add `admin = true` to a `launch` or `run` slice to start it as administrator, and put `run_as_admin = true` at the top of the file to run Revolve itself as administrator. A ring can have `titles = ["YouTube"]` next to or instead of `apps`. A slice can do several things with `steps = [{ launch = "slack.exe" }, { wait = 1500 }, { keys = "Ctrl+K" }, { text = "standup" }]`, where `wait` is in milliseconds. `ring_size = "small"` or `"large"` changes the size of the ring and `labels = false` hides the label in its centre. `gestures = false` turns off opening rings mid-drag, and `gesture_pause = "short"` or `"long"` changes how long a pause takes. `when = "selection"` shows a slice only while text is selected, and `when = "clipboard"` only while there's something to paste.

## How it stays small

The ring is about 330×330 pixels, and [tiny-skia](https://github.com/linebender/tiny-skia) draws that on the CPU in well under a millisecond. Using Direct3D or Direct2D would load the graphics driver's DLLs into the process, and those alone can add 10 to 30 MB.

The pixel buffer only exists while the ring is on screen and is freed when it closes. Fonts are memory-mapped straight from the Windows font files, so they don't count as private memory either.

There's no async runtime, garbage collector or UI framework in the ring process, just a Win32 message loop and a few timers. The low-level input hooks check whether a key or button is one of your triggers and pass everything else back to Windows within microseconds.

## Roadmap

There are no dates, but this is roughly the order I'm working in.

Working today:

- [x] Hold, flick and release, plus tap mode
- [x] Shortcut, text, launch, command and window actions
- [x] Sub-rings with Back in the centre
- [x] Per-app rings
- [x] Icons from PNG, ICO, EXE and DLL files and from shortcuts
- [x] Several triggers, each with its own ring
- [x] Accent colour, dark and light mode, open animation
- [x] Screen edge handling and per-monitor DPI
- [x] Settings window with live preview, icon picker and trigger recording
- [x] Config that reloads on save, portable mode, start with Windows
- [x] Excluded apps, where Revolve's buttons and keys work as usual
- [x] Picking apps for a ring or the excluded list from the ones that are running
- [x] A memory check in CI that fails the build if the ring goes over 10 MB
- [x] A portable zip built for every release
- [x] Run as administrator, for Revolve itself and for single launch or command slices
- [x] Slices that only show up when text is selected or something is on the clipboard
- [x] Importing and exporting rings so people can share them
- [x] Keyboard control of an open ring
- [x] Ready-made rings to start from
- [x] Ring size and label options
- [x] A log file and a Report a problem button
- [x] Slices that do several things in a row
- [x] Rings for window titles, not just apps
- [x] Reordering slices by dragging them in the preview
- [x] Going through several rings in one stroke, and a turbo mode for shortcuts

For the first public release:

- [ ] A signed installer
- [ ] Automatic updates
- [ ] `winget install Revolve`

Some time after that:

- [ ] Opening the ring with a pen button or a touchpad gesture

If something you'd want isn't on the list, [open an issue](../../issues).

## FAQ

**Does it work on admin windows like Task Manager?**
Yes, if you turn on General > Run as administrator. Windows doesn't let a normal app send input to one running as administrator, so Revolve has to run that way too. It asks for permission once, and from then on starts with Windows through a scheduled task without asking again. Programs you open from the ring still start with normal rights unless you turn on Run as administrator for that slice.

**I use Logitech Options+. Will the gesture button conflict with Revolve?**
It can. Map the gesture button to a spare key like F13 in Options+ and use F13 as your Revolve trigger.

**A game doesn't like it.**
Add it under General > Excluded apps in the settings, and Revolve leaves its buttons and keys alone while it's in front. Some anti-cheat software blocks global input hooks altogether; in that case, pause Revolve from the tray while you play.

**Will there be a macOS or Linux version?**
No. Revolve talks to Win32 directly, which is a big part of why it's so small. On Linux or macOS I'd recommend [Kando](https://github.com/kando-menu/kando).

**Does it collect any data?**
No. Revolve has no telemetry and no accounts, and it never connects to the internet. The log stays on your computer, and it only ends up in a bug report if you press Report a problem and then submit the issue yourself.

## Contributing

Bug reports, ideas and pull requests are welcome. If you're planning something bigger, please open an issue first so we can talk about it before you spend the time.

Changes to the ring process have to fit in the 10 MB budget. If a feature needs a heavy dependency, it probably belongs in the settings process instead.

```powershell
cargo test
cargo clippy
```

## Thanks

[Kando](https://github.com/kando-menu/kando) by Simon Schneegans showed me how a pie menu should feel, and Revolve copies its screen-edge behaviour. The idea itself comes from Logitech's Action Ring. Most of the drawing and Windows work is done by [tiny-skia](https://github.com/linebender/tiny-skia), [ab_glyph](https://github.com/alexheretic/ab-glyph) and [windows-rs](https://github.com/microsoft/windows-rs).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.
