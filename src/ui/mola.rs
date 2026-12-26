//! Movimento: cada valor animado é uma mola. Mudar o destino no meio do caminho não dá tranco.

/// Como a mola se comporta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jeito { pub rigidez: f32, pub amortecimento: f32 }
/// Passa um pouco do ponto e volta. Para ícones, botões e formas que respondem ao toque.
pub const SALTO: Jeito = Jeito { rigidez: 520.0, amortecimento: 26.0 };
/// Rápida e sem sobra. Para seleção, rolagem e cores.
pub const FIRME: Jeito = Jeito { rigidez: 900.0, amortecimento: 60.0 };
/// Para coisas grandes: painéis, páginas e imagens.
pub const LENTA: Jeito = Jeito { rigidez: 210.0, amortecimento: 25.0 };

#[derive(Clone, Copy, Debug)]
pub struct Mola { pub x: f32, pub v: f32, pub alvo: f32, pub jeito: Jeito }

impl Mola {
    pub fn parada(x: f32) -> Mola { Mola { x, v: 0.0, alvo: x, jeito: FIRME } }
    /// Avança `dt` segundos. Devolve se ainda está em movimento.
    pub fn passo(&mut self, dt: f32) -> bool {
        // Passos curtos deixam o resultado igual em telas de 60 ou 240 Hz e impedem a mola de explodir após uma pausa.
        let mut resta = dt.clamp(0.0, 0.1);
        while resta > 0.0 { let h = resta.min(1.0 / 480.0); let f = self.jeito.rigidez * (self.alvo - self.x) - self.jeito.amortecimento * self.v; self.v += f * h; self.x += self.v * h; resta -= h; }
        let perto = (self.alvo.abs() * 0.0005).max(0.0015);
        if (self.alvo - self.x).abs() < perto && self.v.abs() < perto * 40.0 { self.x = self.alvo; self.v = 0.0; false } else { true }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn corre(j: Jeito, hz: f32) -> (f32, f32) { let mut m = Mola { x: 0.0, v: 0.0, alvo: 100.0, jeito: j }; let (mut t, mut maior) = (0.0, 0.0f32); while m.passo(1.0 / hz) && t < 5.0 { t += 1.0 / hz; maior = maior.max(m.x); } (t, maior) }
    #[test] fn chegam_rapido_e_so_o_salto_passa_do_ponto() {
        for hz in [30.0, 60.0, 144.0] { let (t, m) = corre(SALTO, hz); assert!(t < 0.75 && m > 101.0 && m < 125.0, "{hz}: {t} {m}"); let (t, m) = corre(FIRME, hz); assert!(t < 0.5 && m < 100.6, "{hz}: {t} {m}"); let (t, m) = corre(LENTA, hz); assert!(t < 1.0 && m < 104.0, "{hz}: {t} {m}"); }
    }
    #[test] fn pausa_longa_nao_explode() { let mut m = Mola { x: 0.0, v: 0.0, alvo: 1.0, jeito: FIRME }; m.passo(60.0); assert!(m.x.is_finite() && m.x <= 1.1); }
}
