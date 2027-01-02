//! O recado que o winshell manda ao ajudante com administrador (`winshell-janelas`): mover, mudar de tamanho, devolver ao lugar e
//! contornar uma janela. Não existe recado para mais nada. Cada um tem 32 bytes e é conferido de novo por quem recebe.

pub const TAMANHO: usize = 32;
/// O nome do programa, e também o da tarefa do Windows que o liga.
pub const NOME: &str = "winshell-janelas";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lugar {
    pub x: i32,
    pub y: i32,
    pub l: i32,
    pub a: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Como {
    Normal,
    Minimizada,
    Maximizada,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recado {
    /// `so_lugar`: o tamanho fica.
    Por { h: i64, r: Lugar, so_lugar: bool },
    /// Deixa de estar maximizada.
    Restaurar { h: i64 },
    /// O lugar que tinha antes de entrar na faixa.
    Devolver { h: i64, r: Lugar, como: Como },
    /// A cor já como o Windows a quer (0x00BBGGRR ou um valor especial).
    Contornar { h: i64, cor: u32 },
}
impl Recado {
    pub fn janela(&self) -> i64 {
        match *self {
            Recado::Por { h, .. } | Recado::Restaurar { h } | Recado::Devolver { h, .. } | Recado::Contornar { h, .. } => h,
        }
    }
    pub fn escrever(&self) -> [u8; TAMANHO] {
        let nada = Lugar { x: 0, y: 0, l: 0, a: 0 };
        let (tipo, h, r, extra) = match *self {
            Recado::Por { h, r, so_lugar } => (1u32, h, r, so_lugar as u32),
            Recado::Restaurar { h } => (2, h, nada, 0),
            Recado::Devolver { h, r, como } => (3, h, r, como as u32),
            Recado::Contornar { h, cor } => (4, h, nada, cor),
        };
        let mut b = [0; TAMANHO];
        b[..4].copy_from_slice(&tipo.to_le_bytes());
        b[4..12].copy_from_slice(&h.to_le_bytes());
        for (i, n) in [r.x, r.y, r.l, r.a, extra as i32].into_iter().enumerate() {
            b[12 + i * 4..16 + i * 4].copy_from_slice(&n.to_le_bytes());
        }
        b
    }
    /// `None` para tudo que não for exatamente um recado conhecido, com medidas possíveis.
    pub fn ler(b: &[u8]) -> Option<Recado> {
        let b: &[u8; TAMANHO] = b.try_into().ok()?;
        let n = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let h = i64::from_le_bytes(b[4..12].try_into().ok()?);
        let r = Lugar { x: n(12), y: n(16), l: n(20), a: n(24) };
        let extra = n(28) as u32;
        let perto = (-200_000..=200_000).contains(&r.x) && (-200_000..=200_000).contains(&r.y);
        let cabe = perto && (40..=30_000).contains(&r.l) && (20..=30_000).contains(&r.a);
        if h == 0 {
            return None;
        }
        match n(0) {
            // Só o lugar: o tamanho não é usado, e quem manda não precisa saber qual é.
            1 if perto && extra == 1 => Some(Recado::Por { h, r, so_lugar: true }),
            1 if cabe && extra == 0 => Some(Recado::Por { h, r, so_lugar: false }),
            2 => Some(Recado::Restaurar { h }),
            3 if cabe => {
                let como = match extra {
                    0 => Como::Normal,
                    1 => Como::Minimizada,
                    2 => Como::Maximizada,
                    _ => return None,
                };
                Some(Recado::Devolver { h, r, como })
            }
            4 => Some(Recado::Contornar { h, cor: extra }),
            _ => None,
        }
    }
}
#[cfg(test)]
mod testes {
    use super::*;
    const R: Lugar = Lugar { x: -900, y: 52, l: 940, a: 1000 };
    #[test]
    fn vai_e_volta() {
        for r in [
            Recado::Por { h: 0x1_0000_0002, r: R, so_lugar: true },
            Recado::Por { h: 7, r: R, so_lugar: false },
            // Levada com Win e o mouse: só o canto muda.
            Recado::Por { h: 7, r: Lugar { l: 0, a: 0, ..R }, so_lugar: true },
            Recado::Restaurar { h: 7 },
            Recado::Devolver { h: 7, r: R, como: Como::Maximizada },
            Recado::Contornar { h: 7, cor: 0xFFFFFFFF },
        ] {
            assert_eq!(Recado::ler(&r.escrever()), Some(r));
        }
    }
    #[test]
    fn recusa_o_que_nao_conhece() {
        assert_eq!(Recado::ler(&[]), None);
        assert_eq!(Recado::ler(&[0; 31]), None);
        assert_eq!(Recado::ler(&[0; 33]), None);
        for tipo in [0u32, 5, 99, u32::MAX] {
            let mut b = Recado::Restaurar { h: 7 }.escrever();
            b[..4].copy_from_slice(&tipo.to_le_bytes());
            assert_eq!(Recado::ler(&b), None);
        }
        assert_eq!(Recado::ler(&Recado::Restaurar { h: 0 }.escrever()), None);
        for r in [Lugar { l: 0, ..R }, Lugar { a: -5, ..R }, Lugar { x: i32::MIN, ..R }, Lugar { l: i32::MAX, ..R }] {
            assert_eq!(Recado::ler(&Recado::Por { h: 7, r, so_lugar: false }.escrever()), None);
            assert_eq!(Recado::ler(&Recado::Devolver { h: 7, r, como: Como::Normal }.escrever()), None);
        }
        assert_eq!(Recado::ler(&Recado::Por { h: 7, r: Lugar { y: i32::MAX, ..R }, so_lugar: true }.escrever()), None);
        let mut b = Recado::Por { h: 7, r: R, so_lugar: true }.escrever();
        b[28] = 2;
        assert_eq!(Recado::ler(&b), None);
        let mut b = Recado::Devolver { h: 7, r: R, como: Como::Normal }.escrever();
        b[28] = 9;
        assert_eq!(Recado::ler(&b), None);
    }
}
