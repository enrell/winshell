# winshell

**A colorful desktop shell for Windows 11, written in Rust.** A bar, a launcher, three ways to arrange windows, 16 themes, a file manager, settings, clipboard history, voice typing, a task manager and more, all sharing one look.

*[Leia em português](README.pt-BR.md)*

![The bar and the launcher](docs/images/launcher.png)

- **Flat, high contrast, with motion.** Solid colors, vector shapes, springs. Glass is optional.
- **Your way of using windows.** Scrolling like niri, tiling like Hyprland, a Dock and menu bar like macOS, or floating like Windows. Switch any time, without closing anything.
- **Colors from your wallpaper,** or 16 themes. Catppuccin, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine and more. One click changes every program at once.
- **Light.** Native code, one outside dependency (Microsoft's own [`windows`](https://crates.io/crates/windows) crate), no web view. Idle, the bar uses 0% CPU.
- **Private.** No telemetry, no account. It asks GitHub once a day if there is a new version, and only installs it if you say yes. You can turn that off. What you dictate is recognized on your PC.
- **Reversible.** Windows stays underneath. Uninstalling puts back every setting it changed.
- **In your language.** Follows Windows. English and Brazilian Portuguese today; [adding another is one text file](docs/translating.md).

## Install

1. Download `winshell-setup-x.y.z.exe` from [Releases](https://github.com/enrell/winshell/releases/latest).
2. Open it, choose what winshell should take care of, and click **Install**.

You need 64-bit Windows 11. The installer isn't code-signed yet, so SmartScreen may say *Windows protected your PC*: choose **More info**, **Run anyway**. Every release comes with a SHA-256 file and is built in public by GitHub Actions.

![The installer](docs/images/setup.png)

To change your choices or remove it, go to Windows Settings, **Apps**, **Installed apps**, **winshell**. Command-line options and the full list of what gets changed are in [docs/install.md](docs/install.md).

## First steps

| Keys | What they do |
|---|---|
| `Win` | Launcher: apps, windows, settings and math, with what you use most first |
| `Win` `E` | Files |
| `Win` `I` | Settings |
| `Win` `V` | What you copied |
| Hold `Ctrl` `Space`, or tap the right `Alt` | Type with your voice, once turned on in Settings |
| `Print Screen`, or `Win` `Shift` `S` | Capture part of the screen; with `Win` `Print Screen`, all of it |
| `Win` `Shift` `R` | Record the screen; again to stop |
| `Win` `A` / `Win` `N` | Quick settings / notifications |
| `Win` `Tab` | See every open window at once |
| `Win` `W` | Close the window in use |
| `Win` `O` | Let the windows float, or go back |

Every shortcut can be changed in Settings, **Shortcuts**.

## Ways to use windows

Choose in Settings, **Window layout**, or right-click the bar. The change is immediate, and floating puts each window back where it was.

![The four layouts](docs/images/layouts.png)

- **Scrolling** (the default). Windows sit in columns on a strip that scrolls sideways, as in [niri](https://github.com/YaLTeR/niri). Opening one never shrinks the others.
- **Tiling.** The whole screen is split between the open windows, as in [Hyprland](https://hypr.land). A new window takes half the space of the one in use. Drag a window onto another to swap them, or drag an edge to resize.
- **macOS.** Floating windows, a menu bar on top and a Dock with magnification, running dots and the Recycle Bin. `Win` `Tab` spreads every window over the screen.
- **Floating.** Loose windows, one over another.

In scrolling and tiling, the window under the mouse is the one in use; you can turn that off. Windows snapping is off while winshell is running. In macOS and floating, winshell has its own: `Win` arrows, `Win` `Alt` arrows for halves, or drag a window to an edge.

In every layout, hold `Win` and drag with the left button to move a window from anywhere inside it.

![Four windows in the tiling layout](docs/images/tiling.png)

![macOS layout with every window in view](docs/images/macos.png)

Shortcuts for scrolling and tiling:

| Keys | What they do |
|---|---|
| `Win` arrows | Move between windows; up and down also go between workspaces |
| `Win` `Shift` arrows, `Win` `Alt` arrows | Move the window |
| `Win` `Ctrl` arrows | Resize it, down to the smallest size the program accepts |
| `Win` `Ctrl` `R` | Cycle through preset widths |
| `Win` `Page Up` / `Page Down`, or `1` to `9` | Go to another workspace; with `Shift`, take the window along |
| `Win` `F` | Fill the screen |
| `Win` `C` | Scrolling: center. Tiling: make the split even |
| `Win` `J` | Scrolling: stack on the left column, or leave it. Tiling: turn the split |
| `Win` `S` | Let one window float, or put it back |

## Themes

winshell, Catppuccin Mocha and Macchiato, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine, Everforest, Kanagawa, Synthwave '84, One Dark, Ayu Dark, Solarized Dark, Monokai and Matte Black. In Settings, **Appearance**.

![Tokyo Night, Gruvbox, Nord and Dracula](docs/images/themes.png)

## Speed

On the author's PC, compared with 0.1.0. The [full table and how to run the suite](docs/benchmarks/README.md).

| | 0.1.0 | 0.2.0 |
|---|---:|---:|
| Files: search 60,000 files in 2,000 folders | 275.7 ms | 81.7 ms |
| Files: read a folder with 20,000 files | 21.3 ms | 11.5 ms |
| Files: filter 20,000 items while typing | 4.7 ms | 895 µs |
| Clipboard: open a history of 5,000 copies | 16.9 ms | 5.2 ms |
| Settings: search | 2.0 ms | 512 µs |
| Open Files | 99.7 ms | 74.3 ms |
| Open Settings | 82.9 ms | 65.7 ms |
| Open Tasks | 73.3 ms | 57.6 ms |
| Open Images | 73.5 ms | 60.4 ms |

## What's inside

### Bar
Launcher, workspaces, current window, programs, clock, processor and memory (click for charts and the programs using the most), tray, clipboard, network and sound. You choose the modules, their side, order and height. [Plugins](docs/plugins.md) are a small `.ini` and any command that prints a line; Waybar's JSON output works.

### Files
Picks a view for what's in the folder: details, by date, photos, album or drives. Folder sizes, tabs, search, undo, `.zip`, Recycle Bin. `Space` previews an image.

![Files](docs/images/files.png)

### Settings
Theme, bar, window layout, sound, display, network, startup, system, default apps, shortcuts and voice typing. What Windows doesn't let other programs change opens the right Windows page.

![Settings](docs/images/settings.png)

### Tasks
Processor, memory, graphics, disk, network and temperatures. Who opened what, services, signatures and connections.

![Tasks](docs/images/tasks.png)

### Clipboard
Text, links, colors and images, encrypted on disk with a key only your account on this PC can open. What the source program marks as private is never saved, and you decide which programs may read what you copy. [How it works and its limits](docs/clipboard.md).

![Clipboard](docs/images/clipboard.png)

### Voice typing
Hold `Ctrl` `Space`, speak, release: the text goes where the cursor is, in any program, offline. Or tap the right `Alt` to start and again to finish, with nothing to hold. It follows your Windows language (37 models, more than 60 languages) and tells yours from English by itself. With Intel integrated graphics the processor stays almost free. Off until you turn it on. [How it works, numbers and limits](docs/voice.md).

### Player
Videos and music, with subtitles, audio tracks, speed, a queue made from the folder and a picture of each moment on the timeline. It continues where you stopped, and music takes on the color of its cover.

![Player](docs/images/player.png)

### Screen capture
The screen freezes, you pick an area, a window or everything, then crop, draw, write, number, highlight, hide or blur. It's already copied; saving is one more click.

![Screen capture](docs/images/capture.png)

Switch to **Video** at the top, or press `Win` `Shift` `R`, to record instead: a piece of the screen, a window or the whole monitor, with the PC's sound and your microphone if you like. A small bar pauses and stops it. The video is saved in **Videos\Screen Recordings** and already copied, ready to paste into WhatsApp or Telegram, and in a format Instagram and X accept: MP4 with H.264 and AAC, 30 frames a second, up to 1920 pixels on the long side.

![Screen recording](docs/images/record.png)

### And the rest
**Images** views and edits photos, **Notes** is a text editor that keeps a file's encoding and line endings, and **Startup** lists everything that starts with the PC, without changing anything.

![Images](docs/images/images.png)

## Good to know

- This is an early release. It runs every day on its author's PC, on one monitor. Only the main monitor gets the bar, the Dock and arranged windows. On the others windows stay loose: drag one there, or keep moving it sideways with Win + Shift + arrow.
- Explorer still runs, hidden, taking care of the desktop, notifications and startup programs. If winshell ever crashes, the Windows bar comes back by itself.
- The macOS layout can't move other programs' menus to the top bar, change their buttons, or group windows like Stage Manager.
- The *Open file* dialog in other programs belongs to Windows and can't be replaced.
- The player uses the decoders Windows has. A format Windows doesn't know won't play, and picture-based subtitles (Blu-ray, DVD) don't show. Text subtitles lose their special styling.
- Recording covers one monitor at a time. The N editions of Windows need Microsoft's Media Feature Pack for it. If the privacy settings don't let programs remove it, and on Windows Server, Windows draws a yellow frame around the monitor being recorded; it isn't part of the video.
- winshell itself never runs as administrator. Two tiny helpers do, only when needed: one moves administrator windows, the other reads temperatures. [Why, and what they can't do](docs/architecture.md#administrator).
- Processor temperature needs an Intel CPU and the [PawnIO](https://pawnio.eu) driver, which you install separately, or MSI Afterburner open.

## Build

With [Rust](https://rustup.rs) (stable, MSVC):

```powershell
cargo build --release --locked
cargo run --release --locked --example empacotar   # dist\winshell-setup-x.y.z.exe
cargo test --locked
```

Tests never touch your registry, clipboard, mouse or keyboard. See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/architecture.md](docs/architecture.md).

## License

[MIT](LICENSE). `IntelMSR.bin` is a PawnIO module by namazso, unmodified, under the LGPL 2.1 or later: [source and license](recursos/pawnio/README.md).
