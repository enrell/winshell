//! Escreve o texto onde está o cursor, como se fosse digitado: não passa pela área de transferência, que continua com o que você copiou.
//! `unsafe` aqui: entrada de teclado e área de transferência do Windows, com dados que vivem durante a chamada.
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::HWND,
        System::DataExchange::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use winshell::{
    atalhos::Combo,
    copias::porteiro::MARCA,
    transferencia::{self, Aberta},
};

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
/// O texto sem ter onde entrar vai para a área de transferência, com o pedido de ficar fora dos históricos, o do Windows e o nosso: o que
/// você dita não é guardado. O nome de cada formato e os dados dele.
fn formatos(t: &str) -> [(&'static str, Vec<u8>); 3] {
    let texto = t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    [("CanIncludeInClipboardHistory", vec![0; 4]), ("CanUploadToCloudClipboard", vec![0; 4]), (TEXTO, texto)]
}
/// O formato de texto do Windows, que tem número e não nome.
const TEXTO: &str = "#13";
pub fn copiar(t: &str) -> bool {
    let Some(_aberta) = Aberta::nova(HWND::default()) else { return false };
    unsafe {
        EmptyClipboard().is_ok()
            && formatos(t).iter().all(|(n, d)| {
                let f = n.strip_prefix('#').map_or_else(|| RegisterClipboardFormatW(&HSTRING::from(*n)), |n| n.parse().unwrap_or(0));
                // Sem uma das marcas o texto ainda serve.
                transferencia::por(f, d).is_ok() || *n != TEXTO
            })
    }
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
    fn a_copia_pede_para_nao_ser_guardada() {
        let f = formatos("Olá 😀");
        for n in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            assert!(f.iter().any(|f| f.0 == n && f.1 == [0; 4]), "{n}");
        }
        // O nosso histórico obedece, e o texto continua lá para ser colado.
        let m = winshell::copias::porteiro::marcas(f.iter().map(|f| (f.0, f.1.as_slice())));
        assert!(!m.guarda && !m.some, "{m:?}");
        // O texto inteiro, com o zero que marca o fim, e por último: quem olha a área assim que ele chega já vê as marcas.
        let (n, d) = f.last().unwrap();
        let u: Vec<u16> = d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!((*n, String::from_utf16(&u).unwrap().as_str()), ("#13", "Olá 😀\0"));
    }
    #[test]
    fn uma_descida_e_uma_subida() {
        let v = teclas("é\n😀");
        let l: Vec<(u16, bool)> = v.iter().map(|i| unsafe { (i.Anonymous.ki.wScan, i.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP)) }).collect();
        assert_eq!(l, [(0xE9, false), (0xE9, true), (0xD83D, false), (0xDE00, false), (0xD83D, true), (0xDE00, true)]);
        assert!(v.iter().all(|i| unsafe { i.Anonymous.ki.dwExtraInfo } == MARCA));
    }
}
