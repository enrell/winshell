//! "Aperte as teclas": enquanto você grava um atalho, tudo que se digita vem só para cá. Dura até a combinação ficar completa,
//! Esc, a janela perder a vez ou dez segundos. Nada é guardado além da combinação.
//! `unsafe` aqui: o gancho de teclado do Windows, preso e solto na mesma linha de execução.
use crate::nucleo::{Canal, Novidade};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
use winshell::atalhos::{modificador, Combo, ALT_DIREITO};

#[derive(Debug, Default)]
struct Escuta {
    /// Teclas que desceram aqui e ainda não subiram.
    presas: Vec<u8>,
    fim: Option<Option<Combo>>,
    /// Uma tecla sozinha, como o Alt direito, também serve: vale quando sobe, porque antes podia ser o começo de uma combinação.
    toque: bool,
}
impl Escuta {
    fn tem(&self, l: &[u8]) -> bool {
        self.presas.iter().any(|k| l.contains(k))
    }
    /// Devolve se a tecla fica só aqui.
    fn tecla(&mut self, k: u8, desce: bool) -> bool {
        if !desce {
            // A subida de algo apertado antes de começar pertence a outro.
            let antes = self.presas.len();
            self.presas.retain(|x| *x != k);
            let nossa = self.presas.len() != antes;
            // Com o AltGr o Windows inventa um Ctrl da esquerda, que não conta.
            let so = Combo::sozinha(k);
            if nossa && self.toque && self.fim.is_none() && so.toque() && self.presas.iter().all(|x| k == ALT_DIREITO && *x == 0xA2) {
                self.fim = Some(Some(so));
            }
            return nossa;
        }
        if self.presas.contains(&k) {
            return true;
        }
        if self.fim.is_some() {
            return false;
        }
        self.presas.push(k);
        if !modificador(k) {
            let c = Combo {
                win: self.tem(&[0x5B, 0x5C]),
                ctrl: self.tem(&[0x11, 0xA2, 0xA3]),
                alt: self.tem(&[0x12, 0xA4, 0xA5]),
                shift: self.tem(&[0x10, 0xA0, 0xA1]),
                tecla: k,
            };
            let so_esc = k == 0x1B && !c.win && !c.ctrl && !c.alt && !c.shift;
            self.fim = Some((!so_esc).then_some(c));
        }
        true
    }
}
thread_local!(static ESCUTA: RefCell<Escuta> = RefCell::default());
unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        // O que outros programas enviam segue direto.
        let desce = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !k.flags.contains(LLKHF_INJECTED) && ESCUTA.with_borrow_mut(|e| e.tecla(k.vkCode as u8, desce)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, c, w, l)
}

/// Uma gravação em andamento. Soltar isto encerra.
pub struct Captura(Arc<AtomicBool>);
impl Captura {
    /// `toque`: uma tecla sozinha também serve.
    pub fn comecar(canal: Canal, toque: bool) -> Captura {
        let parar = Arc::new(AtomicBool::new(false));
        let p = parar.clone();
        std::thread::spawn(move || unsafe {
            let Ok(g) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0) else {
                canal.mandar(Novidade::Teclas(None));
                return;
            };
            ESCUTA.with_borrow_mut(|e| e.toque = toque);
            let desde = Instant::now();
            let mut acabou: Option<Instant> = None;
            let mut m = MSG::default();
            loop {
                // As mensagens fazem o gancho andar; de 30 em 30 ms, vê se já dá para parar.
                MsgWaitForMultipleObjects(None, false, 30, QS_ALLINPUT);
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {}
                let (fim, soltas) = ESCUTA.with_borrow(|e| (e.fim, e.presas.is_empty()));
                if acabou.is_none() {
                    if fim.is_some() || p.load(Relaxed) || desde.elapsed() > Duration::from_secs(10) {
                        if !p.load(Relaxed) {
                            canal.mandar(Novidade::Teclas(fim.flatten()));
                        }
                        ESCUTA.with_borrow_mut(|e| e.fim.get_or_insert(None).is_some());
                        acabou = Some(Instant::now());
                    }
                }
                // Espera você soltar as teclas: a subida da Win sozinha abriria o menu.
                if acabou.is_some_and(|t| soltas || t.elapsed() > Duration::from_secs(3)) {
                    break;
                }
            }
            let _ = UnhookWindowsHookEx(g);
        });
        Captura(parar)
    }
}
impl Drop for Captura {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn combinacao_inteira() {
        let mut e = Escuta::default();
        // Enter subiu depois de começar: foi ele que apertou o botão.
        assert!(!e.tecla(0x0D, false));
        assert!(e.tecla(0x5B, true) && e.tecla(0x5B, true) && e.tecla(0xA0, true) && e.tecla(b'Y', true));
        let c = e.fim.unwrap().unwrap();
        assert_eq!(c.nome(), "Win + Shift + Y");
        // Pronta: o que vier depois não é mais daqui, mas as subidas sim.
        assert!(!e.tecla(b'X', true));
        assert!(e.tecla(b'Y', false) && e.tecla(0xA0, false) && e.tecla(0x5B, false));
        assert!(e.presas.is_empty());
    }
    #[test]
    fn uma_tecla_sozinha() {
        let novo = |toque| Escuta { toque, ..Default::default() };
        // O AltGr: o Ctrl inventado desce antes, e a ordem das subidas não importa.
        for subidas in [[0xA2, ALT_DIREITO], [ALT_DIREITO, 0xA2]] {
            let mut e = novo(true);
            assert!(e.tecla(0xA2, true) && e.tecla(ALT_DIREITO, true));
            assert_eq!(e.fim, None);
            assert!(subidas.into_iter().all(|k| e.tecla(k, false)));
            assert_eq!(e.fim, Some(Some(Combo::sozinha(ALT_DIREITO))));
        }
        // Com outra tecla é uma combinação.
        let mut e = novo(true);
        e.tecla(ALT_DIREITO, true);
        e.tecla(b'D', true);
        e.tecla(b'D', false);
        e.tecla(ALT_DIREITO, false);
        assert_eq!(e.fim.unwrap().unwrap().nome(), "Alt + D");
        // Nos outros atalhos, e com as teclas da esquerda, continua esperando.
        for (toque, k) in [(false, ALT_DIREITO), (true, 0xA4), (true, 0xA0), (true, 0x5B)] {
            let mut e = novo(toque);
            e.tecla(k, true);
            e.tecla(k, false);
            assert_eq!(e.fim, None, "{k:X}");
        }
    }
    #[test]
    fn esc_desiste() {
        let mut e = Escuta::default();
        assert!(e.tecla(0x1B, true));
        assert_eq!(e.fim, Some(None));
        let mut e = Escuta::default();
        e.tecla(0xA2, true);
        e.tecla(0xA2, false);
        e.tecla(0x74, true);
        assert!(!e.fim.unwrap().unwrap().ctrl);
    }
}
