# Installing and removing

The installer is a single file. Its window runs without administrator rights; a second, windowless copy does the actual work after you answer the Windows prompt. Everything it installs is inside it and checked before anything is written. Installing never goes online; only `--update` does.

## Command line

```powershell
winshell-setup-x.y.z.exe --quiet                 # install or update, keeping previous choices
winshell-setup-x.y.z.exe --quiet --replace-apps  # also replace Task Manager and Notepad
winshell-setup-x.y.z.exe --quiet --no-start --no-folders
winshell-setup-x.y.z.exe --quiet --uninstall
```

Windows still asks for permission, unless the prompt you run it from is already an administrator one. Exit codes: `0` done, `1` something failed, `2` not Windows 11, `5` permission denied.

## What it changes

| What | Where |
|---|---|
| Programs | `C:\Program Files\winshell` |
| Start menu shortcuts | `winshell` folder, for all users |
| Two scheduled tasks with no schedule | `winshell-janelas`, `winshell-sensores` ([what they do](architecture.md#administrator)) |
| *Open with* and default app lists | `winshell.Imagem`, `winshell.Video`, `winshell.Audio` and `winshell.Texto` classes. Text types with no program yet (`.log`, `.md`, `.toml`…) get Notes; types that already have one are left alone |
| *Start with Windows* | `HKLM\…\CurrentVersion\Run` |
| *Open folders in winshell* | The default verb of `Directory` and `Drive` |
| *Replace Task Manager and Notepad* | The `Debugger` value Windows offers for each (`Image File Execution Options`). Some security tools flag it, which is why it's off by default. The originals aren't touched |

Before replacing a value that belongs to Windows, the installer saves the original in `HKLM\SOFTWARE\winshell-antes`.

## Removing

Windows Settings, **Apps**, **Installed apps**, **winshell**, **Uninstall**. Each saved value goes back. If another program changed one of them in the meantime, it's left as that program set it. A file still in use is deleted the next time the PC starts.

Your settings (`HKCU\Software\winshell`), plugins (`~\.config\winshell`) and clipboard history (`~\.winshell`) stay. Delete them by hand if you don't want them. The voice model (`%LOCALAPPDATA%\winshell\voz`), which is only a download, goes.

## Updating

Once a day the bar asks GitHub which version is the latest. If there is a newer one, an **Update** button shows up in the bar. It opens a window (`winshell-setup.exe --update`) where you can update, read what changed or skip that version. Only after you say yes is the installer downloaded, to `%LOCALAPPDATA%\winshell\atualizacao`, and compared with the SHA-256 published next to it; then Windows asks for permission as usual. The request carries nothing about you or the PC; GitHub sees your IP address, as any site does.

To turn it off, or to check right away: Settings, **System**, **winshell**.

You can also run a new installer by hand. Only files that changed are replaced, and windows already open keep working until you close them. If one file can't be replaced, none are.
