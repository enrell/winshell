//! O Dock do jeito macOS: uma prateleira no pé da tela com o lançador, os programas presos e abertos e a Lixeira. Os ícones
//! crescem perto do ponteiro, pulam ao abrir e têm uma marca enquanto há janelas.
use super::{barra::dica, icone_app, Tam, CRESCE};
use crate::{
    acao::Acao,
    estado::{Estado, Painel, Vaga},
    motor::apps,
};
use std::f32::consts::PI;
use winshell::ui::{
    chapados::{self, Chapado},
    *,
};

/// Do pé da tela até a prateleira.
const LONGE: f32 = 6.0;
const BORDA: f32 = 8.0;
const VAO_ICONE: f32 = 8.0;
const MARCA: f32 = 7.0;
const DIVISA: f32 = 13.0;
/// Quanto o ícone sob o ponteiro cresce.
const CRESCIDO: f32 = 0.55;
const PULO: f32 = 0.34;
/// Quanto dura um pulo, e por quanto tempo ele se repete enquanto o programa não aparece.
const UM_PULO: f64 = 0.62;
const DESISTE: f64 = 5.0;
const LANCADOR: Chapado = Chapado { fundo: BRANCO, tinta: TINTA, forma: "M5 5h6v6H5zM13 5h6v6h-6zM5 13h6v6H5zM13 13h6v6h-6z" };
const LIXO: Chapado = Chapado { fundo: Cor::hex(0x33333e), tinta: BRANCO, forma: "M9 4h6v2h4v2H5V6h4zM7 10h10l-1 10H8z" };

fn alto(lado: f32) -> f32 {
    lado + 2.0 * BORDA + MARCA
}
/// O lado do ícone que faz todos caberem na tela.
fn lado(e: &Estado) -> f32 {
    let n = e.vagas.len() as f32 + 2.0;
    let cabe = (e.monitor.0 - 40.0 - DIVISA - 2.0 * BORDA) / n - VAO_ICONE;
    (e.doca_cfg.lado as f32).min(cabe).max(20.0)
}
/// Do pé da tela para cima, o que as janelas maximizadas deixam livre.
pub fn reserva(e: &Estado) -> f32 {
    alto(e.doca_cfg.lado as f32) + LONGE + 4.0
}
/// Onde começam as prévias e os menus: acima do maior ícone.
pub fn acima(e: &Estado, crescido: bool) -> f32 {
    let l = lado(e);
    let sobe = if crescido && e.doca_cfg.amplia { l * CRESCIDO - BORDA + 4.0 } else { 0.0 };
    e.monitor.1 - LONGE - alto(l) - sobe.max(0.0) - 8.0
}
/// A janela do Dock no monitor, com lugar para os ícones crescidos e os pulos.
pub fn janela(e: &Estado) -> Ret {
    let l = e.doca_cfg.lado as f32;
    let a = alto(l) + LONGE + l * (CRESCIDO + PULO);
    ret(0.0, e.monitor.1 - a, e.monitor.0, a)
}

/// Quanto cresce quem está a `u` passos do ponteiro.
fn onda(u: f32) -> f32 {
    if u.abs() >= 1.0 { 0.0 } else { (u * PI / 2.0).cos().powi(2) }
}
/// Começo e largura de cada peça. `larguras` são as de repouso, com o vão; `p` é o ponteiro e `forca` vai de 0 a 1. O ponto que está
/// sob o ponteiro não sai do lugar, então o ícone que você mira nunca foge.
fn casas(larguras: &[f32], cresce: &[bool], x0: f32, p: f32, forca: f32) -> Vec<(f32, f32)> {
    let alcance = larguras.iter().copied().fold(1.0, f32::max) * 2.6;
    let mut x = x0;
    let mut v: Vec<(f32, f32)> = vec![];
    let (mut novo, mut desvio) = (x0, 0.0);
    for (l, c) in larguras.iter().zip(cresce) {
        let k = if *c { 1.0 + CRESCIDO * forca * onda((p - x - l / 2.0) / alcance) } else { 1.0 };
        if p >= x && p < x + l {
            desvio = p - (novo + (p - x) * k);
        }
        v.push((novo, l * k));
        novo += l * k;
        x += l;
    }
    // Fora das pontas, cresce para os dois lados.
    if p < x0 || p >= x {
        desvio = (x - novo) / 2.0;
    }
    v.iter().map(|(a, l)| (a + desvio, *l)).collect()
}
/// Desde quando uma janela dele chama.
fn chama(e: &Estado, v: &Vaga) -> Option<f64> {
    v.janelas.iter().find_map(|j| e.piscando.iter().find(|p| p.0 == j.h)).map(|p| p.1)
}
fn pulo(e: &mut Estado, v: &Vaga) -> f32 {
    let chave = &v.app.chave;
    let agora = e.agora;
    let chama = chama(e, v).filter(|t| agora - t < 4.0);
    let Some(t) = e.pulando.iter().find(|p| p.0 == *chave).map(|p| p.1).or(chama) else { return 0.0 };
    let f = (agora - t) / UM_PULO;
    // Acaba no chão: só para no fim de um pulo.
    if chama.is_none() && (agora - t > DESISTE || !v.janelas.is_empty() && f >= 1.0) && f.fract() < 0.12 {
        e.pulando.retain(|p| p.0 != *chave);
        return 0.0;
    }
    (f.fract() * std::f64::consts::PI).sin() as f32
}

struct Peca {
    id: Id,
    nome: String,
    vaga: Option<Vaga>,
}
/// `o` é onde a janela começa no monitor; `some`, de 0 a 1, é quanto o Dock está escondido. Devolve a área que recebe o mouse.
pub fn desenhar(q: &mut Quadro, e: &mut Estado, o: (f32, f32), some: f32) -> Ret {
    let t = q.t;
    let l = lado(e);
    let passo = l + VAO_ICONE;
    let mut pecas = vec![Peca { id: id("doca lancador"), nome: t!("Launcher").into(), vaga: None }];
    pecas.extend(e.vagas.iter().map(|v| Peca { id: id(("doca", &v.app.chave)), nome: v.app.nome.clone(), vaga: Some(v.clone()) }));
    let divisa = pecas.len();
    pecas.push(Peca { id: id("doca divisa"), nome: String::new(), vaga: None });
    pecas.push(Peca { id: id("doca lixeira"), nome: t!("Recycle Bin").into(), vaga: None });
    let larguras: Vec<f32> = (0..pecas.len()).map(|i| if i == divisa { DIVISA } else { passo }).collect();
    let cresce: Vec<bool> = (0..pecas.len()).map(|i| i != divisa).collect();
    let total: f32 = larguras.iter().sum();
    let desce = some * (alto(l) + LONGE + 4.0);
    let base = e.monitor.1 - LONGE - o.1 + desce;
    let x0 = (e.monitor.0 - total) / 2.0 - o.0;
    let y = base - alto(l);
    let repouso = ret(x0 - BORDA, y, total + 2.0 * BORDA, alto(l));
    // Quem já está sobre um ícone crescido continua no Dock.
    let perto = q.rato().filter(|p| {
        let sobe = if e.doca_ampliada { l * CRESCIDO } else { 0.0 };
        ret(repouso.x - sobe, repouso.y - sobe, repouso.l + 2.0 * sobe, repouso.a + sobe + LONGE).contem(*p) && e.painel.is_none()
    });
    let amplia = e.doca_cfg.amplia && t.ap.movimento && perto.is_some();
    e.doca_ampliada = amplia;
    let forca = q.liga(id("doca forca"), amplia, CRESCE).clamp(0.0, 1.0);
    if let Some(p) = perto {
        e.doca_ponteiro = p.0;
    }
    let lugares = casas(&larguras, &cresce, x0, e.doca_ponteiro, forca);
    let (ini, fim) = (lugares[0].0, lugares.last().map_or(0.0, |c| c.0 + c.1));
    let fundo = ret(ini - BORDA, y, fim - ini + 2.0 * BORDA, alto(l));
    let raio = t.raio(20.0).min(fundo.a / 2.0);
    let s = q.tocar(id("doca fundo"), fundo, Papel::Area, "Dock");
    if s.apertou && e.painel.is_some() {
        e.fechar_painel();
    }
    if s.direito {
        e.agir(Acao::Ajustes("janelas"));
    }
    q.vidro(fundo, raio);
    q.d.caixa(fundo, raio, t.fundo.alfa(t.fundo.a * e.opacidade));
    q.d.contorno(fundo.recuar(0.5), raio, t.borda, 1.0);
    let mut sobre = None;
    let mut mexeu = false;
    let mut ancoras = vec![];
    // Sem movimento ninguém pula. E quem saiu do Dock não o prende à tela com um pulo que não vai acabar.
    let vagas = &e.vagas;
    e.pulando.retain(|p| t.ap.movimento && vagas.iter().any(|v| v.app.chave == p.0));
    for (i, (p, (x, larg))) in pecas.iter().zip(&lugares).enumerate() {
        if i == divisa {
            q.d.ret(ret(x + larg / 2.0 - 0.5, y + BORDA + 4.0, 1.0, l - 8.0), t.borda);
            continue;
        }
        // Uma peça nova abre espaço crescendo.
        let nasce = q.mola_de(id((p.id, "nasce")), 0.0, 1.0, SALTO);
        let tam = larg - VAO_ICONE * larg / passo;
        let pe = y + BORDA + l;
        let toque = ret(*x, pe - tam - 2.0, *larg, tam + 2.0 + MARCA + BORDA);
        let s = q.tocar(p.id, toque, Papel::Botao, &p.nome);
        let fundo_do_pulo = p.vaga.as_ref().filter(|_| t.ap.movimento).map_or(0.0, |v| pulo(e, v));
        mexeu |= fundo_do_pulo > 0.0 || p.vaga.as_ref().is_some_and(|v| e.pulando.iter().any(|x| x.0 == v.app.chave));
        let aperta = q.mola(id((p.id, "aperta")), if s.segura && s.arrasta.is_none() { 0.88 } else { 1.0 }, SALTO);
        let r = ret(x + (larg - tam) / 2.0, pe - tam - fundo_do_pulo * l * PULO, tam, tam).escalar(aperta * nasce);
        match &p.vaga {
            Some(v) => {
                icone_app(q, e, &v.app, r, Tam::Doca);
                let frente = v.janelas.iter().any(|j| j.h == e.frente);
                // A cor de quem chama, como na barra, fica depois do último pulo e é o único sinal sem movimento.
                let chama = chama(e, v).is_some();
                let m = q.mola(id((p.id, "marca")), if v.janelas.is_empty() { 0.0 } else if frente || chama { 14.0 } else { 5.0 }, SALTO).max(0.0);
                if m > 0.5 {
                    q.d.caixa(ret(r.meio().0 - m / 2.0, pe + 5.0, m, 4.0), 2.0, if chama { CORAL } else if frente { t.destaque } else { t.fraco });
                }
            }
            None => chapados::desenhar(q.d, &t, if i == 0 { &LANCADOR } else { &LIXO }, r),
        }
        q.marca_foco(&s, t.raio(12.0));
        let chave = p.vaga.as_ref().map_or(format!("#doca{i}"), |v| v.app.chave.clone());
        let onde = ret(toque.x + o.0, e.monitor.1 - LONGE - alto(l), toque.l, alto(l));
        ancoras.push((chave.clone(), onde));
        if s.sobre && s.arrasta.is_none() {
            let rotulo = if p.vaga.as_ref().is_some_and(|v| !v.janelas.is_empty()) { None } else { Some(p.nome.clone()) };
            sobre = Some((chave, rotulo, toque));
        }
        agir(q, e, p, &s, x0, passo, i == 0);
    }
    let aberto = e.painel.as_ref().filter(|_| e.de_baixo).map(super::ancora);
    super::trocar_ancoras(&mut e.ancoras_doca, ancoras.into_iter().collect(), &[aberto.unwrap_or("")]);
    if mexeu {
        q.animar();
    }
    dica(q, e, sobre, o, true);
    let sobe = if amplia || forca > 0.01 { l * CRESCIDO } else { 0.0 } + if mexeu { l * PULO } else { 0.0 };
    ret(fundo.x - 2.0, fundo.y - sobe - 2.0, fundo.l + 4.0, fundo.a + sobe + LONGE + 2.0)
}
fn agir(q: &mut Quadro, e: &mut Estado, p: &Peca, s: &Resposta, x0: f32, passo: f32, lancador: bool) {
    let Some(v) = &p.vaga else {
        if s.clicou && lancador {
            e.alternar_painel(Painel::Iniciar);
        } else if s.clicou {
            e.agir(Acao::AbrirCom(apps::arquivos().abrir, "shell:RecycleBinFolder".into()));
        }
        return;
    };
    let chave = &v.app.chave;
    // Segurar e levar para o lado muda a ordem. A primeira casa é do lançador.
    if s.arrasta.is_some() {
        if let Some(x) = q.rato().map(|r| r.0) {
            let para = ((x - x0) / passo - 1.0).max(0.0) as usize;
            let para = para.min(e.vagas.len().saturating_sub(1));
            if e.vagas.iter().position(|x| x.app.chave == *chave) != Some(para) {
                e.mover_vaga(chave, para);
                e.mudou = true;
            }
        }
        if s.soltou {
            e.guardar_ordem();
        }
        return;
    }
    if s.clicou {
        // No macOS o clique traz o programa e nunca o esconde.
        if v.janelas.is_empty() {
            e.pular(chave);
            e.abrir_app(&v.app, false);
        } else {
            e.alternar(chave, if v.janelas.iter().any(|j| j.h == e.frente) { 1 } else { 0 });
        }
    }
    if s.do_meio {
        e.abrir_app(&v.app, false);
    }
    if s.direito {
        e.alternar_painel(Painel::Programa(chave.clone()));
        e.de_baixo = true;
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_icone_mirado_nao_foge() {
        let l = [58.0f32; 12];
        let c = [true; 12];
        let parado = casas(&l, &c, 100.0, 300.0, 0.0);
        assert_eq!((parado[0], parado[11]), ((100.0, 58.0), (738.0, 58.0)));
        for p in [101.0, 180.0, 333.0, 590.0, 790.0] {
            let i = ((p - 100.0) / 58.0) as usize;
            let mut antes = 0.0;
            for f in [0.2, 0.6, 1.0] {
                let v = casas(&l, &c, 100.0, p, f);
                assert!(v[i].0 <= p && p <= v[i].0 + v[i].1, "{p} {f}");
                assert!(v[i].1 > antes);
                antes = v[i].1;
                // Encostados, sem buraco nem sobreposição.
                assert!(v.windows(2).all(|w| (w[0].0 + w[0].1 - w[1].0).abs() < 0.01));
            }
        }
    }
    #[test]
    fn a_onda_acaba() {
        assert_eq!((onda(0.0), onda(1.0), onda(-3.0)), (1.0, 0.0, 0.0));
        assert!(onda(0.4) > onda(0.7));
    }
    fn com(monitor: (f32, f32), lado: u32, n: usize) -> Estado {
        let mut e = Estado::novo(false, true);
        e.monitor = monitor;
        e.doca_cfg.lado = lado as _;
        e.doca_cfg.amplia = true;
        e.fixos = (0..n).map(|i| crate::motor::Entrada { chave: format!("p{i}"), nome: format!("P{i}"), abrir: format!("p{i}") }).collect();
        e.montar();
        e
    }
    /// Com poucos ou muitos programas: cabe na largura, e o que cresce e pula cabe na janela.
    #[test]
    fn o_dock_cabe_na_tela_e_na_janela_dele() {
        for m in [(1024.0, 600.0), (1366.0, 768.0), (2560.0, 1440.0)] {
            for tam in [32, 48, 64] {
                let vazio = com(m, tam, 0);
                for n in [0, 5, 20, 30] {
                    let e = com(m, tam, n);
                    let l = lado(&e);
                    assert!((20.0..=tam as f32).contains(&l));
                    let total = (n as f32 + 2.0) * (l + VAO_ICONE) + DIVISA + 2.0 * BORDA;
                    assert!(total <= m.0 - 39.9 || l == 20.0, "{m:?} {tam} {n}: {total}");
                    // Abrir programas encolhe os ícones, mas não mexe nas janelas maximizadas.
                    assert_eq!(reserva(&e), reserva(&vazio));
                    let j = janela(&e);
                    assert!(j.x == 0.0 && j.l == m.0 && (j.base() - m.1).abs() < 0.01);
                    let topo = m.1 - LONGE - BORDA - MARCA - l * (1.0 + CRESCIDO + PULO);
                    assert!(j.y <= topo, "o ícone que pula sai da janela: {j:?} {topo}");
                    // Um menu fica acima do Dock; uma prévia, acima do ícone crescido.
                    assert!(acima(&e, false) < m.1 - LONGE - alto(l) && acima(&e, true) <= acima(&e, false));
                    assert!(acima(&e, true) <= m.1 - LONGE - MARCA - BORDA - l * (1.0 + CRESCIDO));
                }
            }
        }
    }
    /// Pula enquanto o programa não aparece, sempre acaba no chão, e um dia desiste.
    #[test]
    fn o_pulo_acaba_no_chao() {
        let mut e = com((1366.0, 768.0), 48, 2);
        let v = e.vagas[0].clone();
        assert_eq!(pulo(&mut e, &v), 0.0);
        let roda = |e: &mut Estado, v: &Vaga, de: f64, ate: f64| {
            let (mut antes, mut t) = (pulo(e, v), de);
            while t < ate {
                t += 1.0 / 60.0;
                e.agora = t;
                let p = pulo(e, v);
                assert!((0.0..=1.0).contains(&p));
                assert!(!e.pulando.is_empty() || p == 0.0);
                // Quem para, para perto do chão: não some do alto.
                assert!(p > 0.0 || antes < 0.4, "{t}: caiu de {antes}");
                antes = p;
            }
        };
        e.agora = 10.0;
        e.pulando.push((v.app.chave.clone(), 10.0));
        roda(&mut e, &v, 10.0, 12.0);
        assert_eq!(e.pulando.len(), 1, "ainda não abriu");
        roda(&mut e, &v, 12.0, 10.0 + DESISTE + 2.0 * UM_PULO);
        assert!(e.pulando.is_empty(), "nunca desistiu");
        // Abriu no meio do primeiro pulo: completa esse e para.
        e.agora = 100.0;
        e.pulando.push((v.app.chave.clone(), 100.0));
        let mut com_janela = v.clone();
        com_janela.janelas = vec![crate::motor::janelas::Janela { h: 1, titulo: "x".into(), chave: v.app.chave.clone(), z: 0 }];
        e.agora = 100.0 + UM_PULO / 2.0;
        assert!(pulo(&mut e, &com_janela) > 0.9);
        roda(&mut e, &com_janela, 100.0 + UM_PULO / 2.0, 100.0 + 1.3 * UM_PULO);
        assert!(e.pulando.is_empty());
    }
}
