//! winshell: a barra de tarefas e o menu Iniciar.
//!
//! `winshell.exe` põe a barra no lugar da do Windows; se já houver uma, só pede a ela o menu. `--menu` abre já com o menu,
//! `--ao-lado` não mexe na do Windows, `--sair` encerra a que estiver em uso. `--guarda` é de uso interno.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
mod acao;
#[cfg(debug_assertions)]
mod amostra;
mod central;
mod estado;
#[cfg(debug_assertions)]
mod mesa;
mod motor;
#[cfg(all(test, debug_assertions))]
mod provas;
mod telas;

fn main() {
    // Antes de tudo: com `--roteiro` nada abaixo roda. Nem se procura a barra em uso.
    winshell::ui::gpu::usar_processador();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.iter().any(|a| a == "--roteiro") {
        #[cfg(debug_assertions)]
        testar(&args);
        return;
    }
    // Depois de uma queda: o `winshell-guarda` já esperou, e aqui se trazem as janelas de volta. Sem ele na pasta, quem espera é este.
    if let Some(i) = args.iter().position(|a| a == "--guarda") {
        if let Some(p) = args.get(i + 1).and_then(|p| p.parse().ok()) {
            let _ = winshell::tela::iniciar();
            if motor::nativa::esperar(p) {
                motor::mover::resgatar();
                // Com 0, quem chamou foi o guarda, e ele mesmo devolve a barra.
                if p != 0 {
                    motor::nativa::devolver_esperando();
                }
            }
        }
        return;
    }
    let _ = central::correr(&args);
}
/// Só em compilações de teste: telas na memória ou, com `--ensaio`, janelas de verdade fora da área visível.
#[cfg(debug_assertions)]
fn testar(args: &[String]) {
    let r = if args.iter().any(|a| a == "--ensaio") {
        central::ensaio::correr()
    } else {
        winshell::ui::roteiro::pedido().map_or(Ok(()), |r| mesa::correr(&r))
    };
    if let Err(e) = r {
        eprintln!("{e}");
    }
}
