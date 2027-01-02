//! Hora, calendário e avisos. Sem permissão para ler os avisos, fica o calendário e um botão que abre a central do Windows.
use super::realce;
use crate::{
    acao::Acao,
    estado::Estado,
    motor::{
        avisos::{Acesso, Aviso},
        tempo::{self, Data},
    },
};
use winshell::ui::*;

const LADO: f32 = 296.0;
const DIA: f32 = 32.0;
fn mostrado(e: &Estado) -> Data {
    e.hoje.mais_meses(e.mes)
}
pub fn tamanho(e: &Estado) -> (f32, f32) {
    let m = mostrado(e);
    let a = 177.0 + tempo::mes(m.ano, m.mes).len() as f32 * DIA + 20.0;
    if e.acesso == Acesso::Nao {
        (LADO, a + 58.0)
    } else {
        (620.0, a)
    }
}

pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let raio = t.raio(18.0);
    let so = e.acesso == Acesso::Nao;
    let (cal, resto) = if so {
        let mut d = r;
        let b = d.baixo(58.0);
        (d, b)
    } else {
        let mut d = r;
        let c = d.esq(LADO.min(r.l * 0.5));
        (c, d)
    };
    q.d.caixa(cal, raio, CORAL);
    if so {
        q.d.ret(ret(cal.x, cal.base() - raio, cal.l, raio), CORAL);
    } else {
        q.d.ret(ret(cal.direita() - raio, cal.y, raio, cal.a), CORAL);
    }
    calendario(q, e, cal);
    if so {
        let b = resto.recuar_xy(12.0, 10.0);
        if q.botao(id("central"), b, t!("Open Windows notifications"), Botao::Comum) {
            central(e);
        }
    } else {
        avisos(q, e, resto);
    }
}
fn central(e: &mut Estado) {
    e.agir(Acao::Abrir { alvo: "ms-actioncenter:".into(), admin: false });
    e.fechar_painel();
}

fn calendario(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let h = e.hoje;
    let m = mostrado(e);
    let mut d = r.recuar_xy(20.0, 20.0);
    let sem = t!(tempo::SEMANA[h.semana()]);
    q.d.texto(d.topo(20.0), sem, &Estilo::novo(14.0).forte(), TINTA);
    let c = d.topo(72.0);
    q.d.texto(ret(c.x + 1.0, c.y - 8.0, 130.0, 84.0), &h.dia.to_string(), &Estilo::novo(76.0).negrito(), TINTA);
    q.d.texto(ret(c.x + 100.0, c.y + 24.0, c.l - 100.0, 44.0), &e.hora, &Estilo::novo(34.0).negrito().direita(), TINTA);
    // Mês, com as setas. A roda e PgUp/PgDn também trocam de mês.
    let mut l = d.topo(24.0);
    let mut anda = 0;
    for (n, i, p) in [(t!("Next month"), ic::AVANCAR, 1), (t!("Previous month"), ic::VOLTAR, -1)] {
        let b = l.dir(28.0).centro(28.0, 28.0);
        let s = q.tocar(id(n), b, Papel::Botao, n);
        let g = q.liga(id((n, "g")), s.sobre, FIRME);
        q.d.caixa(b, q.t.raio(8.0), TINTA.alfa(0.16 * g));
        q.d.icone(i, b, 16.0, TINTA);
        if s.foco && e.por_teclas {
            q.d.contorno(b, q.t.raio(8.0), TINTA, 2.0);
        }
        if s.clicou {
            anda = p;
        }
    }
    let nome = tf!("{} {}"; t!(tempo::MESES[m.mes as usize - 1]), m.ano);
    let ln = (q.d.largura(&nome, &Estilo::novo(14.0).forte()) + 4.0).min(l.l);
    let volta = ret(l.x, l.y, ln, l.a);
    if e.mes != 0 {
        let s = q.tocar(id("mes atual"), volta, Papel::Botao, t!("Back to today"));
        q.d.linha((volta.x, volta.base() - 2.0), (volta.direita() - 4.0, volta.base() - 2.0), TINTA, if s.sobre { 2.0 } else { 1.0 });
        if s.clicou {
            e.mes = 0;
        }
    }
    q.d.texto(volta, &nome, &Estilo::novo(14.0).forte(), TINTA);
    match super::passos(q, e, id("calendario"), r) {
        0 => {}
        n => anda = -n,
    }
    if q.tecla(Tecla::PGDN, Mods::NADA) {
        anda = 1;
    }
    if q.tecla(Tecla::PGUP, Mods::NADA) {
        anda = -1;
    }
    if q.tecla(Tecla::INICIO, Mods::NADA) {
        e.mes = 0;
    }
    if anda != 0 {
        e.mes = (e.mes + anda).clamp(-1200, 1200);
    }
    d.topo(10.0);
    let col = 22.0;
    let lc = (d.l - col) / 7.0;
    let cab = d.topo(31.0);
    for (i, s) in tempo::SEMANA.iter().enumerate() {
        q.d.texto(ret(cab.x + col + i as f32 * lc, cab.y, lc, cab.a), &inicial(t!(s)), &Estilo::novo(12.5).negrito().centro(), TINTA);
    }
    let v = q.entrada(id(("mes", m.ano, m.mes)), 0.0);
    for (n, semana) in tempo::mes(m.ano, m.mes) {
        let l = d.topo(DIA);
        q.d.texto(ret(l.x - 4.0, l.y, col, l.a), &n.to_string(), &Estilo::novo(10.5).centro(), TINTA.alfa(0.62 * v));
        for (i, dia) in semana.iter().enumerate() {
            let Some(dia) = dia else { continue };
            let c = ret(l.x + col + i as f32 * lc, l.y, lc, l.a);
            let hoje = e.mes == 0 && *dia == h.dia;
            if hoje {
                q.d.caixa(c.centro(lc.min(36.0), DIA), q.t.raio(9.0), TINTA);
            }
            q.d.texto(
                c,
                &dia.to_string(),
                &(if hoje { Estilo::novo(13.0).negrito() } else { Estilo::novo(13.0) }).centro(),
                if hoje { BRANCO } else { TINTA.alfa(v) },
            );
        }
    }
}

fn inicial(nome: &str) -> String {
    nome.chars().take(1).flat_map(char::to_uppercase).collect()
}

/// De quem é o aviso e de quando: a hora dos de hoje, o dia dos outros.
fn origem(a: &Aviso, hoje: Data) -> String {
    match a.quando {
        Some(m) if m.data == hoje => format!("{} · {}", a.programa, a.hora),
        Some(m) => format!("{} · {}", a.programa, tempo::relativo(m, hoje)),
        None => a.programa.clone(),
    }
}
fn avisos(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let mut d = r.recuar_xy(14.0, 0.0);
    let mut cab = d.topo(54.0);
    cab.topo(14.0);
    let n = e.avisos.len();
    if n > 0 {
        let l = q.d.largura(t!("Clear"), &Estilo::novo(14.0)) + 20.0;
        let b = cab.dir(l).centro(l, 30.0);
        let s = q.tocar(id("limpar avisos"), b, Papel::Botao, t!("Clear"));
        realce(q, &s, t.raio(8.0));
        q.d.texto(b, t!("Clear"), &Estilo::novo(14.0).centro(), t.destaque);
        if s.clicou {
            let l = e.avisos.iter().map(|a| a.id).collect();
            e.avisos.clear();
            e.agir(Acao::TirarAvisos(l));
        }
    }
    q.d.texto(cab.recuar_xy(6.0, 0.0), t!("Notifications"), &Estilo::novo(16.0).negrito(), t.texto);
    d.baixo(14.0);
    if e.acesso == Acesso::Lendo {
        return;
    }
    if e.avisos.is_empty() {
        let m = d.meio();
        let v = q.entrada(id("sem avisos"), 0.05);
        q.d.transformar((m.0, m.1 - 30.0), v, 0.0, (0.0, 0.0));
        q.d.circulo((m.0, m.1 - 34.0), 26.0, VERDE);
        q.d.icone(ic::CERTO, ret(m.0 - 16.0, m.1 - 50.0, 32.0, 32.0), 30.0, TINTA);
        q.d.fim_transformar();
        q.d.texto(ret(d.x, m.1 + 6.0, d.l, 24.0), t!("No notifications"), &Estilo::novo(15.0).forte().centro(), t.texto);
        return;
    }
    let l: Vec<Aviso> = e.avisos.clone();
    let lt = d.l - 24.0;
    let medir = |q: &Quadro, a: &Aviso| {
        let at = if a.titulo.is_empty() { 0.0 } else { q.d.altura(&a.titulo, &Estilo::novo(14.0).forte().linhas(), lt).min(38.0) };
        let ax = if a.texto.is_empty() { 0.0 } else { q.d.altura(&a.texto, &Estilo::novo(14.0).linhas(), lt).min(57.0) };
        (at, ax, 36.0 + at + ax + 10.0)
    };
    let alt: Vec<_> = l.iter().map(|a| medir(q, a)).collect();
    let total: f32 = alt.iter().map(|a| a.2 + 4.0).sum();
    let caixa = d;
    if total > d.a {
        d.dir(9.0);
    }
    let k = id("avisos");
    let y0 = q.rolar(k, d, total);
    q.recortar(d);
    let mut y = d.y - y0;
    let mut fora = None;
    for (a, (at, ax, al)) in l.iter().zip(alt) {
        let c = ret(d.x, y, d.l, al);
        y += al + 4.0;
        if c.base() < d.y || c.y > d.base() {
            continue;
        }
        let ka = id(("aviso", a.id));
        let v = q.mola_de(id((ka, "x")), 24.0, 0.0, FIRME);
        let c = c.mover(v, 0.0);
        let s = q.tocar(ka, c, Papel::Item, &format!("{}: {}", a.programa, format!("{} {}", a.titulo, a.texto).trim()));
        let g = q.liga(id((ka, "g")), s.sobre, FIRME);
        q.d.caixa(c, t.raio(12.0), t.campo.misturar(t.ativo, 0.6 * g));
        q.marca_foco(&s, t.raio(12.0));
        let mut i = c.recuar_xy(12.0, 0.0);
        i.topo(11.0);
        let l = i.topo(20.0);
        q.d.texto(ret(l.x, l.y, l.l - 34.0, l.a), &origem(a, e.hoje), &Estilo::novo(12.0), t.fraco);
        i.topo(5.0);
        if at > 0.0 {
            q.d.texto(i.topo(at), &a.titulo, &Estilo::novo(14.0).forte().linhas().no_topo(), t.texto);
        }
        if ax > 0.0 {
            q.d.texto(i.topo(ax), &a.texto, &Estilo::novo(14.0).linhas().no_topo(), t.texto);
        }
        let b = ret(c.direita() - 38.0, c.y + 8.0, 30.0, 30.0);
        let x = q.tocar(id((ka, "tirar")), b, Papel::Botao, &tf!("Dismiss notification from {}"; a.programa));
        realce(q, &x, t.raio(8.0));
        q.d.icone(ic::FECHAR, b, 15.0, t.texto);
        if x.clicou || s.do_meio {
            fora = Some(a.id);
        } else if s.clicou && !a.app.is_empty() {
            e.agir(Acao::Abrir { alvo: format!(r"shell:AppsFolder\{}", a.app), admin: false });
            e.fechar_painel();
        }
    }
    q.soltar();
    super::seguir_foco(q, e, k, d, y0);
    q.barra_rolagem(k, caixa);
    if let Some(i) = fora {
        e.avisos.retain(|a| a.id != i);
        e.agir(Acao::TirarAvisos(vec![i]));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::motor::tempo::Momento;
    #[test]
    fn o_aviso_diz_de_quem_e_de_quando() {
        let hoje = Data { ano: 2026, mes: 12, dia: 25 };
        let de = |data: Data, hora: &str| Aviso { programa: "Chat".into(), app: "chat!App".into(), quando: Some(Momento { data, hora: 23, min: 5 }), hora: hora.into(), ..Default::default() };
        assert_eq!(origem(&de(hoje, "11:05 PM"), hoje), "Chat · 11:05 PM");
        assert_eq!(origem(&de(Data { dia: 24, ..hoje }, "11:05 PM"), hoje), "Chat · Ontem");
        assert_eq!(origem(&Aviso { quando: None, ..de(hoje, "") }, hoje), "Chat");
    }
    #[test]
    fn a_inicial_segue_o_idioma() {
        let l: Vec<String> = tempo::SEMANA.iter().map(|s| inicial(t!(s))).collect();
        assert_eq!(l.concat(), "DSTQQSS");
        assert_eq!(tempo::SEMANA.iter().map(|s| inicial(s)).collect::<String>(), "SMTWTFS");
        assert_eq!((inicial("érico"), inicial("")), ("É".into(), String::new()));
    }
    /// De janeiro para trás e de dezembro para a frente, e a altura certa para os meses de quatro, cinco e seis semanas.
    #[test]
    fn os_meses_andam_e_cabem() {
        let mut e = Estado::novo(false, true);
        e.hoje = Data { ano: 2027, mes: 1, dia: 31 };
        for (m, ano, mes) in [(0, 2027, 1), (-1, 2026, 12), (1, 2027, 2), (11, 2027, 12), (12, 2028, 1), (-13, 2025, 12), (1200, 2127, 1)] {
            e.mes = m;
            let d = mostrado(&e);
            assert_eq!((d.ano, d.mes), (ano, mes), "{m}");
        }
        for acesso in [Acesso::Nao, Acesso::Sim] {
            e.acesso = acesso;
            let mut alturas: Vec<i32> = (0..400).map(|m| (e.mes = m, tamanho(&e).1 as i32).1).collect();
            alturas.sort_unstable();
            alturas.dedup();
            assert_eq!(alturas.len(), 3, "{alturas:?}");
            assert!(*alturas.last().unwrap() < 540);
        }
    }
}
