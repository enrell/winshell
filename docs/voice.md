# Voice typing

There are two ways to speak, and both work at the same time:

- **Hold** `Ctrl` `Space`, speak, release.
- **Tap** the right `Alt`, speak, tap it again. Nothing to hold, so it suits longer texts.

Either way the text goes where the cursor is, in any program, when you finish. `Esc` throws it away. A strip at the bottom of the screen shows what it's hearing. A wireless headset can take a second to open its microphone: the strip only says it's listening once it is.

If you only want one of them, leave the other without a shortcut in Settings.

On keyboards where the right `Alt` is `AltGr`, it still types its characters: a tap only counts when no other key is pressed and it's shorter than 0.4 s. `Esc` belongs to winshell only while it's listening. After a minute without a new word, or 15 minutes in all, it finishes by itself and writes what it heard, so a forgotten microphone doesn't stay open. Holding the keys, the limit is 5 minutes: nobody holds them that long, so they must have got stuck.

Turn it on in Settings, **Voice typing**. The first time, it downloads a voice model of about 40 MB. The keys, the languages, the microphone and what runs it can be changed there.

## Languages

There are 37 models, each for one language or a few. winshell picks the one for your Windows language: on a Windows in Portuguese, the one that knows Portuguese, English, Spanish and Italian. You can choose another; only one stays on the PC.

When the model knows both your language and English, it finds out which one you're speaking, checking again as you go. Very short phrases give it little to go on, so it stays with your language unless it's quite sure. If you only speak one, choose it in **Language you speak**.

One phrase is in one language: mixing two in the same phrase doesn't work.

## Privacy

What you say is recognized on this PC and never saved. The microphone is open only while the strip is listening, and Windows shows its icon meanwhile. The only connection is the download of the model, from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), always the same revision and checked against a SHA-256 in the code. The text is typed, not pasted: what you had copied stays there. Only when there is nowhere to type it does it go to the clipboard, marked to stay out of the clipboard history, winshell's and Windows' own.

## What runs it

With Intel integrated graphics (Tiger Lake, 11th generation, or newer), the heavy part runs there and the processor stays almost free. Otherwise, or if the driver stops responding, it runs on the processor.

Measured on a Core i7-14700 with UHD Graphics 770, one request at a time after a pause, transcribing recorded speech:

| | 2 s of speech | 5 s | 10 s | Processor time, 10 s | Energy, 12 min of speech |
|---|---|---|---|---|---|
| Processor, 1 thread | 31 ms | 131 ms | 368 ms | 367 ms | 693 J |
| Processor, 4 threads (what winshell uses) | 18 ms | 59 ms | 144 ms | 480 ms | 548 J |
| Graphics | 38 ms | 78 ms | 160 ms | 141 ms | 365 J |

A strong processor is a little faster; the graphics use a third of its time and less energy. The error rate is the same on both: 7.3% of the words in Brazilian Portuguese and 8.6% in English, on 120 recordings from [FLEURS](https://huggingface.co/datasets/google/fleurs). Names and foreign words are where it misses most.

11 of the 37 models run on the graphics card, Portuguese, English, Spanish, French, German and Chinese among them. The others run on the processor.

The model takes about 110 MB while loaded, in a process of its own that starts when you begin to speak and leaves after 10 minutes without use. The part that waits takes 2 to 24 MB. While you speak, the sound itself takes about 8 MB per minute, given back at the end.

## Limits

- Windows doesn't let a normal program type into one running as administrator. There, nothing comes out.
- The text goes to whatever is in front when it's ready.
- The strip shows up on the main monitor.

## From the command line

`winshell-voz.exe --transcrever file.wav` writes the text of a recording, with the language and the time it took on the error output.

## Credits

The engine is [tinyasr](https://github.com/dkaraush/tinyasr), by dkaraush, and the models are from [Telegram](https://huggingface.co/TelegramMessenger/TinyASR), both under the Apache License 2.0. Speech is told from silence by [Silero VAD](https://github.com/snakers4/silero-vad) (MIT). What winshell changed is in [terceiros/tinyasr/CHANGES.md](../terceiros/tinyasr/CHANGES.md).
