//! Prova de janelas flutuantes: uma barra e um painel que abre e fecha muitas vezes, fora da área visível. Imprime o que mediu.
use std::{cell::RefCell, rc::Rc, time::Instant};
use winshell::ui::*;
use windows::Win32::{Foundation::RECT, System::{ProcessStatus::*, Threading::GetCurrentProcess}, UI::WindowsAndMessaging::GetForegroundWindow};

#[derive(Default)]
struct Comum { ciclos: u32, quadros_painel: u32, painel: Option<Punho>, abriu: Option<Instant>, tempos: Vec<f32> }
struct Barra(Rc<RefCell<Comum>>);
struct Painel(Rc<RefCell<Comum>>);

fn memoria() -> usize { let mut c = PROCESS_MEMORY_COUNTERS_EX::default(); unsafe { let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32); } c.PrivateUsage / 1024 }

impl App for Barra {
    fn quadro(&mut self, q: &mut Quadro) {
        let r = q.area; q.vidro(r, 31.0); q.d.caixa(r, 31.0, q.t.fundo); q.acordar_em(0.05); let c = self.0.clone(); if q.evento().is_some() { return; }
        let aberto = c.borrow().painel; let ciclos = c.borrow().ciclos;
        match aberto {
            None if ciclos < 40 => { q.depois("abrir painel", move |_| { let t = Instant::now(); c.borrow_mut().abriu = Some(t); if let Ok(p) = abrir(Opcoes { classe: "WinshellProvaPainel", titulo: "painel", l: 420.0, a: 560.0, tipo: Tipo::Flutuante { foco: false }, encerra: false, oculta: true, ..Default::default() }, Painel(c.clone())) { p.por(RECT { left: -4000, top: -4000, right: -3580, bottom: -3440 }); p.mostrar(true); c.borrow_mut().painel = Some(p); } }); }
            None => { println!("40 ciclos; memoria {} KB", memoria()); let t = &c.borrow().tempos; println!("abrir: media {:.1} ms, pior {:.1} ms; quadros do painel {}", t.iter().sum::<f32>() / t.len() as f32, t.iter().cloned().fold(0.0, f32::max), c.borrow().quadros_painel); println!("em primeiro plano sou eu? {}", unsafe { GetForegroundWindow() } == q.punho.h); q.punho.fechar(); }
            Some(p) => { let mut c = c.borrow_mut(); if let Some(t) = c.abriu.take() { let ms = t.elapsed().as_secs_f32() * 1000.0; c.tempos.push(ms); } c.ciclos += 1; if c.ciclos % 10 == 1 { println!("ciclo {}: {} KB, painel existe {}", c.ciclos, memoria(), p.existe()); } c.painel = None; p.fechar(); }
        }
    }
}
impl App for Painel { fn quadro(&mut self, q: &mut Quadro) { let r = q.area; q.vidro(r, 20.0); q.d.caixa(r, 20.0, q.t.fundo); let v = q.entrada(id("abre"), 0.0); q.d.texto(r, "painel", &Estilo::novo(20.0 + 10.0 * v).centro(), q.t.texto); self.0.borrow_mut().quadros_painel += 1; } }

fn main() -> windows::core::Result<()> {
    winshell::tela::iniciar()?; if std::env::args().any(|a| a == "--processador") { gpu::usar_processador(); } let c = Rc::new(RefCell::new(Comum::default())); println!("antes de tudo: {} KB", memoria());
    let b = abrir(Opcoes { classe: "WinshellProvaBarra", titulo: "barra", l: 600.0, a: 62.0, tipo: Tipo::Flutuante { foco: false }, oculta: true, ..Default::default() }, Barra(c))?; b.por(RECT { left: -4000, top: -3000, right: -3400, bottom: -2938 }); b.mostrar(true); println!("barra pronta: {} KB", memoria()); laco(); println!("fim"); Ok(())
}
