//! As janelas da barra e do painel. O que elas mostram vem de `telas`; aqui ficam o lugar, o recorte e as mensagens.
use super::{
    lugares::{self, APPBAR},
    Central, FECHAR, LUGAR, SAIU,
};
use crate::telas;
use std::rc::Rc;
use windows::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, WindowsAndMessaging::*},
};
use winshell::ui::*;

/// A faixa no topo do monitor, de ponta a ponta.
pub struct Barra {
    pub c: Rc<Central>,
    corte: RECT,
}
impl Barra {
    pub fn nova(c: Rc<Central>) -> Barra {
        Barra { c, corte: RECT::default() }
    }
}
impl App for Barra {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.c.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        let fora = !e.visivel || e.cheia;
        let some = q.mola(id("barra some"), fora as u8 as f32, telas::CRESCE);
        let r = telas::barra::desenhar(q, &mut e, c.origem(q.punho), some);
        let corte = lugares::caber(r, c.escala());
        if corte != self.corte {
            self.corte = corte;
            q.depois("recorte", move |p| lugares::recortar(p, corte));
        }
        if fora && some > 0.995 {
            q.depois("recolher", |p| {
                if p.visivel() {
                    p.mostrar(false);
                }
            });
        }
        c.terminar(q, &mut e);
    }
    fn dispositivo_novo(&mut self) {
        if let Ok(mut e) = self.c.e.try_borrow_mut() {
            e.sem_imagens();
        }
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        match m {
            APPBAR => {
                self.c.postar(APPBAR, w, 0);
                return Some(0);
            }
            // Mesmo sem aceitar foco, o clique tiraria o do painel aberto, que é do mesmo programa.
            WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
            WM_MOUSELEAVE => self.c.postar(SAIU, 0, 0),
            WM_ACTIVATE if w & 0xFFFF == 0 => self.c.postar(FECHAR, 0, p.h.0 as isize),
            WM_DPICHANGED => {
                self.c.soube(p, w);
                self.c.postar(LUGAR, 0, 0);
            }
            _ => {}
        }
        None
    }
}

/// O que cresce da barra. Nasce ao abrir e morre ao fechar.
pub struct Painel {
    c: Rc<Central>,
    corte: RECT,
    lugar: RECT,
}
impl Painel {
    pub fn novo(c: Rc<Central>) -> Painel {
        Painel { c, corte: RECT::default(), lugar: RECT::default() }
    }
}
impl App for Painel {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.c.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        if let Some(p) = e.painel.clone() {
            let t = telas::tamanho(q, &mut e, &p);
            let r = telas::lugar(&e, &p, t);
            let j = c.tela.get().na_tela(telas::janela(&e, &p, r));
            let anda = j != self.lugar;
            if anda {
                self.lugar = j;
                let c = c.clone();
                q.depois("lugar", move |p| c.por(p, j));
            }
            // Com a janela prestes a mudar de lugar, o recorte certo é o do próximo quadro.
            let o = c.origem(q.punho);
            if let Some(r) = telas::painel_aberto(q, &mut e, r.mover(-o.0, -o.1)) {
                let corte = lugares::caber(r, c.escala());
                if corte != self.corte && !anda {
                    self.corte = corte;
                    q.depois("recorte", move |p| lugares::recortar(p, corte));
                }
            }
        }
        if e.painel.is_none() {
            e.mudou = true;
        }
        c.terminar(q, &mut e);
    }
    fn dispositivo_novo(&mut self) {
        if let Ok(mut e) = self.c.e.try_borrow_mut() {
            e.sem_imagens();
        }
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        // Clicaram fora ou outro programa veio para a frente.
        match m {
            WM_ACTIVATE if w & 0xFFFF == 0 => self.c.postar(FECHAR, 0, p.h.0 as isize),
            WM_DPICHANGED => {
                self.c.soube(p, w);
                self.lugar = RECT::default();
            }
            _ => {}
        }
        None
    }
}
