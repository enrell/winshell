//! O que pedimos ao próprio Windows: abrir, "abrir com", propriedades, o menu completo do botão direito, ejetar.
//! `unsafe` aqui: objetos do shell e um menu nativo. O menu em uso fica guardado só enquanto está aberto.
use super::{enderecos::*, fundo::*, itens::*, operacoes::*, transferencia};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Com::*,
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
/// Abre com o programa padrão, fora da linha da janela: alguns programas demoram a responder.
pub fn abrir(itens: Vec<Alvo>, dono: isize, canal: Canal) {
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
fn com_programas<T>(p: &Path, mut f: impl FnMut(&IAssocHandler, Programa) -> Option<T>) -> Option<T> {
    let e = p.extension()?;
    unsafe {
        let l = SHAssocEnumHandlers(&HSTRING::from(format!(".{}", e.to_string_lossy())), ASSOC_FILTER_RECOMMENDED).ok()?;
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
/// Windows Terminal, se houver, ou o PowerShell, já na pasta. O caminho vai como pasta de trabalho, nunca como texto de comando.
pub fn terminal(pasta: &Path) -> Result<()> {
    let em = HSTRING::from(pasta);
    unsafe {
        let r = executar(HWND::default(), PCWSTR::null(), &HSTRING::from("wt.exe"), w!("-d ."), PCWSTR(em.as_ptr()), None, 0);
        r.or_else(|_| executar(HWND::default(), PCWSTR::null(), &HSTRING::from("powershell.exe"), w!("-NoExit"), PCWSTR(em.as_ptr()), None, 0))
    }
}
/// Abre no Explorer do Windows, que sabe pedir a permissão que falta.
pub fn no_explorer(alvo: &str) -> Result<()> {
    let mut b = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetWindowsDirectoryW(Some(&mut b)) } as usize;
    let mut c = std::process::Command::new(format!(r"{}\explorer.exe", String::from_utf16_lossy(&b[..n.min(260)])));
    c.arg(alvo).spawn().map(|_| ()).map_err(Error::from)
}
/// Pede ao Windows para soltar o disco e confere se ele saiu mesmo.
pub fn ejetar(raiz: String, nome: String, canal: Canal) {
    trabalhar("ejetar", move || {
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
/// Cria um atalho para cada item dentro da pasta. Devolve o que nasceu.
pub fn atalhos(itens: &[Alvo], pasta: &Path) -> Result<Vec<PathBuf>> {
    let mut v = vec![];
    for i in itens {
        let n = &i.nome[..if i.pasta { i.nome.len() } else { tamanho_base(&i.nome) }];
        let p = pasta.join(nome_livre(pasta, &format!("{n}.lnk"), false));
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(i.caminho.as_path()))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(p.as_path()), true)?;
        }
        v.push(p);
    }
    Ok(v)
}

/// Mensagem com que o Windows conta que um disco entrou ou saiu, ou que a Lixeira mudou.
pub const MUDOU: u32 = WM_APP + 0x20;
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
    fn atalho_aponta_para_o_alvo() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let d = std::env::temp_dir().join(format!("winshell-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let v = atalhos(&[Alvo::de(Path::new(r"C:\Windows\win.ini"))], &d).unwrap();
        assert_eq!(v, [d.join("win.lnk")]);
        assert!(mesmo(&super::super::listar::alvo_do_atalho(&v[0]).unwrap(), Path::new(r"C:\Windows\win.ini")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
