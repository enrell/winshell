//! Janelas roláveis: em cada área, as janelas ficam lado a lado em colunas numa faixa que rola para os lados. Abrir uma janela
//! nunca encolhe as outras. Quem escolhe é o Ajustes; quem arruma é a barra. Fica em `HKCU\Software\winshell\Rolagem`.
use crate::tela::Preferencias;
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rolagem {
    pub ligada: bool,
    /// Parte da tela que uma janela nova ocupa, em `LARGURAS`.
    pub largura: usize,
    /// Espaço entre as janelas, em pixels lógicos.
    pub vao: u32,
    /// Contorno com a cor de destaque na janela em uso.
    pub contorno: bool,
}
pub const LARGURAS: [(&str, f32); 4] = [(marca!("One third"), 1.0 / 3.0), (marca!("Half"), 0.5), (marca!("Two thirds"), 2.0 / 3.0), (marca!("Full"), 1.0)];
pub const VAOS: [(&str, u32); 4] = [(marca!("None"), 0), (marca!("Small"), 8), (marca!("Medium"), 14), (marca!("Large"), 24)];
impl Default for Rolagem {
    fn default() -> Self {
        Rolagem { ligada: true, largura: 1, vao: 8, contorno: true }
    }
}
impl Rolagem {
    pub fn ler() -> Rolagem {
        let d = Rolagem::default();
        let Some(p) = Preferencias::abrir("Rolagem") else { return d };
        let sim = |n: &str, d: bool| p.numero(n).map_or(d, |v| v != 0);
        Rolagem {
            ligada: sim("Ligada", d.ligada),
            largura: p.numero("Largura").map_or(d.largura, |v| (v as usize).min(LARGURAS.len() - 1)),
            vao: p.numero("Vao").map_or(d.vao, |v| v.min(64)),
            contorno: sim("Contorno", d.contorno),
        }
    }
    pub fn gravar(&self) {
        let Some(p) = Preferencias::abrir("Rolagem") else { return };
        for (n, v) in [("Ligada", self.ligada as u32), ("Largura", self.largura as u32), ("Vao", self.vao), ("Contorno", self.contorno as u32)] {
            p.gravar_numero(n, v);
        }
    }
}
/// A mensagem que avisa a barra de que algo mudou.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.rolagem")) });
    M.with(|m| *m)
}
pub fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), aviso(), WPARAM(0), LPARAM(0));
    }
}
