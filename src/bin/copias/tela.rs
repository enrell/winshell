//! O que você copiou: a mesma caixa do lançador, no meio da tela, com a lista de um lado e o item inteiro do outro. Digitar busca, as
//! setas escolhem, Enter cola. A segunda vista diz que programas podem ler sozinhos o que você copia.
use crate::{
    estado::{ha_quanto, Acao, Estado, Filtro, Icone, Previa},
    servico::{liberar, Jeito, Linha, Pedido, Situacao},
};
use std::{collections::HashMap, sync::Arc};
use winshell::{
    copias::permissoes::{chave, Regra},
    programas,
    ui::{chapados, *},
};

pub const LARGURA: f32 = 900.0;
pub const ALTURA: f32 = 584.0;
const CAMPO: f32 = 60.0;
const PE: f32 = 48.0;
const LISTA: f32 = 352.0;
const LINHA: f32 = 56.0;
/// Quantas letras a prévia mostra: mais do que isso ninguém lê aqui, e o texto inteiro é o que será colado.
const LETRAS: usize = 8000;
const FILTROS: [(Filtro, &str); 4] = [(Filtro::Tudo, marca!("All")), (Filtro::Textos, marca!("Text")), (Filtro::Links, marca!("Links")), (Filtro::Imagens, marca!("Images"))];
/// Por quanto tempo o segundo toque em Apagar vale.
const CERTEZA: f64 = 3.0;

fn campo() -> Id {
    id("busca copias")
}
fn lista_id() -> Id {
    id("lista copias")
}

/// O painel inteiro em `r`, com o movimento de abrir e fechar.
pub fn painel(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let fechando = e.fechando;
    if painel::crescer(q, id("copias"), r, fechando, false, |q, r| desenhar(q, e, r)).is_none() {
        e.soltar();
        return;
    }
    if !q.em_modal() && q.tecla_crua(Tecla::ESC, Mods::NADA) {
        sair(e);
    }
}
pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let mut d = r;
    let topo = d.topo(CAMPO);
    let pe = d.baixo(PE);
    let programas = e.vendo_programas && e.situacao == Situacao::Pronta;
    let digita = !programas && (e.situacao == Situacao::Pronta || matches!(e.situacao, Situacao::PrecisaCodigo { .. }) && !e.sem_codigo);
    if !e.focou {
        q.focar(if digita { campo() } else { 0 });
        e.focou = true;
    }
    if programas {
        if q.tecla_crua(Tecla::ESC, Mods::NADA) {
            trocar_vista(e, false);
        }
        vista_programas(q, e, d);
    } else if e.situacao == Situacao::Pronta {
        q.quer_tab();
        teclas(q, e);
        historico(q, e, d);
    } else {
        parada(q, e, d);
    }
    rodape(q, e, pe, programas);
    faixa(q, e, topo, programas, digita);
}
fn sair(e: &mut Estado) {
    e.fechar();
    e.agir(Acao::Devolver);
}
fn trocar_vista(e: &mut Estado, programas: bool) {
    e.vendo_programas = programas;
    e.focou = false;
    e.codigo = None;
}
fn filtrar(q: &mut Quadro, e: &mut Estado, f: Filtro) {
    e.filtro = f;
    e.escolhido = 0;
    e.filtrar();
    q.por_rolagem(lista_id(), 0.0);
    q.focar(campo());
}
fn teclas(q: &mut Quadro, e: &mut Estado) {
    let i = FILTROS.iter().position(|f| f.0 == e.filtro).unwrap_or(0);
    let n = FILTROS.len();
    if q.tecla_crua(Tecla::TAB, Mods::NADA) {
        filtrar(q, e, FILTROS[(i + 1) % n].0);
    } else if q.tecla_crua(Tecla::TAB, Mods { shift: true, ..Mods::NADA }) {
        filtrar(q, e, FILTROS[(i + n - 1) % n].0);
    }
    if q.tecla_crua(Tecla::ESC, Mods::NADA) {
        if e.campo.texto().is_empty() {
            sair(e);
        } else {
            e.campo.por("");
            e.filtrar();
            q.focar(campo());
        }
    }
}

/// A faixa de destaque: busca, código de recuperação ou só o título, conforme o que se pode fazer.
fn faixa(q: &mut Quadro, e: &mut Estado, r: Ret, programas: bool, digita: bool) {
    let t = q.t;
    let raio = t.raio(18.0);
    let tinta = t.no_destaque;
    q.d.caixa(r, raio, t.destaque);
    q.d.ret(ret(r.x, r.y + raio, r.l, r.a - raio), t.destaque);
    let fig = ret(r.x + 20.0, r.y + 18.0, 24.0, 24.0);
    if programas {
        let s = q.tocar(id("voltar copias"), fig.centro(40.0, 40.0), Papel::Botao, t!("Back to what you copied"));
        let g = q.mola(id("voltar copias x"), if s.sobre { -3.0 } else { 0.0 }, SALTO);
        q.d.icone_em(ic::VOLTAR, fig.mover(g, 0.0), 24.0, tinta, 2.6, 1.0);
        q.marca_foco(&s, t.raio(8.0));
        if s.clicou {
            trocar_vista(e, false);
        }
        q.d.texto(ret(r.x + 58.0, r.y, r.l - 78.0, r.a), t!("Who reads what you copy"), &Estilo::novo(20.0).forte(), tinta);
        return;
    }
    let pede_codigo = matches!(e.situacao, Situacao::PrecisaCodigo { .. });
    q.d.icone_em(if pede_codigo { ic::CADEADO } else { ic::COPIAR }, fig, 24.0, tinta, 2.6, 1.0);
    if !digita {
        q.d.texto(ret(r.x + 58.0, r.y, r.l - 78.0, r.a), t!("What you copied"), &Estilo::novo(20.0).forte(), tinta);
        return;
    }
    // Digitar com qualquer peça escolhida volta para o campo.
    if let Some(l) = q.letra() {
        e.campo.inserir(l.encode_utf8(&mut [0; 4]), true);
        q.focar(campo());
        e.filtrar();
    }
    let n = e.achados.len();
    let conta = if pede_codigo || n == 0 { String::new() } else { format!("{} / {n}", e.escolhido.min(n - 1) + 1) };
    let est = Estilo::novo(13.0).forte().direita();
    let lc = q.d.largura(&conta, &est) + 22.0;
    q.d.texto(ret(r.direita() - lc, r.y, lc - 20.0, r.a), &conta, &est, tinta.alfa(0.7));
    let resp = q.campo(
        campo(),
        ret(r.x + 58.0, r.y, r.l - 58.0 - lc - 8.0, r.a),
        &mut e.campo,
        &OpcoesCampo {
            dica: if pede_codigo { t!("Recovery code") } else { t!("Search what you copied") },
            estilo: Estilo::novo(20.0).forte(),
            nu: true,
            cor: Some(tinta),
            cor_dica: Some(tinta.alfa(0.7)),
            ..Default::default()
        },
    );
    if pede_codigo {
        if resp.enter {
            recuperar(e);
        }
    } else if resp.mudou {
        e.escolhido = 0;
        e.filtrar();
        q.por_rolagem(lista_id(), 0.0);
    }
}
fn recuperar(e: &mut Estado) {
    let c = e.campo.texto().to_string();
    if !c.trim().is_empty() {
        e.pedir(Pedido::Recuperar(c));
    }
}

// O histórico ---------------------------------------------------------------------------------------------------------------
fn historico(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let mut d = r;
    // Estreito demais para os dois: fica só a lista.
    let lado = (r.l >= 660.0).then(|| d.esq(LISTA));
    let l = lado.unwrap_or(d);
    if e.achados.is_empty() {
        return vazio(q, e, r);
    }
    lista(q, e, l.recuar_xy(8.0, 8.0));
    if lado.is_some() {
        q.d.ret(ret(d.x, d.y, 1.0, d.a), q.t.divisa);
        if let Some(i) = e.atual() {
            item(q, e, &i, d.recuar_xy(20.0, 16.0));
        }
    }
    comandos(q, e);
}
fn vazio(q: &mut Quadro, e: &Estado, r: Ret) {
    let t = q.t;
    let (a, b) = if e.itens.is_empty() {
        if e.guarda {
            (t!("Nothing copied yet"), t!("What you copy shows up here and stays after a restart."))
        } else {
            (t!("Nothing copied yet"), t!("Saving is off. Turn it on in Programs."))
        }
    } else if e.campo.texto().trim().is_empty() {
        (t!("Nothing of this kind"), t!("Tab shows the others."))
    } else {
        (t!("Nothing with that text"), t!("Try another word, or just the beginning of it."))
    };
    recado(q, r, a, b, t.texto);
}
fn recado(q: &mut Quadro, r: Ret, a: &str, b: &str, cor: Cor) {
    let est = Estilo::novo(14.0).linhas().centro();
    let l = (r.l - 48.0).min(520.0);
    let alto = q.d.altura(b, &est, l);
    let y = r.meio().1 - (32.0 + alto) / 2.0;
    q.d.texto(ret(r.x + 16.0, y, r.l - 32.0, 26.0), a, &Estilo::novo(18.0).forte().centro(), cor);
    q.d.texto(ret(r.meio().0 - l / 2.0, y + 32.0, l, alto + 2.0), b, &est, q.t.fraco);
}

fn cor(j: Jeito) -> (Cor, &'static str) {
    match j {
        Jeito::Texto => (AZUL, ic::DOCUMENTO),
        Jeito::Link => (VIOLETA, ic::REDE),
        Jeito::Imagem => (VERDE, ic::IMAGEM),
        Jeito::Cor(c) => (Cor::hex(c).fixa(), ""),
    }
}
/// A peça de cada item: cor e figura do tipo, a própria cor ou a imagem em miniatura.
fn peca(q: &mut Quadro, e: &mut Estado, i: &Arc<Linha>, r: Ret) {
    let raio = q.t.raio(9.0);
    if i.jeito == Jeito::Imagem {
        match e.minis.get(&i.id) {
            Some(Some(m)) => {
                if q.d.imagem(m, r, Ajuste::Cobrir, raio, 1.0) {
                    return;
                }
                // A placa de vídeo reiniciou.
                e.minis.remove(&i.id);
                q.animar();
            }
            Some(None) => {}
            None => {
                e.minis.insert(i.id, None);
                let l = (r.l * 2.0 * e.escala) as u32;
                e.ler(Pedido::Imagem { id: i.id, grande: false, l, a: l });
            }
        }
    }
    let (c, f) = cor(i.jeito);
    q.d.caixa(r, raio, c);
    if matches!(i.jeito, Jeito::Cor(_)) {
        q.d.contorno(r, raio, q.t.borda, 1.0);
    }
    q.d.icone(f, r, r.l * 0.55, TINTA);
}
fn lista(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let n = e.achados.len();
    let k = lista_id();
    let cabem = (r.a / LINHA) as usize;
    let mut esc = e.escolhido.min(n - 1);
    let antes = esc;
    for (tecla, novo) in [
        (Tecla::BAIXO, (esc + 1) % n),
        (Tecla::CIMA, (esc + n - 1) % n),
        (Tecla::PGDN, (esc + cabem.max(2) - 1).min(n - 1)),
        (Tecla::PGUP, esc.saturating_sub(cabem.max(2) - 1)),
    ] {
        if q.tecla_crua(tecla, Mods::NADA) {
            esc = novo;
        }
    }
    let mut d = r;
    let alto = n as f32 * LINHA;
    if alto > d.a + 0.5 {
        d.dir(9.0);
    }
    if esc != antes {
        q.mostrar_na_rolagem(k, esc as f32 * LINHA, LINHA);
    }
    let y0 = q.rolar(k, d, alto);
    q.recortar(d);
    let marca = q.mola(id("copia marca"), esc as f32 * LINHA, FIRME);
    let raio = t.raio(10.0);
    q.d.caixa(ret(d.x, d.y - y0 + marca, d.l, LINHA), raio, BRANCO);
    for i in (y0 / LINHA) as usize..n.min(((y0 + d.a) / LINHA) as usize + 1) {
        let it = e.achados[i].clone();
        let l = ret(d.x, d.y - y0 + i as f32 * LINHA, d.l, LINHA);
        let sub = if it.meta.origem.is_empty() { ha_quanto(it.meta.quando) } else { format!("{} · {}", ha_quanto(it.meta.quando), e.nome_do_programa(&it.meta.origem)) };
        let s = q.tocar(id(("copia", it.id)), l, Papel::Item, &format!("{}, {sub}", it.titulo));
        q.estado(s.id, winshell::ui::Estado::Escolhido(i == esc));
        if i != esc {
            realce(q, &s, raio);
        }
        let perto = (1.0 - ((marca - i as f32 * LINHA).abs() / LINHA)).clamp(0.0, 1.0);
        let (forte, fraco) = (t.texto.misturar(TINTA, perto), t.fraco.misturar(Cor::hex(0x3a3a46), perto));
        peca(q, e, &it, ret(l.x + 10.0, l.y + 10.0, 36.0, 36.0));
        let x = ret(l.x + 58.0, l.y + 8.0, l.l - 70.0, 22.0);
        q.d.texto(x, &it.titulo, &Estilo::novo(15.0).forte(), forte);
        q.d.texto(ret(x.x, l.y + 29.0, x.l, 18.0), &sub, &Estilo::novo(13.0), fraco);
        if s.clicou || s.direito {
            esc = i;
        }
        if s.duplo {
            e.escolhido = i;
            e.usar(false, true);
        }
    }
    q.soltar();
    q.barra_rolagem(k, r);
    if esc != antes {
        e.apagar = None;
    }
    e.escolhido = esc;
}
/// As teclas do item escolhido.
fn comandos(q: &mut Quadro, e: &mut Estado) {
    if q.tecla_crua(Tecla::ENTER, Mods::NADA) {
        e.usar(false, true);
    } else if q.tecla_crua(Tecla::ENTER, Mods::CTRL) {
        e.usar(true, true);
    } else if e.campo.selecao().is_empty() && q.tecla_crua(Tecla::de('C'), Mods::CTRL) {
        e.usar(false, false);
    } else if q.tecla_crua(Tecla::DELETE, Mods { shift: true, ..Mods::NADA }) {
        apagar(e);
    }
}
/// O primeiro toque pergunta, o segundo apaga.
fn apagar(e: &mut Estado) {
    let Some(i) = e.atual() else { return };
    if e.apagar.take().is_some_and(|a| a.0 == i.id && e.agora - a.1 < CERTEZA) {
        e.pedir(Pedido::Apagar(i.id));
    } else {
        e.apagar = Some((i.id, e.agora));
    }
}

/// O item escolhido, inteiro, e o que se faz com ele.
fn item(q: &mut Quadro, e: &mut Estado, i: &Arc<Linha>, r: Ret) {
    let t = q.t;
    let mut d = r;
    let acoes = d.baixo(40.0);
    d.baixo(12.0);
    let dados = d.baixo(20.0);
    d.baixo(10.0);
    // O item novo entra de leve, na direção da lista.
    let k = q.mola_de(id(("copia entra", i.id)), 0.0, 1.0, FIRME).clamp(0.0, 1.0);
    let v = d.mover(-10.0 * (1.0 - k), 0.0);
    let m = &i.meta;
    let info = match i.jeito {
        Jeito::Imagem => {
            imagem(q, e, i, v, k);
            format!("{} × {} · {}", m.largura, m.altura, tamanho(m.total))
        }
        Jeito::Cor(c) => {
            let nome = i.titulo.to_uppercase();
            let c = Cor::hex(c).fixa();
            q.d.caixa(v, t.raio(12.0), c.alfa(k));
            q.d.contorno(v, t.raio(12.0), t.borda, 1.0);
            q.d.texto(v, &nome, &Estilo::novo(34.0).negrito().centro(), c.tinta().alfa(k));
            let b = |v: f32| (v * 255.0).round() as u32;
            format!("rgb({}, {}, {})", b(c.r), b(c.g), b(c.b))
        }
        _ => {
            texto(q, i, v, t.texto.alfa(k));
            let linhas = m.resumo.lines().count().max(1);
            let mais = if (m.resumo.chars().count() as u64) < m.total { "+" } else { "" };
            format!("{} · {}{mais} {}", conta(m.total, t!("letter"), t!("letters")), milhar(linhas as u64), if linhas == 1 { t!("line") } else { t!("lines") })
        }
    };
    let origem = if m.origem.is_empty() { String::new() } else { format!("{} · ", e.nome_do_programa(&m.origem)) };
    q.d.texto(dados, &format!("{origem}{} · {info}", ha_quanto(m.quando)), &Estilo::novo(13.0), t.fraco);
    botoes(q, e, i, acoes);
}
fn botoes(q: &mut Quadro, e: &mut Estado, i: &Arc<Linha>, r: Ret) {
    let mut d = r;
    let certeza = e.apagar.filter(|a| a.0 == i.id).map(|a| CERTEZA - (e.agora - a.1)).filter(|f| *f > 0.0);
    if let Some(f) = certeza {
        q.acordar_em(f + 0.02);
        if q.botao(id("apagar mesmo"), d.dir(128.0), t!("Delete it"), Botao::Perigo) {
            apagar(e);
        }
    } else {
        e.apagar = None;
        if q.botao_icone(id("apagar copia"), d.dir(40.0), ic::LIXEIRA, t!("Delete (Shift+Delete)"), false).clicou {
            apagar(e);
        }
        if q.botao_icone(id("so copiar"), d.dir(40.0), ic::COPIAR, t!("Just copy (Ctrl+C)"), false).clicou {
            e.usar(false, false);
        }
        if i.jeito == Jeito::Link && q.botao_icone(id("abrir link"), d.dir(40.0), ic::ABRIR_FORA, t!("Open link"), false).clicou {
            e.agir(Acao::Abrir(i.meta.resumo.trim().into()));
            e.fechar();
        }
    }
    if q.botao(id("colar copia"), d.esq(112.0), t!("Paste"), Botao::Principal) {
        e.usar(false, true);
    }
    d.esq(8.0);
    if i.jeito != Jeito::Imagem && q.botao(id("colar so texto"), d.esq(124.0), t!("Text only"), Botao::Comum) {
        e.usar(true, true);
    }
}
fn texto(q: &mut Quadro, i: &Arc<Linha>, r: Ret, c: Cor) {
    let t = &i.meta.resumo;
    let corte = t.char_indices().nth(LETRAS).map_or(t.len(), |x| x.0);
    let est = Estilo::novo(14.0).linhas();
    let k = id(("copia texto", i.id));
    let l = r.l - 12.0;
    let falta = i.meta.total.saturating_sub(LETRAS as u64);
    let alto = q.d.altura(&t[..corte], &est, l);
    let nota = if corte < t.len() { 34.0 } else { 0.0 };
    let y0 = q.rolar(k, r, alto + nota);
    q.recortar(r);
    q.d.texto(ret(r.x, r.y - y0, l, alto + 2.0), &t[..corte], &est, c);
    if nota > 0.0 {
        let n = tf!("{} more. Pasting includes everything."; conta(falta, t!("letter"), t!("letters")));
        q.d.texto(ret(r.x, r.y - y0 + alto + 8.0, l, 22.0), &n, &Estilo::novo(13.0).forte(), q.t.fraco);
    }
    q.soltar();
    q.barra_rolagem(k, r.mover(8.0, 0.0));
}
fn imagem(q: &mut Quadro, e: &mut Estado, i: &Arc<Linha>, r: Ret, k: f32) {
    let t = q.t;
    let raio = t.raio(12.0);
    q.d.caixa(r, raio, t.campo);
    if e.previa.as_ref().is_none_or(|p| p.0 != i.id) {
        e.previa = Some((i.id, Previa::Esperando));
        let (l, a) = ((r.l * e.escala) as u32, (r.a * e.escala) as u32);
        e.ler(Pedido::Imagem { id: i.id, grande: true, l, a });
    }
    let v = match &e.previa {
        Some((_, Previa::Pronta(m))) => q.d.imagem(m, r.recuar(8.0), Ajuste::Caber, 0.0, k),
        Some((_, Previa::Danificada)) => {
            recado(q, r, t!("Damaged image"), t!("The file changed or was lost on disk. Your other items are fine."), CORAL);
            true
        }
        _ => true,
    };
    if !v {
        e.previa = None;
        q.animar();
    }
}
fn milhar(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(winshell::idioma::separadores().0);
        }
        o.push(c);
    }
    o
}
fn conta(n: u64, um: &str, varios: &str) -> String {
    format!("{} {}", milhar(n), if n == 1 { um } else { varios })
}
fn tamanho(b: u64) -> String {
    match b {
        b if b < 1024 * 1024 => format!("{} KB", b.div_ceil(1024)),
        b => winshell::idioma::decimal(format!("{:.1} MB", b as f64 / 1_048_576.0)),
    }
}

// Quem lê --------------------------------------------------------------------------------------------------------------------
fn vista_programas(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let mut d = r;
    let lado = (r.l >= 660.0).then(|| d.dir(316.0));
    let (mut col, mut l) = (d.recuar_xy(8.0, 8.0), quem_le(e));
    l.retain(|x| x.1.is_some() || x.2 > 0);
    let mut l: Vec<_> = l.into_iter().map(|x| (e.nome_do_programa(&x.0), x)).collect();
    l.sort_by_cached_key(|x| (programas::simples(&x.0), x.1 .0.clone()));
    let nota = col.topo(52.0).recuar_xy(12.0, 0.0);
    q.d.texto(
        nota,
        t!("Pasting works in any program. These read on their own, without you pasting; the ones turned off are blocked."),
        &Estilo { altura: 1, ..Estilo::novo(13.0).linhas() },
        t.fraco,
    );
    if l.is_empty() {
        recado(q, col, t!("Nobody tried to read"), t!("Anything that reads your copies on its own shows up here."), t.texto);
    } else {
        lista_programas(q, e, col, &l);
    }
    if let Some(b) = lado {
        q.d.ret(ret(b.x, b.y, 1.0, b.a), t.divisa);
        opcoes(q, e, b.recuar_xy(20.0, 16.0));
    }
}
/// Cada programa, a regra dele e quantas vezes tentou ler. O caminho vazio junta os que não dizem quem são.
fn quem_le(e: &Estado) -> Vec<(String, Option<Regra>, u32)> {
    let mut l: Vec<(String, Option<Regra>, u32)> = e.programas.iter().map(|(exe, r)| (exe.clone(), Some(*r), 0)).collect();
    let mut onde: HashMap<String, usize> = l.iter().enumerate().map(|(i, x)| (chave(&x.0), i)).collect();
    for (exe, n) in e.tentaram.iter().map(|(x, n)| (x.as_str(), *n)).chain([("", e.sem_nome)]) {
        let i = *onde.entry(chave(exe)).or_insert_with(|| {
            l.push((exe.into(), None, 0));
            l.len() - 1
        });
        l[i].2 += n;
    }
    l
}
#[allow(clippy::type_complexity)]
fn lista_programas(q: &mut Quadro, e: &mut Estado, r: Ret, l: &[(String, (String, Option<Regra>, u32))]) {
    let t = q.t;
    let k = id("lista programas");
    let alto = l.len() as f32 * 60.0;
    let mut d = r;
    if alto > d.a + 0.5 {
        d.dir(10.0);
    }
    let y0 = q.rolar(k, d, alto);
    q.recortar(d);
    for (i, (nome, (exe, regra, n))) in l.iter().enumerate() {
        let c = ret(d.x + 12.0, d.y - y0 + i as f32 * 60.0, d.l - 24.0, 60.0);
        if c.base() < d.y || c.y > d.base() {
            continue;
        }
        let fig = ret(c.x, c.y + 14.0, 32.0, 32.0);
        if exe.is_empty() {
            q.d.caixa(fig, t.raio(8.0), t.campo);
            q.d.icone(ic::ESCUDO, fig, 18.0, t.fraco);
        } else {
            icone(q, e, exe, nome, fig);
        }
        let livre = matches!(regra, Some(Regra::Permitido | Regra::Monitor));
        let vezes = if *n == 1 { t!("once").to_string() } else { tf!("{} times"; milhar(*n as u64)) };
        let (sub, cs) = match regra {
            Some(Regra::Monitor) => (t!("Takes every copy to another device").to_string(), t.fraco),
            Some(Regra::Permitido) => (t!("Can read on its own").into(), t.fraco),
            _ if *n > 0 => (tf!("Tried to read {vezes} and was blocked", vezes), CORAL),
            _ => (t!("Blocked").into(), t.fraco),
        };
        let x = ret(c.x + 46.0, c.y + 9.0, c.l - 46.0 - 70.0, 22.0);
        q.d.texto(x, nome, &Estilo::novo(15.0).forte(), t.texto);
        q.d.texto(ret(x.x, c.y + 31.0, x.l, 18.0), &sub, &Estilo::novo(13.0), cs);
        let s = q.tocar(id(("programa caminho", exe)), ret(c.x, c.y, c.l - 66.0, c.a), Papel::Area, "");
        q.dica(&s, if exe.is_empty() { t!("Vim, scripts and a few others read without telling Windows who they are. Turning this on lets any of them read.") } else { exe });
        if q.chave(id(("programa le", exe)), c, &tf!("{nome} can read on its own", nome), livre) {
            e.pedir(Pedido::Programa(exe.clone(), if livre { Regra::Barrado } else { liberar(exe) }));
        }
    }
    q.soltar();
    q.barra_rolagem(k, r);
}
fn opcoes(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let mut d = r;
    let forte = Estilo::novo(15.0).forte();
    let nota = Estilo::novo(13.0).linhas();
    let escrever = |q: &mut Quadro, d: &mut Ret, s: &str, c: Cor| {
        let a = q.d.altura(s, &nota, d.l);
        let r = d.topo(a + 2.0);
        q.d.texto(r, s, &nota, c);
    };
    let c = d.topo(40.0);
    q.d.texto(ret(c.x, c.y, c.l - 66.0, c.a), t!("Save what I copy"), &forte, t.texto);
    let guarda = e.guarda;
    if q.chave(id("guardar copias"), c, t!("Save what I copy"), guarda) {
        e.guarda = !guarda;
        e.pedir(Pedido::Guardar(!guarda));
    }
    escrever(q, &mut d, t!("When off, what's already saved stays here. Anything a program marks as private, like passwords from a password manager, is never saved."), t.fraco);
    d.topo(22.0);
    let c = d.topo(30.0);
    q.d.texto(c, t!("Recovery code"), &forte, t.texto);
    escrever(q, &mut d, t!("The history is encrypted and only opens in your account on this PC. This code opens it if the Windows account is ever rebuilt. Keep it somewhere outside this computer."), t.fraco);
    d.topo(10.0);
    match e.codigo.clone() {
        Some(c) => {
            let est = Estilo::novo(14.0).mono().linhas();
            let a = q.d.altura(&c, &est, d.l - 24.0) + 20.0;
            let b = d.topo(a);
            q.d.caixa(b, t.raio(8.0), t.campo);
            q.d.texto(b.recuar_xy(12.0, 10.0), &c, &est, t.texto);
        }
        None => {
            let b = d.topo(38.0).esq(150.0);
            if q.botao(id("mostrar codigo"), b, t!("Show code"), Botao::Comum) {
                e.pedir(Pedido::Codigo);
            }
        }
    }
    let mut avisos = vec![];
    if e.presos {
        avisos.push((t!("Another program, maybe the antivirus, is using part of the history. It comes back by itself.").to_string(), t.fraco));
    }
    if e.perdidos > 0 {
        avisos.push((tf!("{} of the history is damaged on disk. The rest opens normally."; tamanho(e.perdidos as u64)), CORAL));
    }
    d.topo(22.0);
    for (s, c) in avisos {
        escrever(q, &mut d, &s, c);
        d.topo(8.0);
    }
}

// Quando o histórico não abre --------------------------------------------------------------------------------------------------
fn parada(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    // Antes do campo do código, que a tomaria para si.
    if q.tecla_crua(Tecla::ESC, Mods::NADA) {
        if e.sem_codigo {
            tenho_o_codigo(e, true);
        } else {
            sair(e);
        }
    }
    let mut d = r;
    d.baixo(r.a * 0.3);
    let b = ret(r.meio().0 - 110.0, d.meio().1 + 64.0, 220.0, 40.0);
    // Dois botões, lado a lado.
    let (b1, b2) = (b.mover(-116.0, 0.0), b.mover(116.0, 0.0));
    match e.situacao.clone() {
        Situacao::EmUso => {
            recado(q, d, t!("guarda-clip is still open"), t!("It owns the history until it's closed. When you switch, it closes and everything you've copied shows up here."), t.texto);
            if q.botao(id("assumir"), b, t!("Switch to winshell"), Botao::Principal) {
                e.pedir(Pedido::Assumir);
            }
        }
        Situacao::PrecisaCodigo { .. } if e.sem_codigo => {
            recado(q, d, t!("Start a new history?"), t!("The old one isn't deleted: it stays on this PC, locked, in a folder next to the new one. If you find the code, it still opens."), t.texto);
            if q.botao(id("recomecar"), b1, t!("Start a new history"), Botao::Principal) {
                e.pedir(Pedido::Recomecar);
            }
            if q.botao(id("tenho o codigo"), b2, t!("Back"), Botao::Comum) {
                tenho_o_codigo(e, true);
            }
        }
        Situacao::PrecisaCodigo { errado } => {
            let (a, c) = if errado { (t!("This code doesn't open the history"), CORAL) } else { (t!("The history key no longer works"), t.texto) };
            recado(q, d, a, t!("This happens when the Windows account is rebuilt. Type the code you saved above. Nothing was deleted."), c);
            if q.botao(id("recuperar"), b1, t!("Open with the code"), Botao::Principal) {
                recuperar(e);
            }
            if q.botao(id("sem codigo"), b2, t!("I don't have the code"), Botao::Comum) {
                tenho_o_codigo(e, false);
            }
        }
        Situacao::Parada(m) => {
            recado(q, d, t!("The history didn't open"), &m, CORAL);
            if q.botao(id("de novo"), b, t!("Try again"), Botao::Principal) {
                e.pedir(Pedido::Assumir);
            }
        }
        _ => recado(q, r, t!("Opening…"), "", t.fraco),
    }
}

fn tenho_o_codigo(e: &mut Estado, sim: bool) {
    (e.sem_codigo, e.focou) = (!sim, false);
}

/// O que não deu certo, em até duas linhas. `false`: não há nada a dizer.
fn aviso(q: &mut Quadro, e: &mut Estado, r: Ret) -> bool {
    let Some((m, falta)) = e.avisar_falha() else { return false };
    q.acordar_em(falta + 0.02);
    let est = Estilo::novo(13.0).forte().linhas();
    let a = q.d.altura(&m, &est, r.l).min(r.a - 4.0);
    q.d.texto(ret(r.x, r.meio().1 - a / 2.0, r.l, a + 2.0), &m, &est, CORAL);
    true
}
fn rodape(q: &mut Quadro, e: &mut Estado, r: Ret, programas: bool) {
    let t = q.t;
    q.d.ret(ret(r.x, r.y, r.l, 1.0), t.divisa);
    let mut d = r.recuar_xy(8.0, 0.0);
    if programas || e.situacao != Situacao::Pronta {
        let mut d = d.recuar_xy(8.0, 0.0);
        let dica = if programas || e.sem_codigo { t!("Esc goes back") } else { t!("Esc closes") };
        q.d.texto(d.dir(160.0), dica, &Estilo::novo(12.0).direita(), t.fraco);
        aviso(q, e, d);
        return;
    }
    let est = Estilo::novo(13.0).forte().centro();
    for (f, nome) in FILTROS.map(|(f, n)| (f, t!(n))) {
        let l = q.d.largura(nome, &est) + 24.0;
        let b = d.esq(l).centro(l, 36.0);
        d.esq(2.0);
        let atual = e.filtro == f;
        let s = q.tocar(id(("filtro", nome)), b, Papel::Aba, nome);
        q.estado(s.id, winshell::ui::Estado::Escolhido(atual));
        realce(q, &s, t.raio(8.0));
        let g = q.liga(id((s.id, "a")), atual, FIRME).clamp(0.0, 1.0);
        q.d.caixa(b, t.raio(8.0), t.ativo.alfa(t.ativo.a * g));
        q.d.texto(b, nome, &est, t.fraco.misturar(t.texto, g));
        if s.clicou {
            filtrar(q, e, f);
        }
    }
    // Quem foi barrado aparece no próprio botão.
    let n = e.barradas();
    let nome = if n > 0 { tf!("Programs · {} blocked"; milhar(n as u64)) } else { t!("Programs").into() };
    let l = q.d.largura(&nome, &est) + 56.0;
    let b = d.dir(l).centro(l, 36.0);
    let s = q.tocar(id("ver programas"), b, Papel::Botao, t!("Who reads what you copy"));
    realce(q, &s, t.raio(8.0));
    q.d.icone(ic::ESCUDO, ret(b.x + 12.0, b.y, 20.0, b.a), 18.0, if n > 0 { VERDE } else { t.fraco });
    q.d.texto(ret(b.x + 38.0, b.y, l - 46.0, b.a), &nome, &Estilo::novo(13.0).forte(), t.texto);
    if s.clicou {
        trocar_vista(e, true);
    }
    let d = d.recuar_xy(12.0, 0.0);
    if aviso(q, e, d) {
        return;
    }
    let dica = if e.achados.is_empty() { "" } else { t!("Enter  paste     Ctrl+Enter  text only") };
    if d.l > q.d.largura(dica, &Estilo::novo(12.0)) {
        q.d.texto(d, dica, &Estilo::novo(12.0).centro(), t.fraco);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn numeros() {
        assert_eq!((milhar(7), milhar(1000), milhar(1234567)), ("7".into(), "1.000".into(), "1.234.567".into()));
        assert_eq!((tamanho(1), tamanho(2_400_000)), ("1 KB".into(), "2,3 MB".into()));
        assert_eq!((conta(1, "letra", "letras"), conta(0, "letra", "letras")), ("1 letra".into(), "0 letras".into()));
    }
}

/// O ícone de um programa. Os do Windows chegam de outra linha; até lá, fica o lugar dele.
fn icone(q: &mut Quadro, e: &mut Estado, exe: &str, nome: &str, r: Ret) {
    let k = exe.to_lowercase();
    if let Some(c) = chapados::do_programa(&k) {
        chapados::desenhar(q.d, &q.t, &c, r);
        return;
    }
    match e.icones.get(&k) {
        Some(Icone::Pronto(i)) => {
            if !q.d.imagem(i, r, Ajuste::Caber, 0.0, 1.0) {
                e.icones.remove(&k);
                q.animar();
            }
        }
        Some(Icone::Nenhum) => {
            q.d.caixa(r, q.t.raio(r.l * 0.25), Cor::hex(0x33333e));
            let l: String = nome.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
            q.d.texto(r, &l, &Estilo::novo(r.l * 0.5).negrito().centro(), BRANCO);
        }
        Some(Icone::Esperando) => {}
        None => {
            e.pedir_icone(&k);
            if e.amostra {
                q.animar();
            }
        }
    }
}
/// Linha de lista com realce suave.
fn realce(q: &mut Quadro, s: &Resposta, raio: f32) {
    let g = q.liga(id((s.id, "g")), s.sobre || s.segura, FIRME);
    let c = q.t.sobre;
    q.d.caixa(s.ret, raio, c.alfa(c.a * g));
    q.marca_foco(s, raio);
}
