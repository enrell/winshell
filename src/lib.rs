//! Núcleo do winshell. A leitura do início não grava nada; `texto` grava só o arquivo que você salva e `processos` só encerra o que você escolhe.
#[macro_use]
pub mod idioma;
pub mod arquivo;
pub mod atalhos;
pub mod atualizacao;
pub mod barra;
pub mod canal;
pub mod comando;
pub mod copias;
pub mod inventario;
pub mod lugares;
pub mod maos;
pub mod oficina;
pub mod registro;
pub mod rolagem;
pub mod sistema;
pub mod pacote;
pub mod padroes;
pub mod plugins;
pub mod processos;
pub mod procura;
pub mod programas;
pub mod tempo;
pub mod texto;
pub mod transferencia;
pub mod tela;
pub mod ui;
