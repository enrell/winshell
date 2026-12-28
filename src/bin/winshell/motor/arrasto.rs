//! Win e o botão esquerdo movem a janela por qualquer ponto dela. O gancho do mouse só existe enquanto a tecla Windows está apertada ou
//! uma janela está na mão: no resto do tempo o mouse não passa por aqui. Quem encaixa ou arruma a janela solta é a central, avisada como
//! quando você a arrasta pelo título.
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
#[derive(Clone, Copy, Debug, Default)]
struct Mao {
    fase: Fase,
    h: isize,
    /// Onde o botão desceu.
    de: (i32, i32),
    /// Do canto da janela até o ponteiro.
    pega: (i32, i32),
}
thread_local! {
    static CENTRAL: Cell<isize> = const { Cell::new(0) };
    static GANCHO: Cell<isize> = const { Cell::new(0) };
    static MAO: Cell<Mao> = const { Cell::new(Mao { fase: Fase::Livre, h: 0, de: (0, 0), pega: (0, 0) }) };
}

fn andou(de: (i32, i32), p: (i32, i32)) -> bool {
    (p.0 - de.0).abs().max((p.1 - de.1).abs()) >= FOLGA
}
/// Onde segurar uma maximizada que volta ao tamanho normal: na mesma proporção da largura, e sem o ponteiro sair dela.
fn pega_de_volta(cheia: Caixa, normal: Caixa, p: (i32, i32)) -> (i32, i32) {
    let x = (p.0 - cheia.x) as i64 * normal.l as i64 / cheia.l.max(1) as i64;
    (x as i32, (p.1 - cheia.y).clamp(0, (normal.a - 1).max(0)))
}
fn avisar(o: usize, h: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(CENTRAL.get() as _)), vigia::AVISO, WPARAM(o), LPARAM(h));
    }
}
fn win() -> bool {
    [VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}
/// A tecla Windows desceu.
pub fn ligar(central: isize) {
    CENTRAL.set(central);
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
/// Outra tecla no meio do caminho, como Esc ou Win+L: a janela fica onde está.
pub fn largar() {
    let m = MAO.get();
    if matches!(m.fase, Fase::Livre | Fase::Largada) {
        return;
    }
    if m.fase == Fase::Levando {
        avisar(vigia::SOLTOU, m.h);
    }
    MAO.set(Mao { fase: Fase::Largada, ..Default::default() });
}
fn apertou(p: (i32, i32)) -> bool {
    // A subida anterior se perdeu, por exemplo na tela de bloqueio.
    largar();
    MAO.set(Mao::default());
    if !win() {
        return false;
    }
    let h = mover::sob(p);
    let Some(r) = mover::inteira(h).filter(|_| mover::arrastavel(h)) else { return false };
    MAO.set(Mao { fase: Fase::Apertou, h, de: p, pega: (p.0 - r.x, p.1 - r.y) });
    teclado::com_o_mouse();
    avisar(vigia::ERGUER, h);
    true
}
fn moveu(p: (i32, i32)) {
    let mut m = MAO.get();
    match m.fase {
        Fase::Livre | Fase::Largada => return,
        _ if !mover::existe(m.h) => return largar(),
        Fase::Apertou if !andou(m.de, p) => return,
        Fase::Apertou if mover::maximizada(m.h) => {
            if let (Some(c), Some(n)) = (mover::inteira(m.h), mover::normal(m.h)) {
                m.pega = pega_de_volta(c, n, m.de);
            }
            mover::restaurar(m.h);
            m.fase = Fase::Voltando;
        }
        Fase::Apertou => {
            // A central lê o lugar de partida antes de a janela andar.
            avisar(vigia::PEGOU, m.h);
            m.fase = Fase::Levando;
        }
        Fase::Voltando if mover::maximizada(m.h) => return,
        Fase::Voltando => {
            avisar(vigia::PEGOU, m.h);
            m.fase = Fase::Levando;
        }
        Fase::Levando => mover::levar(m.h, p.0 - m.pega.0, p.1 - m.pega.1),
    }
    MAO.set(m);
}
/// Devolve se a subida do botão é nossa.
fn soltou(p: (i32, i32)) -> bool {
    let m = MAO.replace(Mao::default());
    if m.fase == Fase::Levando {
        mover::levar(m.h, p.0 - m.pega.0, p.1 - m.pega.1);
        avisar(vigia::SOLTOU, m.h);
    }
    m.fase != Fase::Livre
}
unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 {
        let k = &*(l.0 as *const MSLLHOOKSTRUCT);
        if k.dwExtraInfo != MARCA {
            let p = (k.pt.x, k.pt.y);
            let engole = match w.0 as u32 {
                WM_LBUTTONDOWN => apertou(p),
                WM_LBUTTONUP => soltou(p),
                WM_MOUSEMOVE => {
                    moveu(p);
                    false
                }
                _ => false,
            };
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
}
