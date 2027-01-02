//! Inicialização: o que abre com o PC, quanto demorou na última entrada e como desligar do mesmo jeito que o Windows desliga.
//! `unsafe` aqui: registro de eventos, sessão e agendador, sempre com tamanhos dados pelo Windows e punhos fechados na mesma função.
use crate::{
    escrita::{elevar, explicar, permitido, Cofre, Raiz, Registro},
    nucleo::{servir, Acao, Canal, Novidade, Servico},
    processo,
};
use std::{collections::HashMap, sync::mpsc::Receiver};
use windows::{
    core::*,
    Win32::{
        Foundation::FILETIME,
        System::{
            Com::*, EventLog::*, Registry::REG_BINARY, RemoteDesktop::*, SystemInformation::GetSystemTimeAsFileTime, TaskScheduler::*,
            Threading::GetCurrentProcessId, Variant::VARIANT,
        },
        UI::Shell::*,
    },
};
use winshell::{
    comando,
    inventario::{self, Fontes, Origem},
    registro::Chave,
};

type Res<T> = std::result::Result<T, String>;
const CV: &str = r"Software\Microsoft\Windows\CurrentVersion";
/// Como ligar e desligar um item sem apagar nada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Como {
    /// A mesma marca que o Gerenciador de Tarefas grava.
    Marca {
        raiz: Raiz,
        chave: String,
        nome: String,
    },
    Tarefa(String),
    /// Só para ver; a frase diz por quê.
    Nao(&'static str),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grupo {
    Programa,
    Tarefa,
    Servico,
}
/// Segundos contados da entrada na conta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    pub inicio: f64,
    /// Quanto o Windows levou para abrir; `None` quando ele só registrou a hora.
    pub levou: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub nome: String,
    pub grupo: Grupo,
    pub ativo: bool,
    pub como: Como,
    pub editor: String,
    pub comando: String,
    pub arquivo: String,
    pub existe: bool,
    pub origem: &'static str,
    pub local: String,
    pub admin: bool,
    pub atencao: Vec<String>,
    pub tempo: Option<Tempo>,
    /// Memória usada agora, se estiver aberto.
    pub memoria: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub itens: Vec<Item>,
    /// Segundos até o Windows terminar a lista dele, na última entrada.
    pub pronto: Option<f64>,
    pub lacunas: Vec<String>,
}
impl Estado {
    pub fn ligados(&self) -> usize {
        self.itens.iter().filter(|i| i.grupo == Grupo::Programa && i.ativo).count()
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    /// A página abriu: vale a pena ler tudo.
    Completo,
    Reler,
    /// A janela voltou: outro programa pode ter ligado ou desligado um item. Só as marcas, sem examinar os arquivos.
    Marcas,
    Ligar(String, bool),
}

// Medição ------------------------------------------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
pub struct Evento {
    pub id: u32,
    /// Centenas de nanossegundos desde 1601, como o Windows conta.
    pub quando: i64,
    pub comando: String,
}
const SEGUNDO: i64 = 10_000_000;

fn entre<'a>(t: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = t.find(a)? + a.len();
    Some(&t[i..i + t[i..].find(b)?])
}
fn sem_marcas(t: &str) -> String {
    t.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}
/// "2026-12-25T20:12:19.4961234Z" em centenas de nanossegundos desde 1601.
fn data(t: &str) -> Option<i64> {
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, mi, s) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let fr = t.get(20..).unwrap_or("").chars().take_while(char::is_ascii_digit).chain("0000000".chars()).take(7).collect::<String>().parse::<i64>().ok()?;
    // Dias desde 1/3/0 (calendário gregoriano), com o ano começando em março para o dia 29 ficar no fim.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let dias = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1;
    let ate_1601 = 584_694;
    Some(((dias - ate_1601) * 86400 + h * 3600 + mi * 60 + s) * SEGUNDO + fr)
}
fn evento(xml: &str) -> Option<Evento> {
    let id = entre(xml, "<EventID", "</EventID>")?.rsplit('>').next()?.parse().ok()?;
    let q = entre(xml, "SystemTime=", "/>").or_else(|| entre(xml, "SystemTime=", ">"))?.trim_matches(['\'', '"', ' ']);
    Some(Evento {
        id,
        quando: data(q)?,
        comando: sem_marcas(entre(xml, "Name='Command'>", "</Data>").or_else(|| entre(xml, "Name=\"Command\">", "</Data>")).unwrap_or("")),
    })
}

/// O Windows anota quando começa (9707) e termina (9708) de abrir cada programa da lista, e quando acaba a lista (9706).
fn eventos(desde: i64) -> Vec<Evento> {
    unsafe {
        let q = HSTRING::from("*[System[(EventID=9705 or EventID=9706 or EventID=9707 or EventID=9708)]]");
        let mut v = vec![];
        let Ok(r) = EvtQuery(None, w!("Microsoft-Windows-Shell-Core/Operational"), &q, EvtQueryChannelPath.0 | EvtQueryReverseDirection.0) else { return v };
        'fora: loop {
            let mut l = [0isize; 32];
            let mut n = 0;
            if EvtNext(r, &mut l, 2000, 0, &mut n).is_err() || n == 0 {
                break;
            }
            let mut fim = false;
            for h in &l[..n as usize] {
                let h = EVT_HANDLE(*h as _);
                if !fim {
                    let mut b = vec![0u16; 8192];
                    let (mut u, mut p) = (0, 0);
                    if EvtRender(None, h, EvtRenderEventXml.0, b.len() as u32 * 2, Some(b.as_mut_ptr() as _), &mut u, &mut p).is_ok() {
                        if let Some(e) = evento(&String::from_utf16_lossy(&b[..(u as usize / 2).saturating_sub(1)])) {
                            if e.quando < desde {
                                fim = true;
                            } else {
                                v.push(e);
                            }
                        }
                    }
                }
                let _ = EvtClose(h);
            }
            if fim || v.len() > 2000 {
                break 'fora;
            }
        }
        let _ = EvtClose(r);
        v.reverse();
        v
    }
}
/// Quando a pessoa entrou na conta nesta sessão.
fn entrada() -> Option<i64> {
    unsafe {
        let mut s = 0;
        ProcessIdToSessionId(GetCurrentProcessId(), &mut s).ok()?;
        let (mut p, mut n) = (PWSTR::null(), 0);
        WTSQuerySessionInformationW(None, s, WTSSessionInfo, &mut p, &mut n).ok()?;
        let t = (n as usize >= size_of::<WTSINFOW>()).then(|| std::ptr::read_unaligned(p.0 as *const WTSINFOW).LogonTime);
        WTSFreeMemory(p.0 as _);
        t.filter(|t| *t > 0)
    }
}
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

/// O evento guarda só o fim do comando, depois da última barra do caminho.
fn casa(comando: &str, evento: &str) -> bool {
    let (c, e) = (comando.trim().to_lowercase(), evento.trim().to_lowercase());
    !e.is_empty() && c.ends_with(&e) && (c.len() == e.len() || matches!(c.as_bytes()[c.len() - e.len() - 1], b'\\' | b'/'))
}
/// Só a primeira passada depois da entrada conta; o Explorer pode reabrir horas depois. Devolve o tempo de cada comando e o do fim da lista.
fn cascata(ev: &[Evento], entrada: i64, comandos: &[&str]) -> (Vec<Option<Tempo>>, Option<f64>) {
    let seg = |t: i64| (t - entrada) as f64 / SEGUNDO as f64;
    let ev: Vec<&Evento> = ev.iter().filter(|e| (0.0..600.0).contains(&seg(e.quando))).collect();
    let mut usados = vec![false; ev.len()];
    let v = comandos
        .iter()
        .map(|c| {
            let i = ev.iter().enumerate().position(|(i, e)| e.id == 9707 && !usados[i] && casa(c, &e.comando))?;
            usados[i] = true;
            let f = ev[i..].iter().find(|e| e.id == 9708 && e.comando == ev[i].comando);
            Some(Tempo { inicio: seg(ev[i].quando), levou: f.map(|f| seg(f.quando) - seg(ev[i].quando)) })
        })
        .collect();
    // A lista "uma vez só" roda de novo mais tarde: vale o fim da última que abriu algum programa.
    let ultimo = ev.iter().filter(|e| e.id == 9708).map(|e| e.quando).max();
    (v, ultimo.map(seg))
}

// Leitura ------------------------------------------------------------------------------------------------------------
/// Onde o Windows guarda a marca de cada lugar. `None`: esse lugar não tem como desligar sem apagar.
fn marca(origem: Origem, local: &str, nome: &str) -> Option<(Raiz, String, String)> {
    if nome.contains('␀') || nome == t!("(no name)") {
        return None;
    }
    let l = local.to_lowercase();
    match origem {
        Origem::Run => {
            let raiz = if l.starts_with("hklm") { Raiz::Pc } else { Raiz::Conta };
            if l.contains("policies") || !l.ends_with(r"\run") {
                return None;
            }
            Some((raiz, format!(r"{CV}\Explorer\StartupApproved\{}", if l.contains("wow6432node") { "Run32" } else { "Run" }), nome.into()))
        }
        Origem::Pasta => {
            Some((if l.contains(r"\programdata\") { Raiz::Pc } else { Raiz::Conta }, format!(r"{CV}\Explorer\StartupApproved\StartupFolder"), nome.into()))
        }
        _ => None,
    }
}
fn ligado(c: &dyn Cofre, como: &Como) -> Option<bool> {
    let Como::Marca { raiz, chave, nome } = como else { return None };
    Some(c.ler(*raiz, chave, nome).and_then(|d| d.first().copied()).is_none_or(|b| b & 1 == 0))
}
/// Doze bytes: a marca e a hora em que foi desligado, como o Windows grava.
fn bytes_da_marca(antes: Option<&[u8]>, liga: bool, agora: u64) -> [u8; 12] {
    let mut b = [0u8; 12];
    let a = antes.and_then(|a| a.first().copied()).unwrap_or(2) | 2;
    b[0] = if liga { a & !1 } else { a | 1 };
    if !liga {
        b[4..].copy_from_slice(&agora.to_le_bytes());
    }
    b
}
fn agora() -> u64 {
    let f: FILETIME = unsafe { GetSystemTimeAsFileTime() };
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

fn converter(i: &inventario::Item) -> Option<Item> {
    let ao_entrar = i.quando.contains(t!("At sign-in")) || i.quando.contains(t!("At startup"));
    let dono = i.arquivos.iter().any(|a| matches!(&a.assinatura, winshell::arquivo::Assinatura::Valida { microsoft: true, .. }));
    let arquivo = i.caminhos.last().cloned().unwrap_or_default();
    let (grupo, como) = match i.origem {
        Origem::Run | Origem::Pasta => (
            Grupo::Programa,
            marca(i.origem, &i.local, &i.nome).map_or(Como::Nao(t!("Set by a rule on this PC")), |(raiz, chave, nome)| Como::Marca { raiz, chave, nome }),
        ),
        Origem::RunOnce => (Grupo::Programa, Como::Nao(t!("Opens only once, then leaves the list"))),
        Origem::Tarefa if ao_entrar && !i.comum => (Grupo::Tarefa, Como::Tarefa(i.local.clone())),
        Origem::Servico if !i.comum && !dono => (Grupo::Servico, Como::Nao(t!("Services are changed on the Windows screen"))),
        _ => return None,
    };
    // A descrição do programa diz mais que o nome da chave, menos quando quem abre é um intermediário, como o PowerShell.
    let direto = i.caminhos.first().is_some_and(|c| !comando::intermediario(c));
    let desc = if grupo == Grupo::Programa && direto { processo::descricao(&arquivo) } else { String::new() };
    let nome = if (2..=48).contains(&desc.chars().count()) {
        desc
    } else if i.origem == Origem::Pasta {
        processo::sem_extensao(&i.nome)
    } else {
        i.nome.clone()
    };
    Some(Item {
        id: format!("{}|{}|{}", i.origem.rotulo(), i.local, i.nome),
        nome,
        grupo,
        ativo: i.ativo,
        como,
        editor: i.editor(),
        comando: i.comando.clone(),
        existe: winshell::arquivo::existe(&arquivo),
        arquivo,
        origem: i.origem.rotulo(),
        local: i.local.clone(),
        admin: i.privilegiado,
        atencao: i.atencao.clone(),
        tempo: None,
        memoria: None,
    })
}
/// Aplicativos da Loja: o Windows guarda o estado por aplicativo. Só mostramos; quem muda é a tela dele.
const DA_LOJA: &str = "Loja|";
fn da_loja() -> Vec<Item> {
    let base = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
    let Ok(k) = Chave::usuario().abrir(base) else { return vec![] };
    let mut v = vec![];
    for p in k.subchaves().unwrap_or_default() {
        let Ok(a) = k.abrir(&p) else { continue };
        for t in a.subchaves().unwrap_or_default() {
            let Some(s) = a.abrir(&t).ok().and_then(|t| t.numero("State")) else { continue };
            if s <= 4 {
                v.push((p.clone(), t, s == 2 || s == 4));
            }
        }
    }
    if v.is_empty() {
        return vec![];
    }
    let nomes = nomes_da_loja();
    // Sem nome na lista de aplicativos, o pacote já foi removido e só sobrou a marca.
    v.into_iter()
        .filter_map(|(p, t, ativo)| {
            Some(Item {
                id: format!("{DA_LOJA}{p}|{t}"),
                nome: nomes.get(&p.to_lowercase())?.clone(),
                grupo: Grupo::Programa,
                ativo,
                como: Como::Nao(t!("Store app: change it on the Windows screen")),
                editor: "Microsoft Store".into(),
                comando: String::new(),
                arquivo: String::new(),
                existe: false,
                origem: t!("Store app"),
                local: p,
                admin: false,
                atencao: vec![],
                tempo: None,
                memoria: None,
            })
        })
        .collect()
}
/// Nome de cada aplicativo da pasta "Aplicativos", pela família do pacote.
fn nomes_da_loja() -> HashMap<String, String> {
    let mut m = HashMap::new();
    let _ = (|| -> Result<()> {
        unsafe {
            let p: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
            let e: IEnumShellItems = p.BindToHandler(None, &BHID_EnumItems)?;
            let t = |r: Result<PWSTR>| -> String {
                r.map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as _));
                    s
                })
                .unwrap_or_default()
            };
            loop {
                let mut l = [None];
                let mut n = 0;
                if e.Next(&mut l, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(i) = l[0].take() else { break };
                let id = t(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING));
                if let Some((fam, _)) = id.split_once('!') {
                    m.entry(fam.to_lowercase()).or_insert_with(|| t(i.GetDisplayName(SIGDN_NORMALDISPLAY)));
                }
            }
            Ok(())
        }
    })();
    m
}

/// Nome de um aplicativo da Loja pela família do pacote. A lista é lida uma vez por linha de execução.
pub fn nome_da_loja(familia: &str) -> Option<String> {
    thread_local!(static N: std::cell::OnceCell<HashMap<String, String>> = const { std::cell::OnceCell::new() });
    N.with(|n| n.get_or_init(nomes_da_loja).get(&familia.to_lowercase()).cloned())
}

pub fn ler() -> Estado {
    let inv = inventario::ler(&Fontes::deste_pc());
    let mut itens: Vec<Item> = inv.itens.iter().filter_map(converter).collect();
    itens.extend(da_loja());
    let mut vistos = std::collections::HashSet::new();
    itens.retain(|i| vistos.insert(i.id.clone()));
    let mut pronto = None;
    if let Some(e) = entrada() {
        let ev = eventos(e);
        let run: Vec<usize> = (0..itens.len()).filter(|i| itens[*i].origem == Origem::Run.rotulo()).collect();
        let (t, p) = cascata(&ev, e, &run.iter().map(|i| itens[*i].comando.as_str()).collect::<Vec<_>>());
        pronto = p;
        for (i, t) in run.into_iter().zip(t) {
            itens[i].tempo = t;
        }
        let abertos = winshell::processos::Medidor::default().medir().processos;
        for i in itens.iter_mut().filter(|i| i.ativo && !i.arquivo.is_empty()) {
            let meus = || abertos.iter().filter(|p| p.caminho.eq_ignore_ascii_case(&i.arquivo));
            let m: u64 = meus().map(|p| p.memoria).sum();
            if m > 0 {
                i.memoria = Some(m);
            }
            // Sem registro do Windows, vale a hora em que o programa que ainda está aberto começou, se foi logo depois da entrada.
            if i.tempo.is_none() && i.grupo != Grupo::Servico {
                i.tempo = meus()
                    .map(|p| (p.id.criacao - e) as f64 / SEGUNDO as f64)
                    .filter(|s| (0.0..600.0).contains(s))
                    .min_by(f64::total_cmp)
                    .map(|inicio| Tempo { inicio, levou: None });
            }
        }
    }
    itens.sort_by_key(ordem);
    Estado { itens, pronto, lacunas: inv.lacunas }
}
fn ordem(i: &Item) -> (u8, bool, String) {
    (i.grupo as u8, !i.ativo, i.nome.to_lowercase())
}
/// Quantos programas abrem com o PC, sem examinar arquivos: só para o resumo.
pub fn contar() -> usize {
    let c = Registro;
    let mut n = 0;
    for (raiz, k) in [(Raiz::Conta, Chave::usuario()), (Raiz::Pc, Chave::maquina())] {
        for p in [r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"] {
            for v in k.abrir(p).ok().and_then(|k| k.valores().ok()).unwrap_or_default() {
                if v.texto().is_none_or(|t| t.trim().is_empty()) {
                    continue;
                }
                if marca(Origem::Run, &format!(r"{}\{p}", raiz.nome()), &v.nome)
                    .is_some_and(|(raiz, chave, nome)| ligado(&c, &Como::Marca { raiz, chave, nome }) == Some(true))
                {
                    n += 1;
                }
            }
        }
    }
    for f in [&FOLDERID_Startup, &FOLDERID_CommonStartup] {
        let Some(d) = winshell::sistema::pasta(f) else { continue };
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let nome = e.file_name().to_string_lossy().into_owned();
            if !nome.eq_ignore_ascii_case("desktop.ini")
                && marca(Origem::Pasta, &d, &nome).is_some_and(|(raiz, chave, nome)| ligado(&c, &Como::Marca { raiz, chave, nome }) == Some(true))
            {
                n += 1;
            }
        }
    }
    n + da_loja().iter().filter(|i| i.ativo).count()
}

// Escrita ------------------------------------------------------------------------------------------------------------
/// Liga ou desliga a tarefa sem mudar mais nada nela. As do PC inteiro pedem o administrador só para isso.
fn ligar_tarefa(caminho: &str, liga: bool) -> Res<()> {
    permitido()?;
    let r: Result<()> = (|| unsafe {
        let v = VARIANT::default();
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&v, &v, &v, &v)?;
        s.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(caminho.trim_start_matches('\\')))?.SetEnabled(liga.into())
    })();
    match r {
        Ok(()) => Ok(()),
        Err(e) if e.code().0 as u32 == 0x80070005 => {
            elevar("schtasks.exe", &comando_tarefa(caminho, liga).ok_or(t!("This task's name has characters that can't be passed along safely."))?)
        }
        Err(e) => Err(explicar(t!("Couldn't change the task"), &e)),
    }
}
fn comando_tarefa(c: &str, liga: bool) -> Option<String> {
    if c.is_empty() || c.ends_with('\\') || c.chars().any(|c| c == '"' || c.is_control()) {
        return None;
    }
    Some(format!("/change /tn \"{c}\" /{}", if liga { "enable" } else { "disable" }))
}

pub struct Partida<C: Cofre> {
    pub cofre: C,
    pub tarefa: Box<dyn FnMut(&str, bool) -> Res<()>>,
    pub ler: Box<dyn FnMut() -> Estado>,
    pub contar: Box<dyn FnMut() -> usize>,
    pub loja: Box<dyn FnMut() -> Vec<Item>>,
    pub e: Option<Estado>,
}
impl<C: Cofre> Servico for Partida<C> {
    type Pedido = Pedido;
    fn atender(&mut self, p: Pedido) -> Res<Option<(String, Option<Acao>)>> {
        match p {
            Pedido::Completo => {
                if self.e.is_none() {
                    self.e = Some((self.ler)());
                }
                Ok(None)
            }
            Pedido::Reler => {
                if self.e.is_some() {
                    self.e = Some((self.ler)());
                }
                Ok(None)
            }
            Pedido::Marcas => {
                if let Some(e) = &mut self.e {
                    for i in &mut e.itens {
                        i.ativo = ligado(&self.cofre, &i.como).unwrap_or(i.ativo);
                    }
                    // Os da Loja não têm a mesma marca: a lista deles é curta e vem inteira.
                    let loja = (self.loja)();
                    e.itens.retain_mut(|i| match loja.iter().find(|l| l.id == i.id) {
                        Some(l) => {
                            i.ativo = l.ativo;
                            true
                        }
                        None => !i.id.starts_with(DA_LOJA),
                    });
                    let novos: Vec<Item> = loja.into_iter().filter(|l| !e.itens.iter().any(|i| i.id == l.id)).collect();
                    if !novos.is_empty() {
                        e.itens.extend(novos);
                        e.itens.sort_by_key(ordem);
                    }
                }
                Ok(None)
            }
            Pedido::Ligar(id, liga) => {
                let i = self.e.as_mut().and_then(|e| e.itens.iter_mut().find(|i| i.id == id)).ok_or(t!("That item is no longer on the list."))?;
                match &i.como {
                    Como::Marca { raiz, chave, nome } => {
                        let b = bytes_da_marca(self.cofre.ler(*raiz, chave, nome).as_deref(), liga, agora());
                        self.cofre.gravar(*raiz, chave, nome, REG_BINARY, &b)?;
                    }
                    Como::Tarefa(t) => (self.tarefa)(t, liga)?,
                    Como::Nao(p) => return Err(format!("{p}.")),
                }
                // A marca é relida: vale o que ficou gravado, não o que pedimos.
                i.ativo = ligado(&self.cofre, &i.como).unwrap_or(liga);
                if i.ativo != liga {
                    return Err(t!("Windows didn't save the change.").into());
                }
                Ok(Some((
                    format!("{} {}", i.nome, if liga { t!("opens with the PC again") } else { t!("no longer opens with the PC") }),
                    Some(Acao::Partida(Pedido::Ligar(id, !liga))),
                )))
            }
        }
    }
    fn estado(&mut self) -> Option<Novidade> {
        Some(match &self.e {
            Some(e) => Novidade::Partida(e.clone()),
            None => Novidade::Contagem((self.contar)()),
        })
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    canal.rodar(move |c| {
        servir(&mut Partida { cofre: Registro, tarefa: Box::new(ligar_tarefa), ler: Box::new(ler), contar: Box::new(contar), loja: Box::new(da_loja), e: None }, &rx, c)
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::escrita::testes::Mapa;
    use std::{cell::RefCell, rc::Rc, sync::mpsc};
    fn item(id: &str, como: Como) -> Item {
        Item {
            id: id.into(),
            nome: id.into(),
            grupo: Grupo::Programa,
            ativo: true,
            como,
            editor: String::new(),
            comando: String::new(),
            arquivo: String::new(),
            existe: false,
            origem: "",
            local: String::new(),
            admin: false,
            atencao: vec![],
            tempo: None,
            memoria: None,
        }
    }
    #[test]
    fn datas() {
        assert_eq!(data("1601-01-01T00:00:00.0000000Z"), Some(0));
        assert_eq!(data("1970-01-01T00:00:00Z"), Some(116_444_736_000_000_000));
        assert_eq!(data("2024-02-29T12:00:00.5Z"), Some(133_536_816_005_000_000));
        assert_eq!(data("ontem"), None);
        assert_eq!(data(""), None);
    }
    #[test]
    fn le_o_evento() {
        let x = r#"<Event xmlns='x'><System><Provider Name='a'/><EventID>9707</EventID><TimeCreated SystemTime='1970-01-01T00:00:01.0000000Z'/></System><EventData><Data Name='Command'>App.exe&quot; --a &amp; b</Data></EventData></Event>"#;
        assert_eq!(evento(x), Some(Evento { id: 9707, quando: 116_444_736_010_000_000, comando: "App.exe\" --a & b".into() }));
        assert_eq!(evento("<lixo>"), None);
    }
    #[test]
    fn comando_do_evento_casa_so_no_fim_do_caminho() {
        assert!(casa(r#""C:\P\Bitwarden.exe" --autostart"#, r#"Bitwarden.exe" --autostart"#));
        assert!(casa(r"%windir%\system32\Sec.exe", "Sec.exe "));
        assert!(!casa(r"C:\P\MeuSec.exe", "Sec.exe"));
        assert!(!casa("a", ""));
    }
    #[test]
    fn cascata_so_da_entrada() {
        let e = |id, s: f64, c: &str| Evento { id, quando: 1000 * SEGUNDO + (s * SEGUNDO as f64) as i64, comando: c.into() };
        let ev = [
            e(9707, -50.0, "a.exe"),
            e(9705, 4.0, ""),
            e(9707, 4.0, "a.exe"),
            e(9708, 7.0, "a.exe"),
            e(9707, 7.0, "b.exe"),
            e(9708, 9.5, "b.exe"),
            e(9706, 9.5, ""),
            e(9707, 5000.0, "b.exe"),
            e(9706, 5001.0, ""),
        ];
        let (t, p) = cascata(&ev, 1000 * SEGUNDO, &[r"C:\b.exe", r"C:\a.exe", r"C:\c.exe", r"C:\a.exe"]);
        assert_eq!(t[0], Some(Tempo { inicio: 7.0, levou: Some(2.5) }));
        assert_eq!(t[1], Some(Tempo { inicio: 4.0, levou: Some(3.0) }));
        assert_eq!(t[2], None);
        assert_eq!(t[3], None, "um evento não serve a dois itens");
        assert_eq!(p, Some(9.5));
        assert_eq!(cascata(&[], 0, &["a"]), (vec![None], None));
    }
    #[test]
    fn onde_fica_a_marca() {
        let m = |o, l: &str| marca(o, l, "X").map(|m| (m.0, m.1.rsplit('\\').next().unwrap().to_string()));
        assert_eq!(m(Origem::Run, r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"), Some((Raiz::Conta, "Run".into())));
        assert_eq!(m(Origem::Run, r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"), Some((Raiz::Pc, "Run32".into())));
        assert_eq!(m(Origem::Run, r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run"), None);
        assert_eq!(m(Origem::Pasta, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\StartUp"), Some((Raiz::Pc, "StartupFolder".into())));
        assert_eq!(m(Origem::RunOnce, r"HKCU\x\RunOnce"), None);
        assert_eq!(marca(Origem::Run, r"HKCU\a\Run", "a␀"), None);
    }
    #[test]
    fn marca_igual_a_do_windows() {
        assert_eq!(bytes_da_marca(None, false, 0x0102), [3, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes_da_marca(Some(&[3, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9]), true, 7), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes_da_marca(Some(&[6]), false, 0)[0], 7);
        assert_eq!(bytes_da_marca(Some(&[]), true, 0)[0], 2);
    }
    #[test]
    fn desligar_e_desfazer() {
        let como = Como::Marca { raiz: Raiz::Conta, chave: "K".into(), nome: "App".into() };
        let pedidos = Rc::new(RefCell::new(vec![]));
        let p2 = pedidos.clone();
        let e = Estado { itens: vec![item("App", como.clone()), item("T", Como::Tarefa(r"\T".into())), item("S", Como::Nao("não"))], ..Default::default() };
        let mut s = Partida {
            cofre: Mapa::default(),
            tarefa: Box::new(move |c, l| {
                p2.borrow_mut().push((c.to_string(), l));
                Ok(())
            }),
            ler: Box::new(move || e.clone()),
            contar: Box::new(|| 3),
            loja: Box::new(Vec::new),
            e: None,
        };
        assert!(matches!(s.estado(), Some(Novidade::Contagem(3))));
        s.atender(Pedido::Completo).unwrap();
        let (t, d) = s.atender(Pedido::Ligar("App".into(), false)).unwrap().unwrap();
        assert_eq!(t, "App não abre mais com o PC");
        assert_eq!(ligado(&s.cofre, &como), Some(false));
        assert_eq!(s.e.as_ref().unwrap().ligados(), 2);
        let Some(Acao::Partida(p)) = d else { panic!() };
        s.atender(p).unwrap();
        assert_eq!(ligado(&s.cofre, &como), Some(true));
        s.atender(Pedido::Ligar("T".into(), false)).unwrap();
        assert_eq!(*pedidos.borrow(), [(r"\T".to_string(), false)]);
        assert!(s.atender(Pedido::Ligar("S".into(), false)).is_err());
        assert!(s.atender(Pedido::Ligar("sumiu".into(), false)).is_err());
        s.cofre.recusa = true;
        assert!(s.atender(Pedido::Ligar("App".into(), false)).is_err());
        assert!(s.e.as_ref().unwrap().itens[0].ativo, "falhou: continua ligado");
        // Pelo canal: a falha chega como frase e o estado de verdade vem logo depois.
        let (tx, rx) = mpsc::channel();
        let (c, r) = crate::nucleo::canal_de_teste();
        tx.send(Pedido::Ligar("App".into(), false)).unwrap();
        drop(tx);
        servir(&mut s, &rx, &c);
        drop(c);
        let n: Vec<_> = r.iter().collect();
        assert!(matches!(&n[1], Novidade::Falhou(_)));
        assert!(matches!(&n[2], Novidade::Partida(e) if e.itens[0].ativo));
    }
    /// O Gerenciador de Tarefas desligou um item com os Ajustes abertos: ao voltar, a chave mostra o de agora, sem examinar tudo de novo.
    #[test]
    fn voltar_para_a_janela_rele_as_marcas() {
        let como = Como::Marca { raiz: Raiz::Conta, chave: "K".into(), nome: "App".into() };
        let loja = |n: &str, ativo| Item { ativo, ..item(&format!("{DA_LOJA}{n}"), Como::Nao("loja")) };
        let na_loja = Rc::new(RefCell::new(vec![loja("Fica", true), loja("Sai", true)]));
        let (l, mut lidas) = (na_loja.clone(), 0);
        let e = Estado { itens: vec![item("App", como.clone()), loja("Fica", true), loja("Sai", true), item("S", Como::Nao("não"))], ..Default::default() };
        let mut s = Partida {
            cofre: Mapa::default(),
            tarefa: Box::new(|_, _| Ok(())),
            ler: Box::new(move || {
                lidas += 1;
                assert_eq!(lidas, 1, "só a primeira leitura é completa");
                e.clone()
            }),
            contar: Box::new(|| 3),
            loja: Box::new(move || l.borrow().clone()),
            e: None,
        };
        // Antes de a página abrir não há o que reler.
        s.atender(Pedido::Marcas).unwrap();
        assert!(matches!(s.estado(), Some(Novidade::Contagem(3))));
        s.atender(Pedido::Completo).unwrap();
        s.cofre.gravar(Raiz::Conta, "K", "App", REG_BINARY, &bytes_da_marca(None, false, 1)).unwrap();
        *na_loja.borrow_mut() = vec![loja("Fica", false)];
        s.atender(Pedido::Marcas).unwrap();
        let visto = |s: &Partida<Mapa>| s.e.as_ref().unwrap().itens.iter().map(|i| format!("{}{}", i.id.trim_start_matches(DA_LOJA), if i.ativo { "+" } else { "-" })).collect::<Vec<_>>().join(" ");
        assert_eq!(visto(&s), "App- Fica- S+", "ninguém muda de lugar");
        // Um aplicativo da Loja instalado nesse meio-tempo entra na ordem da página.
        *na_loja.borrow_mut() = vec![loja("Fica", false), loja("Novo", true)];
        s.atender(Pedido::Marcas).unwrap();
        assert_eq!(visto(&s), "Novo+ S+ App- Fica-");
    }
    #[test]
    fn tarefa_com_nome_perigoso() {
        assert_eq!(comando_tarefa(r"\A b", false).unwrap(), "/change /tn \"\\A b\" /disable");
        for r in ["", "a\"b", "a\\", "a\nb"] {
            assert!(comando_tarefa(r, true).is_none());
        }
    }
}
