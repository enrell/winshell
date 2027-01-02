//! Como a barra é montada: que módulos aparecem, de que lado e em que ordem. Quem escolhe é o Ajustes; quem desenha é a barra.
//! Fica em `HKCU\Software\winshell\Barra`. Plugins são módulos com o nome `plugin:arquivo`.
use crate::tela::Preferencias;
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

/// Chave, nome e explicação dos módulos que já vêm prontos.
pub const MODULOS: [(&str, &str, &str); 10] = [
    ("menu", marca!("Launcher"), marca!("The button that opens search for everything")),
    ("areas", marca!("Workspaces"), marca!("One mark per workspace. Click to switch or scroll to step through")),
    ("aplicativo", marca!("Program name"), marca!("The program in use, in bold, like the macOS menu bar. Click for its options")),
    ("janela", marca!("Current window"), marca!("The name of what's in front. Click to see every open window")),
    ("programas", marca!("Programs"), marca!("Pinned and open programs, as icons")),
    ("relogio", marca!("Clock"), marca!("Time, date and notifications. Click to open the calendar")),
    ("uso", marca!("Processor and memory"), marca!("How much is in use, in one button. Click for the details")),
    ("bandeja", marca!("Tray"), marca!("Icons of programs running in the background")),
    ("copias", marca!("What you copied"), marca!("Clipboard history. Click to open; Win + V works too")),
    ("estado", marca!("Network, sound and battery"), marca!("Click to open the quick panel; scroll to change the volume")),
];
pub const PLUGIN: &str = "plugin:";
pub const ALTURAS: [(&str, u32); 3] = [(marca!("Thin"), 36), (marca!("Medium|height"), 44), (marca!("Tall"), 54)];

#[derive(Clone, Debug, PartialEq)]
pub struct Barra {
    /// Esquerda, meio e direita.
    pub lados: [Vec<String>; 3],
    pub altura: u32,
}
/// Como cada lado se chama no registro.
const CHAVES: [&str; 3] = ["Esquerda", "Meio", "Direita"];
pub const LADOS: [&str; 3] = [marca!("Left"), marca!("Center"), marca!("Right")];
impl Default for Barra {
    fn default() -> Self {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Barra { lados: [l(&["menu", "areas", "janela"]), l(&["relogio"]), l(&["bandeja", "copias", "uso", "estado"])], altura: 44 }
    }
}
/// Processador e memória já foram dois módulos: quem tinha um deles fica com o botão que junta os dois, no mesmo lugar.
fn de_texto(t: &str) -> Vec<String> {
    t.lines().map(|m| if matches!(m.trim(), "processador" | "memoria") { "uso" } else { m.trim() }).filter(|m| MODULOS.iter().any(|x| x.0 == *m) || m.strip_prefix(PLUGIN).is_some_and(|n| !n.is_empty())).map(Into::into).take(24).collect()
}
/// O jeito macOS tem a montagem dele: escolher um não desfaz a do outro.
fn chave(mac: bool) -> &'static str {
    if mac { "BarraMac" } else { "Barra" }
}
impl Barra {
    pub fn do_mac() -> Barra {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Barra { lados: [l(&["menu", "aplicativo"]), vec![], l(&["bandeja", "copias", "estado", "relogio"])], altura: 34 }
    }
    /// A do jeito em uso.
    pub fn ler() -> Barra {
        Barra::do_jeito(crate::rolagem::mac())
    }
    /// A que vem com o winshell, em cada jeito.
    pub fn original(mac: bool) -> Barra {
        if mac { Barra::do_mac() } else { Barra::default() }
    }
    pub fn do_jeito(mac: bool) -> Barra {
        let mut b = Barra::original(mac);
        let Some(p) = Preferencias::abrir(chave(mac)) else { return b };
        for (i, n) in CHAVES.iter().enumerate() {
            if let Some(t) = p.texto(n) {
                b.lados[i] = de_texto(&t);
            }
        }
        b.altura = p.numero("Altura").unwrap_or(b.altura).clamp(32, 64);
        b.limpar();
        b
    }
    pub fn gravar(&self) {
        let Some(p) = Preferencias::abrir(chave(crate::rolagem::mac())) else { return };
        for (i, n) in CHAVES.iter().enumerate() {
            p.gravar_texto(n, &self.lados[i].join("\n"));
        }
        p.gravar_numero("Altura", self.altura);
    }
    /// Cada módulo aparece uma vez só.
    fn limpar(&mut self) {
        let mut vistos: Vec<String> = vec![];
        for l in &mut self.lados {
            l.retain(|m| {
                let novo = !vistos.contains(m);
                if novo {
                    vistos.push(m.clone());
                }
                novo
            });
        }
    }
    pub fn onde(&self, m: &str) -> Option<(usize, usize)> {
        self.lados.iter().enumerate().find_map(|(l, v)| Some((l, v.iter().position(|x| x == m)?)))
    }
    pub fn tem(&self, m: &str) -> bool {
        self.onde(m).is_some()
    }
    /// Põe no fim de um lado, ou tira da barra.
    pub fn por(&mut self, m: &str, lado: Option<usize>) {
        for l in &mut self.lados {
            l.retain(|x| x != m);
        }
        if let Some(l) = lado {
            self.lados[l].push(m.into());
        }
    }
    /// Uma casa para a esquerda (-1) ou direita (1), sem mudar de lado.
    pub fn andar(&mut self, m: &str, passo: i32) {
        if let Some((l, i)) = self.onde(m) {
            let j = (i as i32 + passo).clamp(0, self.lados[l].len() as i32 - 1) as usize;
            self.lados[l].swap(i, j);
        }
    }
    pub fn plugins(&self) -> Vec<String> {
        self.lados.iter().flatten().filter_map(|m| m.strip_prefix(PLUGIN)).map(Into::into).collect()
    }
}

/// A mensagem que avisa a barra de que a montagem mudou.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.barra")) });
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
    fn montagem() {
        let mut b = Barra::default();
        assert_eq!(b.onde("janela"), Some((0, 2)));
        b.andar("janela", -1);
        assert_eq!(b.onde("janela"), Some((0, 1)));
        b.andar("menu", -1);
        assert_eq!(b.onde("menu"), Some((0, 0)));
        b.por("janela", Some(2));
        assert_eq!(b.lados[2].last().unwrap(), "janela");
        b.por("janela", None);
        assert!(!b.tem("janela"));
        b.andar("janela", 1);
        b.por("plugin:clima", Some(1));
        assert_eq!(b.plugins(), ["clima"]);
        b.lados[0].push("relogio".into());
        b.limpar();
        assert_eq!(b.onde("relogio").unwrap().0, 0);
        assert_eq!(b.lados[1], ["plugin:clima"]);
    }
    #[test]
    fn texto() {
        assert_eq!(de_texto("menu\nnada\n plugin:x \nplugin:\n"), ["menu", "plugin:x"]);
        let mut b = Barra { lados: [de_texto("menu"), de_texto("memoria"), de_texto("copias\nprocessador\nestado")], altura: 44 };
        b.limpar();
        assert_eq!(b.lados, [vec!["menu"], vec!["uso"], vec!["copias", "estado"]]);
    }
}
