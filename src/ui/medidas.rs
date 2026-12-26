//! Memória e processador gastos por este programa, para os ensaios com janelas de verdade.
//! `unsafe` aqui: perguntas ao Windows sobre o próprio processo e a fila de mensagens da linha.
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::*,
    System::{ProcessStatus::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

pub fn memoria() -> usize {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    c.PrivateUsage / 1024
}
/// Milissegundos de processador gastos até agora.
pub fn gasto() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d);
    }
    [t[2], t[3]].iter().map(|f| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10_000.0).sum()
}
/// Atende as mensagens por este tempo.
pub fn passar(ms: u64) {
    let fim = Instant::now() + Duration::from_millis(ms);
    loop {
        let falta = fim.saturating_duration_since(Instant::now()).as_millis() as u32;
        unsafe {
            let mut m = MSG::default();
            while Instant::now() < fim && PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if falta == 0 {
                return;
            }
            MsgWaitForMultipleObjects(None, false, falta, QS_ALLINPUT);
        }
    }
}
