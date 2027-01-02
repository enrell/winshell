//! Todas as janelas de uma vez: cada uma voa de onde está para um lugar em que cabem todas, e um clique leva até ela. No alto, as
//! áreas de trabalho. As imagens são vivas, do próprio Windows; aqui se decide onde cada uma fica e se desenha o resto.
use super::{icone_app, previas::Vivo, Tam};
use crate::{
    acao::Acao,
    estado::{Estado, Visao},
};
use winshell::ui::*;

const VAO: f32 = 26.0;
const LEGENDA: f32 = 34.0;
const VOA: Jeito = Jeito { rigidez: 260.0, amortecimento: 30.0 };
/// As janelas nunca ficam maiores do que isto do tamanho delas.
const MAIOR: f32 = 0.82;

/// Onde cada janela cabe, com todas na mesma escala. Experimenta de uma a muitas fileiras e fica com a que mostra tudo maior.
fn grade(tam: &[(f32, f32)], r: Ret) -> Vec<Ret> {
    let n = tam.len();
    let mut melhor: (f32, Vec<Ret>) = (0.0, vec![]);
    for fileiras in 1..=n.min(8) {
        let corte = |i: usize| i * n / fileiras;
        let linhas: Vec<&[(f32, f32)]> = (0..fileiras).map(|i| &tam[corte(i)..corte(i + 1)]).collect();
        let livre_a = r.a - fileiras as f32 * LEGENDA - (fileiras - 1) as f32 * VAO;
        let soma: f32 = linhas.iter().map(|l| l.iter().map(|t| t.1).fold(0.0, f32::max)).sum();
        let mut k = (livre_a / soma.max(1.0)).min(MAIOR);
        for l in &linhas {
            let larga: f32 = l.iter().map(|t| t.0).sum();
            k = k.min((r.l - (l.len() - 1) as f32 * VAO) / larga.max(1.0));
        }
        if k <= melhor.0 {
            continue;
        }
        let total = soma * k + fileiras as f32 * LEGENDA + (fileiras - 1) as f32 * VAO;
        let mut y = r.y + (r.a - total) / 2.0;
        let mut v = vec![];
        for l in &linhas {
            let alta = l.iter().map(|t| t.1).fold(0.0, f32::max) * k;
            let larga = l.iter().map(|t| t.0 * k).sum::<f32>() + (l.len() - 1) as f32 * VAO;
            let mut x = r.x + (r.l - larga) / 2.0;
            for t in l.iter() {
                v.push(ret(x, y + alta - t.1 * k, t.0 * k, t.1 * k));
                x += t.0 * k + VAO;
            }
            y += alta + LEGENDA + VAO;
        }
        melhor = (k, v);
    }
    melhor.1
}
/// A ordem que faz as janelas se cruzarem menos no caminho: em fileiras, como elas já estão na tela.
pub fn ordenar(l: &mut [(isize, Ret)]) {
    let n = l.len();
    if n < 4 {
        return l.sort_by(|a, b| a.1.meio().0.total_cmp(&b.1.meio().0));
    }
    l.sort_by(|a, b| a.1.meio().1.total_cmp(&b.1.meio().1));
    let por = n.div_ceil((n as f32).sqrt().round() as usize).max(1);
    for c in l.chunks_mut(por) {
        c.sort_by(|a, b| a.1.meio().0.total_cmp(&b.1.meio().0));
    }
}

/// Devolve o lugar das imagens vivas, da de trás para a da frente, e o quanto o fundo já apareceu. `None`: acabou de sumir.
pub fn desenhar(q: &mut Quadro, e: &mut Estado) -> Option<(Vec<Vivo>, f32)> {
    let v = e.visao.clone()?;
    let k = q.mola_de(id("visao"), 0.0, !v.fechando as u8 as f32, VOA).clamp(0.0, 1.0);
    if v.fechando && k < 0.02 {
        e.visao = None;
        e.mudou = true;
        return None;
    }
    // Indo embora ela já não responde: o segundo clique de um clique duplo criaria outra área.
    if v.fechando {
        q.consumir();
    }
    let t = q.t;
    let a = q.area;
    if e.amostra {
        q.d.ret(a, Cor::hex(0x000000).alfa(0.55 * k));
    }
    let fora = q.tocar(id("visao fundo"), a, Papel::Area, t!("Every open window"));
    if fora.clicou || q.tecla_crua(Tecla::ESC, Mods::NADA) {
        sair(e, None);
    }
    let topo = ret(a.x, a.y + e.dock.a, a.l, 74.0);
    areas(q, e, topo, k);
    let pe = if e.mac() { super::doca::reserva(e) } else { 0.0 };
    let livre = ret(a.x + 48.0, topo.base() + 6.0, a.l - 96.0, a.base() - topo.base() - 24.0 - pe);
    let casas = grade(&v.janelas.iter().map(|j| (j.1.l.max(60.0), j.1.a.max(40.0))).collect::<Vec<_>>(), livre);
    // Quem fechou deixa o lugar vago: as outras não andam sob o ponteiro.
    let vivas: Vec<(isize, Ret)> = v.janelas.iter().map(|j| j.0).zip(casas.iter().copied()).filter(|c| e.janelas.iter().any(|j| j.h == c.0)).collect();
    if vivas.is_empty() {
        q.d.texto(livre, t!("No windows are open."), &Estilo::novo(20.0).forte().centro(), BRANCO.alfa(0.7 * k));
    }
    let era = v.janelas.iter().position(|j| j.0 == v.foco).and_then(|i| casas.get(i));
    let foco = da_vez(q, v.foco, era, &vivas);
    // O ponteiro parado não desfaz o que as setas escolheram: só vale quando ele anda.
    let ponteiro = q.rato();
    let andou = v.ponteiro != ponteiro;
    if let Some(v) = &mut e.visao {
        (v.foco, v.ponteiro) = (foco, ponteiro);
    }
    let mut vivos = vec![];
    for ((h, era), casa) in v.janelas.iter().zip(&casas) {
        let Some(j) = e.janelas.iter().find(|j| j.h == *h).cloned() else { continue };
        let r = era.misturar(casa, k);
        let s = q.tocar(id(("visao", *h)), casa.recuar(-8.0), Papel::Botao, &j.titulo);
        if s.sobre && andou {
            if let Some(v) = &mut e.visao {
                v.foco = *h;
            }
        }
        let g = q.liga(id((s.id, "g")), foco == *h, FIRME).clamp(0.0, 1.0) * k;
        q.d.caixa(r.recuar(-7.0 * g), t.raio(14.0), t.destaque.alfa(g));
        let app = e.vaga(&j.chave).map(|v| v.app.clone());
        if e.amostra {
            janela_de_mentira(q, r, *h);
        } else if e.sem_previa.contains(h) {
            q.d.caixa(r, t.raio(10.0), t.campo);
            if let Some(a) = &app {
                icone_app(q, e, a, r.centro(64.0, 64.0), Tam::Doca);
            }
        } else {
            vivos.push((j.z, Vivo { h: *h, r, alfa: 1.0, fonte: None }));
        }
        // O nome embaixo, com o ícone; fechar aparece com o ponteiro em cima.
        let nome = Estilo::novo(14.0).forte();
        let larg = q.d.largura(&j.titulo, &nome).min((casa.l - 34.0).max(60.0));
        let linha = ret(casa.meio().0 - (larg + 28.0) / 2.0, casa.base() + 9.0, larg + 28.0, 22.0);
        q.d.camada(linha.recuar(-2.0), 0.0, ((k - 0.4) / 0.6).clamp(0.0, 1.0));
        if let Some(a) = &app {
            icone_app(q, e, a, ret(linha.x, linha.y + 1.0, 20.0, 20.0), Tam::Barra);
        }
        q.d.texto(ret(linha.x + 27.0, linha.y, larg + 2.0, 22.0), &j.titulo, &nome, BRANCO);
        q.d.fim_camada();
        if s.clicou {
            sair(e, Some(*h));
        }
        if s.do_meio {
            fechar(e, *h);
        }
    }
    if q.tecla_crua(Tecla::ENTER, Mods::NADA) && foco != 0 {
        sair(e, Some(foco));
    }
    // A tecla segurada fecharia, uma a uma, todas as outras.
    let repete = matches!(q.evento(), Some(Evento::Tecla { repete: true, .. }));
    if q.tecla_crua(Tecla::DELETE, Mods::NADA) && foco != 0 && !repete {
        fechar(e, foco);
    }
    // A última registrada fica por cima, como na tela.
    vivos.sort_by_key(|v| std::cmp::Reverse(v.0));
    Some((vivos.into_iter().map(|v| v.1).collect(), k))
}
fn fechar(e: &mut Estado, h: isize) {
    e.agir(Acao::Fechar(vec![h]));
}
/// Tudo volta para onde estava; a escolhida, se houver, vem para a frente.
pub fn sair(e: &mut Estado, vai: Option<isize>) {
    let Some(v) = &mut e.visao else { return };
    if v.fechando {
        return;
    }
    v.fechando = true;
    e.mudou = true;
    e.agir(match vai {
        Some(h) => Acao::Trazer(h),
        None => Acao::Devolver,
    });
}
/// A janela da vez, entre as que ainda existem. Se a de antes fechou, vale a mais perto de onde ela `era`. Zero: não há nenhuma.
fn da_vez(q: &mut Quadro, foco: isize, era: Option<&Ret>, vivas: &[(isize, Ret)]) -> isize {
    let dir = [(Tecla::ESQ, (-1.0, 0.0)), (Tecla::DIR, (1.0, 0.0)), (Tecla::CIMA, (0.0, -1.0)), (Tecla::BAIXO, (0.0, 1.0))];
    let anda = dir.into_iter().find(|d| q.tecla_crua(d.0, Mods::NADA)).map(|d| d.1);
    let Some(de) = era else { return vivas.first().map_or(0, |j| j.0) };
    let foco = if vivas.iter().any(|j| j.0 == foco) { foco } else { vizinha(vivas, *de, None).unwrap_or(0) };
    match anda.and_then(|d| vizinha(vivas, *de, Some(d))) {
        Some(h) => {
            q.animar();
            h
        }
        None => foco,
    }
}
/// A mais perto de `de`, olhando só para o lado `anda` quando há um.
fn vizinha(l: &[(isize, Ret)], de: Ret, anda: Option<(f32, f32)>) -> Option<isize> {
    let (x, y) = de.meio();
    l.iter()
        .filter_map(|(h, c)| {
            let (a, b) = (c.meio().0 - x, c.meio().1 - y);
            let Some((dx, dy)) = anda else { return Some((*h, a.hypot(b))) };
            let (frente, lado) = (a * dx + b * dy, (a * dy + b * dx).abs());
            (frente > 8.0 && lado < frente * 3.0).then_some((*h, frente + 2.0 * lado))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|j| j.0)
}
/// As áreas, no alto: um clique leva até ela.
fn areas(q: &mut Quadro, e: &mut Estado, r: Ret, k: f32) {
    let t = q.t;
    let est = Estilo::novo(14.0).forte().centro();
    let nomes: Vec<String> = (0..e.areas.nomes.len()).map(|i| e.areas.nomes[i].clone()).enumerate().map(|(i, n)| if n.is_empty() { tf!("Workspace {}"; i + 1) } else { n }).collect();
    let largo: Vec<f32> = nomes.iter().map(|n| q.d.largura(n, &est) + 32.0).collect();
    let mais = if e.rolaveis { 0.0 } else { 46.0 };
    let mut x = r.meio().0 - (largo.iter().sum::<f32>() + (nomes.len() as f32 - 1.0) * 8.0 + mais) / 2.0;
    let y = r.y + 20.0 - 30.0 * (1.0 - k);
    let mut ir = None;
    for (i, (n, l)) in nomes.iter().zip(&largo).enumerate() {
        let c = ret(x, y, *l, 36.0);
        x += l + 8.0;
        let atual = i == e.areas.atual;
        let s = q.tocar(id(("visao area", i)), c, Papel::Botao, n);
        q.estado(s.id, winshell::ui::Estado::Escolhido(atual));
        let g = q.liga(id((s.id, "g")), s.sobre && !atual, FIRME);
        q.d.caixa(c, t.raio(10.0), if atual { t.destaque.alfa(k) } else { t.fundo.misturar(t.ativo, g).alfa(0.9 * k) });
        q.d.texto(c, n, &est, if atual { t.no_destaque } else { t.texto }.alfa(k));
        if s.clicou && !atual {
            ir = Some(i);
        }
    }
    if let Some(i) = ir {
        let de = e.areas.atual;
        sair(e, None);
        e.agir(Acao::Area(de, i));
    }
    if mais > 0.0 {
        let c = ret(x, y, 38.0, 36.0);
        let s = q.tocar(id("visao area nova"), c, Papel::Botao, t!("New workspace"));
        let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
        q.d.caixa(c, t.raio(10.0), t.fundo.misturar(t.ativo, g).alfa(0.9 * k));
        q.d.icone(ic::MAIS, c, 16.0, t.texto.alfa(k));
        if s.clicou {
            sair(e, None);
            e.agir(Acao::NovaArea);
        }
    }
}
/// Só para as fotos dos testes.
fn janela_de_mentira(q: &mut Quadro, r: Ret, h: isize) {
    let raio = q.t.raio(10.0);
    let c = [CORAL, AZUL, VERDE, AMARELO, VIOLETA, LARANJA][h.unsigned_abs() % 6];
    q.d.camada(r, raio, 1.0);
    q.d.ret(r, q.t.solido);
    q.d.ret(ret(r.x, r.y, r.l, r.a * 0.09), q.t.ativo);
    q.d.ret(ret(r.x, r.y + r.a * 0.09, r.l * 0.24, r.a), q.t.campo);
    for i in 0..3 {
        let l = (r.l * 0.76 - 48.0) / 3.0;
        q.d.caixa(ret(r.x + r.l * 0.24 + 12.0 + i as f32 * (l + 12.0), r.y + r.a * 0.09 + 14.0, l, r.a * 0.3), 6.0, if i == 0 { c } else { c.alfa(0.35) });
    }
    q.d.fim_camada();
}
impl Visao {
    pub fn nova(mut janelas: Vec<(isize, Ret)>, frente: isize, arruma: bool) -> Visao {
        if !arruma {
            ordenar(&mut janelas);
        }
        Visao { foco: janelas.iter().find(|j| j.0 == frente).or(janelas.first()).map_or(0, |j| j.0), janelas, ..Default::default() }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn todas_cabem_sem_se_cobrir() {
        let r = ret(40.0, 120.0, 1840.0, 900.0);
        for n in 1..=24 {
            let t: Vec<(f32, f32)> = (0..n).map(|i| [(1200.0, 800.0), (600.0, 900.0), (1900.0, 1000.0), (400.0, 300.0)][i % 4]).collect();
            let v = grade(&t, r);
            assert_eq!(v.len(), n);
            for (i, a) in v.iter().enumerate() {
                assert!(a.x >= r.x - 0.5 && a.direita() <= r.direita() + 0.5 && a.y >= r.y - 0.5 && a.base() + LEGENDA <= r.base() + 0.5, "{n}: {a:?}");
                // A proporção não muda, e a legenda de uma não fica sob a outra.
                assert!((a.l / a.a - t[i].0 / t[i].1).abs() < 0.01);
                let com = ret(a.x, a.y, a.l, a.a + LEGENDA);
                assert!(v[i + 1..].iter().all(|b| com.cruza(b).is_none()), "{n}");
            }
        }
        assert!(grade(&[], r).is_empty());
        // Uma só não passa do limite.
        assert!(grade(&[(800.0, 600.0)], r)[0].l <= 800.0 * MAIOR + 0.1);
    }
    #[test]
    fn a_ordem_segue_a_tela() {
        let j = |h, x, y| (h, ret(x, y, 100.0, 100.0));
        let mut l = vec![j(1, 900.0, 600.0), j(2, 0.0, 0.0), j(3, 0.0, 600.0), j(4, 900.0, 0.0)];
        ordenar(&mut l);
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), [2, 4, 3, 1]);
    }
    /// Dezenas de janelas, na tela pequena e na grande: todas aparecem, nenhuma sai da área nem cobre outra.
    #[test]
    fn dezenas_de_janelas_cabem() {
        for (l, a) in [(1024.0, 600.0), (1366.0, 768.0), (2560.0, 1440.0)] {
            let r = ret(48.0, 122.0, l - 96.0, a - 146.0 - 77.0);
            for n in 30..=80 {
                let t: Vec<(f32, f32)> = (0..n).map(|i| [(l, a - 42.0), (600.0, 900.0), (l / 2.0, a), (60.0, 40.0), (l, 40.0)][i * 7 % 5]).collect();
                let v = grade(&t, r);
                assert_eq!(v.len(), n, "{l}x{a}");
                for (i, c) in v.iter().enumerate() {
                    assert!(c.l > 0.5 && c.a > 0.5 && c.x >= r.x - 0.5 && c.direita() <= r.direita() + 0.5 && c.y >= r.y - 0.5 && c.base() + LEGENDA <= r.base() + 0.5, "{l}x{a}, {n}: {c:?}");
                    let com = ret(c.x, c.y, c.l, c.a + LEGENDA);
                    assert!(v[i + 1..].iter().all(|b| com.cruza(b).is_none()), "{l}x{a}, {n}");
                }
            }
        }
    }
    #[test]
    fn a_visao_comeca_na_janela_da_frente() {
        let j = |h: isize, x| (h, ret(x, 0.0, 100.0, 100.0));
        let v = Visao::nova(vec![j(1, 500.0), j(2, 0.0), j(3, 900.0)], 3, false);
        assert_eq!((v.foco, v.janelas.iter().map(|x| x.0).collect::<Vec<_>>()), (3, vec![2, 1, 3]));
        // A da frente pode não estar na lista (a própria barra, outro monitor): vale a primeira que se vê.
        assert_eq!(Visao::nova(vec![j(1, 500.0), j(2, 0.0)], 9, false).foco, 2);
        // Nas roláveis a ordem já é a da faixa.
        let v = Visao::nova(vec![j(1, 500.0), j(2, 0.0)], 9, true);
        assert_eq!((v.foco, v.janelas[0].0), (1, 1));
        assert_eq!(Visao::nova(vec![], 9, false).foco, 0);
    }
    /// Um clique e um Enter quase juntos, ou o atalho duas vezes: só o primeiro vale.
    #[test]
    fn a_visao_sai_uma_vez_so() {
        let mut e = Estado::novo(false, true);
        sair(&mut e, Some(1));
        assert!(e.acoes.is_empty(), "sem visão não há de onde sair");
        e.visao = Some(Visao::default());
        e.mudou = false;
        sair(&mut e, Some(5));
        sair(&mut e, None);
        sair(&mut e, Some(6));
        assert!(e.acoes == [Acao::Trazer(5)] && e.mudou && e.visao.as_ref().is_some_and(|v| v.fechando));
        let mut e = Estado::novo(false, true);
        e.visao = Some(Visao::default());
        sair(&mut e, None);
        assert!(e.acoes == [Acao::Devolver]);
    }
}
