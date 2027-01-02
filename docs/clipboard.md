# Clipboard history

`Win` `V` opens it. Type to search, arrows to choose, `Enter` pastes where you were, `Ctrl` `Enter` pastes only the text, `Ctrl` `C` just copies, and `Shift` `Delete` twice deletes. `Ctrl` `Shift` `V` pastes only the text in any program.

Right after `Ctrl` `Shift` `V`, winshell takes over what you copied in Word or Excel. The formatting comes back in 1.5 seconds, but formulas and embedded objects don't: copy again to paste those.

## On disk

The history lives in `%USERPROFILE%\.winshell\copias`, encrypted with AES-256-GCM. The key can only be opened by your account on this PC. If you ever recreate the account, the recovery code (in **Programs**) opens the history again. Each copy can have up to 128 MB per format; a bigger one still pastes, but isn't saved, and the panel says so. When a copy has text and a picture of that text, as in Excel, only the text is saved.

Without the code, the panel offers to start a new history. The old one is never deleted: its folder is renamed to `copias-old`, next to the new one. If you find the code later, exit winshell, rename `copias` to something else and `copias-old` back to `copias`, open winshell and type the code.

If another program, such as an antivirus, is holding part of the history, the rest opens and that part comes back by itself.

If you used guarda-clip, its history in `%USERPROFILE%\.guarda-clip` keeps being used; the format is the same.

## Private copies

What the source program marks as private is never saved. There are two marks:

- **Secret**, as password managers do (`ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore`): it also leaves the clipboard after 30 seconds.
- **Not for the history** (`CanIncludeInClipboardHistory` with 0), as browsers do in private windows: it stays on the clipboard until you copy something else. A password copied from Chrome's own password manager is in this group, so it isn't saved, but it doesn't disappear by itself either.

## Who can read what you copy

While winshell is open, a program only gets what you copied if you paste, click, or use the keyboard to paste in it, or if you allowed it in **Programs**. Turning a program off there only stops it from reading on its own: pasting in it still works. Your choice stays when an update changes the version number in the program's folder.

Some programs, such as Vim and Neovim, read without telling Windows who they are. They share one line, **Unidentified program**. Turning it on lets any program of that kind read.

This is **not** a security boundary: Windows doesn't offer one for the clipboard. Between your copy and winshell taking it back, and for 1.5 seconds after you paste or click, another program can read it. What only pastes right with the program you copied from, like Word and Excel content and vector drawings, stays with that program, open to everyone. A program you allowed can be used by another one, and an administrator gets past everything.

A tool that syncs the clipboard to another PC needs to read every copy. Allow it like this, then restart winshell:

```powershell
reg add HKCU\Software\winshell\Copias /v Sincronizador /d "C:\path\to\tool.exe"
```
