//! Win e o botão esquerdo movem a janela por qualquer ponto dela. O gancho do mouse só existe enquanto a tecla Windows está apertada ou
//! uma janela está na mão: no resto do tempo o mouse não passa por aqui. Quem encaixa ou arruma a janela solta é a central, avisada como
//! quando você a arrasta pelo título.
//! Com uma janela de administrador na frente o gancho não é chamado, nem para o botão que sobe. Por isso ela só vem para a frente no fim, e
//! qualquer outra que apareça ali no meio acaba com o arrasto.
//! `unsafe` aqui: um gancho do sistema, que vive na mesma linha do gancho do teclado e nunca espera por outra janela.
use super::{mover, rolar::Caixa, teclado, vigia};
use std::cell::Cell;
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winshell::copias::porteiro::MARCA;

/// Quanto o ponteiro anda antes de valer como arrasto: um clique só traz a janela para a frente.
const FOLGA: i32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Fase {
    #[default]
    Livre,
    /// Apertou em cima da janela e ainda não andou.
    Apertou,
    /// Estava maximizada e ainda não voltou ao tamanho dela.
    Voltando,
    Levando,
    /// O arrasto acabou antes do botão: falta engolir a subida dele.
    Largada,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mao {
    fase: Fase,
    h: isize,
    /// Onde o botão desceu.
    de: (i32, i32),
    /// Do canto da janela até o ponteiro.
    pega: (i32, i32),
    administrador: bool,
}
/// Uma janela que dá para levar.
#[derive(Clone, Copy, Debug)]
struct Alvo {
    h: isize,
    canto: (i32, i32),
    administrador: bool,
}
/// O que o arrasto pergunta ao Windows e o que manda fazer. Nos testes, quem responde é um Windows de mentira.
trait Fora {
    fn sob(&self, p: (i32, i32)) -> Option<Alvo>;
    fn existe(&self, h: isize) -> bool;
    fn maximizada(&self, h: isize) -> bool;
    /// A janela inteira, como está e como seria sem estar maximizada.
    fn tamanhos(&self, h: isize) -> Option<(Caixa, Caixa)>;
    fn restaurar(&mut self, h: isize);
    fn levar(&mut self, h: isize, x: i32, y: i32);
    fn avisar(&mut self, o: usize, h: isize);
}
struct Windows;
impl Fora for Windows {
    fn sob(&self, p: (i32, i32)) -> Option<Alvo> {
        let h = mover::sob(p);
        let r = mover::inteira(h).filter(|_| mover::arrastavel(h))?;
        Some(Alvo { h, canto: (r.x, r.y), administrador: mover::de_administrador(h) })
    }
    fn existe(&self, h: isize) -> bool {
        mover::existe(h)
    }
    fn maximizada(&self, h: isize) -> bool {
        mover::maximizada(h)
    }
    fn tamanhos(&self, h: isize) -> Option<(Caixa, Caixa)> {
        Some((mover::inteira(h)?, mover::normal(h)?))
    }
    fn restaurar(&mut self, h: isize) {
        mover::restaurar(h);
    }
    fn levar(&mut self, h: isize, x: i32, y: i32) {
        mover::levar(h, x, y);
    }
    fn avisar(&mut self, o: usize, h: isize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(CENTRAL.get() as _)), vigia::AVISO, WPARAM(o), LPARAM(h));
        }
    }
}
thread_local! {
    static CENTRAL: Cell<isize> = const { Cell::new(0) };
    static GANCHO: Cell<isize> = const { Cell::new(0) };
    static MAO: Cell<Mao> = const { Cell::new(Mao { fase: Fase::Livre, h: 0, de: (0, 0), pega: (0, 0), administrador: false }) };
}

fn andou(de: (i32, i32), p: (i32, i32)) -> bool {
    (p.0 - de.0).abs().max((p.1 - de.1).abs()) >= FOLGA
}
/// Onde segurar uma maximizada que volta ao tamanho normal: na mesma proporção da largura, e sem o ponteiro sair dela.
fn pega_de_volta(cheia: Caixa, normal: Caixa, p: (i32, i32)) -> (i32, i32) {
    let x = (p.0 - cheia.x) as i64 * normal.l as i64 / cheia.l.max(1) as i64;
    (x as i32, (p.1 - cheia.y).clamp(0, (normal.a - 1).max(0)))
}
impl Mao {
    /// Algo no meio do caminho, como Esc, Win+L ou uma janela de administrador na frente: a janela fica onde está.
    fn largar(&mut self, f: &mut impl Fora) {
        if matches!(self.fase, Fase::Livre | Fase::Largada) {
            return;
        }
        if self.fase == Fase::Levando {
            f.avisar(vigia::SOLTOU, self.h);
        }
        *self = Mao { fase: Fase::Largada, ..Default::default() };
    }
    /// Devolve se a descida do botão é nossa.
    fn apertou(&mut self, f: &mut impl Fora, p: (i32, i32), win: bool) -> bool {
        // A subida anterior se perdeu, por exemplo na tela de bloqueio.
        self.largar(f);
        *self = Mao::default();
        let Some(a) = win.then(|| f.sob(p)).flatten() else { return false };
        *self = Mao { fase: Fase::Apertou, h: a.h, de: p, pega: (p.0 - a.canto.0, p.1 - a.canto.1), administrador: a.administrador };
        if !a.administrador {
            f.avisar(vigia::ERGUER, a.h);
        }
        true
    }
    fn moveu(&mut self, f: &mut impl Fora, p: (i32, i32)) {
        match self.fase {
            Fase::Livre | Fase::Largada => {}
            _ if !f.existe(self.h) => self.largar(f),
            Fase::Apertou if !andou(self.de, p) => {}
            Fase::Apertou if f.maximizada(self.h) => {
                if let Some((c, n)) = f.tamanhos(self.h) {
                    self.pega = pega_de_volta(c, n, self.de);
                }
                f.restaurar(self.h);
                self.fase = Fase::Voltando;
            }
            Fase::Voltando if f.maximizada(self.h) => {}
            Fase::Apertou | Fase::Voltando => {
                // A central lê o lugar de partida antes de a janela andar.
                f.avisar(vigia::PEGOU, self.h);
                self.fase = Fase::Levando;
            }
            Fase::Levando => f.levar(self.h, p.0 - self.pega.0, p.1 - self.pega.1),
        }
    }
    /// Devolve se a subida do botão é nossa. `visto`: o Windows vê o botão apertado. Então a descida dele passou, a nossa subida se perdeu antes, e esta tem
    /// de passar também.
    fn soltou(&mut self, f: &mut impl Fora, p: (i32, i32), visto: bool) -> bool {
        if visto {
            self.largar(f);
        }
        let m = std::mem::take(self);
        if m.fase == Fase::Levando {
            f.levar(m.h, p.0 - m.pega.0, p.1 - m.pega.1);
            f.avisar(vigia::SOLTOU, m.h);
        }
        if m.administrador {
            f.avisar(vigia::ERGUER, m.h);
        }
        m.fase != Fase::Livre && !visto
    }
}
fn apertada(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
fn win() -> bool {
    apertada(VK_LWIN) || apertada(VK_RWIN)
}
/// O Windows vê apertado o botão que faz as vezes do esquerdo. Com os dois trocados, é o outro que desce no mouse.
fn botao_visto() -> bool {
    apertada(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON })
}
/// A tecla Windows desceu. `novo`: não é a repetição de quem a segura.
pub fn ligar(central: isize, novo: bool) {
    CENTRAL.set(central);
    if novo {
        // O Windows tira em silêncio um gancho que demorou, e uma subida pode ter se perdido: cada aperto começa do zero.
        largar();
        desligar();
    }
    if GANCHO.get() == 0 {
        unsafe {
            if let Ok(g) = SetWindowsHookExW(WH_MOUSE_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0) {
                GANCHO.set(g.0 as isize);
            }
        }
    }
}
fn desligar() {
    let g = GANCHO.replace(0);
    if g != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(g as _));
        }
    }
}
fn com_a_mao<R>(f: impl FnOnce(&mut Mao) -> R) -> R {
    let mut m = MAO.get();
    let r = f(&mut m);
    MAO.set(m);
    r
}
/// Outra tecla no meio do caminho: a janela fica onde está.
pub fn largar() {
    com_a_mao(|m| m.largar(&mut Windows));
}
/// Outra janela foi para a frente. Se é de administrador, daqui em diante o gancho não vê nada, nem o botão subir.
pub fn frente(h: isize) {
    if !matches!(MAO.get().fase, Fase::Livre | Fase::Largada) && mover::de_administrador(h) {
        largar();
    }
}
unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 {
        let k = &*(l.0 as *const MSLLHOOKSTRUCT);
        if k.dwExtraInfo != MARCA {
            let p = (k.pt.x, k.pt.y);
            let engole = match w.0 as u32 {
                WM_LBUTTONDOWN => com_a_mao(|m| m.apertou(&mut Windows, p, win())),
                WM_LBUTTONUP => com_a_mao(|m| m.soltou(&mut Windows, p, botao_visto())),
                WM_MOUSEMOVE => {
                    com_a_mao(|m| m.moveu(&mut Windows, p));
                    false
                }
                _ => false,
            };
            if engole && w.0 as u32 == WM_LBUTTONDOWN {
                teclado::com_o_mouse();
            }
            if MAO.get().fase == Fase::Livre && !win() {
                desligar();
            }
            if engole {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, c, w, l)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn um_clique_tremido_nao_arrasta() {
        assert!(!andou((100, 100), (103, 97)));
        assert!(andou((100, 100), (104, 100)) && andou((100, 100), (100, 96)));
    }
    #[test]
    fn maximizada_volta_embaixo_do_ponteiro() {
        let (cheia, normal) = (Caixa { x: 0, y: 30, l: 2000, a: 1000 }, Caixa { x: 300, y: 200, l: 800, a: 600 });
        assert_eq!(pega_de_volta(cheia, normal, (1000, 50)), (400, 20));
        // Pega lá embaixo: o ponteiro continua dentro dela.
        assert_eq!(pega_de_volta(cheia, normal, (2000, 1000)), (800, 599));
        assert_eq!(pega_de_volta(Caixa::default(), Caixa::default(), (5, 5)), (0, 0));
    }

    const COMUM: isize = 1;
    const ADMIN: isize = 2;
    /// Um Windows de mentira com três janelas lado a lado, cada uma com 400 de largura: a 3 começa maximizada, sem cobrir ninguém.
    struct Tela {
        cantos: [(i32, i32); 4],
        cheia: [bool; 4],
        viva: [bool; 4],
        frente: isize,
        /// A que a central pensa que está na sua mão.
        pega: Option<isize>,
        avisos: Vec<(usize, isize)>,
        /// O botão está apertado de verdade.
        dedo: bool,
        /// Desde a última vez que o botão subiu sem o gancho saber, e sem aviso nenhum.
        cego: bool,
    }
    impl Fora for Tela {
        fn sob(&self, p: (i32, i32)) -> Option<Alvo> {
            let dentro = |h: &usize| self.viva[*h] && (0..400).contains(&(p.0 - self.cantos[*h].0)) && (0..300).contains(&(p.1 - self.cantos[*h].1));
            (1..4).find(dentro).map(|h| Alvo { h: h as isize, canto: self.cantos[h], administrador: h as isize == ADMIN })
        }
        fn existe(&self, h: isize) -> bool {
            self.viva[h as usize]
        }
        fn maximizada(&self, h: isize) -> bool {
            self.cheia[h as usize]
        }
        fn tamanhos(&self, h: isize) -> Option<(Caixa, Caixa)> {
            let (x, y) = self.cantos[h as usize];
            Some((Caixa { x, y, l: 400, a: 300 }, Caixa { x, y, l: 200, a: 150 }))
        }
        fn restaurar(&mut self, h: isize) {
            self.cheia[h as usize] = false;
        }
        fn levar(&mut self, h: isize, x: i32, y: i32) {
            assert_eq!(self.pega, Some(h), "a central não sabe que ela anda");
            assert!(self.dedo || self.cego, "a janela segue o ponteiro com o botão solto");
            self.cantos[h as usize] = (x, y);
        }
        fn avisar(&mut self, o: usize, h: isize) {
            match o {
                vigia::PEGOU => assert_eq!(self.pega.replace(h), None, "pegou duas sem soltar"),
                vigia::SOLTOU => assert_eq!(self.pega.take(), Some(h), "soltou o que não estava na mão"),
                _ => self.frente = h,
            }
            self.avisos.push((o, h));
        }
    }
    struct Mundo {
        m: Mao,
        t: Tela,
        p: (i32, i32),
        win: bool,
        /// O Windows vê o botão apertado.
        visto: bool,
        /// O gancho não é chamado, e ninguém avisa.
        mudo: bool,
    }
    impl Mundo {
        fn novo() -> Mundo {
            let cantos = [(0, 0), (0, 0), (400, 0), (800, 0)];
            let t = Tela { cantos, cheia: [false, false, false, true], viva: [true; 4], frente: COMUM, pega: None, avisos: vec![], dedo: false, cego: false };
            Mundo { m: Mao::default(), t, p: (0, 0), win: false, visto: false, mudo: false }
        }
        fn surdo(&self) -> bool {
            self.mudo || self.t.frente == ADMIN
        }
        /// Como `frente`: a mudança chega por outro caminho, mesmo com o gancho calado.
        fn para_a_frente(&mut self, h: isize) {
            self.t.frente = h;
            if h == ADMIN {
                self.m.largar(&mut self.t);
            }
        }
        /// O botão desce ou sobe. Devolve se os programas viram.
        fn botao(&mut self, desce: bool) -> bool {
            let antes = self.t.frente;
            self.t.dedo = desce;
            let engole = if self.surdo() {
                self.t.cego |= !desce && self.mudo;
                false
            } else if desce {
                self.t.cego = false;
                self.m.apertou(&mut self.t, self.p, self.win)
            } else {
                // A subida que chega vale até a última mexida: o botão acabou de sair do dedo.
                self.t.dedo = true;
                let e = self.m.soltou(&mut self.t, self.p, self.visto);
                self.t.dedo = false;
                e
            };
            assert!(desce || !engole || !self.visto, "engoliu a subida de um botão que o Windows vê apertado");
            if !engole {
                self.visto = desce;
            }
            if self.t.frente != antes {
                self.para_a_frente(self.t.frente);
            }
            !engole
        }
        fn vai(&mut self, p: (i32, i32)) {
            self.p = p;
            if !self.surdo() {
                self.m.moveu(&mut self.t, p);
            }
        }
        fn tecla_win(&mut self, desce: bool) {
            if desce && !self.win && !self.surdo() {
                self.m.largar(&mut self.t);
            }
            self.win = desce;
        }
    }
    #[test]
    fn leva_e_solta() {
        let mut m = Mundo::novo();
        m.p = (50, 60);
        m.tecla_win(true);
        assert!(!m.botao(true));
        m.vai((52, 61));
        assert_eq!(m.t.avisos, [(vigia::ERGUER, COMUM)]);
        m.vai((90, 60));
        m.vai((150, 90));
        // Soltar a tecla não solta a janela, e ela para onde o botão subiu.
        m.tecla_win(false);
        m.p = (160, 100);
        assert!(!m.botao(false) && m.m == Mao::default());
        assert_eq!((m.t.cantos[1], &m.t.avisos[1..]), ((110, 40), &[(vigia::PEGOU, COMUM), (vigia::SOLTOU, COMUM)][..]));
        // Sem a tecla, o clique é do programa.
        assert!(m.botao(true) && m.botao(false));
        // Maximizada: volta ao tamanho dela antes de andar, embaixo do ponteiro.
        m.p = (1000, 20);
        m.tecla_win(true);
        m.botao(true);
        m.vai((1000, 40));
        assert!(!m.t.cheia[3] && m.t.cantos[3] == (800, 0));
        m.vai((1000, 41));
        m.vai((1000, 50));
        assert_eq!(m.t.cantos[3], (900, 30));
        // Esc: fica onde está, e a subida ainda é nossa.
        m.m.largar(&mut m.t);
        m.vai((1500, 500));
        assert!(!m.botao(false) && m.t.cantos[3] == (900, 30) && m.t.pega.is_none());
    }
    /// Trazer para a frente uma janela de administrador cala o gancho: se isso fosse no aperto, a subida do botão se perderia e a janela grudaria no ponteiro.
    #[test]
    fn a_de_administrador_so_vem_para_a_frente_no_fim() {
        for anda in [false, true] {
            let mut m = Mundo::novo();
            m.p = (500, 60);
            m.tecla_win(true);
            assert!(!m.botao(true) && m.t.avisos.is_empty());
            if anda {
                m.vai((540, 60));
                m.vai((560, 80));
            }
            assert!(!m.botao(false));
            assert_eq!(m.t.avisos.last(), Some(&(vigia::ERGUER, ADMIN)));
            assert_eq!((m.t.cantos[2], m.t.pega), (if anda { (460, 20) } else { (400, 0) }, None));
            m.vai((0, 700));
            m.para_a_frente(COMUM);
            m.vai((900, 700));
            assert_eq!(m.t.avisos.len(), if anda { 3 } else { 1 });
        }
    }
    /// Uma janela de administrador aparece no meio do arrasto: a subida do botão vai para ela.
    #[test]
    fn a_frente_muda_no_meio() {
        let mut m = Mundo::novo();
        m.p = (50, 60);
        m.tecla_win(true);
        m.botao(true);
        m.vai((90, 60));
        m.vai((150, 90));
        m.para_a_frente(ADMIN);
        assert_eq!(m.t.pega, None);
        m.botao(false);
        m.tecla_win(false);
        m.para_a_frente(COMUM);
        m.vai((700, 700));
        assert_eq!(m.t.cantos[1], (100, 30));
        // O próximo clique é só um clique.
        assert!(m.botao(true) && m.botao(false) && m.m == Mao::default());
    }
    /// Gestos ao acaso, com a frente mudando, janelas que fecham e trechos em que o gancho não é chamado sem ninguém saber. Nada fica na mão.
    #[test]
    fn ao_acaso() {
        for semente in 1..=80u32 {
            let mut s = semente.wrapping_mul(0x9E37_79B9) | 1;
            let mut sorte = |n: i32| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 16) as i32 % n
            };
            let mut m = Mundo::novo();
            for _ in 0..600 {
                match sorte(16) {
                    0 | 1 => m.tecla_win(!m.win),
                    2..=4 if m.t.dedo => drop(m.botao(false)),
                    2..=4 => drop(m.botao(true)),
                    5 if !m.surdo() => m.m.largar(&mut m.t),
                    6 => m.para_a_frente(COMUM + sorte(2) as isize),
                    7 if semente % 2 == 0 => m.mudo = !m.mudo,
                    8 => {
                        let h = 1 + sorte(3) as usize;
                        (m.t.viva[h], m.t.cheia[h], m.t.cantos[h]) = (sorte(4) != 0, sorte(2) == 0, (sorte(900), sorte(500)));
                    }
                    _ => m.vai((sorte(1300), sorte(800))),
                }
                // Fora do alcance do gancho nada está na mão, a não ser que ninguém tenha avisado.
                assert!(m.t.frente != ADMIN || m.t.pega.is_none());
            }
            m.mudo = false;
            m.para_a_frente(COMUM);
            if m.t.dedo {
                m.botao(false);
            }
            m.tecla_win(false);
            assert!(m.botao(true) && m.botao(false), "semente {semente}: o clique sumiu");
            m.t.cego = false;
            m.vai((1299, 799));
            assert!(m.m == Mao::default() && m.t.pega.is_none() && !m.visto);
        }
    }
}
