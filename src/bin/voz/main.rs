//! winshell-voz: você segura as teclas, ou toca numa só, fala, e o texto entra onde está o cursor.
//!
//! A barra o abre e avisa quando as teclas descem e sobem. `--transcrever ARQUIVO.wav` escreve o texto de um áudio, `--sair` encerra o que
//! estiver em uso. `--motor` é de uso interno.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
mod canal;
mod central;
mod digitar;
#[cfg(debug_assertions)]
mod ensaio;
mod estado;
mod microfone;
mod motor;
mod mundo;
mod servidor;
mod tela;

fn main() {
    // Antes de tudo: com `--roteiro` nada abaixo roda. Nem se procura o programa em uso.
    winshell::ui::gpu::usar_processador();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.iter().any(|a| a == "--roteiro") {
        #[cfg(debug_assertions)]
        if let Err(e) = ensaio::correr(&args) {
            eprintln!("{e}");
        }
        return;
    }
    if args.iter().any(|a| a == "--motor") {
        let _ = winshell::tela::iniciar();
        return motor::servir(args.iter().any(|a| a == "--processador"));
    }
    if let Some(p) = args.iter().position(|a| a == "--transcrever").and_then(|i| args.get(i + 1)) {
        let _ = winshell::tela::iniciar();
        match motor::arquivo(p.as_ref()) {
            Ok(t) => println!("{t}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let _ = central::correr(&args);
}
