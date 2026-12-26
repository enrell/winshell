//! Preferências de aparência, iguais para todos os programas do winshell, e as cores que saem delas.
use super::{base::*, temas};
use crate::tela::Preferencias;

/// O que você escolhe em Ajustes › Aparência. Fica em `HKCU\Software\winshell\Aparencia`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aparencia { pub vidro: bool, pub destaque: Cor, /// Arredondamento, de 0 (reto) a 24.
    pub cantos: f32, pub movimento: bool, /// Qual dos `temas::TEMAS`. O destaque é guardado pela cor original e segue o tema.
    pub tema: usize, /// A barra some e volta quando o mouse encosta na borda.
    pub barra_esconde: bool }

impl Default for Aparencia { fn default() -> Self { Aparencia { vidro: false, destaque: AMARELO, cantos: 12.0, movimento: true, tema: 0, barra_esconde: false } } }

impl Aparencia {
    pub fn ler() -> Aparencia {
        // Só nos testes: liga o vidro sem mexer na sua preferência.
        #[cfg(debug_assertions)] if std::env::var_os("WINSHELL_VIDRO").is_some() { return Aparencia { vidro: true, ..Default::default() }; }
        let a = Aparencia::guardada(); temas::usar(a.tema); por_semaforo(crate::rolagem::mac()); a
    }
    fn guardada() -> Aparencia {
        let p = Aparencia::default(); let Some(k) = Preferencias::abrir("Aparencia") else { return p };
        let sim = |n: &str, d: bool| k.numero(n).map_or(d, |v| v != 0);
        Aparencia { vidro: sim("Vidro", p.vidro), destaque: k.numero("Destaque").map_or(p.destaque, Cor::hex), cantos: k.numero("Cantos").map_or(p.cantos, |v| (v as f32).min(24.0)), movimento: sim("Movimento", p.movimento), tema: k.numero("Tema").map_or(0, |v| v as usize).min(temas::TEMAS.len() - 1), barra_esconde: sim("BarraEsconde", p.barra_esconde) }
    }
    /// Grava e avisa todos os programas do winshell que estão abertos.
    pub fn gravar(&self) {
        let Some(k) = Preferencias::abrir("Aparencia") else { return };
        for (n, v) in [("Vidro", self.vidro as u32), ("Destaque", self.destaque.para_hex()), ("Cantos", self.cantos as u32), ("Movimento", self.movimento as u32), ("Tema", self.tema as u32), ("BarraEsconde", self.barra_esconde as u32)] { k.gravar_numero(n, v); }
        super::janela::avisar_aparencia();
    }
}

static SEMAFORO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// No jeito macOS os botões das nossas janelas são três luzes, à esquerda.
pub fn por_semaforo(sim: bool) { SEMAFORO.store(sim, std::sync::atomic::Ordering::Relaxed); }
pub fn semaforo() -> bool { SEMAFORO.load(std::sync::atomic::Ordering::Relaxed) }

/// Cores prontas para usar. Peça a cor pela função dela, nunca pelo valor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tema {
    pub ap: Aparencia, pub vidro: bool,
    /// Fundo da janela. No vidro é transparente e deixa o desfoque aparecer.
    pub fundo: Cor,
    /// Fundo de menus, dicas e diálogos: sempre opaco.
    pub solido: Cor,
    /// Campos, painéis e botões comuns.
    pub campo: Cor,
    /// Fundo de algo sob o mouse.
    pub sobre: Cor,
    /// Fundo do item atual ou de um botão ligado.
    pub ativo: Cor,
    pub borda: Cor, pub divisa: Cor, pub texto: Cor, pub fraco: Cor, pub apagado: Cor,
    pub destaque: Cor,
    /// Texto sobre a cor de destaque.
    pub no_destaque: Cor,
    pub erro: Cor,
}

impl Tema {
    /// Daqui em diante, tudo o que esta linha de execução pintar sai neste tema.
    pub fn de(ap: Aparencia) -> Tema {
        temas::usar(ap.tema); let v = ap.vidro; let b = |a: f32, solido: u32| if v { BRANCO.alfa(a) } else { Cor::hex(solido) };
        Tema { ap, vidro: v, fundo: if v { Cor::hex(0x0e0e14).alfa(0.66) } else { Cor::hex(0x131318) }, solido: Cor::hex(0x24242c), campo: b(0.12, 0x24242c), sobre: b(0.10, 0x2a2a33), ativo: b(0.20, 0x33333e), borda: Cor::hex(0x55555f), divisa: b(0.16, 0x33333e), texto: BRANCO, fraco: Cor::hex(0xcdcdd8), apagado: Cor::hex(0x8c8c9a), destaque: ap.destaque, no_destaque: ap.destaque.tinta(), erro: Cor::hex(0xff8a8e) }
    }
    /// Arredondamento na proporção escolhida: `raio(8.0)` é 8 quando os cantos estão em 12.
    pub fn raio(&self, base: f32) -> f32 { base * self.ap.cantos / 12.0 }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn contraste_dos_textos() {
        let t = Tema::de(Aparencia::default());
        for f in [t.fundo, t.campo, t.sobre, t.ativo, t.solido] { assert!(t.texto.contraste(&f) > 12.0); assert!(t.fraco.contraste(&f) > 7.0); assert!(t.erro.contraste(&f) > 4.5); }
        for (n, c) in PALETA { let t = Tema::de(Aparencia { destaque: c, ..Default::default() }); assert!(t.no_destaque.contraste(&t.destaque) > 4.5, "{n}"); }
        // Pior caso do vidro: branco puro atrás da janela.
        let v = Tema::de(Aparencia { vidro: true, ..Default::default() }); let f = BRANCO.misturar(v.fundo.alfa(1.0), v.fundo.a); assert!(v.texto.contraste(&f) > 4.5, "{}", v.texto.contraste(&f));
    }
}
