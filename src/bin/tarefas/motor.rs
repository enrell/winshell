//! O que demora ou espera roda aqui, fora da janela: medir, ler detalhes, ícones e as ações.
//! `unsafe` aqui: o pedido de administrador (UAC), abrir programas e trazer janelas para a frente.
use crate::modelo::chave_de;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::*},
        mpsc::{channel, Receiver, Sender},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::processos::Id;
use winshell::{
    processos::{
        calor::{Leitor, Medida, Sensores},
        servicos::Servico,
        *,
    },
    ui::*,
};

pub enum Novidade {
    Amostra(Box<Amostra>, Arc<Vec<Servico>>),
    Detalhe(String, Box<Detalhe>),
    Ficha(String, Option<Box<Ficha>>),
    Descricao(String, String),
    Figura(String, Option<Pixels>),
    /// Frase para o rodapé e, se der para voltar atrás, o programa que pode ser aberto de novo.
    Dizer(String, Option<String>),
    /// Forçar encerrou, mas o Windows não soltou estes processos.
    Preso(Vec<Id>, String),
}
struct Ritmo {
    intervalo: Duration,
    parado: bool,
    ja: bool,
    fim: bool,
    com_servicos: bool,
}
#[derive(Clone)]
struct Canal {
    tx: Sender<Novidade>,
    av: Avisador,
}
impl Canal {
    fn mandar(&self, n: Novidade) -> bool {
        let ok = self.tx.send(n).is_ok();
        if ok {
            self.av.avisar();
        }
        ok
    }
    fn dizer(&self, t: impl Into<String>) {
        self.mandar(Novidade::Dizer(t.into(), None));
    }
}
enum Leitura {
    Linha(String, Vec<Id>),
    Arquivo(String),
    Servico(String),
    Figura(String),
}
pub struct Motor {
    canal: Canal,
    rx: Receiver<Novidade>,
    ritmo: Arc<(Mutex<Ritmo>, Condvar)>,
    /// A janela ainda não viu a última leitura: a próxima espera, em vez de formar fila.
    pendente: Arc<AtomicBool>,
    ler: Sender<Leitura>,
    figuras: Sender<Leitura>,
    /// O que o leitor com administrador contou por último, e o sinal para ele parar.
    remoto: Arc<Mutex<Vec<Medida>>>,
    leitor: RefCell<Option<Leitor>>,
    /// Nos testes nada é mudado no computador.
    pub so_leitura: bool,
}
impl Drop for Motor {
    fn drop(&mut self) {
        self.ritmar(|r| r.fim = true);
    }
}
impl Motor {
    pub fn novo(punho: Punho, intervalo: Duration, so_leitura: bool, exemplo: bool) -> Motor {
        let (tx, rx) = channel();
        let canal = Canal { tx, av: punho.avisador() };
        let ritmo = Arc::new((Mutex::new(Ritmo { intervalo, parado: false, ja: false, fim: false, com_servicos: false }), Condvar::new()));
        let pendente = Arc::new(AtomicBool::new(false));
        let m = Motor { ler: leitor(&canal), figuras: leitor(&canal), canal, rx, ritmo, pendente, remoto: Arc::default(), leitor: RefCell::default(), so_leitura: so_leitura || exemplo };
        if !exemplo {
            m.medir_sempre();
        }
        m
    }
    fn medir_sempre(&self) {
        let (canal, ritmo, pendente, remoto) = (self.canal.clone(), self.ritmo.clone(), self.pendente.clone(), self.remoto.clone());
        std::thread::spawn(move || {
            let mut m = Medidor::default();
            let mut sensores = Sensores::default();
            let mut servicos: Arc<Vec<Servico>> = Arc::default();
            let mut inicios = HashMap::new();
            let mut n = 0u32;
            // A primeira leitura vem logo; as contas precisam de dois momentos.
            let mut espera = Duration::from_millis(250);
            loop {
                let com_servicos = {
                    let Ok(g) = ritmo.0.lock() else { return };
                    let Ok((mut g, _)) = ritmo.1.wait_timeout_while(g, espera, |r| !r.ja && !r.fim) else { return };
                    if g.parado && !g.ja {
                        let Ok(h) = ritmo.1.wait_while(g, |r| r.parado && !r.ja && !r.fim) else { return };
                        g = h;
                    }
                    if g.fim {
                        return;
                    }
                    g.ja = false;
                    espera = g.intervalo;
                    g.com_servicos
                };
                if pendente.load(Acquire) {
                    continue;
                }
                if com_servicos || n.is_multiple_of(8) {
                    let mut v = servicos::listar();
                    if com_servicos {
                        for s in &mut v {
                            s.inicio = *inicios.entry(s.nome.clone()).or_insert_with(|| servicos::inicio(&s.nome));
                        }
                    }
                    servicos = Arc::new(v);
                }
                n = n.wrapping_add(1);
                pendente.store(true, Release);
                let mut a = m.medir();
                let r = remoto.lock().map(|r| r.clone()).unwrap_or_default();
                a.geral.calores = sensores.ler(&r);
                if !canal.mandar(Novidade::Amostra(Box::new(a), servicos.clone())) {
                    return;
                }
            }
        });
    }
    pub fn novidade(&self) -> Option<Novidade> {
        let n = self.rx.try_recv().ok();
        if matches!(n, Some(Novidade::Amostra(..))) {
            self.pendente.store(false, Release);
        }
        n
    }
    fn ritmar(&self, f: impl FnOnce(&mut Ritmo)) {
        if let Ok(mut r) = self.ritmo.0.lock() {
            f(&mut r);
        }
        self.ritmo.1.notify_all();
    }
    pub fn intervalo(&self, d: Duration) {
        self.ritmar(|r| (r.intervalo, r.ja) = (d, true));
    }
    pub fn parar(&self, sim: bool) {
        self.ritmar(|r| {
            r.ja |= r.parado && !sim;
            r.parado = sim;
        });
    }
    pub fn ja(&self) {
        self.ritmar(|r| r.ja = true);
    }
    pub fn com_servicos(&self, sim: bool) {
        self.ritmar(|r| {
            r.ja |= sim && !r.com_servicos;
            r.com_servicos = sim;
        });
    }

    /// Liga e desliga o leitor de temperaturas com administrador, que só existe com a tela Monitor à vista.
    pub fn monitorar(&self, sim: bool) {
        let mut l = self.leitor.borrow_mut();
        if !sim || self.so_leitura {
            *l = None;
        } else if l.is_none() {
            *l = Some(Leitor::ligar(self.remoto.clone()));
        }
    }

    pub fn ler_linha(&self, chave: &str, ids: &[Id]) {
        let _ = self.ler.send(Leitura::Linha(chave.into(), ids.to_vec()));
    }
    pub fn ler_arquivo(&self, caminho: &str) {
        let _ = self.ler.send(Leitura::Arquivo(caminho.into()));
    }
    pub fn ler_servico(&self, nome: &str) {
        let _ = self.ler.send(Leitura::Servico(nome.into()));
    }
    pub fn ler_figura(&self, caminho: &str) {
        let _ = self.figuras.send(Leitura::Figura(caminho.into()));
    }

    fn agir(&self, f: impl FnOnce(&Canal) + Send + 'static) {
        if self.so_leitura {
            return self.canal.dizer(t!("Done (test only)"));
        }
        let (c, r) = (self.canal.clone(), self.ritmo.clone());
        std::thread::spawn(move || {
            let _com = winshell::sistema::Com::iniciar();
            f(&c);
            if let Ok(mut g) = r.0.lock() {
                g.ja = true;
            }
            r.1.notify_all();
        });
    }
    /// Faz com todos os processos. Os que a conta não alcança vão juntos, em um só pedido de administrador.
    pub fn fazer(&self, a: Acao, ids: Vec<Id>, nome: String, reabrir: Option<String>) {
        self.agir(move |c| {
            let (mut essencial, mut negados, mut erro, mut feitos) = (false, vec![], None, 0);
            let fecha = matches!(a, Acao::Encerrar | Acao::Forcar);
            let todos = ids.clone();
            for i in ids {
                match a.fazer(i) {
                    Ok(()) => feitos += 1,
                    // Ao encerrar vários, um costuma levar os outros junto.
                    Err(Recusa::JaTerminou) => feitos += fecha as u32,
                    Err(Recusa::Essencial) => essencial = true,
                    Err(Recusa::SemAcesso) => negados.push(i),
                    Err(Recusa::Outra(m)) => erro = Some(m),
                }
            }
            if !negados.is_empty() {
                let args = ["--acao".to_string(), a.texto()].into_iter().chain(negados.into_iter().map(chave_de)).collect::<Vec<_>>().join(" ");
                match com_administrador(&args) {
                    None => return, // você cancelou no UAC
                    Some(0) => feitos += 1,
                    Some(1) => essencial = true,
                    Some(_) => return c.dizer(tf!("Windows protects {nome} and won't let anyone touch it, not even as administrator.", nome)),
                }
            }
            if essencial {
                return c.dizer(match a {
                    Acao::Pausar(_) => tf!("Pausing {nome} would freeze Windows, so it wasn't paused.", nome),
                    _ => tf!("{nome} is essential to Windows. Touching it would crash the PC.", nome),
                });
            }
            if let Some(m) = erro {
                return c.dizer(tf!("It didn't work with {nome}: {m}", nome, m));
            }
            if feitos == 0 {
                return c.dizer(tf!("{nome} had already ended.", nome));
            }
            // Só está encerrado quando sai da lista.
            if fecha {
                let presos = sobrou(&todos, Duration::from_secs(3));
                if !presos.is_empty() {
                    if a == Acao::Forcar {
                        c.mandar(Novidade::Preso(presos, nome));
                    } else {
                        c.dizer(tf!("{nome} was ended, but it's still stuck. Try Force close.", nome));
                    }
                    return;
                }
            }
            c.mandar(Novidade::Dizer(
                match a {
                    Acao::Encerrar | Acao::Forcar => tf!("{nome} was ended", nome),
                    Acao::Pausar(true) => tf!("{nome} is paused", nome),
                    Acao::Pausar(false) => tf!("{nome} is running again", nome),
                    Acao::Prioridade(p) => tf!("{nome}: priority {}", nome; p.nome().to_lowercase()),
                    Acao::Economizar(true) => tf!("{nome} is in efficiency mode", nome),
                    Acao::Economizar(false) => tf!("{nome} left efficiency mode", nome),
                },
                reabrir.filter(|c| fecha && !c.is_empty()),
            ));
        });
    }
    /// Reinicia o vídeo do Windows e conta se isso soltou os presos.
    pub fn reiniciar_video(&self, ids: Vec<Id>, nome: String) {
        self.agir(move |c| {
            if !teclas_do_video() {
                return c.dizer(t!("Windows didn't accept it. Press Win+Ctrl+Shift+B yourself."));
            }
            c.dizer(t!("Restarting the video…"));
            c.dizer(if sobrou(&ids, Duration::from_secs(12)).is_empty() {
                tf!("{nome} was ended", nome)
            } else {
                tf!("{nome} is still stuck. Only restarting the PC clears it.", nome)
            });
        });
    }
    pub fn servico(&self, nome: String, titulo: String, p: servicos::Pedido) {
        self.agir(move |c| {
            c.dizer(match p {
                servicos::Pedido::Iniciar => tf!("Starting {titulo}…", titulo),
                servicos::Pedido::Parar => tf!("Stopping {titulo}…", titulo),
                servicos::Pedido::Reiniciar => tf!("Restarting {titulo}…", titulo),
            });
            let r = match servicos::fazer(&nome, p) {
                Err(f) if f.sem_acesso() && nome_simples(&nome) => match com_administrador(&format!("--servico {} \"{nome}\"", p.texto())) {
                    None => return c.dizer(t!("Nothing was changed")),
                    Some(0) => Ok(()),
                    Some(n) => Err(servicos::Falha(n)),
                },
                r => r,
            };
            c.dizer(match (r, p) {
                (Ok(()), servicos::Pedido::Parar) => tf!("{titulo} stopped", titulo),
                (Ok(()), _) => tf!("{titulo} is running", titulo),
                (Err(f), _) => f.frase(),
            });
        });
    }
    /// Abre um programa como você, sem administrador.
    pub fn abrir(&self, caminho: String) {
        self.agir(move |c| {
            let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(&caminho), None, None, SW_SHOWNORMAL) };
            if r.0 as isize <= 32 {
                c.dizer(t!("Windows couldn't open this program."));
            }
        });
    }
}

/// Ícones e detalhes têm cada um o seu: conferir a assinatura de um arquivo grande não segura os ícones.
fn leitor(canal: &Canal) -> Sender<Leitura> {
    let (tx, rx) = channel();
    let c = canal.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        while let Ok(p) = rx.recv() {
            let n = match p {
                Leitura::Linha(k, ids) => Novidade::Detalhe(k, Box::new(detalhe(&ids))),
                Leitura::Arquivo(p) => {
                    let f = winshell::arquivo::existe(&p).then(|| Box::new(ficha(&p)));
                    Novidade::Ficha(p, f)
                }
                Leitura::Servico(n) => {
                    let d = servicos::descricao(&n);
                    Novidade::Descricao(n, d)
                }
                Leitura::Figura(p) => {
                    let i = if winshell::comando::de_rede(&p) { None } else { imagem::miniatura(Path::new(&p), 64, true).ok() };
                    Novidade::Figura(p, i)
                }
            };
            if !c.mandar(n) {
                return;
            }
        }
    });
    tx
}

/// Só letras, números e poucos sinais: o nome vai na linha de comando do pedido de administrador.
fn nome_simples(n: &str) -> bool {
    !n.is_empty() && n.len() <= 256 && n.chars().all(|c| c.is_alphanumeric() || " ._-$@()#&+".contains(c))
}
/// Este mesmo programa, só para uma ação, pelo UAC. `None` se você cancelou.
fn com_administrador(args: &str) -> Option<u32> {
    let exe = std::env::current_exe().ok()?;
    let (exe, args) = (HSTRING::from(exe.as_path()), HSTRING::from(args));
    let mut s = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut s).ok()?;
        if s.hProcess.is_invalid() {
            return None;
        }
        let mut c = ERROR_SERVICE_REQUEST_TIMEOUT.0;
        if WaitForSingleObject(s.hProcess, 60_000) == WAIT_OBJECT_0 {
            let _ = GetExitCodeProcess(s.hProcess, &mut c);
        }
        let _ = CloseHandle(s.hProcess);
        Some(c)
    }
}
/// A parte com administrador: confere tudo de novo, faz só o que foi pedido e sai com o resultado.
pub fn elevado(args: &[String]) -> Option<i32> {
    match args {
        [modo, acao, ids @ ..] if modo == "--acao" => {
            let (Some(a), false) = (Acao::ler(acao), ids.is_empty() || ids.len() > 512) else { return Some(3) };
            let mut r = 0;
            if a == Acao::Forcar {
                alcancar_todos();
            }
            for t in ids {
                let Some(id) = t.split_once(':').and_then(|(p, c)| Some(Id { pid: p.parse().ok()?, criacao: c.parse().ok()? })) else { return Some(3) };
                match a.fazer(id) {
                    Ok(()) | Err(Recusa::JaTerminou) => {}
                    Err(Recusa::Essencial) => r = r.max(1),
                    Err(_) => r = 2,
                }
            }
            Some(r)
        }
        [modo, ..] if modo == "--acao" => Some(3),
        [modo, pedido, nome] if modo == "--servico" => {
            let Some(p) = servicos::Pedido::ler(pedido).filter(|_| nome_simples(nome)) else { return Some(ERROR_INVALID_PARAMETER.0 as i32) };
            Some(servicos::fazer(nome, p).map_or_else(|f| f.0.max(1) as i32, |_| 0))
        }
        [modo, ..] if modo == "--servico" => Some(ERROR_INVALID_PARAMETER.0 as i32),
        _ => None,
    }
}

/// Win+Ctrl+Shift+B é o único jeito que o Windows oferece de reiniciar o vídeo sem administrador.
fn teclas_do_video() -> bool {
    const TECLAS: [VIRTUAL_KEY; 4] = [VK_LWIN, VK_LCONTROL, VK_LSHIFT, VK_B];
    unsafe {
        // Uma tecla que você ainda segura mudaria a combinação.
        let fim = std::time::Instant::now() + Duration::from_secs(2);
        while [VK_SHIFT, VK_MENU, VK_CONTROL, VK_LWIN, VK_RWIN].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0) {
            if std::time::Instant::now() > fim {
                return false;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let t = |k: VIRTUAL_KEY, sobe| {
            let f = if sobe { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) } | if k == VK_LWIN { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: f, ..Default::default() } } }
        };
        let v: Vec<INPUT> = TECLAS.iter().map(|k| t(*k, false)).chain(TECLAS.iter().rev().map(|k| t(*k, true))).collect();
        SendInput(&v, size_of::<INPUT>() as i32) as usize == v.len()
    }
}

// Janelas e o Windows ----------------------------------------------------------------------------------------------------
pub fn trazer(h: isize) {
    unsafe {
        let h = HWND(h as _);
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}
/// Como o X da janela: o programa ainda pode perguntar se quer salvar.
pub fn pedir_para_fechar(janelas: &[isize]) {
    for h in janelas {
        unsafe {
            let _ = PostMessageW(Some(HWND(*h as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn titulo_da_janela(h: isize) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(HWND(h as _), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn vizinho(nome: &str) -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(nome)).filter(|p| p.is_file())
}
pub fn mostrar_na_pasta(caminho: &str) {
    if let Some(p) = vizinho("winshell-arquivos.exe") {
        if std::process::Command::new(p).arg(format!("/select,{caminho}")).spawn().is_ok() {
            return;
        }
    }
    unsafe {
        let mut p = std::ptr::null_mut();
        if SHParseDisplayName(&HSTRING::from(caminho), None, &mut p, 0, None).is_ok() {
            let _ = SHOpenFolderAndSelectItems(p, None, 0);
            CoTaskMemFree(Some(p as _));
        }
    }
}
pub fn propriedades(dono: Punho, caminho: &str) {
    unsafe {
        let _ = SHObjectProperties(Some(dono.h), SHOP_FILEPATH, &HSTRING::from(caminho), PCWSTR::null());
    }
}
/// A caixa "Executar" do Windows.
pub fn executar() {
    unsafe {
        if let Ok(s) = CoCreateInstance::<_, IShellDispatch>(&Shell, None, CLSCTX_INPROC_SERVER) {
            let _ = s.FileRun();
        }
    }
}
pub fn o_que_inicia() {
    if let Some(p) = vizinho("winshell-ajustes.exe") {
        let _ = std::process::Command::new(p).arg("inicializacao").spawn();
    }
}
pub fn por_cima(p: Punho, sim: bool) {
    unsafe {
        let _ = SetWindowPos(p.h, Some(if sim { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
/// Já existe uma janela deste programa: mostra e devolve `true`.
pub fn mostrar_a_aberta(classe: &str) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(&HSTRING::from(classe), None) else { return false };
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn e(a: &[&str]) -> Option<i32> {
        elevado(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn a_parte_elevada_so_aceita_o_que_conhece() {
        assert_eq!(e(&[]), None);
        assert_eq!(e(&["/startup"]), None);
        for a in [&["--acao"][..], &["--acao", "encerrar"], &["--acao", "apagar", "1:2"], &["--acao", "encerrar", "x"], &["--acao", "encerrar", "1"]] {
            assert_eq!(e(a), Some(3), "{a:?}");
        }
        // Não existe nenhum processo com esta hora de criação, e o 4 é o próprio Windows.
        assert_eq!(e(&["--acao", "encerrar", &format!("{}:1", std::process::id())]), Some(0));
        assert_eq!(e(&["--acao", "encerrar", "4:0"]), Some(1));
        assert_eq!(e(&["--acao", "forcar", "4:0"]), Some(1));
        for a in [&["--servico"][..], &["--servico", "apagar", "x"], &["--servico", "parar", "a\"b"], &["--servico", "parar", "a", "b"]] {
            assert_eq!(e(a), Some(87), "{a:?}");
        }
        assert_eq!(e(&["--servico", "parar", "winshell-nao-existe"]), Some(1060));
    }
    #[test]
    fn nomes_de_servico() {
        assert!(nome_simples("EventLog") && nome_simples("CDPUserSvc_1a2b") && nome_simples("Nome Com Espaço"));
        assert!(!nome_simples("") && !nome_simples("a\"b") && !nome_simples("a|b") && !nome_simples("a\\"));
    }
}
