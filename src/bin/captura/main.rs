//! winshell-captura: fotografa a tela. A imagem congela na hora; depois você escolhe um pedaço, uma janela ou tudo, marca o que quiser e cola.
//!
//! `area` (o comum) deixa escolher, `tela` leva o monitor do ponteiro de uma vez, `editar <arquivo>` abre uma imagem para marcar e
//! `gravar` escolhe o que gravar em vídeo (ou para a gravação que já estiver em andamento).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
extern crate winshell;
mod cartao;
mod cartao_video;
mod editor;
mod escolha;
mod folha;
mod gravando;
mod guardar;
mod tela;
mod video;

use winshell::ui::*;

/// O que foi pedido na linha de comando.
#[derive(Clone, Debug, PartialEq)]
enum Pedido {
    Area,
    Tela,
    Editar(std::path::PathBuf),
    Gravar,
}
fn pedido(args: &[String]) -> Pedido {
    match args.first().map(String::as_str) {
        Some("tela") => Pedido::Tela,
        Some("gravar") => Pedido::Gravar,
        Some("editar") if args.len() > 1 => Pedido::Editar(args[1].clone().into()),
        _ => Pedido::Area,
    }
}

fn main() -> windows::core::Result<()> {
    let args = argumentos();
    #[cfg(debug_assertions)]
    if winshell::ui::roteiro::pedido().is_some() {
        winshell::tela::iniciar()?;
        return amostra(args.first().map_or("", String::as_str));
    }
    let p = pedido(&args);
    // Win + Shift + R de novo, no meio da gravação: para e guarda.
    if p == Pedido::Gravar && tela::parar_gravacao() {
        return Ok(());
    }
    winshell::tela::iniciar()?;
    // Primeiro a foto, para menus e dicas que somem sozinhos; a placa de vídeo esquenta ao mesmo tempo.
    winshell::ui::adiantar();
    match p {
        Pedido::Editar(c) => editor::abrir_arquivo(&c)?,
        Pedido::Area | Pedido::Gravar => {
            // A escolha já está na tela: a segunda vez não faz nada.
            let Some(vez) = tela::vez() else { return Ok(()) };
            escolha::abrir(tela::congelar().ok_or_else(windows::core::Error::from_thread)?, vez, p == Pedido::Gravar)?;
        }
        Pedido::Tela => {
            let f = tela::congelar().ok_or_else(windows::core::Error::from_thread)?;
            let m = f.monitor_em(tela::ponteiro());
            tela::fechar_cartao();
            cartao::abrir(f.recorte(m), (f.area.x + m.meio().0, f.area.y + m.meio().1))?;
        }
    }
    laco();
    Ok(())
}

/// Para `--roteiro`: uma tela inventada, nunca a de verdade.
#[cfg(debug_assertions)]
fn amostra(qual: &str) -> windows::core::Result<()> {
    let f = tela::amostra()?;
    let op = Opcoes { l: f.area.l, a: f.area.a, tipo: Tipo::Flutuante { foco: true }, ..Default::default() };
    match qual {
        "cartao" => rodar(cartao::OPCOES, cartao::Cartao::novo(f.recorte(ret(120.0, 90.0, 720.0, 450.0)), None)),
        "editor" => rodar(editor::OPCOES, editor::Editor::novo(f.recorte(ret(120.0, 90.0, 720.0, 450.0)), None)),
        _ => rodar(op, escolha::Escolha::nova(f)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn linha_de_comando() {
        let v = |s: &[&str]| pedido(&s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(v(&[]), Pedido::Area);
        assert_eq!(v(&["tela"]), Pedido::Tela);
        assert_eq!(v(&["gravar"]), Pedido::Gravar);
        assert_eq!(v(&["editar"]), Pedido::Area);
        assert_eq!(v(&["editar", r"C:\a b.png"]), Pedido::Editar(r"C:\a b.png".into()));
    }
}
