//! Arrastar e soltar. Dentro da janela o arraste é nosso; quando o mouse sai dela, vira um arraste do Windows, e o que
//! vem de fora entra pelo mesmo caminho. Os lugares que aceitam são anotados a cada quadro.
//! `unsafe` aqui: a interface de arrastar do Windows, toda na linha da janela.
use super::{enderecos::*, fundo::*, operacoes::Alvo, transferencia};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex, MutexGuard,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::{Com::*, Ole::*, SystemServices::*},
        UI::Shell::*,
    },
};
use windows_core::implement;
use winshell::ui::{Mods, Punho, Ret};

/// O que acontece com algo solto em um lugar.
#[derive(Clone, Debug, PartialEq)]
pub enum Lugar {
    Pasta(PathBuf),
    Lixeira,
    /// Entre as fixadas, nesta posição.
    Fixar(usize),
    /// Só segura o lugar: parar em cima de uma aba a abre.
    Aba(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Efeito {
    Nada,
    Mover,
    Copiar,
}
/// Zona que aceita coisas, na ordem do desenho: a última que contém o ponto vale.
#[derive(Clone, Debug)]
pub struct Zona {
    pub ret: Ret,
    pub lugar: Lugar,
}
#[derive(Default)]
pub struct Mesa {
    pub zonas: Vec<Zona>,
    /// Algo de fora está passando por cima agora.
    pub fora: Option<Pairando>,
}
#[derive(Clone, Debug)]
pub struct Pairando {
    pub em: (f32, f32),
    pub itens: Arc<Vec<PathBuf>>,
    pub efeito: Efeito,
}
/// Caiu na janela, vindo de fora.
#[derive(Debug)]
pub struct Solto {
    pub itens: Vec<PathBuf>,
    pub lugar: Lugar,
    pub mover: bool,
    /// Com o botão direito, um menu pergunta.
    pub perguntar: bool,
    pub em: (f32, f32),
}
/// O arraste para fora terminou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fora {
    Nada,
    Copiou,
    Moveu,
}

/// A regra do Windows: no mesmo disco move, em outro copia; Ctrl copia e Shift move.
pub fn efeito(itens: &[PathBuf], lugar: &Lugar, m: Mods) -> Efeito {
    match lugar {
        Lugar::Aba(_) => Efeito::Nada,
        Lugar::Fixar(_) => {
            if itens.iter().any(|p| p.is_dir()) {
                Efeito::Copiar
            } else {
                Efeito::Nada
            }
        }
        Lugar::Lixeira => Efeito::Mover,
        Lugar::Pasta(d) => {
            let Some(primeiro) = itens.first() else { return Efeito::Copiar };
            let copia = if m.ctrl {
                true
            } else if m.shift {
                false
            } else {
                !mesmo_disco(primeiro, d)
            };
            // Soltar onde já está não faz nada, a não ser copiar de propósito.
            if itens.iter().any(|p| dentro(p, d)) || (!copia && itens.iter().all(|p| p.parent().is_some_and(|p| mesmo(p, d)))) {
                return Efeito::Nada;
            }
            if copia {
                Efeito::Copiar
            } else {
                Efeito::Mover
            }
        }
    }
}
fn mesmo_disco(a: &Path, b: &Path) -> bool {
    let raiz = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().trim_start_matches(r"\\?\").to_lowercase());
    raiz(a) == raiz(b)
}
impl Mesa {
    pub fn em(&self, p: (f32, f32)) -> Option<&Zona> {
        self.zonas.iter().rev().find(|z| z.ret.contem(p))
    }
}

thread_local! {
    /// Desenha a miniatura de quem arrasta. Só existe na linha da janela.
    static AJUDA: RefCell<Option<IDropTargetHelper>> = const { RefCell::new(None) };
}
fn ajuda(f: impl FnOnce(&IDropTargetHelper) -> Result<()>) {
    let a = AJUDA.with(|a| a.borrow().clone());
    if let Some(a) = a {
        let _ = f(&a);
    }
}
pub type MesaDividida = Arc<Mutex<Mesa>>;
pub fn mesa(m: &MesaDividida) -> MutexGuard<'_, Mesa> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
#[implement(IDropTarget)]
struct Porta {
    h: isize,
    mesa: MesaDividida,
    canal: Canal,
    direito: AtomicBool,
}
impl Porta {
    fn punho(&self) -> Punho {
        Punho { h: HWND(self.h as _) }
    }
    fn ponto(&self, p: &POINTL) -> (f32, f32) {
        let mut q = POINT { x: p.x, y: p.y };
        unsafe {
            let _ = ScreenToClient(self.punho().h, &mut q);
        }
        let e = self.punho().escala();
        (q.x as f32 / e, q.y as f32 / e)
    }
    fn passar(&self, t: MODIFIERKEYS_FLAGS, p: &POINTL, aceita: DROPEFFECT, itens: Option<Arc<Vec<PathBuf>>>) -> DROPEFFECT {
        let em = self.ponto(p);
        let mut m = mesa(&self.mesa);
        let itens = itens.or_else(|| m.fora.as_ref().map(|f| f.itens.clone())).unwrap_or_default();
        let mods = Mods { ctrl: t.contains(MK_CONTROL), shift: t.contains(MK_SHIFT), alt: false };
        let mut e = m.em(em).map_or(Efeito::Nada, |z| efeito(&itens, &z.lugar, mods));
        // Quem arrasta pode não permitir mover, ou não permitir copiar.
        if e == Efeito::Mover && !aceita.contains(DROPEFFECT_MOVE) {
            e = Efeito::Copiar;
        }
        if e == Efeito::Copiar && !aceita.contains(DROPEFFECT_COPY) {
            e = if aceita.contains(DROPEFFECT_MOVE) { Efeito::Mover } else { Efeito::Nada };
        }
        m.fora = Some(Pairando { em, itens, efeito: e });
        self.punho().redesenhar();
        match e {
            Efeito::Nada => DROPEFFECT_NONE,
            Efeito::Mover => DROPEFFECT_MOVE,
            Efeito::Copiar => DROPEFFECT_COPY,
        }
    }
    fn sair(&self) {
        mesa(&self.mesa).fora = None;
        self.punho().redesenhar();
    }
}
impl IDropTarget_Impl for Porta_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, t: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: o Windows garante `e` válido durante a chamada.
        let aceita = unsafe { *e };
        self.direito.store(t.contains(MK_RBUTTON), Relaxed);
        let itens = d.as_ref().map(transferencia::de_dados).unwrap_or_default();
        let r = self.passar(t, p, aceita, Some(Arc::new(itens)));
        unsafe {
            *e = r;
        }
        if let Some(d) = d.as_ref() {
            ajuda(|a| unsafe { a.DragEnter(self.punho().h, d, &POINT { x: p.x, y: p.y }, r) });
        }
        Ok(())
    }
    fn DragOver(&self, t: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let r = self.passar(t, p, unsafe { *e }, None);
        unsafe {
            *e = r;
        }
        ajuda(|a| unsafe { a.DragOver(&POINT { x: p.x, y: p.y }, r) });
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        ajuda(|a| unsafe { a.DragLeave() });
        self.sair();
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, t: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let r = self.passar(t, p, unsafe { *e }, None);
        if let Some(d) = d.as_ref() {
            ajuda(|a| unsafe { a.Drop(d, &POINT { x: p.x, y: p.y }, r) });
        }
        let em = self.ponto(p);
        let lugar = mesa(&self.mesa).em(em).map(|z| z.lugar.clone());
        let itens = d.as_ref().map(transferencia::de_dados).unwrap_or_default();
        self.sair();
        let mut feito = DROPEFFECT_NONE;
        if let (Some(lugar), true) = (lugar, r != DROPEFFECT_NONE) {
            if itens.is_empty() {
                // Anexos e fotos de celular não têm caminho: a pasta do Windows sabe recebê-los.
                if let (Lugar::Pasta(p), Some(d)) = (&lugar, d.as_ref()) {
                    if let Err(e) = transferencia::soltar_na_pasta(d, p) {
                        self.canal.mandar(Novidade::Aviso(texto_do_erro(&e)));
                    }
                    feito = DROPEFFECT_COPY;
                }
            } else {
                self.canal.mandar(Novidade::Solto(Solto { itens, lugar, mover: r == DROPEFFECT_MOVE, perguntar: self.direito.load(Relaxed), em }));
                // Quem move somos nós. Dizer "copiei" impede a origem de apagar antes da hora.
                feito = DROPEFFECT_COPY;
            }
        }
        unsafe {
            *e = feito;
        }
        Ok(())
    }
}
/// Passa a aceitar coisas de outros programas. Chame uma vez, na linha da janela.
pub fn receber(p: Punho, mesa: MesaDividida, canal: Canal) {
    if !p.existe() {
        return;
    }
    unsafe {
        AJUDA.with(|a| *a.borrow_mut() = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok());
        let t: IDropTarget = Porta { h: p.h.0 as isize, mesa, canal, direito: AtomicBool::new(false) }.into();
        let _ = RegisterDragDrop(p.h, &t);
    }
}
pub fn parar_de_receber(p: Punho) {
    if p.existe() {
        unsafe {
            let _ = RevokeDragDrop(p.h);
            AJUDA.with(|a| *a.borrow_mut() = None);
        }
    }
}
/// Continua o arraste fora da janela. Só volta quando você soltar.
pub fn levar_para_fora(p: Punho, itens: &[Alvo]) -> Fora {
    if transferencia::em_teste() {
        return Fora::Nada;
    }
    let Ok(d) = transferencia::dados(itens) else { return Fora::Nada };
    let e = unsafe { SHDoDragDrop(Some(p.h), &d, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK) };
    match e {
        Ok(e) if e.contains(DROPEFFECT_MOVE) => Fora::Moveu,
        Ok(e) if e != DROPEFFECT_NONE => Fora::Copiou,
        _ => Fora::Nada,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn regra_do_windows() {
        let v = [PathBuf::from(r"C:\a\x.txt")];
        let (p, n) = (|s: &str| Lugar::Pasta(s.into()), Mods::default());
        let (ctrl, shift) = (Mods { ctrl: true, ..n }, Mods { shift: true, ..n });
        assert_eq!(efeito(&v, &p(r"C:\b"), n), Efeito::Mover);
        assert_eq!(efeito(&v, &p(r"D:\b"), n), Efeito::Copiar);
        assert_eq!(efeito(&v, &p(r"C:\b"), ctrl), Efeito::Copiar);
        assert_eq!(efeito(&v, &p(r"D:\b"), shift), Efeito::Mover);
        assert_eq!(efeito(&v, &p(r"C:\a"), n), Efeito::Nada);
        assert_eq!(efeito(&v, &p(r"C:\a"), ctrl), Efeito::Copiar);
        assert_eq!(efeito(&[PathBuf::from(r"C:\a")], &p(r"C:\a\b"), n), Efeito::Nada);
        assert_eq!(efeito(&v, &p(r"\\casa\fotos"), n), Efeito::Copiar);
        assert_eq!(efeito(&v, &Lugar::Lixeira, n), Efeito::Mover);
    }
}
