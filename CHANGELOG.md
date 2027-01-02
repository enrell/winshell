# Changelog

## 0.7.0

**New**

- **Screen recording.** On the `Win` `Shift` `S` screen, switch to **Video**, or press `Win` `Shift` `R`: record a piece of the screen, a window or a whole monitor, with the PC's sound and your microphone if you like. A small bar pauses, stops or discards it, and `Win` `Shift` `R` again stops too. The video is saved in **Videos\Screen Recordings** and copied, ready to paste into a chat. It's an MP4 that WhatsApp, Telegram, Instagram and X accept: H.264 and AAC, 30 frames a second, up to 1920 pixels on the long side.

**Fixed**

The whole program was reviewed, starting from what people who use it reported. The main fixes:

- The battery icon shows a bolt whenever the charger is plugged in, also when the battery is full or holding its charge.
- The mouse pointer no longer vanishes after you move it over one of winshell's windows, which showed most over a playing video.

Bar, windows and launcher

- Ending winshell in a task manager, or a crash, now always gives the Windows taskbar back.
- Shortcuts over administrator windows, after the lock screen or when Windows drops the keyboard hook no longer swallow letters, leave the `Win` key stuck or open the Start menu.
- Administrator windows can be restored, minimized, closed and dragged from the bar.
- A program or Explorer that stops responding no longer freezes the bar, the tray or the quick panel.
- With two monitors, columns you scrolled away no longer cover the other one, and windows can be moved there.
- The scroll wheel works on touchpads, the menus of the bar and Dock work from the keyboard, and on small or narrow screens nothing is left out of reach.
- Power questions never accept an `Enter` you were already holding.
- Maximized windows no longer grow each time, dead tray icons go away, and notifications show the program's name and the time in your Windows format.

Files

- Renaming never overwrites another file, and two items with the same name both arrive.
- What the Recycle Bin can't take stays where it is and you're asked, instead of being deleted. "Replace" only removes the old file after the new one has arrived whole.
- A question no longer replaces another one or accepts the `Enter` you were already pressing, and "Open in Terminal" never runs a `wt.exe` found in the folder.
- Closing or shutting down during a copy or zip no longer leaves half files.
- OneDrive folders are included in zip, search and disk size, big and unusual zip files open, and dragging out of 7-Zip brings everything.
- A folder open in a tab no longer stops other programs from renaming or deleting the folders above it, and deleting the song that is playing works.
- The selection no longer jumps by itself, `Esc` or the other mouse button cancels a drag, you can name a new folder right away, and after deleting, the arrows go on from where you were.
- Searching the Recycle Bin, a network place or a phone filters what's there, and open search results follow what changes.
- What you chose in Files, like pinned folders and columns, no longer disappears if the Windows language changes.
- In a folder opened by its short name, as `%TEMP%` often is, new, renamed and copied items are selected again.

Images

- Saving over a photo can no longer leave half a photo or lose it. Photos that can't be saved whole (animated, with several pages, read-only or changed by another program) offer to save a copy.
- Holding `Del` no longer sends photo after photo to the Recycle Bin.
- Rotating a motion photo keeps its video, crop after resize no longer distorts, the title no longer covers the editing tools, and shutting down asks about unsaved edits.

Clipboard and voice typing

- Word and Excel keep their formatting after `Ctrl` `Shift` `V`.
- Without the recovery code, the panel offers to start a new history. The old one is kept, never deleted.
- A program turned off in the list still receives what you paste into it, and private browser windows stay out of the history.
- The microphone closes while a warning is on screen, and pulling it out keeps what you said.

Player, Task Manager, Settings and Notes

- Subtitles are picked and read correctly, including anime (.ass) and YouTube ones, and the Player remembers where you stopped even if the power goes.
- Task Manager can show or close administrator windows, and ending a program and everything it opened no longer ends Task Manager.
- Shutting down saves what closing would, in every winshell window.
- In Settings, a display change that goes wrong is always undone, Wi-Fi says why it failed, sound comes back by itself and search always leads to a line that exists.
- Notes no longer swaps characters in a protected file or loses the text when the disk is full.
- In a small window, the installer no longer cuts the name of a choice in Portuguese.

## 0.6.2

- The workspace bar shows new workspaces when you open them with `Win` and a number. An empty workspace at the end disappears when you leave it. A workspace with an open or minimized window stays available.

## 0.6.1

**Fixed**

- Skydive could close during setup or startup while winshell was running. Its taskbar integration can now initialize, and winshell restores its notification area afterward.

## 0.6.0

**New**

- **Voice typing.** Hold `Ctrl` `Space`, speak and release: the text goes where the cursor is, in any program. Or tap the right `Alt`, speak without holding anything and tap it again; `AltGr` still types its characters. It works offline and what you say never leaves the PC. The model, about 40 MB, is the one for your Windows language and is downloaded when you turn it on; when it also knows English, winshell finds out which one you're speaking. With Intel integrated graphics the processor stays almost free. The keys, languages, microphone and what runs it are in Settings, **Voice typing**. [How it works](docs/voice.md)

## 0.5.1

**New**

- winshell tells you when there is a new version. Once a day it asks GitHub, and an **Update** button shows up in the bar. You choose: update, read what changed or skip that version. If you say yes, it downloads, checks and installs it for you, keeping your settings. Nothing is downloaded before that, and you can turn it off in Settings, **System**

**Fixed**

- Plain letters could act as shortcuts: `A` opened the quick panel, `E` opened Files and `W` closed the window. It happened when winshell missed the release of the `Win` key, for example because another program was holding the keyboard. Now it checks with Windows on every key

## 0.5.0

**New**

- **Wallpaper theme.** The colors of every program come from your wallpaper and change with it. With two colors, the larger one tints the background and the other is the accent; with one, its neighbor is the accent; in black and white, nothing is made up. Text always keeps its contrast. In Settings, **Appearance**
- The launcher is now a grid: all four arrows move through it, and the best result is already selected
- The launcher learns. Programs you open often come before a Windows setting with the same name, and what you pick for a text comes first the next time. What you stop using goes down on its own

**Changed**

- The launcher no longer searches files. That's in Files, `Ctrl` `F`
- Uninstallers, manuals and web links that programs leave in the Start menu go to the end

**Fixed**

- Program icons had jagged edges
- Programs opened from a shortcut of your own, or pinned from the Windows taskbar, didn't count as used

## 0.4.0

**New**

- Hold `Win` and drag with the left button to move a window from anywhere inside it

**Changed**

- In the macOS layout, winshell's windows keep the Windows buttons: minimize, maximize and close, at the top right
- In Files, the path is now the window title: no box around it, and you can drag the window by it or by the empty space next to it. Click it to type a path
- In Tasks, search is now a button that opens the field, which leaves room to drag the window. `Ctrl` `F` and typing anywhere still work
- In Images, the top strip always moves the window, even with the photo zoomed in

## 0.3.2

**Fixed**

- Choosing a graphics card whose driver was stuck froze Settings and every other winshell program. Now the card is tested first, in a separate process, and nothing changes if it doesn't respond. If it stops responding later, programs open on the card Windows prefers until the PC restarts
- Tasks now also recognizes programs stuck in the video driver when they no longer hold memory on the card

## 0.3.1

**New**

- Tasks can **force a program to close**: `Ctrl` `Del`, the right-click menu, or the button that replaces End when a program stops responding
- Choose the **graphics card** that draws winshell's programs, and another one just for the player. In Settings, **Display**

**Fixed**

- Tasks said a program was ended even when Windows was still holding it. Now it checks, says it's stuck, and, when the program still holds video memory, offers to restart the video. No program can force a driver to let go, so sometimes only restarting the PC works

## 0.3.0

**New**

- **Screen capture**, in place of the Windows one. `Print Screen` or `Win` `Shift` `S` freezes the screen: drag an area, click a window or take it all. Then crop, draw, write, number, highlight, hide or blur, and paste it anywhere. `Win` `Print Screen` saves the whole screen at once
- **Player**, for videos and music. Subtitles from files and from inside `.mkv`, audio tracks, speed, a queue made from the folder, a picture of each moment on the timeline, and it continues where you stopped. Music takes on the color of its cover
- Processor and memory are now one button on the bar. Clicking it opens a small panel with both charts and the programs using the most, instead of the whole task manager
- Videos and music opened from Files, the bar or the launcher use the player. Change it in Settings, **Apps**. For the rest of Windows, the choice is still yours

**Changed**

- If your bar had the processor and memory meters, they became the new single one, in the same place

**Fixed**

- Arranging windows: holding a mouse button at the wrong moment could leave a window with the wrong size

## 0.2.1

**New**

- Focus follows the mouse in the scrolling and tiling layouts: moving the pointer onto a window is enough to use it. Turn it off in Settings, **Window layout**
- Windows snapping is off while winshell is running, and comes back when it closes. In the scrolling and tiling layouts, `Win` `Alt` arrows move the window; in the macOS and floating ones, winshell has its own snapping, with `Win` arrows, `Win` `Alt` arrows, or by dragging to an edge

**Fixed**

- Tiling: with a gap between windows, one could end up on top of another. Each program has a smallest size, and winshell now looks for a split where all of them fit
- Scrolling: with the Half size, two windows share the screen exactly, gaps included, and neither is cut off
- Moving a window with the mouse no longer changes its saved size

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
