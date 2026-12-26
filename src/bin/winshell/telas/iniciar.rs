//! O lançador: uma caixa no meio da tela que faz tudo pelo teclado. Digitar filtra, as setas escolhem, Enter abre, Tab troca o que
//! se lista: tudo, só as janelas abertas ou energia.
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
const LINHA: f32 = 46.0;
const PE: f32 = 44.0;
const LINHAS: usize = 9;
/// Altura com a lista cheia.
pub const MAIOR: f32 = CAMPO + LINHAS as f32 * LINHA + 16.0 + PE;
const MODOS: [(Modo, &str); 3] = [(Modo::Tudo, marca!("All")), (Modo::Janelas, marca!("Windows|open")), (Modo::Energia, marca!("Power"))];
fn campo() -> Id {
    id("busca")
}
/// O alto segue quantos resultados há; vazio, sobra lugar para o recado.
pub fn tamanho(e: &Estado) -> (f32, f32) {
    let n = if e.iniciar.confirmar.is_some() || e.iniciar.menu.is_some() { LINHAS } else { e.iniciar.itens.len().clamp(3, LINHAS) };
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
    // Copiou uma conta: mostra que deu certo e sai.
    if let Some(c) = e.iniciar.copiou {
        let falta = 0.7 - (e.agora - c);
        if falta <= 0.0 {
            e.iniciar.copiou = None;
            sair(e);
        } else {
            q.acordar_em(falta + 0.01);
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
        Modo::Tudo => t!("App, file, setting or math"),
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
    let mut esc = e.iniciar.escolhido.min(n - 1);
    if !modal {
        let antes = esc;
        for (tecla, novo) in [
            (Tecla::BAIXO, (esc + 1) % n),
            (Tecla::CIMA, (esc + n - 1) % n),
            (Tecla::PGDN, (esc + LINHAS - 1).min(n - 1)),
            (Tecla::PGUP, esc.saturating_sub(LINHAS - 1)),
        ] {
            if q.tecla_crua(tecla, Mods::NADA) {
                esc = novo;
            }
        }
        if esc != antes {
            q.mostrar_na_rolagem(k, esc as f32 * LINHA, LINHA);
        }
        e.iniciar.escolhido = esc;
    }
    let mut d = r;
    if n as f32 * LINHA > d.a + 0.5 {
        d.dir(9.0);
    }
    let y0 = q.rolar(k, d, n as f32 * LINHA);
    q.recortar(d);
    let marca = q.mola(id("achado marca"), esc as f32 * LINHA, FIRME);
    let raio = t.raio(10.0);
    q.d.caixa(ret(d.x, d.y - y0 + marca, d.l, LINHA), raio, BRANCO);
    let mut feito = None;
    let nota = Estilo::novo(13.0).direita();
    for i in (y0 / LINHA) as usize..n.min(((y0 + d.a) / LINHA) as usize + 1) {
        let item = e.iniciar.itens[i].clone();
        let l = ret(d.x, d.y - y0 + i as f32 * LINHA, d.l, LINHA);
        let tipo = item.tipo();
        let s = q.tocar(id(("achado", item.chave())), l, Papel::Item, &format!("{}, {}", item.nome(), tipo));
        q.estado(s.id, winshell::ui::Estado::Escolhido(i == esc));
        if i != esc {
            realce(q, &s, raio);
        }
        let perto = (1.0 - ((marca - i as f32 * LINHA).abs() / LINHA)).clamp(0.0, 1.0);
        let (forte, fraco) = (t.texto.misturar(TINTA, perto), t.fraco.misturar(Cor::hex(0x3a3a46), perto));
        busca::icone(q, e, &item, ret(l.x + 10.0, l.y + 8.0, 30.0, 30.0));
        let copiou = i == esc && e.iniciar.copiou.is_some();
        let tipo = if copiou { t!("Copied") } else { &tipo };
        let lt = q.d.largura(tipo, &nota).min(l.l * 0.4) + 4.0;
        q.d.texto(ret(l.direita() - 14.0 - lt, l.y, lt, l.a), tipo, &nota, fraco);
        q.d.texto(ret(l.x + 54.0, l.y, l.l - 54.0 - lt - 30.0, l.a), item.nome(), &Estilo::novo(15.0).forte(), forte);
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
    for (tecla, m, a) in [(Tecla::ENTER, Mods::NADA, "Enter"), (Tecla::ENTER, Mods::CTRL, "Ctrl+Enter"), (Tecla::DELETE, shift, "Shift+Delete")] {
        if atuais.iter().any(|x| x.1 == a) && q.tecla_crua(tecla, m) {
            feito = atuais.iter().find(|x| x.1 == a).map(|x| x.2.clone());
        }
    }
    if q.tecla_crua(Tecla::MENU, Mods::NADA) || q.tecla_crua(Tecla(121), shift) {
        abrir_menu(q, e, &item, (d.x + 54.0, (d.y - y0 + (esc + 1) as f32 * LINHA).clamp(d.y, d.base())));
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
        _ if e.iniciar.procurando => (t!("Searching…"), ""),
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
    let dica = match e.iniciar.itens.get(e.iniciar.escolhido).map(|i| busca::acoes(e, i)) {
        Some(l) => l.iter().filter(|a| !a.1.is_empty()).take(2).map(|a| format!("{}  {}", a.1, a.0.to_lowercase())).collect::<Vec<_>>().join("     "),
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
