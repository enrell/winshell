//! Aplicativos instalados (a mesma lista do menu Iniciar), busca, ícones, fixados e abertura.
use super::Entrada;
use std::collections::HashMap;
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
/// Sem acento e sem maiúsculas. Entre nomes que combinam igual, vence o que você mais abre.
pub fn buscar<'a>(l: &'a [Entrada], q: &str, usos: &HashMap<String, u32>) -> Vec<(u32, &'a Entrada)> {
    let q = simples(q.trim());
    let uso = |e: &Entrada| usos.get(&e.abrir).copied().unwrap_or(0);
    let mut v: Vec<(u32, u32, &Entrada)> =
        l.iter().map(|e| (if q.is_empty() { 1 } else { pontos(&e.nome, &q) }, uso(e), e)).filter(|x| x.0 > 0).collect();
    v.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
    v.into_iter().map(|x| (x.0, x.2)).collect()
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
    if let Some(p) = nosso(NOSSOS[0].0) {
        if let Some(d) = std::path::Path::new(caminho).parent() {
            return abrir(&p, Some(&format!("\"{}\"", d.display())), false);
        }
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
pub fn usos_para_texto(m: &HashMap<String, u32>) -> String {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    v.iter().take(100).map(|(k, n)| format!("{n}\t{k}")).collect::<Vec<_>>().join("\n")
}
pub fn usos_de_texto(s: &str) -> HashMap<String, u32> {
    s.lines()
        .filter_map(|l| {
            let (n, k) = l.split_once('\t')?;
            Some((k.into(), n.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    fn e(n: &str) -> Entrada {
        entrada(n.into(), n, "")
    }
    #[test]
    fn busca_como_se_digita() {
        let l = [e("Bloco de Notas"), e("Configurações"), e("Visual Studio Code"), e("Notion")];
        let b = |q: &str| buscar(&l, q, &HashMap::new()).iter().map(|e| e.1.nome.clone()).collect::<Vec<_>>();
        assert_eq!(b("configuracoes"), ["Configurações"]);
        assert_eq!(b("not"), ["Notion", "Bloco de Notas"]);
        assert_eq!(b("vsc"), ["Visual Studio Code"]);
        assert_eq!(b("code visual"), ["Visual Studio Code"]);
        assert!(b("xyz").is_empty());
        assert_eq!(b("").len(), 4);
        let usos = HashMap::from([(l[2].abrir.clone(), 3)]);
        assert_eq!(buscar(&l, "", &usos)[0].1.nome, "Visual Studio Code");
    }
    #[test]
    fn guarda_e_le() {
        let l = vec![entrada("A\tB".into(), "X!App", ""), entrada("F".into(), "id", r"C:\F\F.exe")];
        let v = de_texto(&para_texto(&l));
        assert_eq!(v[0].nome, "A B");
        assert_eq!(v[1], l[1]);
        assert_eq!(v[1].chave, r"c:\f\f.exe");
        assert!(de_texto("lixo\n\n\t\t").is_empty());
        let u = HashMap::from([("a".to_string(), 2)]);
        assert_eq!(usos_de_texto(&usos_para_texto(&u)), u);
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
        let usos = HashMap::new();
        cronometrar("Launcher: filter 600 apps, five letters typed", || {
            ["p", "pr", "pro", "proj", "proje"].iter().map(|q| buscar(&l, q, &usos).len()).sum::<usize>()
        });
        cronometrar("Launcher: read the installed apps", instalados);
        let t = para_texto(&l);
        cronometrar("Launcher: show the apps saved from last time", || de_texto(&t).len());
    }
}
