//! Tudo que você pode pedir, em um lugar só: menus, atalhos, botões e o arrastar passam por aqui.
use super::{app::*, arraste, busca, enderecos::*, fundo::*, itens::*, lista::*, nativo, operacoes::*, previa::tem_previa, som, transferencia};
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{System::Com::*, UI::Shell::*},
};
use winshell::ui::{Campo, Mods, Quadro};

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Abrir,
    EmAba,
    EmJanela,
    AbrirCom(nativo::Programa),
    EscolherPrograma,
    PastaDoItem,
    NoExplorer,
    Copiar,
    Recortar,
    Colar,
    ColarAtalho,
    CopiarCaminho,
    Renomear,
    NovaPasta,
    NovoTexto,
    Compactar,
    Extrair,
    CriarAtalho,
    Excluir,
    ExcluirDeVez,
    Restaurar,
    Esvaziar,
    Propriedades,
    PropriedadesDe(PathBuf),
    Terminal,
    TerminalEm(PathBuf),
    MaisOpcoes,
    Fixar,
    FixarPasta(PathBuf),
    Desafixar(PathBuf),
    Tudo,
    Atualizar,
    Ordenar(Ordem),
    Sentido(bool),
    Agrupar(Agrupar),
    Ver(Visao),
    Ocultos,
    Extensoes,
    Painel,
    Ir(Local),
    IrEmAba(Local),
    IrEmJanela(Local),
    FecharAba(usize),
    FecharOutras(usize),
    DuplicarAba(usize),
    ReabrirAba,
    Levar { para: PathBuf, mover: bool },
    EscolherDestino { mover: bool },
    Soltar { itens: Vec<PathBuf>, para: PathBuf, mover: bool },
    Ejetar(String),
    Medir(String),
    FiltrarTipo(busca::Tipos),
    FiltrarQuando(busca::Quando),
    FiltrarTamanho(busca::Tamanhos),
    Rapida,
}

impl Arquivos {
    pub fn fazer(&mut self, q: &mut Quadro, a: Acao) {
        let lixo = self.a().local == Local::Lixeira && !self.a().buscando();
        match a {
            Acao::Abrir => self.abrir_escolhidos(false),
            Acao::EmAba => self.abrir_escolhidos(true),
            Acao::EmJanela => {
                for l in self.pastas_escolhidas() {
                    self.abrir_janela(&l);
                }
            }
            Acao::AbrirCom(p) => nativo::abrir_com(self.escolhidos(), p, self.canal.clone()),
            Acao::EscolherPrograma => {
                if let Some(i) = self.escolhidos().into_iter().next() {
                    q.depois("abrir com", move |p| {
                        let _ = nativo::escolher_programa(p.h, &i.caminho);
                    });
                }
            }
            Acao::PastaDoItem => {
                if let Some(i) = self.escolhidos().into_iter().next() {
                    if let Some(p) = i.caminho.parent() {
                        self.ir(Local::Pasta(p.into()));
                        self.am().vista.escolher = vec![i.nome];
                    }
                }
            }
            Acao::NoExplorer => {
                let l = self.a().local.endereco();
                let l = if self.a().local.pasta().is_some() { l } else { endereco_do_shell(&self.a().local) };
                if transferencia::em_teste() {
                    return;
                }
                if let Err(e) = nativo::no_explorer(&l) {
                    self.avisar(texto_do_erro(&e));
                }
            }
            Acao::Copiar | Acao::Recortar => {
                let v = self.escolhidos();
                if v.is_empty() || (lixo && a == Acao::Recortar) {
                    return;
                }
                match transferencia::copiar(&v, a == Acao::Recortar) {
                    Ok(()) if a == Acao::Recortar => self.recorte = (transferencia::numero(), v.into_iter().map(|i| i.caminho).collect()),
                    Ok(()) => self.recorte = Default::default(),
                    Err(e) => self.avisar(tf!("Couldn't copy: {}"; texto_do_erro(&e).to_lowercase())),
                }
            }
            Acao::Colar => self.colar(),
            Acao::ColarAtalho => {
                let (Some((v, _)), Some(p)) = (transferencia::ler(), self.a().local.pasta().map(Path::to_path_buf)) else { return };
                self.atalhos(v.iter().map(|p| Alvo::de(p)).collect(), &p);
            }
            Acao::CopiarCaminho => {
                let v = self.escolhidos();
                let t = if v.is_empty() { self.a().local.endereco() } else { v.iter().map(|i| i.caminho.to_string_lossy()).collect::<Vec<_>>().join("\r\n") };
                if !transferencia::em_teste() {
                    winshell::ui::janela::copiar(&t);
                }
                self.avisar(if v.len() > 1 { t!("Paths copied") } else { t!("Path copied") });
            }
            Acao::Renomear => self.renomear(),
            Acao::NovaPasta => self.criar(t!("New folder"), true),
            Acao::NovoTexto => self.criar(t!("New text.txt"), false),
            Acao::Compactar => {
                let v = self.escolhidos();
                let (Some(i), Some(onde)) = (v.first(), self.pasta_para_criar()) else { return };
                let base = if v.len() == 1 { i.nome[..if i.pasta { i.nome.len() } else { tamanho_base(&i.nome) }].to_string() } else { self.a().local.nome() };
                let zip = onde.join(nome_livre(&onde, &format!("{}.zip", base.replace([':', '\\', '/'], "")), false));
                self.operar(Pedido::Compactar { itens: v, zip }, Feito::Compactou);
            }
            Acao::Extrair => {
                for i in self.escolhidos().into_iter().filter(|i| i.nome.to_lowercase().ends_with(".zip")) {
                    let Some(onde) = i.caminho.parent() else { continue };
                    let para = onde.join(nome_livre(onde, &i.nome[..i.nome.len() - 4], true));
                    self.operar(Pedido::Extrair { zip: i.caminho.clone(), para }, Feito::Extraiu);
                }
            }
            Acao::CriarAtalho => {
                if let Some(p) = self.pasta_para_criar() {
                    self.atalhos(self.escolhidos(), &p);
                }
            }
            Acao::Excluir if lixo => self.fazer(q, Acao::ExcluirDeVez),
            Acao::Excluir => {
                let v = self.excluiveis();
                if !v.is_empty() {
                    self.operar(Pedido::Excluir { itens: v, de_vez: false }, Feito::Excluiu);
                }
            }
            Acao::ExcluirDeVez => {
                let v = self.excluiveis();
                if !v.is_empty() {
                    self.dialogo = Some(Dialogo::Excluir(v));
                }
            }
            Acao::Restaurar => self.restaurar(),
            Acao::Esvaziar => {
                let l = &self.a().vista.lista;
                let (n, t) = if lixo { (l.itens.len(), l.itens.iter().map(|i| i.tam).sum()) } else { self.lixeira.map_or((0, 0), |l| (l.0 as usize, l.1)) };
                if n > 0 {
                    self.dialogo = Some(Dialogo::Esvaziar(n, t));
                }
            }
            Acao::Propriedades => {
                let mut v = self.escolhidos();
                if v.is_empty() {
                    let l = &self.a().local;
                    v.push(match l.pasta() {
                        Some(p) => Alvo::de(p),
                        None => Alvo { caminho: endereco_do_shell(l).into(), nome: l.nome(), pasta: true, tam: 0, pidl: None },
                    });
                }
                self.propriedades(q, v);
            }
            Acao::PropriedadesDe(p) => self.propriedades(q, vec![Alvo::de(&p)]),
            Acao::Terminal => {
                let p = match &self.escolhidos()[..] {
                    [i] if i.pasta => Some(i.caminho.clone()),
                    _ => self.a().local.pasta().map(Path::to_path_buf),
                };
                if let Some(p) = p {
                    self.fazer(q, Acao::TerminalEm(p));
                }
            }
            Acao::TerminalEm(p) => q.depois("terminal", move |_| {
                let _ = nativo::terminal(&p);
            }),
            Acao::MaisOpcoes => self.mais_opcoes(q),
            Acao::Fixar => {
                let v = self.pastas_escolhidas();
                let v = if v.is_empty() { vec![self.a().local.clone()] } else { v };
                for p in v.iter().filter_map(|l| l.pasta()) {
                    self.fixar(p, None);
                }
            }
            Acao::FixarPasta(p) => self.fixar(&p, None),
            Acao::Desafixar(p) => self.desafixar(&p),
            Acao::Tudo => self.am().vm().lista.todos(),
            Acao::Atualizar => self.atualizar(),
            Acao::Ordenar(o) => {
                // Data e tamanho começam do maior; o resto, do começo do alfabeto.
                let d = matches!(o, Ordem::Data | Ordem::Tamanho);
                self.mudar_jeito(|j| j.ordem = Some((o, d)));
            }
            Acao::Sentido(d) => {
                let o = self.a().ordem().0;
                self.mudar_jeito(|j| j.ordem = Some((o, d)));
            }
            Acao::Agrupar(a) => self.mudar_jeito(|j| j.agrupar = Some(a)),
            Acao::Ver(v) => self.mudar_jeito(|j| j.visao = v),
            Acao::Ocultos => {
                self.mudar_gosto(|g| g.ocultos = !g.ocultos);
                let t = if self.gosto.ocultos { t!("Showing hidden files") } else { t!("Hidden files are out of sight") };
                self.avisar(t);
            }
            Acao::Extensoes => self.mudar_gosto(|g| g.extensoes = !g.extensoes),
            Acao::Painel => self.mudar_gosto(|g| g.painel = !g.painel),
            Acao::Ir(l) => self.ir(l),
            Acao::IrEmAba(l) => self.nova_aba(l, true),
            Acao::IrEmJanela(l) => self.abrir_janela(&l),
            Acao::FecharAba(i) => {
                if !self.fechar_aba(i) {
                    q.punho.fechar();
                }
            }
            Acao::FecharOutras(i) => {
                for k in (0..self.abas.len()).rev().filter(|k| *k != i) {
                    self.fechar_aba(k);
                }
            }
            Acao::DuplicarAba(i) => {
                if let Some(a) = self.abas.get(i) {
                    self.nova_aba(a.local.clone(), true);
                }
            }
            Acao::ReabrirAba => {
                if let Some(l) = self.fechadas.pop() {
                    self.nova_aba(l, true);
                }
            }
            Acao::Levar { para, mover } => self.levar(self.escolhidos(), para, mover),
            Acao::EscolherDestino { mover } => {
                let v = self.escolhidos();
                let c = self.canal.clone();
                q.depois("escolher pasta", move |p| {
                    if let Some(para) = escolher_pasta(p, if mover { t!("Move to") } else { t!("Copy to") }) {
                        let itens = v.into_iter().map(|a| a.caminho).collect();
                        let lugar = arraste::Lugar::Pasta(para);
                        c.mandar(Novidade::Solto(arraste::Solto { itens, lugar, mover, perguntar: false, em: (0.0, 0.0) }));
                    }
                });
            }
            Acao::Soltar { itens, para, mover } => self.levar(itens.iter().map(|p| Alvo::de(p)).collect(), para, mover),
            Acao::Ejetar(r) => {
                let nome = self.discos.iter().find(|d| d.raiz == r).map_or(r.clone(), |d| d.nome.clone());
                // Ninguém ejeta um disco com uma pasta dele aberta aqui.
                for i in 0..self.abas.len() {
                    if self.abas[i].local.pasta().is_some_and(|p| dentro(Path::new(&r), p)) {
                        let volta = std::mem::replace(&mut self.aba, i);
                        self.ir(Local::Computador);
                        self.aba = volta;
                    }
                }
                self.avisar(tf!("Ejecting {nome}…", nome));
                nativo::ejetar(r, nome, self.canal.clone());
            }
            Acao::Medir(r) => self.medir(&r),
            Acao::FiltrarTipo(t) => self.filtrar(|f| f.tipo = t),
            Acao::FiltrarQuando(t) => self.filtrar(|f| f.quando = t),
            Acao::FiltrarTamanho(t) => self.filtrar(|f| f.tamanho = t),
            Acao::Rapida => {
                let l = &self.a().v().lista;
                match l.atual().and_then(|p| l.em(p)).map(tem_previa) {
                    Some(true) => self.rapida = true,
                    Some(false) => self.avisar(t!("Quick look only shows images")),
                    None => {}
                }
            }
        }
    }
    fn filtrar(&mut self, f: impl FnOnce(&mut busca::Filtros)) {
        if let Some(b) = &mut self.am().busca {
            f(&mut b.filtros);
        }
        self.buscar(false);
    }
    fn pasta_para_criar(&self) -> Option<PathBuf> {
        if self.a().buscando() {
            return self.escolhidos().first().and_then(|i| i.caminho.parent().map(Path::to_path_buf));
        }
        self.a().local.pasta().map(Path::to_path_buf)
    }
    /// Discos, atalhos do Início e celulares não são coisas de excluir.
    fn excluiveis(&self) -> Vec<Alvo> {
        let l = &self.a().v().lista;
        let inicio = self.a().local == Local::Inicio && !self.a().buscando();
        let pode = |i: &Item| !matches!(i.tipo, Tipo::Disco | Tipo::Computador | Tipo::Aparelho) && !(inicio && i.pasta);
        l.escolhidos().into_iter().filter_map(|p| l.em(p)).filter(|i| pode(i)).map(|i| self.alvo(i)).collect()
    }
    fn pastas_escolhidas(&self) -> Vec<Local> {
        self.escolhidos().into_iter().filter(|i| i.pasta).map(|i| self.local_de(&i)).collect()
    }
    pub fn local_de(&self, i: &Alvo) -> Local {
        if i.caminho.is_absolute() && !i.caminho.to_string_lossy().starts_with("::") {
            return Local::Pasta(i.caminho.clone());
        }
        Local::Casca { nome: i.nome.clone(), endereco: i.caminho.to_string_lossy().into_owned() }
    }
    fn abrir_escolhidos(&mut self, em_aba: bool) {
        let v = self.escolhidos();
        if self.a().local == Local::Lixeira && !self.a().buscando() {
            // O que está na Lixeira precisa ser restaurado antes; aqui só dá para ver as informações.
            return self.avisar(t!("Restore it to open it"));
        }
        let (pastas, arquivos): (Vec<_>, Vec<_>) = v.into_iter().partition(|i| i.pasta);
        if arquivos.is_empty() && pastas.len() == 1 && !em_aba {
            let l = self.local_de(&pastas[0]);
            return self.ir(l);
        }
        for p in pastas.iter().take(20) {
            let l = self.local_de(p);
            self.nova_aba(l, false);
        }
        // Atalhos para pastas abrem aqui mesmo.
        let mut resto = vec![];
        for a in arquivos {
            if a.nome.to_lowercase().ends_with(".lnk") {
                if let Some(p) = super::listar::alvo_do_atalho(&a.caminho).filter(|p| !p.to_string_lossy().starts_with(r"\\") && p.is_dir()) {
                    self.nova_aba(Local::Pasta(p), pastas.is_empty());
                    continue;
                }
            }
            resto.push(a);
        }
        if transferencia::em_teste() || resto.is_empty() {
            return;
        }
        if resto.len() > 15 {
            return self.avisar(t!("Choose up to 15 files to open at once"));
        }
        nativo::abrir(resto, self.punho.h.0 as isize, self.canal.clone());
    }
    fn atalhos(&mut self, v: Vec<Alvo>, p: &Path) {
        match nativo::atalhos(&v, p) {
            Ok(c) => {
                self.voltas.push(c.iter().cloned().map(Volta::Tirar).collect());
                self.am().vista.escolher = c.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
            }
            Err(e) => self.avisar(tf!("Couldn't create the shortcut: {}"; texto_do_erro(&e).to_lowercase())),
        }
    }
    fn criar(&mut self, nome: &str, pasta: bool) {
        match self.a().local.pasta().map(Path::to_path_buf) {
            Some(em) => {
                self.fechar_busca();
                self.operar(Pedido::Criar { em, nome: nome.into(), pasta }, Feito::Criou);
            }
            None => self.avisar(t!("Open a folder to create something in it")),
        }
    }
    fn renomear(&mut self) {
        if self.a().local == Local::Lixeira && !self.a().buscando() {
            return;
        }
        let v = self.excluiveis();
        if v.len() > 1 {
            let base = self.base();
            let l = &self.a().v().lista;
            let criado = |a: &Alvo| l.itens.iter().find(|i| i.sel && i.onde(&base) == a.caminho).map_or(0, |i| i.criado);
            let itens: Vec<_> = v.iter().map(|a| (a.clone(), criado(a))).collect();
            let n = &v[0].nome;
            let mut campo = Campo::novo(&n[..if v[0].pasta { n.len() } else { tamanho_base(n) }]);
            campo.selecionar_tudo();
            self.dialogo = Some(Dialogo::Renomear { itens, campo, focou: false });
            return;
        }
        let l = &self.a().v().lista;
        let Some(p) = l.escolhidos().first().copied() else { return };
        self.renomear_em(p);
    }
    pub fn renomear_em(&mut self, pos: usize) {
        let v = self.am().vm();
        let Some(i) = v.lista.em(pos) else { return };
        if matches!(i.tipo, Tipo::Disco | Tipo::Computador | Tipo::Aparelho) {
            return;
        }
        // Com as extensões escondidas, mexer nelas sem ver seria uma armadilha: o campo mostra tudo.
        let mut campo = Campo::novo(&i.nome);
        campo.selecionar_ate(if i.pasta { i.nome.len() } else { tamanho_base(&i.nome) });
        let id = i.id;
        v.mostrar = true;
        v.lista.so(pos);
        self.renomeando = Some(Renomeando { id, campo, focou: false, erro: None });
    }
    /// Devolve `false` se o nome não serve: o campo continua aberto, dizendo por quê.
    pub fn confirmar_nome(&mut self) -> bool {
        let Some(mut r) = self.renomeando.take() else { return true };
        let novo = r.campo.texto().trim().trim_end_matches('.').to_string();
        let base = self.base();
        let Some(i) = self.a().v().lista.itens.iter().find(|i| i.id == r.id) else { return true };
        if novo.is_empty() || novo == i.nome {
            return true;
        }
        let de = i.onde(&base);
        let igual = |x: &Item| x.id != r.id && x.nome.to_lowercase() == novo.to_lowercase() && x.onde(&base).parent() == de.parent();
        let erro = nome_invalido(&novo).or_else(|| self.a().v().lista.itens.iter().any(igual).then_some(t!("Something here already has that name")));
        if erro.is_some() {
            r.erro = erro;
            self.renomeando = Some(r);
            return false;
        }
        let alvo = self.alvo(i);
        // O nome muda na tela já; se o Windows recusar, a lista volta ao que é.
        let v = self.am().vm();
        v.escolher = vec![novo.clone()];
        self.operar(Pedido::Renomear(vec![(alvo, novo)]), Feito::Renomeou);
        true
    }
    fn restaurar(&mut self) {
        let l = &self.a().vista.lista;
        let v: Vec<(Alvo, PathBuf)> = l
            .escolhidos()
            .into_iter()
            .filter_map(|p| l.em(p))
            .filter(|i| !i.ex().de.is_empty())
            .map(|i| (self.alvo(i), Path::new(&i.ex().de).join(&i.nome)))
            .collect();
        if v.is_empty() {
            return self.avisar(t!("Windows doesn't know where this came from"));
        }
        self.operar(Pedido::Restaurar(v), Feito::Restaurou);
    }
    pub fn desfazer(&mut self) {
        match self.voltas.pop() {
            Some(v) => self.operar(Pedido::Desfazer(v), Feito::Desfez),
            None => self.avisar(t!("Nothing to undo")),
        }
    }
    fn colar(&mut self) {
        let Some(para) = self.a().local.pasta().map(Path::to_path_buf) else { return self.avisar(t!("Open a folder to paste into it")) };
        let Some((v, mover)) = transferencia::ler() else {
            // Anexos e fotos de celular: o próprio Windows sabe trazer.
            if let Some(d) = transferencia::objeto_copiado() {
                if let Err(e) = transferencia::soltar_na_pasta(&d, &para) {
                    self.avisar(texto_do_erro(&e));
                }
            }
            return;
        };
        self.levar(v.iter().map(|p| Alvo::de(p)).collect(), para, mover);
        if mover {
            transferencia::esvaziar();
            self.recorte = Default::default();
        }
    }
    pub fn levar(&mut self, itens: Vec<Alvo>, para: PathBuf, mover: bool) {
        // Mover para onde já está não faz nada.
        if itens.is_empty() || (mover && itens.iter().all(|i| i.caminho.parent().is_some_and(|p| mesmo(p, &para)))) {
            return;
        }
        self.operar(Pedido::Levar { itens, para, mover, conflito: None }, if mover { Feito::Moveu } else { Feito::Copiou });
    }
    fn propriedades(&mut self, q: &mut Quadro, v: Vec<Alvo>) {
        let c = self.canal.clone();
        q.depois("propriedades", move |p| {
            if let Err(e) = nativo::propriedades(p, &v) {
                c.mandar(Novidade::Aviso(texto_do_erro(&e)));
            }
        });
    }
    fn mais_opcoes(&mut self, q: &mut Quadro) {
        let (v, p, c) = (self.escolhidos(), self.a().local.pasta().map(Path::to_path_buf), self.canal.clone());
        q.depois("menu do Windows", move |punho| match nativo::menu_do_windows(punho, &v, p.as_deref()) {
            Ok(e) => {
                c.mandar(Novidade::Escolha(e));
            }
            Err(e) => {
                c.mandar(Novidade::Aviso(texto_do_erro(&e)));
            }
        });
    }
    /// O que o menu do Windows devolve para nós, com desfazer.
    pub fn escolha_do_windows(&mut self, q: &mut Quadro, e: nativo::Escolha) {
        use nativo::Escolha::*;
        match e {
            Nada | Outra => {}
            Renomear => self.fazer(q, Acao::Renomear),
            Excluir => self.fazer(q, Acao::Excluir),
            Copiar => self.fazer(q, Acao::Copiar),
            Recortar => self.fazer(q, Acao::Recortar),
            Colar => self.fazer(q, Acao::Colar),
        }
    }

    // Arrastar -------------------------------------------------------------------------------------------------------
    pub fn caiu(&mut self, s: arraste::Solto) {
        match s.lugar {
            arraste::Lugar::Pasta(para) if s.perguntar => self.menu_de_soltar(s.itens, para, s.em),
            arraste::Lugar::Pasta(para) => self.levar(s.itens.iter().map(|p| Alvo::de(p)).collect(), para, s.mover),
            arraste::Lugar::Lixeira => self.operar(Pedido::Excluir { itens: s.itens.iter().map(|p| Alvo::de(p)).collect(), de_vez: false }, Feito::Excluiu),
            arraste::Lugar::Fixar(em) => {
                for (k, p) in s.itens.iter().filter(|p| p.is_dir()).enumerate() {
                    self.fixar(p, Some(em + k));
                }
            }
            arraste::Lugar::Aba(_) => {}
        }
    }
    pub fn soltou(&mut self, em: (f32, f32), m: Mods) {
        let Some(a) = self.arrastando.take() else { return };
        let z = arraste::mesa(&self.mesa).em(em).cloned();
        let Some(z) = z else { return };
        let e = arraste::efeito(&a.caminhos, &z.lugar, m);
        if e != arraste::Efeito::Nada {
            if matches!(z.lugar, arraste::Lugar::Pasta(_)) {
                if let arraste::Lugar::Pasta(p) = z.lugar {
                    return self.levar(a.itens, p, e == arraste::Efeito::Mover);
                }
            } else {
                self.caiu(arraste::Solto { itens: a.caminhos, lugar: z.lugar, mover: true, perguntar: false, em });
            }
        }
    }

    // Som ------------------------------------------------------------------------------------------------------------
    /// As músicas da lista, na ordem em que aparecem.
    pub fn faixas(&self) -> Vec<PathBuf> {
        let (l, base) = (&self.a().v().lista, self.base());
        (0..l.len()).filter_map(|p| l.em(p)).filter(|i| i.tipo == Tipo::Musica).map(|i| i.onde(&base)).collect()
    }
    pub fn tocar(&mut self, p: PathBuf) {
        let c = self.canal.clone();
        self.som = som::Estado { qual: Some(p.clone()), ..Default::default() };
        self.tocador.get_or_insert_with(|| som::Tocador::novo(c)).tocar(p);
    }
    /// Pausa ou continua; sem nada tocando, começa pela escolhida ou pela primeira.
    pub fn tocar_ou_pausar(&mut self) {
        if let (Some(t), Some(q)) = (&self.tocador, &self.som.qual) {
            if self.som.pos < self.som.dur - 0.05 || self.som.tocando {
                return t.pausar(self.som.tocando);
            }
            let q = q.clone();
            return self.tocar(q);
        }
        let l = &self.a().v().lista;
        let atual = l.atual().and_then(|p| l.em(p)).filter(|i| i.tipo == Tipo::Musica).map(|i| i.onde(&self.base()));
        self.sorteio = false;
        if let Some(p) = atual.or_else(|| self.faixas().into_iter().next()) {
            self.tocar(p);
        }
    }
    pub fn mudou_o_som(&mut self, e: som::Estado) {
        // Uma notícia atrasada da música anterior não vale mais.
        if e.qual.is_some() && self.som.qual.is_some() && e.qual != self.som.qual {
            return;
        }
        let acabou = e.acabou;
        if let Some(m) = &e.erro {
            self.avisar(tf!("Couldn't play: {}"; m.to_lowercase()));
        }
        self.som = e;
        if acabou {
            let v = self.faixas();
            let i = v.iter().position(|p| Some(p) == self.som.qual.as_ref());
            let prox = if self.sorteio && v.len() > 1 {
                // Um passo que não volta à mesma faixa.
                i.map(|i| (i + 1 + agora() as usize / 1000 % (v.len() - 1)) % v.len())
            } else {
                i.map(|i| i + 1)
            };
            if let Some(p) = prox.and_then(|i| v.get(i)) {
                self.tocar(p.clone());
            }
        }
    }
}
pub fn endereco_do_shell(l: &Local) -> String {
    match l {
        Local::Lixeira => "shell:RecycleBinFolder".into(),
        Local::Computador => "shell:MyComputerFolder".into(),
        Local::Rede => "shell:NetworkPlacesFolder".into(),
        o => o.endereco(),
    }
}
/// O diálogo do Windows para escolher uma pasta. Só volta quando você decidir.
fn escolher_pasta(p: winshell::ui::Punho, titulo: &str) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(&HSTRING::from(titulo));
        d.Show(Some(p.h)).ok()?;
        d.GetResult().ok().and_then(|i| nome_shell(&i, SIGDN_FILESYSPATH)).map(PathBuf::from)
    }
}
/// "Foto (3).jpg": o nome de cada item ao renomear vários.
pub fn numerado(base: &str, n: usize, quantos: usize, nome: &str, pasta: bool) -> String {
    let ext = if pasta { "" } else { &nome[tamanho_base(nome)..] };
    let casas = quantos.to_string().len();
    if quantos == 1 {
        return format!("{base}{ext}");
    }
    format!("{base} ({n:0casas$}){ext}")
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nomes_numerados() {
        assert_eq!(numerado("Praia", 3, 12, "IMG_1.JPG", false), "Praia (03).JPG");
        assert_eq!(numerado("Praia", 3, 9, "pasta.antiga", true), "Praia (3)");
        assert_eq!(numerado("Praia", 1, 1, "a.tar.gz", false), "Praia.tar.gz");
    }
}
