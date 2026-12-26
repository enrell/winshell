//! Miniaturas e ícones de verdade, feitos pelo Windows em segundo plano e guardados até um limite de memória.
use super::{enderecos::item_shell, fundo::*, itens::*};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use windows::{
    core::*,
    Win32::{Foundation::SIZE, Graphics::Gdi::DeleteObject, UI::Shell::*},
};
use winshell::ui::{
    imagem::{self, Pixels},
    Imagem,
};

/// Teto do que fica guardado na placa de vídeo.
const TETO: usize = 96 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chave {
    pub caminho: PathBuf,
    pub modif: i64,
    /// Lado em pixels, sempre um dos degraus de `degrau`.
    pub lado: u32,
    pub icone: bool,
}
/// Poucos tamanhos: mexer no controle de tamanho reaproveita o que já foi feito.
pub fn degrau(px: f32) -> u32 {
    [48, 96, 192, 384, 768].into_iter().find(|d| *d as f32 >= px * 0.9).unwrap_or(768)
}

struct Guardada {
    img: Option<Imagem>,
    bytes: usize,
    usada: u32,
}
pub struct Miniaturas {
    fila: Arc<Fila<Chave>>,
    prontas: HashMap<Chave, Guardada>,
    bytes: usize,
    quadro: u32,
    querem: Vec<Chave>,
}
impl Miniaturas {
    pub fn nova(canal: &Canal) -> Miniaturas {
        let fila = Fila::nova();
        for _ in 0..3 {
            let (f, c) = (fila.clone(), canal.clone());
            trabalhar("miniaturas", move || {
                while let Some(k) = f.tirar() {
                    let p = fazer(&k).ok();
                    let ok = c.mandar(Novidade::Miniatura(k.clone(), p));
                    f.acabou(&k);
                    if !ok {
                        return;
                    }
                }
            });
        }
        Miniaturas { fila, prontas: HashMap::new(), bytes: 0, quadro: 0, querem: vec![] }
    }
    /// A miniatura, se já estiver pronta; se não, entra na fila deste quadro. Uma menor serve enquanto a certa não chega.
    pub fn pegar(&mut self, k: Chave) -> Option<Imagem> {
        if let Some(g) = self.prontas.get_mut(&k) {
            g.usada = self.quadro;
            return g.img.clone();
        }
        let mut outra = None;
        for lado in [384, 192, 96, 48, 768] {
            if let Some(g) = self.prontas.get_mut(&Chave { lado, ..k.clone() }) {
                g.usada = self.quadro;
                outra = g.img.clone();
                break;
            }
        }
        self.querem.push(k);
        outra
    }
    pub fn comecar(&mut self) {
        self.quadro = self.quadro.wrapping_add(1);
        self.querem.clear();
    }
    pub fn acabar(&mut self) {
        self.fila.por(std::mem::take(&mut self.querem));
    }
    pub fn receber(&mut self, k: Chave, p: Option<Pixels>) {
        let bytes = p.as_ref().map_or(64, |p| p.dados.len());
        let img = p.and_then(|p| p.para_tela().ok());
        if let Some(v) = self.prontas.insert(k, Guardada { img, bytes, usada: self.quadro }) {
            self.bytes -= v.bytes;
        }
        self.bytes += bytes;
        if self.bytes > TETO || self.prontas.len() > 8000 {
            // Sai primeiro o que não aparece há mais tempo.
            let mut v: Vec<(u32, Chave)> = self.prontas.iter().map(|(k, g)| (self.quadro.wrapping_sub(g.usada), k.clone())).filter(|x| x.0 > 2).collect();
            v.sort_by_key(|x| std::cmp::Reverse(x.0));
            for (_, k) in v {
                if self.bytes < TETO / 4 * 3 && self.prontas.len() < 6000 {
                    break;
                }
                if let Some(g) = self.prontas.remove(&k) {
                    self.bytes -= g.bytes;
                }
            }
        }
    }
    pub fn limpar(&mut self) {
        self.prontas.clear();
        self.bytes = 0;
    }
}
impl Drop for Miniaturas {
    fn drop(&mut self) {
        self.fila.fechar();
    }
}

/// Pede ao Windows só a miniatura de verdade: sem ela, o desenho próprio do tipo fica melhor que um ícone borrado.
pub fn fazer(k: &Chave) -> Result<Pixels> {
    let caminho = longo(&k.caminho);
    let do_shell = || unsafe {
        let f: IShellItemImageFactory = item_shell(&caminho.to_string_lossy(), None)?.cast()?;
        let modo = if k.icone { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY };
        let b = f.GetImage(SIZE { cx: k.lado as i32, cy: k.lado as i32 }, modo)?;
        let r = imagem::de_hbitmap(b);
        let _ = DeleteObject(b.into());
        r
    };
    let r = do_shell();
    // Formatos que o Windows abre, mas para os quais ninguém registrou miniatura.
    if r.is_err() && !k.icone && Tipo::de_nome(&k.caminho.to_string_lossy()) == Tipo::Imagem {
        return imagem::abrir_arquivo(&caminho, Some(k.lado));
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn degraus() {
        assert_eq!([degrau(20.0), degrau(52.0), degrau(54.0), degrau(430.0), degrau(5000.0)], [48, 48, 96, 768, 768]);
    }
}
