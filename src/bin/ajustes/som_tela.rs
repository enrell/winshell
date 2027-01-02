//! Página Som: cada coluna é um volume, e o som que passa por ela aparece subindo.
use crate::{
    pecas::*,
    som::{Alvo, Aparelho, Estado as Som, Pedido},
    *,
};
use std::collections::HashMap;
use winshell::ui::*;

/// Enquanto a mão está na coluna, vale o que ela diz: o eco do Windows chega atrasado e faria a coluna tremer.
const ECO: f64 = 0.5;
#[derive(Default)]
pub struct Mesa {
    mexidas: HashMap<Alvo, (f64, f32)>,
    /// O último estado que o Windows contou enquanto a mão estava em alguma coluna: vale quando ela for solta.
    cru: Option<Som>,
    primeira: usize,
    /// A busca trouxe até aqui: a coluna geral pisca.
    pub piscar: bool,
    piscou: f64,
}
impl Mesa {
    pub fn adiantar(&mut self, d: &mut Dados, p: &Pedido, agora: f64) {
        let Some(e) = &mut d.som else { return };
        match p {
            Pedido::Volume(a, v) => {
                self.mexidas.insert(a.clone(), (agora, *v));
                por_volume(e, a, *v);
            }
            Pedido::Mudo(a, m) => match a {
                Alvo::Geral => {
                    if let Some(g) = &mut e.geral {
                        g.1 = *m;
                    }
                }
                Alvo::Entrada => {
                    if let Some(g) = &mut e.entrada {
                        g.1 = *m;
                    }
                }
                Alvo::Faixa(c) => {
                    if let Some(f) = e.faixas.iter_mut().find(|f| f.chave == *c) {
                        f.mudo = *m;
                    }
                }
            },
            Pedido::Padrao(i) => {
                for l in [&mut e.saidas, &mut e.entradas] {
                    if l.iter().any(|a| a.id == *i) {
                        for a in l.iter_mut() {
                            a.padrao = a.id == *i;
                        }
                    }
                }
            }
            Pedido::Testar(t) => e.testando = *t,
            _ => {}
        }
    }
    pub fn conciliar(&mut self, mut e: Som, agora: f64) -> Som {
        self.mexidas.retain(|_, m| agora - m.0 < ECO);
        self.cru = (!self.mexidas.is_empty()).then(|| e.clone());
        for (a, (_, v)) in &self.mexidas {
            por_volume(&mut e, a, *v);
        }
        e
    }
    /// Soltaram a coluna: o que o Windows contou nesse meio-tempo aparece. Devolve quanto falta esperar, se falta.
    pub fn assentar(&mut self, d: &mut Dados, agora: f64) -> Option<f64> {
        self.cru.as_ref()?;
        let falta = self.mexidas.values().map(|m| m.0 + ECO - agora).fold(0.0, f64::max);
        if falta > 0.0 {
            return Some(falta);
        }
        self.mexidas.clear();
        d.som = self.cru.take();
        None
    }
}
fn por_volume(e: &mut Som, a: &Alvo, v: f32) {
    match a {
        Alvo::Geral => {
            if let Some(g) = &mut e.geral {
                g.0 = v;
            }
        }
        Alvo::Entrada => {
            if let Some(g) = &mut e.entrada {
                g.0 = v;
            }
        }
        Alvo::Faixa(c) => {
            if let Some(f) = e.faixas.iter_mut().find(|f| f.chave == *c) {
                f.volume = v;
            }
        }
    }
}
/// "Fones (Realtek(R) Audio)" vira "Fones"; nomes que ficariam iguais seguem inteiros.
fn curtos(v: &[Aparelho]) -> Vec<String> {
    let c: Vec<String> = v.iter().map(|a| a.nome.split(" (").next().unwrap_or(&a.nome).trim().to_string()).collect();
    c.iter().enumerate().map(|(i, n)| if n.is_empty() || c.iter().filter(|x| *x == n).count() > 1 { v[i].nome.clone() } else { n.clone() }).collect()
}
fn por_cento(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

impl Ajustes {
    pub fn resumo_som(&self) -> String {
        let Some(e) = &self.d.som else { return String::new() };
        let Some(i) = e.saidas.iter().position(|a| a.padrao) else { return t!("No sound output").into() };
        let n = curtos(&e.saidas).swap_remove(i);
        match e.geral {
            Some((_, true)) => tf!("{n} · muted", n),
            Some((v, _)) => format!("{n} · {}%", por_cento(v)),
            None => n,
        }
    }

    pub fn palco_som(&mut self, q: &mut Quadro, r: Ret) {
        let Some(e) = self.d.som.clone() else {
            em_espera(q, r, t!("Reading the sound devices…"), TINTA);
            return;
        };
        let Some(geral) = e.geral else {
            q.d.icone_em(ic::MUDO, ret(r.x, r.y + 70.0, r.l, 80.0), 64.0, TINTA, 2.0, 1.0);
            q.d.texto(ret(r.x, r.y + 165.0, r.l, 30.0), t!("No sound output connected"), &Estilo::novo(20.0).negrito().centro(), TINTA);
            return;
        };
        let dentro = ret(r.x + 40.0, r.y + 54.0, r.l - 80.0, r.a - 72.0);
        let cabem = (((dentro.l + 16.0) / 108.0) as usize).max(2) - 1;
        let total = e.faixas.len();
        self.som.primeira = self.som.primeira.min(total.saturating_sub(cabem));
        let de = self.som.primeira;
        let n = total.min(cabem);
        // Com um aplicativo só, colunas da largura da tela inteira pareceriam blocos, não volumes.
        let lc = ((dentro.l - 16.0 * n as f32) / (n + 1) as f32).min(260.0);
        let x0 = dentro.x + (dentro.l - (lc + 16.0) * (n + 1) as f32 + 16.0) / 2.0;
        if std::mem::take(&mut self.som.piscar) {
            self.som.piscou = q.agora;
        }
        let passou = q.agora - self.som.piscou;
        if self.som.piscou > 0.0 && passou < 2.0 {
            q.acordar_em(2.02 - passou);
        }
        for i in 0..=n {
            let (alvo, nome, vol, mudo) = if i == 0 {
                (Alvo::Geral, t!("Overall").to_string(), geral.0, geral.1)
            } else {
                let f = &e.faixas[de + i - 1];
                (Alvo::Faixa(f.chave.clone()), f.nome.clone(), f.volume, f.mudo)
            };
            let c = ret(x0 + i as f32 * (lc + 16.0), dentro.y, lc, dentro.a);
            let destaque = i == 0 && self.som.piscou > 0.0 && passou < 2.0;
            self.coluna(q, c, &alvo, &nome, vol, mudo, i == 0, destaque);
        }
        if n == 0 {
            q.d.texto(
                ret(x0 + lc + 40.0, r.y, dentro.direita() - x0 - lc - 40.0, r.a),
                t!("When a program plays something, its volume shows up here."),
                &Estilo::novo(15.0).linhas(),
                TINTA,
            );
        }
        if de > 0
            && q.botao_icone_cor(
                id("faixas antes"),
                ret(r.x + 4.0, dentro.y + dentro.a / 2.0 - 34.0, 34.0, 44.0),
                ic::VOLTAR,
                t!("Other apps"),
                false,
                TINTA,
            )
            .clicou
        {
            self.som.primeira -= 1;
        }
        if de + n < total
            && q.botao_icone_cor(
                id("faixas depois"),
                ret(r.direita() - 38.0, dentro.y + dentro.a / 2.0 - 34.0, 34.0, 44.0),
                ic::AVANCAR,
                t!("Other apps"),
                false,
                TINTA,
            )
            .clicou
        {
            self.som.primeira += 1;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn coluna(&mut self, q: &mut Quadro, c: Ret, alvo: &Alvo, nome: &str, vol: f32, mudo: bool, geral: bool, pisca: bool) {
        let k = id(("coluna", alvo));
        let trilho = ret(c.x, c.y, c.l, c.a - 28.0);
        let raio = q.t.raio(10.0);
        let s = q.tocar(k, trilho, Papel::Deslizador, &tf!("Volume of {nome}", nome));
        q.estado(k, Estado::Valor(vol));
        let mut novo = None;
        if s.segura {
            if let Some((_, y)) = q.rato() {
                novo = Some(((trilho.base() - y) / trilho.a).clamp(0.0, 1.0));
            }
        }
        if s.sobre {
            q.cursor(Cursor::Altura);
            let v = q.roda(trilho).unwrap_or(0.0);
            if v != 0.0 {
                novo = Some(vol + v * 0.02);
            }
        }
        let mut calar = false;
        if s.foco {
            for (t, d) in [(Tecla::CIMA, 0.05), (Tecla::BAIXO, -0.05), (Tecla::PGUP, 0.2), (Tecla::PGDN, -0.2), (Tecla::INICIO, -1.0), (Tecla::FIM, 1.0)] {
                if q.tecla(t, Mods::NADA) {
                    novo = Some(vol + d);
                }
            }
            calar = q.tecla(Tecla::de('M'), Mods::NADA) || q.tecla(Tecla::ESPACO, Mods::NADA) || q.tecla(Tecla::ENTER, Mods::NADA);
            if calar {
                q.consumir();
            }
        }
        // O fundo é o próprio trilho; o volume enche de baixo; o som que toca agora escurece até onde chega.
        let v = q.mola(id((k, "v")), vol, if s.segura { FIRME } else { SALTO }).clamp(0.0, 1.0);
        let m = q.liga(id((k, "mudo")), mudo, FIRME);
        let g = q.liga(id((k, "g")), s.sobre || s.segura, FIRME);
        let fundo = Cor::hex(0xcc3338);
        q.d.caixa(trilho, raio, fundo.misturar(Cor::hex(0xb92a30), g));
        let cheia = if geral { AMARELO } else { BRANCO };
        let a = trilho.a * v;
        q.d.camada(trilho, raio, 1.0);
        if a > 0.5 {
            let f = ret(trilho.x, trilho.base() - a, trilho.l, a);
            q.d.caixa(f, raio.min(a / 2.0), cheia.misturar(fundo, 0.55 * m));
            let n = self.d.niveis.get(alvo).copied().unwrap_or(0.0).clamp(0.0, 1.0).sqrt() * (1.0 - m);
            let n = q.mola(id((k, "nivel")), n, FIRME).clamp(0.0, 1.0);
            if n > 0.01 {
                let h = a * n;
                q.d.ret(ret(f.x, f.base() - h, f.l, h), TINTA.alfa(0.20));
            }
        }
        q.d.fim_camada();
        if pisca {
            let p = q.mola_de(id((k, "pisca", self.som.piscou.to_bits())), 1.12, 1.0, SALTO);
            q.d.contorno(trilho.escalar(p), raio, BRANCO, 4.0);
        }
        if s.foco && self.por_teclado {
            q.d.contorno(trilho.recuar(-4.0), raio + 4.0, TINTA, 3.0);
        }
        let t = if mudo { t!("Muted").to_string() } else { por_cento(vol).to_string() };
        let e = Estilo::novo(18.0).negrito().centro();
        let lt = (q.d.largura(&t, &e) + 20.0).max(36.0);
        let ch = ret(c.meio().0 - lt / 2.0, trilho.y + 10.0, lt, 28.0);
        q.d.caixa(ch, q.t.raio(7.0), TINTA);
        q.d.texto(ch, &t, &e, BRANCO);
        // O botão de mudo pega a cor de quem está atrás dele.
        let b = ret(c.meio().0 - 20.0, trilho.base() - 46.0, 40.0, 40.0);
        let sb = q.tocar(id((k, "calar")), b, Papel::Chave, &format!("{} {nome}", if mudo { t!("Unmute") } else { t!("Mute") }));
        q.estado(sb.id, Estado::Ligado(mudo));
        let gb = q.liga(id((k, "calar g")), sb.sobre, FIRME);
        q.d.caixa(b, q.t.raio(8.0), TINTA.alfa(0.12 * gb + 0.7 * m));
        q.d.icone_em(if mudo { ic::MUDO } else { ic::SOM }, b, 20.0, TINTA.misturar(BRANCO, m), 2.2, 1.0);
        if sb.foco && self.por_teclado {
            q.d.contorno(b, q.t.raio(8.0), TINTA, 3.0);
        }
        let rotulo = ret(c.x, c.base() - 24.0, c.l, 24.0);
        q.d.texto(rotulo, nome, &Estilo::novo(15.0).forte().centro(), TINTA);
        if q.d.largura(nome, &Estilo::novo(15.0).forte()) > c.l {
            q.dica(&s, nome);
        }
        if calar || sb.clicou {
            self.pedir(Acao::Som(Pedido::Mudo(alvo.clone(), !mudo)));
        }
        if let Some(n) = novo.map(|n| n.clamp(0.0, 1.0)).filter(|n| por_cento(*n) != por_cento(vol)) {
            self.pedir(Acao::Som(Pedido::Volume(alvo.clone(), por_cento(n) as f32 / 100.0)));
            if mudo && n > vol {
                self.pedir(Acao::Som(Pedido::Mudo(alvo.clone(), false)));
            }
        }
    }

    pub fn linhas_som(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(e) = self.d.som.clone() else { return };
        self.escolher_aparelho(
            q,
            l,
            "saida",
            t!("Play through"),
            if e.saidas.is_empty() { t!("Connect a speaker, headphones or a monitor with sound") } else { t!("Changes right away, without opening another screen") },
            &e.saidas,
        );
        let usando = match e.usando.len() {
            0 => t!("No app is using it now").to_string(),
            1..=3 => tf!("In use by: {}"; e.usando.join(", ")),
            n => tf!("In use by: {} and {} more"; e.usando[..2].join(", "), n - 2),
        };
        self.escolher_aparelho(q, l, "entrada", t!("Microphone"), if e.entradas.is_empty() { t!("No microphone connected") } else { &usando }, &e.entradas);
        if let Some((v, mudo)) = e.entrada {
            let li = l.linha(q, "mic", t!("Microphone volume"), if mudo { t!("Muted: nobody hears you") } else { t!("How loud your voice comes through") }, FAIXA + 52.0);
            let b = q.botao_icone(
                id((li.id, "outra")),
                li.ctl.esq_de(40.0).centro(40.0, 40.0),
                if mudo { ic::MUDO } else { ic::MICROFONE },
                if mudo { t!("Unmute the microphone") } else { t!("Mute the microphone") },
                mudo,
            );
            if let Some(v) = l.vista() {
                v.outra = b.id;
            }
            if b.clicou {
                self.pedir(Acao::Som(Pedido::Mudo(Alvo::Entrada, !mudo)));
            }
            let f = Linha { ctl: li.ctl.dir_de(li.ctl.l - 52.0), ..li };
            if let Some(n) = l.faixa(q, &f, t!("Microphone volume"), &format!("{}%", por_cento(v)), v) {
                // Segurar a faixa parada não repete o pedido.
                if por_cento(n) != por_cento(v) {
                    self.pedir(Acao::Som(Pedido::Volume(Alvo::Entrada, por_cento(n) as f32 / 100.0)));
                }
            }
            let t = if e.testando { t!("Stop") } else { t!("Test") };
            let lb = q.largura_botao(t);
            let li = l.linha(
                q,
                "teste",
                t!("Test the microphone"),
                if e.testando { t!("Speak: the bar goes up when your voice gets through. Nothing is recorded.") } else { t!("Shows whether your voice gets through. Nothing is recorded.") },
                if e.testando { lb + 236.0 } else { lb },
            );
            if e.testando {
                let n = self.d.niveis.get(&Alvo::Entrada).copied().unwrap_or(0.0).clamp(0.0, 1.0).sqrt();
                let n = q.mola(id("nivel do teste"), n, FIRME).clamp(0.0, 1.0);
                barrinhas(q, li.ctl.esq_de(220.0).centro(220.0, 22.0), n);
            }
            if l.botao(q, &li, t) {
                self.pedir(Acao::Som(Pedido::Testar(!e.testando)));
            }
        }
        let c = q.largura_botao(t!("Change in Windows"));
        let li =
            l.linha(q, "mono", t!("Mono sound"), if e.mono { t!("On: both sides play the same thing") } else { t!("Off. Merges both sides into one.") }, c);
        if l.botao(q, &li, t!("Change in Windows")) {
            self.pedir(Acao::Abrir("ms-settings:easeofaccess-audio".into()));
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "saida por aplicativo", t!("Output per app"), t!("Send each program to a different device"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:apps-volume".into()));
        }
    }
    /// Poucos aparelhos aparecem lado a lado; muitos, ou com nomes grandes, em uma lista.
    fn escolher_aparelho(&mut self, q: &mut Quadro, l: &mut Linhas, chave: &'static str, titulo: &str, sub: &str, v: &[Aparelho]) {
        if v.is_empty() {
            let c = q.largura_botao(t!("Windows sound"));
            let li = l.linha(q, chave, titulo, sub, c);
            if l.botao(q, &li, t!("Windows sound")) {
                self.pedir(Acao::Abrir("ms-settings:sound".into()));
            }
            return;
        }
        let nomes = curtos(v);
        let atual = v.iter().position(|a| a.padrao);
        let o: Vec<&str> = nomes.iter().map(|n| n.as_str()).collect();
        let ls = q.largura_segmentos(&o);
        if let (true, Some(i), true) = (v.len() > 1 && v.len() < 5, atual, ls < 420.0) {
            let li = l.linha(q, chave, titulo, sub, ls);
            if let Some(n) = l.segmentos(q, &li, &o, i) {
                self.pedir(Acao::Som(Pedido::Padrao(v[n].id.clone())));
            }
            return;
        }
        let nome = atual.map_or(t!("Choose"), |i| nomes[i].as_str());
        if v.len() == 1 && atual.is_some() {
            let nome = v[0].nome.as_str();
            let c = q.d.largura(nome, &Estilo::novo(14.0).forte()).min(300.0) + 4.0;
            let li = l.linha(q, chave, titulo, sub, c);
            l.valor(q, &li, nome);
            return;
        }
        let c = q.largura_seletor(nome);
        let li = l.linha(q, chave, titulo, sub, c);
        if l.seletor(q, &li, titulo, nome) {
            self.menu = Some(Menu::de_botao(
                v.iter().map(|a| ItemMenu::novo(&*a.nome, Acao::Som(Pedido::Padrao(a.id.clone()))).marcado(a.padrao)).collect(),
                li.ctl.centro(li.ctl.l, 40.0),
            ));
        }
    }
}
/// Medidor em traços, como o de um gravador.
fn barrinhas(q: &Quadro, r: Ret, v: f32) {
    let n = 22;
    let p = r.l / n as f32;
    for i in 0..n {
        let c = (v * n as f32 - i as f32).clamp(0.0, 1.0);
        q.d.caixa(ret(r.x + i as f32 * p, r.y, p - 4.0, r.a), 2.0, q.t.ativo.misturar(if i > n - 4 { CORAL } else { VERDE }, c));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn ap(n: &str) -> Aparelho {
        Aparelho { id: n.into(), nome: n.into(), ..Default::default() }
    }
    /// As teclas do teclado mudaram o volume enquanto a mão ainda estava na coluna: ao soltar, aparece o de verdade.
    #[test]
    fn o_que_mudou_durante_o_arraste_aparece_depois() {
        let som = |v: f32, m| Som { geral: Some((v, m)), ..Default::default() };
        let (mut mesa, mut d) = (Mesa::default(), Dados { som: Some(som(0.5, false)), ..Default::default() });
        assert!(mesa.assentar(&mut d, 1.0).is_none());
        mesa.adiantar(&mut d, &Pedido::Volume(Alvo::Geral, 0.2), 10.0);
        let e = mesa.conciliar(som(0.9, true), 10.2);
        assert_eq!(e.geral, Some((0.2, true)), "com a mão na coluna, vale a mão");
        d.som = Some(e);
        assert!((mesa.assentar(&mut d, 10.2).unwrap() - 0.3).abs() < 1e-9);
        assert_eq!(d.som.as_ref().unwrap().geral, Some((0.2, true)));
        // Passado o eco, vale o que o Windows contou.
        assert!(mesa.assentar(&mut d, 10.6).is_none());
        assert_eq!(d.som.as_ref().unwrap().geral, Some((0.9, true)));
        // Sem a mão, tudo entra direto.
        assert_eq!(mesa.conciliar(som(0.7, false), 12.0).geral, Some((0.7, false)));
        assert!(mesa.assentar(&mut d, 12.0).is_none());
    }
    #[test]
    fn nomes_curtos_sem_confundir() {
        assert_eq!(curtos(&[ap("Fones (Realtek(R) Audio)"), ap("Monitor (HDMI)")]), ["Fones", "Monitor"]);
        assert_eq!(curtos(&[ap("Fones (USB)"), ap("Fones (Realtek)")]), ["Fones (USB)", "Fones (Realtek)"]);
        assert_eq!(curtos(&[ap("(sem nome)")]), ["(sem nome)"]);
        assert!(curtos(&[]).is_empty());
    }
    #[test]
    fn eco_nao_puxa_a_mao() {
        let mut m = Mesa::default();
        let mut d = Dados {
            som: Some(Som {
                geral: Some((0.4, false)),
                faixas: vec![som::Faixa { chave: "a".into(), volume: 0.2, ..Default::default() }],
                ..Default::default()
            }),
            ..Default::default()
        };
        m.adiantar(&mut d, &Pedido::Volume(Alvo::Geral, 0.8), 10.0);
        m.adiantar(&mut d, &Pedido::Mudo(Alvo::Faixa("a".into()), true), 10.0);
        let e = d.som.clone().unwrap();
        assert_eq!(e.geral, Some((0.8, false)));
        assert!(e.faixas[0].mudo);
        let velho = Som { geral: Some((0.5, false)), ..Default::default() };
        assert_eq!(m.conciliar(velho.clone(), 10.2).geral, Some((0.8, false)));
        assert_eq!(m.conciliar(velho, 10.6).geral, Some((0.5, false)));
    }
}
