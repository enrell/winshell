//! Junta tudo o que pode iniciar sozinho no PC. Só lê; o que não consegue ler vira uma lacuna declarada.
use crate::{arquivo::{self, *}, comando::*, registro::{Chave, Falha, Valor}, sistema::{self, Com}};
use std::{collections::{BTreeSet, HashMap}, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex}};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, FOLDERID_Windows};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origem { Run, RunOnce, Pasta, Tarefa, Servico, Driver, Entrada, Desvio, Biblioteca, Wmi, Com, Shell, Conta }
impl Origem {
    pub fn rotulo(self) -> &'static str {
        match self {
            Origem::Run => t!("Registry (Run)"), Origem::RunOnce => t!("Registry (once)"), Origem::Pasta => t!("Startup folder"), Origem::Tarefa => t!("Scheduled task"), Origem::Servico => t!("Service"), Origem::Driver => "Driver",
            Origem::Entrada => t!("Windows entry point"), Origem::Desvio => t!("Program redirect"), Origem::Biblioteca => t!("Library loaded into programs"), Origem::Wmi => t!("WMI event"), Origem::Com => t!("COM component"),
            Origem::Shell => t!("Context menu and icons"), Origem::Conta => t!("Account setting"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub nome: String, pub origem: Origem, /// Chave do registro, pasta ou caminho da tarefa.
    pub local: String, pub comando: String, pub quando: String,
    pub ativo: bool, /// Roda com mais direitos do que um programa comum da sua conta.
    pub privilegiado: bool, /// Faz parte do Windows ou não inicia nada sozinho: some da lista curta.
    pub comum: bool,
    pub caminhos: Vec<String>, pub arquivos: Vec<Arquivo>, pub atencao: Vec<String>,
}
impl Item {
    fn novo(nome: impl Into<String>, origem: Origem, local: impl Into<String>, comando: impl Into<String>, quando: &str) -> Item {
        Item { nome: visivel(&nome.into()), origem, local: local.into(), comando: comando.into(), quando: quando.into(), ativo: true, privilegiado: false, comum: false, caminhos: vec![], arquivos: vec![], atencao: vec![] }
    }
    pub fn editor(&self) -> String {
        match self.arquivos.last().map(|a| (&a.assinatura, a.situacao)) {
            None => "—".into(), Some((_, Situacao::NaoExiste)) => t!("File not found").into(), Some((_, Situacao::Rede)) => t!("File on the network").into(),
            Some((Assinatura::Valida { nome, .. }, _)) => nome.clone(), Some((Assinatura::Ausente, _)) => t!("Not signed").into(), Some((Assinatura::Invalida(_), _)) => t!("Invalid signature").into(), Some((Assinatura::SemAcesso, _)) => t!("No access").into(),
        }
    }
}
#[derive(Debug, Default)]
pub struct Inventario { pub itens: Vec<Item>, pub lacunas: Vec<String>, pub elevado: bool }

/// De onde ler. Os testes usam um registro particular no lugar do verdadeiro.
pub struct Fontes { pub usuario: Chave, pub maquina: Chave, pub sistema: bool }
impl Fontes { pub fn deste_pc() -> Fontes { Fontes { usuario: Chave::usuario(), maquina: Chave::maquina(), sistema: true } } }

/// Um nome com caracteres de controle some no Editor do Registro; aqui ele aparece.
fn visivel(s: &str) -> String { let s: String = s.chars().map(|c| if c.is_control() { '␀' } else { c }).collect(); if s.trim().is_empty() { t!("(no name)").into() } else { s } }

struct Coleta<'a> { f: &'a Fontes, windows: String, itens: Vec<Item>, lacunas: BTreeSet<String> }
const CV: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion"; const CV32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion";
const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"; const NT32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion";
const CONTROLE: &str = r"SYSTEM\CurrentControlSet\Control";

impl Coleta<'_> {
    fn abrir(&mut self, maquina: bool, p: &str) -> Option<Chave> {
        match (if maquina { &self.f.maquina } else { &self.f.usuario }).abrir(p) { Ok(k) => Some(k), Err(Falha::NaoExiste) => None, Err(_) => { self.lacunas.insert(local(maquina, p)); None } }
    }
    fn valores(&mut self, maquina: bool, p: &str) -> Vec<Valor> {
        let Some(k) = self.abrir(maquina, p) else { return vec![] };
        k.valores().unwrap_or_else(|_| { self.lacunas.insert(local(maquina, p)); vec![] })
    }
    fn subchaves(&mut self, maquina: bool, p: &str) -> Vec<String> {
        let Some(k) = self.abrir(maquina, p) else { return vec![] };
        k.subchaves().unwrap_or_else(|_| { self.lacunas.insert(local(maquina, p)); vec![] })
    }

    /// Acha o arquivo como o Windows acharia: caminho completo, depois System32, Windows e PATH.
    fn achar(&self, p: &str) -> String {
        let p = normalizar(&arquivo::expandir(p), &self.windows); if p.is_empty() || de_rede(&p) || p.contains(':') { return if existe(&p) || !extensao(&p).is_empty() { p } else if existe(&format!("{p}.exe")) { format!("{p}.exe") } else { p }; }
        let nomes = if extensao(&p).is_empty() { vec![format!("{p}.exe"), format!("{p}.dll"), p.clone()] } else { vec![p.clone()] };
        let caminho = std::env::var("PATH").unwrap_or_default();
        for d in [format!(r"{}\System32", self.windows), self.windows.clone(), format!(r"{}\System32\drivers", self.windows)].iter().map(String::as_str).chain(caminho.split(';')) {
            if d.is_empty() || de_rede(d) { continue; }
            for n in &nomes { let c = format!(r"{}\{n}", d.trim_end_matches('\\')); if existe(&c) { return c; } }
        }
        p
    }
    /// Programa mais os arquivos que ele recebe para executar. O último é o que interessa mostrar.
    fn caminhos(&self, programa: &str, argumentos: &str) -> Vec<String> {
        let p = self.achar(programa); if p.is_empty() { return vec![]; }
        let mut v = vec![p.clone()];
        if intermediario(&p) {
            let a = arquivo::expandir(argumentos); let mut achados = arquivos_nos_argumentos(&a);
            if achados.is_empty() { if let Some(x) = programa_nos_argumentos(&a) { achados.push(self.achar(&x)); } }
            v.extend(achados.into_iter().filter(|x| !x.eq_ignore_ascii_case(&p)));
        }
        v
    }
    fn por_comando(&self, c: &str) -> Vec<String> { let c = normalizar_inicio(&arquivo::expandir(c), &self.windows); let (p, a) = partir(&c, &existe); self.caminhos(&p, &a) }
    fn juntar(&mut self, mut i: Item) { if i.caminhos.is_empty() && !i.comando.is_empty() { i.caminhos = self.por_comando(&i.comando); } self.itens.push(i); }
    fn clsid(&mut self, id: &str) -> Option<String> {
        for (m, p) in [(false, r"Software\Classes\CLSID"), (true, r"SOFTWARE\Classes\CLSID"), (true, r"SOFTWARE\Classes\WOW6432Node\CLSID")] {
            for s in ["InprocServer32", "LocalServer32"] { if let Some(t) = self.abrir(m, &format!(r"{p}\{id}\{s}")).and_then(|k| k.texto("")) { return Some(t); } }
        }
        None
    }

    fn run(&mut self) {
        for (m, base, aprov) in [(false, CV, "Run"), (false, CV32, "Run32"), (true, CV, "Run"), (true, CV32, "Run32")] {
            let estados = self.valores(m, &format!(r"{CV}\Explorer\StartupApproved\{aprov}"));
            for (chave, o) in [("Run", Origem::Run), (r"Policies\Explorer\Run", Origem::Run), ("RunOnce", Origem::RunOnce), ("RunServices", Origem::Run), ("RunServicesOnce", Origem::RunOnce)] {
                let p = format!(r"{base}\{chave}");
                for v in self.valores(m, &p) {
                    let Some(t) = v.texto().filter(|t| !t.trim().is_empty()) else { continue };
                    let mut i = Item::novo(&v.nome, o, local(m, &p), t, if o == Origem::Run { t!("At sign-in") } else { t!("Once, at sign-in") });
                    if chave == "Run" { i.ativo = !desligado(&estados, &v.nome); }
                    if v.nome.chars().any(char::is_control) { i.atencao.push(t!("The name is written in a way Registry Editor doesn't show").into()); }
                    self.juntar(i);
                }
            }
        }
        for base in [CV, CV32] {
            let p = format!(r"{base}\RunOnceEx");
            for s in self.subchaves(true, &p) { let p = format!(r"{p}\{s}"); for v in self.valores(true, &p) { if let Some(t) = v.texto().filter(|t| !t.is_empty()) { self.juntar(Item::novo(&v.nome, Origem::RunOnce, local(true, &p), t, t!("Once, at sign-in"))); } } }
        }
    }

    fn pastas(&mut self) {
        let padrao = r"\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup";
        for (m, id) in [(false, &FOLDERID_Startup), (true, &FOLDERID_CommonStartup)] {
            let Some(d) = sistema::pasta(id) else { self.lacunas.insert(t!("Startup folder").into()); continue };
            if !m && !d.to_ascii_lowercase().ends_with(&padrao.to_ascii_lowercase()) { let mut i = Item::novo(t!("Startup folder was moved"), Origem::Conta, local(false, &format!(r"{CV}\Explorer\User Shell Folders")), &d, t!("At sign-in")); i.atencao.push(t!("This account's Startup folder isn't in the default place").into()); self.itens.push(i); }
            let estados = self.valores(m, &format!(r"{CV}\Explorer\StartupApproved\StartupFolder"));
            let Ok(l) = std::fs::read_dir(&d) else { self.lacunas.insert(d); continue };
            for e in l.flatten() {
                let nome = e.file_name().to_string_lossy().into_owned(); if nome.eq_ignore_ascii_case("desktop.ini") { continue; }
                let c = e.path().to_string_lossy().into_owned(); let mut i = Item::novo(&nome, Origem::Pasta, &d, &c, t!("At sign-in")); i.ativo = !desligado(&estados, &nome);
                if extensao(&nome) == "lnk" { match sistema::atalho(&c) { Some((p, a)) if !p.is_empty() => { i.comando = format!("{p} {a}").trim().into(); i.caminhos = self.caminhos(&p, &a); } _ => { i.caminhos = vec![c]; } } } else { i.caminhos = vec![c]; }
                self.itens.push(i);
            }
        }
    }

    fn tarefas(&mut self) {
        let mut erros = vec![];
        for t in sistema::tarefas(&mut erros) {
            if t.quando.is_empty() { continue; } // só roda se alguém mandar
            let conta = t.conta.to_ascii_uppercase(); let nome = t.caminho.rsplit('\\').next().unwrap_or("").to_string();
            let do_sistema = ["SYSTEM", "S-1-5-18", "S-1-5-19", "S-1-5-20", "LOCAL SERVICE", "NETWORK SERVICE", "S-1-5-32-544"].iter().any(|c| conta == *c || conta.ends_with(&format!(r"\{c}")));
            let mut i = Item::novo(nome, Origem::Tarefa, &t.caminho, "", &t.quando.join(", ")); i.ativo = t.ativa; i.privilegiado = t.maximo || do_sistema;
            i.comando = t.acoes.iter().map(|(p, a)| format!("{p} {a}").trim().to_string()).collect::<Vec<_>>().join("  +  ");
            for (p, a) in &t.acoes { let c = self.caminhos(p.trim().trim_matches('"'), a); i.caminhos.extend(c); }
            for c in &t.com { if let Some(d) = self.clsid(c) { let d = self.por_comando(&d); i.caminhos.extend(d); } if !i.comando.is_empty() { i.comando.push_str("  +  "); } i.comando.push_str(&format!("COM {c}")); }
            self.itens.push(i);
        }
        self.lacunas.extend(erros);
    }

    fn servicos(&mut self) {
        let base = r"SYSTEM\CurrentControlSet\Services";
        for s in self.subchaves(true, base) {
            let p = format!(r"{base}\{s}"); let Some(k) = self.abrir(true, &p) else { continue };
            let Ok(vs) = k.valores() else { self.lacunas.insert(local(true, &p)); continue };
            let num = |n: &str| vs.iter().find(|v| v.nome.eq_ignore_ascii_case(n)).and_then(Valor::numero); let txt = |n: &str| vs.iter().find(|v| v.nome.eq_ignore_ascii_case(n)).and_then(Valor::texto).filter(|t| !t.trim().is_empty());
            let (Some(inicio), Some(tipo)) = (num("Start"), num("Type")) else { continue }; let driver = tipo & 0xB != 0;
            let gatilho = k.abrir("TriggerInfo").is_ok(); if inicio > 2 && !(inicio == 3 && gatilho && !driver) { continue; }
            let quando = match (inicio, driver) { (0 | 1, _) => t!("At startup"), (2, _) => t!("At startup"), _ => t!("When Windows signals it") };
            let cmd = txt("ImagePath").unwrap_or_else(|| if driver { format!(r"\SystemRoot\System32\drivers\{s}.sys") } else { String::new() }); if cmd.is_empty() { continue; }
            let mut i = Item::novo(txt("DisplayName").filter(|n| !n.starts_with('@')).unwrap_or_else(|| s.clone()), if driver { Origem::Driver } else { Origem::Servico }, local(true, &p), &cmd, quando);
            i.privilegiado = true; i.caminhos = self.por_comando(&cmd);
            if nome_do_arquivo(i.caminhos.first().map_or("", |c| c)).eq_ignore_ascii_case("svchost.exe") {
                let d = k.abrir("Parameters").ok().and_then(|k| k.texto("ServiceDll")).or_else(|| txt("ServiceDll")); if let Some(d) = d { let d = self.achar(&d); i.caminhos.push(d); }
            }
            self.itens.push(i);
        }
    }

    /// Valores que o Windows lê ao iniciar. Fora do padrão, merecem atenção.
    fn entradas(&mut self) {
        for (m, p, nome, padrao) in [
            (true, format!(r"{NT}\Winlogon"), "Shell", "explorer.exe"), (true, format!(r"{NT}\Winlogon"), "Userinit", "userinit.exe"), (true, format!(r"{NT}\Winlogon"), "Taskman", ""), (true, format!(r"{NT}\Winlogon"), "AppSetup", ""), (true, format!(r"{NT}\Winlogon"), "VmApplet", "systempropertiesperformance.exe /pagefile"),
            (false, format!(r"{NT}\Winlogon"), "Shell", ""), (false, format!(r"{NT}\Winlogon"), "Userinit", ""), (false, format!(r"{CV}\Policies\System"), "Shell", ""), (true, format!(r"{CV}\Policies\System"), "Shell", ""),
            (true, format!(r"{NT}\Windows"), "Load", ""), (true, format!(r"{NT}\Windows"), "Run", ""), (false, format!(r"{NT}\Windows"), "Load", ""), (false, format!(r"{NT}\Windows"), "Run", ""),
            (false, "Environment".into(), "UserInitMprLogonScript", ""), (false, r"Control Panel\Desktop".into(), "SCRNSAVE.EXE", "*"),
        ] {
            let Some(t) = self.abrir(m, &p).and_then(|k| k.texto(nome)) else { continue };
            let mut i = Item::novo(nome, if m { Origem::Entrada } else { Origem::Conta }, local(m, &p), &t, if nome == "SCRNSAVE.EXE" { t!("When the PC is idle") } else { t!("At sign-in") }); i.privilegiado = nome == "Userinit" && m;
            let limpo = t.trim().trim_end_matches(',').to_ascii_lowercase(); let esperado = [padrao.to_string(), format!(r"{}\system32\{padrao}", self.windows.to_ascii_lowercase())];
            i.comum = !padrao.is_empty() && esperado.contains(&limpo);
            if !i.comum && padrao != "*" { i.atencao.push(t!("Different from the Windows default").into()); }
            if i.comum && padrao == "userinit.exe" { i.caminhos = vec![self.achar(padrao)]; } else if nome == "Userinit" { i.caminhos = t.split(',').filter(|x| !x.trim().is_empty()).flat_map(|x| self.por_comando(x)).collect(); }
            self.juntar(i);
        }
        let p = format!(r"{CONTROLE}\Session Manager");
        for (nome, padrao) in [("BootExecute", "autocheck autochk *"), ("SetupExecute", ""), ("Execute", ""), ("S0InitialCommand", "")] {
            let Some(l) = self.abrir(true, &p).and_then(|k| k.valor(nome)).and_then(|v| v.lista().or_else(|| v.texto().map(|t| vec![t]))) else { continue };
            for t in l.into_iter().filter(|t| !t.trim().is_empty()) {
                let mut i = Item::novo(nome, Origem::Entrada, local(true, &p), &t, t!("At startup")); i.privilegiado = true; i.comum = t.trim().eq_ignore_ascii_case(padrao);
                if i.comum { i.caminhos = vec![self.achar("autochk.exe")]; } else { i.atencao.push(t!("Different from the Windows default").into()); } self.juntar(i);
            }
        }
    }

    fn desvios(&mut self) {
        for (base, bits) in [(NT, ""), (NT32, " (32 bits)")] {
            let p = format!(r"{base}\Image File Execution Options");
            for s in self.subchaves(true, &p) {
                let p = format!(r"{p}\{s}"); let mut chaves = vec![p.clone()]; chaves.extend(self.subchaves(true, &p).into_iter().map(|f| format!(r"{p}\{f}"))); // filtros por caminho
                for p in chaves {
                    let Some(k) = self.abrir(true, &p) else { continue };
                    for v in ["Debugger", "VerifierDlls"] {
                        let Some(t) = k.texto(v) else { continue };
                        // O mesmo desvio costuma existir nas duas versões; mostrar uma vez basta.
                        if !bits.is_empty() && self.itens.iter().any(|i| i.origem == Origem::Desvio && i.nome.eq_ignore_ascii_case(&s) && i.comando == t) { continue; }
                        let mut i = Item::novo(format!("{s}{bits}"), Origem::Desvio, local(true, &p), &t, t!("When the program is opened"));
                        i.atencao.push(if v == "Debugger" { tf!("Opening {s} opens another program instead", s) } else { tf!("{s} loads an extra library", s) }); self.juntar(i);
                    }
                }
            }
            let p = format!(r"{base}\SilentProcessExit");
            for s in self.subchaves(true, &p) { let p = format!(r"{p}\{s}"); if let Some(t) = self.abrir(true, &p).and_then(|k| k.texto("MonitorProcess")) { let mut i = Item::novo(&s, Origem::Desvio, local(true, &p), t, t!("When the program closes")); i.atencao.push(tf!("Closing {s} opens another program", s)); self.juntar(i); } }
        }
    }

    fn bibliotecas(&mut self) {
        for base in [NT, NT32] {
            let p = format!(r"{base}\Windows"); let Some(k) = self.abrir(true, &p) else { continue };
            if let Some(t) = k.texto("AppInit_DLLs") {
                let ligado = k.numero("LoadAppInit_DLLs") == Some(1);
                for d in t.split([' ', ',']).filter(|d| !d.is_empty()) { let mut i = Item::novo("AppInit_DLLs", Origem::Biblioteca, local(true, &p), d, t!("In almost every program")); i.ativo = ligado; i.privilegiado = true; i.caminhos = vec![self.achar(d)]; i.atencao.push(t!("Library loaded into other programs").into()); self.itens.push(i); }
            }
        }
        let p = format!(r"{CONTROLE}\Session Manager\AppCertDlls");
        for v in self.valores(true, &p) { if let Some(t) = v.texto().filter(|t| !t.is_empty()) { let mut i = Item::novo(&v.nome, Origem::Biblioteca, local(true, &p), &t, t!("When programs open")); i.privilegiado = true; i.caminhos = vec![self.achar(&t)]; i.atencao.push(t!("Library loaded into other programs").into()); self.itens.push(i); } }
        let p = format!(r"{CONTROLE}\Lsa");
        for (sub, nome) in [("", "Authentication Packages"), ("", "Security Packages"), ("", "Notification Packages"), (r"\OSConfig", "Security Packages")] {
            let p = format!("{p}{sub}"); let Some(l) = self.abrir(true, &p).and_then(|k| k.valor(nome)).and_then(|v| v.lista()) else { continue };
            for t in l { let t = t.trim_matches('"'); if t.is_empty() { continue; } let mut i = Item::novo(t, Origem::Biblioteca, local(true, &p), t, t!("At startup")); i.privilegiado = true; let d = if extensao(t).is_empty() { format!("{t}.dll") } else { t.into() }; i.caminhos = vec![self.achar(&d)]; self.itens.push(i); }
        }
    }

    fn com_da_conta(&mut self) {
        for (base, maq) in [(r"Software\Classes\CLSID", r"SOFTWARE\Classes\CLSID"), (r"Software\Classes\WOW6432Node\CLSID", r"SOFTWARE\Classes\WOW6432Node\CLSID")] {
            for id in self.subchaves(false, base) {
                let encobre = self.f.maquina.abrir(&format!(r"{maq}\{id}")).is_ok();
                for s in ["InprocServer32", "LocalServer32", "TreatAs", "ScriptletURL"] {
                    let p = format!(r"{base}\{id}\{s}"); let Some(t) = self.abrir(false, &p).and_then(|k| k.texto("")) else { continue };
                    let nome = self.abrir(false, &format!(r"{base}\{id}")).and_then(|k| k.texto("")).unwrap_or_else(|| id.clone());
                    let mut i = Item::novo(nome, Origem::Com, local(false, &p), &t, t!("When a program asks for it")); i.comum = !encobre;
                    if encobre { i.atencao.push(t!("Overrides a Windows component for your account only").into()); }
                    if s == "TreatAs" || s == "ScriptletURL" { self.itens.push(i); } else { self.juntar(i); }
                }
            }
        }
        for t in ["ms-settings", "mscfile", "exefile", "Folder", "Directory", "Drive", "txtfile", "batfile", "cmdfile", "comfile", "lnkfile", "regfile", "Microsoft.PowerShellScript.1"] {
            let p = format!(r"Software\Classes\{t}\shell\open\command"); let Some(c) = self.abrir(false, &p).and_then(|k| k.texto("")) else { continue };
            let mut i = Item::novo(tf!("Open {t}", t), Origem::Conta, local(false, &p), &c, t!("When this type is opened")); i.atencao.push(tf!("Your account changes which program opens {t}", t)); self.juntar(i);
        }
    }

    fn shell(&mut self) {
        let mut vistos = BTreeSet::new(); let c = r"SOFTWARE\Classes";
        let mut locais: Vec<(bool, String)> = [r"*\shellex", r"AllFilesystemObjects\shellex", r"Directory\shellex", r"Directory\Background\shellex", r"Folder\shellex", r"Drive\shellex"].iter()
            .flat_map(|t| ["ContextMenuHandlers", "PropertySheetHandlers", "CopyHookHandlers", "DragDropHandlers"].map(|h| format!(r"{c}\{t}\{h}"))).flat_map(|p| [(true, p.clone()), (false, p)]).collect();
        locais.push((true, format!(r"{CV}\Explorer\ShellIconOverlayIdentifiers"))); locais.push((false, format!(r"{CV}\Explorer\ShellIconOverlayIdentifiers")));
        for (m, p) in locais {
            for s in self.subchaves(m, &p) {
                let id = if s.starts_with('{') { s.clone() } else { self.abrir(m, &format!(r"{p}\{s}")).and_then(|k| k.texto("")).unwrap_or_default() };
                if !id.starts_with('{') || !vistos.insert(id.to_ascii_uppercase()) { continue; }
                let Some(d) = self.clsid(&id) else { continue }; let mut i = Item::novo(s.trim(), Origem::Shell, local(m, &p), &d, t!("In File Explorer")); i.caminhos = vec![self.achar(&d)]; self.itens.push(i);
            }
        }
    }

    fn conta(&mut self) {
        for base in [r"SOFTWARE\Microsoft\Active Setup\Installed Components", r"SOFTWARE\WOW6432Node\Microsoft\Active Setup\Installed Components"] {
            for s in self.subchaves(true, base) { let p = format!(r"{base}\{s}"); let Some(k) = self.abrir(true, &p) else { continue }; let Some(t) = k.texto("StubPath").filter(|t| t.contains('.')) else { continue }; let mut i = Item::novo(k.texto("").unwrap_or(s), Origem::Entrada, local(true, &p), t, t!("At the account's first sign-in")); i.ativo = true; self.juntar(i); }
        }
        let Some(u) = std::env::var_os("USERPROFILE").map(|u| u.to_string_lossy().into_owned()) else { return };
        let docs = sistema::pasta(&windows::Win32::UI::Shell::FOLDERID_Documents).unwrap_or_else(|| format!(r"{u}\Documents"));
        for (p, q) in [(format!(r"{docs}\PowerShell"), t!("When PowerShell 7 opens")), (format!(r"{docs}\WindowsPowerShell"), t!("When Windows PowerShell opens")), (format!(r"{}\System32\WindowsPowerShell\v1.0", self.windows), t!("When Windows PowerShell opens"))] {
            for n in ["profile.ps1", "Microsoft.PowerShell_profile.ps1"] { let c = format!(r"{p}\{n}"); if existe(&c) { let mut i = Item::novo(t!("PowerShell profile"), Origem::Conta, &p, &c, q); i.caminhos = vec![c]; self.itens.push(i); } }
        }
        let man = format!(r"{u}\NTUSER.MAN"); if existe(&man) { let mut i = Item::novo("NTUSER.MAN", Origem::Conta, &u, &man, t!("At sign-in")); i.caminhos = vec![man]; i.atencao.push(t!("Replaces your account's entire registry at sign-in").into()); self.itens.push(i); }
    }

    fn wmi(&mut self) {
        let mut erros = vec![];
        for c in sistema::wmi(&mut erros) {
            let mut i = Item::novo(&c.nome, Origem::Wmi, format!(r"{}\{}", c.espaco, c.classe), &c.comando, t!("On an event")); i.privilegiado = true;
            i.comum = c.classe == "NTEventLogEventConsumer"; // só escreve no log
            if !i.comum { i.atencao.push(t!("Runs something hidden on a system event").into()); } if c.comando.is_empty() { self.itens.push(i); } else { self.juntar(i); }
        }
        self.lacunas.extend(erros);
    }
}

fn local(maquina: bool, p: &str) -> String { format!(r"{}\{p}", if maquina { "HKLM" } else { "HKCU" }) }
fn normalizar_inicio(c: &str, w: &str) -> String { if c.trim_start().starts_with('"') { c.into() } else { normalizar(c, w) } }
/// O mesmo interruptor do Gerenciador de Tarefas: primeiro byte ímpar significa desativado.
fn desligado(estados: &[Valor], nome: &str) -> bool { estados.iter().find(|v| v.nome.eq_ignore_ascii_case(nome)).and_then(|v| v.dados.first()).is_some_and(|b| b & 1 == 1) }

/// Confere cada arquivo uma vez, em várias threads.
fn examinar_todos(itens: &mut [Item]) {
    let unicos: Vec<String> = itens.iter().flat_map(|i| &i.caminhos).map(|c| c.to_lowercase()).collect::<BTreeSet<_>>().into_iter().collect();
    let (n, saida) = (AtomicUsize::new(0), Mutex::new(HashMap::new())); let threads = std::thread::available_parallelism().map_or(4, |n| n.get().div_ceil(2).min(8));
    std::thread::scope(|s| for _ in 0..threads { s.spawn(|| while let Some(c) = unicos.get(n.fetch_add(1, Relaxed)) { let a = arquivo::examinar(c); saida.lock().unwrap().insert(c.clone(), a); }); });
    let m = saida.into_inner().unwrap();
    for i in itens { i.arquivos = i.caminhos.iter().filter_map(|c| m.get(&c.to_lowercase()).map(|a| Arquivo { caminho: c.clone(), ..a.clone() })).collect(); }
}

fn classificar(i: &mut Item) {
    let ms = |a: &Arquivo| matches!(a.assinatura, Assinatura::Valida { microsoft: true, .. });
    let so_microsoft = !i.arquivos.is_empty() && i.arquivos.iter().all(ms) && !i.arquivos.last().is_some_and(|a| intermediario(&a.caminho));
    if so_microsoft && match i.origem { Origem::Servico | Origem::Driver | Origem::Shell | Origem::Biblioteca | Origem::Entrada => i.atencao.is_empty(), Origem::Tarefa => i.local.starts_with(r"\Microsoft\"), _ => false } { i.comum = true; }
    if !i.ativo { return; }
    for a in &i.arquivos {
        let n = nome_do_arquivo(&a.caminho);
        if i.privilegiado && a.trocavel == Some(true) { i.atencao.insert(0, tf!("Runs as administrator, but any program in your account can change {n}", n)); }
        match a.situacao { Situacao::NaoExiste if !i.comum && i.origem != Origem::Driver && a.caminho.contains('\\') => i.atencao.push(tf!("{n} no longer exists", n)), Situacao::Rede => i.atencao.push(tf!("{n} is on another computer on the network", n)), _ => {} }
        if matches!(a.assinatura, Assinatura::Invalida(_)) { i.atencao.push(tf!("The signature of {n} isn't valid", n)); }
    }
    // Um item com aviso nunca fica escondido na lista curta.
    if !i.atencao.is_empty() { i.comum = false; }
}

pub fn ler(f: &Fontes) -> Inventario {
    let _com = Com::iniciar(); let windows = sistema::pasta(&FOLDERID_Windows).unwrap_or_else(|| r"C:\Windows".into()); let elevado = arquivo::elevado();
    let mut c = Coleta { f, windows, itens: vec![], lacunas: BTreeSet::new() };
    c.run(); c.servicos(); c.entradas(); c.desvios(); c.bibliotecas(); c.com_da_conta(); c.shell();
    if f.sistema { c.pastas(); c.tarefas(); c.wmi(); c.conta(); if !elevado { c.lacunas.insert(t!("Tasks only an administrator can see").into()); } }
    let mut itens = c.itens; examinar_todos(&mut itens); itens.iter_mut().for_each(classificar);
    itens.sort_by_key(|i| (i.atencao.is_empty(), !i.ativo, i.origem, i.nome.to_lowercase()));
    Inventario { itens, lacunas: c.lacunas.into_iter().collect(), elevado }
}
