//! winshell-player: vídeos e músicas. A imagem de ponta a ponta, os controles só quando você mexe.
//!
//! Quem toca é o próprio Windows (Media Foundation); a tela, as legendas, a fila e as miniaturas são nossas.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
extern crate winshell;
mod acoes;
mod controle;
mod controles;
mod ficha;
mod fila;
mod inicio;
mod janela;
mod lado;
mod legenda;
mod lembranca;
mod mkv;
mod motor;
mod musica;
mod prefs;
mod previa;
#[cfg(test)]
mod provas;
mod tela;

use winshell::ui::*;

fn main() -> windows::core::Result<()> {
    let pedidos: Vec<std::path::PathBuf> = argumentos().into_iter().map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into())).collect();
    #[cfg(debug_assertions)]
    let teste = winshell::ui::roteiro::pedido().is_some();
    #[cfg(not(debug_assertions))]
    let teste = false;
    let _dona = if teste {
        None
    } else {
        match janela::tomar(&pedidos) {
            Some(d) => Some(d),
            None => return Ok(()),
        }
    };
    winshell::ui::gpu::sou_o_player();
    winshell::ui::adiantar();
    winshell::tela::iniciar()?;
    let toca = motor::iniciar();
    rodar(
        Opcoes {
            classe: janela::CLASSE,
            titulo: t!("Player"),
            l: 1120.0,
            a: 690.0,
            min: (460.0, 340.0),
            lembrar: Some("Player"),
            marca: Some((ic::TOCAR, MARINHO)),
            ..Default::default()
        },
        tela::Player::novo(pedidos, toca, teste),
    )
}
