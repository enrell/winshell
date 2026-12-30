# Contributing

Bug reports, translations and fixes are welcome. For something big, open an issue first so we can agree on the direction.

**The code is written in Portuguese** (names and comments); what people see is written in English and [translated](docs/translating.md). Issues and pull requests can be in either language. The [architecture](docs/architecture.md) and [design](docs/design.md) guides explain the names you'll meet most.

## Rules

- `windows` is the only outside dependency. A new one needs a very good reason. The speech engine is a copy inside the repository (`terceiros/tinyasr`), changed for winshell.
- No telemetry, no silent updates. The only thing that goes online by itself is the daily question about a new version (`src/atualizacao.rs`): it sends nothing about the person or the PC, and it can be turned off. The voice model is only downloaded when someone asks for it.
- Nothing with a window runs as administrator.
- `unsafe` stays confined, and the top of the file says why it's there.
- Logic and failures get tests. Tests never touch the real registry, clipboard, mouse or keyboard.
- Never read the disk or wait for anything while drawing.
- A visual change comes with before and after pictures (`--roteiro`, in the design guide).

```powershell
cargo test --locked
cargo build --release --locked
```

Making something faster? Measure it first and after with the [benchmark suite](docs/benchmarks/README.md). Changes to how windows are arranged can be tried on a throwaway machine with real windows: push to a branch named `telas` in your fork, and `tests/janelas/provar.ps1` runs there and takes pictures.

## Security

Found a way to misuse one of the administrator helpers, the installer or the clipboard vault? Please don't open a public issue: use **Security**, **Report a vulnerability** on GitHub.
