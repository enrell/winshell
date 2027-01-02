//! Toca um GIF animado na janela: mostra cada quadro na hora certa e deixa pausar e andar um por um. Sem `unsafe`.
use std::{path::Path, sync::{mpsc::{channel, Receiver}, Arc}};
use winshell::ui::{Avisador, Imagem, Pixels, Quadro};

use crate::{gif::{Animador, Aviso}, ler::Falha};

pub struct Tocador {
    pub chave: u64,
    pede: Animador,
    chega: Receiver<(u64, Aviso)>,
    /// Quantos quadros a animação tem.
    pub n: u32,
    vezes: u32,
    voltas: u32,
    /// Quadro na tela.
    pub em: u32,
    pub tocando: bool,
    /// Quadro pedido para aparecer assim que chegar.
    quer: Option<u32>,
    pub img: Option<Imagem>,
    /// Os pixels do quadro na tela: servem para copiar, editar e salvar só este quadro.
    pub px: Option<Arc<Pixels>>,
    proximo: Option<(u32, Arc<Pixels>, u32)>,
    vence: f64,
    pub falhou: Option<Falha>,
}

impl Tocador {
    pub fn novo(p: &Path, chave: u64, av: Avisador, toca: bool) -> Tocador {
        let (tx, chega) = channel();
        let pede = Animador::novo(p, chave, tx, move || av.avisar());
        Tocador {
            chave, pede, chega, n: 0, vezes: 0, voltas: 0, em: 0, tocando: toca, quer: Some(0), img: None, px: None, proximo: None, vence: 0.0,
            falhou: None
        }
    }
    fn por(&mut self, k: u32, px: Arc<Pixels>, atraso: u32, agora: f64) {
        if let Ok(i) = px.para_tela() { self.img = Some(i); }
        self.px = Some(px);
        self.em = k;
        self.quer = None;
        // Conta a partir da hora marcada, não da hora em que deu para desenhar: assim o ritmo não atrasa aos poucos.
        let base = if agora - self.vence < 0.25 && self.vence > 0.0 { self.vence } else { agora };
        self.vence = base + atraso as f64 / 1000.0;
        self.adiantar();
    }
    fn seguinte(&self) -> u32 { (self.em + 1) % self.n.max(1) }
    fn adiantar(&mut self) {
        if self.tocando && self.n > 1 && self.proximo.as_ref().is_none_or(|p| p.0 != self.seguinte()) { self.proximo = None; self.pede.pedir(self.seguinte()); }
    }

    /// Recebe o que chegou e troca o quadro se for a hora. Chame a cada quadro da janela.
    pub fn passo(&mut self, q: &mut Quadro) {
        let agora = q.agora;
        while let Ok((_, a)) = self.chega.try_recv() {
            match a {
                Aviso::Comeca { quadros, vezes } => { self.n = quadros; self.vezes = vezes; self.pede.pedir(0); }
                Aviso::Quadro { n, px, atraso } => if self.quer == Some(n) {
                    self.por(n, px, atraso, agora);
                } else if n == self.seguinte() {
                    self.proximo = Some((n, px, atraso));
                },
                Aviso::Falhou(f) => { self.falhou = Some(f); self.tocando = false; }
            }
        }
        if !self.tocando || self.quer.is_some() { return; }
        if agora >= self.vence {
            if self.em + 1 == self.n && self.vezes > 0 && self.voltas + 1 >= self.vezes { self.tocando = false; return; }
            if let Some((n, px, t)) = self.proximo.take_if(|p| p.0 == (self.em + 1) % self.n.max(1)) {
                if n == 0 { self.voltas += 1; }
                self.por(n, px, t, agora);
            }
        }
        if self.proximo.is_some() { q.acordar_em(self.vence - agora); }
    }
    pub fn pausar(&mut self) { self.tocando = false; }
    pub fn alternar(&mut self, agora: f64) {
        self.tocando = !self.tocando;
        if !self.tocando { return; }
        self.vence = agora;
        // Terminou de tocar todas as vezes: começa do primeiro quadro. Parada no último, a que toca uma vez só acabaria de novo na hora.
        if self.em + 1 == self.n { (self.voltas, self.quer, self.proximo) = (0, Some(0), None); self.pede.pedir(0); } else { self.adiantar(); }
    }
    /// Pausa e anda um quadro para a frente ou para trás.
    pub fn andar(&mut self, d: i32) {
        if self.n == 0 { return; }
        self.tocando = false;
        let de = self.quer.unwrap_or(self.em) as i32;
        let k = (de + d).rem_euclid(self.n as i32) as u32;
        self.quer = Some(k);
        self.pede.pedir(k);
    }
    pub fn dispositivo_novo(&mut self) { self.img = self.px.as_ref().and_then(|p| p.para_tela().ok()); }
}
