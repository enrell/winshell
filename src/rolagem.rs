//! O jeito de usar as janelas. São quatro: roláveis (colunas numa faixa que rola, e abrir uma nunca encolhe as outras), lado a
//! lado (a tela dividida entre todas), macOS (soltas, com Dock e barra de menus) e soltas como no Windows. Quem escolhe é o
//! Ajustes; quem arruma é a barra. Fica em `HKCU\Software\winshell\Rolagem`.
use crate::tela::Preferencias;
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

/// O número é o que fica no registro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modo {
    Soltas = 0,
    #[default]
    Rolar = 1,
    Lado = 2,
    Mac = 3,
}
impl Modo {
    /// Na ordem em que aparecem nos Ajustes.
    pub const TODOS: [Modo; 4] = [Modo::Rolar, Modo::Lado, Modo::Mac, Modo::Soltas];
    pub fn de(n: u32) -> Option<Modo> {
        Modo::TODOS.into_iter().find(|m| *m as u32 == n)
    }
    pub fn nome(self) -> &'static str {
        match self {
            Modo::Soltas => t!("Floating"),
            Modo::Rolar => t!("Scrolling"),
            Modo::Lado => t!("Tiling"),
            Modo::Mac => "macOS",
        }
    }
    /// O winshell põe cada janela no lugar dela.
    pub fn arruma(self) -> bool {
        matches!(self, Modo::Rolar | Modo::Lado)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rolagem {
    pub modo: Modo,
    /// Para onde o atalho volta quando as janelas estão soltas.
    pub ultimo: Modo,
    /// Parte da tela que uma janela nova ocupa, em `LARGURAS`.
    pub largura: usize,
    /// Espaço entre as janelas, em pixels lógicos.
    pub vao: u32,
    /// Contorno com a cor de destaque na janela em uso.
    pub contorno: bool,
    /// Passar o ponteiro por cima de uma janela já a põe em uso.
    pub foco_mouse: bool,
    pub dock: Dock,
}
/// O Dock do jeito macOS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    /// Lado do ícone, em pixels lógicos.
    pub lado: u32,
    /// Os ícones crescem perto do ponteiro.
    pub amplia: bool,
    pub esconde: bool,
}
pub const LARGURAS: [(&str, f32); 4] = [(marca!("One third"), 1.0 / 3.0), (marca!("Half"), 0.5), (marca!("Two thirds"), 2.0 / 3.0), (marca!("Full"), 1.0)];
pub const VAOS: [(&str, u32); 4] = [(marca!("None"), 0), (marca!("Small"), 8), (marca!("Medium"), 14), (marca!("Large"), 24)];
pub const LADOS: [(&str, u32); 3] = [(marca!("Small"), 40), (marca!("Medium"), 50), (marca!("Large"), 64)];
impl Default for Rolagem {
    fn default() -> Self {
        Rolagem { modo: Modo::Rolar, ultimo: Modo::Rolar, largura: 1, vao: 8, contorno: true, foco_mouse: true, dock: Dock { lado: 50, amplia: true, esconde: false } }
    }
}
/// O modo gravado, ou a escolha de ligado e desligado das versões que só tinham as roláveis.
fn modo(novo: Option<u32>, ligada: Option<u32>) -> Modo {
    novo.and_then(Modo::de).unwrap_or(if ligada == Some(0) { Modo::Soltas } else { Modo::Rolar })
}
impl Rolagem {
    pub fn ler() -> Rolagem {
        let d = Rolagem::default();
        let Some(p) = Preferencias::abrir("Rolagem") else { return d };
        let sim = |n: &str, d: bool| p.numero(n).map_or(d, |v| v != 0);
        Rolagem {
            modo: modo(p.numero("Modo"), p.numero("Ligada")),
            ultimo: p.numero("Ultimo").and_then(Modo::de).filter(|m| *m != Modo::Soltas).unwrap_or(d.ultimo),
            largura: p.numero("Largura").map_or(d.largura, |v| (v as usize).min(LARGURAS.len() - 1)),
            vao: p.numero("Vao").map_or(d.vao, |v| v.min(64)),
            contorno: sim("Contorno", d.contorno),
            foco_mouse: sim("FocoMouse", d.foco_mouse),
            dock: Dock { lado: p.numero("DockLado").map_or(d.dock.lado, |v| v.clamp(32, 80)), amplia: sim("DockAmplia", d.dock.amplia), esconde: sim("DockEsconde", d.dock.esconde) },
        }
    }
    pub fn gravar(&self) {
        let Some(p) = Preferencias::abrir("Rolagem") else { return };
        for (n, v) in [
            ("Modo", self.modo as u32),
            ("Ultimo", self.ultimo as u32),
            // Uma versão antiga ainda entende esta.
            ("Ligada", (self.modo == Modo::Rolar) as u32),
            ("Largura", self.largura as u32),
            ("Vao", self.vao),
            ("Contorno", self.contorno as u32),
            ("FocoMouse", self.foco_mouse as u32),
            ("DockLado", self.dock.lado),
            ("DockAmplia", self.dock.amplia as u32),
            ("DockEsconde", self.dock.esconde as u32),
        ] {
            p.gravar_numero(n, v);
        }
    }
    pub fn escolher(&mut self, m: Modo) {
        self.modo = m;
        if m != Modo::Soltas {
            self.ultimo = m;
        }
    }
    /// O atalho: solta as janelas, ou volta ao jeito de antes.
    pub fn alternar(&mut self) {
        self.escolher(if self.modo == Modo::Soltas { self.ultimo } else { Modo::Soltas });
    }
}
/// Pergunta curta, para quem não precisa do resto.
pub fn mac() -> bool {
    Preferencias::abrir("Rolagem").and_then(|p| p.numero("Modo")) == Some(Modo::Mac as u32)
}
/// A mensagem que avisa a barra e os programas de que algo mudou.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.rolagem")) });
    M.with(|m| *m)
}
pub fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), aviso(), WPARAM(0), LPARAM(0));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn quem_ja_usava_continua_igual() {
        assert_eq!(modo(None, None), Modo::Rolar);
        assert_eq!(modo(None, Some(1)), Modo::Rolar);
        assert_eq!(modo(None, Some(0)), Modo::Soltas);
        assert_eq!(modo(Some(2), Some(0)), Modo::Lado);
        assert_eq!(modo(Some(99), None), Modo::Rolar);
    }
    #[test]
    fn o_atalho_volta_ao_de_antes() {
        let mut r = Rolagem::default();
        r.escolher(Modo::Mac);
        r.alternar();
        assert_eq!(r.modo, Modo::Soltas);
        r.alternar();
        assert_eq!(r.modo, Modo::Mac);
    }
}
