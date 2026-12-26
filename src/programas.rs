//! O que se sabe de um programa pelo arquivo dele, e como abrir algo. Serve à barra e ao histórico de cópias.
//! `unsafe` aqui: consultas ao Explorer e à versão do arquivo, com memória que vive durante a chamada.
use crate::ui::{imagem, Pixels};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::DeleteObject,
        Storage::FileSystem::*,
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

/// Sem acento e sem maiúsculas, para comparar com o que você digita.
pub fn simples(s: &str) -> String {
    s.chars().map(sem_acento).collect()
}
/// A letra em minúscula e sem acento.
pub fn sem_acento(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        c => c,
    }
}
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
    unsafe {
        let f = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&f, None);
        if n == 0 || n > 1 << 20 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&f, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut p, mut t) = (std::ptr::null_mut(), 0u32);
        let mut idiomas = vec![0x0416_04B0u32, 0x0409_04B0];
        if VerQueryValueW(b.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut p, &mut t).as_bool() && t >= 4 && !p.is_null() {
            let v: u32 = std::ptr::read_unaligned(p as *const u32);
            idiomas.insert(0, v.rotate_left(16));
        }
        // O texto fica dentro de `b`, que vive até o fim da função; o tamanho já vem em letras.
        idiomas.into_iter().find_map(|i| {
            if !VerQueryValueW(b.as_ptr() as _, &HSTRING::from(format!("\\StringFileInfo\\{i:08x}\\FileDescription")), &mut p, &mut t).as_bool()
                || p.is_null()
                || t == 0
            {
                return None;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, t as usize)).trim_end_matches('\0').trim().to_string();
            (!s.is_empty() && s.len() < 120).then_some(s)
        })
    }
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
