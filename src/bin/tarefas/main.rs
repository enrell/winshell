//! winshell-tarefas: o que está rodando e quanto gasta. A janela roda sem administrador; o que é protegido pede o UAC só para aquela ação.
//! Em cima, cinco blocos, um por parte do computador. O escolhido decide a ordem e a cor da lista; o programa escolhido abre o painel.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
#[cfg(debug_assertions)]
mod exemplo;
mod faixa;
mod figuras;
mod lista;
mod modelo;
mod monitor;
mod motor;
mod painel;
#[cfg(all(test, debug_assertions))]
mod provas;
use modelo::*;
use motor::{Motor, Novidade};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use winshell::processos::Id;
use winshell::{
    processos::{servicos::Servico, *},
    tela::Preferencias,
    ui::{janela::copiar, *},
};

const CLASSE: &str = "WinshellTarefas";
const RITMOS: [(u32, &str); 4] = [(500, marca!("Twice a second")), (1000, marca!("Every second")), (3000, marca!("Every 3 seconds")), (0, marca!("Stopped"))];

/// O que você pediu, para fazer no fim do quadro. As ações valem para o que está escolhido na hora.
#[derive(Clone, Debug)]
pub enum Fazer {
    /// Com ou sem tudo que ele abriu.
    Encerrar(bool),
    Forcar,
    /// Os que ficaram presos e o nome deles.
    ReiniciarVideo(Vec<Id>, String),
    Agir(Acao),
    /// Já confirmado: ação, processos, nome e o que oferecer para abrir de novo.
    Agora(Acao, Vec<Id>, String, Option<String>),
    PedirParaFechar,
    Trazer(isize),
    Mostrar(String),
    Propriedades(String),
    Copiar(String, &'static str),
    Servico(servicos::Pedido),
    ServicoAgora(String, String, servicos::Pedido),
    VerProcesso(u32),
    VerEm(Vista, Id),
    Reabrir(String),
    Executar,
    OQueInicia,
    Ritmo(u32),
    Janela(u32),
    PorCima,
}
struct Pergunta {
    titulo: String,
    texto: String,
    botao: &'static str,
    sim: Fazer,
}

pub struct Tarefas {
    exemplo: bool,
    motor: Option<Motor>,
    am: Option<Arc<Amostra>>,
    servicos: Arc<Vec<Servico>>,
    historia: Historia,
    figuras: figuras::Figuras,
    recurso: Recurso,
    vista: Vista,
    ordem: Ordem,
    intervalo: Duration,
    parado: bool,
    minimizada: bool,
    /// Segundos que os gráficos de cima mostram.
    janela_s: u32,
    /// Na tela Monitor, que ponto do tempo o mouse aponta, e desde quando ela está aberta.
    apontado: Option<f32>,
    monitor_desde: f64,
    por_cima: bool,
    busca: Campo,
    /// O campo de busca está aberto; `true` por dentro quando ele já teve o teclado.
    procurando: Option<bool>,
    abertos: HashSet<String>,
    linhas: Vec<Linha>,
    lugares: HashMap<String, f32>,
    troca: u32,
    marcada: Option<String>,
    /// O que o painel mostra, também enquanto ele se fecha.
    no_painel: Option<Linha>,
    servico_painel: Option<Servico>,
    alto_painel: f32,
    detalhe: Option<(String, Arc<Detalhe>)>,
    fichas: HashMap<String, Option<Box<Ficha>>>,
    descricoes: HashMap<String, String>,
    sobre_a_lista: Option<(f32, f32)>,
    /// Onde o mouse estava e desde quando não se mexe.
    mouse: (Option<(f32, f32)>, f64),
    parada: bool,
    menu: Option<Menu<Fazer>>,
    pergunta: Option<Pergunta>,
    recado: Option<(String, Option<String>, f64)>,
    pedidos: Vec<Fazer>,
}

impl Tarefas {
    fn novo(exemplo: bool) -> Tarefas {
        let p = Preferencias::abrir("Tarefas").filter(|_| !exemplo);
        let n = |k: &str, padrao: u32| p.as_ref().and_then(|p| p.numero(k)).unwrap_or(padrao);
        let recurso = *Recurso::TODOS.get(n("Recurso", 0) as usize).unwrap_or(&Recurso::Cpu);
        let ritmo = RITMOS.iter().map(|r| r.0).find(|r| *r != 0 && *r == n("Ritmo", 1000)).unwrap_or(1000);
        Tarefas {
            exemplo,
            motor: None,
            am: None,
            servicos: Arc::default(),
            historia: Historia::default(),
            figuras: Default::default(),
            recurso,
            vista: *Vista::TODAS.get(n("Tela", 1) as usize).unwrap_or(&Vista::Programas),
            ordem: Ordem { por: Coluna::De(recurso), desce: true },
            intervalo: Duration::from_millis(ritmo as u64),
            parado: false,
            minimizada: false,
            janela_s: monitor::TEMPOS.iter().map(|t| t.0).find(|t| *t == n("Grafico", 60)).unwrap_or(60),
            apontado: None,
            monitor_desde: 0.0,
            por_cima: n("PorCima", 0) == 1,
            busca: Campo::default(),
            procurando: None,
            abertos: HashSet::new(),
            linhas: vec![],
            lugares: HashMap::new(),
            troca: 0,
            marcada: None,
            no_painel: None,
            servico_painel: None,
            alto_painel: 600.0,
            detalhe: None,
            fichas: HashMap::new(),
            descricoes: HashMap::new(),
            sobre_a_lista: None,
            mouse: (None, 0.0),
            parada: false,
            menu: None,
            pergunta: None,
            recado: None,
            pedidos: vec![],
        }
    }
    fn lembrar(&self, nome: &str, v: u32) {
        if let Some(p) = Preferencias::abrir("Tarefas").filter(|_| !self.exemplo) {
            p.gravar_numero(nome, v);
        }
    }
    fn dizer(&mut self, agora: f64, t: impl Into<String>, reabrir: Option<String>) {
        let ate = agora + if reabrir.is_some() { 8.0 } else { 4.5 };
        self.recado = Some((t.into(), reabrir, ate));
    }

    // Escolhas -------------------------------------------------------------------------------------------------------
    pub fn escolher(&mut self, r: Recurso) {
        self.recurso = r;
        self.ordem = Ordem { por: Coluna::De(r), desce: true };
        self.lembrar("Recurso", r as u32);
        self.trocar_ordem();
        self.remontar(false);
    }
    fn ver(&mut self, v: Vista) {
        if v == self.vista {
            return;
        }
        self.vista = v;
        self.lembrar("Tela", v as u32);
        self.marcada = None;
        self.lugares.clear();
        if let Some(m) = &self.motor {
            m.com_servicos(v == Vista::Servicos);
            m.monitorar(v == Vista::Monitor && !self.minimizada);
        }
        self.monitor_desde = self.historia.geral.back().map_or(0.0, |m| m.quando);
        self.remontar(false);
    }
    /// Guarda onde cada linha está, para ela andar até o lugar novo.
    fn trocar_ordem(&mut self) {
        self.troca = self.troca.wrapping_add(1);
        self.lugares = self.linhas.iter().enumerate().map(|(i, l)| (l.chave.clone(), i as f32)).collect();
    }
    fn remontar(&mut self, manter: bool) {
        let Some(am) = self.am.clone().filter(|_| self.vista != Vista::Monitor) else { return };
        let f = simples(self.busca.texto().trim());
        let ver = |f: &str| montar(&am, &self.servicos, &modelo::Pedido { vista: self.vista, ordem: self.ordem, filtro: f, abertos: &self.abertos });
        let novas = ver(&f);
        // A busca só esconde a linha: o painel continua dela enquanto o programa existir.
        let marcada = self.marcada.as_ref().and_then(|m| {
            let minha = |v: &[Linha]| v.iter().find(|l| l.chave == *m).cloned();
            minha(&novas).or_else(|| if f.is_empty() { None } else { minha(&ver("")) })
        });
        self.linhas = if manter { manter_ordem(novas, &self.linhas) } else { novas };
        if self.vista != Vista::Servicos {
            match marcada {
                Some(l) => self.no_painel = Some(l),
                None => self.marcada = None, // terminou
            }
        } else if let Some(s) = self.servico() {
            self.servico_painel = Some(s);
        } else if !self.servicos.is_empty() {
            self.marcada = None; // foi removido do Windows
        }
    }
    /// A escolhida, à vista ou não.
    fn linha(&self) -> Option<&Linha> {
        let m = self.marcada.as_ref()?;
        self.linhas.iter().chain(&self.no_painel).find(|l| l.chave == *m)
    }
    fn servico(&self) -> Option<Servico> {
        let n = self.marcada.as_ref()?.strip_prefix("s:")?;
        self.servicos.iter().find(|s| s.nome == n).cloned()
    }
    fn servico_do_painel(&self) -> Option<Servico> {
        self.servico_painel.clone()
    }
    fn marcar(&mut self, c: Option<String>, _agora: f64) {
        if self.marcada == c {
            return;
        }
        self.marcada = c;
        if let Some(s) = self.servico() {
            if !self.descricoes.contains_key(&s.nome) {
                if let Some(m) = &self.motor {
                    m.ler_servico(&s.nome);
                }
            }
            self.servico_painel = Some(s);
        } else if let Some(l) = self.linha().cloned() {
            self.servico_painel = None;
            if !l.caminho.is_empty() && !self.fichas.contains_key(&l.caminho) {
                self.fichas.insert(l.caminho.clone(), None);
                if let Some(m) = &self.motor {
                    m.ler_arquivo(&l.caminho);
                }
            }
            self.no_painel = Some(l);
            self.reler_detalhe();
        }
    }
    fn reler_detalhe(&self) {
        if let (Some(m), Some(l)) = (&self.motor, self.linha()) {
            m.ler_linha(&l.chave, &l.ids);
        }
    }

    // Dados ----------------------------------------------------------------------------------------------------------
    fn receber(&mut self, q: &mut Quadro) {
        while let Some(n) = self.motor.as_ref().and_then(|m| m.novidade()) {
            match n {
                Novidade::Amostra(a, s) => {
                    self.historia.guardar(&a, q.agora);
                    self.am = Some(Arc::new(*a));
                    self.servicos = s;
                    self.remontar(self.parada);
                    if self.historia.geral.len().is_multiple_of(3) {
                        self.reler_detalhe();
                    }
                }
                Novidade::Detalhe(k, d) => self.detalhe = Some((k, Arc::new(*d))),
                Novidade::Ficha(c, f) => {
                    self.fichas.insert(c, f);
                }
                Novidade::Descricao(n, d) => {
                    self.descricoes.insert(n, d);
                }
                Novidade::Figura(c, p) => self.figuras.chegou(c, p),
                Novidade::Dizer(t, r) => self.dizer(q.agora, t, r),
                Novidade::Preso(ids, nome) => self.ficou_preso(q.agora, ids, nome),
            }
        }
        if let Some((_, _, ate)) = &self.recado {
            if *ate <= q.agora {
                self.recado = None;
            } else {
                q.acordar_em(ate - q.agora);
            }
        }
        // Mexendo o mouse sobre a lista, ela não muda de ordem. Parou por 3 segundos, volta a mudar.
        if self.mouse.0 != self.sobre_a_lista {
            self.mouse = (self.sobre_a_lista, q.agora);
        }
        let parada = self.sobre_a_lista.is_some() && q.agora - self.mouse.1 < 3.0;
        if parada {
            q.acordar_em(3.02 - (q.agora - self.mouse.1));
        } else if self.parada {
            self.parada = false;
            self.trocar_ordem();
            self.remontar(false);
        }
        self.parada = parada;
    }

    // Ações ----------------------------------------------------------------------------------------------------------
    /// O menu do botão direito e do painel.
    fn itens(&self, l: &Linha) -> Vec<ItemMenu<Fazer>> {
        let mut v = vec![ItemMenu::novo(t!("End"), Fazer::Encerrar(false)).atalho("Del").icone(ic::FECHAR)];
        v.push(ItemMenu::novo(t!("Force close"), Fazer::Forcar).atalho("Ctrl+Del"));
        if self.am.as_ref().is_some_and(|a| a_encerrar(&a.processos, &l.ids, true, std::process::id()).len() > l.ids.len()) {
            v.push(ItemMenu::novo(t!("End with everything it opened"), Fazer::Encerrar(true)).atalho("Shift+Del"));
        }
        if !l.janelas.is_empty() {
            v.push(ItemMenu::novo(t!("Ask it to close"), Fazer::PedirParaFechar));
        }
        v.push(ItemMenu::separador());
        if let Some(h) = l.janelas.first() {
            v.push(ItemMenu::novo(t!("See the window"), Fazer::Trazer(*h)).icone(ic::JANELA));
        }
        let travaria = !pode_pausar(&l.arquivo, l.sessao);
        v.push(if l.pausado {
            ItemMenu::novo(t!("Continue"), Fazer::Agir(Acao::Pausar(false))).icone(ic::TOCAR)
        } else {
            ItemMenu::novo(t!("Pause"), Fazer::Agir(Acao::Pausar(true))).icone(ic::PAUSAR).apagado(travaria)
        });
        let d = self.detalhe.as_ref().filter(|d| d.0 == l.chave).map(|d| &d.1);
        let economiza = d.is_some_and(|d| d.economizando);
        v.push(ItemMenu::novo(t!("Efficiency mode"), Fazer::Agir(Acao::Economizar(!economiza))).marcado(economiza));
        let atual = d.and_then(|d| d.prioridade);
        let sub = Prioridade::TODAS.map(|p| ItemMenu::novo(p.nome(), Fazer::Agir(Acao::Prioridade(p))).marcado(atual == Some(p)));
        v.push(ItemMenu::com_sub(t!("Priority"), sub.to_vec()));
        v.push(ItemMenu::separador());
        if let Some(i) = l.ids.first() {
            if self.vista != Vista::Processos {
                v.push(ItemMenu::novo(t!("See in Processes"), Fazer::VerEm(Vista::Processos, *i)));
            }
            if self.vista != Vista::Arvore {
                v.push(ItemMenu::novo(t!("See who opened it"), Fazer::VerEm(Vista::Arvore, *i)));
            }
        }
        let sem = l.caminho.is_empty();
        v.push(ItemMenu::novo(t!("Show in folder"), Fazer::Mostrar(l.caminho.clone())).icone(ic::PASTA).apagado(sem));
        v.push(ItemMenu::novo(t!("Copy the path"), Fazer::Copiar(l.caminho.clone(), t!("Path copied"))).icone(ic::COPIAR).atalho("Ctrl+C").apagado(sem));
        v.push(ItemMenu::novo(t!("Properties"), Fazer::Propriedades(l.caminho.clone())).icone(ic::INFO).apagado(sem));
        v
    }
    fn itens_servico(&self, s: &Servico) -> Vec<ItemMenu<Fazer>> {
        use servicos::{Inicio, Pedido::*, Situacao};
        let (pausado, parado) = (s.situacao == Situacao::Pausado, s.situacao == Situacao::Parado);
        let roda = pausado || s.situacao == Situacao::Rodando;
        let mut v = vec![
            if pausado {
                ItemMenu::novo(t!("Continue"), Fazer::Servico(Continuar)).icone(ic::TOCAR)
            } else {
                ItemMenu::novo(t!("Start"), Fazer::Servico(Iniciar)).icone(ic::TOCAR).apagado(!parado || s.inicio == Inicio::Desativado)
            },
            ItemMenu::novo(t!("Stop"), Fazer::Servico(Parar)).icone(ic::FECHAR).apagado(!roda),
            ItemMenu::novo(t!("Restart"), Fazer::Servico(Reiniciar)).icone(ic::ATUALIZAR).apagado(!roda),
            ItemMenu::separador(),
        ];
        v.push(ItemMenu::novo(t!("See the process"), Fazer::VerProcesso(s.pid)).apagado(s.pid == 0));
        v.push(ItemMenu::novo(t!("Copy the short name"), Fazer::Copiar(s.nome.clone(), t!("Name copied"))).icone(ic::COPIAR));
        v
    }
    fn itens_gerais(&self) -> Vec<ItemMenu<Fazer>> {
        let ritmo = if self.parado { 0 } else { self.intervalo.as_millis() as u32 };
        vec![
            ItemMenu::novo(t!("Open a program…"), Fazer::Executar).icone(ic::MAIS).atalho("Ctrl+N"),
            ItemMenu::novo(t!("What starts with Windows"), Fazer::OQueInicia).icone(ic::ENERGIA),
            ItemMenu::separador(),
            ItemMenu::com_sub(t!("Refresh"), RITMOS.iter().map(|(m, n)| ItemMenu::novo(t!(*n), Fazer::Ritmo(*m)).marcado(*m == ritmo)).collect()),
            ItemMenu::com_sub(t!("Charts"), [(60, t!("Last minute")), (300, t!("Last 5 minutes")), (600, t!("Last 10 minutes"))].map(|(s, n)| ItemMenu::novo(n, Fazer::Janela(s)).marcado(s == self.janela_s)).to_vec()),
            ItemMenu::novo(t!("Always on top"), Fazer::PorCima).marcado(self.por_cima),
        ]
    }
    /// Quem ficou preso ainda tem memória de vídeo, ou outro já está preso assim: o mais provável é o driver da placa.
    fn no_video(&self, ids: &[Id]) -> bool {
        self.am.as_ref().is_some_and(|a| a.processos.iter().any(|p| p.gpu_memoria > 0 && (p.preso || ids.contains(&p.id))))
    }
    fn frase_do_preso(&self, l: &Linha) -> &'static str {
        if self.no_video(&l.ids) {
            t!("It already ended, but the video driver won't let go of it. Restarting the video may free it.")
        } else {
            t!("It already ended, but it's stuck inside Windows, in a driver or disk that doesn't answer. Restarting the PC clears it.")
        }
    }
    /// Encerrar não bastou: diz por quê e oferece o que ainda dá para tentar.
    fn ficou_preso(&mut self, agora: f64, ids: Vec<Id>, nome: String) {
        if !self.no_video(&ids) {
            return self.dizer(agora, tf!("{nome} ended, but it's stuck inside Windows. Only restarting the PC clears it.", nome), None);
        }
        self.pergunta = Some(Pergunta {
            titulo: tf!("{nome} is stuck in the video driver", nome),
            texto: t!("It already ended, but the driver won't let go of it, and no program can force that. Restarting the video may free it: the screen blinks, and open games and 3D programs may close. If it doesn't work, only restarting the PC does.").into(),
            botao: t!("Restart the video"),
            sim: Fazer::ReiniciarVideo(ids, nome),
        });
    }
    fn encerrar(&mut self, com_tudo: bool, forcar: bool) {
        let Some(l) = self.linha().cloned() else { return };
        let ids = a_encerrar(self.am.as_ref().map_or(&[], |a| &a.processos), &l.ids, com_tudo, std::process::id());
        let n = ids.len();
        let sim = Fazer::Agora(if forcar { Acao::Forcar } else { Acao::Encerrar }, ids, l.nome.clone(), Some(l.caminho.clone()).filter(|_| l.sessao != 0));
        let aviso = match l.arquivo.to_ascii_lowercase().as_str() {
            "explorer.exe" => t!("It also takes care of the desktop and the Windows folders. Open folders close, and Windows reopens the rest."),
            "winshell.exe" => t!("It's the bar and the launcher. Without it, Windows shows its own bar, and scrolling windows go back to their places."),
            "dwm.exe" => t!("It draws the screen. It will blink and come back, but some programs may close."),
            _ if com_tudo && n > l.ids.len() => "",
            _ => return self.pedidos.push(sim),
        };
        let mut texto = aviso.to_string();
        if com_tudo && n > l.ids.len() {
            texto = tf!("{texto} {n} processes close at once. Anything not saved in them is lost.", texto, n).trim().into();
        }
        self.pergunta = Some(Pergunta { titulo: tf!("End {}?"; l.nome), texto, botao: if forcar { t!("Force close") } else { t!("End") }, sim });
    }
    fn fazer(&mut self, q: &mut Quadro, f: Fazer) {
        let real = self.motor.as_ref().is_some_and(|m| !m.so_leitura);
        match f {
            Fazer::Encerrar(_) if self.linha().is_some_and(|l| l.preso) => self.pedidos.push(Fazer::Forcar),
            Fazer::Encerrar(tudo) => self.encerrar(tudo, false),
            // Já se sabe que ele não sai: vai direto ao que falta tentar.
            Fazer::Forcar => match self.linha().filter(|l| l.preso).map(|l| (l.ids.clone(), l.nome.clone())) {
                Some((ids, nome)) => self.ficou_preso(q.agora, ids, nome),
                None => self.encerrar(false, true),
            },
            Fazer::ReiniciarVideo(ids, nome) => {
                if let Some(m) = &self.motor {
                    m.reiniciar_video(ids, nome);
                }
            }
            Fazer::Agir(a) => {
                if let Some(l) = self.linha().cloned() {
                    self.pedidos.push(Fazer::Agora(a, l.ids, l.nome, None));
                }
            }
            Fazer::Agora(a, ids, nome, reabrir) => {
                if let Some(m) = &self.motor {
                    m.fazer(a, ids, nome, reabrir);
                }
            }
            Fazer::PedirParaFechar => {
                if let Some(l) = self.linha().cloned() {
                    if real {
                        q.depois("pedir para fechar", move |_| motor::pedir_para_fechar(&l.janelas));
                    }
                }
            }
            Fazer::Trazer(h) => q.depois("ir para a janela", move |_| motor::trazer(h)),
            Fazer::Mostrar(c) => q.depois("mostrar na pasta", move |_| motor::mostrar_na_pasta(&c)),
            Fazer::Propriedades(c) => q.depois("propriedades", move |p| motor::propriedades(p, &c)),
            Fazer::Copiar(t, aviso) => self.dizer(q.agora, if copiar(&t) { aviso } else { t!("Couldn't copy") }, None),
            Fazer::Servico(p) => {
                let Some(s) = self.servico() else { return };
                let sim = Fazer::ServicoAgora(s.nome, s.titulo.clone(), p);
                match p {
                    servicos::Pedido::Parar => {
                        self.pergunta = Some(Pergunta {
                            titulo: tf!("Stop {}?"; s.titulo),
                            texto: t!("Whatever depends on this service stops working until it's back. It may start again when the PC turns on.").into(),
                            botao: t!("Stop"),
                            sim,
                        })
                    }
                    _ => self.pedidos.push(sim),
                }
            }
            Fazer::ServicoAgora(nome, titulo, p) => {
                if let Some(m) = &self.motor {
                    m.servico(nome, titulo, p);
                }
            }
            Fazer::VerProcesso(pid) => {
                if let Some(i) = self.am.as_ref().and_then(|a| a.processos.iter().find(|p| p.id.pid == pid)).map(|p| p.id) {
                    self.pedidos.push(Fazer::VerEm(Vista::Processos, i));
                }
            }
            Fazer::VerEm(v, i) => {
                self.busca.por("");
                self.ver(v);
                self.remontar(false);
                self.marcar(Some(chave_de(i)), q.agora);
                self.andar(q, 0);
            }
            Fazer::Reabrir(c) => {
                if let Some(m) = &self.motor {
                    m.abrir(c);
                }
            }
            Fazer::Executar => q.depois("executar", |_| motor::executar()),
            Fazer::OQueInicia => q.depois("o que inicia", |_| motor::o_que_inicia()),
            Fazer::Ritmo(ms) => {
                self.parado = ms == 0;
                if ms != 0 {
                    self.intervalo = Duration::from_millis(ms as u64);
                    self.lembrar("Ritmo", ms);
                }
                if let Some(m) = &self.motor {
                    m.intervalo(self.intervalo);
                    m.parar(self.parado || self.minimizada);
                }
            }
            Fazer::Janela(s) => {
                self.janela_s = s;
                self.lembrar("Grafico", s);
            }
            Fazer::PorCima => {
                self.por_cima = !self.por_cima;
                self.lembrar("PorCima", self.por_cima as u32);
                let sim = self.por_cima;
                q.depois("sempre por cima", move |p| motor::por_cima(p, sim));
            }
        }
    }

    // Tela -----------------------------------------------------------------------------------------------------------
    fn teclado(&mut self, q: &mut Quadro) {
        let ctrl = |c| (Tecla::de(c), Mods::CTRL);
        let t = |q: &mut Quadro, (t, m)| q.tecla(t, m);
        if t(q, ctrl('F')) || t(q, ctrl('L')) {
            self.procurar(q);
        }
        if t(q, ctrl('N')) {
            self.pedidos.push(Fazer::Executar);
        }
        for (i, v) in Vista::TODAS.into_iter().enumerate() {
            if t(q, ctrl((b'1' + i as u8) as char)) {
                self.ver(v);
            }
        }
        if t(q, (Tecla::f(5), Mods::NADA)) {
            if let Some(m) = &self.motor {
                m.ja();
            }
        }
        if q.em_modal() || q.digitando() {
            return;
        }
        for (k, n) in [(Tecla::CIMA, -1), (Tecla::BAIXO, 1), (Tecla::PGUP, -12), (Tecla::PGDN, 12), (Tecla::INICIO, i32::MIN / 2), (Tecla::FIM, i32::MAX / 2)] {
            if q.tecla(k, Mods::NADA) {
                self.andar(q, n);
            }
        }
        if q.tecla(Tecla::ESC, Mods::NADA) {
            if self.marcada.is_some() {
                self.marcar(None, q.agora);
            } else {
                self.busca.por("");
                self.remontar(false);
            }
        }
        if let Some(l) = self.linha().cloned() {
            if q.tecla(Tecla::DELETE, Mods::NADA) {
                self.pedidos.push(Fazer::Encerrar(false));
            }
            if q.tecla(Tecla::DELETE, Mods::CTRL) {
                self.pedidos.push(Fazer::Forcar);
            }
            if q.tecla(Tecla::DELETE, Mods::SHIFT) {
                self.pedidos.push(Fazer::Encerrar(true));
            }
            if t(q, ctrl('C')) && !l.caminho.is_empty() {
                self.pedidos.push(Fazer::Copiar(l.caminho.clone(), t!("Path copied")));
            }
            for (k, abrir) in [(Tecla::DIR, true), (Tecla::ESQ, false)] {
                if l.abre == Some(!abrir) && q.tecla(k, Mods::NADA) {
                    self.trocar_ordem();
                    if abrir {
                        self.abertos.insert(l.chave.clone());
                    } else {
                        self.abertos.remove(&l.chave);
                    }
                    self.remontar(false);
                }
            }
        }
        // Digitar em qualquer lugar já procura.
        if let Some(c) = q.letra().filter(|c| !c.is_whitespace()) {
            if self.vista == Vista::Monitor {
                self.ver(Vista::Programas);
            }
            self.busca.inserir(c.encode_utf8(&mut [0; 4]), true);
            self.procurar(q);
            self.remontar(false);
        }
    }
    fn lista_e_painel(&mut self, q: &mut Quadro, mut r: Ret) {
        let faixa = r.topo((q.area.a * 0.25).clamp(136.0, 190.0).round());
        self.faixa(q, faixa);
        let aberto = self.marcada.as_ref().is_some_and(|m| m.starts_with("s:") == (self.vista == Vista::Servicos));
        let v = q.liga(id("painel abre"), aberto, LENTA).clamp(0.0, 1.0);
        let l = if q.area.l >= 1000.0 { 360.0 } else { 312.0 };
        let mut lista = r;
        lista.dir((l * v).round());
        self.lista(q, lista);
        if v > 0.002 {
            q.recortar(r);
            self.painel(q, ret(lista.direita(), r.y, l, r.a));
            q.soltar();
        }
    }
    fn procurar(&mut self, q: &mut Quadro) {
        if self.vista != Vista::Monitor {
            self.procurando = Some(false);
            q.focar(id("busca"));
        }
    }
    fn topo(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        q.titulo(r);
        let mut x = r.recuar_xy(16.0, 0.0);
        q.botoes_janela(ret(r.direita() - 128.0, r.y + 6.0, 120.0, 40.0), t.texto);
        x.l = r.direita() - 140.0 - x.x;
        let nome = Estilo::novo(20.0).negrito();
        if r.l > 940.0 {
            let c = x.esq(q.d.largura(t!("Tasks"), &nome) + 24.0);
            q.d.texto(c, t!("Tasks"), &nome, t.texto);
        }
        let l = if r.l > 940.0 { 500.0 } else { 424.0 };
        let s = x.esq(l).centro(l, 38.0);
        if let Some(i) = q.segmentos(id("vista"), s, &Vista::NOMES.map(winshell::idioma::traduzir), self.vista as usize) {
            self.ver(Vista::TODAS[i]);
        }
        x.esq(12.0);
        let m = x.dir(38.0).centro(38.0, 38.0);
        if q.botao_icone(id("menu geral"), m, ic::TRES_PONTOS, t!("Options"), false).clicou {
            self.menu = Some(Menu::de_botao(self.itens_gerais(), m));
        }
        x.dir(6.0);
        if self.parado {
            let b = x.dir(38.0).centro(38.0, 38.0);
            if q.botao_icone_cor(id("continuar"), b, ic::TOCAR, t!("Reading is stopped. Continue"), true, t.destaque).clicou {
                self.pedidos.push(Fazer::Ritmo(self.intervalo.as_millis() as u32));
            }
            x.dir(6.0);
        }
        if self.vista == Vista::Monitor {
            let l = 210.0;
            let atual = monitor::TEMPOS.iter().position(|t| t.0 == self.janela_s).unwrap_or(0);
            // Na janela estreita, um botão só, que passa para o próximo tempo: sobra título para pegar a janela.
            if x.l < l + 40.0 {
                if q.botao(id("tempo curto"), x.dir(76.0).centro(76.0, 36.0), monitor::TEMPOS[atual].1, Botao::Comum) {
                    self.pedidos.push(Fazer::Janela(monitor::TEMPOS[(atual + 1) % monitor::TEMPOS.len()].0));
                }
                return;
            }
            if let Some(i) = q.segmentos(id("tempo"), x.dir(l).centro(l, 38.0), &monitor::TEMPOS.map(|t| t.1), atual) {
                self.pedidos.push(Fazer::Janela(monitor::TEMPOS[i].0));
            }
            return;
        }
        // Sem busca, só a lupa: o resto da barra é título e move a janela.
        if self.procurando.is_none() && self.busca.texto().is_empty() {
            let b = x.dir(38.0).centro(38.0, 38.0);
            if q.botao_icone(id("abrir busca"), b, ic::BUSCA, t!("Search (Ctrl+F)"), false).clicou {
                self.procurar(q);
            }
            return;
        }
        let l = x.l.min(300.0);
        let c = x.dir(l).centro(l, 38.0);
        let o = OpcoesCampo { dica: if l > 190.0 { t!("Search program or number") } else { t!("Search") }, ..Default::default() };
        let r = q.campo(id("busca"), c, &mut self.busca, &o);
        let tem = !self.busca.texto().is_empty();
        let limpar = tem && q.botao_icone(id("limpar busca"), c.dir_de(36.0).centro(30.0, 30.0), ic::FECHAR, t!("Clear search"), false).clicou;
        match self.procurando {
            Some(false) if r.foco => self.procurando = Some(true),
            Some(true) if !r.foco && !tem && !q.em_modal() => self.procurando = None,
            _ => {}
        }
        if r.esc || limpar {
            self.procurando = None;
            self.busca.por("");
            q.focar(id("lista"));
        }
        if r.mudou || r.esc || limpar {
            self.lugares.clear();
            self.remontar(false);
            q.por_rolagem(id("lista"), 0.0);
        }
        if r.enter {
            self.andar(q, 0);
        }
    }
}
trait DirDe {
    fn dir_de(&self, l: f32) -> Ret;
}
impl DirDe for Ret {
    /// A ponta direita, sem cortar o original.
    fn dir_de(&self, l: f32) -> Ret {
        let mut r = *self;
        r.dir(l)
    }
}

impl App for Tarefas {
    fn quadro(&mut self, q: &mut Quadro) {
        if self.motor.is_none() {
            let m = Motor::novo(q.punho, self.intervalo, q.punho.h.is_invalid(), self.exemplo);
            m.com_servicos(self.vista == Vista::Servicos);
            m.monitorar(self.vista == Vista::Monitor);
            self.motor = Some(m);
            #[cfg(debug_assertions)]
            if self.exemplo {
                for i in 0..48 {
                    self.historia.guardar(&exemplo::amostra(i), i as f64);
                }
                self.am = Some(Arc::new(exemplo::amostra(48)));
                self.servicos = Arc::new(exemplo::servicos());
                self.remontar(false);
            }
            if self.por_cima {
                q.depois("sempre por cima", |p| motor::por_cima(p, true));
            }
        }
        self.receber(q);
        self.teclado(q);
        let mut r = q.area;
        let topo = r.topo(52.0);
        self.topo(q, topo);
        if self.vista == Vista::Monitor {
            self.monitor(q, r);
        } else {
            self.lista_e_painel(q, r);
        }
        let (t, a) = match &self.recado {
            Some((t, r, _)) => (Some(t.clone()), r.is_some().then_some(t!("Open again"))),
            None => (None, None),
        };
        if q.aviso(id("aviso"), t.as_deref().map(|t| (t, a))) {
            if let Some((_, Some(c), _)) = self.recado.take() {
                self.pedidos.push(Fazer::Reabrir(c));
            }
        }
        if let Some(f) = q.menu(&mut self.menu) {
            self.pedidos.push(f);
        }
        if let Some(p) = self.pergunta.take() {
            match q.dialogo(id("pergunta"), &p.titulo, &p.texto, &[(p.botao, Botao::Perigo), (t!("Cancel"), Botao::Comum)]) {
                Some(0) => self.pedidos.push(p.sim),
                Some(_) => {}
                None => self.pergunta = Some(p),
            }
        }
        let mut n = 0;
        while !self.pedidos.is_empty() && n < 6 {
            n += 1;
            for f in std::mem::take(&mut self.pedidos) {
                self.fazer(q, f);
            }
            q.animar();
        }
    }
    fn dispositivo_novo(&mut self) {
        self.figuras.refazer();
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        use windows::Win32::UI::WindowsAndMessaging::*;
        if m == WM_SIZE {
            let mini = w == SIZE_MINIMIZED as usize;
            if mini != self.minimizada {
                self.minimizada = mini;
                if let Some(m) = &self.motor {
                    m.parar(mini || self.parado);
                    m.monitorar(!mini && self.vista == Vista::Monitor);
                }
                p.redesenhar();
            }
        }
        None
    }
}

fn main() -> windows::core::Result<()> {
    winshell::tela::iniciar()?;
    let args = argumentos();
    if let Some(c) = motor::elevado(&args) {
        std::process::exit(c);
    }
    let roteiro = cfg!(debug_assertions) && std::env::args().any(|a| a == "--roteiro");
    let exemplo = cfg!(debug_assertions) && args.iter().any(|a| a == "--exemplo");
    if !roteiro && (winshell::tela::reabrir_sem_administrador() || motor::mostrar_a_aberta(CLASSE)) {
        return Ok(());
    }
    winshell::ui::adiantar();
    rodar(opcoes(), Tarefas::novo(exemplo))
}
fn opcoes() -> Opcoes {
    Opcoes {
        classe: CLASSE,
        titulo: t!("Tasks"),
        l: 1120.0,
        a: 760.0,
        min: (780.0, 520.0),
        lembrar: Some("Tarefas"),
        marca: Some((MARCA, VERDE)),
        ..Default::default()
    }
}
/// Uma linha que pulsa.
const MARCA: &str = "M3 12h4l3-7 4 14 3-7h4";
