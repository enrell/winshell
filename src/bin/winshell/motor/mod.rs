//! Motor do shell. Nenhum módulo daqui desenha: cada um entrega dados e ações, e a tela pode ser trocada sem mexer neles.
pub mod ajudante;
pub mod aparelhos;
pub mod apps;
pub mod areas;
pub mod arranjo;
pub mod arrasto;
pub mod avisos;
pub mod bandeja;
pub mod contas;
pub mod correio;
pub mod encaixe;
pub mod habito;
pub mod janelas;
pub mod ladrilho;
pub mod midia;
pub mod monitores;
pub mod mover;
pub mod nativa;
pub use winshell::oficina;
pub mod paginas;
pub mod plugins;
pub mod ponteiro;
mod politica;
pub mod recentes;
pub mod rolar;
pub mod sistema;
pub mod som;
pub mod teclado;
pub use winshell::tempo;
pub mod uso;
pub mod vigia;

/// O que a barra e o lançador sabem abrir. `chave` identifica o programa: o executável ou o ID do aplicativo da Loja, em minúsculas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entrada {
    pub chave: String,
    pub nome: String,
    pub abrir: String,
}
