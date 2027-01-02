//! As perguntas: excluir de vez, esvaziar, conflito de nomes, erros, renomear vários e fechar com algo em andamento.
use super::{
    acoes::*,
    app::*,
    itens::{Tipo, *},
    operacoes::{Alvo, Conflito, Pedido},
    pecas::*,
};
use winshell::ui::*;

/// A menor largura que o texto de uma pergunta tem.
const LARGURA: f32 = 372.0;

/// Um nome de 250 letras empurraria os botões para fora da janela.
fn curto(n: &str) -> String {
    if n.chars().count() > 80 {
        n.chars().take(78).collect::<String>() + "…"
    } else {
        n.into()
    }
}
fn quem(v: &[Alvo]) -> String {
    match v {
        [i] => format!("“{}”", curto(&i.nome)),
        _ => itens(v.len() as u64),
    }
}

impl Arquivos {
    /// Uma pergunta que surge sozinha espera a que está na tela: tomar o lugar dela a deixaria sem resposta.
    pub fn perguntar(&mut self, d: Dialogo) {
        match self.dialogo {
            // Antes de fechar há o que responder.
            None | Some(Dialogo::Fechar) => (self.dialogo, self.surgiu) = (Some(d), Some(-1.0)),
            _ => self.espera.push_back(d),
        }
    }
    pub fn dialogos(&mut self, q: &mut Quadro) {
        // A tecla ou o clique que iam para outro lugar não respondem ao que acabou de surgir debaixo deles.
        if let Some(desde) = &mut self.surgiu {
            if *desde < 0.0 || matches!(q.evento(), Some(Evento::Aperta { .. })) {
                *desde = q.agora;
            }
            if q.agora - *desde < 0.5 {
                q.consumir();
            } else {
                self.surgiu = None;
            }
        }
        self.dialogo_da_vez(q);
        if self.dialogo.is_none() {
            self.surgiu = None;
            if let Some(d) = self.espera.pop_front() {
                self.perguntar(d);
                q.animar();
            }
        }
    }
    fn dialogo_da_vez(&mut self, q: &mut Quadro) {
        let Some(d) = self.dialogo.take() else { return };
        match d {
            Dialogo::Excluir(v) => {
                let t = if v.len() == 1 { tf!("Delete {} for good?"; quem(&v)) } else { tf!("Delete {} for good?"; quem(&v)) };
                match q.dialogo(
                    id("excluir"),
                    &t,
                    t!("It won't go to the Recycle Bin and can't be undone."),
                    &[(t!("Delete for good"), Botao::Perigo), (t!("Cancel"), Botao::Comum)],
                ) {
                    Some(0) => self.operar(Pedido::Excluir { itens: v, de_vez: true }, Feito::Apagou),
                    Some(_) => {}
                    None => self.dialogo = Some(Dialogo::Excluir(v)),
                }
            }
            Dialogo::SemLixeira(v) => {
                let t = t!("The Recycle Bin can't take this");
                let x = tf!("There isn't one in this place, or there's no room in it. Deleting {} is forever: it can't be undone."; quem(&v));
                match q.dialogo(id("sem lixeira"), t, &x, &[(t!("Delete for good"), Botao::Perigo), (t!("Keep"), Botao::Comum)]) {
                    Some(0) => self.operar(Pedido::Excluir { itens: v, de_vez: true }, Feito::Apagou),
                    Some(_) => {}
                    None => self.dialogo = Some(Dialogo::SemLixeira(v)),
                }
            }
            Dialogo::Esvaziar(n, t) => {
                let texto = if t > 0 {
                    tf!("{} will be deleted forever, freeing {}."; itens(n as u64), tamanho(t))
                } else {
                    tf!("{} will be deleted forever."; itens(n as u64))
                };
                let texto = if n == 1 { texto.replace("serão excluídos", "será excluído").replace("liberam", "libera") } else { texto };
                match q.dialogo(id("esvaziar"), t!("Empty the Recycle Bin?"), &texto, &[(t!("Empty|verb"), Botao::Perigo), (t!("Cancel"), Botao::Comum)]) {
                    Some(0) => {
                        // Com a Lixeira aberta, apaga o que você está vendo; de fora, tudo que houver nela.
                        let l = &self.a().vista.lista;
                        let v = if self.a().local == super::enderecos::Local::Lixeira { l.itens.iter().map(|i| self.alvo(i)).collect() } else { vec![] };
                        self.operar(Pedido::Esvaziar(v), Feito::Esvaziou);
                    }
                    Some(_) => {}
                    None => self.dialogo = Some(Dialogo::Esvaziar(n, t)),
                }
            }
            Dialogo::Conflito(c, feito) => {
                let t = match (&c.nomes[..], c.quantos) {
                    ([n, ..], 1) => tf!("There's already a “{n}” here", n = curto(n)),
                    (_, k) => tf!("{k} items already exist here", k),
                };
                let mut x = String::new();
                if c.quantos > 1 {
                    x = c.nomes.iter().take(4).map(|n| encurtar(q.d, n, &E14, LARGURA)).collect::<Vec<_>>().join("\n");
                    if c.quantos > 4 {
                        x += &tf!("\nand {} more"; c.quantos - 4);
                    }
                    x += "\n\n";
                }
                let (sem, troca) = if c.sem_lixeira {
                    (t!("There's no Recycle Bin in this place: Replace deletes what's here for good. Keep both renames what's arriving."), Botao::Perigo)
                } else {
                    (t!("Replace sends what's here to the Recycle Bin. Keep both renames what's arriving."), Botao::Comum)
                };
                x += sem;
                let b = [(t!("Keep both"), Botao::Principal), (t!("Replace"), troca), (t!("Skip"), Botao::Comum), (t!("Cancel"), Botao::Leve)];
                let escolha = match dialogo_largo(q, id("conflito"), &t, &x, &b) {
                    Some(0) => Some(Conflito::Manter),
                    Some(1) if c.sem_lixeira => Some(Conflito::SubstituirDeVez),
                    Some(1) => Some(Conflito::Substituir),
                    Some(2) => Some(Conflito::Pular),
                    Some(_) => return,
                    None => {
                        self.dialogo = Some(Dialogo::Conflito(c, feito));
                        return;
                    }
                };
                if let Pedido::Levar { itens, para, mover, .. } = c.pedido {
                    self.operar(Pedido::Levar { itens, para, mover, conflito: escolha }, feito);
                }
            }
            Dialogo::Trocar(v) => {
                let antigos: Vec<Alvo> = v.iter().map(|t| Alvo::so(&t.antigo)).collect();
                let t = if v.len() == 1 { t!("Delete the old one for good?") } else { t!("Delete the old ones for good?") };
                let x = tf!("The Recycle Bin can't take {}. What just arrived is next to it, with a number in the name."; quem(&antigos));
                match q.dialogo(id("trocar"), t, &x, &[(t!("Delete for good"), Botao::Perigo), (t!("Keep both"), Botao::Comum)]) {
                    Some(0) => self.operar(Pedido::Trocar(v), Feito::Trocou),
                    Some(_) => {}
                    None => self.dialogo = Some(Dialogo::Trocar(v)),
                }
            }
            Dialogo::Erros(v) => {
                let (mut x, mut ditos) = (String::new(), 0);
                for (n, m) in v.iter().take(8) {
                    let n = encurtar(q.d, n, &E14, (LARGURA - q.d.largura(m, &E14) - 12.0).max(LARGURA / 2.0));
                    let mais = format!("{x}{}{}{m}", if x.is_empty() { "" } else { "\n" }, if n.is_empty() { n } else { n + ": " });
                    // Em janela baixa entram menos.
                    if ditos > 0 && q.d.altura(&mais, &E14.linhas(), LARGURA) > q.area.a - 200.0 {
                        break;
                    }
                    (x, ditos) = (mais, ditos + 1);
                }
                if v.len() > ditos {
                    x += &tf!("\nand {} more"; v.len() - ditos);
                }
                if q.dialogo(id("erros"), t!("What was left out"), &x, &[(t!("Got it"), Botao::Principal)]).is_none() {
                    self.dialogo = Some(Dialogo::Erros(v));
                }
            }
            Dialogo::Fechar => match q.dialogo(
                id("fechar"),
                t!("Something is still in progress"),
                t!("Closing now stops it halfway. What's already finished stays as it is."),
                &[(t!("Stay here"), Botao::Principal), (t!("Close anyway"), Botao::Perigo), (t!("Go back"), Botao::Leve)],
            ) {
                Some(1) => self.sair_ja(),
                Some(_) => {}
                None => {
                    // Terminou enquanto a pergunta estava na tela.
                    if self.trabalhos.is_empty() {
                        self.pode_fechar = true;
                        q.punho.fechar();
                    } else {
                        self.dialogo = Some(Dialogo::Fechar);
                    }
                }
            },
            Dialogo::Renomear { itens, campo, focou } => self.renomear_varios(q, itens, campo, focou),
        }
    }
    fn renomear_varios(&mut self, q: &mut Quadro, itens_: Vec<(Alvo, i64)>, mut campo: Campo, focou: bool) {
        let chave = id("renomear varios");
        let fora = q.modal(chave);
        let v = q.mola_de(id((chave, "v")), 0.0, 1.0, SALTO);
        q.d.ret(q.area, Cor::hex(0x000000).alfa(0.5 * v.min(1.0)));
        let n = itens_.len();
        let mostra = n.min(4);
        let l = 460.0f32.min(q.area.l - 32.0);
        let a = 24.0 + 28.0 + 14.0 + 40.0 + 14.0 + mostra as f32 * 28.0 + if n > mostra { 24.0 } else { 0.0 } + 20.0 + 38.0 + 20.0;
        let r = q.area.centro(l, a);
        q.tocar(id((chave, "caixa")), r, Papel::Area, t!("Rename several"));
        q.d.transformar(r.meio(), 0.9 + 0.1 * v, 0.0, (0.0, 0.0));
        q.d.caixa(r, q.t.raio(16.0), q.t.solido);
        q.d.contorno(r, q.t.raio(16.0), q.t.borda, 1.0);
        let mut d = r.recuar_xy(24.0, 0.0);
        d.topo(24.0);
        let t = d.topo(28.0);
        q.d.texto(t, &tf!("Rename {}"; itens(n as u64)), &Estilo::novo(20.0).negrito(), q.t.texto);
        d.topo(14.0);
        let campo_id = id((chave, "campo"));
        if !focou {
            q.focar(campo_id);
        }
        let c = d.topo(40.0);
        let s = q.campo(campo_id, c, &mut campo, &OpcoesCampo { dica: t!("Name shared by all of them"), ..Default::default() });
        d.topo(14.0);
        let base = campo.texto().trim().to_string();
        let erro = if base.is_empty() { Some(t!("Type a name")) } else { super::enderecos::nome_invalido(&base) };
        for (k, (i, _)) in itens_.iter().take(mostra).enumerate() {
            let mut m = d.topo(28.0);
            let ie = m.esq(18.0).centro(18.0, 18.0);
            let tipo = if i.pasta { Tipo::Pasta } else { Tipo::de_nome(&i.nome) };
            tipo.desenhar(q.d, ie, None, 0.0);
            m.esq(10.0);
            let novo = numerado(&base, k + 1, n, &i.nome, i.pasta);
            q.d.texto(m, &encurtar(q.d, &novo, &E14, m.l), &E14, if erro.is_some() { q.t.apagado } else { q.t.texto });
        }
        if n > mostra {
            let m = d.topo(24.0);
            q.d.texto(ret(m.x + 28.0, m.y, m.l - 28.0, m.a), &tf!("and {} more"; milhar((n - mostra) as u64)), &E13, q.t.fraco);
        }
        d.topo(20.0);
        let mut b = d.topo(38.0);
        let r1 = b.dir(104.0);
        b.dir(8.0);
        let r2 = b.dir(96.0);
        let (mut sim, mut nao) = (false, fora);
        if let Some(e) = erro {
            q.d.texto(b, e, &E13, q.t.erro);
            q.d.caixa(r1, q.t.raio(8.0), q.t.campo);
            q.d.texto(r1, t!("Rename"), &E14.forte().centro(), q.t.apagado);
        } else {
            sim = q.botao(id((chave, "sim")), r1, t!("Rename"), Botao::Principal) || s.enter;
        }
        nao |= q.botao(id((chave, "nao")), r2, t!("Cancel"), Botao::Comum) || s.esc || q.tecla_crua(Tecla::ESC, Mods::NADA);
        q.d.fim_transformar();
        if sim {
            let v = itens_.into_iter().enumerate().map(|(k, (i, _))| {
                let novo = numerado(&base, k + 1, n, &i.nome, i.pasta);
                (i, novo)
            });
            let v: Vec<_> = v.filter(|(i, n)| i.nome != *n).collect();
            if !v.is_empty() {
                self.dar_nomes(self.a().v().carga, v);
            }
        } else if !nao {
            self.dialogo = Some(Dialogo::Renomear { itens: itens_, campo, focou: true });
        }
    }
}
/// Como `Quadro::dialogo`, com a largura que os botões pedem: na base, o quarto botão espreme o primeiro.
/// Em janela estreita os botões vão um embaixo do outro. Enter vale o primeiro; Esc e o clique fora, o último.
fn dialogo_largo(q: &mut Quadro, chave: Id, titulo: &str, texto: &str, botoes: &[(&str, Botao)]) -> Option<usize> {
    let fora = q.modal(chave);
    let v = q.mola_de(id((chave, "abre")), 0.0, 1.0, SALTO);
    q.d.ret(q.area, Cor::hex(0x000000).alfa(0.5 * v.clamp(0.0, 1.0)));
    let larguras: Vec<f32> = botoes.iter().map(|b| (q.d.largura(b.0, &E14.forte()) + 32.0).max(84.0)).collect();
    let soma = larguras.iter().sum::<f32>() + 8.0 * (botoes.len() - 1) as f32;
    let l = (soma + 48.0).max(420.0).min(q.area.l - 32.0);
    let em_pe = soma > l - 48.0;
    let (et, e) = (Estilo::novo(20.0).negrito().linhas(), E14.linhas());
    let (at, ax) = (q.d.altura(titulo, &et, l - 48.0), q.d.altura(texto, &e, l - 48.0));
    let ab = if em_pe { 46.0 * botoes.len() as f32 - 8.0 } else { 38.0 };
    let r = q.area.centro(l, 24.0 + at + 8.0 + ax + 24.0 + ab + 20.0);
    q.tocar(id((chave, "caixa")), r, Papel::Area, titulo);
    q.d.transformar(r.meio(), 0.9 + 0.1 * v, 0.0, (0.0, 0.0));
    q.d.caixa(r, q.t.raio(16.0), q.t.solido);
    q.d.contorno(r, q.t.raio(16.0), q.t.borda, 1.0);
    let mut d = r.recuar_xy(24.0, 0.0);
    d.topo(24.0);
    let c = d.topo(at);
    q.d.texto(c, titulo, &et, q.t.texto);
    d.topo(8.0);
    let c = d.topo(ax);
    q.d.texto(c, texto, &e, q.t.fraco);
    d.topo(24.0);
    let mut escolha = None;
    let mut linha = d;
    linha.a = 38.0;
    linha.x = linha.direita() - soma;
    for (i, ((nome, tipo), lb)) in botoes.iter().zip(&larguras).enumerate() {
        let b = if em_pe {
            let b = d.topo(38.0);
            d.topo(8.0);
            b
        } else {
            let b = ret(linha.x, linha.y, *lb, 38.0);
            linha.x += lb + 8.0;
            b
        };
        if q.botao(id((chave, "botao", i)), b, nome, *tipo) {
            escolha = Some(i);
        }
    }
    q.d.fim_transformar();
    if q.tecla_crua(Tecla::ENTER, Mods::NADA) {
        escolha = Some(0);
    }
    if fora || q.tecla_crua(Tecla::ESC, Mods::NADA) {
        escolha = Some(botoes.len() - 1);
    }
    escolha
}
