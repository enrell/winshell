# Translating winshell

Text is written in English in the code. Each other language is one file in `idiomas/`: a line in English, the translation on the next line, a blank line.

```
Open folder
Abrir pasta

{n} of {} items
{0} de {1} itens
```

- `{name}` and `{}` are replaced by values. Keep all of them. To change the order, use `{0}`, `{1}`…
- A lowercase word after `|`, as in `Blocked|f`, only gives context. Leave it out of the translation.
- `\n` is a new line and `\t` a tab.
- Keep the leading and trailing spaces.
- Anything missing appears in English.

## Adding a language

1. Copy `idiomas/pt-BR.txt` to, say, `idiomas/es.txt` and translate it.
2. In `src/idioma.rs`, add the language to `Idioma` (code, own name, table and number separators). The compiler points out each place.
3. Look at it: `$env:WINSHELL_LANG = "es"; cargo run --bin winshell-ajustes`. Only test builds read that variable.
4. Run `cargo test --lib idioma`. It lists what's missing, what's unused and any `{}` that doesn't match.

Write the way people talk. Say what happened and what to do, without jargon. A translation that sounds natural beats a literal one.
