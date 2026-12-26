//! Processador e memória em uso, de dois em dois segundos e só enquanto o módulo está na barra. O resto (placa de vídeo, discos, rede,
//! temperaturas e quem gasta mais) só é medido com o painel aberto.
//! `unsafe` aqui: duas consultas do Windows que preenchem estruturas nossas.
use super::correio::{Correio, Novidade};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::Win32::{Foundation::FILETIME, System::SystemInformation::*, System::Threading::GetSystemTimes};
use winshell::processos::{agrupar, calor, Geral, Grupo, Medidor};

/// Quantas medidas ficam guardadas: dois minutos.
pub const GUARDA: usize = 60;
pub type Historia = Arc<Mutex<VecDeque<(u8, u8)>>>;
/// Soltar isto para a medição.
pub struct Medida(Arc<AtomicBool>);
impl Drop for Medida {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}
fn tempos() -> (u64, u64) {
    let mut t = [FILETIME::default(); 3];
    let [o, k, u] = &mut t;
    unsafe {
        let _ = GetSystemTimes(Some(o), Some(k), Some(u));
    }
    let n = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    // O tempo do núcleo já inclui o ocioso.
    (n(&t[0]), n(&t[1]) + n(&t[2]))
}
fn por_cento(a: (u64, u64), b: (u64, u64)) -> u8 {
    let total = b.1.saturating_sub(a.1);
    if total == 0 {
        return 0;
    }
    (100 - (b.0.saturating_sub(a.0).min(total) * 100 / total)) as u8
}
/// Um programa e o que ele gasta.
#[derive(Clone, Debug, PartialEq)]
pub struct Gasto {
    pub caminho: String,
    pub nome: String,
    pub cpu: f64,
    pub memoria: u64,
    pub janela: Option<isize>,
}
/// O que o painel mostra além dos dois números da barra.
#[derive(Clone, Debug, Default)]
pub struct Detalhe {
    pub geral: Geral,
    /// Os que mais usam o processador e os que mais usam a memória.
    pub maiores: [Vec<Gasto>; 2],
}
pub const MAIORES: usize = 5;
fn maiores(l: Vec<Grupo>) -> [Vec<Gasto>; 2] {
    let mut l: Vec<Gasto> = l
        .into_iter()
        .map(|g| Gasto { caminho: g.caminho, nome: g.nome, cpu: g.cpu, memoria: g.memoria, janela: g.janelas.first().copied() })
        .collect();
    let mut por = |f: fn(&Gasto) -> f64| {
        l.sort_by(|a, b| f(b).total_cmp(&f(a)).then_with(|| b.memoria.cmp(&a.memoria)));
        l.iter().take(MAIORES).cloned().collect()
    };
    [por(|g| g.cpu), por(|g| g.memoria as f64)]
}
/// Mede tudo a cada segundo e meio, até a `Medida` ser solta.
pub fn detalhar(c: Correio) -> Medida {
    let p = Arc::new(AtomicBool::new(false));
    let q = p.clone();
    let _ = std::thread::Builder::new().name("detalhe".into()).spawn(move || {
        let contou: Arc<Mutex<Vec<calor::Medida>>> = Arc::default();
        // Abrir e fechar o painel na mesma hora não chega a ligar o leitor de temperaturas.
        let (mut leitor, mut n) = (None, 0u32);
        let (mut m, mut s) = (Medidor::default(), calor::Sensores::default());
        while !q.load(Relaxed) {
            // As contas precisam de dois momentos: o primeiro vem logo.
            for _ in 0..if n == 0 { 3 } else { 15 } {
                std::thread::sleep(Duration::from_millis(100));
                if q.load(Relaxed) {
                    return;
                }
            }
            n += 1;
            let a = m.medir();
            let remoto = contou.lock().map(|r| r.clone()).unwrap_or_default();
            let geral = Geral { calores: s.ler(&remoto), ..a.geral };
            if !c.mandar(Novidade::Detalhe(Box::new(Detalhe { geral, maiores: maiores(agrupar(&a.processos)) }))) {
                return;
            }
            leitor.get_or_insert_with(|| calor::Leitor::ligar(contou.clone()));
        }
    });
    Medida(p)
}
pub fn medir(c: Correio, historia: Historia) -> Medida {
    let p = Arc::new(AtomicBool::new(false));
    let q = p.clone();
    let _ = std::thread::Builder::new().name("uso".into()).stack_size(128 * 1024).spawn(move || {
        let (mut antes, mut disse) = (tempos(), None);
        std::thread::sleep(Duration::from_millis(400));
        while !q.load(Relaxed) {
            let t = tempos();
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            unsafe {
                let _ = GlobalMemoryStatusEx(&mut m);
            }
            let agora = (por_cento(antes, t), m.dwMemoryLoad.min(100) as u8);
            antes = t;
            if let Ok(mut h) = historia.lock() {
                h.push_back(agora);
                while h.len() > GUARDA {
                    h.pop_front();
                }
            }
            if disse != Some(agora) {
                disse = Some(agora);
                if !c.mandar(Novidade::Uso { processador: agora.0, memoria: agora.1 }) {
                    return;
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    Medida(p)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn conta() {
        assert_eq!(por_cento((0, 0), (75, 100)), 25);
        assert_eq!(por_cento((5, 5), (5, 5)), 0);
        assert_eq!(por_cento((0, 0), (200, 100)), 0);
        let t = tempos();
        assert!(t.1 >= t.0);
    }
    #[test]
    fn os_que_mais_gastam() {
        let g = |n: &str, cpu, memoria| Grupo { nome: n.into(), cpu, memoria, ..Default::default() };
        let l = (0..9).map(|i| g(&i.to_string(), i as f64, 100 - i)).collect();
        let [c, m] = maiores(l);
        let n = |v: &[Gasto]| v.iter().map(|g| g.nome.clone()).collect::<String>();
        assert_eq!((n(&c), n(&m)), ("87654".into(), "01234".into()));
    }
}
