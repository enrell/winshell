//! Ícones da bandeja. Os programas procuram a janela `Shell_TrayWnd`; a nossa recebe primeiro e repassa tudo à do Explorer,
//! que continua completa: se o winshell sair, nenhum ícone se perde.
use super::nativa;
use std::rc::Rc;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, Registry::*, Threading::*},
        UI::{Input::KeyboardAndMouse::GetDoubleClickTime, Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::ui::{imagem, Pixels};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icone {
    pub dono: isize,
    pub id: u32,
    pub guid: Option<[u8; 16]>,
    pub aviso: u32,
    pub imagem: Option<Rc<Pixels>>,
    pub dica: String,
    pub oculto: bool,
    pub versao: u32,
    /// O programa e o número do ícone nele: continua igual depois de reiniciar o PC.
    pub chave: String,
}
#[derive(Debug, PartialEq)]
enum Pedido {
    Por(Mudanca),
    Tirar,
    Versao(u32),
}
#[derive(Debug, Default, PartialEq)]
struct Mudanca {
    aviso: Option<u32>,
    imagem: Option<isize>,
    dica: Option<String>,
    oculto: Option<bool>,
    novo: bool,
}
struct Lido {
    dono: isize,
    id: u32,
    guid: Option<[u8; 16]>,
    pedido: Pedido,
}

/// Formato do `Shell_NotifyIcon` por dentro: assinatura, ação e a estrutura com ponteiros de 32 bits. Versões antigas são mais curtas.
fn ler(b: &[u8]) -> Option<Lido> {
    let n = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if n(0)? != 0x34753423 {
        return None;
    }
    let (acao, dono, id, marcas) = (n(4)?, n(12)? as i32 as isize, n(16)?, n(20)?);
    let guid = if marcas & 0x20 != 0 { b.get(944..960).and_then(|g| g.try_into().ok()) } else { None };
    let pedido = match acao {
        0 | 1 => Pedido::Por(Mudanca {
            novo: acao == 0,
            aviso: if marcas & 1 != 0 { n(24) } else { None },
            imagem: if marcas & 2 != 0 { n(28).map(|i| i as i32 as isize) } else { None },
            dica: if marcas & 4 != 0 {
                b.get(32..288.min(b.len())).map(|t| {
                    String::from_utf16_lossy(&t.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>())
                })
            } else {
                None
            },
            oculto: if marcas & 8 != 0 && n(292)? & 1 != 0 { Some(n(288)? & 1 != 0) } else { None },
        }),
        2 => Pedido::Tirar,
        4 => Pedido::Versao(n(808)?),
        _ => return None,
    };
    Some(Lido { dono, id, guid, pedido })
}

#[derive(Default)]
pub struct Bandeja {
    pub icones: Vec<Icone>,
    ultimo: Option<(usize, bool, std::time::Instant)>,
}
impl Bandeja {
    /// Devolve se algo mudou na tela.
    pub fn receber(&mut self, b: &[u8]) -> bool {
        let Some(l) = ler(b) else { return false };
        let i = self.icones.iter().position(|x| if l.guid.is_some() { x.guid == l.guid } else { x.dono == l.dono && x.id == l.id });
        match (l.pedido, i) {
            (Pedido::Por(m), i) => {
                let i = match i {
                    Some(i) => i,
                    None if m.novo => {
                        self.icones.push(Icone { dono: l.dono, id: l.id, guid: l.guid, chave: chave(l.dono, l.id, &l.guid), ..Default::default() });
                        self.icones.len() - 1
                    }
                    None => return false,
                };
                let x = &mut self.icones[i];
                let antes = x.clone();
                x.dono = l.dono;
                x.id = l.id;
                if let Some(a) = m.aviso {
                    x.aviso = a;
                }
                if let Some(d) = m.dica {
                    x.dica = d;
                }
                if let Some(o) = m.oculto {
                    x.oculto = o;
                }
                // Lido na hora: o programa pode apagar o ícone dele logo depois de avisar.
                if let Some(h) = m.imagem {
                    let novo =
                        if h == 0 { None } else { unsafe { CopyIcon(HICON(h as _)) }.ok().and_then(|c| imagem::de_hicon(c, true).ok()).map(Rc::new) };
                    if novo.is_some() || h == 0 {
                        x.imagem = novo;
                    }
                }
                *x != antes
            }
            (Pedido::Tirar, Some(i)) => {
                self.icones.remove(i);
                true
            }
            (Pedido::Versao(v), Some(i)) => {
                self.icones[i].versao = v;
                false
            }
            _ => false,
        }
    }
    /// Programas encerrados à força não avisam: o ícone sai quando a janela dona some.
    pub fn limpar(&mut self) -> bool {
        let n = self.icones.len();
        self.icones.retain(|i| unsafe { IsWindow(Some(HWND(i.dono as _))).as_bool() });
        n != self.icones.len()
    }
    /// Repassa o clique ao programa dono, na forma que a versão dele espera.
    pub fn clicar(&mut self, i: usize, direito: bool, p: POINT) {
        unsafe {
            let Some(x) = self.icones.get(i).cloned() else { return };
            let h = HWND(x.dono as _);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let duplo = self.ultimo.is_some_and(|(j, d, t)| j == i && d == direito && t.elapsed().as_millis() < GetDoubleClickTime() as u128);
            self.ultimo = if duplo { None } else { Some((i, direito, std::time::Instant::now())) };
            let desce = match (direito, duplo) {
                (false, false) => WM_LBUTTONDOWN,
                (false, true) => WM_LBUTTONDBLCLK,
                (true, false) => WM_RBUTTONDOWN,
                (true, true) => WM_RBUTTONDBLCLK,
            };
            let mut l = vec![desce, if direito { WM_RBUTTONUP } else { WM_LBUTTONUP }];
            if x.versao >= 3 {
                l.push(if direito { WM_CONTEXTMENU } else { NIN_SELECT });
            }
            for m in l {
                let (w, l) = if x.versao >= 4 {
                    ((p.x as u16 as usize) | (p.y as u16 as usize) << 16, (m & 0xFFFF | x.id << 16) as isize)
                } else {
                    (x.id as usize, m as isize)
                };
                let _ = PostMessageW(Some(h), x.aviso, WPARAM(w), LPARAM(l));
            }
        }
    }
}
/// Programa dono da janela, para saber de quem é o ícone.
pub fn processo(h: isize) -> u32 {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(HWND(h as _), Some(&mut p));
    }
    p
}
fn executavel(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    }
}
fn chave(dono: isize, id: u32, g: &Option<[u8; 16]>) -> String {
    let exe = executavel(processo(dono)).unwrap_or_default();
    match g {
        Some(g) => format!("{exe}|{}", g.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        None => format!("{exe}|{id}"),
    }
}

/// Trata as mensagens da nossa `Shell_TrayWnd`. `receber` ganha os bytes de cada `Shell_NotifyIcon`.
pub fn repassar(h: HWND, m: u32, w: WPARAM, l: LPARAM, receber: impl FnOnce(&[u8])) -> LRESULT {
    unsafe {
        if m == WM_COPYDATA || m == WM_COMMAND || m >= WM_USER {
            if m == WM_COPYDATA && l.0 != 0 {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == 1 && !c.lpData.is_null() {
                    receber(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize));
                }
            }
            let Some(real) = nativa::barra() else { return LRESULT((m == WM_COPYDATA) as isize) };
            let mut r = 0;
            SendMessageTimeoutW(real, m, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut r));
            return LRESULT(r as isize);
        }
        DefWindowProcW(h, m, w, l)
    }
}
pub fn criar(inst: HINSTANCE, f: WNDPROC) -> Result<HWND> {
    unsafe {
        let c = w!("Shell_TrayWnd");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: f, hInstance: inst, lpszClassName: c, ..Default::default() });
        CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, c, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)
    }
}
/// Faz algo com a do Explorer na frente por um instante. Um pedido de espaço na tela feito por este programa se perde se passar pela
/// nossa: o Windows responde que sim e não muda nada.
pub fn com_a_do_explorer(h: HWND, f: impl FnOnce()) {
    // Uma reserva pode acontecer no meio da abertura do Skydive. Respeita quem já estava à frente.
    let voltar = !h.is_invalid() && na_frente(h);
    if voltar {
        ceder(h);
    }
    f();
    if voltar {
        manter_na_frente(h);
    }
}
/// ITaskbarList::HrInit precisa encontrar a Shell_TrayWnd do Explorer, mesmo escondida.
/// Repassar mensagens não basta: o Windows escolhe a janela antes de mandar qualquer uma.
pub fn ceder(h: HWND) -> bool {
    let Some(real) = nativa::barra().filter(|_| !h.is_invalid()) else { return false };
    unsafe { SetWindowPos(h, Some(real), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok() }
}

pub fn abre_skydive(alvo: &str) -> bool {
    alvo.eq_ignore_ascii_case(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!Skydive")
        || alvo.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("openai-skydive-taskbar.exe"))
}

/// Também pode nascer pelo ChatGPT. Só consulta o executável para as classes usadas na abertura.
pub fn janela_skydive(h: HWND) -> Option<u32> {
    let mut b = [0u16; 80];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    if n < 23 {
        return None;
    }
    let classe = String::from_utf16_lossy(&b[..n]);
    if !classe.starts_with("OpenAI.Skydive.Taskbar.") && classe != "WinUIDesktopWin32WindowClass" {
        return None;
    }
    let pid = processo(h.0 as isize);
    executavel(pid)?.ends_with(r"\skydive\skydive.exe").then_some(pid)
}
/// É a nossa que os programas acham?
pub fn na_frente(h: HWND) -> bool {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(|x| x == h)
}
/// Os programas acham a primeira da pilha; esta precisa continuar acima da do Explorer. Devolve se ela tinha ficado para trás.
pub fn manter_na_frente(h: HWND) -> bool {
    let atras = !na_frente(h);
    if atras {
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    atras
}
/// Pede a todos os programas que mandem seus ícones de novo, como quando o Explorer reinicia.
pub fn pedir_icones() {
    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
    }
}

/// Programas que você mandou o Windows deixar sempre à vista na bandeja dele. Serve de ponto de partida para a nossa.
pub fn promovidos() -> Vec<String> {
    unsafe {
        let mut v = vec![];
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), None, KEY_READ, &mut k).is_err() {
            return v;
        }
        for i in 0..500 {
            let mut n = [0u16; 64];
            let mut t = n.len() as u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut t, None, None, None, None).is_err() {
                break;
            }
            let sub = PCWSTR(n.as_ptr());
            let (mut sim, mut s) = (0u32, 4u32);
            if RegGetValueW(k, sub, w!("IsPromoted"), RRF_RT_REG_DWORD, None, Some(&mut sim as *mut _ as _), Some(&mut s)).is_err() || sim == 0 {
                continue;
            }
            let mut b = [0u16; 520];
            let mut s = size_of_val(&b) as u32;
            if RegGetValueW(k, sub, w!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut s)).is_ok() {
                let c = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
                if let Some(p) = caminho_inteiro(&c) {
                    v.push(p.to_lowercase());
                }
            }
        }
        let _ = RegCloseKey(k);
        v
    }
}
/// O Windows guarda pastas conhecidas pelo código delas: `{6D80…}\\Notepad++\\notepad++.exe`.
fn caminho_inteiro(c: &str) -> Option<String> {
    let Some(r) = c.strip_prefix('{') else { return Some(c.into()) };
    let (g, resto) = r.split_once('}')?;
    let g = GUID::try_from(g).ok()?;
    Some(format!("{}{resto}", super::apps::pasta(&g)?.display()))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn entrada_do_skydive() {
        assert!(abre_skydive(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!Skydive"));
        assert!(abre_skydive(r"SHELL:APPSFOLDER\openai.codex_2p2nqsd0c76g0!skydive"));
        assert!(abre_skydive(r"C:\Apps\openai-skydive-taskbar.exe"));
        assert!(!abre_skydive(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App"));
        assert!(!abre_skydive(r"shell:AppsFolder\Outro!Skydive"));
        assert!(!abre_skydive(r"C:\Apps\outro-openai-skydive-taskbar.exe"));
    }
    fn pacote(acao: u32, id: u32, marcas: u32, dica: &str) -> Vec<u8> {
        let mut b = vec![0u8; 964];
        let mut p = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        p(0, 0x34753423);
        p(4, acao);
        p(8, 956);
        p(12, 77);
        p(16, id);
        p(20, marcas);
        p(24, 1025);
        p(288, 1);
        p(292, 1);
        p(808, 4);
        for (i, c) in dica.encode_utf16().enumerate() {
            b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        b
    }
    #[test]
    fn poe_muda_e_tira() {
        let mut b = Bandeja::default();
        assert!(!b.receber(&pacote(1, 5, 4, "antes de existir")));
        assert!(b.receber(&pacote(0, 5, 5, "olá")));
        assert_eq!((b.icones[0].dono, b.icones[0].aviso, b.icones[0].dica.as_str(), b.icones[0].oculto), (77, 1025, "olá", false));
        assert!(!b.receber(&pacote(1, 5, 4, "olá")));
        b.receber(&pacote(4, 5, 0, ""));
        assert_eq!(b.icones[0].versao, 4);
        assert!(b.receber(&pacote(1, 5, 8, "")));
        assert!(b.icones[0].oculto);
        assert!(!b.receber(&pacote(2, 6, 0, "")));
        assert!(b.receber(&pacote(2, 5, 0, "")));
        assert!(b.icones.is_empty());
    }
    #[test]
    fn ignora_o_que_nao_entende() {
        let mut b = Bandeja::default();
        for n in [0, 3, 20, 100, 300] {
            b.receber(&pacote(0, 1, 0x2D, "x")[..n]);
        }
        b.receber(&[0xFF; 964]);
        assert!(b.icones.len() <= 1);
    }
    #[test]
    fn guid_vence_a_janela() {
        let mut b = Bandeja::default();
        let mut p = pacote(0, 1, 0x24, "a");
        p[944] = 9;
        b.receber(&p);
        p[12] = 99;
        b.receber(&p);
        assert_eq!(b.icones.len(), 1);
        assert_eq!(b.icones[0].dono, 99);
    }
}
