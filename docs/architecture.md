# Architecture

Like changing the shell on Linux while keeping the compositor: DWM and the kernel stay; the bar, launcher, file manager, settings and viewers become ours.

| Layer | Where | Does |
|---|---|---|
| Visual base | `src/ui/` | Window, drawing, motion, widgets, menus, text fields, glass, screen readers. Guide in [design.md](design.md) |
| Bar engine | `src/bin/winshell/motor/` | Windows, tray, keyboard, sound, network, power, app list, the native bar. Never draws |
| Programs | `src/bin/<program>/` | One executable each, with its own screen structure |
| System reading | `src/*.rs` | Registry, inventory, processes and text, shared by the programs |
| Clipboard | `src/copias/`, `src/bin/copias/` | Vault, encryption and gatekeeper; then the program that uses them |
| Voice typing | `src/voz/`, `src/bin/voz/`, `terceiros/tinyasr/` | Choices, models and messages; the program that listens and types; the recognition engine. Numbers in [voice.md](voice.md) |
| Installer | `src/bin/instalador/` | Installs, updates, changes choices and removes. `src/pacote.rs` is the archive at its end |

The executables have Portuguese names, as does the code: `arquivos` files, `ajustes` settings, `imagens` images, `notas` notes, `tarefas` tasks, `inicio` startup, `captura` screen capture, `player` player, `copias` clipboard, `voz` voice typing, `guarda` taskbar guard, `janelas` window helper, `sensores` sensor helper.

`build.rs` puts the icon, name, version and manifest in each executable without extra tools. `cargo run --example icones` redraws the icons.

## Choices

- **Explorer runs underneath, unseen.** It still handles the desktop, notifications and startup programs. Replacing that too (`Winlogon\Shell`) is a future step.
- **The native bar always comes back.** A second program, `winshell-guarda`, waits for winshell to end, even by a crash, and restores it, along with any window left off screen. It has its own name and isn't a child of winshell, so ending winshell in a task manager doesn't end it too.
- **The tray is relayed.** Our `Shell_TrayWnd` receives the icons and forwards everything to Explorer, so nothing is lost on exit.
- **One keyboard hook.** There's no other documented way to replace the Windows key menu. It only reacts to that key, its combinations, the paste ones and, when voice typing is on, the keys you hold or tap to speak. It stores nothing and doesn't enter other programs.
- **Voice typing is two processes of one program.** The one that waits holds no model: the bar tells it when the keys go down and up, and it opens the microphone, shows the strip and types. The other (`--motor`) loads the model and recognizes, talks only through the pipes of who opened it, and leaves after a while without use, which gives Windows all the memory back, video driver included. If it crashes or the driver hangs, the sound of that phrase goes to a new one that uses only the processor.
- **The recognition engine lives in the repository.** `terceiros/tinyasr` is a copy, with changes, of a library with no dependencies that isn't on crates.io. Its graphics part speaks OpenCL to the driver already on the PC, loaded when used, and proves its results against the processor before taking the work.
- **Clipboard history is its own program.** It keeps running when the bar restarts, and its memory is closed to other programs without administrator rights.
- **Arranging windows is math, then movement.** `motor/rolar.rs` (scrolling) and `motor/ladrilho.rs` (tiling) implement `Arranjo` and compute the layout without touching a window; `motor/mover.rs` moves them. When turned off, each window returns to where it was. The layout in use lives in `src/rolagem.rs`; changing it broadcasts a message, so the bar and every open program switch at once.
- **A theme changes colors in one place.** Code asks for winshell's own colors, and `src/ui/temas.rs` swaps them as they reach the screen. A color that isn't ours, such as one in a photo, passes untouched.
- **Rarely used Windows libraries load on first use.** `build.rs` lists them. Programs open faster, and they open where a library doesn't exist, as in Windows N and Windows Server. Call them only after `sistema::tem`.
- **Windows draw on the GPU, the bar on the CPU.** The video driver costs 40 to 60 MB per process. That's fine for a window that opens and closes, not for a bar that stays all day. The card can be chosen in Settings and is saved by maker and model, because the number Windows gives it changes at every start. If it's gone, Windows chooses.
- **The player decodes with Media Foundation.** It comes with Windows, uses the GPU and adds nothing to the download; a bundled mpv would make it many times bigger. The engine draws on its own GPU device and hands over a shared texture, so a slow video never holds up the controls. Subtitles are ours: Media Foundation doesn't read the ones inside `.mkv`.
- **Screen capture freezes first, asks later.** It copies the screen with GDI, once, and everything after that happens on the copy. Nothing is kept on disk unless you save it.
- **Recording is made to be shared.** Windows.Graphics.Capture reads the monitor, Media Foundation writes H.264 Main without B-frames and AAC, and `video/mp4.rs` moves the index to the front, which WhatsApp, Telegram, Instagram and X accept as they are. The control strip and the frame around the area are left out of the picture. The sizes, colors and the timeline are plain math with tests; only `video/fonte.rs` (screen) and `video/som.rs` (sound) need a real PC.
- **Updates ask first.** The bar only learns the number of the latest version, from where `releases/latest` redirects (`src/atualizacao.rs`). Asking, downloading and checking belong to the installer, which already had a window and the permission prompt. Offline, nothing happens.
- **One outside dependency.** `windows`, from Microsoft. `unsafe` is confined, and each file that uses it says why at the top.

## Administrator

Nothing with a window runs as administrator. A change that affects the whole PC asks Windows for permission for that change alone. The two exceptions are small and windowless:

- `winshell-janelas` moves administrator windows, which a normal program can't. It can move, resize and outline windows, and nothing else: its messages carry no text, path or command.
- `winshell-sensores` reads temperatures while the Monitor screen is open. It only talks; it takes no input.

A scheduled task with no schedule starts each one when needed. They share one channel (`src/canal.rs`), which only accepts the expected program, from the same folder in `Program Files`, account and session.

## What Windows doesn't let a program do

Display scale, night light, Do Not Disturb, airplane mode, mono sound and choosing default apps have no public function. Settings shows the state and opens the Windows page. Switching the sound output uses a function Microsoft doesn't document (`IPolicyConfig`); if it disappears, the button opens the Windows page.

## Not there yet

More than one monitor, previews for PDF, text, audio and video in Files, our own desktop and notifications, and a warning when something new sets itself to start with the PC.
