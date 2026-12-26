# Bar plugins

A plugin is an `.ini` file in `%USERPROFILE%\.config\winshell\plugins`. Settings, **Bar** creates a sample for you.

```ini
name = Free space on C
command = powershell -NoProfile -Command "'{0:0} GB free' -f ((Get-PSDrive C).Free / 1GB)"
interval = 300
click = explorer C:\
```

| Key | Meaning |
|---|---|
| `name` | Shown in Settings and to screen readers |
| `command` | What to run |
| `interval` | Seconds between runs, or `always` to keep the command open and show each line it prints |
| `click`, `right_click`, `middle_click`, `scroll_up`, `scroll_down` | Optional commands |

The command prints one line: the text to show, or Waybar's JSON:

```json
{"text": "21 °C", "tooltip": "Clear until tonight", "class": "good"}
```

`class` picks the color: `good`, `warning` or `critical`. Empty text hides the plugin.

## Safety

A new file never runs by itself: you have to turn it on in Settings, **Bar**. From then on it runs as you, without administrator rights, and can do anything you can, so only turn on what you trust. Each answer is limited to 15 seconds and 8 KB, and removing a plugin from the bar ends its program and everything it opened.
