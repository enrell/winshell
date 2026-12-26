//! Uma janela só. Quem chega depois entrega a página pedida à que já está aberta e sai.
//! `unsafe` aqui: mensagens entre janelas; o que chega de fora é conferido antes de ser lido.
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

pub const CLASSE: &str = "WinshellAjustes";
/// Marca as nossas mensagens: outra janela pode mandar WM_COPYDATA com qualquer coisa.
const MARCA: usize = 0x57534a41;
pub struct Dona(HANDLE);
impl Drop for Dona {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub enum Vez {
    Minha(Dona),
    DeOutra,
}

pub fn tomar(pagina: &str) -> Vez {
    unsafe {
        let Ok(m) = CreateMutexW(None, false, w!("Local\\winshell-ajustes")) else { return Vez::Minha(Dona(HANDLE::default())) };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Vez::Minha(Dona(m));
        }
        // A outra pode estar abrindo agora: a janela dela aparece em instantes.
        for _ in 0..40 {
            if let Ok(h) = FindWindowW(&HSTRING::from(CLASSE), None) {
                if entregar(h, pagina) {
                    let _ = CloseHandle(m);
                    return Vez::DeOutra;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // Travada ou fechando: melhor abrir outra do que não abrir nada.
        Vez::Minha(Dona(m))
    }
}
unsafe fn entregar(h: HWND, pagina: &str) -> bool {
    let b = pagina.as_bytes();
    let d = COPYDATASTRUCT { dwData: MARCA, cbData: b.len() as u32, lpData: b.as_ptr() as _ };
    let mut r = 0usize;
    if SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut r)).0 == 0 || r != 1 {
        return false;
    }
    // Quem foi chamado pelo usuário é este processo: é ele que pode trazer a janela para a frente.
    if IsIconic(h).as_bool() {
        let _ = ShowWindow(h, SW_RESTORE);
    }
    let _ = SetForegroundWindow(h);
    true
}
/// Texto de uma mensagem nossa; `None` para as dos outros.
pub fn pagina(l: isize) -> Option<String> {
    if l == 0 {
        return None;
    }
    let d = unsafe { &*(l as *const COPYDATASTRUCT) };
    if d.dwData != MARCA || d.cbData > 256 {
        return None;
    }
    if d.cbData == 0 || d.lpData.is_null() {
        return Some(String::new());
    }
    Some(String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) }).into_owned())
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn so_le_as_nossas() {
        let t = "tela";
        let mut d = COPYDATASTRUCT { dwData: MARCA, cbData: 4, lpData: t.as_ptr() as _ };
        let de = |d: &COPYDATASTRUCT| pagina(d as *const _ as isize);
        assert_eq!(de(&d).as_deref(), Some("tela"));
        d.cbData = 0;
        assert_eq!(de(&d).as_deref(), Some(""));
        d.cbData = 9999;
        assert_eq!(de(&d), None);
        d.dwData = 1;
        d.cbData = 4;
        assert_eq!(de(&d), None);
        assert_eq!(pagina(0), None);
    }
}
