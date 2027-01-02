//! winshell-guarda: se a barra acabar de qualquer jeito, devolve a do Windows e as janelas que ficaram fora da tela. Até lá só espera: não
//! lê nada, não escuta nada e não mostra nada.
//!
//! Tem nome próprio e não é filho da barra: quem encerra o winshell em um gerenciador de tarefas, pelo nome ou com tudo o que ele abriu,
//! não leva junto quem conserta. Uso: `winshell-guarda <número do processo da barra>`.
#![windows_subsystem = "windows"]
use std::process::Command;
use winshell::tela::Preferencias;

// O mesmo arquivo da barra, que usa o resto dele.
#[allow(dead_code)]
#[path = "winshell/motor/nativa.rs"]
mod nativa;

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let (Some(pid), Ok(eu)) = (args.first().and_then(|p| p.parse().ok()), std::env::current_exe()) else { return };
    // Quem pensa que encerra "tudo o que ele abriu" segue os filhos. Este acaba agora, e o que fica no lugar não é filho de ninguém aberto.
    if args.len() == 1 && Command::new(&eu).args([args[0].as_str(), "sozinho"]).spawn().is_ok() {
        return;
    }
    if !nativa::esperar(pid) {
        return;
    }
    // Quem sabe trazer as janelas é a própria barra. Se nem ela abre, a do Windows volta do mesmo jeito.
    if Preferencias::abrir("Rolagem").and_then(|p| p.numero("Fora")) == Some(1) {
        let _ = Command::new(eu.with_file_name("winshell.exe")).args(["--guarda", "0"]).spawn();
    }
    nativa::devolver_esperando();
}
