//! O que aparece sobre um programa da barra: a imagem viva de cada janela, ou só o nome quando não há nenhuma.
use super::{icone_app, realce, Tam, CRESCE, VAO};
use crate::{
    acao::Acao,
    estado::{Estado, Previa},
    motor::janelas::Janela,
};
use winshell::ui::*;

const CARTAO: f32 = 194.0;
const FOLGA: f32 = 10.0;
const LINHA: f32 = 40.0;
const NO_MAXIMO: usize = 12;
/// O que a janela da prévia sempre deixa livre na altura da tela.
pub const SOBRA: f32 = 120.0;
/// Altura da prévia com imagens.
const MAIOR: f32 = 32.0 + 116.0 + 2.0 * FOLGA;
/// Altura de que a janela da prévia precisa agora.
pub fn altura(e: &Estado) -> f32 {
    match modo(e) {
        Some(Modo::Linhas(l, faltam)) => alto(&l, faltam),
        _ => MAIOR,
    }
}
enum Modo {
    Nome(String),
    Cartoes(Vec<Janela>),
    /// As que cabem, e quantas ficaram de fora.
    Linhas(Vec<Janela>, usize),
}
fn alto(l: &[Janela], faltam: usize) -> f32 {
    (l.len() + (faltam > 0) as usize) as f32 * LINHA + 12.0
}
/// Quantas linhas cabem entre a prévia e a outra ponta da tela.
fn linhas(e: &Estado) -> usize {
    let livre = if e.previa.da_doca { super::doca::acima(e, true) - e.dock.a - 2.0 * VAO } else { e.monitor.1 }.min(e.monitor.1 - SOBRA);
    (((livre - 12.0) / LINHA) as usize).clamp(2, NO_MAXIMO)
}
fn modo(e: &Estado) -> Option<Modo> {
    let p = &e.previa;
    if !p.aberta || e.fechando {
        return None;
    }
    if let Some(r) = &p.rotulo {
        return Some(Modo::Nome(r.clone()));
    }
    let v = e.vaga(&p.chave)?;
    if v.janelas.is_empty() {
        return Some(Modo::Nome(v.app.nome.clone()));
    }
    let cabem = (((e.monitor.0 - 40.0 - FOLGA) / (CARTAO + FOLGA)) as usize).max(1);
    if v.janelas.len() <= cabem {
        return Some(Modo::Cartoes(v.janelas.clone()));
    }
    // A última linha diz quantas faltam.
    let cabem = linhas(e);
    let n = if v.janelas.len() > cabem { cabem - 1 } else { cabem };
    Some(Modo::Linhas(v.janelas.iter().take(n).cloned().collect(), v.janelas.len().saturating_sub(n)))
}
fn estilo() -> Estilo {
    Estilo::novo(13.0).centro().linhas()
}
fn tamanho(q: &Quadro, m: &Modo) -> (f32, f32) {
    match m {
        Modo::Nome(n) => {
            let l = n.lines().map(|x| q.d.largura(x, &estilo())).fold(0.0, f32::max).min(320.0);
            (l + 28.0, q.d.altura(n, &estilo(), l + 2.0).min(110.0) + 16.0)
        }
        Modo::Cartoes(l) => (l.len() as f32 * (CARTAO + FOLGA) + FOLGA, MAIOR),
        Modo::Linhas(l, faltam) => (320.0, alto(l, *faltam)),
    }
}

/// Onde uma janela aparece ao vivo, e com quanta força.
pub struct Vivo {
    pub h: isize,
    pub r: Ret,
    pub alfa: f32,
    /// Só esta parte dela.
    pub fonte: Option<windows::Win32::Foundation::RECT>,
}
/// Devolve o que foi pintado e o lugar das imagens vivas. `o` é onde a janela começa no monitor. `None`: nada à mostra.
pub fn desenhar(q: &mut Quadro, e: &mut Estado, o: (f32, f32)) -> Option<(Ret, Vec<Vivo>)> {
    let m = modo(e);
    let k = q.mola_de(id("previa"), 0.0, m.is_some() as u8 as f32, CRESCE).clamp(0.0, 1.0);
    let Some(m) = m else { return None };
    let t = q.t;
    let (l, a) = tamanho(q, &m);
    // As da barra descem dela; as do Dock ficam em pé acima dos ícones.
    let baixo = e.previa.da_doca;
    let base = if baixo { super::doca::acima(e, true) } else { e.dock.a + VAO };
    let sinal = if baixo { -1.0 } else { 1.0 };
    let alvo = ret(e.previa.x - l / 2.0, base, l, a).prender(&ret(VAO, -9999.0, e.monitor.0 - 2.0 * VAO, 99999.0));
    // Passa de um programa para o outro deslizando.
    let r = ret(q.mola(id("previa x"), alvo.x, CRESCE), 0.0, q.mola(id("previa l"), alvo.l, CRESCE), q.mola(id("previa a"), alvo.a, CRESCE));
    let r = ret(r.x - o.0, base - o.1 - sinal * VAO * (1.0 - k) - if baixo { r.a } else { 0.0 }, r.l, r.a);
    let raio = t.raio(if matches!(m, Modo::Nome(_)) { 10.0 } else { 16.0 });
    let alfa = (k * 1.4).min(1.0);
    let fundo = q.tocar(id("previa fundo"), if baixo { ret(r.x, r.y, r.l, r.a + VAO) } else { ret(r.x, r.y - VAO, r.l, r.a + VAO) }, Papel::Area, "");
    let dentro = q.rato().is_some_and(|p| fundo.ret.contem(p));
    if dentro != e.previa.na_janela {
        e.previa.na_janela = dentro;
        e.previa.saiu = (!dentro).then_some(e.agora);
        e.mudou = true;
    }
    if alfa > 0.5 {
        q.vidro(r, raio);
    }
    q.d.camada(r.recuar(-1.0), 0.0, alfa);
    q.d.caixa(r, raio, t.fundo);
    q.recortar(r);
    let mut vivos = vec![];
    match m {
        Modo::Nome(n) => q.d.texto(ret(r.x + 13.0, r.y + 7.0, r.l - 26.0, r.a - 8.0), &n, &estilo().no_topo(), t.texto),
        Modo::Cartoes(l) => {
            let app = e.vaga(&e.previa.chave).map(|v| v.app.clone());
            for (i, j) in l.iter().enumerate() {
                let x = q.mola(id(("cartao", j.h)), i as f32 * (CARTAO + FOLGA), FIRME);
                let c = ret(r.x + FOLGA + x, r.y + FOLGA, CARTAO, MAIOR - 2.0 * FOLGA);
                let s = q.tocar(id(("janela", j.h)), c.recuar(-3.0), Papel::Botao, &j.titulo);
                let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
                q.d.caixa(c.recuar(-5.0), t.raio(13.0), t.ativo.alfa(t.ativo.a * g));
                let mut topo = ret(c.x, c.y, c.l, 32.0);
                let b = topo.dir(30.0);
                q.d.texto(
                    ret(topo.x + 4.0, topo.y, topo.l - 6.0, topo.a),
                    &j.titulo,
                    &if j.h == e.frente { Estilo::novo(13.5).forte() } else { Estilo::novo(13.5) },
                    t.texto,
                );
                let x = q.tocar(id(("fechar", j.h)), b, Papel::Botao, &tf!("Close {}"; j.titulo));
                let gx = q.liga(id((x.id, "g")), x.sobre, FIRME);
                q.d.caixa(b.recuar(1.0), t.raio(8.0), CORAL.alfa(gx));
                q.d.icone(ic::FECHAR, b, 15.0, t.texto.misturar(TINTA, gx));
                let im = ret(c.x, c.y + 32.0, CARTAO, 116.0);
                q.d.caixa(im, t.raio(10.0), if t.vidro { Cor::hex(0x24242c) } else { t.campo });
                if j.h == e.frente {
                    q.d.contorno(im, t.raio(10.0), t.destaque, 2.0);
                }
                if e.amostra {
                    amostra(q, i, im);
                } else if e.sem_previa.contains(&j.h) {
                    if let Some(a) = &app {
                        icone_app(q, e, a, im.centro(38.0, 38.0), Tam::Barra);
                    }
                } else {
                    vivos.push(Vivo { h: j.h, r: im.recuar(5.0), alfa, fonte: None });
                }
                agir(e, j.h, s.clicou, x.clicou || s.do_meio);
            }
        }
        Modo::Linhas(l, faltam) => {
            let casa = |i: usize| ret(r.x + 6.0, r.y + 6.0 + i as f32 * LINHA, r.l - 12.0, LINHA);
            if faltam > 0 {
                let c = casa(l.len());
                let nome = tf!("{faltam} more windows", faltam);
                let s = q.tocar(id("previa mais"), c, Papel::Item, &nome);
                realce(q, &s, t.raio(8.0));
                q.d.texto(c.recuar_xy(12.0, 0.0), &nome, &Estilo::novo(14.0), t.fraco);
                if s.clicou {
                    e.abrir_lancador(crate::estado::Modo::Janelas);
                }
            }
            for (i, j) in l.iter().enumerate() {
                let c = casa(i);
                let s = q.tocar(id(("janela", j.h)), c, Papel::Item, &j.titulo);
                realce(q, &s, t.raio(8.0));
                let mut d = c.recuar_xy(12.0, 0.0);
                let b = d.dir(28.0).centro(28.0, 28.0).mover(6.0, 0.0);
                let x = q.tocar(id(("fechar", j.h)), b, Papel::Botao, &tf!("Close {}"; j.titulo));
                realce(q, &x, t.raio(8.0));
                q.d.icone(ic::FECHAR, b, 14.0, t.fraco);
                q.d.texto(d, &j.titulo, &if j.h == e.frente { Estilo::novo(14.0).forte() } else { Estilo::novo(14.0) }, t.texto);
                agir(e, j.h, s.clicou, x.clicou || s.do_meio);
            }
        }
    }
    q.soltar();
    q.d.fim_camada();
    q.d.contorno(r.recuar(0.5), raio, t.borda.alfa(alfa), 1.0);
    Some((r, vivos))
}
fn agir(e: &mut Estado, h: isize, traz: bool, fecha: bool) {
    if fecha {
        e.agir(Acao::Fechar(vec![h]));
    } else if traz {
        e.agir(Acao::Trazer(h));
        e.previa = Previa::default();
        e.mudou = true;
    }
}
/// Janelas de mentira, só para as fotos dos testes.
fn amostra(q: &mut Quadro, i: usize, r: Ret) {
    let c = [(CORAL, AZUL), (VERDE, AMARELO), (VIOLETA, LARANJA)][i % 3];
    q.d.camada(r, q.t.raio(10.0), 1.0);
    q.d.ret(ret(r.x, r.y, r.l, 15.0), LARANJA);
    for (n, l) in [36.0, 29.0, 35.0].iter().enumerate() {
        q.d.caixa(ret(r.x + 10.0, r.y + 27.0 + n as f32 * 13.5, *l, 7.0), 2.0, Cor::hex(0x55555f));
    }
    q.d.caixa(ret(r.x + 60.0, r.y + 27.0, 56.0, 36.0), 3.0, c.0);
    q.d.caixa(ret(r.x + 124.0, r.y + 27.0, 58.0, 36.0), 3.0, c.1);
    q.d.caixa(ret(r.x + 60.0, r.y + 71.0, 122.0, 33.0), 3.0, LARANJA);
    q.d.fim_camada();
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::motor::Entrada;
    fn com(monitor: (f32, f32), n: usize, da_doca: bool) -> Estado {
        let mut e = Estado::novo(false, true);
        e.monitor = monitor;
        e.fixos = vec![Entrada { chave: "a".into(), nome: "Programa A".into(), abrir: "a".into() }];
        e.por_janelas((0..n).map(|h| Janela { h: h as isize + 1, titulo: format!("t{h}"), chave: "a".into(), z: h }).collect(), 1);
        e.montar();
        e.previa = Previa { chave: "a".into(), aberta: true, da_doca, ..Default::default() };
        e
    }
    /// Um nome, imagens ou linhas, conforme quantas são. Nenhuma janela some sem aviso, e a altura cabe em qualquer tela.
    #[test]
    fn a_previa_conta_todas_as_janelas() {
        for m in [(1024.0, 600.0), (1366.0, 768.0), (2560.0, 1440.0)] {
            for da_doca in [false, true] {
                let mut foi_linhas = false;
                for n in 0..60 {
                    let e = com(m, n, da_doca);
                    match modo(&e) {
                        Some(Modo::Nome(x)) => assert!(n == 0 && x == "Programa A"),
                        Some(Modo::Cartoes(l)) => {
                            assert!(l.len() == n && !foi_linhas);
                            assert!(n == 1 || n as f32 * (CARTAO + FOLGA) + FOLGA <= m.0 - 40.0 + 0.1);
                        }
                        Some(Modo::Linhas(l, faltam)) => {
                            foi_linhas = true;
                            assert_eq!(l.len() + faltam, n);
                            assert!(l.len() >= 2 || faltam > 0);
                            assert!(faltam != 1, "{n}: a linha que diz que falta uma podia ser ela");
                        }
                        None => panic!("{n}"),
                    }
                    assert!(altura(&e) <= m.1 - SOBRA, "{m:?} {n}: {}", altura(&e));
                }
                assert!(foi_linhas);
            }
        }
    }
    #[test]
    fn sem_programa_ou_fechando_nao_ha_previa() {
        let mut e = com((1366.0, 768.0), 3, false);
        e.previa.rotulo = Some("Lixeira".into());
        assert!(matches!(modo(&e), Some(Modo::Nome(x)) if x == "Lixeira"));
        e.previa.rotulo = None;
        e.previa.chave = "sumiu".into();
        assert!(modo(&e).is_none());
        e.previa.chave = "a".into();
        assert!(modo(&e).is_some());
        e.previa.aberta = false;
        assert!(modo(&e).is_none(), "ainda espera o ponteiro parar");
        (e.previa.aberta, e.fechando) = (true, true);
        assert!(modo(&e).is_none());
    }
}
