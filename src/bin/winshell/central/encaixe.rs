//! O encaixe das janelas soltas: Win e as setas, e arrastar até a borda da tela. Vale no jeito macOS e nas soltas; nos outros, quem arruma
//! é a faixa. O do Windows fica desligado enquanto o winshell roda.
use super::*;
use crate::motor::{
    ajudante,
    encaixe::{self, Pedido as Quer, Zona},
    mover::{self, Mover, Pedido},
    rolar::Caixa,
};
use windows::Win32::Graphics::{Dwm::*, Gdi::*};

pub struct Encaixe {
    mover: Mover,
    vao: i32,
    /// As encaixadas: a zona, onde ficaram e o tamanho de antes.
    postas: HashMap<isize, (Zona, Caixa, Caixa)>,
    na_mao: isize,
    pegou: Caixa,
    sombra: HWND,
}
impl Drop for Encaixe {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.sombra);
        }
    }
}
thread_local!(static COR: Cell<u32> = const { Cell::new(0) });
/// Mostra onde a janela vai cair. O clique passa por ela.
unsafe extern "system" fn sombra(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_ERASEBKGND {
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let b = CreateSolidBrush(COLORREF(COR.get()));
        FillRect(HDC(w.0 as _), &r, b);
        let _ = DeleteObject(b.into());
        return LRESULT(1);
    }
    DefWindowProcW(h, m, w, l)
}
fn nova_sombra() -> HWND {
    unsafe {
        let Ok(inst) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return HWND::default() };
        let ex = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let h = janela_crua(inst.into(), w!("WinshellEncaixe"), Some(sombra), ex).unwrap_or_default();
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 96, LWA_ALPHA);
        let c = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &c as *const _ as _, 4);
        h
    }
}
impl Encaixe {
    /// A zona em que ela está agora. Se você a moveu depois, em nenhuma.
    fn zona(&self, h: isize) -> Option<Zona> {
        if mover::maximizada(h) {
            return Some(Zona::Cheia);
        }
        let (z, r, _) = self.postas.get(&h)?;
        let a = mover::lugar(h)?;
        ((a.x - r.x).abs() <= 3 && (a.y - r.y).abs() <= 3).then_some(*z)
    }
    fn mandar(&self, h: isize, r: Caixa, desliza: bool) {
        self.mover.mandar(Pedido { lugares: vec![(h, r)], vista: mover::monitor().1, desliza, atravessa: true, impulso: None });
    }
    fn por(&mut self, h: isize, z: Zona, desliza: bool) {
        // O tamanho de antes é o da primeira vez, não o de cada metade por que ela passou.
        let era = match (self.zona(h), self.postas.get(&h)) {
            (Some(_), Some(p)) => p.2,
            _ => mover::normal(h).unwrap_or_default(),
        };
        let r = encaixe::lugar(z, mover::monitor().1, self.vao);
        self.postas.insert(h, (z, r, era));
        if z == Zona::Cheia {
            return mover::maximizar(h);
        }
        if mover::maximizada(h) {
            mover::restaurar(h);
        }
        self.mandar(h, r, desliza);
    }
    fn soltar(&mut self, h: isize, desliza: bool) {
        let era = self.postas.remove(&h).map(|p| p.2);
        if mover::maximizada(h) {
            mover::restaurar(h);
        }
        if let Some(r) = era.filter(|r| r.l > 0) {
            self.mandar(h, r, desliza);
        }
    }
}
impl Central {
    /// Liga onde as janelas são soltas e desliga onde o winshell as arruma.
    pub(super) fn ligar_encaixe(&self, vao: Option<u32>) {
        let Some(vao) = vao.filter(|_| self.manda()) else {
            self.encaixe.borrow_mut().take();
            return;
        };
        let vao = (vao as f32 * self.escala()).round() as i32;
        let mut e = self.encaixe.borrow_mut();
        match &mut *e {
            Some(e) => e.vao = vao,
            None => {
                *e = Some(Encaixe { mover: Mover::novo(self.h.0 as isize), vao, postas: HashMap::new(), na_mao: 0, pegou: Caixa::default(), sombra: nova_sombra() });
                self.vigia.borrow_mut().seguir_mao(true);
            }
        }
    }
    /// Uma das teclas que eram do encaixe do Windows, na ordem de `encaixe::tecla`.
    pub(super) fn encaixar(&self, i: usize) {
        let h = janelas::da_frente();
        if frente_da_casa() || !mover::comum(h) || mover::tela_cheia(h) {
            return;
        }
        if mover::de_administrador(h) {
            ajudante::pedir(self.h.0 as isize);
        }
        let desliza = self.com(|e| e.ap.movimento).unwrap_or(true);
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = &mut *e else { return };
        e.postas.retain(|h, _| mover::existe(*h));
        match encaixe::tecla(i, e.zona(h)) {
            Quer::Por(z) => e.por(h, z, desliza),
            Quer::Soltar => e.soltar(h, desliza),
            Quer::Minimizar => mover::minimizar(h),
            Quer::Esticar => {
                let (v, vao) = (mover::monitor().1, e.vao);
                if let Some(r) = mover::lugar(h).filter(|_| !mover::maximizada(h)) {
                    e.mandar(h, Caixa { y: v.y + vao, a: v.a - 2 * vao, ..r }, desliza);
                }
            }
            Quer::Monitor(lado) => mover::outro_monitor(h, lado),
            Quer::Nada => {}
        }
    }
    pub(super) fn encaixe_minimo(&self, h: isize, min: (i32, i32)) {
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = &mut *e else { return };
        let Some((_, r, _)) = e.postas.get_mut(&h) else { return };
        let novo = encaixe::com_minimo(*r, min, mover::monitor().1);
        if novo != *r {
            *r = novo;
            e.mandar(h, novo, false);
        }
    }

    // Com o mouse ------------------------------------------------------------------------------------------------------------
    pub(super) fn encaixe_pegou(&self, h: isize) {
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = e.as_mut().filter(|_| mover::serve(h)) else { return };
        let Some(r) = mover::lugar(h) else { return };
        (e.na_mao, e.pegou) = (h, r);
        COR.set(self.com(|e| e.ap.destaque.para_windows()).unwrap_or(0));
        self.em(ENCAIXE, 60);
    }
    /// Para onde ela vai se você soltar agora. Puxar uma borda para mudar o tamanho não encaixa.
    fn alvo_do_arrasto(e: &Encaixe) -> Option<Zona> {
        let r = mover::lugar(e.na_mao)?;
        let moveu = (r.l - e.pegou.l).abs() <= 2 && (r.a - e.pegou.a).abs() <= 2 && (r.x, r.y) != (e.pegou.x, e.pegou.y);
        encaixe::na_borda(mover::ponteiro(), mover::monitor().0).filter(|_| moveu)
    }
    /// Enquanto você arrasta: mostra ou esconde a sombra.
    pub(super) fn encaixe_arrastando(&self) {
        let e = self.encaixe.borrow();
        let Some(e) = e.as_ref().filter(|e| e.na_mao != 0 && mover::existe(e.na_mao)) else { return };
        match Self::alvo_do_arrasto(e) {
            Some(z) => {
                let r = encaixe::lugar(z, mover::monitor().1, e.vao);
                self.por_faixa(e.sombra, RECT { left: r.x, top: r.y, right: r.direita(), bottom: r.base() }, true);
            }
            None => self.por_faixa(e.sombra, RECT::default(), false),
        }
        self.em(ENCAIXE, 30);
    }
    pub(super) fn encaixe_soltou(&self, h: isize) {
        let desliza = self.com(|e| e.ap.movimento).unwrap_or(true);
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = &mut *e else { return };
        if e.na_mao != h {
            return;
        }
        let alvo = Self::alvo_do_arrasto(e);
        self.por_faixa(e.sombra, RECT::default(), false);
        e.na_mao = 0;
        let Some(r) = mover::lugar(h) else { return };
        // Pegou uma encaixada, fora da borda: ela volta ao tamanho de antes.
        let era = e.postas.get(&h).filter(|p| (p.1.x - e.pegou.x).abs() <= 3 && (p.1.y - e.pegou.y).abs() <= 3 && p.2.l > 0).map(|p| p.2);
        let so_moveu = (r.l, r.a) == (e.pegou.l, e.pegou.a) && (r.x, r.y) != (e.pegou.x, e.pegou.y);
        match alvo {
            Some(z) => {
                e.por(h, z, desliza);
                if let (Some(era), Some(p)) = (era, e.postas.get_mut(&h)) {
                    p.2 = era;
                }
            }
            None if so_moveu => {
                e.postas.remove(&h);
                if let Some(era) = era {
                    e.mandar(h, encaixe::solta_no_ponteiro(r, (era.l, era.a), mover::ponteiro()), false);
                }
            }
            None => {}
        }
    }
}
