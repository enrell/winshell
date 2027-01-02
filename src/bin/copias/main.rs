//! winshell-copias: guarda o que você copia e mostra o painel do histórico.
//!
//! A barra o abre e ele continua quando ela reinicia. `--abrir` já mostra o painel, `--sair` encerra o que estiver em uso.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
#[cfg(debug_assertions)]
mod amostra;
mod central;
#[cfg(debug_assertions)]
mod ensaio;
mod estado;
#[cfg(all(test, debug_assertions))]
mod provas;
mod servico;
mod teclado;
mod tela;

fn main() {
    // Antes de tudo: com `--roteiro` nada abaixo roda. Nem se procura o histórico em uso.
    winshell::ui::gpu::usar_processador();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.iter().any(|a| a == "--roteiro") {
        #[cfg(debug_assertions)]
        if let Err(e) = ensaio::correr(&args) {
            eprintln!("{e}");
        }
        return;
    }
    let _ = central::correr(&args);
}
