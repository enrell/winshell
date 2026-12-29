//! winshell-setup: instala, atualiza, muda as escolhas e remove o winshell. A janela roda sem administrador; quem grava é uma segunda
//! cópia deste programa, sem janela, que o Windows só deixa abrir depois do seu "Sim".
//!
//! `--update` procura uma versão nova e pergunta se você a quer. `--update-now` é de uso interno.
//! Sem janela: `--quiet`, com `--uninstall`, `--no-start`, `--no-folders` e `--replace-apps`. Sai com 0 se deu certo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
extern crate winshell;
mod arquivos;
mod maquina;
mod novidade;
mod passos;
mod registro;
mod tela;
mod trabalho;

use passos::{Escolhas, Obra};
use winshell::ui::*;

/// O primeiro Windows em que o winshell foi testado: 11 21H2.
const MINIMO: u32 = 22000;
fn windows_serve() -> bool {
    let r = registro::Raiz(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE);
    r.texto(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|b| b.parse::<u32>().ok()).is_some_and(|b| b >= MINIMO)
}

fn main() -> windows::core::Result<()> {
    winshell::tela::iniciar()?;
    let args = argumentos();
    let tem = |s: &str| args.iter().any(|a| a == s);
    if args.first().is_some_and(|a| a == trabalho::PARTE) {
        std::process::exit(trabalho::fazer(&args[1..]));
    }
    let remover = tem("--uninstall");
    if tem("--quiet") {
        if !windows_serve() && !remover {
            std::process::exit(2);
        }
        let antes = Obra::deste_pc();
        let p = if antes.instalado() { antes.escolhas() } else { Escolhas::default() };
        let e = Escolhas { iniciar: p.iniciar && !tem("--no-start"), pastas: p.pastas && !tem("--no-folders"), nativos: p.nativos || tem("--replace-apps") };
        std::process::exit(trabalho::calado(if remover { trabalho::Pedido::Remover } else { trabalho::Pedido::Instalar }, e));
    }
    let o = Opcoes {
        classe: "WinshellSetup", titulo: t!("winshell Setup"), l: 860.0, a: 560.0, min: (760.0, 540.0),
        marca: Some(("M4 6 L10 12 L4 18 M13 18 H20", AMARELO)), ..Default::default()
    };
    if tem("--update") {
        return rodar(o, novidade::Novidade::nova(&args));
    }
    rodar(o, tela::Tela::nova(remover, &args))
}
