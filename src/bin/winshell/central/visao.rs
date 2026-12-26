//! Todas as janelas de uma vez, em uma janela nossa do tamanho do monitor. As imagens são do próprio Windows (DWM).
//! `unsafe` aqui: consultas simples ao Windows sobre janelas que podem sumir a qualquer momento; todas toleram isso.
use super::{previas::Miniaturas, *};
use crate::{
    estado::Visao,
    motor::mover,
    telas::{self, previas::Vivo},
};
use winshell::{lugares, ui::App};

pub struct Tudo {
    c: Rc<Central>,
    minis: Miniaturas,
    /// O papel de parede mora em uma janela só dele, atrás desta: uma imagem viva cobre o que a própria janela desenha.
    fundo: Fundo,
    quadros: u32,
}
/// Preta, com o papel de parede do Windows escurecido.
struct Fundo {
    h: HWND,
    mini: Miniaturas,
    posto: bool,
}
impl Drop for Fundo {
    fn drop(&mut self) {
        self.mini.soltar();
        if !self.h.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.h);
            }
        }
    }
}
unsafe extern "system" fn so_fundo(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        DefWindowProcW(h, m, w, l)
    }
}
impl Fundo {
    fn novo() -> Fundo {
        let h = winshell::tela::iniciar().and_then(|i| janela_crua(i, w!("WinshellFundo"), Some(so_fundo), WS_EX_NOACTIVATE | WS_EX_TOPMOST)).unwrap_or_default();
        Fundo { h, mini: Miniaturas::default(), posto: false }
    }
    /// Logo atrás de `frente`, no monitor `t`.
    fn por(&mut self, frente: Punho, t: Tela, k: f32) {
        if self.h.is_invalid() {
            return;
        }
        if let Some((h, fonte)) = papel_de_parede(t) {
            let r = ui::ret(0.0, 0.0, (t.r.right - t.r.left) as f32, (t.r.bottom - t.r.top) as f32);
            self.mini.por(Punho { h: self.h }, &[Vivo { h, r, alfa: 1.0 - 0.6 * k, fonte: Some(fonte) }], 1.0);
        }
        if !std::mem::replace(&mut self.posto, true) {
            unsafe {
                let _ = SetWindowPos(self.h, Some(frente.h), t.r.left, t.r.top, t.r.right - t.r.left, t.r.bottom - t.r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }
}
/// O papel de parede e os ícones da área de trabalho, na parte que cai neste monitor.
fn papel_de_parede(t: Tela) -> Option<(isize, RECT)> {
    unsafe {
        let h = GetShellWindow();
        let mut r = RECT::default();
        if h.is_invalid() || GetWindowRect(h, &mut r).is_err() {
            return None;
        }
        Some((h.0 as isize, RECT { left: t.r.left - r.left, top: t.r.top - r.top, right: t.r.right - r.left, bottom: t.r.bottom - r.top }))
    }
}
impl App for Tudo {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.c.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        let t = c.tela.get();
        // Na volta, cada imagem persegue a janela de verdade, que pode estar mudando de lugar.
        if let Some(v) = e.visao.as_mut().filter(|v| v.fechando) {
            for j in &mut v.janelas {
                if let Some(r) = c.no_monitor(j.0) {
                    j.1 = r;
                }
            }
        }
        match telas::visao::desenhar(q, &mut e) {
            Some((vivos, k)) => {
                let sem = self.minis.por(q.punho, &vivos, c.escala());
                // As imagens já estão no lugar das janelas: só agora o fundo pode cobrir as de verdade.
                self.quadros += 1;
                if self.quadros > 1 {
                    self.fundo.por(q.punho, t, k);
                } else {
                    q.animar();
                }
                if !sem.is_empty() {
                    e.sem_previa.extend(sem);
                    q.animar();
                }
            }
            None => {
                self.fundo = Fundo { h: HWND::default(), mini: Miniaturas::default(), posto: true };
                self.minis.soltar();
            }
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
            WM_ACTIVATE if w & 0xFFFF == 0 => self.c.postar(FECHAR, 0, p.h.0 as isize),
            WM_DPICHANGED => self.c.soube(p, w),
            _ => {}
        }
        None
    }
}
impl Central {
    /// O lugar de uma janela no monitor, em pixels lógicos.
    fn no_monitor(&self, h: isize) -> Option<Ret> {
        let (t, r) = (self.tela.get(), mover::lugar(h)?);
        let e = t.escala();
        Some(ui::ret((r.x - t.r.left) as f32 / e, (r.y - t.r.top) as f32 / e, r.l as f32 / e, r.a as f32 / e))
    }
    /// Abre ou fecha.
    pub(super) fn alternar_visao(self: &Rc<Self>) {
        if self.modo == Modo::Ensaio {
            return;
        }
        if self.com(|e| {
            let aberta = e.visao.is_some();
            telas::visao::sair(e, None);
            aberta
        }) != Some(false)
        {
            return self.cumprir();
        }
        self.reler();
        let frente = janelas::da_frente();
        let ordem = self.ordem_da_faixa();
        self.com(|e| {
            let mut l: Vec<(isize, Ret)> = e.janelas.iter().filter(|j| !janelas::minimizada(j.h)).filter_map(|j| Some((j.h, self.no_monitor(j.h)?))).collect();
            if let Some(o) = &ordem {
                l.sort_by_key(|j| o.iter().position(|h| *h == j.0).unwrap_or(usize::MAX));
            }
            e.fechar_painel();
            e.previa = Default::default();
            e.sem_previa.clear();
            e.visao = Some(Visao::nova(l, frente, ordem.is_some()));
        });
        self.cumprir();
    }
    /// Chamado por `atualizar`: a janela existe enquanto a visão está aberta.
    pub(super) fn janela_da_visao(self: &Rc<Self>) {
        let Some(quer) = self.com(|e| e.visao.is_some()) else { return };
        match (quer, self.visao.get().filter(Punho::existe)) {
            (true, None) => {
                self.lembrar_frente();
                let Some(p) = self.abrir("WinshellVisao", t!("Every open window"), true, Tudo { c: self.clone(), minis: Miniaturas::default(), fundo: Fundo::novo(), quadros: 0 }) else {
                    self.com(|e| e.visao = None);
                    return;
                };
                self.visao.set(Some(p));
                self.por(p, self.tela.get().r);
                lugares::mostrar_em_cima(p.h, true);
                // A barra e o Dock continuam por cima.
                for x in [self.barra.get(), self.doca.get()].into_iter().flatten().filter(Punho::visivel) {
                    lugares::mostrar_em_cima(x.h, true);
                }
                janelas::por_na_frente(p.h);
            }
            (false, Some(p)) => {
                if unsafe { GetForegroundWindow() } == p.h {
                    self.devolver_teclado();
                }
                self.visao.set(None);
                self.escalas.borrow_mut().remove(&(p.h.0 as isize));
                p.mostrar(false);
                p.fechar();
            }
            _ => {}
        }
    }
}
