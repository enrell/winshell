//! O painel de uso: o que o computador está gastando agora, sem abrir o gerenciador. Processador e memória grandes, placa de vídeo, disco
//! e rede pequenos, e quem gasta mais.
use super::{icone_app, realce, Tam};
use crate::{
    acao::Acao,
    estado::Estado,
    motor::{
        uso::{Detalhe, Gasto, GUARDA, MAIORES},
        Entrada,
    },
};
use winshell::{
    processos::{calor::Peca, duracao, em_graus, por_segundo, tamanho},
    ui::*,
};

const BORDA: f32 = 14.0;
const GRANDE: f32 = 128.0;
const PEQUENO: f32 = 74.0;
const LINHA: f32 = 38.0;
pub const LARGURA: f32 = 396.0;
pub const ALTURA: f32 = BORDA + GRANDE + 8.0 + PEQUENO + 14.0 + 34.0 + 6.0 + MAIORES as f32 * LINHA + 8.0 + 38.0 + 10.0;

pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let k = id("uso");
    let y0 = q.rolar(k, r, ALTURA);
    let mut d = ret(r.x + BORDA, r.y + BORDA - y0, r.l - 2.0 * BORDA, ALTURA);
    let det = e.detalhe.clone().unwrap_or_default();
    let sabe = e.detalhe.is_some();
    grandes(q, e, d.topo(GRANDE), &det, sabe);
    d.topo(8.0);
    pequenos(q, d.topo(PEQUENO), &det, sabe);
    d.topo(14.0);
    quem(q, e, &mut d, &det, sabe);
    d.topo(8.0);
    pe(q, e, d.topo(38.0), &det, sabe);
    super::seguir_foco(q, e, k, r, y0);
    if ALTURA > r.a + 1.0 {
        q.barra_rolagem(k, r);
    }
}
fn calor(d: &Detalhe, p: Peca) -> Option<String> {
    d.geral.calores.iter().filter(|c| c.peca == p).map(|c| c.graus).reduce(f64::max).map(em_graus)
}
/// Dois blocos de cor cheia, cada um com os últimos dois minutos.
fn grandes(q: &mut Quadro, e: &Estado, r: Ret, det: &Detalhe, sabe: bool) {
    let h: Vec<(u8, u8)> = e.historia.lock().map(|h| h.iter().copied().collect()).unwrap_or_default();
    let g = &det.geral;
    let l = (r.l - 8.0) / 2.0;
    let raio = q.t.raio(14.0);
    let cpu = g.ghz.map(|x| winshell::idioma::decimal(format!("{x:.1} GHz"))).into_iter().chain(calor(det, Peca::Processador)).collect::<Vec<_>>().join("  ·  ");
    let mem = if sabe { tf!("{} of {}"; tamanho(g.memoria_usada as f64), tamanho(g.memoria_total as f64)) } else { String::new() };
    for (i, (nome, v, cor, sub)) in [(t!("Processor"), e.uso.0, AZUL, cpu), (t!("Memory"), e.uso.1, VIOLETA, mem)].into_iter().enumerate() {
        let b = ret(r.x + i as f32 * (l + 8.0), r.y, l, r.a);
        q.d.caixa(b, raio, cor);
        // O gráfico encosta nas bordas: recorta junto com os cantos.
        q.d.camada(b, raio, 1.0);
        let area = ret(b.x, b.base() - 46.0, b.l, 46.0);
        let v2: Vec<f32> = h.iter().map(|x| if i == 0 { x.0 } else { x.1 } as f32 / 100.0).collect();
        q.d.grafico(area, &v2, GUARDA, cor.misturar(TINTA, 0.24), cor.misturar(TINTA, 0.8));
        q.d.fim_camada();
        let d = b.recuar_xy(14.0, 10.0);
        q.d.texto(ret(d.x, d.y, d.l, 18.0), nome, &Estilo::novo(13.0).forte(), TINTA);
        let k = q.mola(id(("uso n", i)), v as f32, FIRME);
        q.d.texto(ret(d.x, d.y + 15.0, d.l, 38.0), &format!("{:.0}%", k.max(0.0)), &Estilo::novo(30.0).negrito(), TINTA);
        q.d.texto(ret(d.x, d.y + 52.0, d.l, 18.0), &sub, &Estilo::novo(12.5).forte(), TINTA);
        let s = q.tocar(id(("uso bloco", i)), b, Papel::Area, &format!("{nome}: {v}%, {sub}"));
        q.dica(&s, t!("The last two minutes"));
    }
}
fn pequenos(q: &mut Quadro, r: Ret, det: &Detalhe, sabe: bool) {
    let t = q.t;
    let g = &det.geral;
    let l = (r.l - 16.0) / 3.0;
    let por = |v: Option<f64>| v.map_or("–".to_string(), |v| format!("{v:.0}%"));
    let blocos = [
        (t!("Graphics"), VERDE, por(g.gpu), calor(det, Peca::Video).unwrap_or_default(), g.gpu),
        (t!("Disk"), LARANJA, por(g.disco), por_segundo(g.lendo + g.gravando), g.disco),
        (t!("Network"), CORAL, format!("↓ {}", curta(g.baixando)), format!("↑ {}", por_segundo(g.enviando)), None),
    ];
    for (i, (nome, cor, valor, sub, parte)) in blocos.into_iter().enumerate() {
        let b = ret(r.x + i as f32 * (l + 8.0), r.y, l, r.a);
        q.d.caixa(b, t.raio(12.0), t.campo);
        let d = b.recuar_xy(12.0, 8.0);
        q.d.circulo((d.x + 4.0, d.y + 9.0), 4.0, cor);
        q.d.texto(ret(d.x + 14.0, d.y, d.l - 14.0, 18.0), nome, &Estilo::novo(12.5).forte(), t.fraco);
        if sabe {
            q.d.texto(ret(d.x, d.y + 17.0, d.l, 24.0), &valor, &Estilo::novo(if parte.is_none() && i == 2 { 15.0 } else { 19.0 }).negrito(), t.texto);
            q.d.texto(ret(d.x, d.y + 41.0, d.l, 17.0), &sub, &Estilo::novo(12.0), t.fraco);
        }
        let s = q.tocar(id(("uso pequeno", i)), b, Papel::Area, &format!("{nome}: {valor} {sub}"));
        match i {
            1 if sabe => q.dica(&s, &tf!("Reading {}, writing {}"; por_segundo(g.lendo), por_segundo(g.gravando))),
            0 if g.gpu_memoria.is_some() => q.dica(&s, &tf!("Graphics card memory: {}"; tamanho(g.gpu_memoria.unwrap_or(0) as f64))),
            _ => {}
        }
    }
}
/// Sem casas decimais quando já não faz falta: o bloco é estreito.
fn curta(v: f64) -> String {
    let t = por_segundo(v);
    if t.chars().take_while(|c| c.is_ascii_digit()).count() >= 2 {
        if let (Some(i), Some(f)) = (t.find([',', '.']), t.find(' ')) {
            return format!("{}{}", &t[..i], &t[f..]);
        }
    }
    t
}
fn quem(q: &mut Quadro, e: &mut Estado, d: &mut Ret, det: &Detalhe, sabe: bool) {
    let t = q.t;
    let mut c = d.topo(34.0);
    let nomes = [t!("Processor"), t!("Memory")];
    let ls = nomes.iter().map(|n| q.d.largura(n, &Estilo::novo(14.0).forte())).fold(0.0, f32::max) * 2.0 + 56.0;
    let seg = c.dir(ls.min(c.l * 0.7));
    q.d.texto(c, t!("Using the most"), &Estilo::novo(14.0).negrito(), t.texto);
    if let Some(n) = q.segmentos(id("uso por"), seg, &nomes, e.por_memoria as usize) {
        e.por_memoria = n == 1;
    }
    d.topo(6.0);
    let l = &det.maiores[e.por_memoria as usize];
    let maior = l.iter().map(|g| peso(g, e.por_memoria)).fold(if e.por_memoria { 1.0 } else { 10.0 }, f64::max);
    let area = d.topo(MAIORES as f32 * LINHA);
    if !sabe {
        q.d.texto(area, t!("Measuring…"), &Estilo::novo(13.5).centro(), t.fraco);
        return;
    }
    let cor = if e.por_memoria { VIOLETA } else { AZUL };
    for (i, g) in l.iter().enumerate() {
        let b = ret(area.x - 6.0, area.y + i as f32 * LINHA, area.l + 12.0, LINHA);
        let valor = if e.por_memoria { tamanho(g.memoria as f64) } else { winshell::idioma::decimal(format!("{:.1}%", g.cpu)) };
        let s = q.tocar(id(("gasto", &g.caminho, &g.nome)), b, Papel::Item, &format!("{}, {valor}", g.nome));
        realce(q, &s, t.raio(8.0));
        let mut m = b.recuar_xy(6.0, 0.0);
        let i = m.esq(24.0).centro(24.0, 24.0);
        if g.caminho.is_empty() {
            q.d.icone(ic::AJUSTES, i, 20.0, t.fraco);
        } else {
            icone_app(q, e, &Entrada { chave: g.caminho.to_lowercase(), nome: g.nome.clone(), abrir: g.caminho.clone() }, i, Tam::Barra);
        }
        m.esq(12.0);
        let v = m.dir(70.0);
        q.d.texto(v, &valor, &Estilo::novo(13.5).forte().direita(), t.texto);
        let barra = m.dir(64.0).centro(56.0, 6.0);
        m.dir(6.0);
        q.d.caixa(barra, 3.0, t.campo);
        let k = q.mola(id(("gasto v", &g.caminho, &g.nome, e.por_memoria)), (peso(g, e.por_memoria) / maior) as f32, FIRME).clamp(0.0, 1.0);
        if k > 0.01 {
            q.d.caixa(ret(barra.x, barra.y, (barra.l * k).max(6.0), barra.a), 3.0, cor);
        }
        q.d.texto(m, &g.nome, &Estilo::novo(14.0), t.texto);
        if s.clicou {
            e.agir(g.janela.map_or(Acao::Gerenciador, Acao::Trazer));
            e.fechar_painel();
        }
    }
}
fn peso(g: &Gasto, memoria: bool) -> f64 {
    if memoria {
        g.memoria as f64
    } else {
        g.cpu
    }
}
fn pe(q: &mut Quadro, e: &mut Estado, r: Ret, det: &Detalhe, sabe: bool) {
    let t = q.t;
    let mut d = r;
    let nome = t!("Task manager");
    let b = d.dir(q.d.largura(nome, &Estilo::novo(14.0).forte()) + 36.0);
    if q.botao(id("gerenciador"), b, nome, Botao::Comum) {
        e.agir(Acao::Gerenciador);
        e.fechar_painel();
    }
    if sabe {
        q.d.texto(d, &tf!("On for {}"; duracao(det.geral.ligado_ha)), &Estilo::novo(13.0), t.fraco);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn velocidade_curta() {
        for (v, t) in [(0.0, "0 KB/s"), (2.6e6, "2.5 MB/s"), (26e6, "24 MB/s"), (9e8, "858 MB/s")] {
            assert_eq!(curta(v).replace(',', "."), t);
        }
    }
}
