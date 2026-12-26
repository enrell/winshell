//! O Dock de verdade, no jeito macOS: a janela dele, o espaço que ele reserva no pé da tela e quando se esconde.
//! `unsafe` aqui: pedidos simples ao Windows sobre janelas nossas.
use super::*;
use crate::telas;
use winshell::{rolagem::Rolagem, ui::App};

pub struct Doca {
    c: Rc<Central>,
    corte: RECT,
}
impl App for Doca {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.c.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        let fora = !e.doca_visivel || e.cheia;
        let some = q.mola(ui::id("doca some"), fora as u8 as f32, telas::CRESCE);
        let r = telas::doca::desenhar(q, &mut e, c.origem(q.punho), some);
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
            WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
            WM_MOUSELEAVE => self.c.postar(SAIU, 1, 0),
            WM_DPICHANGED => {
                self.c.soube(p, w);
                self.c.postar(LUGAR, 0, 0);
            }
            _ => {}
        }
        None
    }
}

impl Central {
    /// O jeito de usar as janelas mudou, ou o Dock: a barra é remontada e o Dock nasce ou vai embora, na hora.
    pub(super) fn por_modo(self: &Rc<Self>, cfg: &Rolagem) {
        let Some((modo, doca)) = self.com(|e| {
            let m = (std::mem::replace(&mut e.modo, cfg.modo) != cfg.modo, std::mem::replace(&mut e.doca_cfg, cfg.dock) != cfg.dock);
            if !cfg.dock.esconde {
                e.doca_visivel = true;
            }
            if m.0 {
                e.previa = Default::default();
                e.fechar_painel();
                e.montar_barra();
            }
            m
        }) else {
            return;
        };
        let mac = cfg.modo == winshell::rolagem::Modo::Mac;
        match (mac, self.doca.get().filter(Punho::existe)) {
            (true, None) => {
                let p = self.abrir("WinshellDoca", "Dock", false, Doca { c: self.clone(), corte: RECT::default() });
                self.doca.set(p);
            }
            (false, Some(p)) => {
                self.doca.set(None);
                self.soltar_reserva_da_doca(p);
                self.escalas.borrow_mut().remove(&(p.h.0 as isize));
                p.mostrar(false);
                p.fechar();
            }
            _ => {}
        }
        if modo || doca {
            self.lugar();
            if cfg.dock.esconde {
                self.em(RECOLHER_DOCA, 1500);
            }
        }
    }
    fn soltar_reserva_da_doca(&self, p: Punho) {
        if self.reservado_doca.take().is_some() {
            lugares::liberar(p.h);
        }
    }
    /// Chamado por `lugar`: a janela, o espaço reservado e a faixa que a chama de volta.
    pub(super) fn lugar_da_doca(&self) {
        let t = self.tela.get();
        if let Some(p) = self.doca.get() {
            let Some((janela, reserva, esconde, ver)) = self.com(|e| (telas::doca::janela(e), telas::doca::reserva(e), e.doca_cfg.esconde, e.doca_visivel && !e.cheia)) else { return };
            self.por(p, t.na_tela(janela));
            if self.manda() {
                let r = t.na_tela(ui::ret(0.0, t.tamanho().1 - reserva, t.tamanho().0, reserva));
                if esconde {
                    self.soltar_reserva_da_doca(p);
                } else {
                    if self.reservado_doca.replace(Some(r)) != Some(r) {
                        bandeja::com_a_do_explorer(self.bandeja.get(), || lugares::reservar(p.h, r, lugares::Lado::Baixo));
                    }
                    self.em(RESERVA, 700);
                }
            }
            if ver && !p.visivel() {
                lugares::mostrar_em_cima(p.h, true);
            }
        }
        self.por_borda_da_doca();
    }
    fn por_borda_da_doca(&self) {
        let ver = self.doca.get().is_some() && self.com(|e| e.doca_cfg.esconde && !e.doca_visivel && !e.cheia).unwrap_or(false);
        let r = self.tela.get().r;
        self.por_faixa(self.borda_baixo.get(), RECT { top: r.bottom - 2, ..r }, ver);
    }
    pub(super) fn trazer_doca(&self) {
        let Some(p) = self.doca.get() else { return };
        self.com(|e| e.doca_visivel = true);
        if self.com(|e| e.cheia) != Some(true) && !p.visivel() {
            lugares::mostrar_em_cima(p.h, true);
        }
        p.redesenhar();
        self.por_borda_da_doca();
    }
    pub(super) fn talvez_recolher_doca(&self) {
        let Some(p) = self.doca.get() else { return };
        let Some((pode, preso, chama)) = self.com(|e| {
            (e.doca_cfg.esconde && e.doca_visivel && !e.cheia, e.de_baixo && e.painel.is_some() || e.previa.da_doca && e.previa.aberta || e.visao.is_some() || !e.pulando.is_empty(), !e.piscando.is_empty() && e.piscando.iter().any(|p| e.agora - p.1 < 4.0))
        }) else {
            return self.em(RECOLHER_DOCA, 500);
        };
        if !pode {
            return;
        }
        let mut m = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut m);
        }
        let em_cima = unsafe { WindowFromPoint(m) } == p.h;
        if self.arrastando() || em_cima || preso || chama {
            return self.em(RECOLHER_DOCA, 500);
        }
        self.com(|e| e.doca_visivel = false);
        self.por_borda_da_doca();
        p.redesenhar();
    }
    /// Quem está em tela cheia fica sem o Dock por cima; ao sair, ele volta.
    pub(super) fn doca_na_tela_cheia(&self) {
        if let Some(p) = self.doca.get() {
            if self.com(|e| e.doca_visivel && !e.cheia) == Some(true) && !p.visivel() {
                lugares::mostrar_em_cima(p.h, true);
            }
            p.redesenhar();
        }
        self.por_borda_da_doca();
    }
}
