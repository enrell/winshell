//! Arrastar e soltar. Dentro da janela o arraste é nosso; quando o mouse sai dela, vira um arraste do Windows, e o que
//! vem de fora entra pelo mesmo caminho. Os lugares que aceitam são anotados a cada quadro.
//! `unsafe` aqui: a interface de arrastar do Windows, toda na linha da janela.
use super::{
    enderecos::*,
    fundo::*,
    operacoes::{anotacao, por_extenso, Alvo},
    transferencia,
};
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
        // O que já está lá não vai para lá de novo.
        Lugar::Lixeira if itens.iter().any(|p| anotacao(p).is_some()) => Efeito::Nada,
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
/// O 7-Zip e outros arrastam uma cópia que fizeram na pasta temporária, e a apagam assim que soltar termina.
fn de_passagem(itens: &[PathBuf], temp: &Path) -> bool {
    let temp = por_extenso(temp);
    itens.iter().map(|p| por_extenso(p)).any(|p| !mesmo(&p, &temp) && dentro(&temp, &p))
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
        let aceita = unsafe { *e };
        let r = self.passar(t, p, aceita, None);
        if let Some(d) = d.as_ref() {
            ajuda(|a| unsafe { a.Drop(d, &POINT { x: p.x, y: p.y }, r) });
        }
        let em = self.ponto(p);
        let lugar = mesa(&self.mesa).em(em).map(|z| z.lugar.clone());
        let itens = d.as_ref().map(transferencia::de_dados).unwrap_or_default();
        self.sair();
        let mut feito = DROPEFFECT_NONE;
        if let (Some(lugar), true) = (lugar, r != DROPEFFECT_NONE) {
            let perguntar = self.direito.load(Relaxed);
            // Se só dá para copiar, não há o que perguntar.
            let some = !(perguntar && aceita.contains(DROPEFFECT_MOVE)) && de_passagem(&itens, &std::env::temp_dir());
            match (&lugar, d.as_ref()) {
                // Anexos e fotos de celular não têm caminho, e o que está de passagem some logo depois daqui. A pasta do Windows sabe receber os
                // dois, e só responde com tudo copiado.
                (Lugar::Pasta(p), Some(d)) if itens.is_empty() || some => match transferencia::soltar_na_pasta(d, p, r == DROPEFFECT_MOVE) {
                    Ok(()) => feito = DROPEFFECT_COPY,
                    Err(e) => drop(self.canal.mandar(Novidade::Aviso(texto_do_erro(&e)))),
                },
                _ if itens.is_empty() => {}
                _ => {
                    self.canal.mandar(Novidade::Solto(Solto { itens, lugar, mover: r == DROPEFFECT_MOVE, perguntar, em }));
                    // Quem move somos nós. Dizer "copiei" impede a origem de apagar antes da hora.
                    feito = DROPEFFECT_COPY;
                }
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
        // O que já está lá não vai para lá de novo.
        assert_eq!(efeito(&[PathBuf::from(r"C:\$Recycle.Bin\S-1\$RX1.txt")], &Lugar::Lixeira, n), Efeito::Nada);
    }
    /// O que um programa como o 7-Zip arrasta: só os nomes dos arquivos.
    #[implement(IDataObject)]
    struct Nomes(Vec<PathBuf>);
    impl IDataObject_Impl for Nomes_Impl {
        fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
            self.QueryGetData(f).ok()?;
            let h = transferencia::na_memoria(&transferencia::lista_de_soltar(&self.0))?;
            Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: Default::default() })
        }
        fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
            // SAFETY: o Windows garante `f` válido durante a chamada.
            if unsafe { (*f).cfFormat } == CF_HDROP.0 { S_OK } else { DV_E_FORMATETC }
        }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
            let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            unsafe { SHCreateStdEnumFmtEtc(&[f]) }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
            E_NOTIMPL
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
            Err(E_NOTIMPL.into())
        }
        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }
    /// Solta os itens na pasta, como outro programa faria, e devolve o que a janela ficou sabendo.
    fn soltar(itens: Vec<PathBuf>, para: &Path, botao: MODIFIERKEYS_FLAGS, aceita: DROPEFFECT) -> (DROPEFFECT, Option<Solto>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let zona = Zona { ret: winshell::ui::ret(0.0, 0.0, 100.0, 100.0), lugar: Lugar::Pasta(para.into()) };
        let mesa = Arc::new(Mutex::new(Mesa { zonas: vec![zona], fora: None }));
        let canal = Canal { tx, av: Punho { h: HWND::default() }.avisador() };
        let (p, mut e) = (POINTL { x: 5, y: 5 }, aceita);
        // SAFETY: tudo é criado, usado e solto nesta linha.
        unsafe {
            let _ = OleInitialize(None);
            {
                let porta: IDropTarget = Porta { h: 0, mesa, canal, direito: AtomicBool::new(false) }.into();
                let d: IDataObject = Nomes(itens).into();
                porta.DragEnter(&d, botao, p, &mut e).unwrap();
                e = aceita;
                porta.Drop(&d, MODIFIERKEYS_FLAGS(0), p, &mut e).unwrap();
            }
            OleUninitialize();
        }
        let solto = rx.try_recv().ok().map(|n| match n {
            Novidade::Solto(s) => s,
            Novidade::Aviso(t) => panic!("{t}"),
            _ => unreachable!(),
        });
        (e, solto)
    }
    /// O 7-Zip apaga a pasta temporária dele assim que o soltar responde: o que não foi copiado até ali se perde.
    #[test]
    fn de_dentro_de_outro_programa_vem_inteiro() {
        for (n, aceita) in [DROPEFFECT_COPY, DROPEFFECT_COPY | DROPEFFECT_MOVE].into_iter().enumerate() {
            let m = crate::operacoes::provas::Mesa::nova(&format!("sete zip {n}"), &[("para/", "")]);
            let origem = m.join("7zE1");
            std::fs::create_dir_all(origem.join("pasta/sub")).unwrap();
            std::fs::write(origem.join("grande.bin"), vec![7; 4 << 20]).unwrap();
            for i in 0..30 {
                std::fs::write(origem.join(format!("pasta/sub/{i}.txt")), "x").unwrap();
            }
            let itens = vec![m.caminho("7zE1/grande.bin"), m.caminho("7zE1/pasta")];
            let (e, n) = soltar(itens, &m.caminho("para"), MK_LBUTTON, aceita);
            let _ = std::fs::remove_dir_all(&origem);
            assert_eq!(std::fs::metadata(m.join("para/grande.bin")).map(|m| m.len()).ok(), Some(4 << 20));
            assert_eq!(std::fs::read_dir(m.join("para/pasta/sub")).unwrap().count(), 30);
            assert!(e == DROPEFFECT_COPY && n.is_none(), "{e:?} {n:?}");
        }
    }
    /// O resto continua com a nossa cópia, que mostra o andamento e sabe desfazer; e com o botão direito o menu pergunta antes.
    #[test]
    fn o_que_fica_no_lugar_e_copiado_por_nos() {
        let m = crate::operacoes::provas::Mesa::nova("soltar", &[("de/a.txt", "a"), ("para/", "")]);
        let (longe, daqui) = (vec![PathBuf::from(r"C:\longe daqui\a.txt")], vec![m.caminho("de/a.txt")]);
        let tudo = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        for (itens, botao, aceita, mover, menu) in
            [(&longe, MK_LBUTTON, tudo, true, false), (&longe, MK_LBUTTON, DROPEFFECT_COPY, false, false), (&longe, MK_RBUTTON, DROPEFFECT_COPY, false, true), (&daqui, MK_RBUTTON, tudo, true, true)]
        {
            match soltar(itens.clone(), &m.caminho("para"), botao, aceita) {
                (DROPEFFECT_COPY, Some(s)) => assert_eq!((&s.itens, s.mover, s.perguntar), (itens, mover, menu)),
                x => panic!("{itens:?} {x:?}"),
            }
        }
        assert!(std::fs::read_dir(m.join("para")).unwrap().next().is_none());
    }
    #[test]
    fn na_pasta_temporaria() {
        let t = Path::new(r"C:\Users\Ana\AppData\Local\Temp\");
        let sim = |v: &[&str]| de_passagem(&v.iter().map(PathBuf::from).collect::<Vec<_>>(), t);
        assert!(sim(&[r"c:\users\ana\appdata\local\temp\7zE8\a.txt"]) && sim(&[r"D:\a.txt", r"C:\Users\Ana\AppData\Local\Temp\x"]));
        assert!(!sim(&[]) && !sim(&[r"C:\Users\Ana\AppData\Local\Temp"]) && !sim(&[r"C:\Users\Ana\AppData\Local\Temporario\a"]) && !sim(&[r"C:\Users\Ana"]));
    }
    /// Coisas de outro programa que ainda não são arquivos, como um anexo de e-mail, chegam sem nenhum caminho.
    #[test]
    fn sem_caminhos_so_copia() {
        let n = Mods::default();
        for m in [n, Mods { ctrl: true, ..n }, Mods { shift: true, ..n }] {
            assert_eq!(efeito(&[], &Lugar::Pasta(r"C:\b".into()), m), Efeito::Copiar);
            assert_eq!((efeito(&[], &Lugar::Fixar(0), m), efeito(&[], &Lugar::Aba(0), m)), (Efeito::Nada, Efeito::Nada));
        }
    }
    /// Com um nome comprido no meio, o `%TEMP%` pode vir curto (`MARIAC~1`), e o curto pode ser até o último nome.
    #[test]
    fn na_pasta_temporaria_de_nome_curto() {
        let m = crate::operacoes::provas::Mesa::nova("curto", &[("pasta temporaria do usuario/7zE8/a.txt", "a")]);
        let longa = m.caminho("pasta temporaria do usuario");
        let mut b = [0u16; 1024];
        let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&crate::itens::largo(&longa), Some(&mut b)) } as usize;
        let curta = PathBuf::from(String::from_utf16_lossy(&b[..n]));
        // Há discos que não criam nomes curtos.
        if n == 0 || curta == longa {
            return;
        }
        let igual = |a: PathBuf, b: PathBuf| assert_eq!(a.to_string_lossy().to_lowercase(), b.to_string_lossy().to_lowercase());
        igual(crate::operacoes::por_extenso(&curta), longa.clone());
        igual(crate::operacoes::por_extenso(&curta.join("novo.txt")), longa.join("novo.txt"));
        igual(crate::operacoes::por_extenso(&curta.join(r"7zE8\a.txt")), longa.join(r"7zE8\a.txt"));
        assert!(de_passagem(&[curta.join(r"7zE8\a.txt")], &curta) && de_passagem(&[longa.join(r"7zE8\a.txt")], &curta) && de_passagem(&[curta.join(r"7zE8\a.txt")], &longa));
        assert!(!de_passagem(std::slice::from_ref(&curta), &longa));
    }
}
