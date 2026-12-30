//! O que a instalação faz, passo a passo. Cada valor do Windows que trocamos é guardado antes em `HKLM\SOFTWARE\winshell-antes`, e
//! remover devolve cada um. Se outro programa mudou um deles depois, ele fica como está.
use crate::{
    arquivos,
    maquina::{self, tarefas},
    registro::Raiz,
};
use std::path::{Path, PathBuf};
use windows::{core::Result, Win32::System::Registry::HKEY_LOCAL_MACHINE};
use winshell::pacote::Item;

const ANTES: &str = r"SOFTWARE\winshell-antes";
const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPS: &str = r"SOFTWARE\RegisteredApplications";
const TEXTO: &str = r"SOFTWARE\Classes\winshell.Texto";
const IMAGEM: &str = r"SOFTWARE\Classes\winshell.Imagem";
const VIDEO: &str = r"SOFTWARE\Classes\winshell.Video";
const AUDIO: &str = r"SOFTWARE\Classes\winshell.Audio";
const NOSSA: &str = r"SOFTWARE\winshell";
const REMOVER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\winshell";
const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
const PASTAS: [&str; 2] = [r"SOFTWARE\Classes\Directory\shell", r"SOFTWARE\Classes\Drive\shell"];
const FOTOS: [&str; 11] = [".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".tif", ".tiff", ".ico", ".heic", ".avif"];
const VIDEOS: [&str; 17] =
    [".mp4", ".mkv", ".webm", ".mov", ".avi", ".m4v", ".wmv", ".mpg", ".mpeg", ".ts", ".m2ts", ".mts", ".3gp", ".3g2", ".asf", ".flv", ".ogv"];
const SONS: [&str; 12] = [".mp3", ".flac", ".m4a", ".wav", ".ogg", ".opus", ".aac", ".wma", ".mka", ".aiff", ".aif", ".ac3"];
/// Os tipos em que aparecemos no "Abrir com", e a classe de cada um.
fn abrir_com() -> impl Iterator<Item = (&'static str, &'static str)> {
    [(&FOTOS[..], "winshell.Imagem"), (&VIDEOS[..], "winshell.Video"), (&SONS[..], "winshell.Audio")].into_iter().flat_map(|(v, c)| v.iter().map(move |t| (*t, c)))
}
/// Tipos de texto que costumam não ter programa. Os que já têm dono ficam com ele.
const TEXTOS: [&str; 8] = [".log", ".ini", ".cfg", ".md", ".json", ".yml", ".yaml", ".toml"];
pub const INSTALADOR: &str = "winshell-setup.exe";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Escolhas {
    /// A barra abre quando você entra no Windows.
    pub iniciar: bool,
    /// Pastas e discos abrem no nosso explorador.
    pub pastas: bool,
    /// No lugar do Gerenciador de Tarefas e do Bloco de Notas.
    pub nativos: bool,
}
impl Default for Escolhas {
    fn default() -> Self {
        Escolhas { iniciar: true, pastas: true, nativos: false }
    }
}

/// Recebe o que está acontecendo: quanto já foi, de 0 a 1, e o nome do passo.
pub type Conta<'a> = &'a dyn Fn(f32, &str);

pub struct Obra {
    pub r: Raiz,
    pub casa: PathBuf,
    pub menu: PathBuf,
    /// Falso nos testes: tarefas, atalhos e programas abertos ficam de fora.
    pub real: bool,
}
impl Obra {
    pub fn deste_pc() -> Obra {
        let e = |t: &str| PathBuf::from(winshell::arquivo::expandir(t));
        Obra { r: Raiz(HKEY_LOCAL_MACHINE), casa: e(r"%ProgramW6432%\winshell"), menu: e(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs\winshell"), real: true }
    }
    fn exe(&self, nome: &str) -> PathBuf {
        self.casa.join(format!("{nome}.exe"))
    }
    fn trocas(&self) -> [(&'static str, String); 2] {
        [("taskmgr.exe", format!("\"{}\"", self.exe("winshell-tarefas").display())), ("notepad.exe", format!("\"{}\" --no-lugar-de", self.exe("winshell-notas").display()))]
    }

    // O que já existe ------------------------------------------------------------------------------------------------------
    pub fn instalado(&self) -> bool {
        self.exe("winshell").is_file()
    }
    pub fn versao(&self) -> Option<String> {
        self.r.texto(REMOVER, "DisplayVersion")
    }
    pub fn escolhas(&self) -> Escolhas {
        let nosso = |(n, d): (&str, String)| self.r.texto(&format!(r"{IFEO}\{n}"), "Debugger").is_some_and(|x| x == d);
        Escolhas { iniciar: self.r.texto(RUN, "winshell").is_some(), pastas: PASTAS.iter().all(|p| self.r.texto(p, "").is_some_and(|v| v == "winshell")), nativos: self.trocas().into_iter().any(nosso) }
    }

    // Valores emprestados --------------------------------------------------------------------------------------------------
    fn emprestar(&self, chave: &str, nome: &str, valor: &str) -> Result<()> {
        let k = format!(r"HKLM:\{chave}|{nome}");
        if self.r.texto(ANTES, &k).is_none() {
            let a = self.r.texto(chave, nome).filter(|a| a != valor);
            self.r.por(ANTES, &k, &a.map_or("-".into(), |a| format!("={a}")))?;
        }
        self.r.por(chave, nome, valor)
    }
    fn devolver(&self, chave: &str, nome: &str, valor: &str) -> Result<()> {
        let k = format!(r"HKLM:\{chave}|{nome}");
        if self.r.texto(chave, nome).is_some_and(|v| v == valor) {
            match self.r.texto(ANTES, &k) {
                Some(a) if a.starts_with('=') => self.r.por(chave, nome, &a[1..])?,
                _ => self.r.apagar(chave, nome)?,
            }
        }
        self.r.apagar(ANTES, &k)
    }

    // As partes ------------------------------------------------------------------------------------------------------------
    /// "Abrir com" e a lista de aplicativos padrão. Quem escolhe o padrão continua sendo você.
    fn tipos(&self) -> Result<()> {
        let r = &self.r;
        let (img, not, toca) = (self.exe("winshell-imagens"), self.exe("winshell-notas"), self.exe("winshell-player"));
        let nosso = |p: &Path| format!("\"{}\",0", p.display());
        for (raiz, nome, icone, exe) in [
            (IMAGEM, t!("Image"), nosso(&img), &img),
            (TEXTO, t!("Text document"), winshell::arquivo::expandir(r"%SystemRoot%\System32\imageres.dll,-102"), &not),
            (VIDEO, t!("Video"), nosso(&toca), &toca),
            (AUDIO, t!("Audio"), nosso(&toca), &toca),
        ] {
            r.por(raiz, "", nome)?;
            r.por(&format!(r"{raiz}\DefaultIcon"), "", &icone)?;
            r.por(&format!(r"{raiz}\shell\open\command"), "", &format!("\"{}\" \"%1\"", exe.display()))?;
        }
        for raiz in [VIDEO, AUDIO] {
            // Abrir muitas músicas de uma vez: sem isto o Windows para em quinze.
            r.por(&format!(r"{raiz}\shell\open"), "MultiSelectModel", "Player")?;
        }
        r.por(&format!(r"{TEXTO}\shell\print\command"), "", &format!("\"{}\" /p \"%1\"", not.display()))?;
        for (capaz, nome, sobre, tipos, classe) in [
            (format!(r"{IMAGEM}\Capabilities"), t!("Images (winshell)"), t!("The winshell image viewer"), &FOTOS[..], "winshell.Imagem"),
            (format!(r"{NOSSA}\Capabilities"), t!("Notes (winshell)"), t!("The winshell text editor"), &[".txt", ".log", ".ini", ".md"][..], "winshell.Texto"),
            (format!(r"{VIDEO}\Capabilities"), t!("Player (winshell)"), t!("The winshell video and music player"), &VIDEOS[..], "winshell.Video"),
            (format!(r"{VIDEO}\Capabilities"), t!("Player (winshell)"), t!("The winshell video and music player"), &SONS[..], "winshell.Audio"),
        ] {
            r.por(&capaz, "ApplicationName", nome)?;
            r.por(&capaz, "ApplicationDescription", sobre)?;
            for t in tipos {
                r.por(&format!(r"{capaz}\FileAssociations"), t, classe)?;
            }
        }
        r.por(APPS, "winshell-imagens", &format!(r"{IMAGEM}\Capabilities"))?;
        r.por(APPS, "winshell-player", &format!(r"{VIDEO}\Capabilities"))?;
        r.por(APPS, "winshell", &format!(r"{NOSSA}\Capabilities"))?;
        for (f, classe) in abrir_com() {
            r.por(&format!(r"SOFTWARE\Classes\{f}\OpenWithProgids"), classe, "")?;
        }
        for t in TEXTOS {
            let k = format!(r"SOFTWARE\Classes\{t}");
            if r.texto(&k, "").is_none_or(|d| d.is_empty() || d == "winshell.Texto") {
                self.emprestar(&k, "", "winshell.Texto")?;
            }
        }
        Ok(())
    }
    fn sem_tipos(&self) -> Result<()> {
        let r = &self.r;
        for t in TEXTOS {
            let k = format!(r"SOFTWARE\Classes\{t}");
            self.devolver(&k, "", "winshell.Texto")?;
            r.apagar_se_vazia(&k)?;
        }
        for (f, classe) in abrir_com() {
            let k = format!(r"SOFTWARE\Classes\{f}\OpenWithProgids");
            r.apagar(&k, classe)?;
            r.apagar_se_vazia(&k)?;
            // Tipos que este Windows não conhecia existiam só por nossa causa.
            r.apagar_se_vazia(&format!(r"SOFTWARE\Classes\{f}"))?;
        }
        r.apagar(APPS, "winshell-imagens")?;
        r.apagar(APPS, "winshell-player")?;
        r.apagar(APPS, "winshell")?;
        [IMAGEM, TEXTO, VIDEO, AUDIO, NOSSA].iter().try_for_each(|k| r.apagar_chave(k))
    }
    fn iniciar(&self, sim: bool) -> Result<()> {
        if sim {
            self.r.por(RUN, "winshell", &format!("\"{}\"", self.exe("winshell").display()))
        } else {
            self.r.apagar(ANTES, &format!(r"HKLM:\{RUN}|winshell"))?;
            self.r.apagar(RUN, "winshell")
        }
    }
    fn pastas(&self, sim: bool) -> Result<()> {
        for p in PASTAS {
            let nossa = format!(r"{p}\winshell");
            if sim {
                self.r.por(&nossa, "", t!("Open in winshell"))?;
                self.r.por(&format!(r"{nossa}\command"), "", &format!("\"{}\" \"%1\"", self.exe("winshell-arquivos").display()))?;
                self.emprestar(p, "", "winshell")?;
            } else {
                self.devolver(p, "", "winshell")?;
                self.r.apagar_chave(&nossa)?;
            }
        }
        Ok(())
    }
    /// Devolve o que não pôde ser trocado porque outro programa já está no lugar.
    fn nativos(&self, sim: bool) -> Result<Vec<&'static str>> {
        let (r, mut ocupados) = (&self.r, vec![]);
        for (n, valor) in self.trocas() {
            let k = format!(r"{IFEO}\{n}");
            let dono = r.texto(&k, "Debugger");
            if sim {
                if dono.is_some_and(|d| d != valor) {
                    ocupados.push(n);
                    continue;
                }
                if !r.existe(&k) {
                    r.por_numero(&k, "winshellCriou", 1)?;
                }
                // O bloco de notas vem com um filtro que manda para o da Loja. Ele é guardado para a volta.
                if let Some(f) = r.numero(&k, "UseFilter").filter(|f| *f != 0 && r.numero(&k, "winshellUseFilter").is_none()) {
                    r.por_numero(&k, "winshellUseFilter", f)?;
                    r.por_numero(&k, "UseFilter", 0)?;
                }
                r.por(&k, "Debugger", &valor)?;
            } else if dono.is_some_and(|d| d == valor) {
                r.apagar(&k, "Debugger")?;
                if let Some(f) = r.numero(&k, "winshellUseFilter") {
                    r.por_numero(&k, "UseFilter", f)?;
                    r.apagar(&k, "winshellUseFilter")?;
                }
                if r.numero(&k, "winshellCriou").is_some() {
                    r.apagar(&k, "winshellCriou")?;
                    r.apagar_se_vazia(&k)?;
                }
            }
        }
        Ok(ocupados)
    }
    /// A linha do winshell em Aplicativos instalados, com o botão de remover.
    fn na_lista_do_windows(&self, tamanho: usize) -> Result<()> {
        let eu = self.casa.join(INSTALADOR);
        for (n, v) in [
            ("DisplayName", "winshell".to_string()),
            ("DisplayVersion", env!("CARGO_PKG_VERSION").into()),
            ("Publisher", "winshell".into()),
            ("DisplayIcon", format!("{},0", eu.display())),
            ("InstallLocation", self.casa.display().to_string()),
            ("ModifyPath", format!("\"{}\"", eu.display())),
            ("UninstallString", format!("\"{}\" --uninstall", eu.display())),
            ("QuietUninstallString", format!("\"{}\" --uninstall --quiet", eu.display())),
        ] {
            self.r.por(REMOVER, n, &v)?;
        }
        self.r.por_numero(REMOVER, "NoRepair", 1)?;
        self.r.por_numero(REMOVER, "EstimatedSize", (tamanho / 1024) as u32)
    }
    fn atalhos(&self) -> Result<()> {
        let lista = [("winshell-arquivos", t!("Files")), ("winshell-ajustes", t!("Settings")), ("winshell-imagens", t!("Images")), ("winshell-notas", t!("Notes")), ("winshell-player", t!("Player")), ("winshell-captura", t!("Screen capture")), ("winshell-tarefas", t!("Tasks")), ("winshell-inicio", t!("Startup"))];
        let _ = std::fs::create_dir_all(&self.menu);
        let mut fica = vec![];
        for (exe, nome) in lista {
            let l = self.menu.join(format!("{nome}.lnk"));
            maquina::por_atalho(&l, &self.exe(exe))?;
            fica.push(l);
        }
        maquina::tirar_atalhos(&self.menu, &self.casa, &fica);
        Ok(())
    }

    // Tudo -----------------------------------------------------------------------------------------------------------------
    /// Sem itens, só aplica as escolhas. Devolve avisos que não impedem o uso.
    pub fn instalar(&self, itens: &[Item], e: Escolhas, conta: Conta) -> std::result::Result<Vec<String>, String> {
        let falha = |oque: &'static str| move |e: windows::core::Error| format!("{oque}: {}", e.message());
        let mut avisos = vec![];
        let mudou = if itens.is_empty() {
            vec![]
        } else {
            conta(0.1, t!("Copying the programs"));
            arquivos::por(&self.casa, itens)?
        };
        if self.real && !itens.is_empty() {
            conta(0.45, t!("Creating shortcuts"));
            self.atalhos().map_err(falha(t!("Shortcuts")))?;
            conta(0.55, t!("Setting up the two helpers"));
            let quem = maquina::conta().ok_or(t!("Couldn't tell which account is using the PC"))?;
            for (n, d) in tarefas() {
                maquina::por_tarefa(n, d, &self.exe(n), &quem).map_err(falha(t!("Scheduled task")))?;
            }
        }
        conta(0.7, t!("Telling Windows about winshell"));
        let windows = falha(t!("Windows registry"));
        if !itens.is_empty() {
            self.tipos().map_err(&windows)?;
            self.na_lista_do_windows(itens.iter().map(|i| i.dados.len()).sum()).map_err(&windows)?;
        }
        self.iniciar(e.iniciar).map_err(&windows)?;
        self.pastas(e.pastas).map_err(&windows)?;
        for n in self.nativos(e.nativos).map_err(&windows)? {
            avisos.push(tf!("{n} already opens another program, so it was left alone.", n));
        }
        if self.real {
            conta(0.85, t!("Starting winshell"));
            let trocou = |n: &str| mudou.iter().any(|m| m == n);
            // Só é visto enquanto você fala: se não fechar, a versão nova entra no próximo início.
            if trocou("winshell-voz.exe") {
                maquina::fechar(&self.casa, "winshell-voz.exe");
            }
            if trocou("winshell-copias.exe") && !maquina::fechar(&self.casa, "winshell-copias.exe") || trocou("winshell.exe") && !maquina::fechar(&self.casa, "winshell.exe") {
                avisos.push(t!("The version that was open didn't close. Sign out and back in to finish.").into());
            }
            avisar_o_explorer();
            if !itens.is_empty() && !maquina::aberto(&self.casa, "winshell.exe") {
                maquina::abrir(&self.exe("winshell"));
            }
        }
        conta(1.0, t!("Done"));
        Ok(avisos)
    }
    /// Vai até o fim mesmo que um passo falhe, para não deixar o Windows pela metade. Devolve o que falhou.
    pub fn remover(&self, conta: Conta) -> std::result::Result<Vec<String>, String> {
        let mut falhas = vec![];
        let mut fez = |oque: &str, r: Result<()>| {
            if let Err(e) = r {
                falhas.push(format!("{oque}: {}", e.message()));
            }
        };
        if self.real {
            conta(0.1, t!("Bringing the Windows bar back"));
            maquina::fechar(&self.casa, "winshell-copias.exe");
            maquina::fechar(&self.casa, "winshell.exe");
            maquina::fechar(&self.casa, "winshell-voz.exe");
            // O modelo de voz não é seu, é só um download.
            let _ = winshell::voz::apagar();
        }
        conta(0.4, t!("Putting everything back as it was"));
        fez(t!("Task Manager and Notepad"), self.nativos(false).map(|_| ()));
        fez(t!("Folders"), self.pastas(false));
        fez(t!("Startup"), self.iniciar(false));
        fez(t!("File types"), self.sem_tipos());
        if self.real {
            for (n, _) in tarefas() {
                fez(n, maquina::tirar_tarefa(n));
            }
            maquina::tirar_atalhos(&self.menu, &self.casa, &[]);
            avisar_o_explorer();
        }
        conta(0.7, t!("Removing the programs"));
        if !falhas.is_empty() {
            // Os programas ficam: algo no Windows ainda aponta para eles.
            return Err(falhas.join("\n"));
        }
        arquivos::tirar(&self.casa, if self.real { arquivos::no_proximo_inicio } else { |_: &Path| {} })?;
        for k in [ANTES, REMOVER] {
            self.r.apagar_chave(k).map_err(|e| e.message().to_string())?;
        }
        conta(1.0, t!("Done"));
        Ok(vec![])
    }
}
/// O Explorer relê os tipos de arquivo sem reiniciar.
fn avisar_o_explorer() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

#[cfg(test)]
mod testes {
    use super::*;
    use windows::{core::HSTRING, Win32::System::Registry::*};
    /// Um registro particular: um arquivo temporário que o Windows não lê.
    fn obra(n: &str) -> Obra {
        let p = std::env::temp_dir().join(format!("winshell-passos-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        let mut h = HKEY::default();
        unsafe { RegLoadAppKeyW(&HSTRING::from(p.join("r.dat").as_path()), &mut h, KEY_ALL_ACCESS.0, REG_PROCESS_APPKEY, None) }.ok().unwrap();
        Obra { r: Raiz(h), casa: p.join("casa"), menu: p.join("menu"), real: false }
    }
    fn fim(o: Obra) {
        unsafe {
            let _ = RegCloseKey(o.r.0);
        }
        let _ = std::fs::remove_dir_all(o.casa.parent().unwrap());
    }
    fn itens() -> Vec<Item> {
        arquivos::NOMES.iter().take(12).map(|n| Item { nome: n.to_string(), dados: n.as_bytes().to_vec() }).collect()
    }
    fn nada(_: f32, _: &str) {}
    /// Tudo o que há no registro, para comparar o antes e o depois.
    fn retrato(h: HKEY, onde: &str) -> Vec<String> {
        let c = unsafe {
            let mut k = HKEY::default();
            RegOpenKeyExW(h, &HSTRING::from(onde), None, KEY_READ, &mut k).ok().unwrap();
            winshell::registro::Chave::de_handle(k)
        };
        let mut v: Vec<String> = c.valores().unwrap().into_iter().map(|x| format!("{onde}|{}={:?}", x.nome, x.dados)).collect();
        for s in c.subchaves().unwrap() {
            let f = if onde.is_empty() { s } else { format!(r"{onde}\{s}") };
            v.push(f.clone());
            v.extend(retrato(h, &f));
        }
        v.sort();
        v
    }
    fn windows_limpo(r: &Raiz) {
        r.por(PASTAS[0], "", "none").unwrap();
        r.por(PASTAS[1], "x", "y").unwrap();
        r.por(RUN, "outro", "x").unwrap();
        r.por(APPS, "outro", "x").unwrap();
        r.por(r"SOFTWARE\Classes\.json", "", "editor.json").unwrap();
        for e in FOTOS {
            r.por(&format!(r"SOFTWARE\Classes\{e}\OpenWithProgids"), "outro", "").unwrap();
        }
        for e in TEXTOS {
            r.por(&format!(r"SOFTWARE\Classes\{e}"), "PerceivedType", "text").unwrap();
        }
        r.por_numero(&format!(r"{IFEO}\notepad.exe"), "UseFilter", 1).unwrap();
        r.por(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\outro", "a", "b").unwrap();
    }
    #[test]
    fn remover_devolve_o_windows_igual() {
        let o = obra("volta");
        windows_limpo(&o.r);
        let antes = retrato(o.r.0, "");
        let e = Escolhas { iniciar: true, pastas: true, nativos: true };
        assert!(!o.instalado());
        assert_eq!(o.instalar(&itens(), e, &nada).unwrap(), Vec::<String>::new());
        assert!(o.instalado() && o.escolhas() == e && o.versao().as_deref() == Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(o.r.texto(PASTAS[0], "").as_deref(), Some("winshell"));
        assert_eq!(o.r.numero(&format!(r"{IFEO}\notepad.exe"), "UseFilter"), Some(0));
        // O tipo que já tinha dono fica com ele.
        assert_eq!(o.r.texto(r"SOFTWARE\Classes\.json", "").as_deref(), Some("editor.json"));
        assert_eq!(o.r.texto(r"SOFTWARE\Classes\.md", "").as_deref(), Some("winshell.Texto"));
        // Atualizar por cima não perde o que havia antes.
        o.instalar(&itens(), e, &nada).unwrap();
        o.remover(&nada).unwrap();
        assert_eq!(retrato(o.r.0, ""), antes);
        assert!(!o.casa.exists());
        fim(o);
    }
    #[test]
    fn cada_escolha_vai_e_volta() {
        let o = obra("escolhas");
        windows_limpo(&o.r);
        o.instalar(&itens(), Escolhas { iniciar: false, pastas: false, nativos: false }, &nada).unwrap();
        let so_programas = retrato(o.r.0, "");
        for i in 1..8 {
            let e = Escolhas { iniciar: i & 1 != 0, pastas: i & 2 != 0, nativos: i & 4 != 0 };
            o.instalar(&[], e, &nada).unwrap();
            assert_eq!(o.escolhas(), e);
        }
        o.instalar(&[], Escolhas { iniciar: false, pastas: false, nativos: false }, &nada).unwrap();
        assert_eq!(retrato(o.r.0, ""), so_programas);
        fim(o);
    }
    #[test]
    fn respeita_quem_mudou_depois() {
        let o = obra("outros");
        windows_limpo(&o.r);
        let tm = format!(r"{IFEO}\taskmgr.exe");
        o.r.por(&tm, "Debugger", "procexp.exe").unwrap();
        let av = o.instalar(&itens(), Escolhas { iniciar: true, pastas: true, nativos: true }, &nada).unwrap();
        assert!(av.len() == 1 && av[0].contains("taskmgr.exe"));
        o.r.por(PASTAS[0], "", "outroexplorador").unwrap();
        o.r.por(r"SOFTWARE\Classes\.md", "", "outroeditor").unwrap();
        o.remover(&nada).unwrap();
        assert_eq!(o.r.texto(&tm, "Debugger").as_deref(), Some("procexp.exe"));
        assert_eq!(o.r.texto(PASTAS[0], "").as_deref(), Some("outroexplorador"));
        assert_eq!(o.r.texto(r"SOFTWARE\Classes\.md", "").as_deref(), Some("outroeditor"));
        fim(o);
    }
    /// Quem instalou pelos scripts de antes: os mesmos valores guardados, no mesmo lugar.
    #[test]
    fn continua_de_onde_o_script_parou() {
        let o = obra("script");
        windows_limpo(&o.r);
        o.r.por(ANTES, &format!(r"HKLM:\{}|", PASTAS[0]), "=none").unwrap();
        o.r.por(PASTAS[0], "", "winshell").unwrap();
        o.instalar(&itens(), Escolhas::default(), &nada).unwrap();
        o.remover(&nada).unwrap();
        assert_eq!(o.r.texto(PASTAS[0], "").as_deref(), Some("none"));
        fim(o);
    }
}
