# Clipboard history

`Win` `V` opens it. Type to search, arrows to choose, `Enter` pastes where you were, `Ctrl` `Enter` pastes only the text, `Ctrl` `C` just copies, and `Shift` `Delete` twice deletes. `Ctrl` `Shift` `V` pastes only the text in any program.

## On disk

The history lives in `%USERPROFILE%\.winshell\copias`, encrypted with AES-256-GCM. The key can only be opened by your account on this PC. If you ever recreate the account, the recovery code (in **Programs**) opens the history again. Anything the source program marks as private, as password managers do, isn't saved.

If you used guarda-clip, its history in `%USERPROFILE%\.guarda-clip` keeps being used; the format is the same.

## Who can read what you copy

While winshell is open, a program only gets what you copied if you paste, click, or use the keyboard to paste in it, or if you allowed it in **Programs**.

This is **not** a security boundary: Windows doesn't offer one for the clipboard. Between your copy and winshell taking it back, and for 1.5 seconds after you paste or click, another program can read it. A program you allowed can be used by another one, and an administrator gets past everything.

A tool that syncs the clipboard to another PC needs to read every copy. Allow it like this, then restart winshell:

```powershell
reg add HKCU\Software\winshell\Copias /v Sincronizador /d "C:\path\to\tool.exe"
```
