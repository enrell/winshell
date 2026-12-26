//! O que flutua sobre a foto: nome, botões da janela, setas, a tira de miniaturas e a barra. Sem `unsafe`.

use winshell::ui::{quadro::Papel, *};

use crate::{comandos::Acao, info::milhares, ler::Falha, pecinhas::*, visor::{Fonte, Modo, Visor, MARGEM}};

/// Tira: a miniatura comum, a atual e o vão.
const MINI: f32 = 42.0;
const GRANDE: f32 = 84.0;
const VAO: f32 = 5.0;
/// Largura dos três botões da janela, com a folga da cápsula.
const JANELA: f32 = 126.0;

/// Onde começa a miniatura `i` e que largura ela tem, com a atual em `pos` (que anda entre uma e outra).
fn lugar(i: usize, pos: f32) -> (f32, f32) {
    let d = i as f32 - pos;
    (i as f32 * (MINI + VAO) + (GRANDE - MINI) * d.clamp(0.0, 1.0), MINI + (GRANDE - MINI) * (1.0 - d.abs()).max(0.0))
}
fn comprimento(n: usize) -> f32 { n as f32 * (MINI + VAO) - VAO + GRANDE - MINI }
/// Quanto rolar para a atual ficar no meio, sem mostrar vazio nas pontas.
fn centrada(i: usize, n: usize, area: f32) -> f32 { (i as f32 * (MINI + VAO) + GRANDE / 2.0 - area / 2.0).clamp(0.0, (comprimento(n) - area).max(0.0)) }

impl Visor {
    pub fn controles(&mut self, q: &mut Quadro, livre: Ret, v: f32) {
        self.sobre_controles = false;
        self.topo(q, livre, v);
        if v < 0.01 { return; }
        if self.fotos.len() > 1 { self.setas(q, livre, v); }
        self.barra(q, livre, v);
    }
    /// Tudo dentro de `f` aparece com a opacidade `v`. Com os controles inteiros à mostra não custa nada.
    fn com_alfa(&mut self, q: &mut Quadro, r: Ret, v: f32, f: impl FnOnce(&mut Self, &mut Quadro)) {
        let r = r.recuar(-8.0);
        if q.rato().is_some_and(|p| r.contem(p)) { self.sobre_controles = true; }
        if v < 0.99 { q.d.camada(r, 0.0, v); f(self, q); q.d.fim_camada(); } else { f(self, q); }
    }

    // Topo ---------------------------------------------------------------------------------------------------------------
    /// Nome, avisos da foto e botões da janela. Com `v` em zero, só o arraste da janela continua valendo.
    pub fn topo(&mut self, q: &mut Quadro, livre: Ret, v: f32) {
        let editando = !matches!(self.modo, Modo::Ver | Modo::Apresentar);
        // Ampliada, a faixa de cima também serve para arrastar a foto; a cápsula do nome continua movendo a janela.
        if !self.em_tela_cheia && (self.vista.no_ajuste() || editando || !self.chegou()) { q.titulo(ret(q.area.x, q.area.y, q.area.l, MARGEM + 42.0)); }
        if v < 0.01 { return; }
        let y = MARGEM - 20.0 * (1.0 - v);
        let painel = q.area.direita() - livre.direita() > 1.0;
        // No jeito macOS a cápsula dos botões troca de canto com o nome da foto.
        let luzes = q.botoes_a_esquerda() && !self.em_tela_cheia;
        let j = if luzes { ret(q.area.x + MARGEM, y, 78.0, 42.0) } else { ret(q.area.direita() - MARGEM - JANELA, y, JANELA, 42.0) };
        let cheia = self.em_tela_cheia;
        self.com_alfa(q, j, v, |eu, q| {
            if cheia {
                let r = ret(j.direita() - 42.0, j.y, 42.0, 42.0);
                capsula_presa(q, "sair da tela cheia", r, 12.0);
                if botao(q, id("sair da tela cheia"), r.recuar(3.0), ic::RESTAURAR, t!("Exit full screen"), Visual { tam: 17.0, ..Default::default() }).clicou {
                    eu.fazer(q, Acao::TelaCheia);
                }
            } else {
                capsula_presa(q, "janela", j, 12.0);
                q.botoes_janela(if luzes { j } else { j.recuar_xy(3.0, 0.0) }, BRANCO);
            }
        });
        let fim = if painel || luzes { livre.direita() - MARGEM } else { j.x - 12.0 };
        let inicio = livre.x + MARGEM + if luzes { j.l + 8.0 } else { 0.0 };
        // Na edição, as ferramentas ficam no meio do topo.
        let fim = if editando { self.mesa.limite_do_nome.min(fim) } else { fim };
        let nome = match self.foto() {
            Some(f) => f.nome.clone(),
            None if self.colada.is_some() => t!("Pasted image").into(),
            None => match &self.fonte { Fonte::Pasta(p) => crate::acoes::nome_da_pasta(p), Fonte::Favoritas => t!("Favorites").into(), _ => t!("Images").into() }
        };
        let n = self.fotos.len();
        let conta = if n > 1 { tf!("{} of {}"; milhares(self.atual as u64 + 1), milhares(n as u64)) } else { String::new() };
        let (en, ec) = (Estilo::novo(14.0).forte(), Estilo::novo(14.0));
        let lc = if conta.is_empty() { 0.0 } else { q.d.largura(&conta, &ec) + 12.0 };
        let l = (32.0 + q.d.largura(&nome, &en) + lc).min((fim - inicio).max(90.0));
        let r = ret(inicio, y, l, 42.0);
        self.com_alfa(q, r, v, |eu, q| {
            capsula(q, r, 12.0);
            let s = q.tocar(id("nome da foto"), r, if eu.em_tela_cheia { Papel::Area } else { Papel::Titulo }, &nome);
            q.dica(&s, &nome);
            let mut d = r.recuar_xy(16.0, 0.0);
            if lc > 0.0 { let c = d.dir(lc); q.d.texto(c, &conta, &ec.direita(), TINTA_FRACA); }
            q.d.texto(d, &nome, &en, BRANCO);
        });
        if !editando { self.avisos(q, livre, (r.direita() + 8.0, y), fim, v); }
    }
    /// Cápsulas que só aparecem quando fazem sentido: filtro, animação, páginas e edição por salvar.
    fn avisos(&mut self, q: &mut Quadro, livre: Ret, (mut x, mut y): (f32, f32), fim: f32, v: f32) {
        let mut caber = |l: f32| { if x + l > fim && x > livre.x + MARGEM { x = livre.x + MARGEM; y += 50.0; } let r = ret(x, y, l, 42.0); x += l + 8.0; r };
        let e = Estilo::novo(14.0);
        let forte = e.forte();
        if self.so_favoritas || self.fonte == Fonte::Favoritas {
            let r = caber(q.d.largura(t!("Favorites only"), &forte) + 80.0);
            let sai = if self.so_favoritas { Acao::SoFavoritas } else { Acao::Inicio };
            self.com_alfa(q, r, v, |eu, q| {
                capsula_presa(q, "filtro", r, 12.0);
                q.d.forma(ic::CORACAO, (24.0, 24.0), ret(r.x + 13.0, r.y + 13.0, 17.0, 17.0), CORAL);
                q.d.texto(ret(r.x + 38.0, r.y, r.l - 76.0, r.a), t!("Favorites only"), &forte, BRANCO);
                if botao(
                    q, id("tirar o filtro"), ret(r.direita() - 39.0, r.y + 3.0, 36.0, 36.0), ic::FECHAR, t!("Show all"),
                    Visual { tam: 14.0, ..Default::default() }
                ).clicou { eu.fazer(q, sai); }
            });
        }
        if !self.da_para_editar() { return; }
        let edicao = self.edicao();
        let gif = self.tocador.as_ref().filter(|t| t.n > 1).map(|t| (t.em, t.n, t.tocando));
        if let Some((em, n, toca)) = gif {
            let conta = tf!("{} of {n}", n; em + 1);
            let lt = q.d.largura(&tf!("{n} of {n}", n), &e);
            let r = caber(3.0 + 36.0 * 3.0 + 10.0 + lt + 16.0);
            self.com_alfa(q, r, v, |eu, q| {
                capsula_presa(q, "animação", r, 12.0);
                let p = Visual { tam: 17.0, ..Default::default() };
                for (i, (d, nome, a)) in [
                    (ic::ANTERIOR, t!("Previous frame"), Acao::Quadro(-1)),
                    if toca { (ic::PAUSAR, t!("Pause"), Acao::Tocar) } else { (ic::TOCAR, t!("Play"), Acao::Tocar) },
                    (ic::PROXIMA, t!("Next frame"), Acao::Quadro(1))
                ].into_iter().enumerate() {
                    if botao(q, id(("gif", i)), ret(r.x + 3.0 + 36.0 * i as f32, r.y + 3.0, 36.0, 36.0), d, nome, p).clicou { eu.fazer(q, a); }
                }
                q.d.texto(ret(r.x + 121.0, r.y, lt + 6.0, r.a), &conta, &e, TINTA_FRACA);
            });
        } else if let Some((pagina, n)) = self.pronta().filter(|p| p.quadros > 1).map(|p| (p.pagina, p.quadros)) {
            let t = tf!("Page {} of {n}", n; pagina + 1);
            let lt = q.d.largura(&t, &e) + 4.0;
            let r = caber(3.0 + 36.0 + 4.0 + lt + 4.0 + 36.0 + 3.0);
            self.com_alfa(q, r, v, |eu, q| {
                capsula_presa(q, "páginas", r, 12.0);
                q.d.texto(ret(r.x + 43.0, r.y, lt, r.a), &t, &e.centro(), BRANCO);
                for (d, nome, a, x, pode) in [(ic::VOLTAR, t!("Previous page"), -1, r.x + 3.0, pagina > 0), (
                    ic::AVANCAR, t!("Next page"), 1, r.direita() - 39.0, pagina + 1 < n
                )] {
                    let b = ret(x, r.y + 3.0, 36.0, 36.0);
                    if !pode {
                        botao_apagado(q, b, d, 16.0);
                    } else if botao(q, id(nome), b, d, nome, Visual { tam: 16.0, ..Default::default() }).clicou {
                        eu.fazer(q, Acao::Pagina(a));
                    }
                }
            });
        }
        if self.pronta().is_some_and(|p| p.parcial) {
            let t = t!("Incomplete file");
            let r = caber(q.d.largura(t, &forte) + 54.0);
            self.com_alfa(q, r, v, |_, q| {
                capsula(q, r, 12.0);
                let s = q.tocar(id("incompleto"), r, Papel::Area, t);
                q.dica(&s, t!("The end of the file is missing: part of the image no longer exists."));
                q.d.icone_em(ic::ALERTA, ret(r.x + 12.0, r.y, 20.0, r.a), 18.0, AMARELO, 2.2, 1.0);
                q.d.texto(ret(r.x + 40.0, r.y, r.l - 50.0, r.a), t, &forte, BRANCO);
            });
        }
        if !edicao.nenhuma() {
            let (la, ls) = (q.d.largura(t!("Not saved"), &forte), largura_do_botao(q, t!("Save a copy")) - 8.0);
            let r = caber(16.0 + 8.0 + 8.0 + la + 8.0 + 72.0 + 4.0 + ls + 5.0);
            self.com_alfa(q, r, v, |eu, q| {
                capsula_presa(q, "não salva", r, 12.0);
                let mut d = r.recuar_xy(3.0, 3.0);
                q.d.circulo((d.x + 17.0, r.meio().1), 4.0, AMARELO);
                q.d.texto(ret(r.x + 32.0, r.y, la + 2.0, r.a), t!("Not saved"), &forte, BRANCO);
                let b = d.dir(ls + 2.0);
                if botao_texto(q, id("salvar cópia do topo"), ret(b.x, b.y + 1.0, ls, 34.0), t!("Save a copy"), true) { eu.fazer(q, Acao::SalvarCopia); }
                d.dir(4.0);
                let p = Visual { tam: 17.0, ..Default::default() };
                if botao(q, id("descartar"), d.dir(36.0), ic::FECHAR, t!("Discard the changes"), Visual { tam: 14.0, ..p }).clicou {
                    eu.fazer(q, Acao::Descartar);
                }
                if botao(q, id("desfazer do topo"), d.dir(36.0), DESFAZER, t!("Undo"), p).clicou { eu.fazer(q, Acao::Desfazer); }
            });
        }
    }

    fn setas(&mut self, q: &mut Quadro, livre: Ret, v: f32) {
        let y = livre.meio().1 - 36.0;
        for (d, nome, x, a) in [(ic::VOLTAR, t!("Previous"), livre.x + MARGEM, Acao::Anterior), (
            ic::AVANCAR, t!("Next"), livre.direita() - MARGEM - 52.0, Acao::Proxima
        )] {
            let r = ret(x, y, 52.0, 72.0);
            self.com_alfa(q, r, v, |eu, q| {
                let s = q.tocar(id(("seta", nome)), r, Papel::Botao, nome);
                let g = q.liga(id(("seta g", nome)), s.sobre, FIRME);
                let e = q.mola(id(("seta e", nome)), if s.segura { 0.9 } else { 1.0 }, SALTO);
                let c = r.escalar(e);
                capsula(q, c, 14.0);
                q.d.caixa(c, q.t.raio(14.0), Cor::hex(0x33333e).alfa(g));
                q.d.icone_em(d, r, 24.0, BRANCO, 2.6, 1.0);
                q.marca_foco(&s, 14.0);
                if s.clicou { eu.fazer(q, a); }
            });
        }
    }

    // Barra --------------------------------------------------------------------------------------------------------------
    fn barra(&mut self, q: &mut Quadro, livre: Ret, v: f32) {
        let boa = self.da_para_editar();
        // O que sumiu do disco não tem o que favoritar nem apagar.
        let arquivo = self.foto().filter(|_| !matches!(self.falha(), Some(Falha::Sumiu)));
        let favorita = arquivo.as_ref().is_some_and(|f| self.prefs.favorita(&f.caminho));
        let varias = self.fotos.len() > 1;
        let mut b: Vec<(&str, &str, Acao, Visual)> = vec![];
        let p = Visual::default();
        if arquivo.is_some() {
            b.push((
                ic::CORACAO, if favorita { t!("Remove from favorites") } else { t!("Add to favorites") }, Acao::Favoritar,
                if favorita { Visual { cor: CORAL, cheio: true, ..p } } else { p }
            ));
        }
        if boa { b.push((ic::GIRAR, t!("Rotate"), Acao::GirarDireita, p)); b.push((ic::CORTAR, t!("Crop"), Acao::Editar(Modo::Cortar), p)); }
        if varias { b.push((ic::TOCAR, t!("Slideshow"), Acao::Apresentar, p)); }
        if boa { b.push((ic::INFO, t!("Information"), Acao::Info, Visual { ligado: self.info, ..p })); }
        if arquivo.is_some() { b.push((ic::LIXEIRA, t!("Move to the Recycle Bin"), Acao::Excluir, Visual { cor: VERMELHO, ..p })); }
        if b.is_empty() { return; }

        let cabe = (livre.l - 40.0).max(livre.l.min(300.0));
        // Falta espaço: apresentar continua no menu e no F5.
        if (b.len() + 1) as f32 * 48.0 + 18.0 > cabe { b.retain(|x| x.2 != Acao::Apresentar); }
        let botoes = (b.len() + 1) as f32 * 48.0;
        let sobra = cabe - 18.0 - botoes;
        let (texto, com_regua) = if !boa || sobra < 74.0 { (0.0, false) } else if sobra < 188.0 + if varias { 120.0 } else { 0.0 }
        { (68.0, false) } else { (68.0, true) };
        let zoom = texto + if com_regua { 120.0 } else { 0.0 };
        let tira = varias && sobra - zoom > 90.0;
        let l = if tira { cabe.min(1040.0) } else { 18.0 + botoes + zoom };
        let r = ret(livre.meio().0 - l / 2.0, livre.base() - MARGEM - 72.0 + 24.0 * (1.0 - v), l, 72.0);
        self.com_alfa(q, r, v, |eu, q| {
            capsula_presa(q, "barra", r, 18.0);
            let mut d = r.recuar_xy(10.0, 0.0);
            let m = d.dir(46.0).centro(46.0, 46.0);
            for (i, (icone, nome, a, ap)) in b.into_iter().rev().enumerate() {
                d.dir(2.0);
                // O lugar do botão vem da ação, para as animações não pularem de um para outro.
                if botao(q, id(("barra", icone, i)), d.dir(46.0).centro(46.0, 46.0), icone, nome, ap).clicou { eu.fazer(q, a); }
            }
            if botao(q, id("mais"), m, ic::TRES_PONTOS, t!("More"), p).clicou { eu.menu = Some(eu.menu_mais(m)); }
            if com_regua {
                d.dir(12.0);
                let t = eu.vista.regua() as f32;
                if let Some(n) = regua(q, id("zoom"), d.dir(110.0).centro(110.0, 44.0), "Zoom", t, false) { eu.vista.da_regua(n as f64); q.animar(); }
            }
            if texto > 0.0 {
                let c = d.dir(texto).recuar_xy(2.0, 14.0);
                let t = format!("{}%", milhares((eu.vista.porcento() * 100.0).round().max(1.0) as u64));
                let ajustada = eu.vista.no_ajuste();
                let s = q.tocar(id("zoom em texto"), c, Papel::Botao, &t);
                let g = q.liga(id("zoom em texto g"), s.sobre, FIRME);
                q.d.caixa(c, q.t.raio(8.0), Cor::hex(0x33333e).alfa(g));
                if eu.buscando_nitidez() { girando(q, (c.x + 4.0, c.meio().1), 5.0, TINTA_FRACA); }
                q.d.texto(c.recuar_xy(8.0, 0.0), &t, &Estilo::novo(14.0).forte().direita(), BRANCO);
                q.marca_foco(&s, 8.0);
                q.dica(&s, if ajustada { t!("View at actual size") } else { t!("Fit to window") });
                if s.clicou { eu.alternar_zoom((0.0, 0.0)); q.animar(); }
            }
            if tira { d.dir(12.0); eu.tira(q, d.centro(d.l, 52.0)); }
        });
    }
    fn tira(&mut self, q: &mut Quadro, r: Ret) {
        let n = self.fotos.len();
        let vez = self.vez;
        let auto = centrada(self.atual, n, r.l);
        let max = (comprimento(n) - r.l).max(0.0);
        if let Some(v) = q.roda(r) { self.rolagem_tira = Some((self.rolagem_tira.unwrap_or(auto) - v * 3.0 * (MINI + VAO)).clamp(0.0, max)); }
        // As duas andam com a mesma mola: a tira corre junto com a miniatura que cresce.
        let pos = q.mola_de(id(("tira", vez)), self.atual as f32, self.atual as f32, FIRME);
        let rola = q.mola_de(id(("tira rola", vez)), auto, self.rolagem_tira.map_or(auto, |x| x.min(max)), FIRME).clamp(0.0, max);
        let de = ((rola - GRANDE) / (MINI + VAO)).floor().max(0.0) as usize;
        let ate = (((rola + r.l) / (MINI + VAO)).ceil() as usize + 1).min(n);
        let mut vistas = vec![];
        q.recortar(r.recuar_xy(0.0, -1.0));
        for i in de..ate {
            let (x, l) = lugar(i, pos);
            let c = ret(r.x + x - rola, r.y, l, r.a);
            if c.direita() < r.x || c.x > r.direita() { continue; }
            let f = self.fotos[i].clone();
            vistas.push(f.chave());
            let perto = ((l - MINI) / (GRANDE - MINI)).clamp(0.0, 1.0);
            let raio = q.t.raio(8.0 + 4.0 * perto);
            // Só a atual entra na volta do Tab; as outras se alcançam com as setas.
            let s = q.tocar(id(("mini", f.chave(), i)), c, if i == self.atual { Papel::Item } else { Papel::Area }, &f.nome);
            q.estado(s.id, quadro::Estado::Escolhido(i == self.atual));
            q.d.caixa(c, raio, Cor::hex(0x2a2a33));
            // Primeiro as do meio, que são as que se está olhando.
            let ordem = 100 + i.abs_diff(self.atual).min(10_000) as i32;
            if let Some(img) = self.mini(&f, ordem) {
                q.d.imagem(&img, c, Ajuste::Cobrir, raio, 1.0);
            } else if self.falhas.contains_key(&f.chave()) {
                q.d.icone_em(ic::ALERTA, c, 18.0, TINTA_FRACA, 2.0, 1.0);
            }
            if perto > 0.01 { q.d.contorno(c, raio, BRANCO.alfa(perto), 3.0); }
            let g = q.liga(id(("mini g", f.chave(), i)), s.sobre && i != self.atual, FIRME);
            // Um fio discreto: uma foto preta não some no preto da barra.
            q.d.contorno(c, raio, BRANCO.alfa(0.14 * (1.0 - perto)), 1.0);
            q.d.contorno(c, raio, BRANCO.alfa(0.7 * g), 2.0);
            if self.prefs.favorita(&f.caminho) {
                let p = (c.direita() - 9.0 - 2.0 * perto, c.y + 9.0 + 2.0 * perto);
                q.d.circulo(p, 5.0, TINTA);
                q.d.circulo(p, 3.5, CORAL);
            }
            q.marca_foco(&s, raio);
            q.dica(&s, &f.nome);
            if s.clicou { self.ir(i); q.animar(); }
        }
        q.soltar();
        self.manter_minis(&vistas);
    }

    // Estados ------------------------------------------------------------------------------------------------------------
    /// Espera, erro e pasta vazia: sempre uma frase humana e o que dá para fazer.
    pub fn estados(&mut self, q: &mut Quadro, livre: Ret) {
        if let Some(f) = self.falha_lista.clone() {
            return self.cartao(
                q, livre, icone_da(&f), &f.titulo().replace(t!("This image"), t!("This folder")), &f.texto(),
                &[(t!("Try again"), Acao::TentarDeNovo), (t!("Open another…"), Acao::AbrirPasta)]
            );
        }
        if self.fotos.is_empty() && self.colada.is_none() {
            if self.listando { return self.esperando(q, livre); }
            return if self.so_favoritas {
                self.cartao(
                    q, livre, ic::CORACAO, t!("No favorites here"), t!("Mark a photo with F and it shows up in this filter."),
                    &[(t!("Show all"), Acao::SoFavoritas)]
                )
            }
            else if self.fonte == Fonte::Favoritas {
                self.cartao(q, livre, ic::CORACAO, t!("No favorites yet"), t!("Mark a photo with F and it shows up here."), &[(t!("Home screen"), Acao::Inicio)])
            }
            else {
                self.cartao(
                    q, livre, ic::IMAGEM, t!("No images in this folder"), t!("If an image arrives here, it shows up on its own."),
                    &[(t!("Open images…"), Acao::Abrir), (t!("Open another folder…"), Acao::AbrirPasta)]
                )
            };
        }
        if !self.chegou() {
            if self.espera.is_some_and(|t| self.agora - t > 0.3) { self.esperando(q, livre); } else if self.espera.is_some() { q.acordar_em(0.31); }
            return;
        }
        let Some(f) = self.falha().cloned() else { return };
        let mut b = vec![];
        if let Falha::SemCodec(c) = &f { b.push((t!("See in Microsoft Store"), Acao::Loja(*c))); }
        b.push((t!("Try again"), Acao::TentarDeNovo));
        if !matches!(f, Falha::Sumiu) { b.push((t!("Open with…"), Acao::AbrirCom)); }
        self.cartao(q, livre, icone_da(&f), &f.titulo(), &f.texto(), &b);
    }
    fn esperando(&mut self, q: &mut Quadro, livre: Ret) {
        let r = livre.centro(64.0, 64.0);
        capsula(q, r, 16.0);
        girando(q, r.meio(), 14.0, BRANCO);
    }
    fn cartao(&mut self, q: &mut Quadro, livre: Ret, icone: &str, titulo: &str, texto: &str, botoes: &[(&'static str, Acao)]) {
        let l = 440.0f32.min(livre.l - 32.0);
        let (et, e) = (Estilo::novo(22.0).negrito().centro().linhas(), Estilo::novo(14.0).centro().linhas());
        let (at, a) = (q.d.altura(titulo, &et, l - 56.0), q.d.altura(texto, &e, l - 56.0));
        // Estreito demais para os botões lado a lado: um embaixo do outro.
        let larguras: Vec<f32> = botoes.iter().map(|b| largura_do_botao(q, b.0) + 8.0).collect();
        let soma = larguras.iter().sum::<f32>() + 8.0 * (botoes.len() as f32 - 1.0);
        let em_pe = soma > l - 40.0;
        let ab = if em_pe { 48.0 * botoes.len() as f32 - 8.0 } else { 40.0 };
        let r = livre.centro(l, 28.0 + 56.0 + 14.0 + at + 6.0 + a + 22.0 + ab + 28.0);
        capsula_presa(q, "cartão", r, 20.0);
        let mut d = r.recuar_xy(28.0, 0.0);
        d.topo(28.0);
        let i = d.topo(56.0);
        q.d.circulo(i.meio(), 28.0, Cor::hex(0x33333e));
        q.d.icone_em(icone, i, 28.0, BRANCO, 2.0, 1.0);
        d.topo(14.0);
        q.d.texto(d.topo(at), titulo, &et, BRANCO);
        d.topo(6.0);
        q.d.texto(d.topo(a), texto, &e, TINTA_FRACA);
        d.topo(22.0);
        let mut x = r.meio().0 - soma / 2.0;
        for (i, ((nome, a), lb)) in botoes.iter().zip(larguras).enumerate() {
            let b = if em_pe { ret(d.x, d.y + 48.0 * i as f32, d.l, 40.0) } else { ret(x, d.y, lb, 40.0) };
            x += lb + 8.0;
            if i > 0 { q.d.caixa(b, q.t.raio(10.0), Cor::hex(0x24242c)); }
            if botao_texto(q, id(("cartão", *nome)), b, nome, i == 0) { self.fazer(q, a.clone()); }
        }
    }

    // Aviso curto --------------------------------------------------------------------------------------------------------
    /// Uma frase que sobe acima da barra, às vezes com uma ação.
    pub fn recadinho(&mut self, q: &mut Quadro) {
        let ha = self.recado.is_some();
        let v = q.mola(id("recado sobe"), ha as u8 as f32, SALTO);
        let Some(r) = &self.recado else { return };
        let (texto, acao, falta) = (r.texto.clone(), r.acao.clone(), r.ate - self.agora);
        let e = Estilo::novo(14.0);
        let la = acao.as_ref().map_or(0.0, |a| q.d.largura(a.0, &e.forte()) + 28.0);
        let l = (q.d.largura(&texto, &e) + 36.0 + if la > 0.0 { la + 4.0 } else { 0.0 }).min(q.area.l - 32.0);
        let chao = if !self.aberta() { 18.0 } else if matches!(self.modo, Modo::Ver | Modo::Apresentar) { 100.0 } else { self.mesa.altura(q.area.l) + 28.0 };
        let c = ret(q.area.meio().0 - l / 2.0, q.area.base() - chao - 48.0 + 60.0 * (1.0 - v), l, 48.0);
        let s = q.tocar(id("recado"), c, Papel::Area, &texto);
        q.d.caixa(c, q.t.raio(12.0), BRANCO);
        let mut d = c.recuar(6.0);
        let mut clicou = None;
        let mut em_cima = s.sobre;
        if let Some((nome, a)) = acao {
            let b = d.dir(la);
            let s = q.tocar(id("recado ação"), b, Papel::Botao, nome);
            let g = q.liga(id("recado ação g"), s.sobre, FIRME);
            q.d.caixa(b, q.t.raio(8.0), TINTA.misturar(Cor::hex(0x3a3a46), g));
            q.d.texto(b, nome, &e.forte().centro(), BRANCO);
            q.marca_foco(&s, 8.0);
            em_cima |= s.sobre || s.foco;
            if s.clicou { clicou = Some(a); }
        }
        q.d.texto(ret(d.x + 12.0, d.y, d.l - 16.0, d.a), &texto, &e, TINTA);
        if let Some(a) = clicou { self.recado = None; self.fazer(q, a); }
        // Com o mouse em cima ele espera: dá tempo de ler e de clicar.
        else if falta <= 0.0 && !em_cima { self.recado = None; q.animar(); } else if falta > 0.0 { q.acordar_em(falta); }
    }
}
fn icone_da(f: &Falha) -> &'static str {
    match f { Falha::SemPermissao => ic::CADEADO, Falha::Sumiu => ic::BUSCA, Falha::SemCodec(_) => ic::BAIXAR, _ => ic::ALERTA }
}


#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn tira_como_na_previa() {
        // Oito fotos, a primeira grande: 0, 89, 136… e o fim em 413.
        assert_eq!(lugar(0, 0.0), (0.0, 84.0));
        assert_eq!(lugar(1, 0.0), (89.0, 42.0));
        assert_eq!(lugar(2, 0.0), (136.0, 42.0));
        assert_eq!(comprimento(8), 413.0);
        assert_eq!(lugar(3, 3.0), (141.0, 84.0)); assert_eq!(lugar(4, 3.0), (230.0, 42.0));
        // No meio do caminho as duas têm a mesma largura e nada se sobrepõe.
        for k in 0..40 {
            let p = k as f32 * 0.1;
            for i in 0..6 { let (x, l) = lugar(i, p); assert!((lugar(i + 1, p).0 - x - l - VAO).abs() < 0.001, "{i} {p}"); }
        }
    }
    #[test]
    fn rolagem_nao_mostra_vazio() {
        assert_eq!(centrada(5, 8, 500.0), 0.0); assert_eq!(centrada(0, 1000, 500.0), 0.0); assert_eq!(centrada(999, 1000, 500.0), comprimento(1000) - 500.0);
        let r = centrada(500, 1000, 500.0); assert!((lugar(500, 500.0).0 + 42.0 - r - 250.0).abs() < 0.01);
    }
}
