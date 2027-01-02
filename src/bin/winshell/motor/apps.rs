//! Aplicativos instalados (a mesma lista do menu Iniciar), busca, ícones, fixados e abertura.
use super::Entrada;
use windows::{
    core::*,
    Win32::{
        Storage::EnhancedStorage::*,
        System::Com::*,
        UI::Shell::*,
    },
};
pub use winshell::programas::{abrir, descricao, simples};
use winshell::ui::Pixels;

fn texto(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
/// Precisa de COM iniciado na thread que chama.
pub fn instalados() -> Vec<Entrada> {
    unsafe {
        let Ok(p) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return vec![] };
        let Ok(e) = p.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return vec![] };
        let mut v = vec![];
        loop {
            let mut i = [None];
            let mut n = 0;
            if e.Next(&mut i, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = i[0].take().and_then(|i: IShellItem| i.cast::<IShellItem2>().ok()) else { continue };
            let Ok(nome) = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(texto) else { continue };
            let Ok(id) = i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(texto) else { continue };
            let alvo = i.GetString(&PKEY_Link_TargetParsingPath).map(texto).unwrap_or_default();
            v.push(entrada(nome, &id, &alvo));
        }
        v.sort_by_key(|e| simples(&e.nome));
        v.dedup();
        v
    }
}
fn entrada(nome: String, id: &str, alvo: &str) -> Entrada {
    Entrada { chave: if alvo.to_lowercase().ends_with(".exe") { alvo } else { id }.to_lowercase(), nome, abrir: format!(r"shell:AppsFolder\{id}") }
}

// Busca ------------------------------------------------------------------------------------------------------------------
pub use winshell::procura::pontos;
/// Quanto o nome combina com `q`, já simplificado. Também vale escrever junto o que tem espaço: "lanmouse".
pub fn combina(nome: &str, q: &str) -> u32 {
    let n = pontos(nome, q);
    if n > 0 || q.chars().count() < 4 || q.contains(' ') {
        return n;
    }
    let junto: String = nome.chars().filter(|c| c.is_alphanumeric()).collect();
    if winshell::procura::comeca(&junto, q) { 55 } else { 0 }
}
/// Veio junto com um programa mas não é ele: desinstalador, manual, página da internet. Ninguém abre o lançador atrás disso.
pub fn acessorio(e: &Entrada) -> bool {
    let c = &e.chave;
    let arquivo = c.rsplit('\\').next().unwrap_or(c);
    let nome = simples(&e.nome);
    arquivo.starts_with("unins")
        || ["uninstall", "desinstalar", "documentation for ", "sample "].iter().any(|x| nome.starts_with(x))
        || ["http://", "https://"].iter().any(|x| c.starts_with(x))
        || [".chm", ".url", ".pdf", ".html", ".htm", ".txt", ".ini", ".rtf"].iter().any(|x| c.ends_with(x))
}

// Ícones, nomes e alvos ----------------------------------------------------------------------------------------------------
/// O ícone do alvo; sem um no arquivo, o que a janela dele mostra. Demora: chame fora da linha da tela.
pub fn imagem(alvo: &str, lado: i32) -> Option<Pixels> {
    winshell::programas::imagem(alvo, lado).or_else(|| super::janelas::icone(alvo))
}
/// Onde está o ícone de uma chave de janela.
pub fn alvo_da_chave(c: &str) -> String {
    if c.contains(r":\") {
        c.into()
    } else {
        format!(r"shell:AppsFolder\{c}")
    }
}
/// Para onde um atalho aponta, sem procurar na rede nem perguntar nada.
pub fn alvo_do_atalho(lnk: &std::path::Path) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let n = b.iter().position(|c| *c == 0)?;
        (n > 0).then(|| String::from_utf16_lossy(&b[..n]))
    }
}
pub fn pasta(id: &GUID) -> Option<std::path::PathBuf> {
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().map(|p| texto(p).into()) }
}

// Os nossos programas ------------------------------------------------------------------------------------------------------
/// Executável, nome e o desenho que os representa.
pub const NOSSOS: [(&str, &str); 8] = [
    ("winshell-arquivos.exe", marca!("Files")),
    ("winshell-ajustes.exe", marca!("Settings")),
    ("winshell-imagens.exe", marca!("Images")),
    ("winshell-notas.exe", marca!("Notes")),
    ("winshell-tarefas.exe", marca!("Tasks")),
    ("winshell-inicio.exe", marca!("Startup")),
    ("winshell-captura.exe", marca!("Screen capture")),
    ("winshell-player.exe", marca!("Player")),
];
/// O caminho de um programa nosso, se ele estiver na mesma pasta deste.
pub fn nosso(exe: &str) -> Option<String> {
    let p = std::env::current_exe().ok()?.with_file_name(exe);
    p.exists().then(|| p.to_string_lossy().into_owned())
}
pub fn nossos() -> Vec<Entrada> {
    NOSSOS.iter().filter_map(|(e, n)| nosso(e).map(|p| Entrada { chave: p.to_lowercase(), nome: t!(*n).to_string(), abrir: p })).collect()
}
/// O nosso explorador de arquivos; sem ele, o do Windows.
pub fn arquivos() -> Entrada {
    let c = nosso(NOSSOS[0].0).unwrap_or_else(|| r"C:\Windows\explorer.exe".into());
    Entrada { chave: c.to_lowercase(), nome: t!("Files").into(), abrir: c }
}
/// O que está preso na barra do Windows, na ordem em que foi preso. Só é lido enquanto você ainda não escolheu os seus.
pub fn presos_no_windows(catalogo: &[Entrada]) -> Vec<Entrada> {
    let Some(p) = pasta(&FOLDERID_UserPinned) else { return vec![] };
    let Ok(d) = std::fs::read_dir(p.join("TaskBar")) else { return vec![] };
    let mut v: Vec<_> = d.flatten().filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect();
    v.sort_by_key(|f| f.metadata().and_then(|m| m.created()).ok());
    v.into_iter()
        .take(30)
        .filter_map(|f| {
            let c = f.path();
            let alvo = alvo_do_atalho(&c)?.to_lowercase();
            if alvo.ends_with("\\explorer.exe") || !alvo.ends_with(".exe") {
                return None;
            }
            catalogo.iter().find(|e| e.chave == alvo).cloned().or_else(|| {
                Some(Entrada { chave: alvo, nome: c.file_stem()?.to_string_lossy().into_owned(), abrir: c.to_string_lossy().into_owned() })
            })
        })
        .collect()
}

// Abrir ----------------------------------------------------------------------------------------------------------------------
/// Abre a pasta com o item já escolhido.
pub fn mostrar_na_pasta(caminho: &str) {
    if let (Some(p), Some(c)) = (nosso(NOSSOS[0].0), escolhendo(caminho)) {
        return abrir(&p, Some(&c), false);
    }
    let c = HSTRING::from(caminho);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut p = std::ptr::null_mut();
        if SHParseDisplayName(&c, None, &mut p, 0, None).is_ok() && !p.is_null() {
            let _ = SHOpenFolderAndSelectItems(p, None, 0);
            CoTaskMemFree(Some(p as _));
        }
        CoUninitialize();
    });
}
/// Como se pede ao Explorer, e ao nosso. `None`: não está em pasta nenhuma, como a raiz de uma unidade.
fn escolhendo(caminho: &str) -> Option<String> {
    let c = caminho.trim_end_matches('\\');
    std::path::Path::new(c).parent().map(|_| format!("/select,\"{c}\""))
}
/// Página do winshell-ajustes; sem ele, a do Windows que faz o mesmo.
pub fn ajustes(pagina: &str) {
    match nosso(NOSSOS[1].0) {
        Some(p) => abrir(&p, Some(pagina), false),
        None => abrir(
            match pagina {
                "som" => "ms-settings:sound",
                "tela" => "ms-settings:display",
                "rede" => "ms-settings:network",
                "inicializacao" => "ms-settings:startupapps",
                "sistema" => "ms-settings:about",
                "aplicativos" => "ms-settings:defaultapps",
                "windows" => "ms-settings:",
                _ => "ms-settings:personalization",
            },
            None,
            false,
        ),
    }
}
pub fn gerenciador() {
    abrir(&nosso(NOSSOS[4].0).unwrap_or_else(|| "taskmgr.exe".into()), None, false)
}

// Guardar ----------------------------------------------------------------------------------------------------------------------
pub fn para_texto(l: &[Entrada]) -> String {
    l.iter().map(|e| [&e.chave, &e.nome, &e.abrir].map(|s| s.replace(['\t', '\n'], " ")).join("\t")).collect::<Vec<_>>().join("\n")
}
pub fn de_texto(s: &str) -> Vec<Entrada> {
    s.lines()
        .filter_map(|l| {
            let mut c = l.split('\t');
            Some(Entrada {
                chave: c.next().filter(|c| !c.is_empty())?.into(),
                nome: c.next()?.into(),
                abrir: c.next().filter(|c| !c.is_empty())?.into(),
            })
        })
        .collect()
}
/// A lista de aplicativos da última vez, em `%LOCALAPPDATA%\winshell`. Só nomes e endereços de programas, e só neste PC.
fn lista_guardada() -> Option<std::path::PathBuf> {
    let n = if cfg!(debug_assertions) { "aplicativos-teste.txt" } else { "aplicativos.txt" };
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("winshell").join(n))
}
pub fn guardados() -> Vec<Entrada> {
    lista_guardada().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| de_texto(&t)).unwrap_or_default()
}
pub fn guardar(l: &[Entrada]) {
    let Some(p) = lista_guardada() else { return };
    let _ = p.parent().map(std::fs::create_dir_all);
    // Grava ao lado e troca: uma queda no meio não deixa metade da lista.
    let novo = p.with_extension("novo");
    if std::fs::write(&novo, para_texto(l)).and_then(|_| std::fs::rename(&novo, &p)).is_err() {
        let _ = std::fs::remove_file(&novo);
    }
}
#[cfg(test)]
mod testes {
    use super::*;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    #[test]
    fn busca_como_se_digita() {
        assert_eq!((combina("Lan Mouse", "mouse"), combina("Lan Mouse", "lanmouse"), combina("Lan Mouse", "lanm")), (60, 55, 55));
        assert_eq!((combina("Lan Mouse", "anmo"), combina("Lan Mouse", "xyz")), (0, 0));
    }
    #[test]
    fn separa_o_que_nao_e_programa() {
        for (n, id, alvo) in [("Uninstall CPU-Z", "x", r"C:\c\unins000.exe"), ("7-Zip Help", r"{6d}\7-zip\7-zip.chm", ""), ("Node.js website", "https://nodejs.org/", "")] {
            assert!(acessorio(&entrada(n.into(), id, alvo)), "{n}");
        }
        for (n, id, alvo) in [("Steam", "x", r"C:\s\steam.exe"), ("Jogo", "steam://rungameid/1", ""), ("Services", r"{1a}\services.msc", ""), ("Universe", "u!App", "")] {
            assert!(!acessorio(&entrada(n.into(), id, alvo)), "{n}");
        }
    }
    /// O caminho chega inteiro ao outro programa, com espaços e acentos, e sem a barra do fim, que comeria as aspas.
    #[test]
    fn abre_a_pasta_com_o_item_escolhido() {
        for (c, chega) in [
            (r"c:\programas\meu éclair\a b.exe", Some(r"/select,c:\programas\meu éclair\a b.exe")),
            (r"C:\a.exe", Some(r"/select,C:\a.exe")),
            (r"C:\pasta\", Some(r"/select,C:\pasta")),
            (r"\\servidor\parte\x.exe", Some(r"/select,\\servidor\parte\x.exe")),
            (r"C:\", None),
            ("", None),
        ] {
            let l = escolhendo(c).map(|a| unsafe {
                let mut n = 0;
                let v = CommandLineToArgvW(&HSTRING::from(format!("x.exe {a}")), &mut n);
                let l: Vec<String> = std::slice::from_raw_parts(v, n as usize).iter().map(|p| p.to_string().unwrap()).collect();
                let _ = LocalFree(Some(HLOCAL(v as _)));
                l
            });
            assert_eq!(l, chega.map(|c| vec!["x.exe".to_string(), c.to_string()]), "{c}");
        }
    }
    #[test]
    fn o_icone_de_cada_chave() {
        assert_eq!(alvo_da_chave(r"c:\a b\x.exe"), r"c:\a b\x.exe");
        assert_eq!(alvo_da_chave("loja.app_abc!app"), r"shell:AppsFolder\loja.app_abc!app");
    }
    #[test]
    fn guarda_e_le() {
        let l = vec![entrada("A\tB".into(), "X!App", ""), entrada("F".into(), "id", r"C:\F\F.exe")];
        let v = de_texto(&para_texto(&l));
        assert_eq!(v[0].nome, "A B");
        assert_eq!(v[1], l[1]);
        assert_eq!(v[1].chave, r"c:\f\f.exe");
        assert!(de_texto("lixo\n\n\t\t").is_empty());
    }
    #[test]
    fn lista_deste_pc() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let l = instalados();
        assert!(l.len() > 20);
        assert!(l.iter().any(|e| e.chave.contains('!')) && l.iter().any(|e| e.chave.ends_with(".exe")));
        let i = imagem(&l[0].abrir, 24).unwrap();
        assert_eq!((i.l, i.a), (24, 24));
        assert!(descricao(r"C:\Windows\explorer.exe").is_some());
        assert!(descricao(r"C:\nao\existe.exe").is_none());
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use winshell::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_programas() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let l: Vec<Entrada> = nomes(600).into_iter().map(|n| entrada(n.replace('.', " "), &n, "")).collect();
        cronometrar("Launcher: filter 600 apps, five letters typed", || {
            ["p", "pr", "pro", "proj", "proje"].iter().map(|q| l.iter().filter(|e| combina(&e.nome, q) > 0).count()).sum::<usize>()
        });
        cronometrar("Launcher: read the installed apps", instalados);
        let t = para_texto(&l);
        cronometrar("Launcher: show the apps saved from last time", || de_texto(&t).len());
    }
}
