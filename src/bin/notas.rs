//! winshell-notas: bloco de notas. Abre, edita e grava texto sem trocar a codificação nem o fim de linha do arquivo.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
use std::{cell::RefCell, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, Globalization::*, Graphics::Gdi::*, Storage::Xps::*, System::{Com::*, Environment::*, LibraryLoader::*, Ole::*}, UI::{Controls::{Dialogs::*, RichEdit::*, *}, HiDpi::*, Input::KeyboardAndMouse::*, Shell::{Common::*, *}, WindowsAndMessaging::*}}};
use winshell::{tela::*, texto::{self, *}};

const LIMITE: u64 = 256 << 20; const RELOGIO: usize = 1;
const NOVO: usize = 1; const JANELA: usize = 2; const ABRIR: usize = 3; const SALVAR: usize = 4; const COMO: usize = 5; const IMPRIMIR: usize = 6; const SAIR: usize = 7;
const DESFAZER: usize = 20; const REFAZER: usize = 21; const RECORTAR: usize = 22; const COPIAR: usize = 23; const COLAR: usize = 24; const EXCLUIR: usize = 25; const LOCALIZAR: usize = 26; const PROXIMA: usize = 27; const ANTERIOR: usize = 28; const SUBSTITUIR: usize = 29; const IR: usize = 30; const TUDO: usize = 31; const HORA: usize = 32;
const QUEBRA: usize = 40; const FONTE: usize = 41; const MAIOR: usize = 42; const MENOR: usize = 43; const NORMAL: usize = 44; const BARRA: usize = 45;
const CODIFICACOES: [Codificacao; 6] = [Codificacao::Utf8, Codificacao::Utf8Bom, Codificacao::Utf16Le, Codificacao::Utf16LeSemBom, Codificacao::Utf16Be, Codificacao::Ansi];

struct App {
    h: HWND, edit: HWND, barra: HWND, fonte: HFONT, pincel: HBRUSH, cores: Cores, arquivo: Option<PathBuf>, cod: Codificacao, fim: Fim, misto: bool, protegido: bool, marca: Marca, linhas: Option<Vec<usize>>,
    quebra: bool, com_barra: bool, letra: String, pontos: u32, busca: HWND, procura: Box<FINDREPLACEW>, alvo: Box<[u16; 512]>, troca: Box<[u16; 512]>, msg_busca: u32,
}
thread_local!(static A: RefCell<Option<App>> = const { RefCell::new(None) });
/// O estado nunca fica emprestado durante uma chamada que devolve mensagens para esta janela.
fn com<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { A.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
fn edit() -> HWND { com(|a| a.edit).unwrap_or_default() }
fn principal() -> HWND { com(|a| a.h).unwrap_or_default() }
fn avisar(t: &str) { perguntar(principal(), nome(), t, MB_OK | MB_ICONWARNING); }

fn main() -> Result<()> { unsafe {
    let inst = iniciar()?; LoadLibraryW(w!("Msftedit.dll"))?; let pedido = texto::pedido(&GetCommandLineW().to_string().unwrap_or_default()); let classe = w!("WinshellNotas");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(janela), hInstance: inst, lpszClassName: classe, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: LoadIconW(None, IDI_APPLICATION)?, ..Default::default() });
    let e = GetDpiForSystem() as i32; let h = CreateWindowExW(WINDOW_EX_STYLE(0), classe, &HSTRING::from(nome()), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 900 * e / 96, 620 * e / 96, None, Some(menu()?), Some(inst), None)?;
    let edit = CreateWindowExW(WINDOW_EX_STYLE(0), w!("RICHEDIT50W"), None, WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_HSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_NOHIDESEL | ES_AUTOVSCROLL | ES_AUTOHSCROLL) as u32), 0, 0, 0, 0, Some(h), Some(HMENU(100 as _)), Some(inst), None)?;
    let barra = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x200 | 0x80 | 2 /* centralizado na altura, sem &, à direita */), 0, 0, 0, 0, Some(h), None, Some(inst), None)?;
    // Só texto: colar ou arrastar nunca traz formatação, imagem ou objeto.
    enviar(edit, EM_SETTEXTMODE, (TM_PLAINTEXT.0 | TM_MULTILEVELUNDO.0) as usize, 0); enviar(edit, EM_EXLIMITTEXT, 0, 0x7FFFFFFE); enviar(edit, EM_SETEVENTMASK, 0, (ENM_CHANGE | ENM_SELCHANGE) as isize); let _ = RevokeDragDrop(edit); DragAcceptFiles(edit, true);
    let p = Preferencias::abrir("Notas"); let n = |k: &str, v: u32| p.as_ref().and_then(|p| p.numero(k)).unwrap_or(v);
    let mut alvo = Box::new([0u16; 512]); let mut troca = Box::new([0u16; 512]);
    let procura = Box::new(FINDREPLACEW { lStructSize: size_of::<FINDREPLACEW>() as u32, hwndOwner: h, Flags: FR_DOWN, lpstrFindWhat: PWSTR(alvo.as_mut_ptr()), lpstrReplaceWith: PWSTR(troca.as_mut_ptr()), wFindWhatLen: 1024, wReplaceWithLen: 1024, ..Default::default() });
    A.with(|a| *a.borrow_mut() = Some(App { h, edit, barra, fonte: HFONT::default(), pincel: HBRUSH::default(), cores: CLARO, arquivo: None, cod: Codificacao::Utf8, fim: Fim::CrLf, misto: false, protegido: false, marca: None, linhas: None, quebra: n("Quebra", 1) != 0, com_barra: n("Barra", 1) != 0,
        letra: p.as_ref().and_then(|p| p.texto("Fonte")).filter(|f| !f.is_empty() && f.encode_utf16().count() < 32).unwrap_or("Consolas".into()), pontos: n("Tamanho", 11).clamp(4, 200), busca: HWND::default(), procura, alvo, troca, msg_busca: RegisterWindowMessageW(FINDMSGSTRINGW) }));
    pintar(); quebrar(); let mostrar = if let Some(p) = &p { p.por_janela(h); if IsZoomed(h).as_bool() { SW_SHOWMAXIMIZED } else { SW_SHOWDEFAULT } } else { SW_SHOWDEFAULT };
    arrumar(); titulo(); estado();
    if let Some(a) = pedido.arquivo { let abriu = abrir_pedido(&a, pedido.imprimir); if pedido.imprimir { if abriu { imprimir(true, pedido.impressora.as_deref()); } let _ = DestroyWindow(h); return Ok(()); } }
    let _ = ShowWindow(h, mostrar); let _ = SetFocus(Some(edit)); let teclas = atalhos()?; let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        let busca = com(|a| a.busca).unwrap_or_default(); if !busca.is_invalid() && IsDialogMessageW(busca, &m).as_bool() { continue; }
        if m.hwnd == edit { match m.message {
            WM_DROPFILES => { let d = HDROP(m.wParam.0 as _); let n = DragQueryFileW(d, 0, None); let mut b = vec![0; n as usize + 1]; DragQueryFileW(d, 0, Some(&mut b)); DragFinish(d); if perder() { abrir(Path::new(&String::from_utf16_lossy(&b[..n as usize]))); } continue; }
            WM_RBUTTONUP => { contexto(m.pt); continue; }
            WM_KEYDOWN if m.wParam.0 == VK_APPS.0 as usize => { let mut p = POINT::default(); let _ = GetCaretPos(&mut p); let _ = ClientToScreen(edit, &mut p); contexto(p); continue; }
            WM_MOUSEWHEEL if m.wParam.0 & 8 != 0 => adiar(),
            _ => {}
        } }
        if TranslateAcceleratorW(h, teclas, &m) == 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
    Ok(())
} }

fn menu() -> Result<HMENU> { unsafe {
    let m = CreateMenu()?; let grupos: [(&str, &[(usize, &str)]); 4] = [
        (t!("&File"), &[(NOVO, t!("&New\tCtrl+N")), (JANELA, t!("New &window\tCtrl+Shift+N")), (ABRIR, t!("&Open...\tCtrl+O")), (SALVAR, t!("&Save\tCtrl+S")), (COMO, t!("Save &as...\tCtrl+Shift+S")), (0, ""), (IMPRIMIR, t!("&Print...\tCtrl+P")), (0, ""), (SAIR, t!("E&xit\tCtrl+W"))]),
        (t!("&Edit"), &[(DESFAZER, t!("&Undo\tCtrl+Z")), (REFAZER, t!("&Redo\tCtrl+Y")), (0, ""), (RECORTAR, t!("Cu&t\tCtrl+X")), (COPIAR, t!("&Copy\tCtrl+C")), (COLAR, t!("&Paste\tCtrl+V")), (EXCLUIR, t!("De&lete\tDel")), (0, ""), (LOCALIZAR, t!("&Find...\tCtrl+F")), (PROXIMA, t!("Find &next\tF3")), (ANTERIOR, t!("Find pre&vious\tShift+F3")), (SUBSTITUIR, t!("&Replace...\tCtrl+H")), (IR, t!("&Go to...\tCtrl+G")), (0, ""), (TUDO, t!("Select &all\tCtrl+A")), (HORA, t!("Time and &date\tF5"))]),
        (t!("F&ormat"), &[(QUEBRA, t!("&Word wrap")), (FONTE, t!("&Font..."))]),
        (t!("&View"), &[(MAIOR, t!("Zoom &in\tCtrl++")), (MENOR, t!("Zoom &out\tCtrl+-")), (NORMAL, t!("&Normal zoom\tCtrl+0")), (0, ""), (BARRA, t!("&Status bar"))])];
    for (t, l) in grupos { let s = CreatePopupMenu()?; for (i, t) in l { AppendMenuW(s, if *i == 0 { MF_SEPARATOR } else { MF_STRING }, *i, &HSTRING::from(*t))?; } AppendMenuW(m, MF_POPUP, s.0 as usize, &HSTRING::from(t))?; }
    Ok(m)
} }
fn atalhos() -> Result<HACCEL> {
    let (c, s) = (FCONTROL.0, FCONTROL.0 | FSHIFT.0); let l = [(c, b'N' as u16, NOVO), (s, b'N' as u16, JANELA), (c, b'O' as u16, ABRIR), (c, b'S' as u16, SALVAR), (s, b'S' as u16, COMO), (c, b'P' as u16, IMPRIMIR), (c, b'W' as u16, SAIR), (c, b'F' as u16, LOCALIZAR), (0, VK_F3.0, PROXIMA), (FSHIFT.0, VK_F3.0, ANTERIOR), (c, b'H' as u16, SUBSTITUIR), (c, b'G' as u16, IR), (0, VK_F5.0, HORA), (c, VK_OEM_PLUS.0, MAIOR), (c, VK_ADD.0, MAIOR), (c, VK_OEM_MINUS.0, MENOR), (c, VK_SUBTRACT.0, MENOR), (c, b'0' as u16, NORMAL), (c, VK_NUMPAD0.0, NORMAL)].map(|(f, k, i)| ACCEL { fVirt: ACCEL_VIRT_FLAGS(FVIRTKEY.0 | f), key: k, cmd: i as u16 });
    unsafe { CreateAcceleratorTableW(&l) }
}
fn contexto(p: POINT) { unsafe {
    let Ok(m) = CreatePopupMenu() else { return }; for (i, t) in [(DESFAZER, t!("&Undo")), (0, ""), (RECORTAR, t!("Cu&t")), (COPIAR, t!("&Copy")), (COLAR, t!("&Paste")), (EXCLUIR, t!("De&lete")), (0, ""), (TUDO, t!("Select &all"))] { let _ = AppendMenuW(m, if i == 0 { MF_SEPARATOR } else { MF_STRING }, i, &HSTRING::from(t)); }
    ligar(m); let _ = SetFocus(Some(edit())); let _ = TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, None, principal(), None); let _ = DestroyMenu(m);
} }
fn ligar(m: HMENU) { unsafe {
    let e = edit(); let s = selecao(); let ha = s.0 != s.1; let (q, b, livre) = com(|a| (a.quebra, a.com_barra, !a.protegido)).unwrap_or_default(); let texto = tamanho_texto() > 0;
    for (i, v) in [(DESFAZER, enviar(e, EM_CANUNDO, 0, 0) != 0), (REFAZER, enviar(e, EM_CANREDO, 0, 0) != 0), (RECORTAR, ha && livre), (COPIAR, ha), (EXCLUIR, ha && livre), (COLAR, livre && enviar(e, EM_CANPASTE, 0, 0) != 0), (LOCALIZAR, texto), (PROXIMA, texto), (ANTERIOR, texto), (SUBSTITUIR, texto && livre), (HORA, livre)] { let _ = EnableMenuItem(m, i as u32, if v { MF_ENABLED } else { MF_GRAYED }); }
    for (i, v) in [(QUEBRA, q), (BARRA, b)] { CheckMenuItem(m, i as u32, if v { MF_CHECKED.0 } else { MF_UNCHECKED.0 }); }
} }

fn pintar() { unsafe {
    let c = tema(); let Some((h, e, b, velho, ve_fonte)) = com(|a| { let v = (a.pincel, a.fonte); a.cores = c; a.pincel = CreateSolidBrush(c.fundo); (a.h, a.edit, a.barra, v.0, v.1) }) else { return }; if !velho.is_invalid() { let _ = DeleteObject(velho.into()); }
    pintar_titulo(h, c); vestir(e, c); enviar(e, EM_SETBKGNDCOLOR, 0, c.lista.0 as isize); letra(c.texto);
    if let Some(f) = fonte_do_sistema(h) { com(|a| a.fonte = f); enviar(b, WM_SETFONT, f.0 as usize, 1); if !ve_fonte.is_invalid() { let _ = DeleteObject(ve_fonte.into()); } }
    let m = 8 * GetDpiForWindow(h) as isize / 96; enviar(e, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, m | m << 16); let _ = DrawMenuBar(h); let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
} }
/// Fonte e cor valem para o texto inteiro e não contam como edição. Emoji e outros alfabetos mantêm uma fonte que os desenha.
fn letra(cor: COLORREF) {
    let Some((e, nome, pt)) = com(|a| (a.edit, a.letra.clone(), a.pontos)) else { return }; let mudou = enviar(e, EM_GETMODIFY, 0, 0);
    let mut f = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_MASK(CFM_FACE.0 | CFM_SIZE.0 | CFM_COLOR.0), yHeight: pt as i32 * 20, crTextColor: cor, ..Default::default() }; for (d, s) in f.szFaceName.iter_mut().zip(largo(&nome).into_iter().take(31)) { *d = s; }
    enviar(e, EM_SETCHARFORMAT, (SCF_ALL | SCF_SMARTFONT) as usize, &f as *const _ as isize); enviar(e, EM_SETMODIFY, mudou as usize, 0); titulo();
}
fn quebrar() { let Some((e, q)) = com(|a| (a.edit, a.quebra)) else { return }; enviar(e, EM_SETTARGETDEVICE, 0, if q { 0 } else { 1 }); unsafe { let _ = ShowScrollBar(e, SB_HORZ, !q); } }
fn arrumar() { unsafe {
    let Some((h, e, b, ver)) = com(|a| (a.h, a.edit, a.barra, a.com_barra)) else { return }; let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); let d = GetDpiForWindow(h) as i32; let alt = if ver { 26 * d / 96 } else { 0 };
    let _ = MoveWindow(e, 0, 0, r.right, (r.bottom - alt).max(0), true); let _ = ShowWindow(b, if ver { SW_SHOWNA } else { SW_HIDE }); let _ = MoveWindow(b, 0, r.bottom - alt, (r.right - 14 * d / 96).max(0), alt, true);
} }

fn selecao() -> (usize, usize) { let mut s = CHARRANGE::default(); enviar(edit(), EM_EXGETSEL, 0, &mut s as *mut _ as isize); (s.cpMin.max(0) as usize, s.cpMax.max(0) as usize) }
fn selecionar(a: usize, b: usize) { let s = CHARRANGE { cpMin: a as i32, cpMax: b as i32 }; let e = edit(); enviar(e, EM_EXSETSEL, 0, &s as *const _ as isize); enviar(e, EM_SCROLLCARET, 0, 0); }
fn tamanho_texto() -> usize { let g = GETTEXTLENGTHEX { flags: GTL_NUMCHARS, codepage: 1200 }; enviar(edit(), EM_GETTEXTLENGTHEX, &g as *const _ as usize, 0).max(0) as usize }
fn ler_texto() -> Vec<u16> {
    let n = tamanho_texto(); let mut b = vec![0u16; n + 2]; let g = GETTEXTEX { cb: (b.len() * 2) as u32, flags: GT_DEFAULT, codepage: 1200, ..Default::default() }; let r = enviar(edit(), EM_GETTEXTEX, &g as *const _ as usize, b.as_mut_ptr() as isize).max(0) as usize; b.truncate(r.min(n + 1)); b
}
fn trocar_selecao(t: &[u16]) { let v: Vec<u16> = t.iter().copied().chain([0]).collect(); enviar(edit(), EM_REPLACESEL, 1, v.as_ptr() as isize); }
unsafe extern "system" fn fornecer(origem: usize, destino: *mut u8, n: i32, usado: *mut i32) -> u32 { let o = &mut *(origem as *mut &[u8]); let q = o.len().min(n.max(0) as usize) & !1; std::ptr::copy_nonoverlapping(o.as_ptr(), destino, q); *o = &o[q..]; *usado = q as i32; 0 }
/// Entrega o texto cru ao controle, que assim nunca o interpreta como RTF. Devolve se ele guardou tudo igual.
fn por_texto(t: &[u16]) -> bool {
    let e = edit(); let b: Vec<u8> = t.iter().flat_map(|c| c.to_le_bytes()).collect(); let mut resto: &[u8] = &b; let s = EDITSTREAM { dwCookie: &mut resto as *mut _ as usize, dwError: 0, pfnCallback: Some(fornecer) };
    enviar(e, EM_SETREADONLY, 0, 0); enviar(e, EM_STREAMIN, (SF_TEXT | SF_UNICODE) as usize, &s as *const _ as isize); com(|a| a.linhas = None);
    if let Some(c) = com(|a| a.cores.texto) { letra(c); } enviar(e, EM_EMPTYUNDOBUFFER, 0, 0); enviar(e, EM_SETMODIFY, 0, 0); selecionar(0, 0); ler_texto() == t
}

/// O nome do programa, no título da janela e das perguntas.
fn nome() -> &'static str { t!("Notepad") }
fn abrir_pedido(s: &str, imprimir: bool) -> bool {
    let mut p = std::path::absolute(s).unwrap_or(PathBuf::from(s)); if !p.exists() && p.extension().is_none() { let t = p.with_extension("txt"); if t.exists() { p = t; } }
    if p.exists() { return abrir(&p); } if imprimir { avisar(&tf!("Couldn't find the file {}."; p.display())); return false; }
    if perguntar(principal(), nome(), &tf!("Couldn't find the file {}.\n\nDo you want to create a new one?"; p.display()), MB_YESNO | MB_ICONQUESTION) == IDYES { com(|a| a.arquivo = Some(p)); titulo(); } false
}
fn abrir(c: &Path) -> bool {
    let m = marca(c); if m.is_some_and(|m| m.1 > LIMITE) { avisar(t!("This file is over 256 MB. It's too big for the notepad.")); return false; }
    let b = match std::fs::read(c) { Ok(b) => b, Err(e) => { avisar(&tf!("Couldn't open {}.\n\n{e}", e; c.display())); return false; } };
    let l = decodificar(&b); let fiel = fiel(&b, &l); let igual = por_texto(&l.texto); let protegido = l.nulos || !fiel || !igual;
    com(|a| { a.arquivo = Some(c.into()); a.cod = l.cod; a.fim = l.fim; a.misto = l.misto; a.marca = m; a.protegido = protegido; }); if protegido { enviar(edit(), EM_SETREADONLY, 1, 0); } titulo(); adiar();
    if protegido { avisar(t!("This file has characters that would be lost when saving. It was opened as read-only.")); } true
}
fn novo() { por_texto(&[]); com(|a| { a.arquivo = None; a.cod = Codificacao::Utf8; a.fim = Fim::CrLf; a.misto = false; a.protegido = false; a.marca = None; }); titulo(); adiar(); }
fn mudado() -> bool { enviar(edit(), EM_GETMODIFY, 0, 0) != 0 }
fn nome_curto() -> String { com(|a| a.arquivo.as_ref().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())).flatten().unwrap_or(t!("Untitled").into()) }
fn titulo() { let p = com(|a| a.protegido).unwrap_or(false); escrever(principal(), &format!("{}{}{} - {}", if mudado() { "*" } else { "" }, nome_curto(), if p { t!(" (read-only)") } else { "" }, nome())); }
/// Verdadeiro quando o texto atual pode sair da tela sem perda.
fn perder() -> bool { if !mudado() { return true; } match perguntar(principal(), nome(), &tf!("Do you want to save the changes to {}?"; nome_curto()), MB_YESNOCANCEL | MB_ICONWARNING) { IDYES => salvar(false), IDNO => true, _ => false } }

fn salvar(como: bool) -> bool {
    let Some((arquivo, mut cod, fim, misto, protegido, antes)) = com(|a| (a.arquivo.clone(), a.cod, a.fim, a.misto, a.protegido, a.marca)) else { return false };
    if protegido { avisar(t!("This file was opened as read-only.")); return false; }
    let (destino, outro) = match (arquivo, como) { (Some(p), false) => (p, false), (p, _) => match dialogo(true, p.as_deref(), cod) { Some((n, c)) => { cod = c; let o = Some(&n) != p.as_ref(); (n, o) } None => return false } };
    if !outro && antes != marca(&destino) && marca(&destino).is_some() && perguntar(principal(), nome(), t!("Another program changed this file after you opened it.\n\nDo you want to save over it?"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES { return false; }
    if misto && perguntar(principal(), nome(), &tf!("This file mixes line ending types. When saved, they all become {}."; fim.rotulo()), MB_OKCANCEL | MB_ICONWARNING) != IDOK { return false; }
    let t = ler_texto(); let b = match codificar(&t, cod, fim) { Some(b) => b, None => {
        if perguntar(principal(), nome(), &tf!("Some characters don't exist in {}.\n\nDo you want to save as UTF-8 so nothing is lost?"; cod.rotulo()), MB_YESNO | MB_ICONWARNING) != IDYES { return false; }
        cod = Codificacao::Utf8; match codificar(&t, cod, fim) { Some(b) => b, None => { avisar(t!("The text has an invalid character. Save as UTF-16 LE to keep everything.")); return false; } }
    } };
    if let Err(e) = gravar(&destino, &b) { return if perguntar(principal(), nome(), &tf!("Couldn't save {}.\n\n{e}\n\nDo you want to save somewhere else?", e; destino.display()), MB_YESNO | MB_ICONERROR) == IDYES { salvar(true) } else { false }; }
    com(|a| { a.marca = marca(&destino); a.arquivo = Some(destino); a.cod = cod; a.misto = false; }); enviar(edit(), EM_SETMODIFY, 0, 0); titulo(); adiar(); true
}
fn dialogo(salvar: bool, atual: Option<&Path>, cod: Codificacao) -> Option<(PathBuf, Codificacao)> { unsafe {
    let d: IFileDialog = if salvar { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()? } else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()? };
    let _ = d.SetOptions(d.GetOptions().ok()? | FOS_FORCEFILESYSTEM | if salvar { FOS_OVERWRITEPROMPT } else { FOS_FILEMUSTEXIST }); let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("Text documents (*.txt)")).as_ptr()), pszSpec: w!("*.txt") }, COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("All files")).as_ptr()), pszSpec: w!("*.*") }]); let _ = d.SetDefaultExtension(w!("txt"));
    if let Some(p) = atual { if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("txt")) { let _ = d.SetFileTypeIndex(2); } if let Some(n) = p.file_name() { let _ = d.SetFileName(&HSTRING::from(n)); } if let Some(i) = p.parent().and_then(|p| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None).ok()) { let _ = d.SetFolder(&i); } }
    let extra: Option<IFileDialogCustomize> = d.cast().ok(); if let (true, Some(x)) = (salvar, &extra) { let _ = x.StartVisualGroup(1, &HSTRING::from(t!("Encoding:"))); let _ = x.AddComboBox(2); for (i, c) in CODIFICACOES.iter().enumerate() { let _ = x.AddControlItem(2, i as u32, &HSTRING::from(c.rotulo())); } let _ = x.SetSelectedControlItem(2, CODIFICACOES.iter().position(|c| *c == cod).unwrap_or(0) as u32); let _ = x.EndVisualGroup(); }
    d.Show(Some(principal())).ok()?; let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let s = p.to_hstring(); CoTaskMemFree(Some(p.0 as _));
    let c = if salvar { extra.and_then(|x| x.GetSelectedControlItem(2).ok()).and_then(|i| CODIFICACOES.get(i as usize).copied()).unwrap_or(cod) } else { cod }; Some((PathBuf::from(s.to_os_string()), c))
} }

fn procurar(substituir: bool) { unsafe {
    let velha = com(|a| std::mem::take(&mut a.busca)).unwrap_or_default(); if !velha.is_invalid() { let _ = DestroyWindow(velha); }
    let s = selecao(); if s.0 != s.1 && s.1 - s.0 < 511 { let t = ler_texto(); if let Some(t) = t.get(s.0..s.1).filter(|t| !t.contains(&13)) { com(|a| { a.alvo[..t.len()].copy_from_slice(t); a.alvo[t.len()] = 0; }); } }
    let Some(p) = com(|a| { a.procura.Flags = FINDREPLACE_FLAGS(a.procura.Flags.0 & (FR_DOWN | FR_MATCHCASE | FR_WHOLEWORD).0); &mut *a.procura as *mut FINDREPLACEW }) else { return }; let d = if substituir { ReplaceTextW(p) } else { FindTextW(p) }; com(|a| a.busca = d);
} }
fn termos() -> (Vec<u16>, Vec<u16>, Opcoes, FINDREPLACE_FLAGS) { let z = |b: &[u16]| b.iter().copied().take_while(|c| *c != 0).collect(); com(|a| { let f = a.procura.Flags; (z(&a.alvo[..]), z(&a.troca[..]), Opcoes { maiusculas: f.contains(FR_MATCHCASE), palavra: f.contains(FR_WHOLEWORD) }, f) }).unwrap_or_default() }
fn proxima(abaixo: bool) -> bool {
    let (alvo, _, o, _) = termos(); if alvo.is_empty() { procurar(false); return false; } let t = ler_texto(); match achar(&t, &alvo, selecao(), abaixo, o) { Some(p) => { selecionar(p, p + alvo.len()); true } None => { let (h, b) = com(|a| (a.h, a.busca)).unwrap_or_default(); perguntar(if b.is_invalid() { h } else { b }, nome(), &tf!("Couldn't find \"{}\"."; String::from_utf16_lossy(&alvo)), MB_OK | MB_ICONINFORMATION); false } }
}
fn acao_da_busca() {
    let (alvo, troca, o, f) = termos();
    if f.contains(FR_DIALOGTERM) { com(|a| a.busca = HWND::default()); return; }
    // A janela de substituir pode ter ficado aberta de outro arquivo.
    if f.0 & (FR_REPLACE | FR_REPLACEALL).0 != 0 && com(|a| a.protegido).unwrap_or(true) { avisar(t!("This file was opened as read-only.")); return; }
    if f.contains(FR_REPLACEALL) { let t = ler_texto(); let (n, q) = substituir_todos(&t, &alvo, &troca, o); if q > 0 { let s = selecao().0; selecionar(0, t.len()); trocar_selecao(&n); selecionar(s.min(n.len()), s.min(n.len())); } let b = com(|a| a.busca).unwrap_or_default(); perguntar(b, nome(), &tf!("{q} replacements.", q), MB_OK | MB_ICONINFORMATION); }
    else if f.contains(FR_REPLACE) { let s = selecao(); let t = ler_texto(); if t.get(s.0..s.1).is_some_and(|x| achar_todos(x, &alvo, Opcoes { palavra: false, ..o }) == [0] && x.len() == alvo.len()) { trocar_selecao(&troca); } proxima(true); }
    else if f.contains(FR_FINDNEXT) { proxima(f.contains(FR_DOWN)); }
}

fn quebras() -> Vec<usize> { if let Some(l) = com(|a| a.linhas.clone()).flatten() { return l; } let l: Vec<usize> = ler_texto().iter().enumerate().filter(|(_, c)| **c == 13).map(|(i, _)| i).collect(); com(|a| a.linhas = Some(l.clone())); l }
/// Linha e coluna do texto, não da tela: a quebra automática não muda a contagem.
fn posicao() -> (usize, usize) { let p = selecao().0; let l = quebras(); let n = l.partition_point(|q| *q < p); (n + 1, p - if n > 0 { l[n - 1] + 1 } else { 0 } + 1) }
fn ir_para() { let l = quebras(); if let Some(n) = pedir_numero(principal(), t!("Go to line"), t!("Line number:"), posicao().0 as u32) { let n = (n as usize).clamp(1, l.len() + 1); let p = if n > 1 { l[n - 2] + 1 } else { 0 }; selecionar(p, p); } }
fn zoom() -> i32 { let (mut n, mut d) = (0i32, 0i32); enviar(edit(), EM_GETZOOM, &mut n as *mut _ as usize, &mut d as *mut _ as isize); if n > 0 && d > 0 { (n * 100 + d / 2) / d } else { 100 } }
fn por_zoom(z: i32) { let z = z.clamp(10, 500); enviar(edit(), EM_SETZOOM, z as usize, 100); adiar(); }
fn adiar() { unsafe { SetTimer(Some(principal()), RELOGIO, 60, None); } }
fn estado() { let (l, c) = posicao(); let z = zoom(); let n = tamanho_texto(); if let Some((b, fim, misto, cod)) = com(|a| (a.barra, a.fim, a.misto, a.cod)) { escrever(b, &tf!("Ln {l}, Col {c}     {n} characters     {z}%     {}     {}", l, c, n, z; if misto { t!("Mixed line endings") } else { fim.rotulo() }, cod.rotulo())); } }
fn hora() { unsafe { let mut b = [0u16; 80]; let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, None, Some(&mut b)); let mut t = b[..(n - 1).max(0) as usize].to_vec(); t.push(32); let n = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, None, Some(&mut b), None); t.extend_from_slice(&b[..(n - 1).max(0) as usize]); trocar_selecao(&t); } }
fn escolher_fonte() { unsafe {
    let Some((h, nome, pt)) = com(|a| (a.h, a.letra.clone(), a.pontos)) else { return }; let mut f = LOGFONTW { lfHeight: -((pt * GetDpiForWindow(h)) as i32 / 72), ..Default::default() }; for (d, s) in f.lfFaceName.iter_mut().zip(largo(&nome).into_iter().take(31)) { *d = s; }
    let mut c = CHOOSEFONTW { lStructSize: size_of::<CHOOSEFONTW>() as u32, hwndOwner: h, lpLogFont: &mut f, Flags: CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_NOSTYLESEL | CF_NOVERTFONTS, ..Default::default() }; if !ChooseFontW(&mut c).as_bool() { return; }
    let n = String::from_utf16_lossy(&f.lfFaceName).trim_end_matches('\0').split('\0').next().unwrap_or_default().to_string(); let pt = (c.iPointSize / 10).clamp(4, 200) as u32; com(|a| { a.letra = n.clone(); a.pontos = pt; }); if let Some(c) = com(|a| a.cores.texto) { letra(c); }
    if let Some(p) = Preferencias::abrir("Notas") { p.gravar_texto("Fonte", &n); p.gravar_numero("Tamanho", pt); }
} }

/// `direto`: sem perguntar, na impressora `em` ou na padrão.
fn imprimir(direto: bool, em: Option<&str>) { unsafe {
    let Some((h, e, cor)) = com(|a| (a.h, a.edit, a.cores.texto)) else { return }; let mut d = PRINTDLGW { lStructSize: size_of::<PRINTDLGW>() as u32, hwndOwner: h, Flags: PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_NOPAGENUMS | if direto { PD_RETURNDEFAULT } else { PRINTDLGEX_FLAGS(0) }, ..Default::default() };
    if let Some(i) = em { d.hDC = CreateDCW(w!("WINSPOOL"), &HSTRING::from(i), None, None); if d.hDC.is_invalid() { avisar(t!("Couldn't find a printer to use.")); return; } }
    else if !PrintDlgW(&mut d).as_bool() { if CommDlgExtendedError().0 != 0 { avisar(t!("Couldn't find a printer to use.")); } return; }
    let hdc = d.hDC; let cap = |i| GetDeviceCaps(Some(hdc), i); let tw = |v: i32, dpi: i32| v * 1440 / dpi.max(1); let (dx, dy) = (cap(LOGPIXELSX), cap(LOGPIXELSY)); let folha = RECT { left: 0, top: 0, right: tw(cap(PHYSICALWIDTH), dx), bottom: tw(cap(PHYSICALHEIGHT), dy) }; let (ox, oy) = (tw(cap(PHYSICALOFFSETX), dx), tw(cap(PHYSICALOFFSETY), dy)); let m = 1134; // 2 cm
    let area = RECT { left: m - ox, top: m - oy, right: folha.right - m - ox, bottom: folha.bottom - m - oy }; let nome = HSTRING::from(nome_curto()); let total = tamanho_texto() as i32;
    letra(rgb(0, 0, 0)); // no tema escuro o texto é claro e sumiria no papel
    let mut ok = StartDocW(hdc, &DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(nome.as_ptr()), ..Default::default() }) > 0; let mut p = 0;
    while ok { ok = StartPage(hdc) > 0; let f = FORMATRANGE { hdc, hdcTarget: hdc, rc: area, rcPage: folha, chrg: CHARRANGE { cpMin: p, cpMax: -1 } }; let n = enviar(e, EM_FORMATRANGE, 1, &f as *const _ as isize) as i32; ok &= EndPage(hdc) > 0; if n <= p || n >= total { break; } p = n; }
    enviar(e, EM_FORMATRANGE, 0, 0); if ok { EndDoc(hdc); } else { AbortDoc(hdc); avisar(t!("Printing was interrupted.")); } letra(cor); let _ = DeleteDC(hdc);
    for g in [d.hDevMode, d.hDevNames] { if !g.is_invalid() { let _ = GlobalFree(Some(g)); } }
} }

fn comando(i: usize) {
    let e = edit(); match i {
        NOVO => if perder() { novo(); }, JANELA => if let Ok(p) = std::env::current_exe() { let _ = std::process::Command::new(p).spawn(); },
        ABRIR => if perder() { let atual = com(|a| a.arquivo.clone()).flatten(); if let Some((p, _)) = dialogo(false, atual.as_deref(), Codificacao::Utf8) { abrir(&p); } },
        SALVAR => { salvar(false); } COMO => { salvar(true); } IMPRIMIR => imprimir(false, None), SAIR => unsafe { let _ = PostMessageW(Some(principal()), WM_CLOSE, WPARAM(0), LPARAM(0)); },
        DESFAZER => { enviar(e, EM_UNDO, 0, 0); } REFAZER => { enviar(e, EM_REDO, 0, 0); } RECORTAR => { enviar(e, WM_CUT, 0, 0); } COPIAR => { enviar(e, WM_COPY, 0, 0); } COLAR => { enviar(e, WM_PASTE, 0, 0); } EXCLUIR => { enviar(e, WM_CLEAR, 0, 0); }
        LOCALIZAR => procurar(false), SUBSTITUIR => if !com(|a| a.protegido).unwrap_or(true) { procurar(true) }, PROXIMA => { proxima(true); } ANTERIOR => { proxima(false); } IR => ir_para(), TUDO => selecionar(0, i32::MAX as usize), HORA => if !com(|a| a.protegido).unwrap_or(true) { hora() },
        QUEBRA => { let q = com(|a| { a.quebra = !a.quebra; a.quebra }).unwrap_or(true); quebrar(); if let Some(p) = Preferencias::abrir("Notas") { p.gravar_numero("Quebra", q as u32); } }
        BARRA => { let b = com(|a| { a.com_barra = !a.com_barra; a.com_barra }).unwrap_or(true); arrumar(); if let Some(p) = Preferencias::abrir("Notas") { p.gravar_numero("Barra", b as u32); } }
        FONTE => escolher_fonte(), MAIOR => por_zoom(zoom() + 10), MENOR => por_zoom(zoom() - 10), NORMAL => por_zoom(100), _ => {}
    }
}

fn lembrar_lugar(h: HWND) {
    if let Some(p) = Preferencias::abrir("Notas") { p.gravar_janela(h); }
}

unsafe extern "system" fn janela(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some((cores, msg)) = com(|a| (a.cores, a.msg_busca)) else { return DefWindowProcW(h, m, w, l) };
    if m == msg && msg != 0 { com(|a| a.procura.Flags = (*(l.0 as *const FINDREPLACEW)).Flags); acao_da_busca(); return LRESULT(0); }
    if let Some(r) = menu_escuro(h, m, w, l, cores) { return r; }
    match m {
        WM_SIZE => arrumar(), WM_SETFOCUS => { let _ = SetFocus(Some(edit())); }
        WM_TIMER if w.0 == RELOGIO => { let _ = KillTimer(Some(h), RELOGIO); estado(); }
        WM_DPICHANGED => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); pintar(); arrumar(); }
        WM_SETTINGCHANGE => if mudou_tema(l) { pintar(); },
        _ if m == winshell::ui::janela::aviso_aparencia() => pintar(),
        WM_ERASEBKGND => { let Some(p) = com(|a| a.pincel) else { return LRESULT(0) }; let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); FillRect(HDC(w.0 as _), &r, p); return LRESULT(1); }
        WM_CTLCOLORSTATIC => if let Some(p) = com(|a| a.pincel) { let d = HDC(w.0 as _); SetTextColor(d, cores.fraco); SetBkColor(d, cores.fundo); return LRESULT(p.0 as isize); },
        WM_INITMENUPOPUP => ligar(HMENU(w.0 as _)),
        WM_COMMAND if l.0 == 0 => comando(w.0 & 0xFFFF),
        WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => { com(|a| a.linhas = None); titulo(); adiar(); }
        WM_NOTIFY if (*(l.0 as *const NMHDR)).code == EN_SELCHANGE => adiar(),
        WM_QUERYENDSESSION => return LRESULT(perder() as isize),
        // Desligar não passa pelo WM_CLOSE: o lugar da janela é guardado aqui também.
        WM_ENDSESSION if w.0 != 0 => lembrar_lugar(h),
        WM_CLOSE => if perder() { lembrar_lugar(h); let _ = DestroyWindow(h); },
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
