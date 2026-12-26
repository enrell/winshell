//! A suíte de medidas de velocidade, sem ferramenta de fora. Leva perto de um minuto e meio, fora a compilação.
//!
//!   cargo run --release --example medidas -- --gravar docs/benchmarks/0.2.0.tsv --base docs/benchmarks/0.1.0.tsv
//!
//! Três partes: as contas por dentro dos programas (os testes `medir_…`), o tempo de cada quadro (`--roteiro`, na memória) e o tempo
//! e a memória para abrir cada programa. Nada aparece na tela. `--programas PASTA` mede a abertura dos programas de outra pasta.
//! `unsafe` aqui: abrir um programa escondido, esperar por ele e perguntar a memória; todo punho é fechado no fim.
use std::{collections::HashMap, fmt::Write as _, path::Path, process::Command, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{ProcessStatus::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

struct Medida {
    nome: String,
    valor: f64,
    unidade: &'static str,
}
fn valor(v: f64, u: &str) -> String {
    match u {
        "us" if v >= 1000.0 => format!("{:.1} ms", v / 1000.0),
        "us" => format!("{v:.0} µs"),
        "kb" => format!("{:.1} MB", v / 1024.0),
        _ => format!("{v:.1} {u}"),
    }
}

/// Os testes `medir_…` de todos os programas, um de cada vez para um não atrapalhar o outro.
fn por_dentro(v: &mut Vec<Medida>) {
    let r = Command::new("cargo")
        .args(["test", "--offline", "--locked", "--profile", "medidas", "--lib", "--bins", "--", "--ignored", "medir_", "--nocapture", "--test-threads=1"])
        .output()
        .expect("cargo test");
    let t = String::from_utf8_lossy(&r.stdout);
    assert!(r.status.success(), "{t}\n{}", String::from_utf8_lossy(&r.stderr));
    for l in t.lines() {
        // O nome do teste vem na mesma linha.
        let Some(l) = l.split_once("medida\t").map(|x| x.1) else { continue };
        let c: Vec<&str> = l.split('\t').collect();
        v.push(Medida { nome: c[0].into(), valor: c[1].parse().unwrap(), unidade: "us" });
    }
}
/// Quanto custa desenhar um quadro inteiro de 1280 × 800.
fn quadros(v: &mut Vec<Medida>) {
    let r = Command::new("cargo").args(["build", "--offline", "--locked", "--profile", "medidas", "--bins"]).status().expect("cargo build");
    assert!(r.success());
    let pasta = std::env::var("CARGO_TARGET_DIR").unwrap_or("target".into());
    for (nome, exe, args) in [
        ("Bar and launcher", "winshell", &["--amostra"][..]),
        ("Files", "winshell-arquivos", &["C:\\Windows\\System32"]),
        ("Settings", "winshell-ajustes", &["--exemplo"]),
        ("Tasks", "winshell-tarefas", &["--exemplo"]),
        ("Clipboard", "winshell-copias", &["--amostra"]),
    ] {
        let r = Command::new(Path::new(&pasta).join("medidas").join(format!("{exe}.exe")))
            .args(["--roteiro", "tamanho 1280 800; assenta; espera 500; tempo; espera 1200; tempo"])
            .args(args)
            .output()
            .expect(exe);
        let t = String::from_utf8_lossy(&r.stdout);
        let ms = t.lines().rev().find_map(|l| l.strip_suffix(" ms cada")?.rsplit(' ').next()?.parse::<f64>().ok());
        if let Some(ms) = ms {
            v.push(Medida { nome: format!("{nome}: draw one frame"), valor: ms * 1000.0, unidade: "us" });
        }
    }
}
/// Abre escondido, espera ficar pronto e devolve o tempo em microssegundos e a memória em KB.
fn abrir(exe: &Path) -> Option<(f64, f64)> {
    unsafe {
        let s = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, dwFlags: STARTF_USESHOWWINDOW, wShowWindow: SW_HIDE.0 as u16, ..Default::default() };
        let mut p = PROCESS_INFORMATION::default();
        let mut linha: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
        let t = Instant::now();
        CreateProcessW(None, Some(PWSTR(linha.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &s, &mut p).ok()?;
        let espera = WaitForInputIdle(p.hProcess, 10_000);
        let pronto = t.elapsed().as_secs_f64() * 1e6;
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let leu = GetProcessMemoryInfo(p.hProcess, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok();
        // Já havia uma aberta: esta só passou o pedido adiante e saiu.
        let vivo = WaitForSingleObject(p.hProcess, 0) == WAIT_TIMEOUT;
        if vivo {
            let _ = TerminateProcess(p.hProcess, 0);
        }
        let _ = CloseHandle(p.hThread);
        let _ = CloseHandle(p.hProcess);
        (espera == 0 && leu && vivo).then_some((pronto, c.PrivateUsage as f64 / 1024.0))
    }
}
fn partida(pasta: &Path, v: &mut Vec<Medida>) {
    for (nome, exe) in [("Files", "winshell-arquivos"), ("Settings", "winshell-ajustes"), ("Images", "winshell-imagens"), ("Tasks", "winshell-tarefas"), ("Notes", "winshell-notas")] {
        let c = pasta.join(format!("{exe}.exe"));
        let mut l: Vec<(f64, f64)> = (0..6).filter_map(|_| abrir(&c)).skip(1).collect();
        if l.is_empty() {
            println!("{nome}: not measured (missing, or already open)");
            continue;
        }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let m = l[l.len() / 2];
        v.push(Medida { nome: format!("{nome}: open the window"), valor: m.0, unidade: "us" });
        v.push(Medida { nome: format!("{nome}: memory after opening"), valor: m.1, unidade: "kb" });
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let opcao = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let mut v = vec![];
    if !a.iter().any(|x| x == "--so-partida") {
        por_dentro(&mut v);
        quadros(&mut v);
    }
    let desta = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    partida(&opcao("--programas").map_or(desta, Into::into), &mut v);
    let base: HashMap<String, f64> = opcao("--base")
        .and_then(|b| std::fs::read_to_string(b).ok())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            Some((c.first()?.to_string(), c.get(1)?.parse().ok()?))
        })
        .collect();
    let (mut t, mut md) = (String::new(), String::from("| | Before | Now | |\n|---|---:|---:|---:|\n"));
    for m in &v {
        let _ = writeln!(t, "{}\t{:.2}\t{}", m.nome, m.valor, m.unidade);
        let antes = base.get(&m.nome);
        let quanto = antes.map_or(String::new(), |b| format!("{:.1}×", b / m.valor.max(0.01)));
        let _ = writeln!(md, "| {} | {} | {} | {quanto} |", m.nome, antes.map_or("–".into(), |b| valor(*b, m.unidade)), valor(m.valor, m.unidade));
    }
    println!("{md}");
    if let Some(g) = opcao("--gravar") {
        let _ = Path::new(&g).parent().map(std::fs::create_dir_all);
        std::fs::write(&g, t).unwrap();
    }
}
