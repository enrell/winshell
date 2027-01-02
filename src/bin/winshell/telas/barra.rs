//! A barra: uma faixa de ponta a ponta no topo, montada com os módulos que você escolheu nos Ajustes, em três lados.
use super::{energia, icone_app, icone_bandeja, passos, pilha, rapido, Tam};
use crate::{
    acao::Acao,
    estado::{Estado, Painel, Previa, Vaga},
    motor::tempo,
};
use std::collections::HashMap;
use winshell::{atalhos::Fixo, barra::PLUGIN, plugins::Classe, ui::*};

const ICONE: f32 = 32.0;
const VAGA: f32 = 40.0;
const AREA: f32 = 30.0;
/// Respiro dos lados de cada módulo.
const LADO: f32 = 12.0;
/// A barrinha de um medidor e o vão até o número.
const MEDIDOR: f32 = 13.0;
/// O botão da versão nova.
const NOVA: &str = "#nova";
const TITULO: Estilo = Estilo::novo(14.0).forte();
const NUMERO: Estilo = Estilo::novo(14.0).forte();
const NOME: Estilo = Estilo::novo(14.5).negrito();
/// Quanto o ponteiro precisa ficar parado para a prévia abrir, e quanto ela espera antes de sumir.
pub const DEMORA: f64 = 0.35;
pub const DESPEDE: f64 = 0.28;

/// O que os módulos juntam enquanto são desenhados.
struct Obra {
    anc: Ancoras,
    /// Peças que as setas do teclado percorrem, da esquerda para a direita, e onde estão.
    ids: Vec<(Id, Ret)>,
    dica: Option<(String, Option<String>, Ret)>,
}

/// Quais programas aparecem quando não cabem todos: os primeiros, trocando o último pelo que está na frente.
fn escolher(total: usize, cabem: usize, frente: Option<usize>) -> (Vec<usize>, usize) {
    if total <= cabem {
        return ((0..total).collect(), 0);
    }
    let n = cabem.saturating_sub(1);
    let mut v: Vec<usize> = (0..n).collect();
    if let (Some(f), Some(u)) = (frente, v.last_mut()) {
        if f >= n {
            *u = f;
        }
    }
    (v, total - n)
}
/// Os que cabem em `l`. Sobrando lugar, eles ainda param em pouco mais de um terço da tela.
fn quais(e: &Estado, l: f32) -> (Vec<usize>, usize) {
    let frente = e.vagas.iter().position(|v| v.janelas.iter().any(|j| j.h == e.frente));
    escolher(e.vagas.len(), ((l.min(e.monitor.0 * 0.36) - 8.0) / VAGA).max(1.0) as usize, frente)
}
fn volume(e: &Estado) -> String {
    format!("{:.0}", rapido::nivel(e) * 100.0)
}
fn da_frente(e: &Estado) -> Option<(crate::motor::Entrada, String)> {
    let j = e.janelas.iter().find(|j| j.h == e.frente)?;
    Some((e.vaga(&j.chave)?.app.clone(), j.titulo.clone()))
}
fn nome_da_area(e: &Estado, i: usize) -> String {
    e.areas.nomes.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| (i + 1).to_string())
}
fn largura_da_area(q: &Quadro, e: &Estado, i: usize) -> f32 {
    (q.d.largura(&nome_da_area(e, i), &NUMERO) + 18.0).clamp(AREA, 130.0)
}
/// Quanto cada módulo ocupa. Zero: não tem o que mostrar.
fn largura(q: &Quadro, e: &Estado, m: &str) -> f32 {
    match m {
        "menu" => e.barra.altura as f32 + 6.0,
        "areas" => (0..e.areas.nomes.len()).map(|i| largura_da_area(q, e, i) + 4.0).sum::<f32>() + if e.rolaveis { 0.0 } else { AREA } + LADO,
        "aplicativo" => da_frente(e).map_or(0.0, |(a, _)| (q.d.largura(&a.nome, &NOME) + 2.0 * LADO + 1.0).min(260.0)),
        "janela" => da_frente(e).map_or(0.0, |(_, t)| (q.d.largura(&t, &TITULO) + 32.0 + 2.0 * LADO).min(460.0)),
        "programas" => {
            let (v, s) = quais(e, e.monitor.0);
            (v.len() + (s > 0) as usize) as f32 * VAGA + 8.0
        }
        "relogio" => {
            let (sem, dia) = e.hoje.curta();
            let avisos = if e.avisos.is_empty() { 0.0 } else { 30.0 };
            q.d.largura(&e.hora, &hora()) + 10.0 + q.d.largura(&format!("{sem}, {dia}"), &Estilo::novo(13.0)) + 2.0 * LADO + avisos + 2.0
        }
        "uso" => 2.0 * LADO + 2.0 * MEDIDOR + 12.0 + q.d.largura(&format!("{}%", e.uso.0), &NUMERO) + q.d.largura(&format!("{}%", e.uso.1), &NUMERO),
        "copias" if e.copias.a_mostra => VAGA,
        NOVA => 2.0 * LADO + 26.0 + q.d.largura(t!("Update"), &NUMERO),
        "bandeja" => {
            let (v, o) = e.icones_da_bandeja();
            (v.len() + seta_da_bandeja(e, &o) as usize) as f32 * ICONE
        }
        "estado" => {
            let mut l = 2.0 * LADO + 20.0;
            if e.som.is_some() {
                l += 14.0 + 20.0 + 7.0 + q.d.largura(&volume(e), &NUMERO).max(16.0);
            }
            if let Some(b) = e.bateria {
                l += 14.0 + 20.0 + 7.0 + q.d.largura(&b.carga.to_string(), &NUMERO);
            }
            l
        }
        _ => match m.strip_prefix(PLUGIN).and_then(|p| e.saidas_plugins.get(p)) {
            Some(s) if !s.texto.is_empty() => (q.d.largura(&s.texto, &NUMERO) + 2.0 * LADO + 1.0).min(360.0),
            _ => 0.0,
        },
    }
}
/// A seta dos escondidos fica enquanto o painel deles existe, mesmo que o último tenha acabado de ir para a barra.
fn seta_da_bandeja(e: &Estado, escondidos: &[usize]) -> bool {
    !escondidos.is_empty() || e.painel == Some(Painel::Bandeja)
}
fn hora() -> Estilo {
    Estilo::novo(17.0).negrito()
}

/// `o` é onde a janela começa no monitor; `some` é quanto a barra está escondida, de 0 a 1. Devolve a área que recebe o mouse.
pub fn desenhar(q: &mut Quadro, e: &mut Estado, o: (f32, f32), some: f32) -> Ret {
    // Visto antes das peças: quem recebe o clique fica com o evento, e o aperto acaba do mesmo jeito.
    let soltou = matches!(q.evento(), Some(Evento::Solta { .. }));
    if let Some(Evento::Aperta { .. }) = q.evento() {
        e.aperto(true);
    }
    let alto = e.barra.altura as f32;
    let alvo = ret(0.0, 0.0, e.monitor.0, alto);
    if e.dock != alvo {
        e.dock = alvo;
        e.mudou = true;
    }
    let r = ret(-o.0, -o.1 - some * (alto + 2.0), e.monitor.0, alto);
    let t = q.t;
    let fundo = q.tocar(id("barra"), r, Papel::Area, t!("Bar"));
    q.vidro(r, 0.0);
    q.d.ret(r, t.fundo.alfa(t.fundo.a * e.opacidade));
    q.d.ret(ret(r.x, r.base() - 1.0, r.l, 1.0), t.borda);
    if fundo.direito {
        let x = q.rato().map_or(r.meio().0, |p| p.0);
        e.ancoras.insert("#direito".into(), ret(x + o.0, 0.0, 0.0, alto));
        e.alternar_painel(Painel::Barra);
    }
    if fundo.apertou && e.painel.is_some() {
        e.fechar_painel();
    }
    let mut lados = e.barra.lados.clone();
    // Não é um módulo seu: aparece antes dos da direita, e só enquanto houver o que atualizar.
    if e.nova.is_some() {
        lados[2].insert(0, NOVA.into());
    }
    let med: Vec<Vec<(String, f32)>> =
        lados.iter().map(|l| l.iter().map(|m| (m.clone(), largura(q, e, m))).filter(|x| x.1 > 0.0).collect()).collect();
    let soma = |l: &[(String, f32)]| l.iter().map(|x| x.1).sum::<f32>();
    let (dir, meio) = (soma(&med[2]), soma(&med[1]));
    // O meio é o meio da tela, a não ser que a direita precise do lugar. A esquerda encolhe antes de encostar.
    let x_dir = r.direita() - dir;
    let x_meio = (r.meio().0 - meio / 2.0).min(x_dir - meio).max(r.x);
    let mut ob = Obra { anc: Ancoras { m: HashMap::new(), o }, ids: vec![], dica: None };
    for (l, x0, fim) in [(0, r.x, if meio > 0.0 { x_meio } else { x_dir } - 8.0), (1, x_meio, x_dir), (2, x_dir.max(r.x), r.direita())] {
        let mut x = x0;
        for (i, (m, larg)) in med[l].iter().enumerate() {
            // O título fica com o que sobrar. Os programas encolhem também, mas só quando nem sem o título caberiam.
            let depois = |sem: &str| med[l][i + 1..].iter().filter(|x| x.0 != sem).map(|x| x.1).sum::<f32>();
            let larg = match &**m {
                "janela" => larg.min(fim - x - depois("")).max(0.0),
                "programas" if fim - x - depois("janela") >= VAGA + 8.0 => larg.min((((fim - x - depois("janela")) - 8.0) / VAGA).floor() * VAGA + 8.0),
                _ => *larg,
            };
            if larg < 24.0 || x + larg > fim + 9.0 {
                continue;
            }
            // Um módulo que muda de tamanho empurra os vizinhos com mola.
            let vx = q.mola(id(("modulo x", m)), x - r.x, FIRME) + r.x;
            let b = ret(vx, r.y, larg, r.a);
            modulo(q, e, m, b, &mut ob);
            x += larg;
        }
    }
    let aberto = e.painel.as_ref().map(super::ancora);
    super::trocar_ancoras(&mut e.ancoras, ob.anc.m, &["#direito", aberto.unwrap_or("")]);
    if soltou {
        e.aperto(false);
    }
    dica(q, e, ob.dica, o, false);
    teclado(q, e, &ob.ids, o.0);
    ret(-o.0, -o.1, e.monitor.0, alto)
}
struct Ancoras {
    m: HashMap<String, Ret>,
    o: (f32, f32),
}
impl Ancoras {
    fn por(&mut self, n: &str, r: Ret) {
        self.m.insert(n.into(), ret((r.x + self.o.0).round(), (r.y + self.o.1).round(), r.l, r.a));
    }
}

/// O sinal de quem espera você digitar: uma seta e um cursor, em uma caixa de 38 × 38. Aberto, o cursor deitado fica em pé, como no campo.
fn sinal(d: &Desenho, r: Ret, escala: f32, em_pe: f32) {
    let (mx, my) = r.meio();
    let p = |x: f32, y: f32| (mx + (x - 19.0) * escala, my + (y - 19.0) * escala);
    d.pontos(&[p(6.0, 8.0), p(17.0, 19.0), p(6.0, 30.0)], AMARELO, 6.5 * escala);
    let (sen, cos) = (em_pe * std::f32::consts::FRAC_PI_2).sin_cos();
    let (cx, cy, meio) = (27.5, 30.0 - 11.0 * em_pe, 5.0 + 6.0 * em_pe);
    d.linha(p(cx - meio * cos, cy - meio * sen), p(cx + meio * cos, cy + meio * sen), CORAL, 6.5 * escala);
}
/// Quem está com o teclado, no modo de andar pela barra (Win+T).
fn marca(q: &mut Quadro, e: &Estado, s: &Resposta, b: Ret) {
    if e.teclado && s.foco {
        super::anel(q, b.recuar(3.0), q.t.raio(8.0));
    }
}
/// Para quem tem menu próprio: com o teclado na barra, a seta para cima ou para baixo e a tecla de menu valem o botão direito.
fn com_menu(q: &mut Quadro, e: &Estado, s: Resposta) -> Resposta {
    let direito = s.direito || e.teclado && s.foco && tecla_de_menu(q);
    Resposta { direito, ..s }
}
fn tecla_de_menu(q: &mut Quadro) -> bool {
    [Tecla::CIMA, Tecla::BAIXO, Tecla::MENU].into_iter().any(|t| q.tecla(t, Mods::NADA))
}
fn fundo_botao(q: &mut Quadro, s: &Resposta, r: Ret, aberto: bool) {
    let t = q.t;
    let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
    let a = q.liga(id((s.id, "a")), aberto, FIRME);
    let r = r.recuar_xy(2.0, 4.0);
    let raio = t.raio(8.0);
    q.d.caixa(r, raio, t.sobre.alfa(t.sobre.a * g * (1.0 - a)));
    q.d.caixa(r, raio, t.ativo.alfa(t.ativo.a * a));
    if aberto {
        q.estado(s.id, winshell::ui::Estado::Ligado(true));
    }
}

/// Um programa: ícone que sobe com o mouse e uma marca por janela.
fn modulo(q: &mut Quadro, e: &mut Estado, m: &str, b: Ret, ob: &mut Obra) {
    match m {
        "menu" => menu(q, e, b, ob),
        "areas" => areas(q, e, b, ob),
        "aplicativo" => aplicativo(q, e, b, ob),
        "janela" => janela(q, e, b, ob),
        "programas" => programas(q, e, b, ob),
        "relogio" => relogio(q, e, b, ob),
        "uso" => uso(q, e, b, ob),
        "bandeja" => bandeja(q, e, b, &mut ob.anc, &mut ob.ids, &mut ob.dica),
        "copias" => copias(q, e, b, ob),
        NOVA => nova(q, e, b, ob),
        "estado" => estado(q, e, b, &mut ob.anc, &mut ob.ids, &mut ob.dica),
        _ => {
            if let Some(p) = m.strip_prefix(PLUGIN) {
                plugin(q, e, p, b, ob);
            }
        }
    }
}

fn menu(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let s = q.tocar(id("iniciar"), b, Papel::Botao, if e.mac() { t!("System") } else { t!("Launcher") });
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    // No jeito macOS este é o menu do sistema: o lançador mora no Dock.
    let p = if e.mac() { Painel::Sistema } else { Painel::Iniciar };
    let aberto = e.aberto(&p);
    if aberto {
        q.estado(s.id, winshell::ui::Estado::Ligado(true));
    }
    if s.clicou {
        e.alternar_painel(p);
    }
    if s.sobre {
        ob.dica = Some(("#iniciar".into(), Some(if e.mac() { t!("System") } else { t!("Search and open") }.into()), b));
    }
    let em_pe = q.mola(id("iniciar em pe"), aberto as u8 as f32, SALTO);
    let sobe = q.mola(id("iniciar sobe"), if s.segura { 0.88 } else if s.sobre { 1.1 } else { 1.0 }, SALTO);
    let lado = (b.a * 0.56).round();
    sinal(q.d, b.centro(38.0, 38.0), sobe * lado / 38.0, em_pe);
    ob.anc.por("#iniciar", b);
}

/// Uma marca por área de trabalho. A da vez desliza de uma para a outra.
fn areas(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let t = q.t;
    let alto = (b.a - 16.0).min(30.0);
    let raio = t.raio(8.0);
    let n = e.areas.nomes.len();
    let casas: Vec<Ret> = (0..n)
        .scan(b.x + LADO / 2.0, |x, i| {
            let l = largura_da_area(q, e, i);
            let r = ret(*x, b.y, l, b.a);
            *x += l + 4.0;
            Some(r)
        })
        .collect();
    if let Some(c) = casas.get(e.areas.atual) {
        let x = q.mola(id("area x"), c.x - b.x, FIRME) + b.x;
        let l = q.mola(id("area l"), c.l, FIRME);
        q.d.caixa(ret(x, b.y, l, b.a).centro(l, alto), raio, t.destaque);
    }
    for (i, c) in casas.iter().enumerate() {
        let nome = nome_da_area(e, i);
        let atual = i == e.areas.atual;
        let s = q.tocar(id(("area", i)), *c, Papel::Botao, &tf!("Workspace {nome}", nome));
        q.estado(s.id, winshell::ui::Estado::Escolhido(atual));
        ob.ids.push((s.id, s.ret));
        marca(q, e, &s, *c);
        let g = q.liga(id((s.id, "g")), s.sobre && !atual, FIRME);
        q.d.caixa(c.centro(c.l, alto), raio, t.sobre.alfa(t.sobre.a * g));
        let k = q.liga(id((s.id, "k")), atual, FIRME).clamp(0.0, 1.0);
        q.d.texto(*c, &nome, &NUMERO.centro(), t.fraco.misturar(t.no_destaque, k));
        if s.clicou && !atual {
            e.agir(Acao::Area(e.areas.atual, i));
        }
        if s.do_meio && atual && n > 1 && !e.rolaveis {
            e.agir(Acao::FecharArea);
        }
        if s.sobre {
            let d = if e.rolaveis && i < 9 {
                format!("{} · Win + {}", tf!("Workspace {nome}", nome), i + 1)
            } else if atual && n > 1 { tf!("Workspace {nome}. Middle-click closes it; its windows move to the one beside it", nome) } else { tf!("Workspace {nome}", nome) };
            ob.dica = Some((format!("#area{i}"), Some(d), *c));
        }
    }
    rodar_areas(q, e, b, n);
    // As áreas dos modos de arrumação são abertas pelo teclado.
    if e.rolaveis {
        return;
    }
    // A próxima, ainda vazia: um clique cria.
    let c = ret(b.direita() - AREA - LADO / 2.0, b.y, AREA, b.a);
    let s = q.tocar(id("area nova"), c, Papel::Botao, t!("New workspace"));
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, c);
    let g = q.liga(id("area nova g"), s.sobre, SALTO);
    q.d.icone(ic::MAIS, c, 10.0 + 6.0 * g, t.fraco.misturar(t.texto, g.clamp(0.0, 1.0)));
    if s.clicou {
        e.agir(Acao::NovaArea);
    }
    if s.sobre {
        ob.dica = Some(("#areanova".into(), Some(t!("New workspace").into()), c));
    }
}
fn rodar_areas(q: &mut Quadro, e: &mut Estado, b: Ret, n: usize) {
    let passos = passos(q, e, id("areas"), b);
    let para = (e.areas.atual as i32 - passos).clamp(0, n.max(1) as i32 - 1) as usize;
    if passos != 0 && para != e.areas.atual {
        e.agir(Acao::Area(e.areas.atual, para));
    }
}

/// O nome do programa em uso, como na barra de menus do macOS. Um clique abre as opções dele.
fn aplicativo(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let Some((app, _)) = da_frente(e) else { return };
    let s = q.tocar(id("aplicativo"), b, Papel::Botao, &app.nome);
    let s = com_menu(q, e, s);
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, !e.de_baixo && e.aberto(&Painel::Programa(app.chave.clone())));
    q.d.texto(b.recuar_xy(LADO, 0.0), &app.nome, &NOME.centro(), q.t.texto);
    ob.anc.por(&app.chave, b);
    if s.clicou || s.direito {
        e.alternar_painel(Painel::Programa(app.chave));
    }
}
fn janela(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let Some((app, titulo)) = da_frente(e) else { return };
    let s = q.tocar(id("janela atual"), b, Papel::Botao, &titulo);
    let s = com_menu(q, e, s);
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, false);
    let v = q.mola_de(id(("titulo", &app.chave)), 0.6, 1.0, SALTO);
    let f = ret(b.x + LADO, b.y, 20.0, b.a).centro(20.0, 20.0);
    icone_app(q, e, &app, f.escalar(v), Tam::Barra);
    q.d.texto(ret(f.direita() + 10.0, b.y, b.direita() - f.direita() - 10.0 - LADO + 2.0, b.a), &titulo, &TITULO, q.t.texto);
    if s.clicou {
        e.abrir_lancador(crate::estado::Modo::Janelas);
    }
    if s.do_meio {
        e.agir(Acao::Fechar(vec![e.frente]));
    }
    // A roda passeia pela faixa.
    let n = passos(q, e, s.id, b);
    if e.rolaveis {
        for _ in 0..n.abs() {
            e.agir(Acao::Faixa(if n > 0 { Fixo::Esquerda } else { Fixo::Direita }));
        }
    }
    ob.anc.por(&app.chave, b);
    if s.direito {
        e.alternar_painel(Painel::Programa(app.chave));
    }
}

fn programas(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let t = q.t;
    let (quais, sobram) = quais(e, b.l + 0.5);
    let fora: Vec<String> =
        if sobram == 0 { vec![] } else { e.vagas.iter().enumerate().filter(|(i, _)| !quais.contains(i)).map(|(_, v)| v.app.chave.clone()).collect() };
    if fora != e.sobram {
        e.sobram = fora;
    }
    let vagas: Vec<Vaga> = quais.iter().map(|i| e.vagas[*i].clone()).collect();
    let mut d = b.recuar_xy(4.0, 0.0);
    for v in vagas {
        let c = d.esq(VAGA);
        let s = q.tocar(id(("vaga", &v.app.chave)), c, Papel::Botao, &v.app.nome);
        let s = com_menu(q, e, s);
        ob.ids.push((s.id, s.ret));
        marca(q, e, &s, c);
        fundo_botao(q, &s, c, e.aberto(&Painel::Programa(v.app.chave.clone())));
        let sobe = q.mola(id((s.id, "sobe")), if s.segura { 0.9 } else if s.sobre { 1.12 } else { 1.0 }, SALTO);
        let lado = (c.a * 0.58).min(28.0);
        icone_app(q, e, &v.app, c.mover(0.0, -1.0).centro(lado, lado).escalar(sobe), Tam::Barra);
        let frente = v.janelas.iter().any(|j| j.h == e.frente);
        let chama = v.janelas.iter().any(|j| e.piscando.iter().any(|p| p.0 == j.h));
        let l = q.mola(id((s.id, "linha")), if frente || chama { 22.0 } else if v.janelas.is_empty() { 0.0 } else { 6.0 }, SALTO).max(0.0);
        if l > 0.5 {
            q.d.caixa(ret(c.meio().0 - l / 2.0, c.base() - 4.0, l, 3.0), 1.5, if chama { CORAL } else if frente { t.destaque } else { t.fraco });
        }
        ob.anc.por(&v.app.chave, c);
        // Segurar e levar para o lado muda a ordem.
        if s.arrasta.is_some() {
            if let Some(p) = q.rato().filter(|_| sobram == 0) {
                let para = ((p.0 - b.x - 4.0) / VAGA).max(0.0) as usize;
                if e.vagas.iter().position(|x| x.app.chave == v.app.chave) != Some(para.min(e.vagas.len() - 1)) {
                    e.mover_vaga(&v.app.chave, para);
                    e.mudou = true;
                }
            }
            if s.soltou {
                e.guardar_ordem();
            }
        } else if s.clicou {
            e.acionar(&v.app.chave);
        }
        if s.do_meio {
            e.abrir_app(&v.app, false);
        }
        if s.direito {
            e.alternar_painel(Painel::Programa(v.app.chave.clone()));
        }
        match passos(q, e, s.id, c) {
            0 => {}
            n => e.alternar(&v.app.chave, -n),
        }
        if s.sobre {
            ob.dica = Some((v.app.chave.clone(), None, c));
        }
    }
    if sobram > 0 {
        let c = d.esq(VAGA);
        ob.anc.por("#mais", c);
        let s = q.tocar(id("mais programas"), c, Papel::Botao, &tf!("{sobram} more programs", sobram));
        ob.ids.push((s.id, s.ret));
        marca(q, e, &s, c);
        fundo_botao(q, &s, c, e.aberto(&Painel::Excesso));
        q.d.texto(c, &format!("+{sobram}"), &NUMERO.centro(), t.texto);
        if s.clicou {
            e.alternar_painel(Painel::Excesso);
        }
    }
}

fn uso(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let t = q.t;
    let (p, m) = e.uso;
    let frase = tf!("Processor: {p}%, memory: {m}%", p, m);
    let s = q.tocar(id("uso"), b, Papel::Botao, &frase);
    ob.ids.push((s.id, s.ret));
    ob.anc.por("#uso", b);
    marca(q, e, &s, b);
    let aberto = e.aberto(&Painel::Uso);
    fundo_botao(q, &s, b, aberto);
    let alto = (b.a - 20.0).min(22.0);
    let mut x = b.x + LADO;
    for (i, (v, cor)) in [(p, AZUL), (m, VIOLETA)].into_iter().enumerate() {
        let c = ret(x, b.y, 6.0, b.a).centro(6.0, alto);
        q.d.caixa(c, 2.0, t.campo);
        let k = q.mola(id((s.id, "v", i)), v as f32 / 100.0, FIRME).clamp(0.0, 1.0);
        q.d.caixa(ret(c.x, c.base() - (alto * k).max(2.0), c.l, (alto * k).max(2.0)), 2.0, if v >= 90 { CORAL } else { cor });
        let n = format!("{v}%");
        let l = q.d.largura(&n, &NUMERO);
        q.d.texto(ret(x + MEDIDOR, b.y, l + 2.0, b.a), &n, &NUMERO, t.texto);
        x += MEDIDOR + l + 12.0;
    }
    if s.clicou {
        e.alternar_painel(Painel::Uso);
    }
    if s.do_meio {
        e.agir(Acao::Gerenciador);
    }
    if s.sobre && !aberto {
        ob.dica = Some(("#uso".into(), Some(frase), b));
    }
}

/// O histórico de cópias. O ícone dá um pulo a cada cópia guardada.
fn copias(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let s = q.tocar(id("copias"), b, Papel::Botao, t!("What you copied"));
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, e.copias.aberto);
    let pulo = q.mola_de(id(("copiou", e.copias.novas)), if e.copias.novas == 0 { 1.0 } else { 1.45 }, if s.segura { 0.88 } else if s.sobre { 1.1 } else { 1.0 }, SALTO);
    q.d.icone_em(ic::COPIAR, b, 20.0 * pulo, q.t.texto, 2.2, 1.0);
    let parou = e.copias.parado;
    if parou {
        let (x, y) = b.meio();
        q.d.circulo((x + 10.0, y - 9.0), 4.0, CORAL);
    }
    ob.anc.por("#copias", b);
    if s.clicou {
        e.agir(Acao::Copias);
    }
    if s.sobre {
        ob.dica = Some(("#copias".into(), Some(if parou { t!("Clipboard history isn't open") } else { t!("What you copied") }.into()), b));
    }
}

/// Há uma versão nova. Um clique abre a janela que pergunta; nada é baixado antes.
fn nova(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let Some(v) = e.nova else { return };
    let t = q.t;
    let frase = tf!("winshell {v} is here", v);
    let s = q.tocar(id("versao nova"), b, Papel::Botao, &frase);
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, false);
    let desce = q.mola(id("versao nova desce"), if s.sobre { 2.0 } else { 0.0 }, SALTO);
    q.d.icone_em(ic::BAIXAR, ret(b.x + LADO, b.y + desce, 18.0, b.a), 18.0, t.destaque, 2.4, 1.0);
    q.d.texto(ret(b.x + LADO + 26.0, b.y, b.l - 2.0 * LADO - 24.0, b.a), t!("Update"), &NUMERO, t.texto);
    ob.anc.por(NOVA, b);
    if s.clicou {
        e.agir(Acao::Atualizar);
    }
    if s.sobre {
        ob.dica = Some((NOVA.into(), Some(frase), b));
    }
}

fn plugin(q: &mut Quadro, e: &mut Estado, chave: &str, b: Ret, ob: &mut Obra) {
    let Some(v) = e.saidas_plugins.get(chave).cloned() else { return };
    let t = q.t;
    let s = q.tocar(id(("plugin", chave)), b, Papel::Botao, &v.texto);
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, false);
    let cor = match v.classe {
        Classe::Comum => t.texto,
        Classe::Bom => VERDE,
        Classe::Aviso => AMARELO,
        Classe::Ruim => CORAL,
    };
    q.d.texto(b.recuar_xy(LADO, 0.0), &v.texto, &NUMERO.centro(), cor);
    let p = e.rodando.de(chave).cloned();
    if s.sobre {
        let nome = p.as_ref().map_or(chave.to_string(), |p| p.nome.clone());
        ob.dica = Some((format!("#p{chave}"), Some(if v.dica.is_empty() { nome } else { v.dica.clone() }), b));
    }
    let roda = passos(q, e, s.id, b);
    let Some(p) = p else { return };
    let faz = if s.clicou {
        // Sem clique definido, ele só se atualiza.
        if p.clique.is_empty() {
            e.agir(Acao::PluginJa(chave.into()));
        }
        p.clique
    } else if s.direito {
        p.direito
    } else if s.do_meio {
        p.meio
    } else {
        match roda {
            0 => return,
            1.. => p.sobe,
            _ => p.desce,
        }
    };
    if !faz.is_empty() {
        e.agir(Acao::Plugin(chave.into(), faz));
    }
}

fn estado(
    q: &mut Quadro, e: &mut Estado, b: Ret, anc: &mut Ancoras, ids: &mut Vec<(Id, Ret)>,
    dica: &mut Option<(String, Option<String>, Ret)>,
) {
    let t = q.t;
    let rede = if e.rede.nome.is_empty() {
        t!("No network").to_string()
    } else if e.rede.internet {
        e.rede.nome.clone()
    } else {
        tf!("{}, no internet"; e.rede.nome)
    };
    let mut nome = rede;
    if let Some(s) = &e.som {
        nome += &if s.mudo { t!(" · Sound off").into() } else { tf!(" · Volume {}"; volume(e)) };
    }
    if let Some(b) = e.bateria {
        nome += &tf!(" · Battery {n}%{}", n = b.carga; energia(b));
    }
    let s = q.tocar(id("estado"), b, Papel::Botao, &nome);
    ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, e.aberto(&Painel::Rapido));
    anc.por("#estado", b);
    let mut x = b.x + LADO;
    let num = NUMERO;
    let y = b.meio().1;
    let mut poe = |q: &mut Quadro, d: &str, c: Cor| {
        q.d.icone(d, ret(x, y - 10.0, 20.0, 20.0), 20.0, c);
        x += 27.0;
        x
    };
    let fora = e.rede.nome.is_empty();
    poe(q, if e.rede.barras.is_some() { ic::WIFI } else { ic::CABO }, if fora { t.apagado } else { t.texto });
    if fora {
        let c = ret(b.x + LADO, y - 10.0, 20.0, 20.0);
        q.d.linha((c.x + 2.0, c.base() - 2.0), (c.direita() - 2.0, c.y + 2.0), t.erro, 2.2);
    }
    if let Some(som) = e.som.clone() {
        let x2 = poe(q, if som.mudo { ic::MUDO } else { ic::SOM }, if som.mudo { t.apagado } else { t.texto });
        let v = volume(e);
        let l = q.d.largura(&v, &num).max(16.0);
        q.d.texto(ret(x2, b.y, l + 2.0, b.a), &v, &num, if som.mudo { t.apagado } else { t.texto });
        x = x2 + l + 14.0;
        if let Some(r) = q.roda(b) {
            let n = (rapido::nivel(e) + r * 0.02).clamp(0.0, 1.0);
            e.rapido.som = Some((n, e.agora));
            e.agir(Acao::Volume(n));
        }
        // Se o Windows não aceitar o que a mão pediu, o número volta ao de verdade.
        if let Some(falta) = e.rapido.som.map(|m| m.1 + rapido::DA_MAO - e.agora).filter(|f| *f > 0.0) {
            q.acordar_em(falta + 0.01);
        }
        if s.do_meio || s.direito {
            e.agir(Acao::Mudo(!som.mudo));
        }
    }
    if let Some(p) = e.bateria {
        let cor = if p.baixa() { t.erro } else { t.texto };
        pilha(q, ret(x, y - 10.0, 20.0, 20.0), p, cor);
        q.d.texto(ret(x + 27.0, b.y, 40.0, b.a), &p.carga.to_string(), &num, cor);
    }
    if s.clicou {
        e.alternar_painel(Painel::Rapido);
    }
    if s.sobre {
        *dica = Some(("#estado".into(), Some(nome), b));
    }
}

fn relogio(q: &mut Quadro, e: &mut Estado, b: Ret, ob: &mut Obra) {
    let t = q.t;
    let (sem, dia) = e.hoje.curta();
    let n = e.avisos.len();
    let nome = format!(
        "{}, {}{}",
        e.hora,
        tf!("{semana}, {mes} {dia}", dia = e.hoje.dia, mes = t!(tempo::MESES[e.hoje.mes as usize - 1]), semana = t!(tempo::SEMANA[e.hoje.semana()])),
        match n {
            0 => String::new(),
            1 => t!(", 1 notification").into(),
            n => tf!(", {n} notifications", n),
        }
    );
    let s = q.tocar(id("relogio"), b, Papel::Botao, &nome);
    ob.ids.push((s.id, s.ret));
    marca(q, e, &s, b);
    fundo_botao(q, &s, b, e.aberto(&Painel::Relogio));
    ob.anc.por("#relogio", b);
    let mut d = b.recuar_xy(LADO, 0.0);
    let l = q.d.largura(&e.hora, &hora());
    q.d.texto(d.esq(l + 1.0), &e.hora, &hora(), t.texto);
    d.esq(9.0);
    let v = q.liga(id("avisos conta"), n > 0, SALTO);
    if n > 0 {
        let r = d.dir(20.0).centro(20.0, 20.0).escalar(v);
        q.d.circulo(r.meio(), 10.0 * v, CORAL);
        q.d.texto(r, &if n > 9 { "9+".to_string() } else { n.to_string() }, &Estilo::novo(11.5).negrito().centro(), TINTA);
    }
    q.d.texto(d, &format!("{sem}, {dia}"), &Estilo::novo(13.0), t.fraco);
    if s.clicou {
        e.alternar_painel(Painel::Relogio);
    }
}

fn bandeja(
    q: &mut Quadro, e: &mut Estado, faixa: Ret, anc: &mut Ancoras, ids: &mut Vec<(Id, Ret)>,
    dica: &mut Option<(String, Option<String>, Ret)>,
) {
    let (vista, escondidos) = e.icones_da_bandeja();
    let mut d = faixa;
    let t = q.t;
    // Sem a seta, a escolha aberta pelo menu da barra nasce no lugar dela.
    anc.por("#bandeja", ret(faixa.x, faixa.y, ICONE, faixa.a));
    if seta_da_bandeja(e, &escondidos) {
        let b = d.esq(ICONE);
        let s = q.tocar(id("ocultos"), b, Papel::Botao, t!("Hidden icons"));
        ids.push((s.id, s.ret));
        marca(q, e, &s, b);
        let aberto = e.aberto(&Painel::Bandeja);
        fundo_botao(q, &s, b, aberto);
        let g = q.liga(id("ocultos giro"), aberto, SALTO);
        super::seta(q.d, b, 18.0, t.texto, 1.0 - g);
        if s.clicou {
            e.alternar_painel(Painel::Bandeja);
        }
        if s.sobre {
            *dica = Some(("#bandeja".into(), Some(t!("Hidden icons").into()), b));
        }
    }
    for i in vista {
        let b = d.esq(ICONE);
        let (k, nome) = {
            let x = &e.bandeja.icones[i];
            ((x.dono, x.id), if x.dica.is_empty() { t!("Icon").to_string() } else { x.dica.clone() })
        };
        let s = q.tocar(id(("bandeja", k)), b, Papel::Botao, &nome);
        let s = com_menu(q, e, s);
        ids.push((s.id, s.ret));
        marca(q, e, &s, b);
        let sobe = q.mola(id((s.id, "sobe")), if s.sobre { -2.0 } else { 0.0 }, SALTO);
        icone_bandeja(q, e, i, b.mover(0.0, sobe));
        clique_bandeja(e, k, &s);
        if s.sobre {
            *dica = Some((format!("#b{k:?}"), Some(nome), b));
        }
    }
}
/// O clique vai para o programa dono do ícone.
pub fn clique_bandeja(e: &mut Estado, (dono, id): (isize, u32), s: &Resposta) {
    if s.clicou || s.direito {
        e.agir(Acao::Icone { dono, id, direito: s.direito });
        e.previa = Previa::default();
    }
}

/// Abre, troca e fecha a prévia conforme o ponteiro anda.
/// A barra e o Dock dividem a mesma: cada um só fecha a que abriu.
pub fn dica(q: &mut Quadro, e: &mut Estado, sobre: Option<(String, Option<String>, Ret)>, o: (f32, f32), da_doca: bool) {
    if sobre.is_none() && e.previa.da_doca != da_doca {
        return;
    }
    let antes = (e.previa.chave.clone(), e.previa.aberta);
    let agora = e.agora;
    if e.painel.is_some() || e.teclado {
        e.previa = Previa::default();
    } else {
        match sobre {
            Some((chave, rotulo, r)) => {
                let x = r.meio().0 + o.0;
                let aberta = e.previa.aberta;
                if e.previa.chave != chave || e.previa.da_doca != da_doca {
                    e.previa = Previa { chave, rotulo, x, aberta, desde: agora, da_doca, ..Default::default() };
                } else {
                    (e.previa.rotulo, e.previa.x) = (rotulo, x);
                }
                e.previa.saiu = None;
                let falta = DEMORA - (agora - e.previa.desde);
                if !e.previa.aberta {
                    if falta <= 0.0 {
                        e.previa.aberta = true;
                    } else {
                        q.acordar_em(falta + 0.005);
                    }
                }
            }
            None if e.previa.chave.is_empty() => {}
            None if !e.previa.aberta => e.previa = Previa::default(),
            None if e.previa.na_janela => {}
            None => {
                let desde = *e.previa.saiu.get_or_insert(agora);
                let falta = DESPEDE - (agora - desde);
                if falta <= 0.0 {
                    e.previa = Previa::default();
                } else {
                    q.acordar_em(falta + 0.005);
                }
            }
        }
    }
    if antes != (e.previa.chave.clone(), e.previa.aberta) {
        e.mudou = true;
    }
}
/// Com o teclado na barra (Win+T): setas andam, Enter abre, seta para cima ou para baixo mostra o menu, Esc devolve. `x0` é onde a
/// janela começa no monitor.
fn teclado(q: &mut Quadro, e: &mut Estado, ids: &[(Id, Ret)], x0: f32) {
    if !e.teclado || ids.is_empty() {
        return;
    }
    let n = ids.len();
    let Some(i) = ids.iter().position(|i| i.0 == q.foco()) else {
        q.focar(ids[1.min(n - 1)].0);
        return;
    };
    let passo = |q: &mut Quadro, t| q.tecla(t, Mods::NADA);
    if passo(q, Tecla::DIR) {
        q.focar(ids[(i + 1) % n].0);
    } else if passo(q, Tecla::ESQ) {
        q.focar(ids[(i + n - 1) % n].0);
    } else if passo(q, Tecla::INICIO) {
        q.focar(ids[0].0);
    } else if passo(q, Tecla::FIM) {
        q.focar(ids[n - 1].0);
    } else if tecla_de_menu(q) {
        // Quem tem menu próprio já ficou com a tecla. Para os outros vale o da barra.
        let r = ids[i].1;
        e.ancoras.insert("#direito".into(), ret(r.meio().0 + x0, 0.0, 0.0, e.dock.a));
        e.abrir_painel(Painel::Barra);
    } else if passo(q, Tecla::ESC) {
        e.teclado = false;
        e.agir(Acao::Devolver);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn excesso() {
        assert_eq!(escolher(5, 5, None), (vec![0, 1, 2, 3, 4], 0));
        assert_eq!(escolher(6, 5, Some(1)), (vec![0, 1, 2, 3], 2));
        assert_eq!(escolher(9, 5, Some(7)), (vec![0, 1, 2, 7], 5));
        assert_eq!(escolher(3, 1, None), (vec![], 3));
    }
}
