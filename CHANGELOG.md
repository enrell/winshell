# Changelog

## 0.2.0

**New**

- 16 themes: winshell, Catppuccin Mocha and Macchiato, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine, Everforest, Kanagawa, Synthwave '84, One Dark, Ayu Dark, Solarized Dark, Monokai and Matte Black
- Tiling layout, in the style of Hyprland: the whole screen split between the open windows
- macOS layout: Dock, menu bar, round window buttons and a view of every window
- Switch layout at any moment in Settings, **Window layout**, or by right-clicking the bar
- `Win` `Tab` shows every open window, in every layout
- A benchmark suite, with results in `docs/benchmarks`

**Faster**

- Files: search in folders 3.4×, filter while typing 5×, open a large folder 1.8×, measure folder sizes 1.8×
- Clipboard: open the history 3×, search it 2×
- Launcher: apps appear at once, from the list saved last time; filtering is 2.9× and file search 1.2× faster
- Settings: search 4×
- Files, Settings, Images and Tasks open 1.2 to 1.4× faster and use a little less memory

**Fixed**

- Floating windows went back a few pixels off when the bar's height had changed
- Files never opened with UAC turned off or in the built-in Administrator account
- Settings and Files didn't open on Windows N and Windows Server, which lack some Windows parts
- Settings: the list of pages ran over the link below it in short windows

## 0.1.0

First public release.

- Bar with modules and plugins, launcher, quick settings and notifications
- Scrollable tiling with dynamic workspaces
- Files, Settings, Images, Notes, Tasks, Startup and encrypted clipboard history
- English and Brazilian Portuguese, following the Windows language
- Installer that updates, changes choices and puts Windows back as it was
