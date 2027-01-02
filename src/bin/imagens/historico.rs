//! Desfazer e refazer das edições de uma foto. Só dados.
use std::sync::Arc;

use crate::{edicao::Edicao, lista::Foto};

/// Passos guardados por foto.
const LIMITE: usize = 200;

/// A foto de uma edição, com a página dela.
#[derive(Clone, Debug)]
pub struct Dono { pub foto: Arc<Foto>, pub pagina: Option<u32>, /// Foi para a Lixeira, de onde ainda pode voltar.
    pub apagada: bool }

#[derive(Clone, Debug)]
pub struct Historico { passos: Vec<Edicao>, em: usize, gesto: u64, /// Uma imagem colada não tem.
    pub dono: Option<Dono> }
impl Default for Historico { fn default() -> Self { Historico { passos: vec![Edicao::default()], em: 0, gesto: 0, dono: None } } }

impl Historico {
    pub fn atual(&self) -> Edicao { self.passos[self.em] }
    /// Tem corte, cor ou tamanho por salvar. Giro sozinho não conta: é fácil refazer.
    pub fn por_salvar(&self) -> bool { let e = self.atual(); !e.nenhuma() && !e.so_giro() }
    /// Põe uma edição nova. Mudanças do mesmo `gesto` (um arraste inteiro) contam como um passo só; 0 é sempre um passo novo.
    pub fn por(&mut self, e: Edicao, gesto: u64) {
        if e == self.atual() { return; }
        self.passos.truncate(self.em + 1);
        if gesto != 0 && gesto == self.gesto && self.em > 0 {
            self.passos[self.em] = e;
        } else {
            self.passos.push(e);
            if self.passos.len() > LIMITE { self.passos.remove(0); }
        }
        self.em = self.passos.len() - 1;
        self.gesto = gesto;
    }
    pub fn pode_desfazer(&self) -> bool { self.em > 0 }
    pub fn pode_refazer(&self) -> bool { self.em + 1 < self.passos.len() }
    pub fn desfazer(&mut self) -> bool { let sim = self.pode_desfazer(); if sim { self.em -= 1; self.gesto = 0; } sim }
    pub fn refazer(&mut self) -> bool { let sim = self.pode_refazer(); if sim { self.em += 1; self.gesto = 0; } sim }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn luz(v: f32) -> Edicao { Edicao { luz: v, ..Default::default() } }
    #[test]
    fn um_arraste_e_um_passo() {
        let mut h = Historico::default(); assert!(!h.desfazer());
        for i in 1..=5 { h.por(luz(i as f32 / 10.0), 7); }
        h.por(luz(0.9), 8);
        assert!(h.desfazer());
        assert_eq!(h.atual(), luz(0.5));
        assert!(h.desfazer());
        assert!(h.atual().nenhuma() && !h.pode_desfazer());
        assert!(h.refazer()); assert_eq!(h.atual(), luz(0.5));
        // Uma mudança nova depois de desfazer joga fora o que vinha adiante, mesmo com o gesto antigo.
        h.por(luz(-0.2), 7); assert!(!h.pode_refazer()); assert!(h.desfazer()); assert_eq!(h.atual(), luz(0.5));
    }
    #[test]
    fn nao_cresce_sem_fim() {
        let mut h = Historico::default();
        for i in 0..500 { h.por(luz(i as f32), 0); }
        assert_eq!((h.passos.len(), h.atual()), (LIMITE, luz(499.0)));
    }
}
