//! O encaixe das janelas soltas: Win e as setas, e arrastar até a borda da tela. Vale no jeito macOS e nas soltas; nos outros, quem arruma
//! é a faixa. O do Windows fica desligado enquanto o winshell roda.
use super::*;
use crate::motor::{
    ajudante,
    encaixe::{self, Pedido as Quer, Zona},
    monitores::{self, Monitor},
    mover::{self, Mover, Pedido},
    rolar::Caixa,
};
use windows::Win32::Graphics::{Dwm::*, Gdi::*};

pub struct Encaixe {
    mover: Mover,
    /// O dos Ajustes, sem a escala: ela é a do monitor de cada janela.
    vao: u32,
    /// As encaixadas: a zona, onde ficaram e o lugar de antes, que conta a moldura invisível.
    postas: HashMap<isize, (Zona, Caixa, Caixa)>,
    na_mao: isize,
    /// Onde ela estava quando você a pegou, e a escala de lá.
    pegou: (Caixa, f32),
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
    fn vao(&self, m: &Monitor) -> i32 {
        (self.vao as f32 * m.escala).round() as i32
    }
    fn mandar(&self, h: isize, r: Caixa, m: &Monitor, desliza: bool) {
        self.mover.mandar(Pedido { lugares: vec![(h, r)], vista: m.livre, desliza, atravessa: true, outros: vec![], impulso: None });
    }
    /// `era`: o lugar de antes, se quem chama já sabe.
    fn por(&mut self, h: isize, z: Zona, m: &Monitor, era: Option<Caixa>, desliza: bool) {
        // O tamanho de antes é o da primeira vez, não o de cada metade por que ela passou.
        let postas = self.zona(h).and_then(|_| self.postas.get(&h)).map(|p| p.2);
        let era = era.or(postas).or_else(|| mover::normal(h)).unwrap_or_default();
        // Levada para outro monitor, é nele que ela volta a ficar solta.
        let de = mover::monitor_da(era);
        let era = if de == *m { era } else { monitores::levar(era, &de, m) };
        let r = encaixe::lugar(z, m.livre, self.vao(m));
        self.postas.insert(h, (z, r, era));
        if z == Zona::Cheia {
            return mover::maximizar(h, (mover::monitor_de(h) != *m).then_some(era));
        }
        if mover::maximizada(h) {
            mover::restaurar(h);
        }
        self.mandar(h, r, m, desliza);
    }
    fn soltar(&mut self, h: isize, desliza: bool) {
        let era = self.postas.remove(&h).map(|p| p.2).filter(|r| r.l > 0);
        match (era, mover::maximizada(h)) {
            (Some(r), true) => mover::soltar_em(h, r),
            (Some(r), false) => self.mandar(h, mover::sem_moldura(h, r), &mover::monitor_da(r), desliza),
            (None, true) => mover::restaurar(h),
            (None, false) => {}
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
        let mut e = self.encaixe.borrow_mut();
        match &mut *e {
            Some(e) => e.vao = vao,
            None => {
                *e = Some(Encaixe { mover: Mover::novo(self.h.0 as isize), vao, postas: HashMap::new(), na_mao: 0, pegou: Default::default(), sombra: nova_sombra() });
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
        let (m, zona) = (mover::monitor_de(h), e.zona(h));
        match encaixe::tecla(i, zona) {
            Quer::Por(z) => e.por(h, z, &m, None, desliza),
            Quer::Soltar => e.soltar(h, desliza),
            Quer::Minimizar => janelas::minimizar(h),
            Quer::Esticar => {
                let (v, vao) = (m.livre, e.vao(&m));
                if let Some(r) = mover::lugar(h).filter(|_| !mover::maximizada(h)) {
                    e.mandar(h, Caixa { y: v.y + vao, a: v.a - 2 * vao, ..r }, &m, desliza);
                }
            }
            // A encaixada chega encaixada no mesmo lado.
            Quer::Monitor(lado) => match (mover::ao_lado(h, lado as i32), zona) {
                (Some((_, para)), Some(z)) => e.por(h, z, &para, None, desliza),
                (Some((de, para)), None) => mover::levar_para(h, &de, &para),
                _ => {}
            },
            Quer::Nada => {}
        }
    }
    pub(super) fn encaixe_minimo(&self, h: isize, min: (i32, i32)) {
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = &mut *e else { return };
        let Some((_, r, _)) = e.postas.get_mut(&h) else { return };
        let m = mover::monitor_da(*r);
        let novo = encaixe::com_minimo(*r, min, m.livre);
        if novo != *r {
            *r = novo;
            e.mandar(h, novo, &m, false);
        }
    }

    // Com o mouse ------------------------------------------------------------------------------------------------------------
    pub(super) fn encaixe_pegou(&self, h: isize) {
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = e.as_mut().filter(|_| mover::obedece(h)) else { return };
        let Some(r) = mover::lugar(h) else { return };
        (e.na_mao, e.pegou) = (h, (r, mover::monitor_de(h).escala));
        // Se ela ainda ia para um encaixe, nada mais a puxa da sua mão.
        e.mover.mandar(Pedido { lugares: vec![], vista: Caixa::default(), desliza: false, atravessa: false, outros: vec![], impulso: None });
        COR.set(self.com(|e| e.ap.destaque.para_windows()).unwrap_or(0));
        self.em(ENCAIXE, 60);
    }
    /// Você a levou de um lugar para outro? Puxar uma borda para mudar o tamanho não conta.
    fn levada(e: &Encaixe, r: Caixa) -> bool {
        monitores::so_levada(e.pegou.0, e.pegou.1, r, mover::monitor_de(e.na_mao).escala)
    }
    /// Para onde ela vai se você soltar agora: o monitor é o do ponteiro, mesmo com a maior parte dela ainda em outro.
    fn alvo_do_arrasto(e: &Encaixe) -> Option<(Zona, Monitor)> {
        let (r, p) = (mover::lugar(e.na_mao)?, mover::ponteiro());
        let m = mover::monitor_em(p);
        encaixe::na_borda(p, m.tela).filter(|_| Self::levada(e, r)).map(|z| (z, m))
    }
    /// Enquanto você arrasta: mostra ou esconde a sombra.
    pub(super) fn encaixe_arrastando(&self) {
        let mut e = self.encaixe.borrow_mut();
        let Some(e) = e.as_mut().filter(|e| e.na_mao != 0) else { return };
        // O programa fechou com ela na sua mão: ninguém avisa que foi solta, e a sombra ficaria na tela.
        if !mover::a_mostra(e.na_mao) {
            e.na_mao = 0;
            return self.por_faixa(e.sombra, RECT::default(), false);
        }
        match Self::alvo_do_arrasto(e) {
            Some((z, m)) => {
                let r = encaixe::lugar(z, m.livre, e.vao(&m));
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
        let (alvo, r) = (Self::alvo_do_arrasto(e), mover::lugar(h));
        let levada = r.is_some_and(|r| Self::levada(e, r));
        self.por_faixa(e.sombra, RECT::default(), false);
        e.na_mao = 0;
        let Some(r) = r else { return };
        // Pegou uma encaixada, fora da borda: ela volta ao tamanho de antes.
        let pegou = e.pegou.0;
        let era = e.postas.get(&h).filter(|p| (p.1.x - pegou.x).abs() <= 3 && (p.1.y - pegou.y).abs() <= 3 && p.2.l > 0).map(|p| p.2);
        match alvo {
            Some((z, m)) => e.por(h, z, &m, era, desliza),
            None if levada => {
                e.postas.remove(&h);
                if let Some(era) = era {
                    let (de, m) = (mover::monitor_da(era), mover::monitor_de(h));
                    let era = monitores::levar(mover::sem_moldura(h, era), &de, &m);
                    e.mandar(h, encaixe::solta_no_ponteiro(r, (era.l, era.a), mover::ponteiro()), &m, false);
                }
            }
            None => {}
        }
    }
}
