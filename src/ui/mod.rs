//! Base visual do winshell: cores chapadas, alto contraste, formas vetoriais com molas e vidro opcional.
//!
//! Interface imediata: a cada quadro o programa diz o que quer na tela e já recebe a resposta do mouse e do teclado.
//! Nada é redesenhado parado; uma janela quieta não usa CPU. Leia `docs/design.md` antes de usar.
//!
//! O `unsafe` fica nos módulos que falam com o Windows (`gpu`, `desenho`, `imagem`, `janela`, `ponteiro`, `acesso`); os outros são só lógica.
mod acesso;
pub mod aparencia;
pub mod base;
// Os desenhos dos nossos programas.
pub mod chapados;
pub mod campo;
pub mod desenho;
pub mod gpu;
pub mod icones;
pub mod imagem;
pub mod janela;
#[cfg(debug_assertions)]
pub mod medidas;
pub mod menu;
pub mod mola;
pub mod painel;
pub mod parede;
pub mod pecas;
mod ponteiro;
pub mod quadro;
#[cfg(debug_assertions)]
pub mod roteiro;
pub mod svg;
pub mod temas;

pub use aparencia::{Aparencia, Tema};
pub use base::*;
pub use campo::{Campo, OpcoesCampo, RespostaCampo};
pub use desenho::{Ajuste, Desenho, Estilo};
pub use gpu::adiantar;
pub use icones as ic;
pub use imagem::{Imagem, Pixels};
pub use janela::{abrir, argumentos, laco, rodar, App, Avisador, Opcoes, Punho, Tipo};
pub use menu::{ItemMenu, Menu};
pub use mola::{Jeito, Mola, FIRME, LENTA, SALTO};
pub use pecas::Botao;
pub use quadro::{Cursor, Estado, Evento, Mods, Papel, Quadro, Resposta, Tecla};
