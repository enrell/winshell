//! Ouve só o que cola: Ctrl+V, Ctrl+Shift+V e Shift+Insert. É assim que o porteiro sabe que foi você quem pediu.
//! `unsafe` aqui: um gancho de teclado em linha própria, que nunca espera por nada.
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winshell::copias::porteiro::{self, MARCA};

unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let baixa = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        if k.dwExtraInfo != MARCA
            && porteiro::tecla(k.vkCode as u16, baixa(VK_CONTROL), baixa(VK_MENU), baixa(VK_SHIFT), baixa(VK_LWIN) || baixa(VK_RWIN))
        {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, c, w, l)
}
pub fn vigiar() {
    let _ = std::thread::Builder::new().name("teclado".into()).spawn(|| unsafe {
        let Ok(g) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0) else { return };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(g);
    });
}
