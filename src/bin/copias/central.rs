//! O programa de verdade: uma janela oculta que ouve a barra e o serviço, e o painel, que nasce ao abrir e morre ao fechar.
//! `unsafe` aqui: mensagens e janelas do Windows, sempre na linha da tela, que é a única que toca em `Central`.
use crate::{
    estado::{Acao, Estado, CHEGOU},
    servico::Situacao,
    tela,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Threading::GetCurrentProcessId,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use winshell::{
    barra::Barra,
    copias::{porteiro, recado},
    lugares::{self, Tela},
    programas,
    ui::{self, painel::VAO, *},
};

/// O painel perdeu o teclado.
const PERDEU: u32 = WM_APP + 3;
const ATUALIZAR: u32 = WM_APP + 4;
/// Relógio: a janela de antes voltou e já se pode colar?
const COLAR: usize = 1;

pub struct Central {
    pub e: RefCell<Estado>,
    h: HWND,
    /// Teste: fora da tela, sem teclado e sem falar com a barra.
    ensaio: bool,
    pub painel: Cell<Option<Punho>>,
    /// Onde você estava antes de abrir.
    antes: Cell<isize>,
    /// Quando o painel fechou por perder o teclado.
    perdeu: Cell<f64>,
    /// Tentativas de colar que ainda restam.
    colando: Cell<u8>,
    dito: Cell<Option<recado::Estado>>,
    contadas: Cell<u32>,
    nascendo: Cell<bool>,
}
thread_local!(static CENTRAL: RefCell<Option<Rc<Central>>> = const { RefCell::new(None) });
fn atual() -> Option<Rc<Central>> {
    CENTRAL.with(|c| c.try_borrow().ok()?.clone())
}
fn frente() -> HWND {
    unsafe { GetForegroundWindow() }
}
fn nossa(h: HWND) -> bool {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut p));
        p == GetCurrentProcessId()
    }
}

impl Central {
    /// `None` se o estado estiver em uso, o que só acontece se o Windows nos chamar no meio de um quadro.
    pub fn com<R>(&self, f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
        let mut e = self.e.try_borrow_mut().ok()?;
        e.agora = e.passou();
        Some(f(&mut e))
    }
    fn postar(&self, m: u32) {
        unsafe {
            let _ = PostMessageW(Some(self.h), m, WPARAM(0), LPARAM(0));
        }
    }
    fn em(&self, relogio: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.h), relogio, ms, None);
        }
    }
    fn executar(&self, a: Acao) {
        if self.ensaio {
            return;
        }
        match a {
            Acao::Pedir(p) => {
                let s = self.com(|e| e.servico.clone()).flatten();
                if let Some(s) = s {
                    s.pedir(p);
                }
            }
            Acao::Devolver => self.devolver(),
            Acao::Abrir(alvo) => programas::abrir(&alvo, None, false),
        }
    }
    /// O que foi decidido fora de um quadro.
    pub fn cumprir(self: &Rc<Self>) {
        for a in self.com(|e| std::mem::take(&mut e.acoes)).unwrap_or_default() {
            self.executar(a);
        }
        self.atualizar();
    }
    /// A janela segue o estado, e a barra fica sabendo.
    fn atualizar(self: &Rc<Self>) {
        let Some(aberto) = self.com(|e| {
            e.mudou = false;
            e.aberto
        }) else {
            return self.postar(ATUALIZAR);
        };
        if self.nascendo.get() {
            return self.postar(ATUALIZAR);
        }
        match (aberto, self.painel.get().filter(Punho::existe)) {
            (true, None) => self.nascer(),
            (true, Some(p)) => p.redesenhar(),
            (false, Some(p)) => {
                if frente() == p.h {
                    self.devolver();
                }
                self.painel.set(None);
                p.mostrar(false);
                p.fechar();
            }
            (false, None) => {}
        }
        self.dizer();
    }
    /// No meio do monitor principal, abaixo da barra.
    fn nascer(self: &Rc<Self>) {
        let mut t = Tela::principal();
        if self.ensaio {
            t.r.left -= 12000;
            t.r.right -= 12000;
        }
        let r = lugar(t.tamanho(), Barra::ler().altura as f32);
        self.com(|e| e.escala = t.escala());
        self.nascendo.set(true);
        let p = ui::abrir(
            Opcoes {
                classe: "WinshellCopiasPainel",
                titulo: t!("What you copied"),
                l: r.l,
                a: r.a,
                tipo: Tipo::Flutuante { foco: !self.ensaio },
                encerra: false,
                oculta: true,
                ..Default::default()
            },
            Painel(self.clone()),
        );
        self.nascendo.set(false);
        let Ok(p) = p else {
            self.com(|e| e.soltar());
            return;
        };
        self.painel.set(Some(p));
        lugares::por(p, t.na_tela(r), t.dpi, unsafe { GetDpiForWindow(p.h) });
        lugares::mostrar_em_cima(p.h, true);
        if !self.ensaio {
            lugares::por_na_frente(p.h);
        }
    }
    fn dizer(&self) {
        if self.ensaio {
            return;
        }
        let Some((agora, novas)) = self.com(|e| {
            let parado = !matches!(e.situacao, Situacao::Pronta | Situacao::Ligando);
            (recado::Estado { aberto: e.aberto && !e.fechando, parado, saindo: false }, e.novas)
        }) else {
            return;
        };
        if self.dito.replace(Some(agora)) != Some(agora) {
            recado::mandar(recado::BARRA, recado::ESTADO, agora.numero(), 0);
        }
        if self.contadas.replace(novas) != novas {
            recado::mandar(recado::BARRA, recado::NOVA, 0, 0);
        }
    }
    /// Só devolve o que é nosso: se outro programa já veio para a frente, ele fica.
    fn devolver(&self) {
        let a = HWND(self.antes.get() as _);
        unsafe {
            if !self.ensaio && nossa(frente()) && !nossa(a) && IsWindowVisible(a).as_bool() && !IsIconic(a).as_bool() {
                let _ = SetForegroundWindow(a);
            }
        }
    }
    /// O item já está na área de transferência: cola assim que a janela de antes voltar e as teclas do atalho subirem.
    fn colar(&self) {
        let n = self.colando.get().saturating_sub(1);
        self.colando.set(n);
        let solta = |v: &VIRTUAL_KEY| unsafe { GetAsyncKeyState(v.0 as i32) } >= 0;
        let teclas = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_RETURN, VK_LBUTTON];
        let f = frente();
        if f.0 as isize == self.antes.get() && !nossa(f) && teclas.iter().all(solta) {
            porteiro::colar_na_frente();
        } else if n > 0 {
            self.em(COLAR, 20);
        }
    }
    fn alternar(self: &Rc<Self>, antes: isize) {
        // O aperto que tirou o teclado do painel não é um pedido para abri-lo de novo.
        if self.com(|e| e.agora).unwrap_or(0.0) - self.perdeu.get() < 0.25 {
            return;
        }
        let f = frente();
        if antes != 0 {
            self.antes.set(antes);
        } else if !nossa(f) {
            self.antes.set(f.0 as isize);
        }
        self.com(|e| e.alternar());
        self.cumprir();
    }
    fn mensagem(self: &Rc<Self>, m: u32, w: usize, l: isize) -> Option<isize> {
        // No meio de um quadro o estado está em uso: a mensagem volta para a fila.
        if (WM_APP..WM_APP + 0x100).contains(&m) && self.e.try_borrow_mut().is_err() {
            unsafe {
                let _ = PostMessageW(Some(self.h), m, WPARAM(w), LPARAM(l));
            }
            return Some(0);
        }
        match m {
            CHEGOU => {
                let mudou = self.com(|e| e.receber() || e.mudou) == Some(true);
                if self.com(|e| std::mem::take(&mut e.pronto) && std::mem::take(&mut e.colar)) == Some(true) {
                    self.colando.set(75);
                    self.em(COLAR, 20);
                }
                if mudou {
                    self.cumprir();
                }
            }
            recado::ALTERNAR => self.alternar(l),
            recado::OI => {
                self.dito.set(None);
                self.dizer();
            }
            PERDEU => {
                self.com(|e| {
                    if e.aberto && !e.fechando {
                        self.perdeu.set(e.agora);
                        e.fechar();
                    }
                });
                self.cumprir();
            }
            ATUALIZAR => self.cumprir(),
            WM_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.h), w);
                }
                if w == COLAR {
                    self.colar();
                }
            }
            // O lugar dele mudou: abre de novo quando você pedir.
            WM_DISPLAYCHANGE => {
                self.com(|e| e.fechar());
                self.cumprir();
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.h);
            },
            WM_DESTROY => unsafe {
                if !self.ensaio {
                    recado::mandar(recado::BARRA, recado::ESTADO, recado::Estado { saindo: true, ..Default::default() }.numero(), 0);
                }
                if let Some(p) = self.painel.take() {
                    let _ = DestroyWindow(p.h);
                }
                PostQuitMessage(0);
            },
            _ => return None,
        }
        Some(0)
    }
}
/// Abaixo da barra, um pouco acima do meio, sempre cabendo.
fn lugar((l, a): (f32, f32), barra: f32) -> Ret {
    let y = barra + VAO;
    let (pl, pa) = (tela::LARGURA.min(l - 16.0), tela::ALTURA.min(a - y - VAO - 12.0));
    ret((l - pl) / 2.0, ((a - pa) * 0.42).max(y), pl, pa)
}

struct Painel(Rc<Central>);
impl App for Painel {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.0.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        if e.aberto {
            let r = q.area;
            tela::painel(q, &mut e, r);
        }
        for a in std::mem::take(&mut e.acoes) {
            let c = c.clone();
            q.depois(a.nome(), move |_| c.executar(a));
        }
        if std::mem::take(&mut e.mudou) {
            let c = c.clone();
            q.depois("atualizar", move |_| c.atualizar());
        }
    }
    fn dispositivo_novo(&mut self) {
        if let Ok(mut e) = self.0.e.try_borrow_mut() {
            e.sem_imagens();
        }
    }
    fn mensagem(&mut self, _: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        // Clicaram fora ou outro programa veio para a frente.
        if m == WM_ACTIVATE && w & 0xFFFF == 0 {
            self.0.postar(PERDEU);
        }
        None
    }
}

unsafe extern "system" fn ouvir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = atual().filter(|c| c.h == h).and_then(|c| c.mensagem(m, w.0, l.0)) {
        return LRESULT(r);
    }
    DefWindowProcW(h, m, w, l)
}
pub fn nova(classe: PCWSTR, ensaio: bool, amostra: bool) -> Result<Rc<Central>> {
    let inst = winshell::tela::iniciar()?;
    let h = unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ouvir), hInstance: inst, lpszClassName: classe, ..Default::default() });
        CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, classe, w!("winshell"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?
    };
    let c = Rc::new(Central {
        e: RefCell::new(Estado::novo(amostra)),
        h,
        ensaio,
        painel: Cell::new(None),
        antes: Cell::new(0),
        perdeu: Cell::new(-1.0),
        colando: Cell::new(0),
        dito: Cell::new(None),
        contadas: Cell::new(0),
        nascendo: Cell::new(false),
    });
    CENTRAL.with(|x| *x.borrow_mut() = Some(c.clone()));
    Ok(c)
}
pub fn acabar() {
    CENTRAL.with(|x| x.borrow_mut().take());
}

pub fn correr(args: &[String]) -> Result<()> {
    let tem = |s: &str| args.iter().any(|a| a == s);
    if let Some(h) = recado::achar(recado::COPIAS) {
        unsafe {
            if tem("--sair") {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            } else if tem("--abrir") {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                recado::mandar(recado::COPIAS, recado::ALTERNAR, 0, 0);
            }
        }
        return Ok(());
    }
    if tem("--sair") || winshell::tela::reabrir_sem_administrador() {
        return Ok(());
    }
    // Ao entrar no Windows a barra pode nos pedir outra vez antes de a primeira ter janela, e o histórico guardado só se abre para um.
    let pedido = if tem("--abrir") { recado::ALTERNAR } else { recado::OI };
    let Some(_unico) = winshell::tela::unico(w!("Local\\winshell-copias"), || recado::mandar(recado::COPIAS, pedido, 0, 0)) else { return Ok(()) };
    let c = nova(recado::COPIAS, false, false)?;
    // A chave e o que você copiou ficam na memória deste programa.
    porteiro::proteger_processo();
    crate::teclado::vigiar();
    c.com(|e| {
        e.ligar();
        e.correio.entregar_em(c.h);
    });
    c.dizer();
    if tem("--abrir") {
        c.alternar(0);
    }
    laco();
    acabar();
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cabe_sempre() {
        for (l, a) in [(1920.0, 1080.0), (1280.0, 720.0), (800.0, 600.0), (640.0, 400.0)] {
            let r = lugar((l, a), 44.0);
            assert!(r.x >= 8.0 && r.y >= 52.0 && r.direita() <= l - 8.0 && r.base() <= a - 8.0, "{l} {a}: {r:?}");
        }
    }
}
