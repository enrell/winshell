//! Os menus do botão direito: curtos, com o menu completo do Windows a um clique.
use super::{acoes::*, app::*, arraste::*, busca::*, enderecos::*, itens::*, lista::*, nativo, transferencia};
use std::path::{Path, PathBuf};
use winshell::ui::{ic, ItemMenu, Menu, Quadro, Ret};

type I = ItemMenu<Acao>;
#[derive(Clone, Debug, PartialEq)]
pub enum Qual {
    Itens,
    Fundo,
    Lugar(Local),
    Aba(usize),
    Mover,
    Ordenar,
    Trilha(Vec<(String, Local)>),
    Tipos,
    Quando,
    Tamanhos,
    Soltar(Vec<PathBuf>, PathBuf),
}
pub struct Aberto {
    menu: Option<Menu<Acao>>,
    qual: Qual,
    onde: Onde,
}
#[derive(Clone, Copy)]
enum Onde {
    Ponto((f32, f32)),
    Botao(Ret),
}

impl Arquivos {
    pub fn abrir_menu(&mut self, qual: Qual, em: (f32, f32)) {
        self.montar(qual, Onde::Ponto(em));
    }
    pub fn menu_de_botao(&mut self, qual: Qual, r: Ret) {
        self.montar(qual, Onde::Botao(r));
    }
    fn montar(&mut self, qual: Qual, onde: Onde) {
        let v = match &qual {
            Qual::Itens => self.dos_itens(),
            Qual::Fundo => self.do_fundo(),
            Qual::Lugar(l) => self.do_lugar(l),
            Qual::Aba(i) => self.da_aba(*i),
            Qual::Mover => self.de_mover(),
            Qual::Ordenar => {
                let mut v = self.ordens();
                let g = self.grupos();
                if !g.is_empty() {
                    v.push(I::separador());
                    v.extend(g);
                }
                v
            }
            Qual::Trilha(t) => t.iter().map(|(n, l)| I::novo(n.clone(), Acao::Ir(l.clone())).icone(ic::PASTA)).collect(),
            Qual::Tipos | Qual::Quando | Qual::Tamanhos => self.dos_filtros(&qual),
            Qual::Soltar(v, p) => vec![
                I::novo(t!("Move here"), Acao::Soltar { itens: v.clone(), para: p.clone(), mover: true }).icone(ic::RECORTAR),
                I::novo(t!("Copy here"), Acao::Soltar { itens: v.clone(), para: p.clone(), mover: false }).icone(ic::COPIAR),
            ],
        };
        if v.is_empty() {
            return;
        }
        let menu = Some(match onde {
            Onde::Ponto(p) => Menu::em(v, p),
            Onde::Botao(r) => Menu::de_botao(v, r),
        });
        self.menu = Some(Aberto { menu, qual, onde });
    }
    pub fn menu_aberto(&self) -> Option<&Qual> {
        self.menu.as_ref().map(|m| &m.qual)
    }
    pub fn menu_de_soltar(&mut self, itens: Vec<PathBuf>, para: PathBuf, em: (f32, f32)) {
        self.abrir_menu(Qual::Soltar(itens, para), em);
    }
    /// Desenha o menu aberto e faz o que foi escolhido.
    pub fn menus(&mut self, q: &mut Quadro) {
        let Some(mut m) = self.menu.take() else { return };
        let a = q.menu(&mut m.menu);
        if m.menu.is_some() {
            self.menu = Some(m);
        }
        if let Some(a) = a {
            self.fazer(q, a);
        }
    }
    /// Os programas que abrem o arquivo chegaram com o menu já aberto.
    pub fn programas_no_menu(&mut self) {
        if let Some(m) = self.menu.take_if(|m| m.qual == Qual::Itens) {
            self.montar(m.qual, m.onde);
        }
    }
    pub fn menu_pelo_teclado(&mut self, q: &mut Quadro) {
        let l = &self.a().v().lista;
        let p = l.atual();
        let r = p.and_then(|p| l.em(p)).and_then(|i| self.rets.iter().find(|r| r.0 == i.id)).map(|r| r.1);
        let (x, y) = r.map_or(q.area.meio(), |r| (r.x + 40.0f32.min(r.l / 2.0), r.meio().1));
        self.abrir_menu(if p.is_some() { Qual::Itens } else { Qual::Fundo }, (x, y));
    }

    fn dos_itens(&mut self) -> Vec<I> {
        let v = self.escolhidos();
        let l = &self.a().v().lista;
        let sel: Vec<&Item> = l.escolhidos().into_iter().filter_map(|p| l.em(p)).collect();
        let Some(um) = sel.first() else { return self.do_fundo() };
        let (so_um, buscando) = (sel.len() == 1, self.a().buscando());
        if self.a().local == Local::Lixeira && !buscando {
            return vec![
                I::novo(t!("Restore"), Acao::Restaurar).icone(ic::DESFAZER),
                I::novo(t!("Properties"), Acao::Propriedades).icone(ic::INFO).atalho("Alt+Enter"),
                I::separador(),
                I::novo(t!("Delete for good"), Acao::ExcluirDeVez).icone(ic::LIXEIRA).atalho("Del").cor(self.cor_erro),
            ];
        }
        if um.tipo == Tipo::Disco && so_um {
            return self.do_disco(um.caminho.as_deref().unwrap_or_default().to_string());
        }
        if matches!(um.tipo, Tipo::Computador | Tipo::Aparelho) {
            return vec![
                I::novo(t!("Open"), Acao::Abrir).icone(ic::PASTA).atalho("Enter"),
                I::separador(),
                I::novo(t!("More Windows options"), Acao::MaisOpcoes).icone(ic::TRES_PONTOS),
            ];
        }
        let inicio = self.a().local == Local::Inicio && !buscando;
        let pastas = sel.iter().all(|i| i.pasta);
        let mut m = vec![I::novo(t!("Open"), Acao::Abrir).icone(ic::PASTA).atalho("Enter")];
        if pastas {
            m.push(I::novo(t!("Open in new tab"), Acao::EmAba).icone(ic::MAIS).atalho("Ctrl+Enter"));
        }
        if so_um && !um.pasta {
            let mut s: Vec<I> = match self.programas.get(&nativo::terminacao(&v[0].caminho)) {
                Some(p) => p.iter().map(|p| I::novo(p.nome.clone(), Acao::AbrirCom(p.clone())).icone(ic::APPS)).collect(),
                None => {
                    nativo::programas(v[0].caminho.clone(), self.canal.clone());
                    vec![]
                }
            };
            if !s.is_empty() {
                s.push(I::separador());
            }
            s.push(I::novo(t!("Choose another program"), Acao::EscolherPrograma).icone(ic::BUSCA));
            m.push(I::com_sub(t!("Open with"), s).icone(ic::ABRIR_FORA));
        }
        if buscando || (inicio && !pastas) {
            m.push(I::novo(t!("Open its folder"), Acao::PastaDoItem).icone(ic::PASTA));
        }
        m.push(I::separador());
        m.push(I::novo(t!("Copy"), Acao::Copiar).icone(ic::COPIAR).atalho("Ctrl+C"));
        if !(inicio && pastas) {
            m.push(I::novo(t!("Cut"), Acao::Recortar).icone(ic::RECORTAR).atalho("Ctrl+X"));
            m.push(I::novo(t!("Rename"), Acao::Renomear).icone(ic::EDITAR).atalho("F2"));
            if !inicio {
                if sel.iter().all(|i| i.nome.to_lowercase().ends_with(".zip") && !i.pasta) {
                    m.push(I::novo(t!("Extract here"), Acao::Extrair).icone(ic::ZIP));
                } else {
                    m.push(I::novo(t!("Compress"), Acao::Compactar).icone(ic::ZIP));
                }
            }
        }
        let fixada = so_um && um.pasta && self.fixadas.iter().any(|f| mesmo(f, &v[0].caminho));
        if fixada {
            m.push(I::novo(t!("Unpin"), Acao::Desafixar(v[0].caminho.clone())).icone(super::pecas::DESFIXAR));
        } else if pastas && !v.iter().all(|i| conhecida(&i.caminho).is_some()) {
            m.push(I::novo(t!("Pin to sidebar"), Acao::Fixar).icone(ic::FIXAR));
        }
        m.push(I::separador());
        let mut s = vec![I::novo(t!("Copy path"), Acao::CopiarCaminho).icone(ic::COPIAR).atalho("Ctrl+Shift+C")];
        if !inicio {
            s.push(I::novo(t!("Create shortcut"), Acao::CriarAtalho).icone(ic::ABRIR_FORA));
        }
        if so_um && um.pasta {
            s.push(I::novo(t!("Open in new window"), Acao::EmJanela).icone(ic::MAXIMIZAR).atalho("Shift+Enter"));
            s.push(I::novo(t!("Open terminal here"), Acao::Terminal).icone(super::pecas::TERMINAL));
        }
        s.push(I::novo(t!("Properties"), Acao::Propriedades).icone(ic::INFO).atalho("Alt+Enter"));
        m.push(I::com_sub(t!("More"), s).icone(ic::MAIS));
        m.push(I::novo(t!("More Windows options"), Acao::MaisOpcoes).icone(ic::TRES_PONTOS));
        if !(inicio && pastas) {
            m.push(I::novo(t!("Delete"), Acao::Excluir).icone(ic::LIXEIRA).atalho("Del").cor(self.cor_erro));
        }
        m
    }
    fn do_disco(&self, raiz: String) -> Vec<I> {
        let l = Local::Pasta(raiz.clone().into());
        let d = self.discos.iter().find(|d| d.raiz == raiz);
        let mut m =
            vec![I::novo(t!("Open"), Acao::Ir(l.clone())).icone(ic::PASTA), I::novo(t!("Open in new tab"), Acao::IrEmAba(l)).icone(ic::MAIS), I::separador()];
        if d.is_some_and(|d| d.solto) {
            m.push(I::novo(t!("Eject"), Acao::Ejetar(raiz.clone())).icone(super::pecas::EJETAR));
        }
        if d.is_some_and(|d| d.total > 0 && d.tipo != TipoDisco::Rede) && !self.medindo(&raiz) {
            m.push(I::novo(if self.usos.contains_key(&raiz) { t!("Measure again") } else { t!("See what takes space") }, Acao::Medir(raiz.clone())).icone(ic::ATUALIZAR));
        }
        m.push(I::novo(t!("Open terminal here"), Acao::TerminalEm(raiz.clone().into())).icone(super::pecas::TERMINAL));
        m.push(I::novo(t!("Properties"), Acao::PropriedadesDe(raiz.into())).icone(ic::INFO));
        m
    }
    fn do_lugar(&self, l: &Local) -> Vec<I> {
        if let Some(p) = l.pasta() {
            let r = p.to_string_lossy().into_owned();
            if self.discos.iter().any(|d| d.raiz == r) {
                return self.do_disco(r);
            }
        }
        let mut m = vec![
            I::novo(t!("Open"), Acao::Ir(l.clone())).icone(ic::PASTA),
            I::novo(t!("Open in new tab"), Acao::IrEmAba(l.clone())).icone(ic::MAIS),
            I::novo(t!("Open in new window"), Acao::IrEmJanela(l.clone())).icone(ic::MAXIMIZAR),
        ];
        if *l == Local::Lixeira {
            m.push(I::separador());
            m.push(I::novo(t!("Empty the Recycle Bin"), Acao::Esvaziar).icone(ic::LIXEIRA).cor(self.cor_erro).apagado(self.lixeira.is_some_and(|l| l.0 == 0)));
        }
        if let Some(p) = l.pasta() {
            m.push(I::separador());
            if self.fixadas.iter().any(|f| mesmo(f, p)) {
                m.push(I::novo(t!("Unpin"), Acao::Desafixar(p.into())).icone(super::pecas::DESFIXAR));
            } else if conhecida(p).is_none() {
                m.push(I::novo(t!("Pin to sidebar"), Acao::FixarPasta(p.into())).icone(ic::FIXAR));
            }
            m.push(I::novo(t!("Open terminal here"), Acao::TerminalEm(p.into())).icone(super::pecas::TERMINAL));
            m.push(I::novo(t!("Properties"), Acao::PropriedadesDe(p.into())).icone(ic::INFO));
        }
        m
    }
    fn da_aba(&self, i: usize) -> Vec<I> {
        vec![
            I::novo(t!("Duplicate"), Acao::DuplicarAba(i)).icone(ic::COPIAR),
            I::novo(t!("Reopen the last closed one"), Acao::ReabrirAba).icone(ic::DESFAZER).atalho("Ctrl+Shift+T").apagado(self.fechadas.is_empty()),
            I::separador(),
            I::novo(t!("Close the others"), Acao::FecharOutras(i)).icone(ic::MENOS).apagado(self.abas.len() < 2),
            I::novo(t!("Close"), Acao::FecharAba(i)).icone(ic::FECHAR).atalho("Ctrl+W"),
        ]
    }
    fn ordens(&self) -> Vec<I> {
        let (o, d) = self.a().ordem();
        let forma = self.a().forma();
        let mut v: Vec<I> = [
            (Ordem::Nome, t!("Name"), true),
            (Ordem::Data, if forma == Forma::Lixeira { t!("Deleted on") } else { t!("Date") }, true),
            (Ordem::Tamanho, t!("Size"), true),
            (Ordem::Tipo, t!("Type"), true),
            (Ordem::Origem, if self.a().buscando() { t!("Folder") } else { t!("Source") }, matches!(forma, Forma::Datas | Forma::Lixeira) || self.a().buscando()),
        ]
        .into_iter()
        .filter(|x| x.2)
        .map(|(x, n, _)| I::novo(n, Acao::Ordenar(x)).marcado(x == o))
        .collect();
        v.push(I::separador());
        let (a, b) = match o {
            Ordem::Data => (t!("Oldest first"), t!("Newest first")),
            Ordem::Tamanho => (t!("Smallest first"), t!("Largest first")),
            _ => (t!("A to Z"), t!("Z to A")),
        };
        v.push(I::novo(a, Acao::Sentido(false)).marcado(!d));
        v.push(I::novo(b, Acao::Sentido(true)).marcado(d));
        v
    }
    /// Só os que mudam algo no que está à vista.
    fn grupos(&self) -> Vec<I> {
        let forma = self.a().forma();
        let valem = match forma {
            Forma::Album | Forma::Videos | Forma::Discos | Forma::Inicio => 0,
            Forma::Fotos => 2,
            _ => 4,
        };
        let atual = match self.a().jeito.agrupar {
            None if matches!(forma, Forma::Datas | Forma::Fotos) => Agrupar::Data,
            Some(Agrupar::Tipo | Agrupar::Tamanho) if forma == Forma::Fotos => Agrupar::Nada,
            a => a.unwrap_or(Agrupar::Nada),
        };
        [(Agrupar::Nada, t!("No groups")), (Agrupar::Data, t!("Group by date")), (Agrupar::Tipo, t!("Group by type")), (Agrupar::Tamanho, t!("Group by size"))]
            .into_iter()
            .take(valem)
            .map(|(g, n)| I::novo(n, Acao::Agrupar(g)).marcado(g == atual))
            .collect()
    }
    fn do_fundo(&self) -> Vec<I> {
        let l = &self.a().local;
        let pasta = l.pasta().is_some() && !self.a().buscando();
        let mut m = vec![];
        if pasta {
            m.push(I::novo(t!("New folder"), Acao::NovaPasta).icone(ic::PASTA).atalho("Ctrl+Shift+N"));
            m.push(I::novo(t!("New text file"), Acao::NovoTexto).icone(ic::DOCUMENTO));
            m.push(I::separador());
            let tem = transferencia::tem_arquivos();
            m.push(I::novo(t!("Paste"), Acao::Colar).icone(ic::COLAR).atalho("Ctrl+V").apagado(!tem));
            if tem {
                m.push(I::novo(t!("Paste shortcut"), Acao::ColarAtalho).icone(ic::ABRIR_FORA));
            }
        }
        if *l == Local::Lixeira {
            m.push(I::novo(t!("Empty the Recycle Bin"), Acao::Esvaziar).icone(ic::LIXEIRA).cor(self.cor_erro).apagado(self.a().vista.lista.vazia()));
        }
        if !matches!(l, Local::Inicio | Local::Computador) {
            if !m.is_empty() {
                m.push(I::separador());
            }
            m.push(I::com_sub(t!("Sort by"), self.ordens()).icone(ic::ORDENAR));
            let g = self.grupos();
            if !g.is_empty() {
                m.push(I::com_sub(t!("Group"), g).icone(ic::LISTA));
            }
        }
        m.push(I::novo(t!("Show hidden files"), Acao::Ocultos).atalho("Ctrl+H").marcado(self.gosto.ocultos));
        m.push(I::novo(t!("Show extensions"), Acao::Extensoes).atalho("Ctrl+Shift+H").marcado(self.gosto.extensoes));
        m.push(I::separador());
        m.push(I::novo(t!("Refresh"), Acao::Atualizar).icone(ic::ATUALIZAR).atalho("F5"));
        if pasta {
            m.push(I::novo(t!("Open terminal here"), Acao::Terminal).icone(super::pecas::TERMINAL));
        }
        m.push(I::novo(t!("Open in Windows Explorer"), Acao::NoExplorer).icone(ic::ABRIR_FORA).apagado(*l == Local::Inicio));
        if pasta {
            m.push(I::novo(t!("Properties"), Acao::Propriedades).icone(ic::INFO).atalho("Alt+Enter"));
            m.push(I::novo(t!("More Windows options"), Acao::MaisOpcoes).icone(ic::TRES_PONTOS));
        }
        m
    }
    /// Para onde mover: abas abertas, pastas de sempre e fixadas, sem repetir nem oferecer a atual.
    fn de_mover(&self) -> Vec<I> {
        let base = self.base();
        let mut vistos: Vec<PathBuf> = vec![base];
        let mut m = vec![];
        let abas = self.abas.iter().filter_map(|a| a.local.pasta().map(Path::to_path_buf));
        for p in abas.chain(conhecidas().iter().map(|c| c.caminho.clone())).chain(self.fixadas.iter().cloned()) {
            if m.len() < 14 && !vistos.iter().any(|v| mesmo(v, &p)) {
                let c = conhecida(&p);
                m.push(I::novo(Local::Pasta(p.clone()).nome(), Acao::Levar { para: p.clone(), mover: true }).icone(c.map_or(ic::PASTA, |c| c.icone)));
                vistos.push(p);
            }
        }
        if !m.is_empty() {
            m.push(I::separador());
        }
        m.push(I::novo(t!("Choose the folder…"), Acao::EscolherDestino { mover: true }).icone(ic::BUSCA));
        m.push(I::novo(t!("Copy to another folder…"), Acao::EscolherDestino { mover: false }).icone(ic::COPIAR));
        m
    }
    fn dos_filtros(&self, q: &Qual) -> Vec<I> {
        let f = self.a().busca.as_ref().map(|b| b.filtros).unwrap_or_default();
        match q {
            Qual::Tipos => TIPOS.iter().map(|(t, n)| I::novo(t!(*n), Acao::FiltrarTipo(*t)).marcado(*t == f.tipo)).collect(),
            Qual::Quando => QUANDO.iter().map(|(t, n)| I::novo(t!(*n), Acao::FiltrarQuando(*t)).marcado(*t == f.quando)).collect(),
            _ => TAMANHOS.iter().map(|(t, n)| I::novo(t!(*n), Acao::FiltrarTamanho(*t)).marcado(*t == f.tamanho)).collect(),
        }
    }
}
pub const TIPOS: [(Tipos, &str); 7] = [
    (Tipos::Todos, marca!("Any type")),
    (Tipos::Pastas, marca!("Folders")),
    (Tipos::Documentos, marca!("Documents")),
    (Tipos::Imagens, marca!("Images")),
    (Tipos::Musicas, marca!("Music")),
    (Tipos::Videos, marca!("Videos")),
    (Tipos::Compactados, marca!("Archives")),
];
pub const QUANDO: [(Quando, &str); 5] =
    [(Quando::Sempre, marca!("Any date")), (Quando::Hoje, marca!("Today")), (Quando::Semana, marca!("Last 7 days")), (Quando::Mes, marca!("Last month")), (Quando::Ano, marca!("Last year"))];
pub const TAMANHOS: [(Tamanhos, &str); 4] =
    [(Tamanhos::Todos, marca!("Any size")), (Tamanhos::Pequenos, marca!("Under 1 MB")), (Tamanhos::Medios, marca!("1 to 100 MB")), (Tamanhos::Grandes, marca!("Over 100 MB"))];
/// Usado só para o compilador lembrar que o arraste e o menu falam a mesma língua.
pub fn nome_do_efeito(e: Efeito) -> &'static str {
    match e {
        Efeito::Nada => "",
        Efeito::Mover => t!("Move to"),
        Efeito::Copiar => t!("Copy to"),
    }
}
