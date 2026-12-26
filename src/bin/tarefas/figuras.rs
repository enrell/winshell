//! Ícones dos programas, lidos fora da janela e guardados prontos para desenhar.
use crate::motor::Motor;
use std::collections::HashMap;
use winshell::ui::*;

#[derive(Default)]
struct Guardada {
    p: Option<Pixels>,
    i: Option<Imagem>,
}
#[derive(Default)]
pub struct Figuras(HashMap<String, Guardada>);
impl Figuras {
    pub fn chegou(&mut self, chave: String, p: Option<Pixels>) {
        self.0.insert(chave, Guardada { p, i: None });
    }
    /// A placa de vídeo mudou: as imagens prontas não valem mais, os pixels sim.
    pub fn refazer(&mut self) {
        for g in self.0.values_mut() {
            g.i = None;
        }
    }
    /// Enquanto não chega, ou se não existe, devolve `false`.
    pub fn icone(&mut self, q: &Quadro, m: Option<&Motor>, caminho: &str, r: Ret) -> bool {
        if caminho.is_empty() {
            return false;
        }
        if self.0.len() > 600 {
            self.0.clear();
        }
        let Some(g) = self.0.get_mut(caminho) else {
            self.0.insert(caminho.into(), Guardada::default());
            if let Some(m) = m {
                m.ler_figura(caminho);
            }
            return false;
        };
        let Some(p) = &g.p else { return false };
        for _ in 0..2 {
            if g.i.is_none() {
                g.i = p.para_tela().ok();
            }
            let Some(i) = &g.i else { return false };
            if q.d.imagem(i, r, Ajuste::Caber, 0.0, 1.0) {
                return true;
            }
            g.i = None;
        }
        false
    }
}
