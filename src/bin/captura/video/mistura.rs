//! O som do PC e o do microfone numa linha do tempo só, contada em amostras desde o começo do vídeo. O que não chegou é silêncio: o
//! Windows não manda nada do som do PC enquanto nada toca. Só contas.
use std::collections::VecDeque;

pub const HZ: u32 = 48_000;
/// Dois canais, um depois do outro.
const CANAIS: usize = 2;
/// Diferença que ainda é só o relógio do aparelho: o pacote continua colado no anterior, sem estalo.
const FOLGA: u64 = HZ as u64 / 50;

/// Onde cada pacote de um aparelho entra na linha do tempo.
#[derive(Default)]
pub struct Faixa {
    proximo: Option<u64>,
}
impl Faixa {
    /// `pelo_relogio`: a amostra em que o pacote começou, segundo o relógio do PC. `n`: quantas amostras ele tem.
    pub fn lugar(&mut self, pelo_relogio: u64, n: u64) -> u64 {
        let em = match self.proximo {
            Some(p) if p.abs_diff(pelo_relogio) <= FOLGA => p,
            _ => pelo_relogio,
        };
        self.proximo = Some(em + n);
        em
    }
}

#[derive(Default)]
pub struct Mistura {
    /// A primeira amostra que ainda não foi entregue.
    inicio: u64,
    v: VecDeque<f32>,
}
impl Mistura {
    /// Soma um pacote (esquerda, direita, esquerda...) a partir da amostra `em`. O que já foi entregue é descartado.
    pub fn somar(&mut self, em: u64, s: &[f32]) {
        let pular = (self.inicio.saturating_sub(em) as usize).saturating_mul(CANAIS).min(s.len());
        let s = &s[pular..];
        if s.is_empty() {
            return;
        }
        let de = (em.max(self.inicio) - self.inicio) as usize * CANAIS;
        // Um salto absurdo no relógio não pode pedir gigabytes: um minuto à frente já é erro.
        if de > (HZ as usize) * 60 * CANAIS {
            return;
        }
        if self.v.len() < de + s.len() {
            self.v.resize(de + s.len(), 0.0);
        }
        for (i, x) in s.iter().enumerate() {
            self.v[de + i] += x;
        }
    }
    /// Entrega tudo até a amostra `ate` (sem ela), em 16 bits, com o excesso aparado.
    pub fn tirar(&mut self, ate: u64) -> Vec<i16> {
        let n = ate.saturating_sub(self.inicio) as usize * CANAIS;
        let tem = n.min(self.v.len());
        let mut saida: Vec<i16> = self.v.drain(..tem).map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        saida.resize(n, 0);
        self.inicio += (n / CANAIS) as u64;
        saida
    }
    pub fn entregue(&self) -> u64 {
        self.inicio
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_os_dois_e_completa_com_silencio() {
        let mut m = Mistura::default();
        m.somar(2, &[0.5, -0.5, 0.25, -0.25]);
        m.somar(3, &[0.25, -0.25]);
        let s = m.tirar(6);
        let meio = (0.5f32 * 32767.0) as i16;
        assert_eq!(s, [0, 0, 0, 0, meio, -meio, meio, -meio, 0, 0, 0, 0]);
        assert_eq!(m.entregue(), 6);
    }
    #[test]
    fn o_que_chega_tarde_entra_so_no_que_falta() {
        let mut m = Mistura::default();
        assert_eq!(m.tirar(4).len(), 8);
        // Metade do pacote é de antes do que já saiu.
        m.somar(3, &[1.0, 1.0, 1.0, 1.0]);
        assert_eq!(m.tirar(5), [32767, 32767]);
        // Um pacote inteiro atrasado some.
        m.somar(0, &[1.0, 1.0]);
        assert_eq!(m.tirar(6), [0, 0]);
    }
    #[test]
    fn apara_o_excesso_em_vez_de_dar_a_volta() {
        let mut m = Mistura::default();
        m.somar(0, &[0.9, -0.9]);
        m.somar(0, &[0.9, -0.9]);
        assert_eq!(m.tirar(1), [32767, -32767]);
    }
    #[test]
    fn um_salto_do_relogio_nao_pede_memoria_sem_fim() {
        let mut m = Mistura::default();
        m.somar(u64::MAX / 4, &[1.0, 1.0]);
        assert!(m.v.is_empty());
        assert_eq!(m.tirar(1), [0, 0]);
    }
    #[test]
    fn pacotes_seguidos_ficam_colados() {
        let mut f = Faixa::default();
        assert_eq!(f.lugar(100, 480), 100);
        // O relógio tremeu alguns milissegundos: continua colado.
        assert_eq!(f.lugar(100 + 480 + 40, 480), 580);
        assert_eq!(f.lugar(1060 - 30, 480), 1060);
        // Um intervalo de verdade (nada tocando) vale o relógio.
        assert_eq!(f.lugar(96_000, 480), 96_000);
        assert_eq!(f.lugar(96_480, 480), 96_480);
    }
}
