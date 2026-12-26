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

// Medidas de velocidade ----------------------------------------------------------------------------------------------------
/// Repete `f` e escreve uma linha para `examples/medidas.rs`: nome, milésimos de milissegundo (mediana e a melhor) e repetições.
/// Só os testes `medir_…` chamam; eles ficam fora do `cargo test` comum.
pub fn cronometrar<T>(nome: &str, mut f: impl FnMut() -> T) {
    // A primeira vez paga o que só acontece uma vez.
    std::hint::black_box(f());
    let (desde, mut v) = (Instant::now(), vec![]);
    while v.len() < 9 || (desde.elapsed() < Duration::from_millis(500) && v.len() < 4000) {
        let t = Instant::now();
        std::hint::black_box(f());
        v.push(t.elapsed().as_nanos() as f64 / 1000.0);
        if desde.elapsed() > Duration::from_secs(8) && v.len() >= 3 {
            break;
        }
    }
    v.sort_by(f64::total_cmp);
    println!("medida\t{nome}\t{:.2}\t{:.2}\t{}", v[v.len() / 2], v[0], v.len());
}
/// Nomes de arquivo variados e sempre iguais entre uma medida e outra.
pub fn nomes(n: usize) -> Vec<String> {
    const P: [&str; 16] = ["Relatório", "foto", "IMG", "Orçamento", "notas", "backup", "Projeto", "apresentação", "contrato", "música", "index", "main", "README", "Fatura", "planilha", "vídeo"];
    const F: [&str; 10] = ["pdf", "jpg", "docx", "rs", "txt", "xlsx", "png", "mp4", "zip", "json"];
    let mut s = 0x9e37_79b9u32;
    (0..n)
        .map(|i| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let (a, b, c) = (s as usize, (s >> 8) as usize, (s >> 16) as usize);
            format!("{} {} {i} {}.{}", P[a % 16], P[b % 16], c % 97, F[c % 10])
        })
        .collect()
}
/// Uma árvore de pastas de teste, feita uma vez e guardada na pasta temporária: `pastas` pastas com `cada` arquivos vazios.
pub fn arvore(pastas: usize, cada: usize) -> std::path::PathBuf {
    let r = std::env::temp_dir().join(format!("winshell-medidas-{pastas}-{cada}"));
    if r.join("pronta").exists() {
        return r;
    }
    let l = nomes(cada);
    for p in 0..pastas {
        // Vinte por nível: larga e funda como uma pasta de projetos.
        let d = r.join("raiz").join(format!("grupo {}", p / 400)).join(format!("parte {}", p / 20 % 20)).join(format!("pasta {}", p % 20));
        let _ = std::fs::create_dir_all(&d);
        for n in &l {
            let _ = std::fs::write(d.join(n), []);
        }
    }
    let _ = std::fs::write(r.join("pronta"), []);
    r
}
