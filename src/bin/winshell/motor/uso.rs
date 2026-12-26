//! Processador e memória em uso, de dois em dois segundos e só enquanto algum dos dois módulos está na barra.
//! `unsafe` aqui: duas consultas do Windows que preenchem estruturas nossas.
use super::correio::{Correio, Novidade};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc,
};
use windows::Win32::{Foundation::FILETIME, System::SystemInformation::*, System::Threading::GetSystemTimes};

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
pub fn medir(c: Correio) -> Medida {
    let p = Arc::new(AtomicBool::new(false));
    let q = p.clone();
    let _ = std::thread::Builder::new().name("uso".into()).stack_size(128 * 1024).spawn(move || {
        let (mut antes, mut disse) = (tempos(), None);
        std::thread::sleep(std::time::Duration::from_millis(400));
        while !q.load(Relaxed) {
            let t = tempos();
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            unsafe {
                let _ = GlobalMemoryStatusEx(&mut m);
            }
            let agora = (por_cento(antes, t), m.dwMemoryLoad.min(100) as u8);
            antes = t;
            if disse != Some(agora) {
                disse = Some(agora);
                if !c.mandar(Novidade::Uso { processador: agora.0, memoria: agora.1 }) {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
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
}
