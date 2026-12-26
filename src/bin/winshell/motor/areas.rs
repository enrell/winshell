//! As áreas de trabalho do Windows. Ele não oferece um jeito oficial de listar e trocar: a lista vem do registro, que ele mantém
//! em dia, e a troca é o atalho dele mesmo (Win+Ctrl+setas), enviado quando você clica na barra.
//! `unsafe` aqui: esperar o registro mudar e enviar teclas, sempre com blocos que vivem durante a chamada.
use super::correio::{Correio, Novidade};
use windows::{
    core::*,
    Win32::{System::Registry::*, UI::Input::KeyboardAndMouse::*},
};
use winshell::registro::Chave;

const ONDE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Areas {
    /// Nomes; vazio quando você não deu um.
    pub nomes: Vec<String>,
    pub atual: usize,
}
fn achar(ids: &[u8], atual: &[u8]) -> (usize, usize) {
    let l: Vec<&[u8]> = ids.chunks_exact(16).collect();
    (l.len().max(1), l.iter().position(|i| *i == atual).unwrap_or(0))
}
fn guid(b: &[u8]) -> String {
    let n = |r: std::ops::Range<usize>| b[r].iter().rev().map(|x| format!("{x:02X}")).collect::<String>();
    let d = |r: std::ops::Range<usize>| b[r].iter().map(|x| format!("{x:02X}")).collect::<String>();
    format!("{{{}-{}-{}-{}-{}}}", n(0..4), n(4..6), n(6..8), d(8..10), d(10..16))
}
pub fn ler() -> Areas {
    let onde = unsafe { ONDE.to_string() }.unwrap_or_default();
    let u = Chave::usuario();
    let Ok(k) = u.abrir(&onde) else { return Areas { nomes: vec![String::new()], atual: 0 } };
    let v = |n: &str| k.valor(n).map(|v| v.dados).unwrap_or_default();
    let ids = v("VirtualDesktopIDs");
    let (n, atual) = achar(&ids, &v("CurrentVirtualDesktop"));
    let nome = |i: usize| {
        let b = ids.get(i * 16..i * 16 + 16)?;
        let d = u.abrir(&format!(r"{onde}\Desktops\{}", guid(b))).ok()?.valor("Name")?.dados;
        Some(String::from_utf16_lossy(&d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).take(40).collect::<Vec<_>>()))
    };
    Areas { nomes: (0..n.min(30)).map(|i| nome(i).unwrap_or_default()).collect(), atual }
}
/// Fica dormindo até o registro mudar. Acaba com o programa.
pub fn vigiar(c: Correio) {
    let _ = std::thread::Builder::new().name("áreas".into()).stack_size(128 * 1024).spawn(move || unsafe {
        let mut k = HKEY::default();
        let abriu = RegOpenKeyExW(HKEY_CURRENT_USER, ONDE, None, KEY_NOTIFY | KEY_READ, &mut k).is_ok();
        let mut antes = Areas::default();
        loop {
            let a = ler();
            if a != antes {
                antes = a.clone();
                if !c.mandar(Novidade::Areas(a)) {
                    break;
                }
            }
            if !abriu || RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, None, false).is_err() {
                break;
            }
            // São vários valores seguidos: espera o último.
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if abriu {
            let _ = RegCloseKey(k);
        }
    });
}
fn atalho(k: VIRTUAL_KEY, vezes: usize) {
    let t = |vk: VIRTUAL_KEY, sobe: bool| {
        let seta = matches!(vk, VK_LEFT | VK_RIGHT | VK_LWIN);
        let f = if sobe { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) } | if seta { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: f, ..Default::default() } } }
    };
    let mut v = vec![t(VK_LWIN, false), t(VK_LCONTROL, false)];
    for _ in 0..vezes {
        v.extend([t(k, false), t(k, true)]);
    }
    v.extend([t(VK_LCONTROL, true), t(VK_LWIN, true)]);
    unsafe {
        // Com uma tecla segurada por você a combinação seria outra.
        if [VK_SHIFT, VK_MENU, VK_CONTROL, VK_LWIN, VK_RWIN].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0) {
            return;
        }
        SendInput(&v, size_of::<INPUT>() as i32);
    }
}
pub fn ir(de: usize, para: usize) {
    if de != para {
        atalho(if para > de { VK_RIGHT } else { VK_LEFT }, para.abs_diff(de).min(30));
    }
}
pub fn criar() {
    atalho(VIRTUAL_KEY(b'D' as u16), 1);
}
/// As janelas dela vão para a área ao lado; nada é fechado.
pub fn fechar_atual() {
    atalho(VK_F4, 1);
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn lista() {
        let a: Vec<u8> = (0..48).collect();
        assert_eq!(achar(&a, &a[16..32]), (3, 1));
        assert_eq!(achar(&a, &[0; 16]), (3, 0));
        assert_eq!(achar(&[], &[]), (1, 0));
        assert_eq!(guid(&a[..16]), "{03020100-0504-0706-0809-0A0B0C0D0E0F}");
        assert!(!ler().nomes.is_empty());
    }
}
