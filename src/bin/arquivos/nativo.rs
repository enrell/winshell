//! O que pedimos ao próprio Windows: abrir, "abrir com", propriedades, o menu completo do botão direito, ejetar.
//! `unsafe` aqui: objetos do shell e um menu nativo. O menu em uso fica guardado só enquanto está aberto.
use super::{enderecos::*, fundo::*, itens::*, operacoes::*, transferencia, vigia};
use std::{
    cell::RefCell,
    ffi::OsStr,
    path::{Path, PathBuf},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Shutdown::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::ui::Punho;

thread_local! {
    static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
}
/// Os submenus do Windows ("Enviar para", "Abrir com") se montam ao receber estas mensagens.
pub fn mensagem(m: u32, w: usize, l: isize) -> Option<isize> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let c = MENU.with(|c| c.try_borrow().ok().and_then(|c| c.clone()))?;
    unsafe {
        if let Ok(c3) = c.cast::<IContextMenu3>() {
            let mut r = LRESULT(0);
            c3.HandleMenuMsg2(m, WPARAM(w), LPARAM(l), Some(&mut r)).ok()?;
            return Some(if m == WM_INITMENUPOPUP { 0 } else { r.0 });
        }
        c.HandleMenuMsg(m, WPARAM(w), LPARAM(l)).ok()?;
    }
    Some(0)
}
/// O que foi escolhido no menu do Windows e que preferimos fazer nós mesmos, com desfazer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escolha {
    Nada,
    Outra,
    Renomear,
    Excluir,
    Copiar,
    Recortar,
    Colar,
}

/// Abre o menu completo do Windows para os itens, ou para o fundo da pasta se não houver nenhum. Só volta quando fechar.
pub fn menu_do_windows(p: Punho, itens: &[Alvo], pasta: Option<&Path>) -> Result<Escolha> {
    unsafe {
        let m: IContextMenu = if itens.is_empty() {
            let i = objeto(pasta.unwrap_or(Path::new("")), None)?;
            let f: IShellFolder = i.BindToHandler(None, &BHID_SFObject)?;
            f.CreateViewObject(p.h)?
        } else {
            let v: Vec<Pidl> = itens.iter().filter_map(|i| objeto(&i.caminho, i.pidl.as_deref()).and_then(|o| Pidl::de_item(&o)).ok()).collect();
            let c: Vec<_> = v.iter().map(|p| p.0 as *const _).collect();
            let a: IShellItemArray = SHCreateShellItemArrayFromIDLists(&c)?;
            a.BindToHandler(None, &BHID_SFUIObject)?
        };
        let h = CreatePopupMenu()?;
        let r = (|| {
            let extra = if winshell_shift() { CMF_EXTENDEDVERBS } else { 0 };
            m.QueryContextMenu(h, 0, 1, 0x7fff, CMF_NORMAL | CMF_CANRENAME | extra).ok()?;
            MENU.with(|c| *c.borrow_mut() = m.cast().ok());
            let mut q = POINT::default();
            let _ = GetCursorPos(&mut q);
            let id = TrackPopupMenuEx(h, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, q.x, q.y, p.h, None).0;
            MENU.with(|c| *c.borrow_mut() = None);
            if id <= 0 {
                return Ok(Escolha::Nada);
            }
            let mut b = [0u8; 256];
            let _ = m.GetCommandString(id as usize - 1, GCS_VERBW, None, PSTR(b.as_mut_ptr()), 127);
            let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            match String::from_utf16_lossy(&u).to_lowercase().as_str() {
                "rename" => return Ok(Escolha::Renomear),
                "delete" => return Ok(Escolha::Excluir),
                "copy" => return Ok(Escolha::Copiar),
                "cut" => return Ok(Escolha::Recortar),
                "paste" => return Ok(Escolha::Colar),
                _ => {}
            }
            let i = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                hwnd: p.h,
                // O número do comando viaja no lugar do texto, como o Windows pede.
                lpVerb: PCSTR((id as usize - 1) as *const u8),
                lpVerbW: PCWSTR((id as usize - 1) as *const u16),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: q,
                ..Default::default()
            };
            m.InvokeCommand(&i as *const _ as *const CMINVOKECOMMANDINFO)?;
            Ok(Escolha::Outra)
        })();
        let _ = DestroyMenu(h);
        r
    }
}
fn winshell_shift() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0 }
}

unsafe fn executar(dono: HWND, verbo: PCWSTR, arquivo: &HSTRING, parametros: PCWSTR, em: PCWSTR, pidl: Option<&Pidl>, marcas: u32) -> Result<()> {
    let mut e = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: marcas | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | if pidl.is_some() { SEE_MASK_INVOKEIDLIST } else { 0 },
        hwnd: dono,
        lpVerb: verbo,
        lpFile: if pidl.is_some() { PCWSTR::null() } else { PCWSTR(arquivo.as_ptr()) },
        lpParameters: parametros,
        lpDirectory: em,
        lpIDList: pidl.map_or(std::ptr::null_mut(), |p| p.0 as _),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    ShellExecuteExW(&mut e)
}
/// Nos testes e nas fotos nada sai daqui para outro programa. As provas anotam o que sairia.
pub fn de_mentira(_o_que: impl FnOnce() -> String) -> bool {
    #[cfg(test)]
    super::provas::anotar(_o_que());
    transferencia::em_teste()
}
fn nomes(v: &[Alvo]) -> String {
    v.iter().map(|i| i.nome.as_str()).collect::<Vec<_>>().join(", ")
}
/// Abre com o programa padrão, fora da linha da janela: alguns programas demoram a responder.
pub fn abrir(itens: Vec<Alvo>, dono: isize, canal: Canal) {
    if de_mentira(|| format!("abrir {}", nomes(&itens))) {
        return;
    }
    trabalhar("abrir", move || {
        for i in itens {
            if winshell::padroes::abrir(&i.caminho) {
                continue;
            }
            let pidl = objeto(&i.caminho, i.pidl.as_deref()).and_then(|o| Pidl::de_item(&o)).ok();
            let em = i.caminho.parent().map(HSTRING::from).unwrap_or_default();
            let arq = HSTRING::from(i.caminho.as_path());
            let r = unsafe { executar(HWND(dono as _), PCWSTR::null(), &arq, PCWSTR::null(), PCWSTR(em.as_ptr()), pidl.as_ref(), 0) };
            if let Err(e) = r {
                let c = e.code();
                if c == ERROR_CANCELLED.to_hresult() {
                    continue;
                }
                if c == ERROR_NO_ASSOCIATION.to_hresult() {
                    // Nenhum programa abre este tipo: deixa você escolher.
                    let _ = escolher_programa(HWND(dono as _), &i.caminho);
                    continue;
                }
                canal.mandar(Novidade::Aviso(tf!("{} didn't open: {}"; i.nome, texto_do_erro(&e).to_lowercase())));
            }
        }
    });
}
pub fn escolher_programa(dono: HWND, p: &Path) -> Result<()> {
    let a = HSTRING::from(p);
    let i = OPENASINFO { pcszFile: PCWSTR(a.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC };
    unsafe { SHOpenWithDialog((!dono.is_invalid()).then_some(dono), &i) }
}
/// Um programa que sabe abrir o arquivo.
#[derive(Clone, Debug, PartialEq)]
pub struct Programa {
    pub nome: String,
    chave: String,
}
/// O que decide os programas de um arquivo: o que vem depois do último ponto, mesmo que o nome comece por ele, como em `.gitignore`.
pub fn terminacao(p: &Path) -> String {
    let n = p.file_name().unwrap_or_default().to_string_lossy();
    n.rsplit_once('.').map(|e| e.1.to_lowercase()).unwrap_or_default()
}
fn com_programas<T>(p: &Path, mut f: impl FnMut(&IAssocHandler, Programa) -> Option<T>) -> Option<T> {
    let e = Some(terminacao(p)).filter(|e| !e.is_empty())?;
    unsafe {
        let l = SHAssocEnumHandlers(&HSTRING::from(format!(".{e}")), ASSOC_FILTER_RECOMMENDED).ok()?;
        loop {
            let mut h = [None];
            let mut n = 0;
            if l.Next(&mut h, Some(&mut n)).is_err() || n == 0 {
                return None;
            }
            let h = h[0].take()?;
            let g = Programa { nome: h.GetUIName().map(tomar).unwrap_or_default(), chave: h.GetName().map(tomar).unwrap_or_default() };
            if g.nome.is_empty() {
                continue;
            }
            if let Some(r) = f(&h, g) {
                return Some(r);
            }
        }
    }
}
pub fn programas(p: PathBuf, canal: Canal) {
    trabalhar("programas", move || {
        let mut v: Vec<Programa> = vec![];
        if cfg!(test) {
            // Os de verdade são os que a pessoa instalou.
            canal.mandar(Novidade::Programas(p, vec![Programa { nome: "Leitor".into(), chave: "leitor".into() }]));
            return;
        }
        com_programas(&p, |_, g| {
            if v.len() < 10 && !v.iter().any(|x| x.nome == g.nome) {
                v.push(g);
            }
            None::<()>
        });
        canal.mandar(Novidade::Programas(p, v));
    });
}
pub fn abrir_com(itens: Vec<Alvo>, qual: Programa, canal: Canal) {
    if de_mentira(|| format!("abrir {} com {}", nomes(&itens), qual.nome)) {
        return;
    }
    trabalhar("abrir com", move || {
        let Some(i) = itens.first() else { return };
        let r = com_programas(&i.caminho, |h, g| (g.chave == qual.chave).then(|| transferencia::dados(&itens).and_then(|d| unsafe { h.Invoke(&d) })));
        if let Some(Err(e)) = r {
            canal.mandar(Novidade::Aviso(tf!("{} didn't open: {}"; qual.nome, texto_do_erro(&e).to_lowercase())));
        }
    });
}
/// A janela de propriedades do Windows. Vale para um ou vários itens.
pub fn propriedades(p: Punho, itens: &[Alvo]) -> Result<()> {
    unsafe {
        if let [i] = itens {
            let o = objeto(&i.caminho, i.pidl.as_deref())?;
            return executar(p.h, w!("properties"), &HSTRING::new(), PCWSTR::null(), PCWSTR::null(), Some(&Pidl::de_item(&o)?), 0);
        }
        SHMultiFileProperties(&transferencia::dados(itens)?, 0)
    }
}
/// O Windows Terminal, onde a Loja o põe ou no PATH, e por último o PowerShell. Sempre com o caminho inteiro: só com o nome, o Windows procura
/// primeiro na pasta aberta, e um `wt.exe` baixado ali rodaria.
fn terminais(path: &OsStr) -> Vec<(PathBuf, PCWSTR)> {
    let da_loja = pasta_conhecida(&FOLDERID_LocalAppData).map(|p| p.join(r"Microsoft\WindowsApps"));
    let onde = da_loja.into_iter().chain(std::env::split_paths(path)).filter(|p| p.is_absolute());
    // O da Loja é um atalho especial, que só se lê sem seguir.
    let wt = onde.map(|p| p.join("wt.exe")).filter(|p| p.symlink_metadata().is_ok()).map(|p| (p, w!("-d .")));
    let ps = pasta_conhecida(&FOLDERID_System).map(|p| (p.join(r"WindowsPowerShell\v1.0\powershell.exe"), w!("-NoExit")));
    wt.chain(ps).collect()
}
/// Abre um terminal já na pasta. O caminho vai como pasta de trabalho, nunca como texto de comando.
pub fn terminal(pasta: &Path) -> Result<()> {
    let em = HSTRING::from(pasta);
    let mut r = Err(ERROR_FILE_NOT_FOUND.to_hresult().into());
    for (quem, como) in terminais(&std::env::var_os("PATH").unwrap_or_default()) {
        r = unsafe { executar(HWND::default(), PCWSTR::null(), &HSTRING::from(quem.as_path()), como, PCWSTR(em.as_ptr()), None, 0) };
        if r.is_ok() {
            break;
        }
    }
    r
}
/// Abre no Explorer do Windows, que sabe pedir a permissão que falta.
pub fn no_explorer(alvo: &str) -> Result<()> {
    if de_mentira(|| format!("abrir no Explorer {alvo}")) {
        return Ok(());
    }
    let mut b = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetWindowsDirectoryW(Some(&mut b)) } as usize;
    let mut c = std::process::Command::new(format!(r"{}\explorer.exe", String::from_utf16_lossy(&b[..n.min(260)])));
    c.arg(alvo).spawn().map(|_| ()).map_err(Error::from)
}
/// Pede ao Windows para soltar o disco e confere se ele saiu mesmo.
pub fn ejetar(raiz: String, nome: String, canal: Canal) {
    if de_mentira(|| format!("ejetar {raiz}")) {
        return;
    }
    trabalhar("ejetar", move || {
        // Uma aba aberta no disco seguraria ele.
        let _licenca = vigia::dar_licenca(vec![PathBuf::from(&raiz)]);
        let r = unsafe {
            (|| {
                let i = item_shell(&raiz, None)?;
                let m: IContextMenu = i.BindToHandler(None, &BHID_SFUIObject)?;
                let h = CreatePopupMenu()?;
                let _ = m.QueryContextMenu(h, 0, 1, 0x7fff, CMF_NORMAL);
                let c = CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    fMask: SEE_MASK_FLAG_NO_UI,
                    lpVerb: s!("eject"),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                let r = m.InvokeCommand(&c);
                let _ = DestroyMenu(h);
                r
            })()
        };
        let mut fora = false;
        for _ in 0..30 {
            // O verbo do Windows trabalha com mensagens nesta linha.
            let mut m = MSG::default();
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            if !Path::new(&raiz).exists() {
                fora = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        canal.mandar(Novidade::Aviso(if fora {
            tf!("You can remove {nome}", nome)
        } else {
            r.err().map_or(tf!("{nome} is still in use. Close whatever is using its files and try again.", nome), |e| {
                tf!("Couldn't eject {nome}: {}", nome; texto_do_erro(&e).to_lowercase())
            })
        }));
    });
}
/// Cria um atalho para o item dentro da pasta. Devolve o que nasceu.
pub fn atalho(i: &Alvo, pasta: &Path) -> Result<PathBuf> {
    let n = &i.nome[..if i.pasta { i.nome.len() } else { tamanho_base(&i.nome) }];
    let p = pasta.join(nome_livre(pasta, &format!("{n}.lnk"), false));
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(i.caminho.as_path()))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(p.as_path()), true)?;
    }
    Ok(p)
}

/// Mensagem com que o Windows conta que um disco entrou ou saiu, ou que a Lixeira mudou.
pub const MUDOU: u32 = WM_APP + 0x20;
/// O relógio que espera o fim das operações para a janela sair. Os quadros não servem: minimizada, ela não tem nenhum.
pub const SAIR: usize = 0x5a1;
pub fn relogio_de_saida(p: Punho, sim: bool) {
    if p.existe() {
        unsafe {
            if sim {
                SetTimer(Some(p.h), SAIR, 100, None);
            } else {
                let _ = KillTimer(Some(p.h), SAIR);
            }
        }
    }
}
/// O motivo que o Windows mostra a quem manda desligar com algo no meio. `None` tira.
pub fn segurar_desligamento(p: Punho, motivo: Option<&str>) {
    unsafe {
        let _ = match motivo {
            Some(m) => ShutdownBlockReasonCreate(p.h, &HSTRING::from(m)),
            None => ShutdownBlockReasonDestroy(p.h),
        };
    }
}
/// Minimizada, a janela faria a pergunta a ninguém.
pub fn levantar(p: Punho) {
    unsafe {
        if IsIconic(p.h).as_bool() {
            let _ = ShowWindow(p.h, SW_RESTORE);
        }
    }
}
pub fn ouvir(p: Punho) -> u32 {
    if !p.existe() {
        return 0;
    }
    unsafe {
        let Ok(lixo) = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None) else { return 0 };
        let lixo = Pidl(lixo);
        let discos = SHCNE_DRIVEADD | SHCNE_DRIVEREMOVED | SHCNE_MEDIAINSERTED | SHCNE_MEDIAREMOVED;
        let arquivos = SHCNE_CREATE | SHCNE_DELETE | SHCNE_MKDIR | SHCNE_RMDIR | SHCNE_UPDATEDIR | SHCNE_UPDATEITEM;
        let e = [SHChangeNotifyEntry { pidl: std::ptr::null_mut(), fRecursive: false.into() }, SHChangeNotifyEntry { pidl: lixo.0, fRecursive: false.into() }];
        // A primeira entrada (a área de trabalho) recebe os discos; a segunda, o que entra e sai da Lixeira.
        SHChangeNotifyRegister(p.h, SHCNRF_ShellLevel, (discos | arquivos).0 as i32, MUDOU, e.len() as i32, e.as_ptr())
    }
}
pub fn parar_de_ouvir(n: u32) {
    if n != 0 {
        unsafe {
            let _ = SHChangeNotifyDeregister(n);
        }
    }
}
/// Quantos itens há na Lixeira e quanto ocupam.
pub fn lixeira() -> Option<(u64, u64)> {
    if amostra().is_some() {
        return None;
    }
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut i).ok()? };
    Some((i.i64NumItems.max(0) as u64, i.i64Size.max(0) as u64))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn terminacoes() {
        for (n, t) in [("a.TXT", "txt"), (".gitignore", "gitignore"), (".env.local", "local"), ("sem", ""), ("a.b.c", "c"), ("ponto.", ""), ("É.ÇÃ", "çã")] {
            assert_eq!(terminacao(&Path::new(r"C:\v1.2").join(n)), t, "{n}");
        }
        assert_eq!(terminacao(Path::new(r"C:\")), "");
    }
    #[test]
    fn atalho_aponta_para_o_alvo() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let d = std::env::temp_dir().join(format!("winshell-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = atalho(&Alvo::de(Path::new(r"C:\Windows\win.ini")), &d).unwrap();
        assert_eq!(p, d.join("win.lnk"));
        assert!(mesmo(&super::super::listar::alvo_do_atalho(&p).unwrap(), Path::new(r"C:\Windows\win.ini")));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Só com o nome, o Windows procura primeiro na pasta aberta: um `wt.exe` baixado ali rodaria no lugar do terminal.
    #[test]
    fn o_terminal_nunca_vem_da_pasta_aberta() {
        let m = provas::Mesa::nova("terminal", &[("baixados/wt.exe", ""), ("baixados/powershell.exe", ""), ("do PATH/wt.exe", ""), ("sem nada/", "")]);
        let (daqui, path) = (m.caminho("baixados"), m.caminho("do PATH"));
        let busca = [PathBuf::new(), ".".into(), "baixados".into(), m.caminho("sem nada"), path.clone()];
        let v = terminais(&std::env::join_paths(busca).unwrap());
        assert!(v.iter().all(|(p, _)| p.is_absolute() && !dentro(&daqui, p) && p.symlink_metadata().is_ok()), "{v:?}");
        // Um terminal posto no PATH pela pessoa continua valendo, e o PowerShell do Windows é o último recurso.
        assert!(v.iter().any(|(p, _)| *p == path.join("wt.exe")), "{v:?}");
        let (ultimo, _) = v.last().unwrap();
        assert!(ultimo.to_string_lossy().to_lowercase().ends_with(r"\system32\windowspowershell\v1.0\powershell.exe") && ultimo.is_file(), "{v:?}");
    }
}
