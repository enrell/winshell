# Design

How winshell programs should look, move and respond, and how to use the base in `src/ui`.

## Idea

Flat colors, high contrast, vector shapes with motion. Glass is an option, off by default.

1. **Each program has its own face.** Same colors, type and springs; different structure. Don't repeat "sidebar + title + cards" everywhere.
2. **Content comes first.** Photos, folders and drives get the space. No boxes inside boxes: separate with space and thin lines.
3. **Color has a job.** Yellow (or the chosen accent) marks what's active or the main action, one per screen. Other colors identify a file type, an app or a drive; they never decorate.
4. **Shapes change state.** A square becomes a circle when turned on, an icon draws itself, a marker slides to its new place. Every movement explains something and uses a spring.
5. **Plain text.** Say what happened and what to do. No jargon or raw error codes.

Avoid gradients, shadows, glows, one-sided colored borders, dark gray text on black, decorative icons on every row, spaced-out capitals, and empty windows with no explanation.

## Colors and sizes

Ask for a color by its role in `q.t` (`Tema`): `fundo` background, `campo` field, `sobre` hover, `ativo` current, `solido` opaque, `borda` border, `divisa` divider, `texto` text, `fraco` secondary, `apagado` disabled, `destaque` accent, `no_destaque` on accent, `erro` error. With glass on they turn translucent by themselves.

| Use | Value |
|---|---|
| Text | `Estilo::novo(14.0)`; secondary 13, smallest 12; page title 28 to 34 `.negrito()` |
| Text on a color | `cor.tinta()`, which picks black or white by contrast |
| Touch target | 36 × 36 at least; list rows 36 to 44 |
| Corners | `t.raio(8.0)` buttons and rows, `t.raio(12.0)` menus and panels, `t.raio(16.0)` dialogs |
| Palette | `AMARELO CORAL AZUL VERDE VIOLETA LARANJA`, `MARINHO`, `TINTA`, `BRANCO` |

Write colors as they are in the original theme; every other theme maps them. `cor.fixa()` keeps a color the same in all of them, for samples. Drawing over a color that isn't `fundo` goes through `cor.sobre(background)`, which keeps it readable in themes with light colors. Test with `tema 0` to `tema 15`, and `parede FILE` for the theme made from a wallpaper (`parede.rs` explains the rules); `temas.rs` checks the contrast of each one.

## Motion

| Spring | When |
|---|---|
| `SALTO` | Response to touch: icons, switches, small parts. Overshoots a little |
| `FIRME` | Selection, color, scrolling |
| `LENTA` | Panels, page changes, large images |

Nothing lasts more than half a second. Nothing moves on its own except real progress, playing music and the clock. At rest a program uses 0% CPU: call `q.animar()` only while something is really moving. With motion off, springs jump to the end with no extra code.

## The base (`winshell::ui`)

Immediate mode: `App::quadro` runs every frame, draws everything and gets the answers right there. State lives in your `struct`. `examples/pecas.rs` uses every widget.

```rust
use winshell::ui::*;
struct Mine { on: bool }
impl App for Mine {
    fn quadro(&mut self, q: &mut Quadro) {
        let t = q.t; let mut r = q.area;
        let mut top = r.topo(52.0); q.titulo(top);              // dragging here moves the window
        let b = top.dir(120.0); q.botoes_janela(b, t.texto);
        let row = r.topo(44.0);
        if q.chave(id("glass"), row, "Glass", self.on) { self.on = !self.on; }
    }
}
fn main() -> windows::core::Result<()> { winshell::tela::iniciar()?; rodar(Opcoes { classe: "WinshellMine", titulo: "Mine", ..Default::default() }, Mine { on: false }) }
```

- **Layout:** `Ret` with cuts `topo/baixo/esq/dir` (top, bottom, left, right), `recuar` inset, `centro`, `mover`, `misturar`. All in logical pixels.
- **Identity:** `id("name")` or `id(("row", i))`, the same every frame and unique in the window.
- **Touch:** `q.tocar(id, ret, Papel, "name")` returns a `Resposta`. What's asked later sits on top. **Always give a readable name:** screen readers and tests use it.
- **Scrolling:** `let y = q.rolar(id, r, total_height); q.recortar(r); … q.soltar(); q.barra_rolagem(id, r);`. In large lists, go through the visible rows only.
- **Order:** content, then `aviso`, then `menu` and `dialogo`, always last.
- **Images:** load on another thread, send the `Pixels` through a channel, call `avisador.avisar()`, and in the frame `pixels.para_tela()`. When `App::dispositivo_novo` is called, throw away every `Imagem`.
- **Outside the frame:** anything that opens a Windows window or takes time goes in `q.depois("name", |handle| …)`.

Never read the disk, the network or slow COM inside `quadro`. A frame should take less than 4 ms.

## Testing without touching the PC

In test builds every program takes `--roteiro` (script): it runs in memory, with no window, mouse or keyboard, and takes pictures.

```
winshell-arquivos.exe C:\folder --roteiro "tamanho 1280 800; espera 500; assenta; foto a.png; clique_em Downloads; assenta; foto b.png; zonas"
```

| Command | Does |
|---|---|
| `tamanho W H`, `escala 1.5`, `tema 3`, `parede FILE`, `vidro 1`, `movimento 0`, `cor ff5a5f`, `cantos 0` | Size, scale, theme, glass, motion, accent, corners |
| `rato X Y`, `clique X Y`, `duplo X Y`, `direito X Y`, `arrasta X Y X2 Y2`, `roda X Y N` | Move, click, double-click, right-click, drag, wheel |
| `rato_em NAME`, `clique_em NAME`, `duplo_em NAME`, `direito_em NAME`, `meio_em NAME` | The same, on the part with that name |
| `tecla ctrl+c`, `texto hello` | Key, typing |
| `digita new folder` | Typing as the keyboard does it: key first, then the letter if nothing used the key |
| `espera MS`, `assenta` | Wait in real time; run until the springs stop |
| `foto FILE.png`, `zonas`, `tempo` | Picture, list of parts, time per frame |

What's in `q.depois` is only listed, not run, unless the script says `executar 1`.

`winshell.exe --amostra`, and `--exemplo` in Settings and Tasks, use made-up data. Check every screen: normal, with glass, at 1.5 scale, at the smallest width, empty, with huge names and with an error.
