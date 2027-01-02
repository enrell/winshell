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
    time::{Duration, Instant},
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
    lugares::{de_administrador, pedir},
    processos::{
        calor::{Leitor, Medida, Sensores},
        servicos::{Inicio, Servico},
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
    /// O que teria sido feito, na ordem.
    #[cfg(test)]
    pub feito: RefCell<Vec<String>>,
}
/// O modo de início custa uma consulta por serviço: fica guardado por um tempo, e é relido quando você pede. Outro programa também pode mudá-lo.
#[derive(Default)]
struct Inicios {
    de: HashMap<String, Inicio>,
    lidos: Option<Instant>,
}
impl Inicios {
    fn por(&mut self, v: &mut [Servico], ja: bool, agora: Instant, ler: impl Fn(&str) -> Inicio) {
        if ja || self.lidos.is_none_or(|t| agora - t > Duration::from_secs(30)) {
            self.de.clear();
            self.lidos = Some(agora);
        }
        for s in v {
            s.inicio = *self.de.entry(s.nome.clone()).or_insert_with(|| ler(&s.nome));
        }
    }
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
        let m = Motor { ler: leitor(&canal), figuras: leitor(&canal), canal, rx, ritmo, pendente, remoto: Arc::default(), leitor: RefCell::default(), so_leitura: so_leitura || exemplo, #[cfg(test)] feito: RefCell::default() };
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
            let mut inicios = Inicios::default();
            let mut n = 0u32;
            // A primeira leitura vem logo; as contas precisam de dois momentos.
            let mut espera = Duration::from_millis(250);
            loop {
                let (com_servicos, ja) = {
                    let Ok(g) = ritmo.0.lock() else { return };
                    let Ok((mut g, _)) = ritmo.1.wait_timeout_while(g, espera, |r| !r.ja && !r.fim) else { return };
                    if g.parado && !g.ja {
                        let Ok(h) = ritmo.1.wait_while(g, |r| r.parado && !r.ja && !r.fim) else { return };
                        g = h;
                    }
                    if g.fim {
                        return;
                    }
                    espera = g.intervalo;
                    (g.com_servicos, std::mem::take(&mut g.ja))
                };
                if pendente.load(Acquire) {
                    continue;
                }
                if com_servicos || n.is_multiple_of(8) {
                    let mut v = servicos::listar();
                    if com_servicos {
                        inicios.por(&mut v, ja, Instant::now(), servicos::inicio);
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

    /// Uma novidade inventada, como se o motor a tivesse mandado.
    #[cfg(test)]
    pub fn entregar(&self, n: Novidade) {
        self.canal.mandar(n);
    }
    fn anotar(&self, _o_que: impl FnOnce() -> String) {
        #[cfg(test)]
        self.feito.borrow_mut().push(_o_que());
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
    pub fn fazer(&self, a: Acao, ids: Vec<Id>, nome: String, reabrir: Option<String>) {
        self.anotar(|| format!("{} {:?}", a.texto(), ids.iter().map(|i| i.pid).collect::<Vec<_>>()));
        self.agir(move |c| {
            if let Some(n) = agir_em(&mut Windows, std::process::id(), a, ids, nome, reabrir) {
                c.mandar(n);
            }
        });
    }
    /// Reinicia o vídeo do Windows e conta se isso soltou os presos.
    pub fn reiniciar_video(&self, ids: Vec<Id>, nome: String) {
        self.anotar(|| "reiniciar o vídeo".into());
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
        self.anotar(|| format!("{} {nome}", p.texto()));
        self.agir(move |c| {
            c.dizer(match p {
                servicos::Pedido::Iniciar => tf!("Starting {titulo}…", titulo),
                servicos::Pedido::Parar => tf!("Stopping {titulo}…", titulo),
                servicos::Pedido::Reiniciar => tf!("Restarting {titulo}…", titulo),
                servicos::Pedido::Continuar => tf!("Resuming {titulo}…", titulo),
            });
            c.dizer(mudar_servico(&mut Windows, &nome, titulo, p));
        });
    }
    /// Abre um programa como você, sem administrador.
    pub fn abrir(&self, caminho: String) {
        self.anotar(|| format!("abrir {caminho}"));
        self.agir(move |c| {
            let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(&caminho), None, None, SW_SHOWNORMAL) };
            if r.0 as isize <= 32 {
                c.dizer(t!("Windows couldn't open this program."));
            }
        });
    }
}

/// O que uma ação pede ao Windows. Nos testes, um de mentira: nenhum processo de ninguém é tocado.
trait Maos {
    fn fazer(&mut self, a: Acao, i: Id) -> std::result::Result<(), Recusa>;
    /// Este mesmo programa, só para uma ação. `None` se você cancelou no UAC.
    fn com_administrador(&mut self, args: &str) -> Option<u32>;
    /// Se este caminho é o da barra, pede que ela saia sozinha.
    fn sair_a_barra(&mut self, caminho: &str) -> bool;
    fn sobrou(&mut self, ids: &[Id], ate: Duration) -> Vec<Id>;
    fn servico(&mut self, nome: &str, p: servicos::Pedido) -> std::result::Result<(), servicos::Falha>;
}
struct Windows;
impl Maos for Windows {
    fn fazer(&mut self, a: Acao, i: Id) -> std::result::Result<(), Recusa> {
        a.fazer(i)
    }
    fn com_administrador(&mut self, args: &str) -> Option<u32> {
        com_administrador(args)
    }
    fn sair_a_barra(&mut self, caminho: &str) -> bool {
        e_a_barra(caminho, &std::env::current_exe().unwrap_or_default()) && std::process::Command::new(caminho).arg("--sair").spawn().is_ok()
    }
    fn sobrou(&mut self, ids: &[Id], ate: Duration) -> Vec<Id> {
        sobrou(ids, ate)
    }
    fn servico(&mut self, nome: &str, p: servicos::Pedido) -> std::result::Result<(), servicos::Falha> {
        servicos::fazer(nome, p)
    }
}
/// Faz com todos os processos e devolve o que contar. Os que a conta não alcança vão juntos, em um só pedido de administrador.
fn agir_em(w: &mut impl Maos, eu: u32, a: Acao, ids: Vec<Id>, nome: String, reabrir: Option<String>) -> Option<Novidade> {
    let dizer = |t: String| Some(Novidade::Dizer(t, None));
    let (mut essencial, mut negados, mut erro, mut feitos) = (false, vec![], None, 0);
    let fecha = matches!(a, Acao::Encerrar | Acao::Forcar);
    // Este programa só acaba quando não falta mais nada: é ele quem encerra os outros e conta como foi.
    let (ultimo, ids): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(|i| fecha && i.pid == eu);
    // A barra sabe sair: devolve a do Windows e põe cada janela onde estava. Se ela não sair sozinha, acaba como as outras.
    if a == Acao::Encerrar && reabrir.as_deref().is_some_and(|c| w.sair_a_barra(c)) {
        w.sobrou(&ids[..ids.len().min(1)], Duration::from_secs(6));
    }
    for i in &ids {
        match w.fazer(a, *i) {
            Ok(()) => feitos += 1,
            // Ao encerrar vários, um costuma levar os outros junto.
            Err(Recusa::JaTerminou) => feitos += fecha as u32,
            Err(Recusa::Essencial) => essencial = true,
            Err(Recusa::SemAcesso) => negados.push(*i),
            Err(Recusa::Outra(m)) => erro = Some(m),
        }
    }
    if !negados.is_empty() {
        let args = ["--acao".to_string(), a.texto()].into_iter().chain(negados.into_iter().map(chave_de)).collect::<Vec<_>>().join(" ");
        match w.com_administrador(&args) {
            None => return None,
            Some(0) => feitos += 1,
            Some(1) => essencial = true,
            Some(_) => return dizer(tf!("Windows protects {nome} and won't let anyone touch it, not even as administrator.", nome)),
        }
    }
    if essencial {
        return dizer(match a {
            Acao::Pausar(_) => tf!("Pausing {nome} would freeze Windows, so it wasn't paused.", nome),
            _ => tf!("{nome} is essential to Windows. Touching it would crash the PC.", nome),
        });
    }
    if let Some(m) = erro {
        return dizer(tf!("It didn't work with {nome}: {m}", nome, m));
    }
    if feitos == 0 && ultimo.is_empty() {
        return dizer(tf!("{nome} had already ended.", nome));
    }
    // Só está encerrado quando sai da lista.
    if fecha && feitos > 0 {
        let presos = w.sobrou(&ids, Duration::from_secs(3));
        if !presos.is_empty() {
            return if a == Acao::Forcar { Some(Novidade::Preso(presos, nome)) } else { dizer(tf!("{nome} was ended, but it's still stuck. Try Force close.", nome)) };
        }
    }
    if let Some(i) = ultimo.first() {
        let _ = w.fazer(a, *i);
        return None;
    }
    Some(Novidade::Dizer(
        match a {
            Acao::Encerrar | Acao::Forcar => tf!("{nome} was ended", nome),
            Acao::Pausar(true) => tf!("{nome} is paused", nome),
            Acao::Pausar(false) => tf!("{nome} is running again", nome),
            Acao::Prioridade(p) => tf!("{nome}: priority {}", nome; p.nome().to_lowercase()),
            Acao::Economizar(true) => tf!("{nome} is in efficiency mode", nome),
            Acao::Economizar(false) => tf!("{nome} left efficiency mode", nome),
        },
        reabrir.filter(|c| fecha && !c.is_empty()),
    ))
}
/// Muda o serviço, com administrador se for preciso, e diz como ele ficou.
fn mudar_servico(w: &mut impl Maos, nome: &str, titulo: String, p: servicos::Pedido) -> String {
    let r = match w.servico(nome, p) {
        Err(f) if f.sem_acesso() && nome_simples(nome) => match w.com_administrador(&format!("--servico {} \"{nome}\"", p.texto())) {
            None => return t!("Nothing was changed").into(),
            Some(0) => Ok(()),
            Some(n) => Err(servicos::Falha(n)),
        },
        r => r,
    };
    match (r, p) {
        (Ok(()), servicos::Pedido::Parar) => tf!("{titulo} stopped", titulo),
        (Ok(()), _) => tf!("{titulo} is running", titulo),
        (Err(f), _) => f.frase(),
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
const TECLAS: [VIRTUAL_KEY; 4] = [VK_LWIN, VK_LCONTROL, VK_LSHIFT, VK_B];
/// As que continuam apertadas quando o Windows só aceita as `n` primeiras mudanças: todas descem e depois sobem na ordem contrária.
fn apertadas(n: usize) -> &'static [VIRTUAL_KEY] {
    &TECLAS[..n.min((2 * TECLAS.len()).saturating_sub(n))]
}
fn teclas_do_video() -> bool {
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
        let mandar = |v: &[INPUT]| SendInput(v, size_of::<INPUT>() as i32) as usize;
        let v: Vec<INPUT> = TECLAS.iter().map(|k| t(*k, false)).chain(TECLAS.iter().rev().map(|k| t(*k, true))).collect();
        let n = mandar(&v);
        // Um Win ou um Ctrl preso mudaria tudo o que a pessoa digitasse depois.
        let soltas: Vec<INPUT> = apertadas(n).iter().rev().map(|k| t(*k, true)).collect();
        if !soltas.is_empty() {
            mandar(&soltas);
        }
        n == v.len()
    }
}

// Janelas e o Windows ----------------------------------------------------------------------------------------------------
pub fn trazer(h: isize) {
    erguer(h, de_administrador(h));
    unsafe {
        let _ = SetForegroundWindow(HWND(h as _));
    }
}
fn erguer(h: isize, administrador: bool) {
    if unsafe { IsIconic(HWND(h as _)) }.as_bool() {
        pedir(h, SC_RESTORE, administrador);
    }
}
/// Como o X da janela: o programa ainda pode perguntar se quer salvar.
pub fn pedir_para_fechar(janelas: &[isize]) {
    fechar_cada(janelas, de_administrador);
}
fn fechar_cada(janelas: &[isize], administrador: impl Fn(isize) -> bool) {
    for h in janelas {
        pedir(*h, SC_CLOSE, administrador(*h));
    }
}
pub fn titulo_da_janela(h: isize) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(HWND(h as _), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
/// A barra desta mesma instalação.
fn e_a_barra(caminho: &str, eu: &std::path::Path) -> bool {
    eu.is_absolute() && std::path::Path::new(caminho).as_os_str().eq_ignore_ascii_case(eu.with_file_name("winshell.exe"))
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
/// Já existe uma janela deste programa que responde: mostra e devolve `true`.
pub fn mostrar_a_aberta(classe: &str) -> bool {
    let h = aberta(&HSTRING::from(classe), |h| unsafe { IsHungAppWindow(h) }.as_bool());
    h.map(|h| trazer(h.0 as isize)).is_some()
}
/// Uma travada não mostra nada a ninguém, e é justo nessa hora que outra faz falta.
fn aberta(classe: &HSTRING, travada: impl Fn(HWND) -> bool) -> Option<HWND> {
    let depois = |h: Option<HWND>| unsafe { FindWindowExW(None, h, classe, None) }.ok();
    std::iter::successors(depois(None), |h| depois(Some(*h))).find(|h| !travada(*h))
}

#[cfg(test)]
mod testes {
    use super::*;
    fn e(a: &[&str]) -> Option<i32> {
        elevado(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn so_a_barra_desta_instalacao_sai_por_bem() {
        let eu = std::path::Path::new(r"C:\Program Files\winshell\winshell-tarefas.exe");
        assert!(e_a_barra(r"c:\program files\WINSHELL\winshell.exe", eu));
        for c in [r"C:\Temp\winshell.exe", r"C:\Program Files\winshell\winshell-guarda.exe", "winshell.exe", ""] {
            assert!(!e_a_barra(c, eu), "{c}");
        }
        // Sem saber onde este programa está, nada se abre.
        assert!(!e_a_barra("winshell.exe", std::path::Path::new("")));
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
    thread_local!(static PEDIDOS: RefCell<Vec<(isize, u32, u32)>> = const { RefCell::new(vec![]) });
    /// Uma janela nossa, que nunca aparece, conta o que pediram a ela.
    fn janela(classe: PCWSTR, estado: WINDOW_STYLE) -> isize {
        unsafe extern "system" fn f(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if matches!(m, WM_SYSCOMMAND | WM_CLOSE) {
                PEDIDOS.with_borrow_mut(|p| p.push((h.0 as isize, m, w.0 as u32)));
                return LRESULT(0);
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), lpszClassName: classe, ..Default::default() });
            CreateWindowExW(WS_EX_NOACTIVATE, classe, None, WS_OVERLAPPEDWINDOW | estado, -20000, 5000, 300, 200, None, None, None, None).unwrap().0 as isize
        }
    }
    fn pedidos() -> Vec<(isize, u32, u32)> {
        let mut g = MSG::default();
        while unsafe { PeekMessageW(&mut g, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&g) };
        }
        PEDIDOS.take()
    }
    /// Ela só atende pelo menu do título; qualquer outro pedido nosso o Windows barra, sem dizer nada.
    #[test]
    fn a_janela_de_administrador_obedece_pelo_menu_do_titulo() {
        let [a, b] = [WS_MINIMIZE, WS_OVERLAPPED].map(|e| janela(w!("WinshellTesteTarefasA"), e));
        fechar_cada(&[a, b], |h| h == a);
        assert_eq!(pedidos(), [(a, WM_SYSCOMMAND, SC_CLOSE), (b, WM_CLOSE, 0)]);
        erguer(a, true);
        assert_eq!(pedidos(), [(a, WM_SYSCOMMAND, SC_RESTORE)]);
        // A que não está minimizada não muda de tamanho.
        erguer(b, true);
        assert_eq!(pedidos(), []);
        for h in [a, b] {
            let _ = unsafe { DestroyWindow(HWND(h as _)) };
        }
        // Uma que já fechou não faz mal a ninguém.
        erguer(a, true);
        pedir_para_fechar(&[a, b]);
        assert_eq!(pedidos(), []);
    }
    #[test]
    fn travado_nao_impede_abrir_outro() {
        let classe = w!("WinshellTesteTarefasB");
        let achar = |t: &[isize]| aberta(&HSTRING::from("WinshellTesteTarefasB"), |h| t.contains(&(h.0 as isize))).map(|h| h.0 as isize);
        assert_eq!(achar(&[]), None);
        let [a, b] = [janela(classe, WS_MINIMIZE), janela(classe, WS_OVERLAPPED)];
        // A que responde é a que aparece; nenhuma respondendo, abre-se outra.
        assert_eq!((achar(&[a]), achar(&[b])), (Some(b), Some(a)));
        assert_eq!(achar(&[a, b]), None);
        for h in [a, b] {
            let _ = unsafe { DestroyWindow(HWND(h as _)) };
        }
    }
    /// Um Windows de mentira: anota o que pediram, na ordem, e responde o que o teste mandar.
    #[derive(Default)]
    struct Ensaio {
        feito: Vec<String>,
        recusa: HashMap<u32, Recusa>,
        uac: Option<u32>,
        barra: bool,
        presos: Vec<u32>,
        servico: Option<servicos::Falha>,
    }
    impl Maos for Ensaio {
        fn fazer(&mut self, a: Acao, i: Id) -> std::result::Result<(), Recusa> {
            self.feito.push(format!("{} {}", a.texto(), i.pid));
            self.recusa.get(&i.pid).map_or(Ok(()), |r| Err(r.clone()))
        }
        fn com_administrador(&mut self, args: &str) -> Option<u32> {
            self.feito.push(format!("uac {args}"));
            self.uac
        }
        fn sair_a_barra(&mut self, caminho: &str) -> bool {
            self.feito.push(format!("sair {caminho}"));
            self.barra
        }
        fn sobrou(&mut self, ids: &[Id], ate: Duration) -> Vec<Id> {
            self.feito.push(format!("esperar {} s {:?}", ate.as_secs(), ids.iter().map(|i| i.pid).collect::<Vec<_>>()));
            ids.iter().copied().filter(|i| self.presos.contains(&i.pid)).collect()
        }
        fn servico(&mut self, nome: &str, p: servicos::Pedido) -> std::result::Result<(), servicos::Falha> {
            self.feito.push(format!("{} {nome}", p.texto()));
            self.servico.map_or(Ok(()), Err)
        }
    }
    const EU: u32 = 9;
    /// O que foi feito, na ordem, e o que se contou: a frase com o programa a reabrir, ou os presos.
    fn agir(mut w: Ensaio, a: Acao, pids: &[u32], reabrir: Option<&str>) -> (Vec<String>, String) {
        let ids = pids.iter().map(|p| Id { pid: *p, criacao: 1 }).collect();
        let n = match agir_em(&mut w, EU, a, ids, "Jogo".into(), reabrir.map(Into::into)) {
            Some(Novidade::Dizer(t, r)) => t + &r.map(|r| format!(" + {r}")).unwrap_or_default(),
            Some(Novidade::Preso(v, n)) => format!("preso {n} {:?}", v.iter().map(|i| i.pid).collect::<Vec<_>>()),
            Some(_) => "outra".into(),
            None => String::new(),
        };
        (w.feito, n)
    }
    /// Ele estava na lista por ter sido aberto de lá, ou foi o escolhido: os outros e o pedido de administrador vêm antes.
    #[test]
    fn o_proprio_tarefas_fica_por_ultimo() {
        let w = Ensaio { recusa: HashMap::from([(1, Recusa::SemAcesso)]), uac: Some(0), ..Default::default() };
        let (feito, _) = agir(w, Acao::Encerrar, &[EU, 1, 2], None);
        assert_eq!(feito, ["encerrar 1", "encerrar 2", "uac --acao encerrar 1:1", "esperar 3 s [1, 2]", "encerrar 9"]);
        // Enquanto houver o que contar, ele continua aqui.
        let (feito, disse) = agir(Ensaio { presos: vec![1], ..Default::default() }, Acao::Forcar, &[1, EU], None);
        assert_eq!((feito.as_slice(), disse.as_str()), (&["forcar 1", "esperar 3 s [1]"].map(String::from)[..], "preso Jogo [1]"));
        let (feito, disse) = agir(Ensaio::default(), Acao::Encerrar, &[EU], None);
        assert_eq!((feito.as_slice(), disse.as_str()), (&["encerrar 9".to_string()][..], ""));
        // O que não fecha não precisa de ordem.
        assert_eq!(agir(Ensaio::default(), Acao::Economizar(true), &[EU, 1], None).0, ["economizar=1 9", "economizar=1 1"]);
    }
    #[test]
    fn o_que_se_conta_depois_de_agir() {
        let com = |r: &[(u32, Recusa)], uac| Ensaio { recusa: r.iter().cloned().collect(), uac, ..Default::default() };
        let disse = |w, a| agir(w, a, &[1, 2], Some(r"C:\jogo.exe")).1;
        use Recusa::*;
        assert_eq!(disse(com(&[], None), Acao::Encerrar), r"Jogo foi encerrado + C:\jogo.exe");
        // Um levou o outro junto; os dois já tinham ido também conta como feito.
        assert_eq!(disse(com(&[(1, JaTerminou), (2, JaTerminou)], None), Acao::Forcar), r"Jogo foi encerrado + C:\jogo.exe");
        assert_eq!(disse(com(&[(1, JaTerminou), (2, JaTerminou)], None), Acao::Pausar(true)), "Jogo já tinha terminado.");
        assert_eq!(disse(com(&[], None), Acao::Pausar(true)), "Jogo está pausado");
        assert_eq!(disse(com(&[(2, Essencial)], None), Acao::Pausar(true)), "Pausar Jogo travaria o Windows, então não pausei.");
        assert_eq!(disse(com(&[(2, Essencial)], None), Acao::Encerrar), "Jogo é essencial para o Windows. Mexer nele derrubaria o PC.");
        assert_eq!(disse(com(&[(2, Outra("motivo".into()))], None), Acao::Encerrar), "Não deu certo com Jogo: motivo");
        // No pedido de administrador: cancelar não diz nada, e cada resposta tem a sua frase.
        for (uac, quer) in [
            (None, ""),
            (Some(0), r"Jogo foi encerrado + C:\jogo.exe"),
            (Some(1), "Jogo é essencial para o Windows. Mexer nele derrubaria o PC."),
            (Some(2), "O Windows protege Jogo e não deixa mexer, nem como administrador."),
        ] {
            assert_eq!(disse(com(&[(1, SemAcesso), (2, SemAcesso)], uac), Acao::Encerrar), quer, "{uac:?}");
        }
        let preso = |a| disse(Ensaio { presos: vec![2], ..Default::default() }, a);
        assert_eq!(preso(Acao::Forcar), "preso Jogo [2]");
        assert_eq!(preso(Acao::Encerrar), "Jogo foi encerrado, mas ainda está preso. Tente Forçar fechar.");
        // A barra sai sozinha primeiro, e o que sobrar dela acaba como os outros. Forçar não pede licença.
        let w = || Ensaio { barra: true, ..Default::default() };
        let feito = |a| agir(w(), a, &[1, 2], Some("barra")).0;
        assert_eq!(feito(Acao::Encerrar), ["sair barra", "esperar 6 s [1]", "encerrar 1", "encerrar 2", "esperar 3 s [1, 2]"]);
        assert_eq!(feito(Acao::Forcar), ["forcar 1", "forcar 2", "esperar 3 s [1, 2]"]);
    }
    #[test]
    fn o_que_se_conta_de_um_servico() {
        use servicos::{Falha, Pedido};
        let mudar = |nome: &str, p, servico: Option<u32>, uac| {
            let mut w = Ensaio { servico: servico.map(Falha), uac, ..Default::default() };
            let t = mudar_servico(&mut w, nome, "Som".into(), p);
            (w.feito, t)
        };
        assert_eq!(mudar("a", Pedido::Parar, None, None), (vec!["parar a".to_string()], "Som parou".to_string()));
        assert_eq!(mudar("a", Pedido::Continuar, None, None), (vec!["continuar a".to_string()], "Som está rodando".to_string()));
        // Sem acesso, tenta de novo com administrador, e o que ele respondeu é o que vale.
        let (feito, t) = mudar("a b", Pedido::Iniciar, Some(5), Some(1067 | 1 << 29));
        assert_eq!(feito, ["iniciar a b", "uac --servico iniciar \"a b\""]);
        assert!(t.starts_with("Ele iniciou, mas parou logo"), "{t}");
        assert_eq!(mudar("a", Pedido::Iniciar, Some(5), Some(0)).1, "Som está rodando");
        assert_eq!(mudar("a", Pedido::Iniciar, Some(5), None).1, "Nada foi mudado");
        // Outra falha, ou um nome que não pode ir na linha de comando, não pede nada a ninguém.
        assert_eq!(mudar("a", Pedido::Parar, Some(1051), Some(0)).0, ["parar a"]);
        assert_eq!(mudar("a\"b", Pedido::Parar, Some(5), Some(0)).0, ["parar a\"b"]);
    }
    /// Outro programa também muda o modo: quem só lê uma vez mostraria o de ontem.
    #[test]
    fn o_modo_de_inicio_e_relido() {
        let (mut i, t) = (Inicios::default(), Instant::now());
        let mut ver = |ja, seg, modo| {
            let mut v = [Servico { nome: "a".into(), ..Default::default() }];
            i.por(&mut v, ja, t + Duration::from_secs(seg), |_| modo);
            v[0].inicio
        };
        assert_eq!(ver(true, 0, Inicio::Automatico), Inicio::Automatico);
        // Entre uma leitura e outra, vale o guardado.
        assert_eq!(ver(false, 5, Inicio::Manual), Inicio::Automatico);
        // F5, abrir a tela ou mexer em um serviço relê na hora; sem nada disso, depois de um tempo.
        assert_eq!(ver(true, 6, Inicio::Manual), Inicio::Manual);
        assert_eq!(ver(false, 20, Inicio::Desativado), Inicio::Manual);
        assert_eq!(ver(false, 40, Inicio::Desativado), Inicio::Desativado);
    }
    /// Nada é digitado aqui: só a conta de quem ficou apertada, para cada ponto em que o Windows pode parar de aceitar.
    #[test]
    fn nenhuma_tecla_fica_presa() {
        let mudancas: Vec<(VIRTUAL_KEY, bool)> = TECLAS.iter().map(|k| (*k, true)).chain(TECLAS.iter().rev().map(|k| (*k, false))).collect();
        for n in 0..=mudancas.len() {
            let mut presas = vec![];
            for (k, desce) in &mudancas[..n] {
                presas.retain(|p| p != k);
                if *desce {
                    presas.push(*k);
                }
            }
            assert_eq!(apertadas(n), presas, "{n}");
        }
    }
    #[test]
    fn nomes_de_servico() {
        assert!(nome_simples("EventLog") && nome_simples("CDPUserSvc_1a2b") && nome_simples("Nome Com Espaço"));
        assert!(!nome_simples("") && !nome_simples("a\"b") && !nome_simples("a|b") && !nome_simples("a\\"));
    }
}
