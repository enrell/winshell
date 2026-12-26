# Benchmarks

The suite has no dependencies and shows nothing on screen. It takes about a minute and a half, plus building.

```powershell
cargo run --release --example medidas -- --gravar docs/benchmarks/0.2.0.tsv --base docs/benchmarks/0.1.0.tsv
```

| Option | Does |
|---|---|
| `--gravar FILE` | Saves the results |
| `--base FILE` | Compares with saved results |
| `--programas FOLDER` | Opens the programs in this folder, such as the installed ones, instead of the ones just built |
| `--so-partida` | Only measures opening the programs |

## What it measures

- **The work inside each program.** Tests named `medir_…`, next to the code they measure, repeat one task for a while and report the median. Data is made up on the spot: names, folders, copies and a photo.
- **One frame.** The whole window at 1280 × 800, drawn in memory.
- **Opening a program.** From creating the process until its window has drawn and answers. The window stays hidden. Median of five rounds, with everything already in the disk cache. Memory is the private memory of the process a moment later.

Times depend on the machine, so compare only results from the same one, and close heavy programs first. Differences under 10% are noise.

## 0.2.0

On an Intel processor with 28 threads and Windows 11 Pro.

| | 0.1.0 | 0.2.0 | |
|---|---:|---:|---:|
| Clipboard: open a history with 5,000 copies | 16.9 ms | 5.2 ms | 3.3× |
| Clipboard: check 4 MB for damage | 6.4 ms | 1.1 ms | 5.6× |
| Tasks: read every running program | 3.8 ms | 3.7 ms | 1.0× |
| Launcher: filter 600 apps, five letters typed | 841 µs | 290 µs | 2.9× |
| Launcher: read the installed apps | 182.8 ms | 189.3 ms | 1.0× |
| Launcher: show the apps saved from last time | – | 70 µs |  |
| Launcher: ask the Windows index for files | 97.1 ms | 77.2 ms | 1.3× |
| Settings: search, six letters typed | 2.0 ms | 512 µs | 3.9× |
| Files: compare 100,000 names with a search | 24.3 ms | 3.4 ms | 7.1× |
| Files: search 2,000 folders with 60,000 files | 275.7 ms | 81.7 ms | 3.4× |
| Files: sort 20,000 items by name | 2.6 ms | 2.3 ms | 1.2× |
| Files: group 20,000 items by date | 4.4 ms | 2.9 ms | 1.5× |
| Files: filter 20,000 items while typing | 4.7 ms | 895 µs | 5.3× |
| Files: read a folder with 20,000 files | 21.3 ms | 11.5 ms | 1.8× |
| Files: measure 2,000 folders with 60,000 files | 57.1 ms | 30.6 ms | 1.9× |
| Clipboard: search 5,000 copies, four letters typed | 5.0 ms | 2.5 ms | 2.0× |
| Images: open a 24 MP photo | 22.1 ms | 20.8 ms | 1.1× |
| Images: thumbnail of a 24 MP photo | 5.6 ms | 5.7 ms | 1.0× |
| Bar and launcher: draw one frame | 270 µs | 250 µs | 1.1× |
| Files: draw one frame | 670 µs | 720 µs | 0.9× |
| Settings: draw one frame | 750 µs | 880 µs | 0.9× |
| Tasks: draw one frame | 970 µs | 920 µs | 1.1× |
| Clipboard: draw one frame | 460 µs | 370 µs | 1.2× |
| Files: open the window | 99.7 ms | 74.3 ms | 1.3× |
| Files: memory after opening | 69.8 MB | 63.2 MB | 1.1× |
| Settings: open the window | 82.9 ms | 65.7 ms | 1.3× |
| Settings: memory after opening | 54.4 MB | 50.3 MB | 1.1× |
| Images: open the window | 73.5 ms | 60.4 ms | 1.2× |
| Images: memory after opening | 59.9 MB | 58.5 MB | 1.0× |
| Tasks: open the window | 73.3 ms | 57.6 ms | 1.3× |
| Tasks: memory after opening | 64.6 MB | 63.9 MB | 1.0× |
| Notes: open the window | 40.9 ms | 41.0 ms | 1.0× |
| Notes: memory after opening | 2.7 MB | 2.7 MB | 1.0× |

## What changed

- **Search in Files** walks several folders at a time, shows the first results sooner and waits 60 ms after the last key, down from 140. That wait is part of the time above.
- **Comparing names** no longer creates a new text for each one.
- **Reading a folder** asks Windows for many files per call. Sizes of folders are added up on more threads.
- **Clipboard history** is decrypted on several threads and checked 16 bytes at a time.
- **Opening a program** prepares the graphics device and the fonts while the window is being created, and no longer draws a first frame that nobody sees.
- **The launcher** keeps the list of apps from last time, shows it at once and refreshes it behind the scenes. Reading the apps from Windows still takes the same time: it's all inside Windows.
- **The Windows index** answers a simpler question, and winshell filters the rest.

Reading processes, opening photos, thumbnails and drawing a frame didn't change: most of that time is spent in Windows or in the graphics driver.
