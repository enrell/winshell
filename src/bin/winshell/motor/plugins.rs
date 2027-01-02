//! Quem roda os plugins da barra. Uma linha de execução por plugin; o programa dele fica preso a um grupo do Windows que o
//! encerra, com tudo que ele abriu, quando o plugin sai da barra ou o winshell acaba. Prioridade baixa, sem janela, com limite de
//! tempo e de tamanho da resposta. Roda com a sua conta, sem administrador: um plugin pode o que você pode.
//! `unsafe` aqui: o grupo de processos e a troca de código de página, com blocos que vivem durante a chamada.
use super::correio::{Correio, Novidade};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::*, Globalization::*, System::JobObjects::*, System::Threading::*};
use winshell::plugins::{self, Classe, Plugin, Saida};

const LIMITE: Duration = Duration::from_secs(15);
const MAIOR: u64 = 8 * 1024;
enum Ordem {
    Linha(u64, Vec<u8>),
    Fim(u64),
    Ja,
}
/// Fecha e encerra tudo que está dentro.
struct Grupo(HANDLE);
unsafe impl Send for Grupo {}
impl Grupo {
    fn novo() -> Option<Grupo> {
        unsafe {
            let g = Grupo(CreateJobObjectW(None, None).ok()?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            i.BasicLimitInformation.ActiveProcessLimit = 32;
            SetInformationJobObject(g.0, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32).ok()?;
            Some(g)
        }
    }
}
impl Drop for Grupo {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn preparar(linha: &str) -> Option<Command> {
    let pasta = plugins::pasta()?;
    let (exe, resto) = plugins::separar(linha, &pasta);
    if exe.is_empty() {
        return None;
    }
    let mut c = Command::new(exe);
    c.raw_arg(resto).current_dir(if pasta.is_dir() { pasta } else { std::env::temp_dir() }).stdin(Stdio::null()).stderr(Stdio::null());
    Some(c)
}
/// O que um clique pede. Solto: pode ser um programa que fica aberto.
pub fn clicar(linha: &str) {
    if let Some(mut c) = preparar(linha) {
        std::thread::spawn(move || {
            let _ = c.stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn();
        });
    }
}
fn abrir(linha: &str) -> Option<(Child, Grupo)> {
    let g = Grupo::novo()?;
    let mut f = preparar(linha)?.stdout(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn().ok()?;
    if unsafe { AssignProcessToJobObject(g.0, HANDLE(f.as_raw_handle())) }.is_err() {
        // Já acabou sozinho, ou não dá para garantir o fim dele.
        if !matches!(f.try_wait(), Ok(Some(_))) {
            let _ = f.kill();
            return None;
        }
    }
    Some((f, g))
}
/// Programas de console costumam escrever no código de página antigo; os novos, em UTF-8.
fn decifrar(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(t) => t.trim_start_matches('\u{feff}').into(),
        Err(_) => unsafe {
            let mut v = vec![0u16; b.len() * 2 + 2];
            let n = MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut v));
            String::from_utf16_lossy(&v[..n.max(0) as usize])
        },
    }
}
fn erro(t: &str) -> Saida {
    Saida { texto: "!".into(), dica: t.into(), classe: Classe::Ruim }
}

struct Vivo {
    plugin: Plugin,
    tx: SyncSender<Ordem>,
    parar: Arc<AtomicBool>,
}
impl Drop for Vivo {
    fn drop(&mut self) {
        // Com a fila cheia a linha já está acordada e vê a marca.
        self.parar.store(true, Relaxed);
        let _ = self.tx.try_send(Ordem::Ja);
    }
}
#[derive(Default)]
pub struct Plugins(HashMap<String, Vivo>);
impl Plugins {
    /// Deixa rodando exatamente os que estão na barra. Os que não mudaram seguem como estavam.
    pub fn seguir(&mut self, na_barra: &[String], correio: &Correio) {
        let quero: Vec<Plugin> = na_barra.iter().filter_map(|c| plugins::ler(c)).collect();
        self.0.retain(|_, v| quero.contains(&v.plugin));
        for p in quero {
            if self.0.contains_key(&p.chave) {
                continue;
            }
            let (tx, rx) = sync_channel(16);
            let parar = Arc::new(AtomicBool::new(false));
            let (c, q, t, s) = (correio.clone(), p.clone(), tx.clone(), parar.clone());
            let linha = std::thread::Builder::new().name("plugin".into()).stack_size(256 * 1024);
            if linha.spawn(move || cuidar(&q, LIMITE, &rx, &t, &s, &|x| c.mandar(x))).is_ok() {
                self.0.insert(p.chave.clone(), Vivo { plugin: p, tx, parar });
            }
        }
    }
    pub fn de(&self, chave: &str) -> Option<&Plugin> {
        self.0.get(chave).map(|v| &v.plugin)
    }
    /// Um que parece estar rodando, para os testes de tela: nenhum programa é aberto.
    #[cfg(test)]
    pub fn de_mentira(&mut self, p: Plugin) {
        self.0.insert(p.chave.clone(), Vivo { plugin: p, tx: sync_channel(1).0, parar: Arc::default() });
    }
    /// Roda agora, sem esperar a vez.
    pub fn ja(&self, chave: &str) {
        if let Some(v) = self.0.get(chave) {
            let _ = v.tx.try_send(Ordem::Ja);
        }
    }
}
/// Lê a resposta em outra linha, para que um programa parado não prenda esta. Acaba quando o programa acaba.
fn ouvir(f: &mut Child, vez: u64, tx: &SyncSender<Ordem>) {
    let Some(s) = f.stdout.take() else { return };
    let tx = tx.clone();
    let _ = std::thread::Builder::new().name("plugin leitura".into()).stack_size(128 * 1024).spawn(move || {
        let mut r = BufReader::with_capacity(1024, s);
        loop {
            let mut l = vec![];
            match r.by_ref().take(MAIOR).read_until(b'\n', &mut l) {
                Ok(n) if n > 0 && tx.send(Ordem::Linha(vez, l)).is_ok() => {}
                _ => break,
            }
        }
        let _ = tx.send(Ordem::Fim(vez));
    });
}
/// Quanto esperar para rodar de novo. O que devia ficar aberto e acabou volta cada vez mais devagar. O que tem intervalo e estourou o prazo volta
/// logo, e não só na próxima vez combinada: a máquina podia estar ocupada, como acontece logo depois de ligar.
fn espera_de_novo(intervalo: Option<u32>, falhas: u32) -> Duration {
    let dobras = falhas.min(7);
    Duration::from_secs(match intervalo {
        Some(s) if falhas > 0 => u64::from(s).min(15 << dobras),
        Some(s) => u64::from(s),
        None => 5 << dobras,
    })
}
/// `limite` é quanto um comando com intervalo pode demorar: `LIMITE`, ou outro nos testes.
fn cuidar(p: &Plugin, limite: Duration, rx: &Receiver<Ordem>, tx: &SyncSender<Ordem>, parar: &AtomicBool, mandar: &dyn Fn(Novidade) -> bool) {
    let mut antes = None;
    let mut por = |s: Saida| {
        if antes.as_ref() != Some(&s) {
            antes = Some(s.clone());
            mandar(Novidade::Plugin { chave: p.chave.clone(), saida: s });
        }
    };
    let mut falhas = 0u32;
    for vez in 0u64.. {
        let desde = Instant::now();
        let (mut disse, mut sem_resposta) = (false, false);
        match abrir(&p.comando) {
            None => por(erro(t!("This plugin's command didn't open. Check the \"command\" line in its file."))),
            Some((mut f, grupo)) => {
                ouvir(&mut f, vez, tx);
                let mut ultima: Option<Vec<u8>> = None;
                let mut estourou = false;
                loop {
                    let espera = match p.intervalo {
                        Some(_) => limite.saturating_sub(desde.elapsed()),
                        None => Duration::from_secs(3600),
                    };
                    let o = if espera.is_zero() { Err(RecvTimeoutError::Timeout) } else { rx.recv_timeout(espera) };
                    if parar.load(Relaxed) {
                        drop(grupo);
                        let _ = f.wait();
                        return;
                    }
                    match o {
                        Ok(Ordem::Linha(v, l)) if v == vez && !l.iter().all(u8::is_ascii_whitespace) => {
                            disse = true;
                            if p.intervalo.is_none() {
                                por(plugins::entender(&decifrar(&l)));
                                // Um plugin apressado não redesenha a barra sem parar.
                                std::thread::sleep(Duration::from_millis(60));
                            } else if ultima.is_none() {
                                ultima = Some(l);
                            }
                        }
                        Ok(Ordem::Fim(v)) if v == vez => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) if p.intervalo.is_some() => {
                            estourou = true;
                            break;
                        }
                        _ => {}
                    }
                }
                drop(grupo);
                let _ = f.wait();
                match ultima {
                    Some(l) => por(plugins::entender(&decifrar(&l))),
                    None if estourou => {
                        sem_resposta = true;
                        por(erro(t!("This plugin took more than 15 seconds and was stopped.")));
                    }
                    // Sem resposta, some da barra: é como um script diz que não há nada a mostrar.
                    None if p.intervalo.is_some() => por(Saida::default()),
                    None => {}
                }
            }
        }
        // Quantas vezes seguidas deu errado: estourar o prazo, ou, para o que devia ficar aberto, acabar em menos de um minuto ou sem dizer nada.
        let bem = match p.intervalo {
            Some(_) => !sem_resposta,
            None => disse && desde.elapsed().as_secs() > 60,
        };
        falhas = if bem { 0 } else { falhas + 1 };
        let fim = Instant::now() + espera_de_novo(p.intervalo, falhas);
        loop {
            let o = rx.recv_timeout(fim.saturating_duration_since(Instant::now()));
            if parar.load(Relaxed) {
                return;
            }
            match o {
                Ok(Ordem::Ja) | Err(RecvTimeoutError::Timeout) => break,
                Err(_) => return,
                Ok(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;
    /// Roda o comando e devolve as `n` primeiras respostas; depois manda parar e espera a linha acabar.
    fn rodar(comando: &str, intervalo: Option<u32>, n: usize) -> Vec<Saida> { rodar_em(comando, intervalo, LIMITE, n) }
    fn rodar_em(comando: &str, intervalo: Option<u32>, limite: Duration, n: usize) -> Vec<Saida> {
        let p = Plugin { chave: "t".into(), comando: comando.into(), intervalo, ..Default::default() };
        let (tx, rx) = sync_channel(16);
        let (t2, parar) = (tx.clone(), Arc::new(AtomicBool::new(false)));
        let (s, r) = channel();
        let q = parar.clone();
        let l = std::thread::spawn(move || {
            cuidar(&p, limite, &rx, &t2, &q, &|x| {
                if let Novidade::Plugin { saida, .. } = x {
                    let _ = s.send(saida);
                }
                true
            })
        });
        let v = (0..n).map(|_| r.recv_timeout(limite + Duration::from_secs(20)).expect("sem resposta")).collect();
        parar.store(true, Relaxed);
        let _ = tx.try_send(Ordem::Ja);
        l.join().unwrap();
        v
    }
    #[test]
    fn uma_resposta() {
        assert_eq!(rodar("cmd /c echo oi", Some(60), 1)[0].texto, "oi");
        assert_eq!(rodar(r#"cmd /c echo {"text":"a","class":"warning"}"#, Some(60), 1)[0], Saida { texto: "a".into(), dica: String::new(), classe: Classe::Aviso });
        assert_eq!(rodar("nao-existe-mesmo.exe", Some(60), 1)[0].texto, "!");
    }
    #[test]
    fn o_exemplo_roda() {
        let p = plugins::de_texto(plugins::EXEMPLO, "e").unwrap();
        // Um PowerShell de verdade, com a máquina cheia de outros testes, pode passar dos 15 segundos.
        let s = rodar_em(&p.comando, p.intervalo, Duration::from_secs(90), 1).remove(0);
        assert!(s.texto.ends_with(" GB free"), "{s:?}");
    }
    #[test]
    fn quem_estoura_o_prazo_e_encerrado_e_tenta_logo_de_novo() {
        let t = Instant::now();
        let s = rodar_em("cmd /c ping -n 60 127.0.0.1 >nul", Some(3600), Duration::from_secs(1), 1).remove(0);
        assert_eq!((s.texto.as_str(), s.classe), ("!", Classe::Ruim));
        assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
        let seg = |intervalo, falhas| espera_de_novo(intervalo, falhas).as_secs();
        // Uma hora de intervalo: meio minuto depois do primeiro estouro, dobrando, e nunca mais que o combinado.
        assert_eq!([seg(Some(3600), 0), seg(Some(3600), 1), seg(Some(3600), 2), seg(Some(3600), 40)], [3600, 30, 60, 1920]);
        assert_eq!([seg(Some(300), 5), seg(Some(10), 1)], [300, 10]);
        // O que devia ficar aberto segue como antes.
        assert_eq!([seg(None, 1), seg(None, 3), seg(None, 40)], [10, 40, 640]);
    }
    #[test]
    fn sempre_aberto_e_encerrado() {
        // O `ping` ficaria meio minuto: parar precisa encerrar os dois processos na hora.
        let t = Instant::now();
        let v = rodar("cmd /c echo um& echo dois& ping -n 30 127.0.0.1 >nul", None, 2);
        assert_eq!((v[0].texto.as_str(), v[1].texto.as_str()), ("um", "dois"));
        assert!(t.elapsed().as_secs() < 10);
    }
    #[test]
    fn acentos() {
        assert_eq!(decifrar("é".as_bytes()), "é");
        assert_eq!(decifrar(&[0xFF]).chars().count(), 1);
    }
}
