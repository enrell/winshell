# winshell

**A colorful desktop shell for Windows 11, written in Rust.** A bar, a launcher, scrollable tiling, a file manager, settings, clipboard history, a task manager and more, all sharing one look.

*[Leia em português](README.pt-BR.md)*

![The bar and the launcher](docs/images/launcher.png)

- **Flat, high contrast, with motion.** Solid colors, vector shapes, springs. Glass is optional.
- **Scrollable tiling.** Windows sit in columns on a strip that scrolls sideways, as in [niri](https://github.com/YaLTeR/niri). Opening one never shrinks the others.
- **Light.** Native code, one dependency (Microsoft's own [`windows`](https://crates.io/crates/windows) crate), no web view. Idle, the bar uses 0% CPU.
- **Private.** No telemetry, no account, no automatic updates.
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
| `Win` | Launcher: apps, windows, files, settings and math |
| `Win` `E` | Files |
| `Win` `I` | Settings |
| `Win` `V` | What you copied |
| `Win` `A` / `Win` `N` | Quick settings / notifications |
| `Win` `W` | Close the window in use |
| `Win` `O` | Turn scrollable tiling on or off |

With tiling on:

| Keys | What they do |
|---|---|
| `Win` arrows | Move between windows; up and down also go between workspaces |
| `Win` `Shift` arrows | Move the window |
| `Win` `Ctrl` arrows | Resize it, down to the smallest size the program accepts |
| `Win` `Ctrl` `R` | Cycle through preset widths |
| `Win` `Page Up` / `Page Down`, or `1` to `9` | Go to another workspace; with `Shift`, take the column along |
| `Win` `F` / `Win` `C` | Fill the screen / center |
| `Win` `J` | Stack on the left column, or leave the stack |
| `Win` `S` | Release from the strip, or put back |

Every shortcut can be changed in Settings, **Shortcuts**.

## What's inside

### Bar
Launcher, workspaces, current window, programs, clock, processor, memory, tray, clipboard, network and sound. You choose the modules, their side, order and height. [Plugins](docs/plugins.md) are a small `.ini` and any command that prints a line; Waybar's JSON output works.

### Files
Picks a view for what's in the folder: details, by date, photos, album or drives. Folder sizes, tabs, search, undo, `.zip`, Recycle Bin. `Space` previews an image.

![Files](docs/images/files.png)

### Settings
Look, bar, tiling, sound, display, network, startup, system, default apps and shortcuts. What Windows doesn't let other programs change opens the right Windows page.

![Settings](docs/images/settings.png)

### Tasks
Processor, memory, graphics, disk, network and temperatures. Who opened what, services, signatures and connections.

![Tasks](docs/images/tasks.png)

### Clipboard
Text, links, colors and images, encrypted on disk with a key only your account on this PC can open. What the source program marks as private is never saved, and you decide which programs may read what you copy. [How it works and its limits](docs/clipboard.md).

![Clipboard](docs/images/clipboard.png)

### And the rest
**Images** views and edits photos, **Notes** is a text editor that keeps a file's encoding and line endings, and **Startup** lists everything that starts with the PC, without changing anything.

![Images](docs/images/images.png)

## Good to know

- This is an early release. It runs every day on its author's PC, on one monitor. Only the main monitor gets the bar and tiling.
- Explorer still runs, hidden, taking care of the desktop, notifications and startup programs. If winshell ever crashes, the Windows bar comes back by itself.
- The *Open file* dialog in other programs belongs to Windows and can't be replaced.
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
