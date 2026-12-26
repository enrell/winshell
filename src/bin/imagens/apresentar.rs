//! Apresentação: uma foto se dissolve na outra, na ordem da pasta ou sorteada. Sem `unsafe`.
use winshell::ui::{quadro::{Mods, Papel, Tecla}, *};

use crate::{acoes::{acordado, minimizada}, comandos::Acao, pecinhas::*, visor::{Modo, Visor}};

pub const INTERVALOS: [u32; 7] = [2, 3, 5, 8, 15, 30, 60];

#[derive(Default)]
pub struct Apresentacao { pub pausada: bool, /// Hora de trocar; 0 é "ainda não contando".
    vence: f64, era_cheia: bool, /// O computador está proibido de dormir.
    vigia: bool, /// Ordem sorteada e onde se está nela.
    ordem: Vec<usize>, em: usize, pub menu: Option<Menu<u32>> }

/// Uma ordem com todas as fotos, cada uma uma vez, começando pela atual.
fn sortear(n: usize, primeira: usize, mut semente: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    let mut dado = |ate: usize| { semente ^= semente << 13; semente ^= semente >> 7; semente ^= semente << 17; (semente % ate as u64) as usize };
    for i in (1..n).rev() { v.swap(i, dado(i + 1)); }
    if let Some(p) = v.iter().position(|x| *x == primeira) { v.swap(0, p); }
    v
}

impl Visor {
    pub fn comecar_apresentacao(&mut self, q: &mut Quadro) {
        if self.fotos.is_empty() { return; }
        self.sair_dos_modos();
        self.info = false;
        self.modo = Modo::Apresentar;
        self.por_suave(true);
        self.vista.ajustar();
        self.apres = Apresentacao { era_cheia: self.em_tela_cheia, ..Default::default() };
        self.sorteio();
        self.por_tela_cheia(q, true);
        self.esconder_controles();
    }
    pub fn terminar_apresentacao(&mut self, q: &mut Quadro) {
        let era = self.apres.era_cheia;
        self.sair_dos_modos();
        self.apres.menu = None;
        self.por_tela_cheia(q, era);
    }
    fn sorteio(&mut self) {
        let n = self.fotos.len();
        self.apres.ordem = if self.prefs.aleatoria {
            sortear(n, self.atual, (self.agora * 1e6) as u64 ^ (std::process::id() as u64) << 32 | 1)
        } else {
            vec![]
        };
        self.apres.em = 0;
    }
    /// A foto que vem `d` depois, na ordem em uso.
    pub fn na_ordem(&self, d: isize) -> usize {
        let n = self.fotos.len().max(1) as isize;
        if self.apres.ordem.len() as isize == n {
            self.apres.ordem[(self.apres.em as isize + d).rem_euclid(n) as usize]
        } else {
            (self.atual as isize + d).rem_euclid(n) as usize
        }
    }
    fn passar(&mut self, d: isize) {
        let i = self.na_ordem(d);
        let n = self.fotos.len();
        if self.apres.ordem.len() == n { self.apres.em = (self.apres.em as isize + d).rem_euclid(n.max(1) as isize) as usize; }
        self.ir(i);
        self.apres.vence = 0.0;
    }
    /// Troca quando chega a hora, mas só se a próxima já estiver pronta: nunca aparece uma foto pela metade.
    pub fn avancar_apresentacao(&mut self, q: &mut Quadro) {
        if self.modo != Modo::Apresentar { return; }
        if self.fotos.is_empty() { return self.terminar_apresentacao(q); }
        // Pausada ou minimizada, o computador pode dormir como sempre.
        let some = minimizada(q.punho.h);
        let vigia = !self.apres.pausada && !some;
        if vigia != self.apres.vigia { self.apres.vigia = vigia; q.depois(if vigia { "não dormir" } else { "pode dormir" }, move |_| acordado(vigia)); }
        if self.prefs.aleatoria != (
            self.apres.ordem.len() == self.fotos.len()
        ) || self.prefs.aleatoria && self.apres.ordem.get(self.apres.em) != Some(&self.atual) { self.sorteio(); }
        if some || self.apres.pausada || self.fotos.len() < 2 || !self.chegou() || q.evento().is_some() { return; }
        // Uma foto que não abre passa depressa.
        let espera = if self.falha().is_some() { 1.0 } else { self.prefs.intervalo as f64 };
        if self.apres.vence == 0.0 { self.apres.vence = self.agora + espera; }
        let falta = self.apres.vence - self.agora;
        if falta > 0.0 { q.acordar_em(falta); } else if self.pronta_ou_falhou(self.na_ordem(1)) { self.passar(1); q.animar(); }
    }
    fn mudar_intervalo(&mut self, s: u32) { self.prefs.intervalo = s; self.prefs.gravar_simples(); self.apres.vence = 0.0; }
    pub fn atalhos_da_apresentacao(&mut self, q: &mut Quadro) {
        const N: Mods = Mods::NADA;
        if self.apres.menu.is_some() { return; }
        if q.tecla(Tecla::ESPACO, N) { self.apres.pausada = !self.apres.pausada; self.apres.vence = 0.0; }
        else if q.tecla(Tecla::DIR, N) || q.tecla(Tecla::PGDN, N) {
            self.passar(1);
        } else if q.tecla(Tecla::ESQ, N) || q.tecla(Tecla::PGUP, N) {
            self.passar(-1);
        }
        else if q.tecla(Tecla::f(5), N) { self.terminar_apresentacao(q); }
        else if q.tecla(Tecla::f(11), N) { self.fazer(q, Acao::TelaCheia); }
        else if q.tecla(Tecla::de('F'), N) { self.fazer(q, Acao::Favoritar); }
        else if q.tecla(Tecla::de('S'), N) { self.alternar_sorteio(); }
        else { return; }
        q.animar();
    }
    fn alternar_sorteio(&mut self) { self.prefs.aleatoria = !self.prefs.aleatoria; self.prefs.gravar_simples(); self.sorteio(); }

    pub fn apresentacao(&mut self, q: &mut Quadro, livre: Ret, v: f32) {
        self.sobre_controles = false;
        if !self.em_tela_cheia { q.titulo(ret(livre.x, livre.y, livre.l, 40.0)); }
        if v > 0.01 {
            let sair = largura_do_botao(q, t!("Leave slideshow")) + 8.0;
            let tempo = format!("{} s", self.prefs.intervalo);
            let l = 4.0 + 44.0 * 3.0 + 64.0 + 44.0 + 6.0 + sair + 4.0;
            let r = ret(livre.meio().0 - l / 2.0, livre.base() - 20.0 - 52.0 + 24.0 * (1.0 - v), l, 52.0);
            if q.rato().is_some_and(|p| r.contem(p)) { self.sobre_controles = true; }
            if v < 0.99 { q.d.camada(r, 0.0, v); }
            capsula_presa(q, "apresentação", r, 14.0);
            let mut d = r.recuar(4.0);
            let p = Visual { tam: 19.0, ..Default::default() };
            if botao(q, id("ap anterior"), d.esq(44.0), ic::ANTERIOR, t!("Previous"), p).clicou { self.passar(-1); }
            let (i, n) = if self.apres.pausada { (ic::TOCAR, t!("Continue")) } else { (ic::PAUSAR, t!("Pause")) };
            if botao(q, id("ap pausar"), d.esq(44.0), i, n, p).clicou { self.apres.pausada = !self.apres.pausada; self.apres.vence = 0.0; }
            if botao(q, id("ap próxima"), d.esq(44.0), ic::PROXIMA, t!("Next"), p).clicou { self.passar(1); }
            let t = d.esq(64.0);
            let s = q.tocar(id("ap tempo"), t, Papel::Botao, &tf!("Time per photo: {tempo}", tempo));
            let g = q.liga(id("ap tempo g"), s.sobre, FIRME);
            q.d.caixa(t, q.t.raio(12.0), Cor::hex(0x33333e).alfa(g));
            q.d.texto(t, &tempo, &Estilo::novo(14.0).forte().centro(), BRANCO);
            q.marca_foco(&s, 12.0);
            q.dica(&s, t!("Time per photo"));
            if s.clicou {
                let atual = self.prefs.intervalo;
                self.apres.menu = Some(Menu::de_botao(
                    INTERVALOS.iter().map(
                        |i| ItemMenu::novo(if *i == 60 { t!("1 minute").to_string() } else { tf!("{i} seconds", i) }, *i).marcado(*i == atual)
                    ).collect(),
                    t
                ));
            }
            let sorteada = self.prefs.aleatoria;
            if botao(
                q, id("ap sorteio"), d.esq(44.0), EMBARALHAR, if sorteada { t!("In folder order") } else { t!("In random order") },
                Visual { ligado: sorteada, ..p }
            ).clicou {
                self.alternar_sorteio();
            }
            d.esq(6.0);
            if botao_texto(q, id("ap sair"), d, t!("Leave slideshow"), false) { self.terminar_apresentacao(q); }
            if v < 0.99 { q.d.fim_camada(); }
        }
        let mut m = self.apres.menu.take();
        if let Some(s) = q.menu(&mut m) { self.mudar_intervalo(s); }
        self.apres.menu = m;
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn sorteio_mostra_todas_uma_vez() {
        for s in 1..40u64 {
            let v = sortear(50, 7, s * 7919);
            assert_eq!(v[0], 7);
            let mut o = v.clone();
            o.sort();
            assert_eq!(o, (0..50).collect::<Vec<_>>());
        }
        assert_ne!(sortear(50, 0, 99), sortear(50, 0, 12345)); assert_eq!(sortear(1, 0, 5), [0]); assert!(sortear(0, 0, 5).is_empty());
    }
}
