//! A moldura comum: navegação com busca, palco colorido que encolhe ao rolar, linhas, teclado e avisos.
use crate::{busca::Destino, pecas::*, *};
use winshell::{atalhos::Fixo, rolagem::Modo as Jeito, ui::*};

const TOPO: f32 = 52.0; // altura do palco quando a página está rolada
pub fn rolagem() -> Id {
    id("pagina")
}
fn aba(p: Pagina) -> Id {
    id(("pagina da lista", p))
}
fn campo_busca() -> Id {
    id("busca")
}
/// Linhas da página Janelas que só existem quando o winshell põe cada janela no lugar.
fn so_arrumando(linha: &str) -> bool {
    matches!(linha, "largura" | "vao" | "contorno" | "foco-mouse" | "areas-numeros" | "areas-levar")
        || linha.strip_prefix("atalho-").is_some_and(|l| Fixo::TODOS.iter().any(|f| f.da_rolagem() && f.chave().eq_ignore_ascii_case(l)))
}

impl Ajustes {
    /// Vai para uma página e, se pedida, para uma linha dela, com destaque.
    pub fn ir(&mut self, p: Pagina, linha: &str) {
        let (linha, porque) = self.no_lugar_de(p, linha);
        self.porque = porque;
        if p != self.pagina {
            self.atras.push(self.pagina);
            if self.atras.len() > 50 {
                self.atras.remove(0);
            }
            self.frente.clear();
            self.abrir_pagina(p);
        }
        let m = self.memorias.entry(p).or_default();
        m.ir = (!linha.is_empty()).then(|| id(("linha", linha)));
        m.desde = 0.0;
        if p == Pagina::Som && linha == "geral" {
            m.ir = None;
            self.som.piscar = true;
            self.rolagens.insert(p, 0.0);
            self.por_rolagem = true;
        }
    }
    /// A linha pedida pode não existir do jeito que o PC está agora. Devolve a que cuida do assunto e, se não for óbvio, por quê.
    fn no_lugar_de<'a>(&self, p: Pagina, linha: &'a str) -> (&'a str, Option<&'static str>) {
        let jeito = self.rolagem.cfg.modo;
        let em_uso = || self.d.rede.as_ref().map(|r| r.em_uso());
        match (p, linha) {
            (Pagina::Janelas, "dock-lado" | "dock-amplia" | "dock-esconde") if jeito != Jeito::Mac => ("modo", Some(t!("The Dock is part of the macOS style. Choose that style here first."))),
            (Pagina::Janelas, "largura") if jeito == Jeito::Lado => ("modo", Some(t!("Only the scrolling style has a width to choose: this one splits the whole screen."))),
            (Pagina::Janelas, l) if !jeito.arruma() && so_arrumando(l) => ("modo", Some(t!("Only the styles that place the windows for you have this. Choose one of them here first."))),
            (Pagina::Tela, "principal") if self.d.telas.as_ref().is_some_and(|t| t.len() < 2) => ("varios", None),
            (Pagina::Tela, "placa-player") if self.d.pc.as_ref().is_some_and(|p| p.placas.len() < 2) => ("placa", None),
            (Pagina::Rede, "adaptador") if self.d.rede.as_ref().is_some_and(|r| r.adaptadores.is_empty()) => ("conexao", None),
            (Pagina::Rede, "trafego") if em_uso().is_some_and(|a| a.is_none()) => ("conexao", None),
            (Pagina::Rede, "endereco") if em_uso().is_some_and(|a| a.is_none_or(|a| a.ipv4.is_empty())) => ("conexao", None),
            (Pagina::Rede, "roteador") if em_uso().is_some_and(|a| a.is_none_or(|a| a.gateway.is_empty())) => ("conexao", None),
            // Uma máquina virtual pode não ter placa de vídeo para mostrar.
            (Pagina::Pc, "video") if self.d.pc.as_ref().is_some_and(|p| p.placas.is_empty()) => ("", None),
            (Pagina::Pc, "discos") if self.d.pc.as_ref().is_some_and(|p| p.discos.is_empty()) => ("", None),
            (Pagina::Som, "mic" | "teste") if self.d.som.as_ref().is_some_and(|s| s.entrada.is_none()) => ("entrada", None),
            (Pagina::Voz, "lingua") if self.voz.cfg.pacote().0.linguas.len() < 2 => ("modelo", None),
            _ => (linha, None),
        }
    }
    pub fn abrir_pagina(&mut self, p: Pagina) {
        self.pagina = p;
        self.visitas += 1;
        self.memorias.entry(p).or_default().visita = self.visitas;
        self.por_rolagem = true;
        self.menu = None;
        self.cor.aberta = false;
    }
    pub fn visita_atual(&self) -> u32 {
        self.visitas
    }
    fn voltar(&mut self) {
        if let Some(p) = self.atras.pop() {
            self.frente.push(self.pagina);
            self.abrir_pagina(p);
        }
    }
    fn avancar(&mut self) {
        if let Some(p) = self.frente.pop() {
            self.atras.push(self.pagina);
            self.abrir_pagina(p);
        }
    }

    pub fn moldura(&mut self, q: &mut Quadro) {
        if let Some(t) = self.porque.take() {
            self.dizer(q.agora, t, None);
        }
        self.teclado(q);
        let mut r = q.area;
        let nav = r.esq(if r.l >= 900.0 { 292.0 } else { 236.0 });
        q.titulo(ret(0.0, 0.0, q.area.l, 48.0));
        self.pagina_atual(q, r);
        // O nome do programa também é título.
        q.tocar(id("nome dos ajustes"), ret(nav.x, 0.0, nav.l, 68.0), Papel::Titulo, t!("Settings"));
        self.navegacao(q, nav);
        self.foco_antes = q.foco();
        let (t, a) = match &self.recado {
            Some(r) => (Some(r.texto.clone()), r.desfazer.is_some().then_some(t!("Undo"))),
            None => (None, None),
        };
        if q.aviso(id("aviso"), t.as_deref().map(|t| (t, a))) {
            if let Some(d) = self.recado.take().and_then(|r| r.desfazer) {
                self.pedir(d);
            }
        }
        self.escolher_cor(q);
        if let Some(a) = q.menu(&mut self.menu) {
            self.pedir(a);
        }
        if let Some(p) = self.pergunta.take() {
            match q.dialogo(id("pergunta"), &p.0, &p.1, &[(p.2, Botao::Principal), (t!("Cancel"), Botao::Comum)]) {
                Some(0) => self.pedir(p.3),
                Some(_) => {}
                None => self.pergunta = Some(p),
            }
        }
        self.confirmar_tela(q);
    }

    // Página ---------------------------------------------------------------------------------------------------------
    fn pagina_atual(&mut self, q: &mut Quadro, main: Ret) {
        let p = self.pagina;
        let cheio = (main.l * 0.37).clamp(232.0, 318.0).min((q.area.a * 0.46).max(200.0));
        if self.por_rolagem {
            self.por_rolagem = false;
            q.por_rolagem(rolagem(), self.rolagens.get(&p).copied().unwrap_or(0.0));
        }
        let total = cheio + self.alturas.get(&p).copied().unwrap_or(1e5);
        let s = q.rolar(rolagem(), main, total);
        self.rolagens.insert(p, s);
        let h = (cheio - s).max(TOPO);
        // Linhas primeiro: o palco fica por cima delas.
        let janela = ret(main.x, main.y + h, main.l, main.a - h);
        let margem = if main.l < 640.0 { 26.0 } else { 40.0 };
        q.recortar(janela);
        let mut l = Linhas::novo(
            ret(main.x + margem, main.y + cheio - s + 8.0, main.l - 2.0 * margem, 0.0),
            main.y - s,
            janela,
            self.memorias.remove(&p).unwrap_or_default(),
        );
        l.contorno = self.por_teclado;
        match p {
            Pagina::Aparencia => self.linhas_aparencia(q, &mut l),
            Pagina::Barra => self.linhas_barra(q, &mut l),
            Pagina::Janelas => self.linhas_rolagem(q, &mut l),
            Pagina::Som => self.linhas_som(q, &mut l),
            Pagina::Tela => self.linhas_tela(q, &mut l),
            Pagina::Rede => self.linhas_rede(q, &mut l),
            Pagina::Partida => self.linhas_partida(q, &mut l),
            Pagina::Pc => self.linhas_pc(q, &mut l),
            Pagina::Aplicativos => self.linhas_padroes(q, &mut l),
            Pagina::Atalhos => self.linhas_atalhos(q, &mut l),
            Pagina::Voz => self.linhas_voz(q, &mut l),
            Pagina::Windows => self.linhas_janelas(q, &mut l),
        }
        q.soltar();
        let mut fim = l.y + 28.0 - (main.y + cheio - s);
        if cheio + fim > main.a {
            fim += 32.0; // a última linha pode subir acima do recado
        }
        if self.alturas.insert(p, fim).is_none_or(|a| (a - fim).abs() > 0.5) {
            q.animar();
        }
        // A linha pedida pode chegar com os dados, mas não minutos depois.
        if l.mem.ir.is_some() {
            if l.mem.desde == 0.0 {
                l.mem.desde = q.agora;
            } else if q.agora - l.mem.desde > 8.0 {
                // Nem o destaque nem o teclado saltam para ela depois.
                l.mem.focar.take_if(|f| l.mem.ir == Some(*f));
                l.mem.ir = None;
            }
        }
        self.memorias.insert(p, l.mem);
        q.barra_rolagem(rolagem(), janela);
        // Palco.
        // Já na cor do tema: a mola anda entre cores prontas.
        let c = p.cor().do_tema();
        let m = |q: &mut Quadro, k, v| q.mola(id(("palco", k)), v, FIRME);
        let cor = Cor { r: m(q, 0, c.r), g: m(q, 1, c.g), b: m(q, 2, c.b), a: 1.0 }.fixa();
        let palco = ret(main.x, main.y, main.l, h);
        q.d.ret(palco, cor);
        let tinta = c.tinta();
        // Rolando, o desenho encolhe inteiro até a metade e só então dá lugar ao nome da página.
        let meia = cheio * 0.42;
        let alfa = ((h / cheio - 0.42) / 0.22).clamp(0.0, 1.0);
        self.cheio = cheio;
        if alfa > 0.0 {
            q.recortar(palco);
            let cena = ret(main.x, main.y, main.l, h);
            let v = q.entrada(id(("cena", self.visitas)), 0.0);
            if alfa < 1.0 || v < 0.99 {
                q.d.camada(palco, 0.0, alfa * v.clamp(0.0, 1.0));
            }
            q.d.transformar(cena.meio(), 0.94 + 0.06 * v, 0.0, (0.0, 0.0));
            match p {
                Pagina::Aparencia => self.palco_aparencia(q, cena),
                Pagina::Barra => self.palco_barra(q, cena),
                Pagina::Janelas => self.palco_rolagem(q, cena),
                Pagina::Som => self.palco_som(q, cena),
                Pagina::Tela => self.palco_tela(q, cena),
                Pagina::Rede => self.palco_rede(q, cena),
                Pagina::Partida => self.palco_partida(q, cena),
                Pagina::Pc => self.palco_pc(q, cena),
                Pagina::Aplicativos => self.palco_padroes(q, cena),
                Pagina::Atalhos => self.palco_atalhos(q, cena),
                Pagina::Voz => self.palco_voz(q, cena),
                Pagina::Windows => self.palco_janelas(q, cena),
            }
            q.d.fim_transformar();
            if alfa < 1.0 || v < 0.99 {
                q.d.fim_camada();
            }
            q.soltar();
        }
        if alfa < 1.0 {
            let sobe = ((h - TOPO) / (meia - TOPO)).clamp(0.0, 1.0);
            let nome = Estilo::novo(17.0 + 17.0 * sobe).negrito();
            q.d.texto(ret(main.x + margem, main.y, main.l - margem - 150.0, h), p.nome(), &nome, tinta.alfa((1.0 - alfa * 1.7).clamp(0.0, 1.0)));
        }
        q.botoes_janela(ret(main.direita() - 129.0, main.y + 7.0, 120.0, 40.0), tinta);
    }

    // Navegação ------------------------------------------------------------------------------------------------------
    fn navegacao(&mut self, q: &mut Quadro, nav: Ret) {
        let t = q.t;
        q.d.texto(ret(nav.x + 22.0, 24.0, nav.l - 34.0, 38.0), t!("Settings"), &Estilo::novo(30.0).negrito(), t.texto);
        let campo = ret(nav.x + 16.0, 70.0, nav.l - 32.0, 42.0);
        let e = OpcoesCampo { dica: t!("What do you want to change?"), estilo: Estilo::novo(14.0), ..Default::default() };
        let r = q.campo(campo_busca(), campo, &mut self.busca, &e);
        let tem = !self.busca.texto().trim().is_empty();
        if r.mudou {
            self.escolhido = 0;
            let extras = self.extras();
            self.achados = busca::procurar(self.busca.texto(), &extras);
        }
        if tem && q.botao_icone(id("limpar busca"), campo.dir_de(38.0).centro(32.0, 32.0), ic::FECHAR, t!("Clear search"), false).clicou || r.esc {
            self.busca.por("");
            self.achados.clear();
            if r.esc && !tem {
                q.focar(aba(self.pagina));
                self.foco_meu();
            }
        }
        let rodape = ret(nav.x, nav.base() - 58.0, nav.l, 58.0);
        let meio = ret(nav.x, 126.0, nav.l, rodape.y - 126.0);
        if tem {
            if r.enter {
                self.abrir_achado(q, self.escolhido);
            }
            self.resultados(q, meio, r.foco);
        } else {
            self.paginas(q, meio);
        }
        let s = q.tocar(id("windows"), ret(nav.x + 10.0, rodape.y + 8.0, nav.l - 20.0, 40.0), Papel::Botao, t!("Open Windows Settings"));
        let g = q.liga(id("windows g"), s.sobre, FIRME);
        q.d.caixa(s.ret, t.raio(8.0), t.sobre.alfa(t.sobre.a * g));
        q.marca_foco(&s, t.raio(8.0));
        let (n, x) = (if nav.l > 260.0 { t!("Open Windows Settings") } else { t!("Windows Settings") }, nav.x + 22.0);
        let est = Estilo::novo(14.0);
        let c = t.fraco.misturar(t.texto, g);
        q.d.texto(ret(x, s.ret.y, nav.l - 40.0, 40.0), n, &est, c);
        let lx = q.d.largura(n, &est);
        q.d.icone_em(ic::ABRIR_FORA, ret(x + lx + 6.0, s.ret.y, 14.0, 40.0), 12.0, c, 2.0, 1.0);
        if s.clicou {
            self.pedir(Acao::Abrir("ms-settings:".into()));
        }
    }
    fn paginas(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        let a = (r.a / Pagina::TODAS.len() as f32).clamp(30.0, 66.0);
        let atual = self.pagina as usize as f32;
        let y = q.mola(id("aba y"), atual, FIRME);
        let chave = id("lista de paginas");
        let s = q.rolar(chave, r, a * Pagina::TODAS.len() as f32);
        // Andando pelo teclado, a página escolhida fica sempre à vista.
        if std::mem::replace(&mut self.na_lista, Some(self.pagina)) != Some(self.pagina) {
            q.mostrar_na_rolagem(chave, atual * a, a);
        }
        q.recortar(r);
        q.d.ret(ret(r.x, r.y + y * a - s, r.l, a), BRANCO);
        let curto = a < 50.0;
        for (i, p) in Pagina::TODAS.into_iter().enumerate() {
            let l = ret(r.x, r.y + i as f32 * a - s, r.l, a);
            let resumo = self.resumo(p);
            let s = q.tocar(aba(p), l, Papel::Aba, p.nome());
            q.estado(s.id, Estado::Escolhido(p == self.pagina));
            let perto = (1.0 - (y - i as f32).abs()).clamp(0.0, 1.0);
            let g = q.liga(id((s.id, "g")), s.sobre && p != self.pagina, SALTO);
            let x = l.x + 22.0 + 5.0 * g;
            if curto {
                q.d.texto(ret(x, l.y, 118.0, a), p.nome(), &Estilo::novo(16.0).forte(), t.texto.misturar(TINTA, perto));
                let (e, cabe) = (Estilo::novo(12.0), r.l - 160.0);
                let resumo = std::iter::once(resumo.as_str()).chain(resumo.split(" · ")).find(|t| q.d.largura(t, &e) <= cabe).unwrap_or_default();
                q.d.texto(ret(x + 122.0, l.y + 1.0, cabe, a), resumo, &e, t.fraco.misturar(Cor::hex(0x4a4a55), perto));
            } else {
                let m = l.meio().1;
                q.d.texto(ret(x, m - 21.0, r.l - 44.0, 23.0), p.nome(), &Estilo::novo(17.0).forte(), t.texto.misturar(TINTA, perto));
                q.d.texto(ret(x, m + 3.0, r.l - 44.0, 18.0), &resumo, &Estilo::novo(13.0), t.fraco.misturar(Cor::hex(0x4a4a55), perto));
            }
            if s.foco && self.por_teclado {
                q.d.contorno(l.recuar(4.0), t.raio(6.0), if p == self.pagina { TINTA } else { t.texto }, 2.0);
            }
            if s.apertou || s.clicou {
                self.nas_linhas = false;
                if p != self.pagina {
                    self.ir(p, "");
                }
            }
        }
        q.soltar();
        q.barra_rolagem(chave, r);
    }
    fn resultados(&mut self, q: &mut Quadro, r: Ret, foco: bool) {
        let t = q.t;
        if self.achados.is_empty() {
            q.d.texto(ret(r.x + 22.0, r.y + 14.0, r.l - 44.0, 44.0), t!("No setting with that name."), &Estilo::novo(14.0).linhas().no_topo(), t.fraco);
            return;
        }
        let chave = id("achados");
        let a = 54.0;
        let s0 = q.rolar(chave, r, self.achados.len() as f32 * a + 8.0);
        q.recortar(r);
        let achados = std::mem::take(&mut self.achados);
        let mut abrir = None;
        for (i, x) in achados.iter().enumerate() {
            let l = ret(r.x + 10.0, r.y + i as f32 * a - s0, r.l - 20.0, a - 2.0);
            if l.cruza(&r).is_none() {
                continue;
            }
            let s = q.tocar(id(("achado", i)), l, Papel::Item, &format!("{}, {}", x.nome, x.onde));
            let sel = i == self.escolhido;
            q.estado(s.id, Estado::Escolhido(sel));
            if s.sobre && q.evento().is_none() && q.rato() != self.rato_antes {
                self.escolhido = i;
            }
            let g = q.liga(id((s.id, "sel")), sel, FIRME);
            q.d.caixa(l, t.raio(8.0), BRANCO.alfa(g));
            let fora = matches!(x.destino, Destino::Windows(_));
            q.d.texto(ret(l.x + 12.0, l.y + 6.0, l.l - 40.0, 21.0), &x.nome, &Estilo::novo(15.0).forte(), t.texto.misturar(TINTA, g));
            q.d.texto(ret(l.x + 12.0, l.y + 27.0, l.l - 24.0, 18.0), &x.onde, &Estilo::novo(13.0), t.fraco.misturar(Cor::hex(0x4a4a55), g));
            if fora {
                q.d.icone_em(ic::ABRIR_FORA, l.dir_de(30.0), 14.0, t.fraco.misturar(TINTA, g), 2.0, 1.0);
            }
            if s.clicou {
                abrir = Some(i);
            }
        }
        self.achados = achados;
        q.soltar();
        q.barra_rolagem(chave, r);
        self.rato_antes = q.rato();
        let n = self.achados.len();
        if foco {
            let anda = if q.tecla_crua(Tecla::BAIXO, Mods::NADA) {
                Some((self.escolhido + 1) % n)
            } else if q.tecla_crua(Tecla::CIMA, Mods::NADA) {
                Some((self.escolhido + n - 1) % n)
            } else {
                None
            };
            if let Some(i) = anda {
                self.escolhido = i;
                q.mostrar_na_rolagem(chave, i as f32 * a, a + 6.0);
            }
        }
        if let Some(i) = abrir {
            self.abrir_achado(q, i);
        }
    }
    /// Vai até o ajuste e limpa a busca, com o teclado já na linha.
    fn abrir_achado(&mut self, q: &mut Quadro, i: usize) {
        let Some(a) = self.achados.get(i).cloned() else { return };
        match a.destino {
            Destino::Linha(p, l) => {
                self.busca.por("");
                self.achados.clear();
                self.ir(p, &l);
                if let Some(m) = self.memorias.get_mut(&p) {
                    m.focar = m.ir;
                }
                if l.is_empty() || p == Pagina::Som && l == "geral" {
                    q.focar(aba(p));
                }
                self.foco_meu();
            }
            Destino::Windows(u) => self.pedir(Acao::Abrir(u.into())),
        }
    }
    /// O que só existe neste PC e também se procura: programas da inicialização, da mesa de som, aparelhos.
    fn extras(&self) -> Vec<busca::Achado> {
        let mut v = vec![];
        let mut por = |n: &str, p: Pagina, l: String| {
            if !n.is_empty() {
                v.push(busca::Achado { nome: n.into(), onde: p.nome().into(), destino: Destino::Linha(p, l) })
            }
        };
        if let Some(e) = &self.d.partida {
            for i in &e.itens {
                por(&i.nome, Pagina::Partida, i.id.clone());
            }
        }
        if let Some(e) = &self.d.som {
            for f in e.faixas.iter().filter(|f| f.chave != som::AVISOS) {
                por(&f.nome, Pagina::Som, "geral".into());
            }
            for a in &e.saidas {
                por(&a.nome, Pagina::Som, "saida".into());
            }
            for a in &e.entradas {
                por(&a.nome, Pagina::Som, "entrada".into());
            }
        }
        if let Some(r) = &self.d.radios {
            for a in &r.aparelhos {
                por(&a.nome, Pagina::Rede, "bluetooth".into());
            }
        }
        if let Some(t) = &self.d.telas {
            for m in t {
                por(&m.nome, Pagina::Tela, if t.len() > 1 { "principal".into() } else { String::new() });
            }
        }
        v
    }
    /// O estado da página em poucas palavras. Vazio enquanto não se sabe.
    pub fn resumo(&self, p: Pagina) -> String {
        match p {
            Pagina::Aparencia => self.resumo_aparencia(),
            Pagina::Barra => self.resumo_barra(),
            Pagina::Janelas => self.resumo_rolagem(),
            Pagina::Som => self.resumo_som(),
            Pagina::Tela => self.resumo_tela(),
            Pagina::Rede => self.resumo_rede(),
            Pagina::Partida => self.resumo_partida(),
            Pagina::Pc => self.resumo_pc(),
            Pagina::Aplicativos => self.resumo_padroes(),
            Pagina::Atalhos => self.resumo_atalhos(),
            Pagina::Voz => self.resumo_voz(),
            Pagina::Windows => self.resumo_janelas(),
        }
    }

    // Teclado --------------------------------------------------------------------------------------------------------
    /// O próximo foco foi pedido por nós: não confundir com o Tab.
    fn foco_meu(&mut self) {
        self.foco_antes = 0;
        self.por_teclado = true;
    }
    fn teclado(&mut self, q: &mut Quadro) {
        if matches!(q.evento(), Some(Evento::Aperta { .. })) {
            self.por_teclado = false;
        }
        if let Some(Evento::Aperta { botao: 3, .. }) = q.evento() {
            self.voltar();
        }
        if let Some(Evento::Aperta { botao: 4, .. }) = q.evento() {
            self.avancar();
        }
        if q.em_modal() || self.menu.is_some() || self.pergunta.is_some() || self.cor.aberta || self.d.confirmar.is_some() {
            return;
        }
        self.tab_nas_linhas(q);
        if q.tecla(Tecla::de('F'), Mods::CTRL) {
            q.focar(campo_busca());
            self.busca.selecionar_tudo();
        }
        if q.tecla(Tecla::f(5), Mods::NADA) || q.tecla_crua(Tecla::f(5), Mods::NADA) {
            self.pedir(Acao::Reler);
            self.dizer(q.agora, t!("Reading again"), None);
        }
        let antes = self.pagina;
        if q.tecla_crua(Tecla::ESQ, Mods::ALT) {
            self.voltar();
        }
        if q.tecla_crua(Tecla::DIR, Mods::ALT) {
            self.avancar();
        }
        // Só as nove primeiras: depois do 9 os códigos já são de outras teclas.
        for (i, p) in Pagina::TODAS.into_iter().take(9).enumerate() {
            if q.tecla(Tecla(b'1' as u16 + i as u16), Mods::CTRL) {
                self.ir(p, "");
            }
        }
        if self.pagina != antes {
            // O que tinha o teclado ficou na outra página.
            q.focar(aba(self.pagina));
            self.foco_meu();
            return;
        }
        if q.digitando() {
            return;
        }
        if !self.busca.texto().is_empty() && q.tecla(Tecla::ESC, Mods::NADA) {
            self.busca.por("");
            self.achados.clear();
        }
        if let Some(c) = q.letra().filter(|c| c.is_alphanumeric()) {
            let t = format!("{}{c}", self.busca.texto());
            self.busca.por(&t);
            let e = self.extras();
            self.achados = busca::procurar(&t, &e);
            self.escolhido = 0;
            q.focar(campo_busca());
            self.foco_antes = 0;
            return;
        }
        let f = q.foco();
        let Some(m) = self.memorias.get(&self.pagina) else { return };
        let linha = m.linhas.iter().position(|v| v.dono(f));
        let na_lista = f == 0 || Pagina::TODAS.iter().any(|p| f == aba(*p));
        let mut vai = None;
        if let Some(i) = linha {
            if q.tecla(Tecla::BAIXO, Mods::NADA) {
                vai = (i + 1..m.linhas.len()).find(|j| m.linhas[*j].foca != 0);
                self.por_teclado = true;
            } else if q.tecla(Tecla::CIMA, Mods::NADA) {
                vai = (0..i).rev().find(|j| m.linhas[*j].foca != 0);
                self.por_teclado = true;
            }
            // Dentro de uma fileira de opções, os lados andam entre elas; na primeira, a esquerda volta para as páginas.
            else if m.linhas[i].partes > 0 {
                let k = m.linhas[i].parte(f);
                if q.tecla(Tecla::DIR, Mods::NADA) {
                    if k + 1 < m.linhas[i].partes {
                        q.focar(id((m.linhas[i].id, k + 1)));
                        self.foco_antes = 0;
                    }
                } else if q.tecla(Tecla::ESQ, Mods::NADA) {
                    q.focar(if k > 0 { id((m.linhas[i].id, k - 1)) } else { aba(self.pagina) });
                    self.foco_antes = 0;
                }
            } else if !m.linhas[i].lados && q.tecla(Tecla::ESQ, Mods::NADA) {
                q.focar(aba(self.pagina));
                self.foco_antes = 0;
            }
        } else if na_lista {
            let k = self.pagina as usize;
            if q.tecla(Tecla::BAIXO, Mods::NADA) && k + 1 < Pagina::TODAS.len() {
                self.ir(Pagina::TODAS[k + 1], "");
                q.focar(aba(self.pagina));
                self.foco_meu();
                return;
            }
            if q.tecla(Tecla::CIMA, Mods::NADA) && k > 0 {
                self.ir(Pagina::TODAS[k - 1], "");
                q.focar(aba(self.pagina));
                self.foco_meu();
                return;
            }
            if q.tecla(Tecla::DIR, Mods::NADA) {
                vai = m.linhas.iter().position(|v| v.foca != 0 && v.na_tela).or_else(|| m.linhas.iter().position(|v| v.foca != 0));
                self.por_teclado = true;
            }
        }
        if let Some(j) = vai {
            self.levar(q, j);
        }
        let passo = q.area.a * 0.6;
        let s = self.rolagens.get(&self.pagina).copied().unwrap_or(0.0);
        if q.tecla(Tecla::PGDN, Mods::NADA) {
            q.mostrar_na_rolagem(rolagem(), s + q.area.a, passo);
        }
        if q.tecla(Tecla::PGUP, Mods::NADA) {
            q.mostrar_na_rolagem(rolagem(), (s - passo).max(0.0), 0.0);
        }
        if q.tecla(Tecla::INICIO, Mods::NADA) {
            q.mostrar_na_rolagem(rolagem(), 0.0, 0.0);
        }
        if q.tecla(Tecla::FIM, Mods::NADA) {
            q.mostrar_na_rolagem(rolagem(), 1e6, 1.0);
        }
    }
    /// Leva o teclado à linha `j`, rolando antes se ela estiver escondida.
    fn levar(&mut self, q: &mut Quadro, j: usize) {
        self.foco_antes = 0;
        let primeira = j == 0;
        let Some(m) = self.memorias.get_mut(&self.pagina) else { return };
        let v = m.linhas[j];
        m.focar = Some(v.id); // o palco encolhido cobre o começo da área: sobra espaço acima
        q.mostrar_na_rolagem(rolagem(), if primeira { 0.0 } else { (v.y - 96.0).max(0.0) }, v.a + 120.0);
    }
    /// O Tab só anda no que aparece. Quando ele sai da última linha visível e ainda há outras, segue nelas.
    fn tab_nas_linhas(&mut self, q: &mut Quadro) {
        let (antes, f) = (self.foco_antes, q.foco());
        if antes == 0 || f == antes || q.evento().is_some() {
            return;
        }
        self.por_teclado = true;
        let Some(m) = self.memorias.get(&self.pagina) else { return };
        let l = &m.linhas;
        let Some(i) = l.iter().position(|v| v.dono(antes)) else { return };
        if l.iter().any(|v| v.dono(f)) {
            return;
        }
        let vai = if q.mods().shift { (0..i).rev().find(|j| l[*j].foca != 0) } else { (i + 1..l.len()).find(|j| l[*j].foca != 0) };
        if let Some(j) = vai {
            self.levar(q, j);
        }
    }
}
