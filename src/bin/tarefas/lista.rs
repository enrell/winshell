//! A lista: cada linha é também uma barra, do tamanho do que o programa usa.
use crate::{modelo::*, *};
use winshell::processos::servicos::*;

const ALTO: f32 = 38.0;
fn largura(c: Coluna) -> f32 {
    match c {
        Coluna::Nome => 0.0,
        Coluna::Pid => 70.0,
        Coluna::De(Recurso::Memoria | Recurso::Rede) => 96.0,
        Coluna::De(Recurso::Cpu) => 108.0,
        Coluna::De(Recurso::Gpu) => 74.0,
        Coluna::De(Recurso::Disco) => 92.0,
    }
}

impl Tarefas {
    pub fn lista(&mut self, q: &mut Quadro, r: Ret) {
        if self.vista == Vista::Servicos {
            return self.lista_servicos(q, r);
        }
        let mut r = r;
        let cab = r.topo(46.0);
        let colunas = self.cabecalho(q, cab);
        let Some(am) = self.am.clone() else {
            return vazio(q, r, t!("Reading the processes…"), "");
        };
        if self.linhas.is_empty() {
            let f = self.busca.texto().trim().to_string();
            return if am.processos.is_empty() {
                vazio(q, r, t!("Windows didn't allow reading the processes"), t!("Try closing and opening again."))
            } else {
                vazio(q, r, &tf!("Nothing with “{f}”", f), t!("Search looks at the name, the folder, the service and the process number."))
            };
        }
        let t = q.t;
        let rola = q.rolar(id("lista"), r, self.linhas.len() as f32 * ALTO + 10.0);
        // Ao mudar a ordem, cada linha anda até o lugar novo.
        let v = q.mola_de(id(("troca", self.troca)), 0.0, 1.0, FIRME).clamp(0.0, 1.0);
        q.recortar(r);
        let rec = self.recurso;
        let maior = self.linhas.iter().map(|l| l.valores[rec as usize]).fold(rec.piso(), f64::max);
        let linhas = std::mem::take(&mut self.linhas);
        let mut pedido = None;
        for (i, l) in linhas.iter().enumerate() {
            let de = if v < 1.0 { self.lugares.get(&l.chave).copied().unwrap_or(i as f32) } else { i as f32 };
            let y = r.y + (de + (i as f32 - de) * v) * ALTO - rola;
            if y + ALTO < r.y || y > r.base() {
                continue;
            }
            let li = ret(r.x, y, r.l, ALTO);
            let nome = if l.nota.is_empty() { l.nome.clone() } else { format!("{}, {}", l.nome, l.nota) };
            let s = q.tocar(id(("linha", &l.chave)), li, Papel::Item, &nome);
            let eu = self.marcada.as_deref() == Some(&l.chave);
            q.estado(s.id, Estado::Escolhido(eu));
            let g = q.liga(id((s.id, "g")), s.sobre && !eu, FIRME);
            let c = q.liga(id((s.id, "c")), eu, FIRME);
            q.d.ret(li, t.sobre.alfa(t.sobre.a * g).misturar(t.destaque, c));
            let parte = (l.valores[rec as usize] / maior).clamp(0.0, 1.0) as f32;
            if parte > 0.002 {
                let fundo = rec.cor().alfa(0.30 + 0.08 * g).misturar(t.destaque.misturar(TINTA, 0.17), c);
                q.d.ret(ret(li.x, li.y + 1.0, li.l * parte, ALTO - 2.0), fundo);
            }
            let tinta = t.texto.misturar(t.no_destaque, c);
            let fraco = t.fraco.misturar(t.no_destaque, c);
            let mut x = li.recuar_xy(16.0, 0.0);
            for col in colunas.iter().rev() {
                let c = x.dir(largura(*col));
                let (txt, atual, zero) = match col {
                    Coluna::Pid => (if l.abre.is_some() { String::new() } else { l.pid.to_string() }, false, false),
                    Coluna::De(r) => (r.texto(l.valores[*r as usize]), *r == rec, r.texto(l.valores[*r as usize]).starts_with("0 ") || matches!(r.texto(l.valores[*r as usize]).as_str(), "0" | "0%")),
                    Coluna::Nome => continue,
                };
                let e = Estilo::novo(14.0).direita();
                let e = if atual { e.forte() } else { e };
                q.d.texto(c, &txt, &e, if atual { tinta } else if zero && !eu { t.apagado } else { fraco });
            }
            x.dir(12.0);
            x.esq(l.nivel.min(8) as f32 * 20.0);
            let seta = x.esq(if self.vista == Vista::Programas { 22.0 } else { 0.0 });
            if let Some(aberto) = l.abre {
                let b = q.tocar(id(("abre", &l.chave)), seta.recuar_xy(-6.0, 0.0), Papel::Botao, if aberto { t!("Hide the processes") } else { t!("Show the processes") });
                let giro = q.liga(id((b.id, "giro")), aberto, SALTO);
                q.d.transformar(seta.meio(), if b.sobre { 1.2 } else { 1.0 }, 0.25 * giro, (0.0, 0.0));
                q.d.icone(ic::AVANCAR, seta, 14.0, tinta);
                q.d.fim_transformar();
                if b.clicou {
                    pedido = Some(Pedir::Abrir(l.chave.clone()));
                }
            }
            let ic = x.esq(24.0).centro(22.0, 22.0);
            if !self.figuras.icone(q, self.motor.as_ref(), &l.caminho, ic) {
                q.d.icone(if l.servicos.is_empty() { ic::JANELA } else { ic::AJUSTES }, ic, 18.0, fraco);
            }
            x.esq(12.0);
            let e = Estilo::novo(14.0).meio();
            let ln = q.d.largura(&l.nome, &e).min(x.l);
            q.d.texto(x.esq(ln), &l.nome, &e, tinta);
            x.esq(10.0);
            if x.l > 30.0 {
                let cor = if (l.travado || l.preso) && !eu { t.erro } else { fraco };
                q.d.texto(x, &l.nota, &Estilo::novo(13.0), cor);
            }
            q.marca_foco(&Resposta { ret: li.recuar(4.0), ..s }, 2.0);
            if s.duplo {
                pedido = Some(match (l.janelas.first(), l.abre) {
                    (Some(h), _) => Pedir::Fazer(Fazer::Trazer(*h)),
                    (None, Some(_)) => Pedir::Abrir(l.chave.clone()),
                    _ => Pedir::Marcar(l.chave.clone()),
                });
            } else if s.clicou {
                pedido = Some(Pedir::Marcar(l.chave.clone()));
            } else if s.direito {
                pedido = Some(Pedir::Menu(l.chave.clone()));
            }
        }
        q.soltar();
        q.barra_rolagem(id("lista"), r);
        self.linhas = linhas;
        // O mouse parado há tempo não segura mais a ordem.
        self.sobre_a_lista = q.rato().filter(|p| r.contem(*p) && !q.em_modal());
        match pedido {
            Some(Pedir::Abrir(c)) => {
                if !self.abertos.remove(&c) {
                    self.abertos.insert(c);
                }
                self.trocar_ordem();
                self.remontar(false);
            }
            Some(Pedir::Marcar(c)) => self.marcar(Some(c), q.agora),
            Some(Pedir::Fazer(f)) => self.pedidos.push(f),
            Some(Pedir::Menu(c)) => {
                self.marcar(Some(c), q.agora);
                if let (Some(l), Some(p)) = (self.linha().cloned(), q.rato()) {
                    self.menu = Some(Menu::em(self.itens(&l), p));
                }
            }
            None => {}
        }
        if v < 1.0 {
            q.animar();
        }
    }

    /// As colunas que cabem, com a do recurso escolhido sempre à mostra.
    fn cabecalho(&mut self, q: &mut Quadro, cab: Ret) -> Vec<Coluna> {
        let t = q.t;
        let mut livre = cab.l - 32.0 - 250.0;
        let com_pid = self.vista != Vista::Programas;
        let mut ficam = vec![Coluna::De(self.recurso)];
        livre -= largura(ficam[0]);
        for c in com_pid.then_some(Coluna::Pid).into_iter().chain(Recurso::TODOS.map(Coluna::De)) {
            if !ficam.contains(&c) && livre >= largura(c) {
                livre -= largura(c);
                ficam.push(c);
            }
        }
        let todas = [Coluna::Pid].into_iter().chain(Recurso::TODOS.map(Coluna::De));
        let colunas: Vec<Coluna> = todas.filter(|c| ficam.contains(c)).collect();
        let mut x = cab.recuar_xy(16.0, 0.0);
        let mut clicada = None;
        for c in colunas.iter().rev().chain([&Coluna::Nome]) {
            let r = if *c == Coluna::Nome {
                let l = q.d.largura(self.titulo_da_lista(), &Estilo::novo(17.0).negrito()) + 20.0;
                x.esq(l.min(x.l))
            } else {
                x.dir(largura(*c))
            };
            let (nome, dito) = match c {
                Coluna::Nome => (self.titulo_da_lista(), t!("Sort by name")),
                Coluna::Pid => (t!("Number"), t!("Sort by process number")),
                Coluna::De(r) => (r.coluna(), r.coluna()),
            };
            let s = q.tocar(id(("coluna", nome)), r, Papel::Botao, dito);
            let atual = self.ordem.por == *c;
            let e = if *c == Coluna::Nome { Estilo::novo(17.0).negrito() } else { Estilo::novo(13.0).forte().direita() };
            let cor = if atual || s.sobre || *c == Coluna::Nome { t.texto } else { t.fraco };
            let mut tx = r;
            if atual {
                let seta = if *c == Coluna::Nome { tx.dir(16.0) } else { ret(r.direita() - q.d.largura(nome, &e) - 17.0, r.y, 14.0, r.a) };
                q.d.icone(if self.ordem.desce { ic::ABAIXO } else { ic::ACIMA }, seta, 12.0, t.texto);
            }
            q.d.texto(tx, nome, &e, cor);
            q.marca_foco(&Resposta { ret: r.recuar_xy(0.0, 8.0), ..s }, 4.0);
            if s.clicou {
                clicada = Some(*c);
            }
        }
        if self.parada {
            let e = Estilo::novo(13.0);
            let frase = t!("order holds still while the mouse moves here");
            if q.d.largura(frase, &e) + 30.0 < x.l {
                q.d.icone(ic::PAUSAR, x.esq(20.0), 13.0, t.fraco);
                q.d.texto(x.recuar_xy(4.0, 0.0), frase, &e, t.fraco);
            }
        }
        if let Some(c) = clicada {
            if let Coluna::De(r) = c {
                self.recurso = r;
            }
            self.ordem = self.ordem.clicar(c);
            self.trocar_ordem();
            self.remontar(false);
            q.por_rolagem(id("lista"), 0.0);
        }
        q.d.ret(ret(cab.x, cab.base() - 1.0, cab.l, 1.0), t.divisa);
        colunas
    }
    fn titulo_da_lista(&self) -> &'static str {
        match self.vista {
            Vista::Arvore => t!("Who opened what"),
            _ => self.recurso.pergunta(),
        }
    }

    // Serviços -------------------------------------------------------------------------------------------------------
    fn lista_servicos(&mut self, q: &mut Quadro, r: Ret) {
        let mut r = r;
        let cab = r.topo(46.0);
        let t = q.t;
        let servicos = self.servicos.clone();
        let f = simples(self.busca.texto().trim());
        let v = servicos_a_mostrar(&servicos, &f);
        let quantos = |x| v.iter().filter(|s| s.situacao == x).count();
        let rodando = quantos(Situacao::Rodando);
        let mut c = cab.recuar_xy(16.0, 0.0);
        let com_pid = r.l > 620.0;
        let so = Estilo::novo(13.0).forte();
        if com_pid {
            q.d.texto(c.dir(70.0), t!("Number"), &so.direita(), t.fraco);
        }
        let (li, ls) = (130.0, 110.0);
        q.d.texto(c.dir(li), t!("Starts"), &so, t.fraco);
        q.d.texto(c.dir(ls), t!("Status"), &so, t.fraco);
        q.d.texto(c, &tf!("{rodando} running, {} stopped", rodando; quantos(Situacao::Parado)), &Estilo::novo(17.0).negrito(), t.texto);
        q.d.ret(ret(cab.x, cab.base() - 1.0, cab.l, 1.0), t.divisa);
        if servicos.is_empty() {
            return vazio(q, r, t!("Reading the services…"), "");
        }
        if v.is_empty() {
            return vazio(q, r, &tf!("Nothing with “{}”"; self.busca.texto().trim()), t!("Search looks at the service name and the process number."));
        }
        let rola = q.rolar(id("lista servicos"), r, v.len() as f32 * ALTO + 10.0);
        q.recortar(r);
        let de = (rola / ALTO) as usize;
        let mut pedido = None;
        for (i, s) in v.iter().enumerate().skip(de).take((r.a / ALTO) as usize + 2) {
            let l = ret(r.x, r.y + i as f32 * ALTO - rola, r.l, ALTO);
            let chave = format!("s:{}", s.nome);
            let z = q.tocar(id(("servico", &s.nome)), l, Papel::Item, &s.titulo);
            let eu = self.marcada.as_deref() == Some(&chave);
            q.estado(z.id, Estado::Escolhido(eu));
            let g = q.liga(id((z.id, "g")), z.sobre && !eu, FIRME);
            let k = q.liga(id((z.id, "c")), eu, FIRME);
            q.d.ret(l, t.sobre.alfa(t.sobre.a * g).misturar(t.destaque, k));
            let (tinta, fraco) = (t.texto.misturar(t.no_destaque, k), t.fraco.misturar(t.no_destaque, k));
            let parado = s.situacao == Situacao::Parado;
            let mut x = l.recuar_xy(16.0, 0.0);
            let e = Estilo::novo(14.0);
            if com_pid {
                q.d.texto(x.dir(70.0), &if s.pid == 0 { String::new() } else { s.pid.to_string() }, &e.direita(), fraco);
            }
            q.d.texto(x.dir(li), s.inicio.nome(), &e, fraco);
            let mut st = x.dir(ls);
            // Rodando é um círculo cheio; parado, um quadrado vazio.
            let ponto = st.esq(18.0).centro(9.0, 9.0);
            let cor = if eu { t.no_destaque } else if s.situacao == Situacao::Rodando { VERDE } else { AMARELO };
            if parado {
                q.d.contorno(ponto, 1.0, fraco, 1.5);
            } else {
                q.d.circulo(ponto.meio(), 4.5, cor);
            }
            q.d.texto(st, nome_da_situacao(s.situacao), &e, if parado { fraco } else { tinta });
            x.dir(12.0);
            let en = Estilo::novo(14.0).meio();
            let ln = q.d.largura(&s.titulo, &en).min(x.l);
            q.d.texto(x.esq(ln), &s.titulo, &en, if parado && !eu { t.fraco } else { tinta });
            x.esq(10.0);
            if x.l > 40.0 {
                q.d.texto(x, &s.nome, &Estilo::novo(13.0), if eu { fraco } else { t.apagado });
            }
            q.marca_foco(&Resposta { ret: l.recuar(4.0), ..z }, 2.0);
            if z.clicou || z.direito {
                pedido = Some((chave, z.direito));
            }
        }
        q.soltar();
        q.barra_rolagem(id("lista servicos"), r);
        if let Some((c, menu)) = pedido {
            self.marcar(Some(c), q.agora);
            if let (true, Some(s), Some(p)) = (menu, self.servico(), q.rato()) {
                let i = self.itens_servico(&s);
                self.menu = Some(Menu::em(i, p));
            }
        }
    }
    /// Setas: anda uma linha e traz para a vista.
    pub fn andar(&mut self, q: &mut Quadro, passo: i32) {
        let chaves: Vec<String> = if self.vista == Vista::Servicos {
            servicos_a_mostrar(&self.servicos, &simples(self.busca.texto().trim())).iter().map(|s| format!("s:{}", s.nome)).collect()
        } else {
            self.linhas.iter().map(|l| l.chave.clone()).collect()
        };
        if chaves.is_empty() {
            return;
        }
        let atual = self.marcada.as_ref().and_then(|m| chaves.iter().position(|c| c == m));
        let i = atual.map_or(0, |i| (i as i32).saturating_add(passo).clamp(0, chaves.len() as i32 - 1) as usize);
        self.marcar(Some(chaves[i].clone()), q.agora);
        let qual = if self.vista == Vista::Servicos { "lista servicos" } else { "lista" };
        q.mostrar_na_rolagem(id(qual), i as f32 * ALTO, ALTO);
    }
}
pub fn nome_da_situacao(s: Situacao) -> &'static str {
    match s {
        Situacao::Parado => t!("Stopped"),
        Situacao::Rodando => t!("Running"),
        Situacao::Mudando => t!("Changing…"),
        Situacao::Pausado => t!("Paused"),
    }
}
enum Pedir {
    Abrir(String),
    Marcar(String),
    Menu(String),
    Fazer(Fazer),
}
fn vazio(q: &mut Quadro, r: Ret, titulo: &str, texto: &str) {
    let t = q.t;
    let m = r.meio().1 - 30.0;
    q.d.texto(ret(r.x + 24.0, m, r.l - 48.0, 28.0), titulo, &Estilo::novo(18.0).forte().centro(), t.texto);
    q.d.texto(ret(r.x + 24.0, m + 32.0, r.l - 48.0, 22.0), texto, &Estilo::novo(14.0).centro(), t.fraco);
}
