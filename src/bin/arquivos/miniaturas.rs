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
    // O Windows guarda as miniaturas que faz; as dos testes não ficam no PC de ninguém.
    let r = if cfg!(test) { Err(Error::empty()) } else { do_shell() };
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
    /// Cheio, sai primeiro o que não aparece há mais tempo, e nunca o que está na tela. A conta do que está guardado tem de bater sempre.
    #[test]
    fn cheio_esquece_o_que_nao_aparece() {
        let mut m = Miniaturas { fila: Fila::nova(), prontas: HashMap::new(), bytes: 0, quadro: 0, querem: vec![] };
        let chave = |k: usize| Chave { caminho: format!(r"C:\{k}.jpg").into(), modif: 0, lado: 96, icone: false };
        let pesada = || Some(Pixels { l: 1, a: 1, dados: vec![0; 4 << 20] });
        for k in 0..60 {
            m.comecar();
            m.pegar(chave(0));
            m.receber(chave(k), pesada());
            // A mesma de novo troca a de antes, e uma que não deu certo quase não pesa.
            m.receber(chave(k), pesada());
            m.receber(chave(1000 + k), None);
            assert_eq!(m.bytes, m.prontas.values().map(|g| g.bytes).sum::<usize>());
            assert!(m.bytes <= TETO && m.prontas.contains_key(&chave(0)) && m.prontas.contains_key(&chave(k)), "{k}");
        }
        assert!(!m.prontas.contains_key(&chave(1)) && m.bytes > TETO / 2);
        // Enquanto a maior não chega serve a menor, e a maior fica pedida.
        m.comecar();
        let maior = Chave { lado: 384, ..chave(59) };
        m.pegar(maior.clone());
        m.pegar(chave(59));
        assert_eq!(m.querem, [maior]);
        m.limpar();
        assert!(m.bytes == 0 && m.prontas.is_empty());
    }
}
