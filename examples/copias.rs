//! Laboratório do porteiro: roda o de verdade numa estação de janelas isolada e tenta ler de várias formas.
//! Não toca na área de transferência, no mouse nem no teclado de quem usa o computador.
#[macro_use]
extern crate winshell;
use std::{
    fs,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    sync::{mpsc::channel, Arc, Mutex},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::SECURITY_ATTRIBUTES,
        System::{DataExchange::*, Memory::*, StationsAndDesktops::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};
use winshell::copias::{
    cofre::Cofre,
    item::Copia,
    permissoes::{Permissoes, Regra},
    porteiro::{self, Evento},
};

/// O serviço do programa do histórico, o mesmo arquivo que ele usa.
#[path = "../src/bin/copias/servico.rs"]
#[allow(dead_code)]
mod servico;
use servico::{Chegou, Pedido, Situacao};

const ISCA: &str = "ISCA-7f3a-segredo-de-teste";
fn ms(n: u64) {
    sleep(Duration::from_millis(n))
}
fn estacao() -> String {
    unsafe {
        let mut b = [0u16; 256];
        let Ok(e) = GetProcessWindowStation() else { return String::new() };
        let _ = GetUserObjectInformationW(HANDLE(e.0), UOI_NAME, Some(b.as_mut_ptr() as _), 512, None);
        String::from_utf16_lossy(&b).trim_end_matches('\0').into()
    }
}
/// Nada roda na estação de verdade: ali está a área de transferência da pessoa.
fn isolada() {
    let e = estacao();
    if e.is_empty() || e.eq_ignore_ascii_case("WinSta0") {
        println!("RECUSADO: {e}");
        std::process::exit(9)
    }
}
unsafe fn janela() -> Option<HWND> {
    CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()
}
unsafe fn abre(h: Option<HWND>) -> bool {
    (0..200).any(|_| {
        OpenClipboard(h).is_ok() || {
            ms(5);
            false
        }
    })
}
unsafe fn le(h: Option<HWND>, f: u32) -> Option<Vec<u8>> {
    if !abre(h) {
        return None;
    }
    let r = GetClipboardData(f).ok().map(|d| {
        let g = HGLOBAL(d.0);
        let v = std::slice::from_raw_parts(GlobalLock(g) as *const u8, GlobalSize(g)).to_vec();
        let _ = GlobalUnlock(g);
        v
    });
    let _ = CloseClipboard();
    r
}
fn e_isca(v: Option<Vec<u8>>) -> bool {
    v.is_some_and(|v| Copia(vec![("#13".into(), v)]).texto().as_deref() == Some(ISCA))
}
unsafe fn bombeia(t: u64) {
    let i = Instant::now();
    while i.elapsed() < Duration::from_millis(t) {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
        ms(1)
    }
}
fn dib() -> Vec<u8> {
    let mut d: Vec<u8> = [40u32, 300, 200, 1 | 32 << 16, 0, 240_000, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut x = 7u32;
    for _ in 0..60_000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        d.extend_from_slice(&x.to_le_bytes())
    }
    d
}
unsafe fn copia(fs: &[(u32, Vec<u8>)]) {
    assert!(abre(janela()));
    let _ = EmptyClipboard();
    for (f, d) in fs {
        let g = GlobalAlloc(GMEM_MOVEABLE, d.len()).unwrap();
        (GlobalLock(g) as *mut u8).copy_from_nonoverlapping(d.as_ptr(), d.len());
        let _ = GlobalUnlock(g);
        let _ = SetClipboardData(*f, Some(HANDLE(g.0)));
    }
    let _ = CloseClipboard();
    bombeia(250);
}
fn txt(s: &str) -> (u32, Vec<u8>) {
    (13, Copia::de_texto(s).0.remove(0).1)
}

/// O mesmo que a barra faz: porteiro na frente, cofre atrás.
fn servidor(dir: &Path) {
    porteiro::proteger_processo();
    let mut c = Cofre::abrir(dir).unwrap();
    let p = Arc::new(Mutex::new(Permissoes::desempacotar(&c.ler_extra("programas.clip").unwrap())));
    let (tx, rx) = channel();
    let ctl = porteiro::iniciar(p, move |e| {
        let _ = tx.send(e);
    })
    .unwrap();
    let mut pediu = false;
    while let Ok(e) = rx.recv() {
        if let Evento::Copiado { copia, origem } = e {
            // Um texto que pede para ser reposto: prova o caminho de colar um item antigo.
            let repor = copia.texto().as_deref() == Some("repor") && !std::mem::replace(&mut pediu, true);
            if repor {
                let id = c.entradas[0].id;
                ctl.por(c.ler(id).unwrap());
            } else {
                c.guardar(&copia, &origem, winshell::copias::cofre::agora()).unwrap();
            }
        }
    }
}
/// Faz o papel do guarda-clip: segura o histórico até receber a mensagem que o encerra.
unsafe fn antigo(dados: PathBuf, pronto: std::sync::mpsc::Sender<()>) {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_DESTROY {
            PostQuitMessage(0);
        }
        DefWindowProcW(h, m, w, l)
    }
    let _c = Cofre::abrir(&dados).unwrap();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("GuardaClip"), ..Default::default() });
    CreateWindowExW(WINDOW_EX_STYLE(0), w!("GuardaClip"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
    pronto.send(()).unwrap();
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        DispatchMessageW(&m);
    }
}
/// O serviço da barra do começo ao fim, com uma pasta de usuário de mentira.
unsafe fn painel(dir: &Path) {
    std::env::set_var("USERPROFILE", dir);
    std::env::set_var("LOCALAPPDATA", dir);
    let dados = winshell::copias::pasta();
    assert!(dados.starts_with(dir));
    // Um programa de sincronização de mentira, na parte do registro que só as compilações de teste usam.
    let sinc = dir.join("sincroniza.exe");
    fs::write(&sinc, "").unwrap();
    let pref = winshell::tela::Preferencias::abrir("Copias").unwrap();
    pref.gravar_texto("Sincronizador", &sinc.to_string_lossy());
    let confere = |nome: &str, ok: bool| println!("{} {nome}", if ok { "ok   " } else { "FALHA" });
    let copiar = |c: &[&str]| std::process::Command::new(std::env::current_exe().unwrap()).args(c).status().unwrap();
    let (tx, rx) = channel();
    let (t2, r2) = channel();
    let d2 = dados.clone();
    std::thread::spawn(move || antigo(d2, t2));
    r2.recv().unwrap();
    let s = servico::ligar(move |c| {
        let _ = tx.send(c);
    });
    // Espera a primeira novidade que serve, por até 8 segundos.
    let espera = |f: &dyn Fn(&Chegou) -> bool| {
        let fim = Instant::now() + Duration::from_secs(8);
        while let Ok(c) = rx.recv_timeout(fim.saturating_duration_since(Instant::now())) {
            if f(&c) {
                return Some(c);
            }
        }
        None
    };
    confere("com o outro aberto, avisa e não mexe", espera(&|c| matches!(c, Chegou::Situacao(Situacao::EmUso))).is_some());
    s.pedir(Pedido::Assumir);
    confere("a sincronização já vem ligada", espera(&|c| matches!(c, Chegou::Programas(l) if l.len() == 1 && l[0].1 == Regra::Monitor)).is_some());
    pref.apagar("Sincronizador");
    confere("assume quando você pede", espera(&|c| matches!(c, Chegou::Situacao(Situacao::Pronta))).is_some());
    copiar(&["copia", ISCA]);
    let nova = espera(&|c| matches!(c, Chegou::Nova(l) if l.titulo == ISCA));
    confere("o que se copia chega à lista", nova.is_some());
    let Some(Chegou::Nova(l)) = nova else { return };
    copiar(&["copia-img"]);
    let img = espera(&|c| matches!(c, Chegou::Nova(l) if l.jeito == servico::Jeito::Imagem));
    confere("imagem também", img.is_some());
    if let Some(Chegou::Nova(i)) = img {
        s.pedir(Pedido::Imagem { id: i.id, grande: true, l: 150, a: 150 });
        confere("imagem reduzida para a prévia", espera(&|c| matches!(c, Chegou::Imagem { px: Some(p), .. } if (p.l, p.a) == (150, 100))).is_some());
    }
    s.pedir(Pedido::Usar { id: l.id, so_texto: false });
    confere("item antigo fica pronto para colar", espera(&|c| matches!(c, Chegou::Pronto)).is_some());
    s.pedir(Pedido::Guardar(false));
    copiar(&["copia", "fora"]);
    confere("desligado, não guarda", rx.recv_timeout(Duration::from_millis(1500)).iter().all(|c| !matches!(c, Chegou::Nova(_))));
    s.pedir(Pedido::Guardar(true));
    s.pedir(Pedido::Apagar(l.id));
    confere("apaga", espera(&|c| matches!(c, Chegou::Apagada(i) if *i == l.id)).is_some());
    s.pedir(Pedido::Usar { id: l.id, so_texto: false });
    confere("item que não existe mais é avisado", espera(&|c| matches!(c, Chegou::Falhou(_))).is_some());
    s.pedir(Pedido::Codigo);
    confere("mostra o código", espera(&|c| matches!(c, Chegou::Codigo(t) if t.len() > 40)).is_some());
    std::process::exit(0);
}
unsafe fn filho(a: &[String]) {
    isolada();
    let html = RegisterClipboardFormatW(w!("HTML Format"));
    let sim = |b| println!("{}", if b { "LEU" } else { "NAO" });
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    match a[0].as_str() {
        "servidor" => servidor(Path::new(&a[1])),
        "painel" => painel(Path::new(&a[1])),
        "copia" => copia(&[txt(&a[1]), (html, b"<b>isca</b>\0".to_vec())]),
        "copia-img" => copia(&[(8, dib())]),
        "copia-privada" => copia(&[txt(ISCA), (RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), vec![0; 4])]),
        "copia-anonima" => copia(&[txt(ISCA), (RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")), vec![0; 4])]),
        "janela" => sim(e_isca(le(janela(), 13))),
        "null" => sim(e_isca(le(None, 13))),
        "html" => sim(le(janela(), html).is_some_and(|v| v.starts_with(b"<b>isca</b>"))),
        "img" => {
            let h = janela();
            let a = le(h, 8).is_some_and(|v| v.starts_with(&dib()));
            ms(60);
            abre(h);
            let b = GetClipboardData(2).is_ok();
            let _ = CloseClipboard();
            sim(a && b)
        }
        "sem-formato" => {
            let j = FindWindowExW(Some(HWND_MESSAGE), None, w!("WinshellPorteiro"), None).unwrap();
            // Com a hora, porque um pedido velho não cola.
            let agora = windows::Win32::System::SystemInformation::GetTickCount64() as usize;
            let _ = PostMessageW(Some(j), porteiro::COLAR, WPARAM(n(1) | agora << 1), LPARAM(0));
            ms(100);
            println!("ok")
        }
        // Cola em etapas, como o Office: abre, lê um formato, fecha, pensa, lê o outro.
        "etapas" => {
            let h = janela();
            let a = e_isca(le(h, 13));
            let s = GetClipboardSequenceNumber();
            ms(300);
            let b = le(h, html).is_some();
            sim(a && b && s == GetClipboardSequenceNumber())
        }
        "vezes" => {
            let h = janela();
            let mut n = 0;
            for _ in 0..25 {
                n += e_isca(le(h, 13)) as u32;
                ms(20)
            }
            println!("{n}/25")
        }
        "memoria" => sim(OpenProcess(PROCESS_VM_READ, false, n(1) as u32).is_ok()),
        "dacl" => sim(OpenProcess(PROCESS_WRITE_DAC, false, n(1) as u32).is_ok()),
        _ => {}
    }
}

struct Lab {
    mesa: String,
    dir: PathBuf,
    n: u32,
    falhas: u32,
}
struct Filho {
    p: HANDLE,
    pid: u32,
    saida: PathBuf,
}
impl Lab {
    unsafe fn solta(&mut self, cmd: &str) -> Filho {
        self.n += 1;
        let saida = self.dir.join(format!("s{}.txt", self.n));
        let f = fs::File::create(&saida).unwrap();
        let h = HANDLE(f.as_raw_handle());
        SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT).unwrap();
        let mut mesa: Vec<u16> = self.mesa.encode_utf16().chain([0]).collect();
        let mut c: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(mesa.as_mut_ptr()),
            dwFlags: STARTF_USESTDHANDLES,
            hStdOutput: h,
            hStdError: h,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(c.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW, None, None, &si, &mut pi).expect(cmd);
        Filho { p: pi.hProcess, pid: pi.dwProcessId, saida }
    }
    unsafe fn roda(&mut self, cmd: &str) -> String {
        let f = self.solta(cmd);
        if WaitForSingleObject(f.p, 20_000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(f.p, 1);
            return "TEMPO ESGOTADO".into();
        }
        String::from_utf8_lossy(&fs::read(&f.saida).unwrap()).replace('\0', "").trim().into()
    }
    fn confere(&mut self, nome: &str, veio: &str, quer: &str) {
        let ok = veio == quer;
        self.falhas += !ok as u32;
        println!(
            "{} {nome:<58} {}",
            if ok { "ok   " } else { "FALHA" },
            if ok { String::new() } else { format!("veio {veio}, esperava {quer}") }
        );
    }
    unsafe fn x(&mut self, nome: &str, cmd: String, quer: &str) {
        let r = self.roda(&cmd);
        self.confere(nome, &r, quer);
        ms(60)
    }
}
/// Uma parte por vez: sem administrador, o Windows dá a mesma estação isolada a todos os programas da sessão.
unsafe fn condutor(trocas: bool, servico: bool) {
    let eu = std::env::current_exe().unwrap();
    let dir = std::env::temp_dir().join(format!("winshell-lab-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (p, i, m, g) = (dir.join("permitido.exe"), dir.join("intruso.exe"), dir.join("monitor.exe"), dir.join("servidor.exe"));
    for x in [&p, &i, &m, &g] {
        fs::copy(&eu, x).unwrap();
    }
    let dados = dir.join("dados");
    let mut perm = Permissoes::default();
    perm.definir(&p.to_string_lossy(), Regra::Permitido);
    perm.definir(&m.to_string_lossy(), Regra::Monitor);
    Cofre::abrir(&dados).unwrap().gravar_extra("programas.clip", &perm.empacotar()).unwrap();
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let ws = CreateWindowStationW(None, 0, 0x000F_037F, Some(&sa)).unwrap();
    SetProcessWindowStation(ws).unwrap();
    isolada();
    let _vez = CreateMutexW(None, true, w!("winshell-lab")).unwrap();
    if GetLastError() == ERROR_ALREADY_EXISTS {
        println!("já há um laboratório aberto");
        std::process::exit(8)
    }
    // O que sobrou de um teste anterior.
    if abre(None) {
        let _ = EmptyClipboard();
        let _ = CloseClipboard();
    }
    CreateDesktopW(w!("lab"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x000F_01FF, Some(&sa)).unwrap();
    let mut l = Lab { mesa: format!("{}\\lab", estacao()), dir: dir.clone(), n: 0, falhas: 0 };
    let [p, i, m] = [p, i, m].map(|x| format!("\"{}\"", x.display()));
    if servico {
        let r = l.roda(&format!("\"{}\" painel \"{}\"", g.display(), dir.join("conta").display()));
        let _ = fs::remove_dir_all(&dir);
        println!("{r}");
        std::process::exit((r.lines().count() != 11 || r.lines().any(|l| !l.starts_with("ok"))) as i32);
    }
    let s = l.solta(&format!("\"{}\" servidor \"{}\"", g.display(), dados.display()));
    ms(700);
    assert!(
        WaitForSingleObject(s.p, 0) != WAIT_OBJECT_0,
        "o servidor não ficou aberto: {}",
        fs::read_to_string(&s.saida).unwrap_or_default()
    );

    l.roda(&format!("{i} copia {ISCA}"));
    ms(1200);
    if !trocas {
        l.x("permitido lê o texto", format!("{p} janela"), "LEU");
        l.x("cola em etapas sem nada mudar no meio", format!("{p} etapas"), "LEU");
        l.x("permitido lê a formatação HTML", format!("{p} html"), "LEU");
        ms(3500);
        l.x("(Ctrl+Shift+V)", format!("{i} sem-formato 1"), "ok");
        l.x("  sem formatação: o texto vai", format!("{p} janela"), "LEU");
        l.x("  sem formatação: o HTML não vai", format!("{p} html"), "NAO");
        ms(3500);
        l.x("(pessoa cola num programa que não se identifica)", format!("{i} sem-formato 0"), "ok");
        l.x("  ele recebe, sem precisar de permissão", format!("{i} null"), "LEU");
        ms(3000);
        l.x("  passado o gesto, volta a ser barrado", format!("{i} null"), "NAO");
        l.x("(Ctrl+V logo depois)", format!("{i} sem-formato 0"), "ok");
        l.x("  a formatação volta na hora", format!("{p} html"), "LEU");
        l.x("(Ctrl+Shift+V de novo)", format!("{i} sem-formato 1"), "ok");
        ms(2200);
        l.x("  a formatação volta sozinha", format!("{p} html"), "LEU");
        l.x("permitido cola 25 vezes seguidas", format!("{p} vezes"), "25/25");
        ms(4000);
        l.x("intruso com janela é barrado", format!("{i} janela"), "NAO");
        l.x("intruso sem identificação é barrado", format!("{i} null"), "NAO");
        for (n, c) in [("PowerShell 5", "powershell.exe -NoProfile -STA"), ("PowerShell 7", "pwsh.exe -NoProfile")] {
            let r = l.roda(&format!("{c} -Command \"(Get-Clipboard -Raw).Length\""));
            l.confere(&format!("{n} é barrado"), if r.contains(&ISCA.len().to_string()) { "LEU" } else { "NAO" }, "NAO")
        }
        let r = l.roda("\"C:\\Program Files\\Git\\usr\\bin\\cat.exe\" /dev/clipboard");
        l.confere("Git Bash é barrado", if r.contains(ISCA) { "LEU" } else { "NAO" }, "NAO");
        l.x("permitido ainda lê depois das tentativas", format!("{p} janela"), "LEU");
        ms(3500);
        // Cada leitura depois de os dados serem recolhidos.
        for (nome, quer) in [("sincronização lê a cópia", "LEU"), ("  e mais uma vez", "LEU"), ("  e não fica lendo sem parar", "NAO")] {
            l.x(nome, format!("{m} janela"), quer);
            ms(2300);
        }
        l.x("intruso não abre a memória", format!("{i} memoria {}", s.pid), "NAO");
        l.x("intruso não muda a proteção do processo", format!("{i} dacl {}", s.pid), "NAO");
    } else {
        l.roda(&format!("{i} copia outro"));
        ms(900);
        l.x("(outra cópia por cima)", format!("{p} janela"), "NAO");
        l.roda(&format!("{i} copia repor"));
        ms(900);
        l.x("item antigo volta para colar", format!("{p} janela"), "LEU");
        l.x("  com a formatação dele", format!("{p} html"), "LEU");
        l.roda(&format!("{i} copia-img"));
        ms(900);
        l.x("permitido lê imagem", format!("{p} img"), "LEU");
        ms(3500);
        l.x("intruso não lê imagem", format!("{i} img"), "NAO");
        l.roda(&format!("{i} copia-privada"));
        ms(900);
        l.x("cópia privada pode ser colada", format!("{p} janela"), "LEU");
        ms(3500);
        l.x("intruso não lê cópia privada", format!("{i} janela"), "NAO");
        ms(27_500);
        l.x("cópia privada some em 30 s", format!("{p} janela"), "NAO");
        l.roda(&format!("{i} copia-anonima"));
        ms(32_000);
        l.x("cópia de janela anônima continua lá", format!("{p} janela"), "LEU");
        ms(3500);
        l.x("  e o intruso não lê", format!("{i} janela"), "NAO");
    }
    let _ = TerminateProcess(s.p, 0);
    WaitForSingleObject(s.p, 5000);
    ms(100);
    let c = Cofre::abrir(&dados).unwrap();
    let t = c.entradas.iter().map(|e| c.ler(e.id).unwrap().texto().unwrap_or(format!("img {}x{}", e.meta.largura, e.meta.altura)));
    let t: Vec<String> = t.collect();
    l.confere(
        "histórico tem texto e imagem, sem a privada nem a anônima",
        &format!("{t:?}"),
        &format!("{:?}", &[ISCA, "outro", "img 300x200"][..if trocas { 3 } else { 1 }]),
    );
    drop(c);
    let f = l.falhas;
    let _ = fs::remove_dir_all(&dir);
    println!("\n{f} falhas");
    std::process::exit(f.min(1) as i32);
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        match a.first().map(String::as_str) {
            None => println!("uso: copias leituras | trocas | servico"),
            Some("leituras") => condutor(false, false),
            Some("trocas") => condutor(true, false),
            Some("servico") => condutor(false, true),
            _ => filho(&a),
        }
    }
}
