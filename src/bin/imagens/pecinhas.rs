//! Peças próprias do visualizador: cápsulas pretas que ficam legíveis sobre qualquer foto, réguas brancas e botões grandes. Sem `unsafe`.
use winshell::ui::{quadro::{Estado, Mods, Papel, Tecla}, *};

/// Trilho das réguas sobre o preto das cápsulas.
const TRILHO: Cor = Cor::hex(0x4a4a55);
pub const TINTA_FRACA: Cor = Cor::hex(0xcdcdd8);
pub const VERMELHO: Cor = Cor::hex(0xff8a8e);

/// Os mesmos traços da base, espelhados: girar para a esquerda, refazer e espelhar na vertical.
pub const GIRAR_ESQUERDA: &str = "M5 12a7 7 0 1 0 2-5M7 3v4h4";
pub const REFAZER: &str = "M19 10H9a5 5 0 0 0 0 10h4M15 6l4 4-4 4";
pub const DESFAZER: &str = "M5 10h10a5 5 0 0 1 0 10h-4M9 6l-4 4 4 4";
pub const ESPELHAR_VERTICAL: &str = "M3 12h18M7 9V4l10 5zM7 15v5l10-5z";
pub const ESPELHAR: &str = "M12 3v18M9 7H4l5 10zM15 7h5l-5 10z";
pub const INVERTER: &str = "M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4";
pub const EMBARALHAR: &str = "M4 7h3l9 10h4M4 17h3l2.500-2.800M13.500 9.800L16 7h4M18 4.500L20.500 7 18 9.500M18 14.500l2.500 2.500-2.500 2.500";

/// Fundo preto cheio: o texto branco fica com contraste máximo até sobre neve. O fio claro separa da foto escura.
pub fn capsula(q: &mut Quadro, r: Ret, raio: f32) {
    let raio = q.t.raio(raio);
    q.d.caixa(r, raio, TINTA);
    q.d.contorno(r, raio, BRANCO.alfa(0.12), 1.0);
}
/// Uma cápsula que também segura o mouse, para o clique entre dois botões não chegar à foto.
pub fn capsula_presa(q: &mut Quadro, chave: &'static str, r: Ret, raio: f32) { q.tocar(id((chave, "fundo")), r, Papel::Area, ""); capsula(q, r, raio); }

#[derive(Clone, Copy)]
pub struct Visual { pub cor: Cor, /// Preenche o desenho em vez de só traçar.
    pub cheio: bool, pub ligado: bool, pub tam: f32 }
impl Default for Visual { fn default() -> Self { Visual { cor: BRANCO, cheio: false, ligado: false, tam: 21.0 } } }

/// Botão só com desenho, como os da barra da prévia.
pub fn botao(q: &mut Quadro, chave: Id, r: Ret, icone: &str, nome: &str, a: Visual) -> Resposta {
    let s = q.tocar(chave, r, Papel::Botao, nome);
    let g = q.liga(id((chave, "g")), s.sobre, FIRME);
    let l = q.liga(id((chave, "l")), a.ligado, FIRME);
    let e = q.mola(id((chave, "e")), if s.segura { 0.86 } else if s.sobre { 1.1 } else { 1.0 }, SALTO);
    let raio = q.t.raio(12.0).min(r.a / 3.5);
    let fundo = Cor::hex(0x33333e);
    q.d.caixa(r, raio, fundo.alfa(g.max(l).clamp(0.0, 1.0)));
    if a.ligado { q.estado(chave, Estado::Ligado(true)); }
    q.d.transformar(r.meio(), e, 0.0, (0.0, 0.0));
    if a.cheio { q.d.forma(icone, (24.0, 24.0), r.centro(a.tam, a.tam), a.cor); }
    q.d.icone_em(icone, r, a.tam, a.cor, 2.2, 1.0);
    q.d.fim_transformar();
    q.marca_foco(&s, raio);
    q.dica(&s, nome);
    s
}
/// O mesmo lugar, sem poder tocar.
pub fn botao_apagado(q: &mut Quadro, r: Ret, icone: &str, tam: f32) { q.d.icone_em(icone, r, tam, Cor::hex(0x62626e), 2.2, 1.0); }

/// Texto que se clica: amarelo quando `principal`, senão só o fundo ao passar o mouse.
pub fn botao_texto(q: &mut Quadro, chave: Id, r: Ret, texto: &str, principal: bool) -> bool {
    let s = q.tocar(chave, r, Papel::Botao, texto);
    let g = q.liga(id((chave, "g")), s.sobre, FIRME);
    let e = q.mola(id((chave, "e")), if s.segura { 0.95 } else { 1.0 }, SALTO);
    let raio = q.t.raio(10.0);
    let (fundo, tinta) = if principal { (q.t.destaque.misturar(BRANCO, 0.2 * g), q.t.no_destaque) } else { (Cor::hex(0x33333e).alfa(g), BRANCO) };
    q.d.caixa(r.escalar(e), raio, fundo);
    q.d.texto(r.recuar_xy(6.0, 0.0), texto, &Estilo::novo(14.0).forte().centro(), tinta);
    q.marca_foco(&s, raio);
    s.clicou
}
pub fn largura_do_botao(q: &Quadro, t: &str) -> f32 { q.d.largura(t, &Estilo::novo(14.0).forte()) + 32.0 }

/// Régua branca de 0 a 1. Com `centro`, o valor neutro é o meio e a barra cheia sai dele. Clique duplo volta ao neutro.
pub fn regua(q: &mut Quadro, chave: Id, r: Ret, nome: &str, valor: f32, centro: bool) -> Option<f32> {
    let s = q.tocar(chave, r, Papel::Deslizador, nome);
    q.estado(chave, Estado::Valor(valor.clamp(0.0, 1.0)));
    let trilho = ret(r.x + 8.0, r.meio().1 - 3.0, (r.l - 16.0).max(1.0), 6.0);
    let mut novo = None;
    if s.segura {
        if let Some(p) = q.rato() {
            let v = ((p.0 - trilho.x) / trilho.l).clamp(0.0, 1.0);
            novo = Some(if centro && (v - 0.5).abs() * trilho.l < 4.0 { 0.5 } else { v });
        }
    }
    if s.duplo && centro { novo = Some(0.5); }
    if s.foco {
        for (t, d) in [(Tecla::ESQ, -1.0), (Tecla::BAIXO, -1.0), (Tecla::DIR, 1.0), (Tecla::CIMA, 1.0)] {
            if q.tecla(t, Mods::NADA) { novo = Some(valor + d * if centro { 0.01 } else { 0.05 }); }
        }
    }
    if let Some(v) = q.roda(r) { novo = Some(valor + v * 0.02); }
    let novo = novo.map(|v| v.clamp(0.0, 1.0));
    let v = novo.unwrap_or(valor).clamp(0.0, 1.0);
    let g = q.liga(id((chave, "g")), s.sobre || s.segura, SALTO);
    let x = trilho.x + trilho.l * v;
    q.d.caixa(trilho, 3.0, TRILHO);
    let de = if centro { trilho.meio().0 } else { trilho.x };
    q.d.caixa(ret(de.min(x), trilho.y, (x - de).abs(), 6.0), 3.0, BRANCO);
    if centro { q.d.caixa(ret(de - 1.0, trilho.y - 4.0, 2.0, 14.0), 1.0, TINTA_FRACA); }
    q.d.circulo((x, trilho.meio().1), 7.0 + 2.0 * g, BRANCO);
    q.marca_foco(&s, q.t.raio(6.0));
    novo.filter(|n| (*n - valor).abs() > 1e-5)
}

/// Um arco que gira enquanto se espera.
pub fn girando(q: &mut Quadro, (x, y): (f32, f32), raio: f32, c: Cor) {
    let t = if q.t.ap.movimento { q.animar(); (q.agora * 0.9).fract() as f32 } else { 0.0 };
    q.d.arco((x, y), raio, 0.0, 1.0, c.alfa(0.25), 2.6);
    q.d.arco((x, y), raio, t, t + 0.28, c, 2.6);
}

/// Janela por cima de tudo, com título. Devolve a área de dentro e se pediram para fechar.
pub fn moldura(q: &mut Quadro, chave: &'static str, titulo: &str, l: f32, a: f32) -> (Ret, bool) {
    let mut fora = q.modal(id(chave));
    if q.tecla_crua(Tecla::ESC, Mods::NADA) { fora = true; }
    let v = q.mola_de(id((chave, "abre")), 0.0, 1.0, FIRME).clamp(0.0, 1.0);
    q.d.ret(q.area, Cor::hex(0x000000).alfa(0.55 * v));
    let r = q.area.centro(l.min(q.area.l - 32.0), a.min(q.area.a - 32.0)).mover(0.0, 18.0 * (1.0 - v));
    q.tocar(id((chave, "caixa")), r, Papel::Area, titulo);
    let raio = q.t.raio(16.0);
    // Mais escuro que o sólido do tema: os campos e os botões precisam se destacar aqui dentro.
    q.d.caixa(r, raio, TINTA.misturar(q.t.solido, 0.35));
    q.d.contorno(r, raio, q.t.borda, 1.0);
    let mut d = r.recuar(24.0);
    let mut t = d.topo(28.0);
    let x = t.dir(36.0);
    if q.botao_icone(id((chave, "x")), x.centro(36.0, 36.0), ic::FECHAR, t!("Close"), false).clicou { fora = true; }
    let c = q.t.texto;
    q.d.texto(t, titulo, &Estilo::novo(20.0).negrito(), c);
    d.topo(18.0);
    (d, fora)
}
