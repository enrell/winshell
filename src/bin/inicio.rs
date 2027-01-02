//! winshell-inicio: mostra o que inicia no PC. Só lê; não muda nada.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
use std::{cell::RefCell, collections::HashMap, sync::{Arc, atomic::{AtomicU32, Ordering::Relaxed}}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, Storage::FileSystem::*, UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};
use winshell::{arquivo::{self, *}, inventario::*, tela::*};

const PRONTO: u32 = WM_APP + 1; const SOMADO: u32 = WM_APP + 2;
const LISTA: usize = 100; const TUDO: usize = 101; const ADMIN: usize = 102; const DETALHE: usize = 103; const RESUMO: usize = 104;
const COLUNAS: [(&str, i32); 6] = [(marca!("Name"), 250), (marca!("Publisher"), 210), (marca!("Status"), 90), (marca!("Administrator"), 100), (marca!("When"), 170), (marca!("Source"), 190)];


struct App {
    h: HWND, lista: HWND, detalhe: HWND, resumo: HWND, tudo: HWND, admin: HWND, fonte: HFONT, pincel: HBRUSH, pincel_lista: HBRUSH, cores: Cores,
    inv: Inventario, visiveis: Vec<usize>, completo: bool, lendo: bool, icones: HashMap<String, i32>, texto: Vec<u16>,
    /// SHA-256 de cada arquivo já somado; `None` se não deu para ler. Um arquivo grande leva segundos: a soma corre à parte.
    somas: Somas, linha: Option<usize>, /// Qual seleção ainda espera pela soma: as de antes param no meio.
    vez: Arc<AtomicU32>,
}
type Somas = HashMap<String, Option<String>>;
thread_local!(static A: RefCell<Option<App>> = const { RefCell::new(None) });
/// O estado nunca fica emprestado durante uma chamada que devolve mensagens para esta janela.
fn com<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { A.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }


fn main() -> Result<()> { unsafe {

    let inst = iniciar()?; let classe = w!("WinshellInicio");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(janela), hInstance: inst, lpszClassName: classe, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: LoadIconW(None, IDI_APPLICATION)?, ..Default::default() });
    let e = GetDpiForSystem() as i32; let h = CreateWindowExW(WINDOW_EX_STYLE(0), classe, &HSTRING::from(t!("Startup")), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 1080 * e / 96, 680 * e / 96, None, None, Some(inst), None)?;
    let filho = |c: PCWSTR, t: PCWSTR, s: u32, id: usize| CreateWindowExW(WINDOW_EX_STYLE(0), c, t, WINDOW_STYLE(s) | WS_CHILD | WS_VISIBLE, 0, 0, 0, 0, Some(h), Some(HMENU(id as _)), Some(inst), None);
    let resumo = filho(w!("STATIC"), PCWSTR(HSTRING::from(t!("Reading...")).as_ptr()), 0x0C | 0x200 /* SS_LEFTNOWORDWRAP | SS_CENTERIMAGE */, RESUMO)?;
    let tudo = filho(w!("BUTTON"), PCWSTR(HSTRING::from(t!("Show &Windows items")).as_ptr()), WS_TABSTOP.0, TUDO)?;
    let admin = filho(w!("BUTTON"), PCWSTR(HSTRING::from(t!("Read as &administrator")).as_ptr()), WS_TABSTOP.0, ADMIN)?;
    let lista = filho(WC_LISTVIEWW, PCWSTR(HSTRING::from(t!("Startup items")).as_ptr()), WS_TABSTOP.0 | LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS, LISTA)?;
    let detalhe = filho(w!("EDIT"), w!(""), WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY) as u32, DETALHE)?;
    enviar(lista, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_INFOTIP | LVS_EX_LABELTIP) as isize);
    for (i, (n, _)) in COLUNAS.iter().enumerate() { let mut t: Vec<u16> = t!(*n).encode_utf16().chain([0]).collect(); let c = LVCOLUMNW { mask: LVCF_TEXT | LVCF_SUBITEM, pszText: PWSTR(t.as_mut_ptr()), iSubItem: i as i32, ..Default::default() }; enviar(lista, LVM_INSERTCOLUMNW, i, &c as *const _ as isize); }
    let mut fi = SHFILEINFOW::default(); let il = SHGetFileInfoW(w!("a.exe"), FILE_ATTRIBUTE_NORMAL, Some(&mut fi), size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES);
    enviar(lista, LVM_SETIMAGELIST, LVSIL_SMALL as usize, il as isize);
    if elevado() { let _ = ShowWindow(admin, SW_HIDE); } else { enviar(admin, BCM_SETSHIELD, 0, 1); }
    A.with(|a| *a.borrow_mut() = Some(App { h, lista, detalhe, resumo, tudo, admin, fonte: HFONT::default(), pincel: HBRUSH::default(), pincel_lista: HBRUSH::default(), cores: CLARO, inv: Inventario::default(), visiveis: vec![], completo: false, lendo: false, icones: HashMap::new(), texto: vec![], somas: Somas::new(), linha: None, vez: Default::default() }));
    pintar_tema(); fonte(); arrumar(); ler_de_novo(); let _ = ShowWindow(h, SW_SHOWDEFAULT); let _ = SetFocus(Some(lista));
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        if m.message == WM_KEYDOWN && m.wParam.0 == VK_F5.0 as usize { ler_de_novo(); continue; }
        if !IsDialogMessageW(h, &m).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
    Ok(())
} }

fn pintar_tema() { unsafe {
    let c = tema(); let Some((h, lista, resto, velhos)) = com(|a| {
        let v = [a.pincel, a.pincel_lista]; a.cores = c; a.pincel = CreateSolidBrush(c.fundo); a.pincel_lista = CreateSolidBrush(c.lista); (a.h, a.lista, [a.tudo, a.admin, a.detalhe], v)
    }) else { return };
    for v in velhos { if !v.is_invalid() { let _ = DeleteObject(v.into()); } }
    pintar_titulo(h, c); vestir_lista(lista, c); for x in resto { vestir(x, c); }
    let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
} }

fn fonte() { unsafe {
    let Some((h, filhos, velha)) = com(|a| (a.h, [a.resumo, a.tudo, a.admin, a.lista, a.detalhe], a.fonte)) else { return };
    let d = GetDpiForWindow(h); let mut n = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    if SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, n.cbSize, Some(&mut n as *mut _ as _), 0, d).is_err() { return; }
    let f = CreateFontIndirectW(&n.lfMessageFont); com(|a| a.fonte = f); for x in filhos { enviar(x, WM_SETFONT, f.0 as usize, 1); }
    if !velha.is_invalid() { let _ = DeleteObject(velha.into()); }
    for (i, (_, l)) in COLUNAS.iter().enumerate() { enviar(filhos[3], LVM_SETCOLUMNWIDTH, i, (*l * d as i32 / 96) as isize); }
} }

fn arrumar() { unsafe {
    let Some((h, resumo, tudo, admin, lista, detalhe)) = com(|a| (a.h, a.resumo, a.tudo, a.admin, a.lista, a.detalhe)) else { return };
    let mut r = RECT::default(); if GetClientRect(h, &mut r).is_err() { return; } let e = |x: i32| x * GetDpiForWindow(h) as i32 / 96;
    let (l, a) = (r.right, r.bottom); let m = e(12); let bot = e(32); let topo = bot + 2 * m; let base = e(150).min((a - topo) / 2).max(0);
    let mut x = l - m; let mover = |j: HWND, x: i32, y: i32, l: i32, a: i32| { let _ = SetWindowPos(j, None, x, y, l.max(0), a.max(0), SWP_NOZORDER | SWP_NOACTIVATE); };
    if IsWindowVisible(admin).as_bool() || !elevado() { x -= e(190); mover(admin, x, m, e(190), bot); x -= e(8); } x -= e(200); mover(tudo, x, m, e(200), bot);
    mover(resumo, m, m, x - 2 * m, bot); mover(lista, 0, topo, l, a - topo - base); mover(detalhe, m, a - base + m, l - 2 * m, base - 2 * m);
} }

fn ler_de_novo() {
    let Some((h, resumo)) = com(|a| { if a.lendo { return None; } a.lendo = true; Some((a.h.0 as isize, a.resumo)) }).flatten() else { return };
    escrever(resumo, t!("Reading..."));
    // O resultado volta como ponteiro; se a janela já fechou, ele é liberado aqui mesmo.
    std::thread::spawn(move || { let p = Box::into_raw(Box::new(ler(&Fontes::deste_pc()))); unsafe { if PostMessageW(Some(HWND(h as _)), PRONTO, WPARAM(0), LPARAM(p as isize)).is_err() { drop(Box::from_raw(p)); } } });
}

fn mostrar() {
    let Some((lista, tudo, resumo, n, t, completo)) = com(|a| {
        a.visiveis = (0..a.inv.itens.len()).filter(|i| a.completo || !a.inv.itens[*i].comum).collect();
        let v = a.visiveis.iter().map(|i| &a.inv.itens[*i]); let atencao = v.clone().filter(|i| !i.atencao.is_empty()).count(); let ativos = v.filter(|i| i.ativo).count();
        (a.lista, a.tudo, a.resumo, a.visiveis.len(), tf!("{ativos} start  ·  {} disabled  ·  {atencao} need attention", ativos, atencao; a.visiveis.len() - ativos), a.completo)
    }) else { return };
    escrever(resumo, &t); escrever(tudo, if completo { t!("Hide &Windows items") } else { t!("Show &Windows items") });
    let tudo_solto = LVITEMW { stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0), ..Default::default() }; enviar(lista, LVM_SETITEMSTATE, usize::MAX, &tudo_solto as *const _ as isize);
    enviar(lista, LVM_SETITEMCOUNT, n, 0); unsafe { let _ = InvalidateRect(Some(lista), None, true); } detalhar(None);
}

fn detalhar(linha: Option<usize>) {
    let Some((janela, vez)) = com(|a| { a.linha = linha; (a.h.0 as isize, a.vez.clone()) }) else { return }; let minha = vez.fetch_add(1, Relaxed) + 1; let faltam = escrever_detalhes(false); if faltam.is_empty() { return; }
    std::thread::spawn(move || for c in faltam {
        let ainda = || vez.load(Relaxed) == minha; let soma = arquivo::sha256_enquanto(&c, &ainda); if !ainda() { return; }
        // Se a janela já fechou, o resultado é liberado aqui mesmo.
        let p = Box::into_raw(Box::new((c, soma))); unsafe { if PostMessageW(Some(HWND(janela as _)), SOMADO, WPARAM(0), LPARAM(p as isize)).is_err() { drop(Box::from_raw(p)); return; } }
    });
}
/// Devolve os arquivos que ainda não foram somados. `mesmo`: é o item que já estava escrito, e quem rolou o texto continua no mesmo ponto.
fn escrever_detalhes(mesmo: bool) -> Vec<String> {
    let Some((h, (t, faltam))) = com(|a| (a.detalhe, a.linha.and_then(|l| a.visiveis.get(l)).map(|i| detalhes(&a.inv.itens[*i], &a.somas)).unwrap_or_else(|| {
        (if a.inv.lacunas.is_empty() { t!("Select an item to see its details.").into() } else { tf!("Select an item to see its details.\r\n\r\nCouldn't read:\r\n{}"; a.inv.lacunas.iter().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\r\n")) }, vec![])
    }))) else { return vec![] };
    let topo = enviar(h, EM_GETFIRSTVISIBLELINE, 0, 0); escrever(h, &t); if mesmo { enviar(h, EM_LINESCROLL, 0, topo); } faltam
}

fn detalhes(i: &Item, somas: &Somas) -> (String, Vec<String>) {
    let mut faltam = vec![];
    let mut l: Vec<String> = i.atencao.iter().map(|a| format!("⚠ {a}")).collect(); if !l.is_empty() { l.push(String::new()); }
    l.push(tf!("Command: {}"; i.comando)); l.push(tf!("Place: {}"; i.local));
    for a in &i.arquivos {
        l.push(String::new()); l.push(a.caminho.clone());
        match a.situacao { Situacao::NaoExiste => { l.push(t!("  Not found").into()); continue } Situacao::SemAcesso => { l.push(t!("  Only an administrator can see this file").into()); continue } Situacao::Rede => { l.push(t!("  It's on another computer; it wasn't opened").into()); continue } Situacao::Existe => {} }
        l.push(match &a.assinatura { Assinatura::Valida { nome, .. } => tf!("  Signed by {nome}", nome), Assinatura::Ausente => t!("  Not signed").into(), Assinatura::Invalida(c) => tf!("  Invalid signature ({c})", c = format_args!("{c:#010x}")), Assinatura::SemAcesso => t!("  Couldn't read the signature").into() });
        l.push(match a.trocavel { Some(true) => t!("  Any program in your account can change this file"), Some(false) => t!("  Only an administrator can change this file"), None => t!("  Couldn't read who can change this file") }.into());
        l.push(format!("  SHA-256: {}", match somas.get(&a.caminho) { Some(Some(s)) => s, Some(None) => t!("couldn't read"), None => { faltam.push(a.caminho.clone()); t!("calculating…") } }));
    }
    (l.join("\r\n"), faltam)
}

fn coluna(i: &Item, c: i32) -> String {
    match c { 0 => if i.atencao.is_empty() { i.nome.clone() } else { format!("⚠ {}", i.nome) }, 1 => i.editor(), 2 => if i.ativo { t!("Enabled") } else { t!("Disabled") }.into(), 3 => if i.privilegiado { t!("Yes") } else { "" }.into(), 4 => i.quando.clone(), _ => i.origem.rotulo().into() }
}

/// Ícone pelo índice da lista do Windows. Elevado, ou fora do disco local, usa o genérico: não abre arquivo de terceiros.
fn icone(a: &mut App, linha: usize) -> i32 {
    let i = &a.inv.itens[a.visiveis[linha]]; let c = i.arquivos.last().filter(|x| x.situacao == Situacao::Existe && !a.inv.elevado).map(|x| x.caminho.clone()).unwrap_or_default();
    *a.icones.entry(c).or_insert_with_key(|c| unsafe {
        let mut f = SHFILEINFOW::default(); let (nome, extra) = if c.is_empty() { (HSTRING::from("a.exe"), SHGFI_USEFILEATTRIBUTES) } else { (HSTRING::from(c.as_str()), SHGFI_FLAGS(0)) };
        SHGetFileInfoW(&nome, FILE_ATTRIBUTE_NORMAL, Some(&mut f), size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON | extra); f.iIcon
    })
}


unsafe extern "system" fn janela(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // Uma leitura nova também esquece as somas: o arquivo pode ter mudado.
        PRONTO => { let inv = *Box::from_raw(l.0 as *mut Inventario); com(|a| { a.inv = inv; a.lendo = false; a.somas.clear(); }); mostrar(); }
        SOMADO => { let (c, s) = *Box::from_raw(l.0 as *mut (String, Option<String>)); com(|a| a.somas.insert(c, s)); escrever_detalhes(true); }
        WM_SIZE => arrumar(),
        WM_GETMINMAXINFO => { let e = GetDpiForWindow(h) as i32; (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 720 * e / 96, y: 420 * e / 96 }; }
        WM_DPICHANGED => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); fonte(); arrumar(); }
        WM_SETTINGCHANGE => { if l.0 != 0 && PCWSTR(l.0 as _).to_string().is_ok_and(|s| s == "ImmersiveColorSet") { pintar_tema(); } }
        _ if m == winshell::ui::janela::aviso_aparencia() => pintar_tema(),
        WM_ERASEBKGND => { let Some(p) = com(|a| a.pincel) else { return DefWindowProcW(h, m, w, l) }; let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); FillRect(HDC(w.0 as _), &r, p); return LRESULT(1); }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT => { if let Some((p, c)) = com(|a| (a.pincel, a.cores)) { let d = HDC(w.0 as _); SetTextColor(d, c.texto); SetBkColor(d, c.fundo); return LRESULT(p.0 as isize); } }
        WM_COMMAND => match w.0 & 0xFFFF {
            TUDO => { com(|a| a.completo = !a.completo); mostrar(); }
            ADMIN => {
                // O Windows mostra a janela do UAC; se você recusar, esta continua aberta.
                if let Ok(p) = std::env::current_exe() { let r = ShellExecuteW(Some(h), w!("runas"), &HSTRING::from(p.as_path()), None, None, SW_SHOWNORMAL); if r.0 as usize > 32 { let _ = DestroyWindow(h); } }
            }
            2 => { let _ = DestroyWindow(h); } // Esc
            _ => {}
        },
        WM_NOTIFY => {
            let n = &*(l.0 as *const NMHDR); if n.idFrom != LISTA { return DefWindowProcW(h, m, w, l); }
            match n.code {
                LVN_GETDISPINFOW => {
                    let d = &mut *(l.0 as *mut NMLVDISPINFOW);
                    com(|a| {
                        let linha = d.item.iItem as usize; let Some(i) = a.visiveis.get(linha).map(|i| &a.inv.itens[*i]) else { return };
                        // O texto precisa continuar vivo até a próxima consulta: fica guardado em `a.texto`.
                        if d.item.mask.contains(LVIF_TEXT) { a.texto = coluna(i, d.item.iSubItem).replace('\0', "␀").encode_utf16().chain([0]).collect(); d.item.pszText = PWSTR(a.texto.as_mut_ptr()); }
                        if d.item.mask.contains(LVIF_IMAGE) { d.item.iImage = icone(a, linha); }
                    });
                }
                LVN_ITEMCHANGED => { let c = &*(l.0 as *const NMLISTVIEW); if c.uNewState & LVIS_SELECTED.0 != 0 && c.iItem >= 0 { detalhar(Some(c.iItem as usize)); } }
                NM_CUSTOMDRAW => {
                    let d = &mut *(l.0 as *mut NMLVCUSTOMDRAW);
                    if d.nmcd.dwDrawStage == CDDS_PREPAINT { return LRESULT(CDRF_NOTIFYITEMDRAW as isize); }
                    if d.nmcd.dwDrawStage == CDDS_ITEMPREPAINT {
                        // O destaque do tema quase some no escuro; esta cor aparece com ou sem foco.
                        let marcado = enviar(d.nmcd.hdr.hwndFrom, LVM_GETITEMSTATE, d.nmcd.dwItemSpec, LVIS_SELECTED.0 as isize) as u32 & LVIS_SELECTED.0 != 0;
                        com(|a| if let Some(i) = a.visiveis.get(d.nmcd.dwItemSpec).map(|i| &a.inv.itens[*i]) { d.clrText = if !i.atencao.is_empty() { a.cores.aviso } else if i.ativo { a.cores.texto } else { a.cores.fraco }; if marcado { d.clrTextBk = a.cores.marcado; d.nmcd.uItemState = NMCUSTOMDRAW_DRAW_STATE_FLAGS(d.nmcd.uItemState.0 & !(CDIS_SELECTED.0 | CDIS_FOCUS.0)); } });
                    }
                }
                _ => {}
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

#[cfg(test)]
mod testes {
    use super::*;
    fn item(arquivos: &[(&str, Situacao)]) -> Item {
        let a = |(c, s): &(&str, Situacao)| Arquivo { caminho: c.to_string(), situacao: *s, assinatura: Assinatura::Ausente, trocavel: Some(true) };
        Item { nome: "Um".into(), origem: Origem::Run, local: "HKCU".into(), comando: "a.exe -x".into(), quando: String::new(), ativo: true, privilegiado: false, comum: false, caminhos: vec![], arquivos: arquivos.iter().map(a).collect(), atencao: vec!["cuidado".into()] }
    }
    /// A soma de um arquivo grande não segura a janela: o texto sai na hora e diz o que falta.
    #[test] fn a_soma_chega_depois() {
        let i = item(&[("C:\\a.exe", Situacao::Existe), ("C:\\b.exe", Situacao::NaoExiste), ("\\\\s\\c.exe", Situacao::Rede), ("C:\\d.exe", Situacao::Existe)]);
        let (t, faltam) = detalhes(&i, &Somas::new()); assert_eq!(faltam, ["C:\\a.exe", "C:\\d.exe"], "só quem existe é somado"); assert_eq!(t.matches(t!("calculating…")).count(), 2); assert!(t.starts_with("⚠ cuidado\r\n\r\n"));
        let somas = Somas::from([("C:\\a.exe".to_string(), Some("abc123".to_string())), ("C:\\d.exe".to_string(), None)]);
        let (t, faltam) = detalhes(&i, &somas); assert!(faltam.is_empty() && t.contains("SHA-256: abc123") && t.contains(t!("couldn't read")) && !t.contains(t!("calculating…")), "{t}");
    }
    #[test] fn colunas() {
        let mut i = item(&[]); assert_eq!(coluna(&i, 0), "⚠ Um"); i.atencao.clear(); assert_eq!(coluna(&i, 0), "Um"); assert_eq!(coluna(&i, 2), t!("Enabled")); i.ativo = false; assert_eq!(coluna(&i, 2), t!("Disabled")); assert_eq!(coluna(&i, 3), ""); i.privilegiado = true; assert_eq!(coluna(&i, 3), t!("Yes"));
        for c in 0..COLUNAS.len() as i32 { coluna(&i, c); }
    }
}
