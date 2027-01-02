//! O lançador: uma caixa no meio da tela que faz tudo pelo teclado. Digitar filtra, as quatro setas andam pela grade, Enter abre, Tab
//! troca o que se lista: tudo, só as janelas abertas ou energia. O melhor resultado já vem escolhido.
use super::{
    busca::{self, Pedido},
    realce,
};
use crate::{
    estado::{Estado, Modo},
    motor::sistema::Energia,
};
use winshell::ui::*;

const LARGURA: f32 = 640.0;
const CAMPO: f32 = 60.0;
const LINHA: f32 = 112.0;
const PE: f32 = 44.0;
const LINHAS: usize = 4;
pub const ICONE: f32 = 48.0;
/// Altura com a grade cheia.
pub const MAIOR: f32 = CAMPO + LINHAS as f32 * LINHA + 16.0 + PE;
const MODOS: [(Modo, &str); 3] = [(Modo::Tudo, marca!("All")), (Modo::Janelas, marca!("Windows|open")), (Modo::Energia, marca!("Power"))];
fn campo() -> Id {
    id("busca")
}
/// Quantos por linha. Título de janela é comprido e pede peças largas; a conta fica com a linha toda.
fn colunas(e: &Estado) -> usize {
    match e.iniciar.modo {
        _ if matches!(e.iniciar.itens.first(), Some(busca::Item::Conta(_))) => 1,
        Modo::Tudo => 6,
        Modo::Janelas => 3,
        Modo::Energia => 5,
    }
}
/// Para onde a seta leva, sem sair da grade. Para baixo em uma linha incompleta, vai ao último.
fn andar(de: usize, n: usize, col: usize, t: Tecla) -> usize {
    let ultimo = n.saturating_sub(1);
    match t {
        Tecla::DIR => (de + 1).min(ultimo),
        Tecla::ESQ => de.saturating_sub(1),
        Tecla::BAIXO if de / col < ultimo / col => (de + col).min(ultimo),
        Tecla::CIMA if de >= col => de - col,
        Tecla::PGDN => (de + col * (LINHAS - 1)).min(ultimo),
        Tecla::PGUP => de.checked_sub(col * (LINHAS - 1)).unwrap_or(de % col),
        _ => de,
    }
}
/// O alto segue quantos resultados há; vazio, sobra lugar para o recado.
pub fn tamanho(e: &Estado) -> (f32, f32) {
    let n = if e.iniciar.confirmar.is_some() || e.iniciar.menu.is_some() { LINHAS } else { e.iniciar.itens.len().div_ceil(colunas(e)).clamp(1, LINHAS) };
    (LARGURA, CAMPO + n as f32 * LINHA + 16.0 + PE)
}

pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let mut d = r;
    let topo = d.topo(CAMPO);
    let pe = d.baixo(PE);
    let modal = e.iniciar.confirmar.is_some() || e.iniciar.menu.is_some();
    // Com um menu ou pergunta por cima, o teclado é deles; depois volta para a busca.
    if modal {
        if e.iniciar.focou {
            q.focar(0);
            e.iniciar.focou = false;
        }
    } else if !e.iniciar.focou {
        q.focar(campo());
        e.iniciar.focou = true;
    }
    if !modal {
        q.quer_tab();
        teclas(q, e);
    }
    // A lista vem antes do campo: setas, Enter e Ctrl+C são dela, e o que ela não usa fica com o texto.
    lista(q, e, d.recuar_xy(8.0, 8.0), modal);
    rodape(q, e, pe);
    entrada(q, e, topo, modal);
    if let Some(p) = q.menu(&mut e.iniciar.menu) {
        busca::pedir(e, p);
    }
    if let Some(x) = e.iniciar.confirmar {
        confirmar(q, e, x);
    }
    // Copiou uma conta: mostra que deu certo e sai. Se não deu, conta e fica.
    if let Some((deu, quando)) = e.iniciar.copiou {
        let falta = if deu { 0.7 } else { 3.0 } - (e.agora - quando);
        if falta > 0.0 {
            q.acordar_em(falta + 0.01);
        } else {
            e.iniciar.copiou = None;
            if deu {
                sair(e);
            }
        }
    }
}
fn sair(e: &mut Estado) {
    e.fechar_painel();
    e.agir(crate::acao::Acao::Devolver);
}
fn trocar(q: &mut Quadro, e: &mut Estado, m: Modo) {
    e.iniciar.modo = m;
    e.rebuscar();
    q.por_rolagem(id("achados"), 0.0);
    q.focar(campo());
}
fn teclas(q: &mut Quadro, e: &mut Estado) {
    let i = MODOS.iter().position(|m| m.0 == e.iniciar.modo).unwrap_or(0);
    let n = MODOS.len();
    if q.tecla_crua(Tecla::TAB, Mods::NADA) {
        trocar(q, e, MODOS[(i + 1) % n].0);
    } else if q.tecla_crua(Tecla::TAB, Mods { shift: true, ..Mods::NADA }) {
        trocar(q, e, MODOS[(i + n - 1) % n].0);
    }
    if q.tecla_crua(Tecla::ESC, Mods::NADA) {
        if e.iniciar.campo.texto().is_empty() {
            sair(e);
        } else {
            e.iniciar.campo.por("");
            e.rebuscar();
            q.focar(campo());
        }
    }
}

fn entrada(q: &mut Quadro, e: &mut Estado, r: Ret, modal: bool) {
    let t = q.t;
    let raio = t.raio(18.0);
    let tinta = t.no_destaque;
    q.d.caixa(r, raio, t.destaque);
    q.d.ret(ret(r.x, r.y + raio, r.l, r.a - raio), t.destaque);
    q.d.icone_em(ic::BUSCA, ret(r.x + 20.0, r.y + 18.0, 24.0, 24.0), 24.0, tinta, 2.6, 1.0);
    // Digitar com qualquer peça escolhida volta para o campo.
    if !modal {
        if let Some(l) = q.letra() {
            e.iniciar.campo.inserir(l.encode_utf8(&mut [0; 4]), true);
            q.focar(campo());
            e.rebuscar();
        }
    }
    let dica = match e.iniciar.modo {
        Modo::Tudo => t!("App, setting or math"),
        Modo::Janelas => t!("Which window?"),
        Modo::Energia => t!("Lock, restart, shut down…"),
    };
    let n = e.iniciar.itens.len();
    let conta = if n == 0 { String::new() } else { format!("{} / {n}", e.iniciar.escolhido.min(n - 1) + 1) };
    let est = Estilo::novo(13.0).forte().direita();
    let lc = q.d.largura(&conta, &est) + 22.0;
    q.d.texto(ret(r.direita() - lc, r.y, lc - 20.0, r.a), &conta, &est, tinta.alfa(0.7));
    let resp = q.campo(
        campo(),
        ret(r.x + 58.0, r.y, r.l - 58.0 - lc - 8.0, r.a),
        &mut e.iniciar.campo,
        &OpcoesCampo { dica, estilo: Estilo::novo(20.0).forte(), nu: true, cor: Some(tinta), cor_dica: Some(tinta.alfa(0.7)), ..Default::default() },
    );
    if resp.mudou {
        e.rebuscar();
        q.por_rolagem(id("achados"), 0.0);
    }
}

fn lista(q: &mut Quadro, e: &mut Estado, r: Ret, modal: bool) {
    let t = q.t;
    let n = e.iniciar.itens.len();
    if n == 0 {
        return vazio(q, e, r);
    }
    let k = id("achados");
    let col = colunas(e);
    let mut esc = e.iniciar.escolhido.min(n - 1);
    if !modal {
        let antes = esc;
        for tecla in [Tecla::BAIXO, Tecla::CIMA, Tecla::ESQ, Tecla::DIR, Tecla::PGDN, Tecla::PGUP] {
            // Com um só por linha, os lados ficam com o texto.
            if (col > 1 || !matches!(tecla, Tecla::ESQ | Tecla::DIR)) && q.tecla_crua(tecla, Mods::NADA) {
                esc = andar(esc, n, col, tecla);
            }
        }
        if esc != antes {
            q.mostrar_na_rolagem(k, (esc / col) as f32 * LINHA, LINHA);
        }
        e.iniciar.escolhido = esc;
    }
    let linhas = n.div_ceil(col);
    let mut d = r;
    if linhas as f32 * LINHA > d.a + 0.5 {
        d.dir(9.0);
    }
    let y0 = q.rolar(k, d, linhas as f32 * LINHA);
    // Em pixels inteiros o ícone sai como veio, sem borrar.
    let largo = (d.l / col as f32).floor();
    let peca = |i: usize| ret(d.x + (i % col) as f32 * largo, (d.y - y0 + (i / col) as f32 * LINHA).round(), largo, LINHA);
    q.recortar(d);
    let (mx, my) = (q.mola(id("achado x"), (esc % col) as f32, FIRME), q.mola(id("achado y"), (esc / col) as f32, FIRME));
    let raio = t.raio(12.0);
    q.d.caixa(ret(d.x + mx * largo, d.y - y0 + my * LINHA, largo, LINHA).recuar(2.0), raio, BRANCO);
    let mut feito = None;
    for i in (y0 / LINHA) as usize * col..n.min((((y0 + d.a) / LINHA) as usize + 1) * col) {
        let item = e.iniciar.itens[i].clone();
        let l = peca(i);
        let s = q.tocar(id(("achado", item.chave())), l, Papel::Item, &format!("{}, {}", item.nome(), item.tipo()));
        q.estado(s.id, winshell::ui::Estado::Escolhido(i == esc));
        if i != esc {
            realce(q, &Resposta { ret: l.recuar(2.0), ..s }, raio);
        }
        let longe = (mx - (i % col) as f32).abs().max((my - (i / col) as f32).abs());
        let forte = t.texto.misturar(TINTA, (1.0 - longe).clamp(0.0, 1.0));
        busca::icone(q, e, &item, ret((l.meio().0 - ICONE / 2.0).round(), l.y + 12.0, ICONE, ICONE));
        let texto = ret(l.x + 8.0, l.y + 66.0, l.l - 16.0, 38.0);
        q.recortar(texto);
        // Nome de uma palavra comprida não quebra: ganha reticências.
        let est = Estilo::novo(13.0).forte().centro();
        let nome = item.nome();
        if q.d.largura(nome, &est) <= texto.l || !nome.contains(' ') || q.d.altura(nome, &est.linhas(), texto.l) > texto.a {
            q.d.texto(ret(texto.x, texto.y, texto.l, 20.0), nome, &est, forte);
        } else {
            q.d.texto(texto, nome, &est.linhas(), forte);
        }
        q.soltar();
        if s.clicou {
            feito = busca::acoes(e, &item).into_iter().next().map(|a| a.2);
        }
        if s.do_meio {
            if let busca::Item::Janela(j, _) = &item {
                feito = Some(Pedido::Fechar(j.h));
            }
        }
        if s.direito {
            e.iniciar.escolhido = i;
            abrir_menu(q, e, &item, q.rato().unwrap_or(l.meio()));
        }
    }
    q.soltar();
    q.barra_rolagem(k, r);
    if modal {
        return;
    }
    let item = e.iniciar.itens[esc].clone();
    let atuais = busca::acoes(e, &item);
    let shift = Mods { shift: true, ..Mods::NADA };
    // A tecla que continua apertada não faz de novo: ela fecharia as janelas uma atrás da outra.
    let repete = matches!(q.evento(), Some(Evento::Tecla { repete: true, .. }));
    for (tecla, m, a) in [(Tecla::ENTER, Mods::NADA, "Enter"), (Tecla::ENTER, Mods::CTRL, "Ctrl+Enter"), (Tecla::DELETE, shift, "Shift+Delete")] {
        if atuais.iter().any(|x| x.1 == a) && q.tecla_crua(tecla, m) && !repete {
            feito = atuais.iter().find(|x| x.1 == a).map(|x| x.2.clone());
        }
    }
    if q.tecla_crua(Tecla::MENU, Mods::NADA) || q.tecla_crua(Tecla(121), shift) {
        let l = peca(esc);
        abrir_menu(q, e, &item, (l.x + 12.0, l.base().clamp(d.y, d.base())));
    }
    if e.iniciar.campo.selecao().is_empty() && q.tecla_crua(Tecla::de('C'), Mods::CTRL) {
        feito = atuais.iter().find(|x| matches!(x.2, Pedido::Copiar(_))).map(|x| x.2.clone());
    }
    if let Some(p) = feito {
        busca::pedir(e, p);
    }
}
fn abrir_menu(_: &Quadro, e: &mut Estado, item: &busca::Item, p: (f32, f32)) {
    let l = busca::acoes(e, item).into_iter().map(|(n, a, p)| ItemMenu::novo(n, p).atalho(a)).collect();
    e.iniciar.menu = Some(Menu::em(l, p));
}
fn vazio(q: &mut Quadro, e: &Estado, d: Ret) {
    let t = q.t;
    let (a, b) = match e.iniciar.modo {
        Modo::Janelas if e.janelas.is_empty() => (t!("No open windows"), ""),
        _ if e.iniciar.campo.texto().trim().is_empty() => (t!("No apps found"), ""),
        _ => (t!("Nothing with that name"), t!("Try another word, or just the beginning of it.")),
    };
    let m = d.meio().1 - if b.is_empty() { 13.0 } else { 26.0 };
    q.d.texto(ret(d.x, m, d.l, 26.0), a, &Estilo::novo(16.0).forte().centro(), t.texto);
    q.d.texto(ret(d.x, m + 26.0, d.l, 22.0), b, &Estilo::novo(13.0).centro(), t.fraco);
}

/// O que se lista e as teclas do escolhido.
fn rodape(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    q.d.ret(ret(r.x, r.y, r.l, 1.0), t.divisa);
    let mut d = r.recuar_xy(8.0, 0.0);
    let est = Estilo::novo(13.0).forte().centro();
    for (m, nome) in MODOS.map(|(m, n)| (m, t!(n))) {
        let l = q.d.largura(nome, &est) + 24.0;
        let b = d.esq(l).centro(l, 30.0);
        d.esq(2.0);
        let atual = e.iniciar.modo == m;
        let s = q.tocar(id(("modo", nome)), b, Papel::Aba, nome);
        q.estado(s.id, winshell::ui::Estado::Escolhido(atual));
        realce(q, &s, t.raio(8.0));
        let g = q.liga(id((s.id, "a")), atual, FIRME).clamp(0.0, 1.0);
        q.d.caixa(b, t.raio(8.0), t.ativo.alfa(t.ativo.a * g));
        q.d.texto(b, nome, &est, t.fraco.misturar(t.texto, g));
        if s.clicou {
            trocar(q, e, m);
        }
    }
    let dica = match e.iniciar.itens.get(e.iniciar.escolhido) {
        _ if matches!(e.iniciar.copiou, Some((true, _))) => t!("Copied").into(),
        _ if e.iniciar.copiou.is_some() => t!("Couldn't copy").into(),
        Some(i) => {
            // Só o que não é programa precisa dizer o que é.
            let tipo = Some(i.tipo()).filter(|_| !matches!(i, busca::Item::App(_) | busca::Item::Energia(_)));
            let l = busca::acoes(e, i);
            tipo.into_iter().chain(l.iter().filter(|a| !a.1.is_empty()).take(2).map(|a| format!("{}  {}", a.1, a.0.to_lowercase()))).collect::<Vec<_>>().join("     ")
        }
        None => String::new(),
    };
    q.d.texto(d.recuar_xy(8.0, 0.0), &dica, &Estilo::novo(12.0).direita(), t.fraco);
}
fn confirmar(q: &mut Quadro, e: &mut Estado, x: Energia) {
    let n = e.janelas.len();
    let titulo = match x {
        Energia::Sair => t!("Sign out?"),
        Energia::Reiniciar => t!("Restart the computer?"),
        _ => t!("Shut down the computer?"),
    };
    let texto = match n {
        0 => t!("No programs are open.").to_string(),
        1 => t!("One program is open and will be closed. Save your work first.").into(),
        n => tf!("{n} windows are open and will be closed. Save your work first.", n),
    };
    match q.dialogo(id("confirmar energia"), titulo, &texto, &[(x.nome(), Botao::Perigo), (t!("Cancel"), Botao::Comum)]) {
        Some(0) => {
            e.iniciar.confirmar = None;
            e.agir(crate::acao::Acao::Energia(x));
            e.fechar_painel();
        }
        Some(_) => e.iniciar.confirmar = None,
        None => {}
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn as_setas_andam_pela_grade() {
        // 14 itens em linhas de 6: a última tem 2.
        let a = |de, t| andar(de, 14, 6, t);
        assert_eq!((a(0, Tecla::DIR), a(5, Tecla::DIR), a(13, Tecla::DIR)), (1, 6, 13));
        assert_eq!((a(6, Tecla::ESQ), a(0, Tecla::ESQ)), (5, 0));
        assert_eq!((a(1, Tecla::BAIXO), a(7, Tecla::BAIXO), a(10, Tecla::BAIXO), a(12, Tecla::BAIXO)), (7, 13, 13, 12));
        assert_eq!((a(13, Tecla::CIMA), a(3, Tecla::CIMA)), (7, 3));
        assert_eq!((a(0, Tecla::PGDN), a(13, Tecla::PGUP)), (13, 1));
        assert_eq!(andar(0, 1, 6, Tecla::BAIXO), 0);
    }
    #[test]
    fn o_lancador_cresce_ate_o_limite() {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        e.abrir_lancador(Modo::Janelas);
        let um = e.iniciar.itens[0].clone();
        let mut antes = 0.0;
        for (modo, por_linha) in [(Modo::Tudo, 6), (Modo::Janelas, 3), (Modo::Energia, 5)] {
            e.iniciar.modo = modo;
            for n in 0..200 {
                e.iniciar.itens = vec![um.clone(); n];
                let (l, a) = tamanho(&e);
                assert!(l == LARGURA && a <= MAIOR, "{n}: {a}");
                let linhas = n.div_ceil(por_linha).clamp(1, LINHAS) as f32;
                assert_eq!(a, CAMPO + linhas * LINHA + 16.0 + PE);
                assert!(n == 0 || a >= antes, "encolheu com mais um item");
                antes = a;
            }
        }
        // A pergunta e o menu de um item precisam da altura toda, mesmo com um resultado só.
        e.iniciar.itens.truncate(1);
        e.iniciar.confirmar = Some(crate::motor::sistema::Energia::Desligar);
        assert_eq!(tamanho(&e).1, CAMPO + LINHAS as f32 * LINHA + 16.0 + PE);
    }
}
