//! O que dá para fazer, pelo teclado, pelos botões ou pelo menu. Sem `unsafe`.
use crate::{
    janela::{self, Escolha},
    prefs::Repetir,
    tela::{horas, Chega, Estado, Player},
};
use std::path::PathBuf;
use winshell::ui::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Abrir,
    AbrirPasta,
    AbrirEstes(Vec<PathBuf>),
    AbrirLegenda,
    Tocar,
    /// Anda tantos segundos.
    Andar(f64),
    Comeco,
    Proximo,
    Anterior,
    Ir(usize),
    Volume(f32),
    Mudo,
    TelaCheia,
    Fila,
    PorCima,
    Encher,
    Velocidade(f64),
    Som(u32),
    Legenda(Option<usize>),
    /// Liga ou desliga a legenda, lembrando a última.
    Legendas,
    TamanhoLegenda(u8),
    Atraso(f64),
    /// Abre outra vez, depois de um erro que pode ter passado.
    DeNovo,
    Quadro(bool),
    Repetir,
    Embaralhar,
    Seguir,
    Mostrar,
    AbrirCom,
    Parar,
    Esquecer,
}
pub const VELOCIDADES: [f64; 8] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];
pub fn nome_velocidade(v: f64) -> String {
    format!("{}×", winshell::idioma::decimal(v))
}

impl Player {
    pub fn fazer(&mut self, q: &mut Quadro, a: Acao) {
        let agora = q.agora;
        // Ainda não há nada para tocar, avançar ou pausar.
        let pronto = matches!(self.estado, Estado::Pronto | Estado::Acabou);
        match a {
            Acao::Abrir => self.escolher(q, Escolha::Arquivos),
            Acao::AbrirPasta => self.escolher(q, Escolha::Pasta),
            Acao::AbrirLegenda => self.escolher(q, Escolha::Legenda),
            Acao::AbrirEstes(v) => self.abrir(q, v),
            Acao::Tocar if self.estado == Estado::Acabou => self.fazer(q, Acao::Comeco),
            Acao::Tocar if pronto => {
                let toca = !self.tocando();
                if let Some(m) = &self.motor {
                    m.tocar(toca);
                }
                self.ecoar(agora, if toca { ic::TOCAR } else { ic::PAUSAR }, if toca { t!("Playing") } else { t!("Paused") }.into(), None);
                if !toca {
                    self.guardar();
                }
            }
            // Ainda abrindo: vale para quando abrir.
            Acao::Tocar => self.quer_tocar = !self.quer_tocar,
            Acao::Andar(d) if pronto => {
                let (t, icone) = ((self.posicao() + d).clamp(0.0, self.duracao().unwrap_or(f64::MAX)), if d < 0.0 { ic::VOLTAR_10 } else { ic::AVANCAR_10 });
                if !self.pular(t) {
                    return self.ecoar(agora, icone, t!("Can't skip in this file").into(), None);
                }
                match self.duracao() {
                    Some(dura) => self.ecoar(agora, icone, format!("{} / {}", horas(t), horas(dura)), Some((t / dura.max(0.1)) as f32)),
                    None => self.ecoar(agora, icone, horas(t), None),
                }
            }
            Acao::Andar(_) => {}
            Acao::Comeco if pronto => {
                self.recado = None;
                if !self.pular(0.0) {
                    return self.do_comeco(q);
                }
                if let Some(m) = &self.motor {
                    m.tocar(true);
                }
            }
            Acao::Comeco => {}
            Acao::DeNovo => self.de_novo(q),
            Acao::Proximo => match self.proximo() {
                Some(i) => self.ir_para(q, i),
                None => self.ecoar(agora, ic::PROXIMA, t!("This is the last one").into(), None),
            },
            // Como em todo tocador: no meio, volta ao começo; no começo, vai para o anterior.
            Acao::Anterior => match self.fila.vizinho(-1).filter(|_| self.posicao() < 4.0 || !pronto) {
                Some(i) => self.ir_para(q, i),
                None => self.fazer(q, Acao::Comeco),
            },
            Acao::Ir(i) => self.ir_para(q, i),
            Acao::Volume(v) => {
                self.prefs.volume = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
                self.prefs.mudo = false;
                self.som();
                self.ecoar(agora, ic::SOM, format!("{:.0}%", self.prefs.volume * 100.0), Some(self.prefs.volume));
            }
            Acao::Mudo => {
                self.prefs.mudo = !self.prefs.mudo;
                self.som();
                let m = self.prefs.mudo;
                self.ecoar(agora, if m { ic::MUDO } else { ic::SOM }, if m { t!("Muted") } else { t!("Sound on") }.into(), None);
            }
            Acao::TelaCheia => {
                let sim = !self.cheia;
                q.depois("tela cheia", move |p| p.tela_cheia(sim));
            }
            Acao::Fila => self.ver_fila = !self.ver_fila,
            Acao::PorCima => {
                self.por_cima = !self.por_cima;
                let sim = self.por_cima;
                q.depois("sempre por cima", move |p| janela::por_cima(p.h, sim));
                self.ecoar(agora, ic::FIXAR, if sim { t!("Always on top") } else { t!("No longer on top") }.into(), None);
            }
            Acao::Encher => {
                self.encher = !self.encher;
                self.ecoar(agora, ic::TELA_CHEIA, if self.encher { t!("Fill the window") } else { t!("Whole picture") }.into(), None);
            }
            Acao::Velocidade(v) => {
                self.velocidade = v;
                self.som();
                self.ecoar(agora, ic::RELOGIO, nome_velocidade(v), None);
            }
            Acao::Som(i) => {
                if let Some(m) = &self.motor {
                    m.escolher(i);
                    self.faixa = Some(i);
                }
            }
            Acao::Legenda(i) => {
                (self.legenda, self.escolheu) = (i, true);
                self.prefs.legendas = i.is_some();
                let nome = i.and_then(|i| self.legendas.get(i).map(|_| self.nome_da_legenda(i)));
                self.ecoar(agora, ic::LEGENDA, nome.unwrap_or_else(|| t!("Subtitles off").into()), None);
            }
            Acao::Legendas if self.legendas.is_empty() => self.ecoar(agora, ic::LEGENDA, t!("No subtitles here").into(), None),
            Acao::Legendas => {
                // Uma de cada vez, e depois nenhuma.
                let i = self.legenda.map_or(0, |i| i + 1);
                self.fazer(q, Acao::Legenda((i < self.legendas.len()).then_some(i)));
            }
            Acao::TamanhoLegenda(n) => self.prefs.tamanho = n.min(2),
            Acao::Atraso(d) => {
                self.atraso = if d == 0.0 { 0.0 } else { ((self.atraso + d) * 10.0).round() / 10.0 };
                let s = winshell::idioma::decimal(format!("{:+.1}", self.atraso));
                self.ecoar(agora, ic::LEGENDA, tf!("Subtitles {tempo} s", tempo = s), None);
            }
            Acao::Quadro(adiante) if pronto && self.video() => {
                if let Some(m) = &self.motor {
                    m.passo(adiante);
                }
                q.animar();
            }
            Acao::Quadro(_) => {}
            Acao::Repetir => {
                self.prefs.repetir = match self.prefs.repetir {
                    Repetir::Nao => Repetir::Tudo,
                    Repetir::Tudo => Repetir::Um,
                    Repetir::Um => Repetir::Nao,
                };
                self.contar_ao_windows();
            }
            Acao::Embaralhar => self.fila.embaralhar(),
            Acao::Seguir => self.prefs.seguir = !self.prefs.seguir,
            Acao::Mostrar => {
                if let Some(c) = self.fila.qual().cloned() {
                    q.depois("mostrar na pasta", move |_| janela::mostrar_na_pasta(&c));
                }
            }
            Acao::AbrirCom => {
                if let Some(c) = self.fila.qual().cloned() {
                    q.depois("abrir com", move |p| janela::abrir_com(p.h, &c));
                }
            }
            Acao::Parar => self.parar(),
            Acao::Esquecer => {
                self.lembra.esquecer();
                self.recentes = Some(vec![]);
                if !self.teste {
                    let l = self.lembra.clone();
                    std::thread::spawn(move || l.gravar());
                }
            }
        }
    }
    /// `false`: neste arquivo não dá.
    pub fn pular(&mut self, t: f64) -> bool {
        let Some(m) = &mut self.motor else { return false };
        if !m.ir(t, false) {
            return false;
        }
        if self.estado == Estado::Acabou {
            self.estado = Estado::Pronto;
            m.tocar(true);
        }
        true
    }
    fn escolher(&mut self, q: &mut Quadro, o_que: Escolha) {
        let (tx, de) = (self.tx.clone(), self.fila.qual().and_then(|p| p.parent()).map(PathBuf::from));
        q.depois("escolher", move |p| {
            let v = janela::escolher(p.h, o_que, de.as_deref());
            // Uma legenda chega como arquivo solto: quem recebe vê pela extensão.
            if !v.is_empty() {
                let _ = tx.send(Chega::Pedidos(v));
                p.redesenhar();
            }
        });
    }
    pub fn nome_da_legenda(&self, i: usize) -> String {
        let Some(l) = self.legendas.get(i) else { return String::new() };
        let n = match (janela::nome_da_lingua(&l.lingua), l.nome.as_str()) {
            (a, "") => a,
            (a, b) if a.is_empty() || b.to_lowercase().contains(&a.to_lowercase()) => b.to_string(),
            (a, b) => format!("{a} ({b})"),
        };
        if n.is_empty() {
            tf!("Subtitles {numero}", numero = i + 1)
        } else {
            n
        }
    }

    pub fn teclado(&mut self, q: &mut Quadro) {
        const N: Mods = Mods::NADA;
        const S: Mods = Mods::SHIFT;
        const C: Mods = Mods::CTRL;
        // Andando pelos botões com o Tab, espaço e setas são deles.
        let livre = !q.foco_visivel();
        let video = self.video();
        let (v, vel) = (self.prefs.volume, self.velocidade);
        let passa = |d: isize| {
            let i = VELOCIDADES.iter().position(|x| *x >= vel - 0.001).unwrap_or(2);
            VELOCIDADES[i.saturating_add_signed(d).min(VELOCIDADES.len() - 1)]
        };
        if q.tecla(Tecla::ESC, N) {
            if self.cheia {
                q.depois("tela cheia", |p| p.tela_cheia(false));
            } else if self.ver_fila {
                self.ver_fila = false;
            }
            return;
        }
        if q.tecla(Tecla::de('O'), C) {
            return self.fazer(q, Acao::Abrir);
        }
        if q.tecla(Tecla::de('O'), Mods::CTRL_SHIFT) {
            return self.fazer(q, Acao::AbrirPasta);
        }
        if q.tecla(Tecla::f(11), N) || q.tecla(Tecla::de('F'), N) || q.tecla(Tecla::ENTER, Mods::ALT) {
            return self.fazer(q, Acao::TelaCheia);
        }
        if q.tecla(Tecla::de('T'), N) {
            return self.fazer(q, Acao::PorCima);
        }
        if self.estado == Estado::Vazio {
            return;
        }
        const VIRGULA: Tecla = Tecla(188);
        const PONTO: Tecla = Tecla(190);
        const ABRE: Tecla = Tecla(219);
        const FECHA: Tecla = Tecla(221);
        let lista: [(Tecla, Mods, bool, Acao); 29] = [
            (Tecla::ESPACO, N, livre, Acao::Tocar),
            (Tecla::de('K'), N, true, Acao::Tocar),
            (Tecla::ESQ, N, livre, Acao::Andar(-5.0)),
            (Tecla::DIR, N, livre, Acao::Andar(5.0)),
            (Tecla::ESQ, C, true, Acao::Andar(-60.0)),
            (Tecla::DIR, C, true, Acao::Andar(60.0)),
            (Tecla::de('J'), N, true, Acao::Andar(-10.0)),
            (Tecla::de('L'), N, true, Acao::Andar(10.0)),
            (Tecla::CIMA, N, livre, Acao::Volume(v + 0.05)),
            (Tecla::BAIXO, N, livre, Acao::Volume(v - 0.05)),
            (Tecla::de('M'), N, true, Acao::Mudo),
            (Tecla::INICIO, N, true, Acao::Comeco),
            (Tecla::de('N'), N, true, Acao::Proximo),
            (Tecla::PGDN, N, true, Acao::Proximo),
            (Tecla::de('P'), N, true, Acao::Anterior),
            (Tecla::PGUP, N, true, Acao::Anterior),
            (Tecla::de('Q'), N, true, Acao::Fila),
            (Tecla::de('Z'), N, video, Acao::Encher),
            (VIRGULA, N, true, Acao::Quadro(false)),
            (PONTO, N, true, Acao::Quadro(true)),
            (ABRE, N, true, Acao::Velocidade(passa(-1))),
            (FECHA, N, true, Acao::Velocidade(passa(1))),
            (Tecla::APAGA, N, true, Acao::Velocidade(1.0)),
            (Tecla::de('S'), N, video, Acao::Legendas),
            (Tecla::de('C'), N, video, Acao::Legendas),
            (Tecla::de('G'), N, video && self.legenda.is_some(), Acao::Atraso(-0.1)),
            (Tecla::de('H'), N, video && self.legenda.is_some(), Acao::Atraso(0.1)),
            (Tecla::de('R'), N, true, Acao::Repetir),
            (Tecla::de('N'), S, true, Acao::Proximo),
        ];
        for (t, m, vale, a) in lista {
            if vale && q.tecla(t, m) {
                return self.fazer(q, a);
            }
        }
        // De 0 a 9: a parte do arquivo, em décimos.
        for n in 0..10u8 {
            if q.tecla(Tecla::de((b'0' + n) as char), N) {
                let d = self.duracao().map_or(0.0, |dura| dura * n as f64 / 10.0 - self.posicao());
                return self.fazer(q, Acao::Andar(d));
            }
        }
    }

    /// O menu do botão direito e dos três pontos.
    pub fn menu_geral(&self) -> Vec<ItemMenu<Acao>> {
        let i = |n: &str, a: Acao| ItemMenu::novo(n, a);
        let mut v = vec![];
        if self.video() {
            v.push(ItemMenu::com_sub(t!("Subtitles"), self.menu_legendas()).icone(ic::LEGENDA));
        }
        let faixas = self.motor.as_ref().map(|m| m.faixas()).unwrap_or_default();
        if faixas.len() > 1 {
            let nome = |k: usize, f: &crate::motor::Faixa| match (janela::nome_da_lingua(&f.lingua), f.nome.as_str()) {
                (a, "") if a.is_empty() => tf!("Track {numero}", numero = k + 1),
                (a, "") => a,
                (a, b) if a.is_empty() => b.to_string(),
                (a, b) => format!("{a} ({b})"),
            };
            v.push(ItemMenu::com_sub(t!("Audio"), faixas.iter().enumerate().map(|(k, f)| i(&nome(k, f), Acao::Som(f.indice)).marcado(f.ligada).apagado(self.surdas.contains(&f.indice))).collect()).icone(ic::SOM));
        }
        v.push(ItemMenu::com_sub(t!("Speed"), self.menu_velocidade()).icone(ic::RELOGIO));
        if self.video() {
            v.push(i(t!("Fill the window"), Acao::Encher).atalho("Z").marcado(self.encher));
        }
        v.push(i(t!("Always on top"), Acao::PorCima).atalho("T").marcado(self.por_cima));
        v.push(ItemMenu::separador());
        v.push(i(t!("Open…"), Acao::Abrir).atalho("Ctrl+O").icone(ic::PASTA));
        v.push(i(t!("Open folder…"), Acao::AbrirPasta));
        v.push(i(t!("Show in folder"), Acao::Mostrar));
        v.push(i(t!("Open with…"), Acao::AbrirCom).icone(ic::ABRIR_FORA));
        v.push(ItemMenu::separador());
        v.push(i(t!("Close this file"), Acao::Parar).icone(ic::FECHAR));
        v
    }
    pub fn menu_velocidade(&self) -> Vec<ItemMenu<Acao>> {
        VELOCIDADES.iter().map(|v| ItemMenu::novo(nome_velocidade(*v), Acao::Velocidade(*v)).marcado((*v - self.velocidade).abs() < 0.01)).collect()
    }
    pub fn menu_legendas(&self) -> Vec<ItemMenu<Acao>> {
        let mut v: Vec<_> = (0..self.legendas.len()).map(|i| ItemMenu::novo(self.nome_da_legenda(i), Acao::Legenda(Some(i))).marcado(self.legenda == Some(i))).collect();
        if !v.is_empty() {
            v.insert(0, ItemMenu::novo(t!("Off"), Acao::Legenda(None)).marcado(self.legenda.is_none()));
            v.push(ItemMenu::separador());
        }
        v.push(ItemMenu::novo(t!("Open subtitles…"), Acao::AbrirLegenda).icone(ic::PASTA));
        if self.legenda.is_some() {
            let tam = [t!("Small"), t!("Medium"), t!("Large")];
            v.push(ItemMenu::com_sub(t!("Text size"), (0..3).map(|i| ItemMenu::novo(tam[i], Acao::TamanhoLegenda(i as u8)).marcado(self.prefs.tamanho as usize == i)).collect()));
            v.push(ItemMenu::com_sub(
                t!("Timing"),
                vec![
                    ItemMenu::novo(t!("Show sooner"), Acao::Atraso(-0.1)).atalho("G"),
                    ItemMenu::novo(t!("Show later"), Acao::Atraso(0.1)).atalho("H"),
                    ItemMenu::novo(t!("Reset"), Acao::Atraso(0.0)).apagado(self.atraso == 0.0),
                ],
            ));
        }
        v
    }
}
