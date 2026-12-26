//! Ícones de programas e a miniatura do papel de parede, lidos fora da janela e guardados prontos para desenhar.
//! `unsafe` aqui: só o início do COM desta linha de execução, exigido pelos ícones do Explorer.
use crate::nucleo::{Canal, Novidade};
use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc::{Receiver, Sender},
};
use winshell::ui::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Icone(String),
    Papel(String),
}
pub const LADO: u32 = 64;

pub fn atender(p: &Pedido) -> Novidade {
    match p {
        Pedido::Icone(c) => Novidade::Figura(c.clone(), imagem::miniatura(Path::new(c), LADO, true).ok()),
        Pedido::Papel(c) => Novidade::Papel(
            c.clone(),
            imagem::abrir_arquivo(Path::new(c), Some(960)).ok().map(|p| {
                let b = desfocar(&metade(&p), 7);
                Box::new((p, b))
            }),
        ),
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    let c = canal.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        while let Ok(p) = rx.recv() {
            if !c.mandar(atender(&p)) {
                return;
            }
        }
    });
}

fn metade(p: &Pixels) -> Pixels {
    let (l, a) = ((p.l / 2).max(1), (p.a / 2).max(1));
    let mut d = vec![0u8; (l * a * 4) as usize];
    let em = |x: u32, y: u32, c: usize| p.dados[((y.min(p.a - 1) * p.l + x.min(p.l - 1)) * 4) as usize + c] as u32;
    for y in 0..a {
        for x in 0..l {
            for c in 0..4 {
                d[((y * l + x) * 4) as usize + c] =
                    ((em(x * 2, y * 2, c) + em(x * 2 + 1, y * 2, c) + em(x * 2, y * 2 + 1, c) + em(x * 2 + 1, y * 2 + 1, c)) / 4) as u8;
            }
        }
    }
    Pixels { l, a, dados: d }
}
/// Três passadas de média deslizante, na horizontal e na vertical: quase um desfoque gaussiano.
fn desfocar(p: &Pixels, raio: usize) -> Pixels {
    let (l, a) = (p.l as usize, p.a as usize);
    let mut d = p.dados.clone();
    let mut s = vec![0u8; d.len()];
    let n = (2 * raio + 1) as u32;
    for _ in 0..3 {
        for (tam, outro, salto, entre) in [(l, a, 4, l * 4), (a, l, l * 4, 4)] {
            for k in 0..outro {
                for c in 0..4 {
                    let em = |i: isize| k * entre + (i.clamp(0, tam as isize - 1) as usize) * salto + c;
                    let mut soma: u32 = (-(raio as isize)..=raio as isize).map(|i| d[em(i)] as u32).sum();
                    for i in 0..tam as isize {
                        s[em(i)] = (soma / n) as u8;
                        soma = soma + d[em(i + raio as isize + 1)] as u32 - d[em(i - raio as isize)] as u32;
                    }
                }
            }
            std::mem::swap(&mut d, &mut s);
        }
    }
    Pixels { l: p.l, a: p.a, dados: d }
}

#[derive(Default)]
struct Guardada {
    p: Option<Pixels>,
    i: Option<Imagem>,
}
impl Guardada {
    fn desenhar(&mut self, q: &Quadro, r: Ret, ajuste: Ajuste, raio: f32, alfa: f32) -> bool {
        let Some(p) = &self.p else { return false };
        for _ in 0..2 {
            if self.i.is_none() {
                self.i = p.para_tela().ok();
            }
            match &self.i {
                Some(i) => {
                    if q.d.imagem(i, r, ajuste, raio, alfa) {
                        return true;
                    }
                }
                None => return false,
            }
            self.i = None;
        }
        false // a segunda volta refaz a imagem quando a placa de vídeo mudou
    }
}
/// O que já foi lido. Ícones têm 16 KB cada; passou do limite, começa de novo.
#[derive(Default)]
pub struct Figuras {
    pub tx: Option<Sender<Pedido>>,
    icones: HashMap<String, Guardada>,
    papel: Option<(String, Guardada, Guardada)>,
    pedido: String,
}
impl Figuras {
    fn pedir(&self, p: Pedido) {
        if let Some(t) = &self.tx {
            let _ = t.send(p);
        }
    }
    /// Desenha o ícone do programa. Enquanto não chega, ou se não existe, devolve `false`.
    pub fn icone(&mut self, q: &Quadro, chave: &str, r: Ret) -> bool {
        if chave.is_empty() {
            return false;
        }
        if self.icones.len() > 400 {
            self.icones.clear();
        }
        if !self.icones.contains_key(chave) {
            self.icones.insert(chave.into(), Guardada::default());
            self.pedir(Pedido::Icone(chave.into()));
            return false;
        }
        self.icones.get_mut(chave).is_some_and(|g| g.desenhar(q, r, Ajuste::Caber, 0.0, 1.0))
    }
    pub fn papel(&mut self, q: &Quadro, c: &str, r: Ret, ajuste: Ajuste, borrado: bool, raio: f32, alfa: f32) -> bool {
        if c.is_empty() {
            return false;
        }
        if self.pedido != c {
            self.pedido = c.into();
            self.pedir(Pedido::Papel(c.into()));
        }
        match &mut self.papel {
            Some((k, n, b)) if k == c => if borrado { b } else { n }.desenhar(q, r, ajuste, raio, alfa),
            _ => false,
        }
    }
    /// Há uma imagem pronta para este caminho.
    pub fn tem_papel(&self, c: &str) -> bool {
        self.papel.as_ref().is_some_and(|p| p.0 == c && p.1.p.is_some())
    }
    pub fn chegou(&mut self, chave: String, p: Option<Pixels>) {
        self.icones.insert(chave, Guardada { p, i: None });
    }
    pub fn chegou_papel(&mut self, c: String, p: Option<Box<(Pixels, Pixels)>>) {
        let (a, b) = p.map(|p| (Some(p.0), Some(p.1))).unwrap_or_default();
        self.papel = Some((c, Guardada { p: a, i: None }, Guardada { p: b, i: None }));
    }
    /// O arquivo pode ter mudado sem trocar de nome.
    pub fn reler(&mut self) {
        self.pedido.clear();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn desfoque_guarda_a_cor_media() {
        let p = Pixels { l: 8, a: 6, dados: [10, 200, 30, 255].repeat(48) };
        let b = desfocar(&metade(&p), 7);
        assert_eq!((b.l, b.a), (4, 3));
        assert!(b.dados.chunks(4).all(|c| c == [10, 200, 30, 255]));
        let u = Pixels { l: 1, a: 1, dados: vec![1, 2, 3, 4] };
        assert_eq!(desfocar(&metade(&u), 7).dados, [1, 2, 3, 4]);
    }
}
