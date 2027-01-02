//! A barra de cima: navegação, caminho, busca, troca de visão, abas e botões da janela.
use super::{
    acoes::*,
    app::{Estado, *},
    arraste::*,
    enderecos::*,
    itens::*,
    lista::*,
    menus::*,
    pecas::*,
};
use winshell::ui::*;

pub const ALTURA: f32 = 52.0;
/// Espera um instante depois da última letra: a busca não recomeça a cada tecla.
const ESPERA_BUSCA: f64 = 0.16;

pub fn nome_da_forma(f: Forma) -> (&'static str, &'static str) {
    match f {
        Forma::Inicio => (t!("Home"), ic::CASA),
        Forma::Detalhes => (t!("Details"), ic::LISTA),
        Forma::Datas => (t!("By date"), ic::RELOGIO),
        Forma::Fotos => (t!("Photos"), ic::IMAGEM),
        Forma::Album => (t!("Album"), ic::MUSICA),
        Forma::Videos => (t!("Videos"), ic::VIDEO),
        Forma::Discos => (t!("Disks"), ic::DISCO),
        Forma::Grade => (t!("Grid"), ic::GRADE),
        Forma::Rede => (t!("Network"), ic::REDE),
        Forma::Lixeira => (t!("Recycle Bin"), ic::LIXEIRA),
    }
}
/// O que resolve melhor do que ícones: o tipo do lugar.
pub fn icone_do_local(l: &Local) -> (&'static str, Cor) {
    match l {
        Local::Inicio => (ic::CASA, BRANCO),
        l if *l == casa() => (ic::CASA, BRANCO),
        Local::Computador => (ic::COMPUTADOR, AMARELO),
        Local::Lixeira => (ic::LIXEIRA, BRANCO),
        Local::Rede => (ic::REDE, AZUL),
        Local::Pasta(p) => conhecida(p).map_or((if p.parent().is_none() { ic::DISCO } else { ic::PASTA }, AMARELO), |c| (c.icone, c.cor)),
        Local::Casca { .. } => (ic::PASTA, AMARELO),
    }
}

impl Arquivos {
    pub fn abrir_endereco(&mut self) {
        let mut c = Campo::novo(&self.a().local.endereco());
        c.selecionar_tudo();
        self.endereco = Some(c);
        self.endereco_focou = false;
        self.visao_aberta = None;
    }
    pub fn barra(&mut self, q: &mut Quadro, r: Ret) {
        q.titulo(r);
        let mut d = r.recuar_xy(8.0, 8.0);
        let bot = |d: &mut Ret| {
            let b = d.esq(36.0);
            d.esq(4.0);
            b
        };
        let (volta, avanca) = (!self.a().antes.is_empty() || self.a().busca.is_some(), !self.a().depois.is_empty());
        let b = bot(&mut d);
        if icone(q, id("voltar"), b, ic::VOLTAR, t!("Back"), volta, false) {
            self.voltar();
        }
        let b = bot(&mut d);
        if icone(q, id("avancar"), b, ic::AVANCAR, t!("Forward"), avanca, false) {
            self.avancar();
        }
        let b = bot(&mut d);
        let sobe = self.a().local.acima().is_some();
        if icone(q, id("subir"), b, ic::SUBIR, t!("Up one level"), sobe, false) {
            self.subir();
        }
        // Da direita para a esquerda.
        let j = d.dir(120.0);
        q.botoes_janela(ret(j.x, r.y, j.l, r.a), q.t.texto);
        let s = d.dir(13.0).centro(1.0, 20.0);
        q.d.ret(s, q.t.divisa);
        let b = d.dir(36.0);
        let ordem_do_tab_nova = b;
        d.dir(4.0);
        let painel = d.dir(36.0);
        d.dir(4.0);
        let forma = self.a().forma();
        let (nome, ico) = match self.a().jeito.visao {
            Visao::Lista if forma != Forma::Lixeira => (t!("List"), ic::LISTA),
            Visao::Grade => (t!("Grid"), ic::GRADE),
            Visao::Automatica if forma != Forma::Lixeira => (t!("Automatic"), ic::AUTO),
            _ => nome_da_forma(forma),
        };
        let com_nome = r.l > 720.0;
        let lv = if com_nome { 24.0 + 18.0 + 8.0 + q.d.largura(nome, &E14.meio()) } else { 36.0 };
        let ver = d.dir(lv);
        d.dir(4.0);
        let lupa = d.dir(36.0);
        d.dir(6.0);
        self.caminho(q, d.recuar_xy(2.0, 0.0));
        if q.botao_icone(id("buscar"), lupa, ic::BUSCA, t!("Search (Ctrl+F)"), self.a().busca.is_some()).clicou {
            if self.a().busca.is_some() {
                self.fechar_busca();
            } else {
                self.abrir_busca();
            }
        }
        let s = q.tocar(id("ver"), ver, Papel::Botao, &tf!("View: {nome}", nome));
        let g = q.liga(id("ver g"), s.sobre || self.visao_aberta.is_some(), FIRME);
        q.d.caixa(ver, q.t.raio(8.0), q.t.sobre.alfa(q.t.sobre.a * g));
        let e = q.mola(
            id("ver e"),
            if s.segura {
                0.84
            } else if s.sobre {
                1.12
            } else {
                1.0
            },
            SALTO,
        );
        let mut v = ver.recuar_xy(if com_nome { 12.0 } else { 9.0 }, 0.0);
        let i = v.esq(18.0);
        q.d.icone(ico, i, 18.0 * e, q.t.destaque);
        if com_nome {
            v.esq(8.0);
            q.d.texto(v.recuar_xy(-4.0, 0.0).mover(4.0, 0.0), nome, &E14.meio(), q.t.texto);
        }
        q.marca_foco(&s, q.t.raio(8.0));
        if !com_nome {
            q.dica(&s, nome);
        }
        if s.clicou {
            self.visao_aberta = if self.visao_aberta.is_some() { None } else { Some(ver) };
        }
        if q.botao_icone(id("painel"), painel, ic::PAINEL, t!("Preview panel (Alt+P)"), self.gosto.painel).clicou {
            self.fazer(q, Acao::Painel);
        }
        if q.botao_icone(id("nova aba"), ordem_do_tab_nova, ic::MAIS, t!("New tab (Ctrl+T)"), false).clicou {
            self.nova_aba(casa(), true);
        }
    }

    // Caminho --------------------------------------------------------------------------------------------------------
    fn caminho(&mut self, q: &mut Quadro, r: Ret) {
        // Só enquanto você digita existe um campo.
        let campo = ret(r.x, r.y, r.l.min(560.0), r.a);
        if self.endereco.is_some() {
            return self.campo_endereco(q, campo);
        }
        if self.a().busca.is_some() {
            return self.campo_busca(q, campo);
        }
        // O caminho é o título da janela: sem caixa, e o vazio depois dele é título de verdade.
        let mut d = r.recuar_xy(12.0, 0.0);
        // A quantidade só aparece quando sobra espaço e nada mais importante está sendo dito.
        let v = &self.a().vista;
        let n = v.lista.len();
        let conta = match (&v.estado, self.a().local == Local::Inicio) {
            (Estado::Pronta, false) if v.lista.resumo().0 < 2 && n > 0 => itens(n as u64),
            _ => String::new(),
        };
        let trilha = self.a().local.trilha();
        let (forte, leve) = (E14.forte(), E14);
        let larguras: Vec<f32> =
            trilha.iter().enumerate().map(|(i, t)| q.d.largura(&t.0, if i + 1 == trilha.len() { &forte } else { &leve }).ceil() + 1.0).collect();
        let lc = q.d.largura(&conta, &E13);
        let ultimo = larguras.last().copied().unwrap_or(0.0);
        let conta = Some(conta).filter(|c| !c.is_empty() && ultimo + lc + 40.0 < d.l);
        if conta.is_some() {
            d.dir(lc + 14.0);
        }
        const SEP: f32 = 18.0;
        let mut ini = trilha.len() - 1;
        let mut soma = ultimo;
        while ini > 0 && soma + larguras[ini - 1] + SEP + if ini > 1 { 20.0 + SEP } else { 0.0 } <= d.l {
            ini -= 1;
            soma += larguras[ini] + SEP;
        }
        let inicio = if ini > 0 { 20.0 + SEP } else { 0.0 };
        let largo = (inicio + soma).min(d.l);
        // Em cima do texto, um clique deixa digitar; arrastar leva a janela, como no resto do título.
        let fundo = ret(d.x - 12.0, r.y, largo + 24.0, r.a);
        let s = q.tocar(id("caminho"), fundo, Papel::Area, t!("Edit the path"));
        let g = q.liga(id("caminho g"), s.sobre, FIRME);
        q.d.caixa(fundo, q.t.raio(8.0), q.t.sobre.alfa(q.t.sobre.a * g));
        q.dica(&s, t!("Click to type a path (Ctrl+L)"));
        // O segundo clique de quem clicou duas vezes cai em um caminho que já é outro: não vale, no campo nem nos trechos.
        let vale = !self.segundo_clique;
        if s.clicou && vale {
            self.abrir_endereco();
        }
        if s.direito {
            self.abrir_menu(Qual::Lugar(self.a().local.clone()), q.rato().unwrap_or_default());
        }
        let mut leva = s.arrasta.is_some();
        if let Some(c) = &conta {
            q.d.texto(ret(d.x + largo + 14.0, r.y, lc + 2.0, r.a), c, &E13, q.t.fraco);
        }
        q.recortar(d.recuar_xy(-6.0, 0.0));
        let mut x = d.x;
        if ini > 0 {
            let b = ret(x - 5.0, r.y + 5.0, 26.0, r.a - 10.0);
            let s = q.tocar(id("caminho mais"), b, Papel::Botao, t!("Folders above"));
            let g = q.liga(id("caminho mais g"), s.sobre, FIRME);
            q.d.caixa(b, q.t.raio(6.0), q.t.ativo.alfa(g));
            q.d.texto(b, "…", &E14.centro(), q.t.texto);
            q.marca_foco(&s, 6.0);
            if s.clicou && vale {
                self.menu_de_botao(Qual::Trilha(trilha[..ini].to_vec()), b);
            }
            leva |= s.arrasta.is_some();
            x += 20.0;
            q.d.texto(ret(x, r.y, SEP, r.a), "/", &E14.centro(), q.t.apagado);
            x += SEP;
        }
        for (i, (nome, local)) in trilha.iter().enumerate().skip(ini) {
            let fim = i + 1 == trilha.len();
            let l = if fim { larguras[i].min(d.direita() - x) } else { larguras[i] };
            let b = ret(x - 5.0, r.y + 5.0, l + 10.0, r.a - 10.0);
            if fim {
                q.d.texto(ret(x, r.y, l, r.a), nome, &forte, q.t.texto);
            } else {
                let s = q.tocar(id(("trilha", i)), b, Papel::Botao, nome);
                let solta = self.alvo_de_soltar(q, b, local.pasta().map(|p| Lugar::Pasta(p.into())));
                let g = q.liga(id(("trilha g", i)), s.sobre || solta, FIRME);
                q.d.caixa(b, q.t.raio(6.0), if solta { q.t.destaque } else { q.t.ativo.alfa(g) });
                q.d.texto(ret(x, r.y, l, r.a), nome, &leve, if solta { q.t.no_destaque } else { Cor::hex(0xcdcdd8).misturar(q.t.texto, g) });
                q.marca_foco(&s, q.t.raio(6.0));
                leva |= s.arrasta.is_some();
                if s.clicou && vale {
                    self.ir(local.clone());
                } else if s.do_meio {
                    self.nova_aba(local.clone(), false);
                } else if s.direito {
                    self.abrir_menu(Qual::Lugar(local.clone()), q.rato().unwrap_or_default());
                }
                q.d.texto(ret(x + l, r.y, SEP, r.a), "/", &E14.centro(), q.t.apagado);
            }
            x += l + SEP;
        }
        q.soltar();
        if leva {
            q.depois("mover a janela", |p| p.arrastar());
        }
    }
    fn campo_endereco(&mut self, q: &mut Quadro, r: Ret) {
        let Some(mut c) = self.endereco.take() else { return };
        let chave = id("endereco");
        if !self.endereco_focou {
            q.focar(chave);
        }
        let s = q.campo(chave, r, &mut c, &OpcoesCampo { dica: t!("Type a path, like C:\\ or %APPDATA%"), ..Default::default() });
        if s.enter {
            let t = c.texto().trim().to_string();
            self.focar_conteudo(q);
            if !t.is_empty() {
                self.pedir_destino(t, false);
            }
            return;
        }
        if s.esc || (self.endereco_focou && !s.foco && !q.em_modal()) {
            if s.esc {
                self.focar_conteudo(q);
            }
            return;
        }
        self.endereco_focou |= s.foco;
        self.endereco = Some(c);
    }
    /// Depois de fechar um campo, as setas voltam a valer para os arquivos.
    pub fn focar_conteudo(&mut self, q: &mut Quadro) {
        let i = self.a().v().lista.cursor.map_or(0, |c| self.id_item(c));
        self.foco_item = i;
        q.focar(i);
    }
    fn campo_busca(&mut self, q: &mut Quadro, r: Ret) {
        let chave = id("campo de busca");
        if !self.busca_focou {
            self.busca_focou = true;
            q.focar(chave);
        }
        let foco = q.tem_foco(chave);
        let raio = q.t.raio(8.0);
        let g = q.liga(id("busca foco"), foco, FIRME);
        q.d.caixa(r, raio, q.t.campo);
        q.d.contorno(r, raio, q.t.destaque.alfa(g), 2.0);
        let mut d = r.recuar_xy(12.0, 0.0);
        let i = d.esq(18.0);
        q.d.icone(ic::BUSCA, i, 16.0, q.t.fraco);
        d.esq(8.0);
        let x = d.dir(24.0).mover(6.0, 0.0);
        if q.botao_icone(id("fechar busca"), x.centro(28.0, 28.0), ic::FECHAR, t!("Close the search (Esc)"), false).clicou {
            return self.fechar_busca();
        }
        let dica = match &self.a().local {
            Local::Inicio => t!("Search your files").into(),
            l => tf!("Search in {}"; l.nome()),
        };
        // Com o foco no campo, a seta para baixo leva aos resultados.
        if foco && q.tecla_crua(Tecla::BAIXO, Mods::NADA) {
            let l = &mut self.am().vm().lista;
            if !l.vazia() {
                l.so(0);
            }
            self.focar_conteudo(q);
        }
        let Some(mut b) = self.am().busca.take() else { return };
        let s = q.campo(chave, d, &mut b.campo, &OpcoesCampo { dica: &dica, nu: true, ..Default::default() });
        if s.mudou {
            b.quando = Some(q.agora + ESPERA_BUSCA);
        }
        let ja = b.quando.is_some_and(|t| s.enter || q.agora >= t);
        if let Some(t) = b.quando.filter(|_| !ja) {
            q.acordar_em(t - q.agora);
        }
        if ja {
            b.quando = None;
        }
        self.am().busca = Some(b);
        if ja {
            self.buscar(false);
        }
        if s.enter {
            let l = &mut self.am().vm().lista;
            if !l.vazia() && l.atual().is_none() {
                l.so(0);
            }
            self.focar_conteudo(q);
        }
        if s.esc {
            self.fechar_busca();
        }
    }
    /// Os filtros da busca, abaixo da barra. Só existem enquanto você busca.
    pub fn filtros(&mut self, q: &mut Quadro, r: Ret) {
        let Some(b) = &self.a().busca else { return };
        let f = b.filtros;
        let mut d = r;
        for (qual, nome, ligado) in [
            (Qual::Tipos, TIPOS.iter().find(|t| t.0 == f.tipo).map_or("", |t| t!(t.1)), f.tipo != TIPOS[0].0),
            (Qual::Quando, QUANDO.iter().find(|t| t.0 == f.quando).map_or("", |t| t!(t.1)), f.quando != QUANDO[0].0),
            (Qual::Tamanhos, TAMANHOS.iter().find(|t| t.0 == f.tamanho).map_or("", |t| t!(t.1)), f.tamanho != TAMANHOS[0].0),
        ] {
            let e = if ligado { E13.forte() } else { E13 };
            let b = d.esq(q.d.largura(nome, &e) + 42.0);
            d.esq(6.0);
            let chave = id(("filtro", format!("{qual:?}")));
            let s = q.tocar(chave, b, Papel::Botao, nome);
            let aberto = self.menu_aberto() == Some(&qual);
            let g = q.liga(id((chave, "g")), s.sobre || aberto, FIRME);
            let (fundo, tinta) = if ligado { (q.t.destaque, q.t.no_destaque) } else { (q.t.campo.misturar(q.t.ativo, g), q.t.texto) };
            q.d.caixa(b, q.t.raio(8.0), fundo);
            q.d.texto(ret(b.x + 12.0, b.y, b.l - 30.0, b.a), nome, &e, tinta);
            q.d.icone(ic::ABAIXO, ret(b.direita() - 26.0, b.y, 14.0, b.a), 12.0, tinta);
            q.marca_foco(&s, q.t.raio(8.0));
            if s.clicou {
                self.menu_de_botao(qual, b);
            }
        }
        let v = self.a().v();
        if !self.a().buscando() {
            return;
        }
        d.esq(8.0);
        let n = v.lista.len();
        if v.estado == Estado::Carregando {
            let r = d.esq(22.0);
            espera(q, r, 16.0, q.t.destaque);
            d.esq(6.0);
        }
        let t = match (n, &v.estado) {
            (0, Estado::Carregando) => t!("Searching…").into(),
            (0, _) => String::new(),
            (1, _) => t!("1 result").into(),
            (n, _) if n >= super::busca::TETO => tf!("The first {} results"; milhar(n as u64)),
            (n, _) => tf!("{} results"; milhar(n as u64)),
        };
        q.d.texto(d, &t, &E13, q.t.fraco);
    }

    // Abas -----------------------------------------------------------------------------------------------------------
    pub fn fila_de_abas(&mut self, q: &mut Quadro, r: Ret) {
        q.titulo(r);
        let mut d = ret(r.x + 8.0, r.y, r.l - 16.0, 32.0);
        let fecha = d.dir(32.0);
        d.dir(4.0);
        let n = self.abas.len() as f32;
        let l = ((d.l - 4.0 * (n - 1.0)) / n).min(240.0);
        let mut acao = None;
        self.rets_abas.clear();
        for i in 0..self.abas.len() {
            let a = &self.abas[i];
            let (nome, n, local) = (a.local.nome(), a.n, a.local.clone());
            let x = q.mola(id(("aba x", n)), d.x + (l + 4.0) * i as f32, FIRME);
            let b = ret(x, d.y, q.mola_de(id(("aba l", n)), l * 0.7, l, FIRME), 32.0);
            self.rets_abas.push(b);
            let chave = id(("aba", n));
            let s = q.tocar(chave, b, Papel::Aba, &nome);
            let ativa = i == self.aba;
            q.estado(chave, winshell::ui::Estado::Escolhido(ativa));
            let solta = self.alvo_de_soltar(q, b, Some(local.pasta().map_or(Lugar::Aba(i), |p| Lugar::Pasta(p.into()))));
            let (g, at) = (q.liga(id((chave, "g")), s.sobre, FIRME), q.liga(id((chave, "a")), ativa, FIRME));
            let raio = q.t.raio(8.0);
            let fundo = if q.t.vidro { q.t.sobre.alfa(0.0) } else { q.t.fundo.misturar(BRANCO, 0.035) };
            q.d.caixa(b, raio, fundo.misturar(q.t.sobre, g));
            q.d.caixa(b, raio, q.t.ativo.alfa(q.t.ativo.a * at));
            if solta {
                q.d.contorno(b, raio, q.t.destaque, 2.0);
            }
            let (ico, cor) = icone_do_local(&local);
            let mut m = b.recuar_xy(if b.l > 60.0 { 10.0 } else { ((b.l - 16.0) / 2.0).max(0.0) }, 0.0);
            let i16 = m.esq(16.0);
            q.d.icone(ico, i16, 16.0, cor);
            if b.l > 60.0 {
                m.esq(8.0);
                q.d.texto(m, &nome, &if ativa { E13.forte() } else { E13 }, if ativa { q.t.texto } else { q.t.fraco.misturar(q.t.texto, 0.4) });
            }
            q.marca_foco(&s, raio);
            q.dica(&s, &local.endereco());
            if s.apertou || s.clicou {
                acao = Some((i, 0));
            } else if s.do_meio {
                acao = Some((i, 1));
            } else if s.direito {
                acao = Some((i, 2));
            }
            // Arrastar uma aba por cima de outra troca as duas de lugar.
            if s.arrasta.is_some() {
                if let Some((x, _)) = q.rato() {
                    let k = (((x - d.x) / (l + 4.0)).max(0.0) as usize).min(self.abas.len() - 1);
                    if k != i {
                        acao = Some((i, 10 + k));
                    }
                }
            }
        }
        if q.botao_icone(id("fechar aba"), fecha, ic::FECHAR, t!("Close this tab (Ctrl+W)"), false).clicou {
            let i = self.aba;
            self.fechar_aba(i);
            return;
        }
        match acao {
            Some((i, 0)) => self.trocar_aba(i),
            Some((i, 1)) => {
                self.fechar_aba(i);
            }
            Some((i, 2)) => self.abrir_menu(Qual::Aba(i), q.rato().unwrap_or_default()),
            Some((i, k)) => {
                let a = self.abas.remove(i);
                self.abas.insert(k - 10, a);
                self.aba = k - 10;
            }
            None => {}
        }
    }

    // Troca de visão -------------------------------------------------------------------------------------------------
    pub fn janela_visao(&mut self, q: &mut Quadro) {
        let Some(b) = self.visao_aberta else { return };
        let chave = id("menu de visao");
        let fora = q.modal(chave);
        let v = q.mola_de(id((chave, "v")), 0.0, 1.0, SALTO);
        let a = self.a();
        let (j, auto, ordem) = (a.jeito, a.auto, a.ordem().0);
        let alt = 8.0 + 3.0 * 50.0 + 9.0 + 58.0 + 9.0 + 40.0 + 80.0 + 8.0;
        let r = ret(b.direita() - 260.0, b.base() + 6.0, 260.0, alt).prender(&q.area.recuar(8.0));
        q.tocar(id((chave, "caixa")), r, Papel::Area, "");
        q.d.transformar((b.meio().0, b.base()), 0.92 + 0.08 * v, 0.0, (0.0, 0.0));
        let raio = q.t.raio(12.0);
        q.vidro(r, raio);
        q.d.caixa(r, raio, if q.t.vidro { q.t.solido.alfa(0.86) } else { q.t.solido });
        q.d.contorno(r, raio, q.t.borda, 1.0);
        let mut d = r.recuar(8.0);
        let mut acao = None;
        let auto_nome = tf!("This folder: {}"; nome_da_forma(auto).0);
        for (vis, ico, nome, sub, at) in [
            (Visao::Automatica, ic::AUTO, t!("Automatic"), auto_nome.as_str(), "Ctrl+1"),
            (Visao::Lista, ic::LISTA, t!("List"), t!("Name, date and size in columns"), "Ctrl+2"),
            (Visao::Grade, ic::GRADE, t!("Grid"), t!("Icons and thumbnails"), "Ctrl+3"),
        ] {
            let l = d.topo(50.0);
            let s = q.tocar(id((chave, nome)), l, Papel::Item, nome);
            let sim = j.visao == vis;
            q.estado(s.id, winshell::ui::Estado::Escolhido(sim));
            let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
            q.d.caixa(l, q.t.raio(8.0), if sim { q.t.ativo } else { q.t.sobre.alfa(q.t.sobre.a * g) });
            q.marca_foco(&s, q.t.raio(8.0));
            let mut m = l.recuar_xy(12.0, 0.0);
            let i = m.esq(20.0);
            q.d.icone(ico, i, 18.0, if sim { q.t.destaque } else { q.t.texto });
            m.esq(12.0);
            q.d.texto(ret(m.x, l.y + 6.0, m.l, 20.0), nome, &if sim { E14.forte() } else { E14 }, q.t.texto);
            q.d.texto(ret(m.x, l.y + 25.0, m.l, 18.0), sub, &E12, q.t.fraco);
            q.dica(&s, at);
            if s.clicou {
                acao = Some(Acao::Ver(vis));
            }
        }
        let risco = |q: &mut Quadro, d: &mut Ret| {
            let l = d.topo(9.0);
            q.d.ret(ret(l.x + 4.0, l.y + 4.0, l.l - 8.0, 1.0), q.t.divisa);
        };
        risco(q, &mut d);
        let mut l = d.topo(58.0).recuar_xy(12.0, 0.0);
        let t = l.topo(26.0);
        q.d.texto(t, t!("Size"), &E13, q.t.fraco);
        q.d.texto(t, t!("Ctrl+wheel"), &E12.direita(), q.t.apagado);
        if let Some(n) = q.deslizador(id((chave, "tam")), l.recuar_xy(-6.0, 0.0), t!("Size"), j.tam / 100.0) {
            self.mudar_jeito(|j| j.tam = n * 100.0);
        }
        risco(q, &mut d);
        let l = d.topo(40.0);
        let s = q.tocar(id((chave, "ordem")), l, Papel::Botao, t!("Sort and group"));
        let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
        q.d.caixa(l, q.t.raio(8.0), q.t.sobre.alfa(q.t.sobre.a * g));
        q.marca_foco(&s, q.t.raio(8.0));
        let m = l.recuar_xy(12.0, 0.0);
        q.d.texto(m, t!("Sort and group"), &E14, q.t.texto);
        let nome = [t!("Name"), t!("Date"), t!("Size"), t!("Type"), if a_busca(self) { t!("Folder") } else { t!("Source") }][ordem as usize];
        q.d.texto(ret(m.x, m.y, m.l - 16.0, m.a), nome, &E13.direita(), q.t.fraco);
        q.d.icone(ic::AVANCAR, ret(m.direita() - 12.0, m.y, 14.0, m.a), 11.0, q.t.fraco);
        let abrir_ordem = s.clicou.then_some(l);
        for (nome, ligada, a) in [(t!("Hidden files"), self.gosto.ocultos, Acao::Ocultos), (t!("File name extensions"), self.gosto.extensoes, Acao::Extensoes)] {
            let l = d.topo(40.0).recuar_xy(12.0, 0.0);
            q.d.texto(l, nome, &E14, q.t.texto);
            if q.chave(id((chave, nome)), l, nome, ligada) {
                // Aqui a mudança já está à vista: não precisa de aviso.
                match a {
                    Acao::Ocultos => self.mudar_gosto(|g| g.ocultos = !g.ocultos),
                    _ => self.mudar_gosto(|g| g.extensoes = !g.extensoes),
                }
            }
        }
        q.d.fim_transformar();
        for (t, vis) in [('1', Visao::Automatica), ('2', Visao::Lista), ('3', Visao::Grade)] {
            if q.tecla_crua(Tecla::de(t), Mods::CTRL) {
                acao = Some(Acao::Ver(vis));
            }
        }
        if let Some(a) = acao {
            self.fazer(q, a);
        }
        if let Some(l) = abrir_ordem {
            self.visao_aberta = None;
            self.menu_de_botao(Qual::Ordenar, l);
        } else if fora || q.tecla_crua(Tecla::ESC, Mods::NADA) {
            self.visao_aberta = None;
        }
    }
}
fn a_busca(a: &Arquivos) -> bool {
    a.a().buscando()
}
impl Arquivos {
    /// Parar com algo na mão sobre uma aba a abre, para soltar dentro dela.
    pub fn abrir_aba_pairada(&mut self, q: &mut Quadro) {
        let fora = mesa(&self.mesa).fora.as_ref().map(|f| f.em);
        let p = if self.arrastando.is_some() { q.rato() } else { fora };
        let i =
            p.filter(|_| self.abas.len() > 1).and_then(|p| self.rets_abas.iter().position(|r| r.contem(p))).filter(|i| *i != self.aba && *i < self.abas.len());
        let Some(i) = i else {
            self.pairou = None;
            return;
        };
        let n = self.abas[i].n;
        match self.pairou {
            Some((k, t)) if k == n => {
                if q.agora - t > 0.6 {
                    self.pairou = None;
                    self.trocar_aba(i);
                } else {
                    q.acordar_em(0.62 - (q.agora - t));
                }
            }
            _ => {
                self.pairou = Some((n, q.agora));
                q.acordar_em(0.62);
            }
        }
    }
}
