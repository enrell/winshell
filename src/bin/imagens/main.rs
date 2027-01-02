//! winshell-imagens: o visualizador de imagens do winshell. A foto de ponta a ponta, com o fundo na cor dela.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
extern crate winshell;
mod acoes;
mod apresentar;
mod comandos;
mod controles;
mod cores;
mod edicao;
mod editar;
mod fila;
mod gif;
mod gravar;
mod historico;
mod info;
mod inicial;
mod janelas;
mod ladrilho;
mod ler;
mod lista;
mod miolo;
mod painel;
mod pecinhas;
mod prefs;
#[cfg(test)]
mod provas;
mod tocador;
mod troca;
mod visor;
mod vista;

use winshell::ui::*;

fn main() -> windows::core::Result<()> {
    winshell::ui::adiantar();
    winshell::tela::iniciar()?;
    let pedidos = argumentos().into_iter().map(std::path::PathBuf::from).collect();
    rodar(
        Opcoes {
            classe: "WinshellImagens", titulo: t!("Images"), l: 1280.0, a: 800.0, min: (640.0, 440.0), lembrar: Some("Imagens"),
            marca: Some((ic::IMAGEM, CORAL)), ..Default::default()
        },
        visor::Visor::novo(pedidos)
    )
}
