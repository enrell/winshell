//! O que flutua no pé da janela: ações com vários itens, progresso das operações, avisos com Desfazer; e a etiqueta do arraste.
use super::{
    acoes::*,
    app::*,
    arraste::*,
    enderecos::*,
    itens::{Tipo, *},
    menus::*,
    pecas::*,
};
use std::sync::atomic::Ordering::Relaxed;
use winshell::ui::*;

const CINZA: Cor = Cor::hex(0xe4e4ea);

impl Arquivos {
    /// `r` é a área dos arquivos: a barra fica no meio dela, não da janela.
    pub fn rodape(&mut self, q: &mut Quadro, r: Ret) {
        let cobertos = self.progresso(q, r);
        let aberto = self.dialogo.is_some() || self.rapida;
        // Avisos têm prioridade sobre a barra de seleção, por alguns segundos.
        if let Some(a) = &mut self.aviso {
            if a.ate < 0.0 {
                a.ate = q.agora + if a.oferta == Oferta::Nada { 3.0 } else { 7.0 };
            }
            if q.agora >= a.ate {
                self.aviso = None;
            } else {
                q.acordar_em(a.ate - q.agora);
            }
        }
        let aviso = self.aviso.as_ref().map(|a| (a.texto.clone(), a.oferta));
        let (n, bytes) = self.a().v().lista.resumo();
        let sobe = 18.0 + cobertos;
        let v = q.liga(id("aviso"), aviso.is_some(), SALTO);
        if let Some((t, o)) = aviso {
            return self.barra_de_aviso(q, r, sobe, v, &t, o);
        }
        let mostra = n > 1 && !aberto && self.arrastando.is_none();
        let v = q.mola_de(id("selecao"), 0.0, mostra as u8 as f32, SALTO);
        if mostra {
            self.barra_de_selecao(q, r, sobe, v, n, bytes);
        } else if n == 1 && !self.painel_a_vista && !aberto {
            // Sem o painel, o tamanho do escolhido aparece aqui, discreto.
            let l = &self.a().v().lista;
            let Some(i) = l.atual().and_then(|p| l.em(p)).filter(|i| !i.pasta && i.tam > 0) else { return };
            let t = format!("{} · {}", i.descricao(), tamanho(i.tam));
            let l = q.d.largura(&t, &E13) + 24.0;
            let b = ret(r.direita() - l - 20.0, r.base() - 12.0 - 30.0, l, 30.0);
            q.vidro(b, q.t.raio(8.0));
            q.d.caixa(b, q.t.raio(8.0), if q.t.vidro { q.t.solido.alfa(0.85) } else { q.t.solido });
            q.d.contorno(b, q.t.raio(8.0), q.t.borda, 1.0);
            q.d.texto(b, &t, &E13.centro(), q.t.fraco.misturar(q.t.texto, 0.4));
        }
    }
    fn barra_de_aviso(&mut self, q: &mut Quadro, r: Ret, sobe: f32, v: f32, t: &str, o: Oferta) {
        let acao = match o {
            Oferta::Desfazer => t!("Undo"),
            Oferta::Erros => t!("See which"),
            Oferta::Nada => "",
        };
        let la = if acao.is_empty() { 0.0 } else { q.d.largura(acao, &E14.forte()) + 28.0 };
        let max = (r.l - 24.0).min(620.0);
        let l = (q.d.largura(t, &E14.meio()) + 38.0 + if la > 0.0 { la + 10.0 } else { 0.0 }).min(max);
        let b = ret(r.meio().0 - l / 2.0, r.base() - sobe - 48.0 + 70.0 * (1.0 - v), l, 48.0);
        q.tocar(id("aviso fundo"), b, Papel::Area, "");
        q.d.caixa(b, q.t.raio(12.0), BRANCO);
        let mut d = b.recuar_xy(6.0, 6.0);
        if la > 0.0 && botao_escuro(q, "aviso acao", d.dir(la), acao, None) {
            self.aviso = None;
            match o {
                Oferta::Desfazer => self.desfazer(),
                _ => self.dialogo = Some(Dialogo::Erros(std::mem::take(&mut self.erros))),
            }
        }
        d.esq(12.0);
        d.dir(if la > 0.0 { 10.0 } else { 12.0 });
        q.d.texto(d, &encurtar(q.d, t, &E14.meio(), d.l + 1.0), &E14.meio(), TINTA);
    }
    fn barra_de_selecao(&mut self, q: &mut Quadro, r: Ret, sobe: f32, v: f32, n: usize, bytes: u64) {
        let lixo = self.a().local == Local::Lixeira && !self.a().buscando();
        let t = tf!("{} selected"; milhar(n as u64));
        let sub = if bytes > 0 { tamanho(bytes) } else { String::new() };
        let acoes: Vec<(&str, &'static str, u8)> = if lixo {
            vec![(t!("Restore"), ic::DESFAZER, 5), (t!("Delete for good"), ic::LIXEIRA, 6)]
        } else {
            vec![(t!("Copy"), ic::COPIAR, 0), (t!("Move"), ic::PASTA, 1), (t!("Rename"), ic::EDITAR, 2), (t!("Compress"), ic::ZIP, 3), (t!("Delete"), ic::LIXEIRA, 4)]
        };
        let (lt, ls) = (q.d.largura(&t, &E14.forte()) + 1.0, if sub.is_empty() { 0.0 } else { q.d.largura(&sub, &E13) + 11.0 });
        let larguras: Vec<f32> = acoes.iter().map(|a| q.d.largura(a.0, &E14.meio()) + 22.0).collect();
        // Sem espaço, os botões viram ícones; o nome continua na dica.
        let com_nome = 18.0 + lt + ls + 14.0 + larguras.iter().sum::<f32>() + 6.0 <= r.l - 16.0;
        let lb: f32 = if com_nome { larguras.iter().sum() } else { 40.0 * acoes.len() as f32 };
        let cabe_sub = 18.0 + lt + ls + 14.0 + lb + 6.0 <= r.l - 16.0;
        let ls = if cabe_sub { ls } else { 0.0 };
        let l = 18.0 + lt + ls + 14.0 + lb + 6.0;
        let b = ret(r.meio().0 - l / 2.0, r.base() - sobe - 48.0 + 70.0 * (1.0 - v), l, 48.0);
        q.tocar(id("selecao fundo"), b, Papel::Area, "");
        q.d.caixa(b, q.t.raio(12.0), BRANCO);
        let mut d = b.recuar_xy(6.0, 6.0);
        d.esq(12.0);
        let a = d.esq(lt);
        q.d.texto(a, &t, &E14.forte(), TINTA);
        if ls > 0.0 {
            let a = d.esq(ls);
            q.d.texto(ret(a.x + 10.0, a.y, a.l, a.a), &sub, &E13, TINTA.alfa(0.62));
        }
        d.esq(14.0);
        let mut fez = None;
        for ((nome, ico, k), l) in acoes.into_iter().zip(larguras) {
            let r = d.esq(if com_nome { l } else { 40.0 });
            let s = q.tocar(id(("selecao", nome)), r, Papel::Botao, nome);
            let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
            let v = r.escalar(q.mola(id((s.id, "e")), if s.segura { 0.94 } else { 1.0 }, SALTO));
            q.d.caixa(v, q.t.raio(8.0), CINZA.alfa(g));
            let cor = if k == 4 || k == 6 { Cor::hex(0xb3161c) } else { TINTA };
            if com_nome {
                q.d.texto(v, nome, &E14.meio().centro(), cor);
            } else {
                q.d.icone(ico, v, 18.0, cor);
                q.dica(&s, nome);
            }
            if s.foco {
                q.d.contorno(r.recuar(1.0), q.t.raio(8.0), TINTA, 2.0);
            }
            if s.clicou {
                fez = Some((k, r));
            }
        }
        match fez {
            Some((0, _)) => {
                if self.copiar(false) {
                    self.avisar(tf!("{} copied"; itens(n as u64)));
                }
            }
            Some((1, r)) => self.menu_de_botao(Qual::Mover, r),
            Some((2, _)) => self.fazer(q, Acao::Renomear),
            Some((3, _)) => self.fazer(q, Acao::Compactar),
            Some((4, _)) => self.fazer(q, Acao::Excluir),
            Some((5, _)) => self.fazer(q, Acao::Restaurar),
            Some((_, _)) => self.fazer(q, Acao::ExcluirDeVez),
            None => {}
        }
    }
    /// Cartões das operações em andamento. Só surgem quando demoram; devolve a altura que ocupam.
    fn progresso(&mut self, q: &mut Quadro, r: Ret) -> f32 {
        let mut alt = 0.0;
        for t in &mut self.trabalhos {
            if t.desde < 0.0 {
                t.desde = q.agora;
            }
            let falta = t.desde + 0.4 - q.agora;
            if falta > 0.0 {
                q.acordar_em(falta);
                continue;
            }
            let l = (r.l - 24.0).min(440.0);
            let v = q.mola_de(id(("obra", t.id)), 0.0, 1.0, SALTO);
            let b = ret(r.meio().0 - l / 2.0, r.base() - 12.0 - alt - 70.0 + 60.0 * (1.0 - v), l, 70.0);
            alt += 78.0;
            q.tocar(id(("obra fundo", t.id)), b, Papel::Area, &t.titulo);
            let raio = q.t.raio(12.0);
            q.vidro(b, raio);
            q.d.caixa(b, raio, if q.t.vidro { q.t.solido.alfa(0.9) } else { q.t.solido });
            q.d.contorno(b, raio, q.t.borda, 1.0);
            let mut d = b.recuar_xy(16.0, 10.0);
            let mut linha = d.topo(28.0);
            let c = linha.dir(84.0);
            let parando = t.a.parar.parou();
            if parando {
                q.d.texto(c, t!("Stopping…"), &E13.direita(), q.t.fraco);
            } else if q.botao(id(("parar", t.id)), c, t!("Cancel"), Botao::Comum) {
                t.a.parar.parar();
            }
            let f = t.a.valor();
            let sabe = t.a.total.load(Relaxed) > 0 && f <= 1.0;
            linha.dir(10.0);
            let lt = q.d.largura(&t.titulo, &E14.forte()) + 1.0;
            let a = linha.esq(lt.min(linha.l));
            q.d.texto(a, &t.titulo, &E14.forte(), q.t.texto);
            linha.esq(10.0);
            let nome = t.a.nome.lock().map(|n| n.clone()).unwrap_or_default();
            let resto = if sabe { format!("{}%", (f * 100.0) as u32) } else { String::new() };
            let lr = q.d.largura(&resto, &E13);
            let a = linha.dir(lr);
            q.d.texto(a, &resto, &E13.direita(), q.t.fraco);
            linha.dir(8.0);
            q.d.texto(linha, &encurtar(q.d, &nome, &E13, linha.l), &E13, q.t.fraco);
            d.topo(8.0);
            q.progresso(d.topo(8.0), if sabe { f } else { -1.0 });
            // Os números mudam sem aviso: olha de novo algumas vezes por segundo.
            q.acordar_em(0.1);
        }
        alt
    }
    /// Quem você está levando, e o que vai acontecer se soltar.
    pub fn etiqueta(&mut self, q: &mut Quadro) {
        let (p, n, um, e, lugar) = {
            let m = mesa(&self.mesa);
            match (&self.arrastando, &m.fora) {
                (Some(a), _) => {
                    let Some(p) = q.rato() else { return };
                    let z = m.em(p);
                    let e = z.map_or(Efeito::Nada, |z| match &z.lugar {
                        Lugar::Fixar(_) if a.itens.iter().any(|i| i.pasta) => Efeito::Copiar,
                        Lugar::Fixar(_) => Efeito::Nada,
                        l => efeito(&a.caminhos, l, q.mods()),
                    });
                    let um = a.itens.first().map(|i| (i.nome.clone(), if i.pasta { Tipo::Pasta } else { Tipo::de_nome(&i.nome) }));
                    (p, a.itens.len(), um, e, z.map(|z| z.lugar.clone()))
                }
                // De fora, o próprio Windows desenha o que vem; aqui só o destino.
                (None, Some(f)) => (f.em, f.itens.len(), None, f.efeito, m.em(f.em).map(|z| z.lugar.clone())),
                _ => return,
            }
        };
        let destino = match (&lugar, e) {
            (_, Efeito::Nada) | (None, _) => String::new(),
            (Some(Lugar::Lixeira), _) => t!("Delete").into(),
            (Some(Lugar::Fixar(_)), _) => t!("Pin here").into(),
            (Some(Lugar::Pasta(d)), e) => format!("{} {}", nome_do_efeito(e), Local::Pasta(d.clone()).nome()),
            (Some(Lugar::Aba(_)), _) => String::new(),
        };
        if um.is_none() && destino.is_empty() {
            return;
        }
        let nome = match &um {
            Some(u) if n == 1 => encurtar(q.d, &u.0, &E13, 180.0),
            Some(_) => itens(n as u64),
            None => String::new(),
        };
        let (ln, ld) =
            (if nome.is_empty() { 0.0 } else { q.d.largura(&nome, &E13) + 27.0 }, if destino.is_empty() { 0.0 } else { q.d.largura(&destino, &E13.forte()) });
        let l = 12.0 + ln + if ln > 0.0 && ld > 0.0 { 10.0 } else { 0.0 } + ld + 12.0;
        let r = ret(p.0 + 14.0, p.1 + 16.0, l, 34.0).prender(&q.area.recuar(4.0));
        q.d.caixa(r, q.t.raio(8.0), if destino.is_empty() { q.t.solido } else { BRANCO });
        let tinta = if destino.is_empty() { q.t.texto } else { TINTA };
        if !destino.is_empty() {
            // Branca com risco escuro: aparece sobre qualquer linha, inclusive a amarela da seleção.
            q.d.contorno(r, q.t.raio(8.0), TINTA, 1.5);
        }
        if destino.is_empty() {
            q.d.contorno(r, q.t.raio(8.0), q.t.borda, 1.0);
        }
        let mut d = r.recuar_xy(12.0, 0.0);
        if let Some(u) = um {
            let i = d.esq(18.0).centro(18.0, 18.0);
            u.1.desenhar(q.d, i, (!destino.is_empty()).then_some(q.t.destaque), 0.0);
            d.esq(9.0);
            let a = d.esq(ln - 26.0);
            q.d.texto(a, &nome, &E13, tinta);
            d.esq(9.0);
        }
        q.d.texto(ret(d.x, d.y, d.l + 2.0, d.a), &destino, &E13.forte(), tinta);
        q.cursor(if e == Efeito::Nada && lugar.is_none() { Cursor::Proibido } else { Cursor::Seta });
    }
}
fn botao_escuro(q: &mut Quadro, chave: &str, r: Ret, nome: &str, ico: Option<&str>) -> bool {
    let s = q.tocar(id(chave), r, Papel::Botao, nome);
    let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
    let v = r.escalar(q.mola(id((s.id, "e")), if s.segura { 0.94 } else { 1.0 }, SALTO));
    q.d.caixa(v, q.t.raio(8.0), TINTA.misturar(Cor::hex(0x3a3a46), g));
    q.d.texto(v, nome, &E14.forte().centro(), BRANCO);
    if let Some(i) = ico {
        q.d.icone(i, ret(v.x + 8.0, v.y, 18.0, v.a), 16.0, BRANCO);
    }
    if s.foco {
        q.d.contorno(r.recuar(-2.0), q.t.raio(10.0), TINTA, 2.0);
    }
    s.clicou
}
