//! O desenho do ponteiro do mouse. Quase todos são os do Windows, no tema e no tamanho que você escolheu. A mira é nossa: a do Windows só inverte o
//! que está embaixo, e some sobre cinza médio, que é justo a cor de uma página branca escurecida pela tela de captura.
//! `unsafe` aqui: abrir e mostrar ponteiros. Os que desenhamos valem até o programa terminar, um por tamanho.
use super::{base::*, imagem::Pixels, quadro::Cursor};
use crate::registro::Chave;
use std::cell::RefCell;
use windows::{
    core::{Result, PCWSTR},
    Win32::{
        Graphics::Gdi::DeleteObject,
        UI::{HiDpi::GetSystemMetricsForDpi, WindowsAndMessaging::*},
    },
};

/// O do Windows para cada pedido. `None`: nenhum à vista.
fn do_windows(c: Cursor) -> Option<PCWSTR> {
    Some(match c {
        Cursor::Seta => IDC_ARROW,
        Cursor::Mao => IDC_HAND,
        Cursor::Texto => IDC_IBEAM,
        Cursor::Mover => IDC_SIZEALL,
        Cursor::Lados => IDC_SIZEWE,
        Cursor::Altura => IDC_SIZENS,
        Cursor::Diagonal => IDC_SIZENWSE,
        Cursor::DiagonalInversa => IDC_SIZENESW,
        Cursor::Mira => IDC_CROSS,
        Cursor::Proibido => IDC_NO,
        Cursor::Nenhum => return None,
    })
}
/// Troca o desenho já. Fora das nossas janelas quem manda é o outro programa, e nada muda.
pub(super) fn mostrar(c: Cursor, dpi: f32) {
    unsafe {
        let Some(nome) = do_windows(c) else {
            SetCursor(None);
            return;
        };
        // Só `Nenhum` esconde: se um desenho não abrir, fica a seta.
        let Ok(p) = LoadCursorW(None, nome).or_else(|_| LoadCursorW(None, IDC_ARROW)) else { return };
        SetCursor(Some(if c == Cursor::Mira && inverte(p) { mira(dpi).unwrap_or(p) } else { p }));
    }
}
/// Um ponteiro sem cor própria inverte o fundo. Os que você escolhe em Acessibilidade têm cor, e continuam valendo.
fn inverte(p: HCURSOR) -> bool {
    let mut i = ICONINFO::default();
    unsafe {
        if GetIconInfo(HICON(p.0), &mut i).is_err() {
            return false;
        }
        let _ = DeleteObject(i.hbmMask.into());
        if i.hbmColor.is_invalid() {
            return true;
        }
        let _ = DeleteObject(i.hbmColor.into());
    }
    false
}

thread_local!(static MIRAS: RefCell<Vec<(u32, HCURSOR)>> = const { RefCell::new(vec![]) });
fn mira(dpi: f32) -> Result<HCURSOR> {
    // O tamanho escolhido em Acessibilidade vem em pixels de 96 DPI: 32 é o comum.
    let escolhido = Chave::usuario().abrir(r"Control Panel\Cursors").ok().and_then(|k| k.numero("CursorBaseSize")).unwrap_or(32).clamp(32, 256);
    let lado = (unsafe { GetSystemMetricsForDpi(SM_CXCURSOR, dpi as u32) }.max(32) as u32 * escolhido / 32).min(512);
    if let Some(p) = MIRAS.with(|m| m.borrow().iter().find(|m| m.0 == lado).map(|m| m.1)) {
        return Ok(p);
    }
    let p = desenhar_mira(lado).para_cursor(lado / 2, lado / 2)?;
    MIRAS.with(|m| m.borrow_mut().push((lado, p)));
    Ok(p)
}
/// Uma cruz branca com contorno escuro: uma das duas cores sempre contrasta. O meio fica vazio, para ver o ponto em que se vai clicar.
fn desenhar_mira(lado: u32) -> Pixels {
    let e = lado as f32 / 32.0;
    let meio = (lado / 2) as i32;
    // Espessura ímpar: o traço fica centrado no pixel apontado.
    let (grosso, contorno) = ((e / 2.0).round() as i32, e.round().max(1.0) as i32);
    let (vao, braco) = ((3.0 * e).round() as i32, (11.0 * e).round() as i32);
    let no_traco = |ao_longo: i32, ao_lado: i32, folga: i32| ao_lado <= grosso + folga && ao_longo >= vao - folga && ao_longo <= braco + folga;
    let (branco, escuro) = (BRANCO.fixa().para_hex(), TINTA.fixa().para_hex());
    let mut dados = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado as i32 {
        for x in 0..lado as i32 {
            let (dx, dy) = ((x - meio).abs(), (y - meio).abs());
            let em = |folga| no_traco(dx, dy, folga) || no_traco(dy, dx, folga);
            let cor = if em(0) { Some(branco) } else if em(contorno) { Some(escuro) } else { None };
            dados.extend(cor.map_or([0; 4], |c| [c as u8, (c >> 8) as u8, (c >> 16) as u8, 255]));
        }
    }
    Pixels { l: lado, a: lado, dados }
}

#[cfg(test)]
mod testes {
    use super::*;
    const TODOS: [Cursor; 11] = [
        Cursor::Seta, Cursor::Mao, Cursor::Texto, Cursor::Mover, Cursor::Lados, Cursor::Altura, Cursor::Diagonal, Cursor::DiagonalInversa, Cursor::Mira,
        Cursor::Proibido, Cursor::Nenhum,
    ];
    #[test]
    fn so_um_pedido_esconde() {
        for c in TODOS {
            mostrar(c, 96.0);
            assert_eq!(unsafe { GetCursor() }.is_invalid(), c == Cursor::Nenhum, "{c:?}");
        }
    }
    /// Em qualquer cinza, boa parte da mira contrasta com o fundo. A que inverte teria zero pontos assim sobre o cinza médio.
    #[test]
    fn a_mira_aparece_em_qualquer_fundo() {
        for lado in [32, 40, 48, 56, 64, 96, 128, 256] {
            let p = desenhar_mira(lado);
            assert_eq!(p.dados.len(), (lado * lado * 4) as usize);
            for fundo in 0..=255i32 {
                let vistos = p.dados.chunks_exact(4).filter(|c| c[3] == 255 && c[..3].iter().all(|x| (*x as i32 - fundo).abs() >= 100)).count();
                assert!(vistos as u32 >= lado, "{lado} px sobre {fundo}: {vistos}");
            }
            let ponto = |x: u32, y: u32| p.dados[((y * lado + x) * 4 + 3) as usize];
            assert_eq!(ponto(lado / 2, lado / 2), 0, "o ponto apontado fica à vista");
            // A cruz inteira cabe, igual para os quatro lados.
            let m = lado / 2;
            for i in 0..m {
                let v = [ponto(m + i, m), ponto(m - i, m), ponto(m, m + i), ponto(m, m - i)];
                assert!(v.iter().all(|x| *x == v[0]), "{lado} px, a {i} do meio");
            }
            assert!((0..lado).all(|i| ponto(i, 0) == 0 && ponto(0, i) == 0 && ponto(lado - 1, i) == 0 && ponto(i, lado - 1) == 0));
        }
    }
    #[test]
    fn a_mira_vira_ponteiro_e_e_guardada() {
        let a = mira(96.0).unwrap();
        assert!(!a.is_invalid() && !inverte(a));
        let mut i = ICONINFO::default();
        unsafe {
            GetIconInfo(HICON(a.0), &mut i).unwrap();
            let _ = DeleteObject(i.hbmMask.into());
            let _ = DeleteObject(i.hbmColor.into());
        }
        // Um ponteiro, com o ponto de clique no meio, e não um ícone.
        assert!(!i.fIcon.as_bool() && i.xHotspot == i.yHotspot && i.xHotspot >= 16);
        assert_eq!(mira(96.0).unwrap(), a);
        assert_ne!(mira(192.0).unwrap(), a);
    }
}
