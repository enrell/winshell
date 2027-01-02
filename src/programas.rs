//! O que se sabe de um programa pelo arquivo dele, e como abrir algo. Serve à barra e ao histórico de cópias.
//! `unsafe` aqui: consultas ao Explorer e à versão do arquivo, com memória que vive durante a chamada.
use crate::ui::{imagem, Pixels};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::DeleteObject,
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub use crate::procura::{sem_acento, simples};

/// O ícone que o Windows mostra para o alvo, com transparência. `None` quando o programa não tem um. Demora: chame fora da linha da tela.
pub fn imagem(alvo: &str, lado: i32) -> Option<Pixels> {
    unsafe {
        // Sem ícone no arquivo, o Windows mostraria uma folha em branco.
        if alvo.contains(r":\") && alvo.ends_with(".exe") && ExtractIconExW(&HSTRING::from(alvo), -1, None, None, 0) == 0 {
            return None;
        }
        let b = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(alvo), None)
            .ok()?
            .GetImage(SIZE { cx: lado, cy: lado }, SIIGBF_ICONONLY)
            .ok()?;
        let p = imagem::de_hbitmap(b).ok();
        let _ = DeleteObject(b.into());
        p
    }
}
/// O nome que o fabricante deu ao programa, guardado no próprio executável.
pub fn descricao(exe: &str) -> Option<String> {
    let s = crate::processos::texto_do_executavel(exe, &["FileDescription"]).swap_remove(0);
    (!s.is_empty() && s.len() < 120).then_some(s)
}
/// Abre sem prender quem chama: a pergunta de administrador do Windows, por exemplo, espera a sua resposta. Se falhar, o próprio Windows explica.
pub fn abrir(alvo: &str, args: Option<&str>, administrador: bool) {
    if args.is_none() && !administrador && crate::padroes::abrir(std::path::Path::new(alvo)) {
        return;
    }
    let (alvo, args) = (HSTRING::from(alvo), args.map(HSTRING::from));
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(
            None,
            if administrador { w!("runas") } else { PCWSTR::null() },
            &alvo,
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            None,
            SW_SHOWNORMAL,
        );
        CoUninitialize();
    });
}
