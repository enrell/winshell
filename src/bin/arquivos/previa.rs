//! A imagem grande do painel de prévia e da visão rápida, preparada fora da janela. Só o último pedido importa.
use super::{fundo::*, itens::*, miniaturas};
use std::{path::PathBuf, sync::Arc};
use winshell::ui::imagem::{self, Pixels};

#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub id: u32,
    pub caminho: PathBuf,
    pub modif: i64,
    pub lado: u32,
}
/// Por enquanto só imagens têm prévia; os outros tipos mostram o ícone e os detalhes.
pub fn tem_previa(i: &Item) -> bool {
    i.tipo == Tipo::Imagem && !i.pasta && !i.baixando()
}

pub struct Leitor {
    fila: Arc<Fila<Pedido>>,
}
impl Leitor {
    pub fn novo(canal: &Canal) -> Leitor {
        let fila = Fila::<Pedido>::nova();
        let (f, c) = (fila.clone(), canal.clone());
        trabalhar("previa", move || {
            while let Some(p) = f.tirar() {
                let r = abrir(&p);
                f.acabou(&p);
                if !c.mandar(Novidade::Previa(p.id, r)) {
                    return;
                }
            }
        });
        Leitor { fila }
    }
    pub fn pedir(&self, p: Pedido) {
        self.fila.por(vec![p]);
    }
}
impl Drop for Leitor {
    fn drop(&mut self) {
        self.fila.fechar();
    }
}
/// Formatos que a leitura direta não conhece ainda podem ter miniatura feita por um programa instalado.
fn abrir(p: &Pedido) -> Result<Pixels, String> {
    let mini = || miniaturas::fazer(&miniaturas::Chave { caminho: p.caminho.clone(), modif: 0, lado: p.lado.min(1024), icone: false });
    match imagem::abrir_arquivo(&longo(&p.caminho), Some(p.lado)) {
        Ok(x) => Ok(x),
        Err(e) => mini().map_err(|_| if p.caminho.exists() { t!("This image couldn't be opened.").into() } else { format!("{}.", texto_do_erro(&e)) }),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn so_imagem_tem_previa() {
        let faz = |n: &str, pasta: bool| tem_previa(&Item::novo(n.into(), pasta, 0, 0, 0, 0));
        assert!(faz("Praia.jpg", false) && faz("a.PNG", false) && faz("b.webp", false));
        assert!(!faz("Contrato.pdf", false) && !faz("nota.txt", false) && !faz("som.mp3", false) && !faz("filme.mp4", false));
        assert!(!faz("fotos.jpg", true) && !faz("foto.jpg.crdownload", false));
    }
    #[test]
    fn imagem_estragada_explica() {
        let p = std::env::temp_dir().join(format!("winshell-previa-{}.jpg", std::process::id()));
        std::fs::write(&p, b"isto nao e uma foto").unwrap();
        let r = std::thread::spawn({
            let p = p.clone();
            move || abrir(&Pedido { id: 1, caminho: p, modif: 0, lado: 64 }).err()
        });
        assert_eq!(r.join().unwrap().as_deref(), Some("Esta imagem não pôde ser aberta."));
        std::fs::remove_file(p).unwrap();
    }
}
