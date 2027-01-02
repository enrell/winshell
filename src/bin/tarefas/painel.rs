//! O painel da direita: tudo sobre o programa ou serviço escolhido, e o que dá para fazer com ele.
use crate::{lista::nome_da_situacao, modelo::*, *};
use winshell::processos::Id;
use winshell::{arquivo::Assinatura, processos::servicos::*};

impl Tarefas {
    pub fn painel(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        // Entre o fundo e os botões, para os dois aparecerem.
        let fundo = if t.vidro { t.campo.alfa(t.campo.a * 0.5) } else { t.fundo.misturar(t.campo, 0.45) };
        q.d.ret(r, fundo);
        let fora = ret(r.x, r.y, r.l, r.a);
        q.tocar(id("painel fundo"), fora, Papel::Area, "");
        let total = self.alto_painel;
        let rola = q.rolar(id("painel"), r, total);
        q.recortar(r);
        let mut d = ret(r.x + 20.0, r.y + 18.0 - rola, r.l - 40.0, 1e5);
        let inicio = d.y;
        if let Some(s) = self.servico_do_painel() {
            self.painel_servico(q, &mut d, &s);
        } else if let Some(l) = self.no_painel.clone() {
            self.painel_linha(q, &mut d, &l);
        }
        let alto = d.y - inicio + 34.0;
        if (alto - self.alto_painel).abs() > 0.5 {
            self.alto_painel = alto;
            q.animar();
        }
        q.soltar();
        q.barra_rolagem(id("painel"), r);
        // Por cima do conteúdo, para nunca rolar para fora.
        let x = ret(r.direita() - 46.0, r.y + 12.0, 34.0, 34.0);
        q.d.caixa(x, t.raio(8.0), if t.vidro { fundo.alfa(0.0) } else { fundo });
        if q.botao_icone(id("fechar painel"), x, ic::FECHAR, t!("Close details"), false).clicou {
            self.marcar(None, q.agora);
        }
    }

    fn painel_linha(&mut self, q: &mut Quadro, d: &mut Ret, l: &Linha) {
        let t = q.t;
        let topo = d.topo(48.0);
        let i = ret(topo.x, topo.y, 44.0, 44.0);
        if !self.figuras.icone(q, self.motor.as_ref(), &l.caminho, i) {
            q.d.icone(if l.servicos.is_empty() { ic::JANELA } else { ic::AJUSTES }, i, 32.0, t.fraco);
        }
        let nome = ret(topo.x + 58.0, topo.y - 2.0, topo.l - 58.0 - 34.0, 28.0);
        q.d.texto(nome, &l.nome, &Estilo::novo(20.0).negrito(), t.texto);
        let sub = match self.fichas.get(&l.caminho) {
            Some(Some(f)) if !f.empresa.is_empty() => f.empresa.clone(),
            _ => l.arquivo.clone(),
        };
        q.d.texto(ret(nome.x, topo.y + 25.0, nome.l, 20.0), &sub, &Estilo::novo(13.0), t.fraco);
        d.topo(14.0);
        // Estado que pede atenção, com a saída ao lado.
        if l.travado || l.pausado || l.preso {
            let frase = if l.preso {
                self.frase_do_preso(l)
            } else if l.pausado {
                t!("Paused: it uses no processor, but stays in memory.")
            } else {
                t!("Not responding. Wait a little or force it to close.")
            };
            let e = Estilo::novo(14.0).linhas();
            let a = q.d.altura(frase, &e, d.l - 28.0) + 20.0;
            let b = d.topo(a);
            let cor = if l.travado || l.preso { CORAL } else { AMARELO };
            q.d.caixa(b, t.raio(8.0), cor);
            q.d.texto(b.recuar_xy(14.0, 10.0), frase, &e, cor.tinta());
            d.topo(12.0);
        }
        // Ações.
        let mut b = d.topo(38.0);
        let menu = b.dir(38.0);
        b.dir(8.0);
        let (sozinho, vao) = (l.janelas.is_empty(), 8.0);
        let metade = if sozinho { b.l } else { (b.l - vao) / 2.0 };
        // Em um programa travado, o botão já é o mais forte.
        let forcar = l.travado || l.preso;
        if q.botao(id("encerrar"), b.esq(metade), if forcar { t!("Force close") } else { t!("End") }, Botao::Perigo) {
            self.pedidos.push(if forcar { Fazer::Forcar } else { Fazer::Encerrar(false) });
        }
        b.esq(vao);
        if !sozinho && q.botao(id("ir"), b, t!("See the window"), Botao::Comum) {
            self.pedidos.push(Fazer::Trazer(l.janelas[0]));
        }
        if q.botao_icone(id("mais acoes"), menu, ic::TRES_PONTOS, t!("More actions"), false).clicou {
            self.menu = Some(Menu::de_botao(self.itens(l), menu));
        }
        d.topo(18.0);
        // Último minuto.
        for r in [Recurso::Cpu, Recurso::Memoria, Recurso::Gpu, Recurso::Disco] {
            let h = self.historia.linha(&l.chave, r);
            let maior = h.iter().copied().fold(0.0, f32::max);
            // O que ficou em zero o tempo todo não ocupa espaço.
            if r != Recurso::Cpu && r != Recurso::Memoria && maior <= 0.05 {
                continue;
            }
            let c = d.topo(66.0);
            let teto = (maior * 1.15).max(r.piso() as f32 * if r == Recurso::Memoria { 0.05 } else { 1.0 });
            let g = ret(c.x, c.y, c.l, 58.0);
            q.d.ret(g, Cor::hex(0x131318).misturar(r.cor(), 0.14));
            let v: Vec<f32> = h.iter().map(|x| x / teto).collect();
            q.recortar(g);
            q.d.grafico(ret(g.x, g.y + 24.0, g.l, g.a - 24.0), &v, GUARDA_LINHA, r.cor().misturar(TINTA, 0.45), r.cor());
            q.soltar();
            q.d.texto(ret(g.x + 10.0, g.y + 5.0, g.l, 18.0), r.nome(), &Estilo::novo(13.0).forte(), BRANCO);
            q.d.texto(ret(g.x, g.y + 5.0, g.l - 10.0, 18.0), &r.texto(l.valores[r as usize]), &Estilo::novo(14.0).negrito().direita(), BRANCO);
        }
        d.topo(8.0);
        self.fatos_da_linha(q, d, l);
    }

    fn fatos_da_linha(&mut self, q: &mut Quadro, d: &mut Ret, l: &Linha) {
        let t = q.t;
        if let Some(h) = l.janelas.first() {
            let n = motor::titulo_da_janela(*h);
            let mais = if l.janelas.len() > 1 { tf!(" and {} more"; l.janelas.len() - 1) } else { String::new() };
            if !n.is_empty() {
                fato(q, d, t!("Window"), &format!("{n}{mais}"));
            }
        }
        if !l.servicos.is_empty() {
            fato(q, d, if l.servicos.len() == 1 { t!("Service") } else { t!("Services") }, &l.servicos.join("\n"));
        }
        let segundos = |i: &Id| (agora_do_windows() - i.criacao).max(0) as u64 / 10_000_000;
        if let Some(i) = l.ids.first().filter(|i| i.criacao > 0) {
            fato(q, d, t!("Open for"), &duracao(segundos(i)));
        }
        if let Some(p) = self.am.as_ref().and_then(|a| {
            let eu = a.processos.iter().find(|p| Some(&p.id) == l.ids.first())?;
            pai(&a.processos, eu).map(|p| format!("{} ({})", p.titulo(), p.id.pid))
        }) {
            fato(q, d, t!("Opened by"), &p);
        }
        let quantos = if l.ids.len() > 1 { tf!("{} (main: {})"; l.ids.len(), l.pid) } else { l.pid.to_string() };
        fato(q, d, if l.ids.len() > 1 { t!("Processes") } else { t!("Number") }, &quantos);
        let det = self.detalhe.as_ref().filter(|x| x.0 == l.chave).map(|x| x.1.clone());
        if let Some(x) = &det {
            if !x.conta.is_empty() {
                fato(q, d, t!("Account"), &if x.administrador == Some(true) { tf!("{}, as administrator"; x.conta) } else { x.conta.clone() });
            }
            if let Some(p) = x.prioridade {
                fato(q, d, t!("Priority"), &if x.economizando { t!("Efficiency mode").to_string() } else { p.nome().to_string() });
            }
        }
        fato(q, d, t!("Inside"), &tf!("{} threads, {} open handles"; l.threads, l.identificadores));
        if let Some(Some(f)) = self.fichas.get(&l.caminho) {
            let (texto, cor) = match &f.assinatura {
                Assinatura::Valida { nome, .. } => (nome.clone(), t.texto),
                Assinatura::Ausente => (t!("Nobody signed this file").into(), AMARELO),
                Assinatura::Invalida(_) => (t!("The signature doesn't match: the file may have been changed").into(), t.erro),
                Assinatura::SemAcesso => (t!("Couldn't check").into(), t.texto),
            };
            fato_cor(q, d, t!("Signed by"), &texto, cor);
            if !f.versao.is_empty() {
                fato(q, d, t!("Version"), &f.versao.clone());
            }
        }
        if !l.caminho.is_empty() && fato_que_copia(q, d, t!("File"), &l.caminho) {
            self.pedidos.push(Fazer::Copiar(l.caminho.clone(), t!("Path copied")));
        }
        let Some(x) = det else { return };
        if !x.comando.is_empty() && fato_que_copia(q, d, t!("Command"), &x.comando) {
            self.pedidos.push(Fazer::Copiar(x.comando.clone(), t!("Command copied")));
        }
        let fora: Vec<&Conexao> = x.conexoes.iter().filter(|c| c.aberta() && !c.interna()).collect();
        if !fora.is_empty() {
            let mut v: Vec<String> = vec![];
            for c in &fora {
                let e = c.remoto.to_string();
                if !v.contains(&e) {
                    v.push(e);
                }
            }
            let mais = v.len().saturating_sub(8);
            v.truncate(8);
            if mais > 0 {
                v.push(tf!("and {mais} more", mais));
            }
            if fato_que_copia(q, d, t!("Connected to"), &v.join("\n")) {
                self.pedidos.push(Fazer::Copiar(fora.iter().map(|c| c.remoto.to_string()).collect::<Vec<_>>().join("\r\n"), t!("Addresses copied")));
            }
        }
    }

    fn painel_servico(&mut self, q: &mut Quadro, d: &mut Ret, s: &Servico) {
        let t = q.t;
        let e = Estilo::novo(20.0).negrito().linhas();
        let a = q.d.altura(&s.titulo, &e, d.l - 40.0);
        let c = d.topo(a);
        q.d.texto(ret(c.x, c.y, c.l - 40.0, c.a), &s.titulo, &e, t.texto);
        d.topo(16.0);
        let mut b = d.topo(38.0);
        let l = (b.l - 8.0) / 2.0;
        match s.situacao {
            Situacao::Mudando => q.d.texto(b, t!("The service is changing…"), &Estilo::novo(14.0), t.fraco),
            Situacao::Rodando | Situacao::Pausado => {
                if q.botao(id("parar servico"), b.esq(l), t!("Stop"), Botao::Perigo) {
                    self.pedidos.push(Fazer::Servico(servicos::Pedido::Parar));
                }
                b.esq(8.0);
                let (nome, p) = if s.situacao == Situacao::Pausado { (t!("Continue"), servicos::Pedido::Continuar) } else { (t!("Restart"), servicos::Pedido::Reiniciar) };
                if q.botao(id("reiniciar servico"), b, nome, Botao::Comum) {
                    self.pedidos.push(Fazer::Servico(p));
                }
            }
            Situacao::Parado if s.inicio == Inicio::Desativado => q.d.texto(b, t!("Disabled: it can't be started"), &Estilo::novo(14.0), t.fraco),
            Situacao::Parado => {
                if q.botao(id("iniciar servico"), b, t!("Start"), Botao::Principal) {
                    self.pedidos.push(Fazer::Servico(servicos::Pedido::Iniciar));
                }
            }
        }
        d.topo(18.0);
        if let Some(x) = self.descricoes.get(&s.nome).filter(|x| !x.is_empty()) {
            let e = Estilo::novo(14.0).linhas();
            let a = q.d.altura(x, &e, d.l);
            let c = d.topo(a);
            q.d.texto(c, x, &e, t.fraco);
            d.topo(16.0);
        }
        fato(q, d, t!("Status"), nome_da_situacao(s.situacao));
        if s.inicio != Inicio::Desconhecido {
            fato(q, d, t!("Starts"), s.inicio.nome());
        }
        if fato_que_copia(q, d, t!("Short name"), &s.nome) {
            self.pedidos.push(Fazer::Copiar(s.nome.clone(), t!("Name copied")));
        }
        if s.pid != 0 {
            let p = self.am.as_ref().and_then(|a| a.processos.iter().find(|p| p.id.pid == s.pid));
            fato(q, d, t!("Process"), &format!("{} ({})", p.map_or("", |p| &p.nome), s.pid));
            d.topo(8.0);
            let b = d.topo(38.0);
            if q.botao(id("ver processo"), b, t!("See the process"), Botao::Comum) {
                self.pedidos.push(Fazer::VerProcesso(s.pid));
            }
        }
    }
}

fn fato(q: &mut Quadro, d: &mut Ret, nome: &str, valor: &str) {
    let c = q.t.texto;
    fato_cor(q, d, nome, valor, c);
}
const ROTULO: f32 = 104.0;
fn fato_cor(q: &mut Quadro, d: &mut Ret, nome: &str, valor: &str, cor: Cor) -> Ret {
    let e = Estilo::novo(14.0).linhas();
    let a = q.d.altura(valor, &e, d.l - ROTULO).min(220.0);
    let l = d.topo(a + 14.0);
    q.d.ret(ret(l.x, l.y, l.l, 1.0), q.t.divisa);
    q.d.texto(ret(l.x, l.y + 7.0, ROTULO - 10.0, 20.0), nome, &Estilo::novo(14.0), q.t.fraco);
    let v = ret(l.x + ROTULO, l.y + 7.0, l.l - ROTULO, a);
    q.recortar(v);
    q.d.texto(v, valor, &e, cor);
    q.soltar();
    l
}
/// Clicar copia. O ícone aparece com o mouse em cima.
fn fato_que_copia(q: &mut Quadro, d: &mut Ret, nome: &str, valor: &str) -> bool {
    let antes = *d;
    let l = fato_cor(q, d, nome, valor, q.t.texto);
    let s = q.tocar(id(("copiar", nome)), l, Papel::Botao, &tf!("Copy {}"; nome.to_lowercase()));
    let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
    if g > 0.01 {
        let b = ret(antes.x + ROTULO - 34.0, l.y + 5.0, 24.0, 24.0);
        q.d.icone(ic::COPIAR, b, 15.0, q.t.texto.alfa(g));
    }
    if s.sobre {
        q.cursor(Cursor::Mao);
    }
    q.marca_foco(&Resposta { ret: l.recuar(2.0), ..s }, 4.0);
    s.clicou
}
/// Na mesma conta de `Id::criacao`: décimos de microssegundo desde 1601.
fn agora_do_windows() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (s.as_secs() as i64 + 11_644_473_600) * 10_000_000
}
