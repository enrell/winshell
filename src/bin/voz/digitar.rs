//! Escreve o texto onde está o cursor, como se fosse digitado: não passa pela área de transferência, que continua com o que você copiou.
//! `unsafe` aqui: entrada de teclado do Windows, com listas que vivem durante a chamada.
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use winshell::{atalhos::Combo, copias::porteiro::MARCA};

fn baixa(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
/// Ainda há uma tecla de atalho apertada: digitar agora viraria comando no programa.
pub fn livre() -> bool {
    ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(baixa)
}
/// As teclas que acompanham a principal continuam apertadas? Sem nenhuma, não há como saber: vale o aviso da barra.
pub fn segurando(c: Combo) -> bool {
    let quer = [(c.ctrl, VK_CONTROL), (c.shift, VK_SHIFT), (c.alt, VK_MENU)];
    quer.into_iter().all(|(q, k)| !q || baixa(k)) && (!c.win || baixa(VK_LWIN) || baixa(VK_RWIN))
}
fn teclas(t: &str) -> Vec<INPUT> {
    let i = |u: u16, f: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: u, dwFlags: KEYEVENTF_UNICODE | f, dwExtraInfo: MARCA, ..Default::default() } },
    };
    // Um caractere fora do comum são dois números: descem os dois antes de subir, ou alguns programas mostram quadrados.
    t.chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| {
            let mut b = [0; 2];
            let u = c.encode_utf16(&mut b).to_vec();
            u.iter().map(|x| i(*x, KEYBD_EVENT_FLAGS(0))).chain(u.iter().map(|x| i(*x, KEYEVENTF_KEYUP))).collect::<Vec<_>>()
        })
        .collect()
}
/// `false`: o Windows não deixou, como quando uma janela segura está na frente.
pub fn escrever(t: &str) -> bool {
    // Aos poucos: um programa lento perde teclas se tudo chega de uma vez.
    teclas(t).chunks(64).all(|v| unsafe { SendInput(v, size_of::<INPUT>() as i32) } as usize == v.len())
}
/// A janela da frente é a área de trabalho ou nenhuma: não há onde escrever.
pub fn tem_onde() -> bool {
    let f = unsafe { GetForegroundWindow() };
    !f.is_invalid() && f != unsafe { GetDesktopWindow() } && f != unsafe { GetShellWindow() }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn uma_descida_e_uma_subida() {
        let v = teclas("é\n😀");
        let l: Vec<(u16, bool)> = v.iter().map(|i| unsafe { (i.Anonymous.ki.wScan, i.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP)) }).collect();
        assert_eq!(l, [(0xE9, false), (0xE9, true), (0xD83D, false), (0xDE00, false), (0xD83D, true), (0xDE00, true)]);
        assert!(v.iter().all(|i| unsafe { i.Anonymous.ki.dwExtraInfo } == MARCA));
    }
}
