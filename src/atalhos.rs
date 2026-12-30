//! Atalhos de teclado do winshell: quais existem, quais são seus e quais combinações não podem ser usadas.
//! Quem escolhe é o Ajustes; quem escuta é a barra. Ficam em `HKCU\Software\winshell\Atalhos`.
use crate::tela::Preferencias;
use windows::{
    core::*,
    Win32::{Foundation::*, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*},
};

/// Teclas apertadas juntas. `tecla` é o código do Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub tecla: u8,
}
/// Print Screen: a única tecla sozinha, fora F13 a F24, que não faz falta em programa nenhum.
pub const IMPRIMIR: u8 = 0x2C;
pub const ESPACO: u8 = 0x20;
pub const CTRL_DIREITO: u8 = 0xA3;
pub const ALT_DIREITO: u8 = 0xA5;
impl Combo {
    pub const fn win(tecla: u8) -> Combo {
        Combo { win: true, ctrl: false, alt: false, shift: false, tecla }
    }
    pub const fn sozinha(tecla: u8) -> Combo {
        Combo { win: false, ..Combo::win(tecla) }
    }
    fn mods(self) -> u8 {
        self.alt as u8 | (self.ctrl as u8) << 1 | (self.shift as u8) << 2 | (self.win as u8) << 3
    }
    /// Os mesmos números que `RegisterHotKey` usa.
    pub fn marcas(self) -> HOT_KEY_MODIFIERS {
        HOT_KEY_MODIFIERS(self.mods() as u32) | MOD_NOREPEAT
    }
    fn escrever(self) -> String {
        format!("{} {}", self.mods(), self.tecla)
    }
    fn de_texto(t: &str) -> Option<Combo> {
        let (m, k) = t.trim().split_once(' ')?;
        let m: u8 = m.parse().ok().filter(|m| *m < 16)?;
        Some(Combo { alt: m & 1 != 0, ctrl: m & 2 != 0, shift: m & 4 != 0, win: m & 8 != 0, tecla: k.parse().ok()? })
    }
    fn ler(t: &str) -> Option<Combo> {
        Combo::de_texto(t).filter(|c| c.serve().is_ok())
    }
    /// Uma tecla que, tocada sozinha, não faz nada nos programas. Só as da direita: as da esquerda se apertam e se largam o tempo todo.
    /// Vale apenas onde `Fixo::aceita_toque` deixa, porque quem percebe um toque é o gancho da barra.
    pub fn toque(self) -> bool {
        self.mods() == 0 && matches!(self.tecla, CTRL_DIREITO | ALT_DIREITO)
    }
    /// "Win", "Shift", "E": uma para cada tecla.
    pub fn partes(self) -> Vec<String> {
        let mut v: Vec<String> = [(self.win, "Win"), (self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")].iter().filter(|x| x.0).map(|x| x.1.into()).collect();
        v.push(nome_da_tecla(self.tecla));
        v
    }
    pub fn nome(self) -> String {
        self.partes().join(" + ")
    }
    /// Dá para usar? Se não, diz por quê.
    pub fn serve(self) -> std::result::Result<(), &'static str> {
        let k = self.tecla;
        let funcao = (0x70..=0x87).contains(&k);
        if modificador(k) || matches!(k, 0 | 0xFF | 0xE5 | 0xE7) || k < 8 {
            return Err(t!("The main key is missing."));
        }
        if self.win {
            return match k {
                0x4C if !self.ctrl && !self.alt && !self.shift => Err(t!("Win + L locks the PC, and Windows won't give it up.")),
                0x31..=0x39 if !self.ctrl && !self.alt => Err(t!("Win plus a number already belongs to winshell.")),
                _ => Ok(()),
            };
        }
        if k == 0x2E && self.ctrl && self.alt {
            return Err(t!("Ctrl + Alt + Del belongs to Windows."));
        }
        if matches!(k, 0x09 | 0x1B) {
            return Err(t!("Windows uses Tab and Esc to switch windows."));
        }
        if k == 0x73 && !self.shift && self.ctrl != self.alt {
            return Err(t!("That one closes windows in almost every program."));
        }
        match (self.ctrl, self.alt, self.shift) {
            (false, false, false) if k == IMPRIMIR || k >= 0x7C && funcao => Ok(()),
            (false, false, _) => Err(t!("Add Win, Ctrl or Alt, or the key would stop working in your programs.")),
            // Quase só programas de escrever código usam esta, para completar palavras.
            (true, false, false) if k == ESPACO => Ok(()),
            (true, false, false) | (false, true, false) if !funcao => Err(t!("Many programs use that one. Add another key: Shift, Alt or Win.")),
            _ => Ok(()),
        }
    }
    /// No teclado brasileiro, Ctrl + Alt é o AltGr: `Q` escreve "/". Tomar essa combinação impediria de digitar.
    pub fn escreve(self) -> Option<char> {
        if self.win || !(self.ctrl && self.alt) {
            return None;
        }
        let mut t = [0u8; 256];
        for k in [VK_CONTROL, VK_MENU, VK_LCONTROL, VK_RMENU] {
            t[k.0 as usize] = 0x80;
        }
        if self.shift {
            t[VK_SHIFT.0 as usize] = 0x80;
        }
        let mut b = [0u16; 8];
        // SAFETY: os dois espaços têm o tamanho informado. A marca 4 não mexe nos acentos pendentes do teclado.
        let n = unsafe { ToUnicode(self.tecla as u32, MapVirtualKeyW(self.tecla as u32, MAPVK_VK_TO_VSC), Some(&t), &mut b, 4) };
        if n == 0 {
            return None;
        }
        char::from_u32(b[0] as u32).filter(|c| !c.is_control())
    }
}
pub fn modificador(k: u8) -> bool {
    matches!(k, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}
pub fn nome_da_tecla(k: u8) -> String {
    let n = match k {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "Caps Lock",
        0x1B => "Esc",
        0x20 => t!("Space"),
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2C => "Print Screen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5D => "Menu",
        0x90 => "Num Lock",
        0x91 => "Scroll Lock",
        CTRL_DIREITO => t!("Right Ctrl"),
        ALT_DIREITO => t!("Right Alt"),
        0xAD => t!("Mute|key"),
        0xAE => t!("Volume −"),
        0xAF => t!("Volume +"),
        0xB0 => t!("Next track"),
        0xB1 => t!("Previous track"),
        0xB2 => t!("Stop"),
        0xB3 => t!("Play"),
        _ => "",
    };
    if !n.is_empty() {
        return n.into();
    }
    match k {
        0x30..=0x39 | 0x41..=0x5A => return (k as char).into(),
        0x60..=0x69 => return tf!("Num {}"; k - 0x60),
        0x70..=0x87 => return format!("F{}", k - 0x6F),
        _ => {}
    }
    let c = unsafe { MapVirtualKeyW(k as u32, MAPVK_VK_TO_CHAR) } & 0xFFFF;
    match char::from_u32(c).filter(|c| !c.is_control()) {
        Some(c) => c.to_uppercase().collect(),
        None => tf!("Key {k}", k),
    }
}
/// O que o Windows faz com essa combinação, quando é conhecida: ao escolhê-la, passa a ser sua.
pub fn no_windows(c: Combo) -> Option<&'static str> {
    if c == Combo::sozinha(IMPRIMIR) {
        return Some(t!("captures part of the screen"));
    }
    if !c.win || c.ctrl || c.alt {
        return None;
    }
    Some(match (c.shift, c.tecla) {
        (true, 0x53) => t!("captures part of the screen"),
        (true, _) => return None,
        (_, k) => match k {
            IMPRIMIR => t!("saves a picture of the screen"),
            0x41 => t!("opens quick settings"),
            0x43 => t!("opens Copilot"),
            0x46 => t!("opens the Feedback Hub"),
            0x44 => t!("shows the desktop"),
            0x47 => t!("opens the Game Bar"),
            0x48 => t!("starts voice typing"),
            0x49 => t!("opens Windows Settings"),
            0x4B => t!("opens screen casting"),
            0x4D => t!("minimizes everything"),
            0x4E => t!("opens notifications"),
            0x4F => t!("locks screen rotation on tablets"),
            0x50 => t!("chooses how to use a second monitor"),
            0x51 | 0x53 => t!("opens search"),
            0x52 => t!("opens the Run box"),
            0x55 => t!("opens accessibility settings"),
            0x56 => t!("opens clipboard history"),
            0x57 => t!("opens widgets"),
            0x58 => t!("opens the admin menu"),
            0x5A => t!("opens window snapping"),
            0x09 => t!("shows open windows"),
            0x25..=0x28 => t!("snaps the window to a side"),
            _ => return None,
        },
    })
}

/// O que o winshell já sabe fazer. A ordem vale para `Atalhos::fixos`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixo {
    Arquivos,
    Barra,
    Bandeja,
    Ajustes,
    Tarefas,
    Notas,
    Rapido,
    Avisos,
    FecharJanela,
    Copias,
    Todas,
    Capturar,
    CapturarTecla,
    CapturarTela,
    /// Vale enquanto as teclas estão apertadas, e só com a voz ligada nos Ajustes.
    Ditar,
    /// Um toque começa e outro acaba, também só com a voz ligada.
    DitarToque,
    // Daqui em diante, as janelas que o winshell arruma.
    Rolaveis,
    Esquerda,
    Direita,
    Acima,
    Abaixo,
    LevarEsquerda,
    LevarDireita,
    LevarAcima,
    LevarAbaixo,
    AreaAcima,
    AreaAbaixo,
    LevarAreaAcima,
    LevarAreaAbaixo,
    MaisEstreita,
    MaisLarga,
    MaisBaixa,
    MaisAlta,
    Largura,
    Encher,
    Centro,
    Juntar,
    Flutuar,
}
/// Uma lógica só: Win e uma tecla de direção (setas, Page Up e Down, números) vai até lá; com Shift, leva a janela junto; com Ctrl, muda o tamanho. Win e
/// uma letra faz uma coisa. Onde o Windows já tinha uma letra para o mesmo assunto, ela continua a mesma.
const FIXOS: [(Fixo, &str, &str, Option<Combo>); 38] = {
    use Fixo::*;
    const fn win(k: u8) -> Option<Combo> {
        Some(Combo::win(k))
    }
    const fn shift(k: u8) -> Option<Combo> {
        Some(Combo { shift: true, ..Combo::win(k) })
    }
    const fn ctrl(k: u8) -> Option<Combo> {
        Some(Combo { ctrl: true, ..Combo::win(k) })
    }
    [
        (Arquivos, "Arquivos", marca!("Open files"), win(b'E')),
        (Barra, "Barra", marca!("Move the keyboard to the bar"), win(b'T')),
        (Bandeja, "Bandeja", marca!("Open the tray"), win(b'B')),
        (Ajustes, "Ajustes", marca!("Open Settings"), win(b'I')),
        (Tarefas, "Tarefas", marca!("Open the task manager"), None),
        (Notas, "Notas", marca!("Open the notepad"), None),
        (Rapido, "Rapido", marca!("Open the quick panel"), win(b'A')),
        (Avisos, "Avisos", marca!("Open the calendar and notifications"), win(b'N')),
        (FecharJanela, "FecharJanela", marca!("Close the window"), win(b'W')),
        (Copias, "Copias", marca!("See what you copied"), win(b'V')),
        (Todas, "Todas", marca!("See every window at once"), win(0x09)),
        (Capturar, "Capturar", marca!("Capture part of the screen"), shift(b'S')),
        (CapturarTecla, "CapturarTecla", marca!("Capture part of the screen, second shortcut"), Some(Combo::sozinha(IMPRIMIR))),
        (CapturarTela, "CapturarTela", marca!("Capture the whole screen"), win(IMPRIMIR)),
        (Ditar, "Ditar", marca!("Hold to speak"), Some(Combo { ctrl: true, ..Combo::sozinha(ESPACO) })),
        (DitarToque, "DitarToque", marca!("Tap to speak"), Some(Combo::sozinha(ALT_DIREITO))),
        (Rolaveis, "Rolaveis", marca!("Let the windows float, or go back"), win(b'O')),
        (Esquerda, "Esquerda", marca!("Window to the left"), win(0x25)),
        (Direita, "Direita", marca!("Window to the right"), win(0x27)),
        (Acima, "Acima", marca!("Window or workspace above"), win(0x26)),
        (Abaixo, "Abaixo", marca!("Window or workspace below"), win(0x28)),
        (LevarEsquerda, "LevarEsquerda", marca!("Move left"), shift(0x25)),
        (LevarDireita, "LevarDireita", marca!("Move right"), shift(0x27)),
        (LevarAcima, "LevarAcima", marca!("Move up"), shift(0x26)),
        (LevarAbaixo, "LevarAbaixo", marca!("Move down"), shift(0x28)),
        (AreaAcima, "AreaAcima", marca!("Workspace above"), win(0x21)),
        (AreaAbaixo, "AreaAbaixo", marca!("Workspace below"), win(0x22)),
        (LevarAreaAcima, "LevarAreaAcima", marca!("Move the column to the workspace above"), shift(0x21)),
        (LevarAreaAbaixo, "LevarAreaAbaixo", marca!("Move the column to the workspace below"), shift(0x22)),
        (MaisEstreita, "MaisEstreita", marca!("Narrower"), ctrl(0x25)),
        (MaisLarga, "MaisLarga", marca!("Wider"), ctrl(0x27)),
        (MaisBaixa, "MaisBaixa", marca!("Shorter"), ctrl(0x28)),
        (MaisAlta, "MaisAlta", marca!("Taller"), ctrl(0x26)),
        (Largura, "Largura", marca!("Cycle through preset widths"), ctrl(b'R')),
        (Encher, "Encher", marca!("Fill the screen"), win(b'F')),
        (Centro, "Centro", marca!("Center it"), win(b'C')),
        (Juntar, "Juntar", marca!("Stack to the left, or take off the stack"), win(b'J')),
        (Flutuar, "Flutuar", marca!("Lift out of the strip, or put back"), win(b'S')),
    ]
};
impl Fixo {
    /// Os primeiros valem sempre; os outros, só quando o winshell arruma as janelas (menos o que as solta).
    pub const GERAIS: usize = 16;
    pub const TODOS: [Fixo; 38] = {
        let mut t = [Fixo::Arquivos; 38];
        let mut i = 0;
        while i < 38 {
            t[i] = FIXOS[i].0;
            i += 1;
        }
        t
    };
    pub fn da_rolagem(self) -> bool {
        self as usize > Fixo::Rolaveis as usize
    }
    /// Pode ser uma tecla só, tocada sozinha (veja `Combo::toque`).
    pub fn aceita_toque(self) -> bool {
        self == Fixo::DitarToque
    }
    pub fn chave(self) -> &'static str {
        FIXOS[self as usize].1
    }
    pub fn nome(self) -> &'static str {
        t!(FIXOS[self as usize].2)
    }
    pub fn padrao(self) -> Option<Combo> {
        FIXOS[self as usize].3
    }
}
/// Um atalho seu: abre um programa, um arquivo ou uma pasta.
#[derive(Clone, Debug, PartialEq)]
pub struct Meu {
    pub combo: Option<Combo>,
    pub alvo: String,
}
impl Meu {
    pub fn nome(&self) -> String {
        let p = std::path::Path::new(&self.alvo);
        p.file_stem().filter(|_| !p.is_dir()).or(p.file_name()).map_or_else(|| self.alvo.clone(), |n| n.to_string_lossy().into_owned())
    }
}
pub const MAXIMO: usize = 40;
#[derive(Clone, Debug, PartialEq)]
pub struct Atalhos {
    /// A tecla Windows sozinha abre o nosso menu.
    pub menu: bool,
    /// Win + 1 a 9.
    pub numeros: bool,
    pub fixos: [Option<Combo>; 38],
    pub meus: Vec<Meu>,
}
impl Default for Atalhos {
    fn default() -> Self {
        Atalhos { menu: true, numeros: true, fixos: Fixo::TODOS.map(Fixo::padrao), meus: vec![] }
    }
}
impl Atalhos {
    pub fn ler() -> Atalhos {
        let mut a = Atalhos::default();
        let Some(p) = Preferencias::abrir("Atalhos") else { return a };
        a.menu = p.numero("Menu") != Some(0);
        a.numeros = p.numero("Numeros") != Some(0);
        for f in Fixo::TODOS {
            if let Some(t) = p.texto(f.chave()) {
                a.fixos[f as usize] = Combo::de_texto(&t).filter(|c| c.serve().is_ok() || f.aceita_toque() && c.toque());
            }
        }
        a.meus = p.texto("Meus").map(|t| de_texto(&t)).unwrap_or_default();
        a
    }
    pub fn gravar(&self) {
        let Some(p) = Preferencias::abrir("Atalhos") else { return };
        p.gravar_numero("Menu", self.menu as u32);
        p.gravar_numero("Numeros", self.numeros as u32);
        for f in Fixo::TODOS {
            let c = self.fixos[f as usize];
            // Só o que você mudou é gravado: um padrão novo, no futuro, ainda chega a quem não mexeu.
            if c == f.padrao() {
                p.apagar(f.chave());
            } else {
                p.gravar_texto(f.chave(), &c.map(Combo::escrever).unwrap_or_default());
            }
        }
        p.gravar_texto("Meus", &para_texto(&self.meus));
    }
    /// Quem já usa essa combinação.
    pub fn dono(&self, c: Combo) -> Option<String> {
        let f = Fixo::TODOS.into_iter().find(|f| self.fixos[*f as usize] == Some(c)).map(|f| f.nome().to_string());
        f.or_else(|| self.meus.iter().find(|m| m.combo == Some(c)).map(Meu::nome))
    }
}
fn para_texto(v: &[Meu]) -> String {
    v.iter().take(MAXIMO).map(|m| format!("{}|{}", m.combo.map(Combo::escrever).unwrap_or_default(), m.alvo)).collect::<Vec<_>>().join("\n")
}
fn de_texto(t: &str) -> Vec<Meu> {
    t.lines().filter_map(|l| l.split_once('|')).filter(|(_, a)| !a.trim().is_empty()).map(|(c, a)| Meu { combo: Combo::ler(c), alvo: a.into() }).take(MAXIMO).collect()
}

/// A mensagem que avisa a barra de que algo mudou.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.atalhos")) });
    M.with(|m| *m)
}
pub fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), aviso(), WPARAM(0), LPARAM(0));
    }
}
/// Outro programa já tomou essa combinação? Só dá para saber sem a tecla Windows: pega por um instante e solta.
pub fn ocupada(c: Combo) -> bool {
    if c.win || c.tecla == IMPRIMIR || c.toque() {
        return false;
    }
    unsafe {
        const N: i32 = 0x3A11;
        if RegisterHotKey(None, N, c.marcas(), c.tecla as u32).is_err() {
            return true;
        }
        let _ = UnregisterHotKey(None, N);
        false
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn c(m: &str, k: u8) -> Combo {
        Combo { win: m.contains('w'), ctrl: m.contains('c'), alt: m.contains('a'), shift: m.contains('s'), tecla: k }
    }
    #[test]
    fn vai_e_volta() {
        for x in [c("w", b'E'), c("cas", 0x70), c("ws", b'9' + 40), c("cs", b'K')] {
            assert_eq!(Combo::ler(&x.escrever()), Some(x));
        }
        for t in ["", "8", "99 65", "8 300", "0 65", "x y", "8 76"] {
            assert_eq!(Combo::ler(t), None, "{t}");
        }
        assert_eq!(c("wcs", b'E').nome(), "Win + Ctrl + Shift + E");
        assert_eq!(c("c", 0x74).nome(), "Ctrl + F5");
    }
    #[test]
    fn uma_tecla_sozinha() {
        let alt = Combo::sozinha(ALT_DIREITO);
        assert!(alt.toque() && Combo::sozinha(CTRL_DIREITO).toque());
        assert_eq!(alt.nome(), "Alt direito");
        // Só no lugar que a aceita: um atalho comum nunca fica com ela, nem vindo do registro.
        assert!(alt.serve().is_err() && Combo::ler(&alt.escrever()).is_none());
        assert_eq!(Combo::de_texto(&alt.escrever()), Some(alt));
        assert_eq!(Fixo::TODOS.into_iter().filter(|f| f.aceita_toque()).collect::<Vec<_>>(), [Fixo::DitarToque]);
        // As da esquerda, e as da direita com companhia, não.
        for x in [c("", 0xA4), c("", 0xA2), c("", 0xA1), c("", 0x5C), c("s", ALT_DIREITO), c("", b'A')] {
            assert!(!x.toque(), "{x:?}");
        }
        for f in Fixo::TODOS {
            assert!(f.padrao().is_none_or(|p| p.serve().is_ok() || f.aceita_toque() && p.toque()), "{f:?}");
        }
    }
    #[test]
    fn o_que_nao_pode() {
        for x in [c("", b'A'), c("s", b'A'), c("c", b'C'), c("a", b'F'), c("a", 0x73), c("w", b'L'), c("w", b'1'), c("ws", b'3'), c("ca", 0x2E), c("a", 0x09), c("w", 0x5B), c("cs", 0x1B), c("a", 0x20), c("s", 0x20)] {
            assert!(x.serve().is_err(), "{x:?}");
        }
        for x in [c("w", b'Y'), c("ca", b'T'), c("cs", b'M'), c("a", 0x70), c("", 0x7C), c("wc", b'1'), c("as", 0x25), c("c", 0x20)] {
            assert!(x.serve().is_ok(), "{x:?}");
        }
    }
    #[test]
    fn meus_no_texto() {
        let v = vec![Meu { combo: Some(c("w", b'Y')), alvo: r"C:\a|b\x.exe".into() }, Meu { combo: None, alvo: r"C:\Pasta".into() }];
        assert_eq!(de_texto(&para_texto(&v)), v);
        assert!(de_texto("lixo\n8 89|\n").is_empty());
        assert_eq!(v[0].nome(), "x");
    }
    #[test]
    fn donos() {
        let mut a = Atalhos::default();
        assert_eq!(a.dono(c("w", b'E')).as_deref(), Some("Abrir os arquivos"));
        a.meus.push(Meu { combo: Some(c("cs", b'M')), alvo: r"C:\m\Mapa.exe".into() });
        assert_eq!(a.dono(c("cs", b'M')).as_deref(), Some("Mapa"));
        assert_eq!(a.dono(c("cs", b'N')), None);
    }
}
