//! winshell-ajustes: os ajustes do winshell e do Windows, uma página por assunto. Cada uma abre com um desenho que se manipula.
//! Uso: `winshell-ajustes [página]`, com aparencia, som, tela, rede, inicializacao, sistema, aplicativos, voz, windows ou qualquer
//! palavra que a busca ache. Só existe uma janela: abrir de novo traz a que já está aberta, na página pedida.
#![windows_subsystem = "windows"]
#[macro_use]
extern crate winshell;
mod aparencia_tela;
mod atalhos_tela;
mod barra_tela;
mod brilho;
mod captura;
mod busca;
mod escrita;
#[cfg(debug_assertions)]
mod exemplo;
mod figuras;
mod janelas;
mod janelas_tela;
mod moldura;
mod monitor;
mod monitor_tela;
mod motor;
mod nucleo;
mod ocupacao;
mod padroes;
mod padroes_tela;
mod partida;
mod partida_tela;
mod pc;
mod pc_tela;
mod pecas;
mod politica;
mod processo;
#[cfg(test)]
mod provas;
mod radios;
mod rede;
mod rolagem_tela;
mod rede_tela;
mod som;
mod som_tela;
mod unica;
mod visual;
mod voz_tela;
mod wifi;
mod wmi;
use nucleo::*;
use std::collections::{HashMap, VecDeque};
use winshell::ui::*;

/// Tudo que já se sabe do PC. `None` é "ainda lendo".
#[derive(Default)]
pub struct Dados {
    pub som: Option<som::Estado>,
    pub niveis: HashMap<som::Alvo, f32>,
    pub telas: Option<Vec<monitor::Monitor>>,
    pub brilhos: HashMap<String, brilho::Brilho>,
    /// Segundos de prazo e quando começou a contar.
    pub confirmar: Option<(u32, f64)>,
    pub rede: Option<Box<rede::Estado>>,
    pub trafego: VecDeque<rede::Amostra>,
    pub wifi: Option<wifi::Estado>,
    pub radios: Option<radios::Estado>,
    pub partida: Option<partida::Estado>,
    pub contagem: Option<usize>,
    pub pc: Option<Box<pc::Estado>>,
    pub uso: Option<ocupacao::Estado>,
    pub visual: Option<visual::Estado>,
    pub padroes: Option<Vec<padroes::Tipo>>,
    pub janelas: Option<Box<janelas::Estado>>,
}
/// Frase no rodapé, com "Desfazer" quando há volta.
pub struct Recado {
    pub texto: String,
    pub desfazer: Option<Acao>,
    pub ate: f64,
}

pub struct Ajustes {
    pub modo: Modo,
    pub motor: Option<motor::Motor>,
    pub d: Dados,
    pub ap: Aparencia,
    ap_vista: Option<Aparencia>,
    /// As placas de vídeo escolhidas: a de todos os programas e a do player.
    pub placas: [Option<String>; 2],
    /// Avisar na barra quando sair uma versão do winshell.
    pub avisa_versao: bool,
    /// Esperando a placa provar que responde.
    pub testando_placa: Option<gpu::Uso>,
    /// Placas que não responderam desde que o PC ligou.
    pub mudas: Vec<String>,
    pub figuras: figuras::Figuras,
    pub pagina: Pagina,
    visitas: u32,
    /// Por que a busca levou a uma linha que não é a pedida.
    porque: Option<&'static str>,
    /// A página que a lista da esquerda já trouxe à vista.
    na_lista: Option<Pagina>,
    atras: Vec<Pagina>,
    frente: Vec<Pagina>,
    memorias: HashMap<Pagina, pecas::Memoria>,
    rolagens: HashMap<Pagina, f32>,
    alturas: HashMap<Pagina, f32>,
    por_rolagem: bool,
    /// Altura do palco sem rolagem.
    pub cheio: f32,
    pub busca: Campo,
    pub achados: Vec<busca::Achado>,
    pub escolhido: usize,
    /// As setas andam nas linhas, e não nas páginas.
    pub nas_linhas: bool,
    /// O foco veio do teclado: a linha ganha contorno.
    pub por_teclado: bool,
    foco_antes: Id,
    rato_antes: Option<(f32, f32)>,
    pub menu: Option<Menu<Acao>>,
    pub pergunta: Option<Box<(String, String, &'static str, Acao)>>,
    pub recado: Option<Recado>,
    pub pedidos: Vec<Acao>,
    inicial: Option<busca::Destino>,
    visivel: Option<(Pagina, bool)>,
    minimizada: bool,
    recarregar: bool,
    ativou: bool,
    /// Coisas de uma página só.
    pub som: som_tela::Mesa,
    pub tela: monitor_tela::Mesa,
    pub partida: partida_tela::Mesa,
    pub cor: aparencia_tela::Escolha,
    pub rede: rede_tela::Mesa,
    pub atalhos: atalhos_tela::Mesa,
    pub barra: barra_tela::Mesa,
    pub rolagem: rolagem_tela::Mesa,
    pub voz: voz_tela::Mesa,
    /// O idioma do Windows e o escolhido aqui, lidos ao abrir a página.
    pub idiomas: (winshell::idioma::Idioma, Option<winshell::idioma::Idioma>),
}

impl Ajustes {
    fn novo(modo: Modo, inicial: Option<busca::Destino>) -> Ajustes {
        Ajustes {
            modo,
            motor: None,
            d: Dados::default(),
            ap: Aparencia::default(),
            ap_vista: None,
            avisa_versao: modo != Modo::Real || winshell::atualizacao::avisa(),
            placas: if modo == Modo::Real { [gpu::Uso::Tudo, gpu::Uso::Player].map(gpu::escolhida) } else { [None, None] },
            testando_placa: None,
            mudas: vec![],
            figuras: Default::default(),
            pagina: Pagina::Aparencia,
            visitas: 0,
            porque: None,
            na_lista: None,
            atras: vec![],
            frente: vec![],
            memorias: HashMap::new(),
            rolagens: HashMap::new(),
            alturas: HashMap::new(),
            por_rolagem: true,
            cheio: 318.0,
            busca: Campo::default(),
            achados: vec![],
            escolhido: 0,
            nas_linhas: false,
            por_teclado: false,
            foco_antes: 0,
            rato_antes: None,
            menu: None,
            pergunta: None,
            recado: None,
            pedidos: vec![],
            inicial,
            visivel: None,
            minimizada: false,
            recarregar: false,
            ativou: false,
            som: Default::default(),
            tela: Default::default(),
            partida: Default::default(),
            cor: Default::default(),
            rede: Default::default(),
            atalhos: Default::default(),
            rolagem: rolagem_tela::Mesa::default(),
            barra: if modo == Modo::Real { Default::default() } else { barra_tela::Mesa::exemplo() },
            voz: if modo == Modo::Real { Default::default() } else { voz_tela::Mesa::exemplo() },
            idiomas: (winshell::idioma::Idioma::do_windows(), winshell::idioma::escolhido()),
        }
    }
    pub fn pedir(&mut self, a: Acao) {
        self.pedidos.push(a);
    }
    pub fn dizer(&mut self, agora: f64, texto: impl Into<String>, desfazer: Option<Acao>) {
        let ate = agora + if desfazer.is_some() { 8.0 } else { 4.5 };
        self.recado = Some(Recado { texto: texto.into(), desfazer, ate });
    }

    /// Um "Desfazer" à mostra volta a configuração inteira: depois de outra mudança, levaria as duas.
    pub fn sem_desfazer(&mut self) {
        self.recado.take_if(|r| matches!(r.desfazer, Some(Acao::Atalho(_) | Acao::Barra(_))));
    }

    fn reler_mudas(&mut self) {
        if self.modo == Modo::Real {
            self.mudas = self.placas.iter().flatten().filter(|c| gpu::muda(c)).cloned().collect();
        }
    }
    /// Recebe o que as outras linhas de execução descobriram.
    fn receber(&mut self, q: &mut Quadro) {
        while let Some(n) = self.motor.as_ref().and_then(|m| m.novidade()) {
            match n {
                Novidade::Som(e) => {
                    let e = self.som.conciliar(e, q.agora);
                    if !e.faixas.iter().any(|f| f.tocando) && !e.testando {
                        self.d.niveis.clear();
                    }
                    self.d.som = Some(e);
                }
                Novidade::Niveis(v) => self.d.niveis = v.into_iter().collect(),
                Novidade::Telas(v) => {
                    let quem = |v: &[monitor::Monitor]| v.iter().map(|m| (m.saida.clone(), m.punho)).collect::<Vec<_>>();
                    let outras = self.d.telas.as_ref().is_none_or(|a| quem(a) != quem(&v));
                    self.d.telas = Some(v);
                    if outras {
                        self.ler_brilho();
                    }
                }
                Novidade::Confirmar(s) => {
                    self.tela.experiencia &= s.is_some();
                    self.d.confirmar = s.map(|s| (s, q.agora));
                }
                Novidade::Brilhos(v, recusou) => {
                    if self.tela.leitura(recusou, q.agora) {
                        self.d.brilhos = v.into_iter().collect();
                    }
                }
                Novidade::Rede(e) => self.d.rede = Some(e),
                Novidade::Trafego(a) => {
                    if self.d.trafego.len() >= 60 {
                        self.d.trafego.pop_front();
                    }
                    self.d.trafego.push_back(a);
                }
                Novidade::Wifi(e) => self.d.wifi = Some(e),
                Novidade::Radios(e) => self.d.radios = Some(e),
                Novidade::Partida(e) => self.d.partida = Some(e),
                Novidade::Contagem(n) => self.d.contagem = Some(n),
                Novidade::Pc(e) => {
                    self.d.pc = Some(e);
                    self.reler_mudas();
                }
                // A soma que foi parada ainda pode mandar uma última notícia: só vale a do disco que está sendo medido.
                Novidade::Uso(e) => {
                    if self.d.uso.as_ref().is_some_and(|u| u.lendo && u.letra == e.letra) {
                        self.d.uso = Some(e);
                    }
                }
                Novidade::Visual(e) => self.d.visual = Some(e),
                Novidade::Padroes(v) => self.d.padroes = Some(v),
                Novidade::Windows(e) => self.d.janelas = Some(e),
                Novidade::Escolhido(f) => self.pedidos.push(Acao::Visual(visual::Pedido::Papel(f))),
                Novidade::Teclas(c) => self.teclas(q, c),
                Novidade::AlvoDeAtalho(a) => self.novo_atalho(q, a),
                Novidade::Programa(k, p) => {
                    let nome = std::path::Path::new(&p).file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    self.pedidos.push(Acao::Padrao(k, winshell::padroes::Escolha::Outro(winshell::padroes::Programa { nome, chave: p })));
                }
                Novidade::Figura(c, p) => self.figuras.chegou(c, p),
                Novidade::Papel(c, p) => self.figuras.chegou_papel(c, p),
                Novidade::Feito(t, d) => self.dizer(q.agora, t, d),
                Novidade::Falhou(t) => self.dizer(q.agora, t, None),
                Novidade::Voz(p) => self.passo_da_voz(q, p),
                Novidade::Plugins(v) => self.barra.chegaram(v),
                Novidade::Placa(u, c) => {
                    self.testando_placa = None;
                    match c {
                        Some(_) => self.placas[u as usize] = c,
                        None => self.dizer(q.agora, t!("This card isn't responding, so nothing changed. Restart the PC and try again."), None),
                    }
                    self.reler_mudas();
                }
            }
        }
        if self.recado.as_ref().is_some_and(|r| r.ate <= q.agora) {
            self.recado = None;
        }
        if let Some(r) = &self.recado {
            q.acordar_em(r.ate - q.agora);
        }
    }
    /// Um caminho só para tudo que muda algo: botões, menus, busca e "Desfazer".
    fn fazer(&mut self, q: &mut Quadro, a: Acao) {
        let canal = self.motor.as_ref().map(|m| m.canal.clone());
        let contar = move |r: Result<(), String>| {
            if let (Err(e), Some(c)) = (r, &canal) {
                c.falhou(e);
            }
        };
        match a {
            Acao::Ir(p, l) => self.ir(p, &l),
            Acao::Abrir(u) => q.depois("abrir", move |_| contar(escrita::abrir(&u))),
            Acao::MostrarNaPasta(p) => q.depois("mostrar na pasta", move |_| contar(escrita::mostrar_na_pasta(&p))),
            Acao::Copiar(t, aviso) => self.dizer(q.agora, if copiar(&t) { aviso } else { t!("Couldn't copy") }, None),
            Acao::Reler => self.recarregar = true,
            Acao::Tela(p) if self.d.telas.as_ref().is_some_and(|t| p.a_toa(t)) => {}
            Acao::Atalho(p) => self.fazer_atalho(q, p),
            Acao::Barra(p) => self.fazer_barra(q, p),
            Acao::Voz(p) => self.fazer_voz(q, p),
            Acao::Padrao(k, e) => self.por_padrao(q, k, e),
            Acao::EscolherPrograma(k) => {
                let Some(c) = self.motor.as_ref().map(|m| m.canal.clone()) else { return };
                q.depois("escolher programa", move |p| {
                    if let Some(a) = atalhos_tela::escolher(p, false, true) {
                        c.mandar(Novidade::Programa(k, a));
                    }
                });
            }
            Acao::Confirmar(c) => self.pergunta = Some(c),
            Acao::EscolherPapel => {
                let Some(c) = self.motor.as_ref().map(|m| m.canal.clone()) else { return };
                let atual = self.d.visual.as_ref().map(|v| v.papel.caminho.clone()).unwrap_or_default();
                q.depois("escolher imagem", move |p| {
                    if let Some(f) = aparencia_tela::escolher_imagem(p, &atual) {
                        c.mandar(Novidade::Escolhido(f));
                    }
                });
            }
            Acao::Placa(u, c) => {
                if self.modo != Modo::Real {
                    self.placas[u as usize] = c;
                    return;
                }
                if escrita::permitido().is_err() {
                    return;
                }
                let (Some(chave), Some(m)) = (c, &self.motor) else {
                    self.placas[u as usize] = None;
                    q.depois("gravar a placa de vídeo", move |_| gpu::escolher(u, None));
                    return;
                };
                // Só troca depois que ela provar que responde: uma placa travada congelaria todos os nossos programas.
                self.testando_placa = Some(u);
                m.canal.rodar(move |canal| {
                    let bom = gpu::responde(&chave);
                    if bom {
                        gpu::escolher(u, Some(&chave));
                    }
                    canal.mandar(Novidade::Placa(u, bom.then_some(chave)));
                });
            }
            Acao::AvisarVersao(sim) => {
                self.avisa_versao = sim;
                if self.modo == Modo::Real && escrita::permitido().is_ok() {
                    q.depois("aviso de versão nova", move |_| winshell::atualizacao::por_avisa(sim));
                }
            }
            Acao::ProcurarVersao => {
                let real = self.modo == Modo::Real;
                q.depois("procurar versão nova", move |_| {
                    contar(if !real || winshell::atualizacao::abrir_janela() { Ok(()) } else { Err(t!("The winshell installer isn't next to the other programs. Install winshell again.").into()) });
                });
            }
            Acao::Idioma(i) => {
                if self.modo == Modo::Real && escrita::permitido().is_ok() {
                    winshell::idioma::escolher(i);
                    self.ler_idioma();
                    winshell::ui::janela::avisar_aparencia();
                    // Nomes que vieram prontos do motor voltam no idioma novo.
                    self.pedidos.push(Acao::Reler);
                    q.depois("título", |p| p.titulo(t!("Settings")));
                }
            }
            Acao::Aparencia(ap) => {
                // `ap_vista` fica com a de antes: a nossa vale até a janela receber a gravada. Sem isso a tela voltava atrás por um quadro.
                self.ap = ap;
                if self.modo == Modo::Real {
                    q.depois("gravar aparência", move |_| {
                        if escrita::permitido().is_ok() {
                            ap.gravar();
                        }
                    });
                }
            }
            a => {
                self.adiantar(&a, q.agora);
                if let Some(m) = &mut self.motor {
                    m.pedir(&a);
                }
            }
        }
        q.animar();
    }
    /// Mostra já o resultado esperado. Se o Windows recusar, o estado de verdade chega e corrige.
    fn adiantar(&mut self, a: &Acao, agora: f64) {
        match a {
            Acao::Som(p) => self.som.adiantar(&mut self.d, p, agora),
            Acao::Brilho(s, v) => {
                self.tela.mexeu(agora);
                self.d.brilhos.insert(s.clone(), brilho::Brilho::Valor(*v));
            }
            Acao::Visual(visual::Pedido::Claro(c)) => {
                if let Some(v) = &mut self.d.visual {
                    v.claro = *c;
                }
            }
            Acao::Visual(visual::Pedido::Encaixe(i)) => {
                if let Some(v) = &mut self.d.visual {
                    v.papel.ajuste = *i;
                }
            }
            Acao::Partida(partida::Pedido::Ligar(i, l)) => {
                if let Some(x) = self.d.partida.as_mut().and_then(|e| e.itens.iter_mut().find(|x| x.id == *i)) {
                    x.ativo = *l;
                }
            }
            Acao::Radio(radios::Pedido::Ligar(q, l)) => {
                if let Some(r) = &mut self.d.radios {
                    let v = if *l { radios::Situacao::Ligado } else { radios::Situacao::Desligado };
                    match q {
                        radios::Qual::Bluetooth => r.bluetooth = v,
                        radios::Qual::Wifi => r.wifi = v,
                    }
                }
            }
            Acao::Tela(p) if p.experimenta() => self.tela.experiencia = true,
            Acao::Tela(monitor::Pedido::Hdr(s, l)) => {
                if let Some(m) = self.d.telas.as_mut().and_then(|t| t.iter_mut().find(|m| m.saida == *s)) {
                    m.hdr = if *l { monitor::Hdr::Ligado } else { monitor::Hdr::Desligado };
                }
            }
            _ => {}
        }
    }
    /// Avisa quem mede ao vivo se alguém está olhando, e lê o que a página precisa.
    fn olhar(&mut self) {
        let agora = (self.pagina, !self.minimizada);
        if self.visivel == Some(agora) && !self.recarregar && !self.ativou {
            return;
        }
        let nova = self.visivel != Some(agora);
        self.visivel = Some(agora);
        let (p, v) = agora;
        let tudo = self.recarregar;
        self.pedidos.push(Acao::Som(som::Pedido::Ver(v && p == Pagina::Som)));
        self.pedidos.push(Acao::Rede(rede::Pedido::Ver(v && p == Pagina::Rede)));
        if v {
            match p {
                Pagina::Partida => {
                    self.pedidos.push(Acao::Partida(partida::Pedido::Completo));
                    // O Gerenciador de Tarefas e a tela do Windows mudam as mesmas marcas.
                    self.pedidos.push(Acao::Partida(if tudo { partida::Pedido::Reler } else { partida::Pedido::Marcas }));
                }
                Pagina::Aparencia => {
                    self.ler_idioma();
                    if tudo || !nova {
                        self.figuras.reler();
                        self.pedidos.push(Acao::Visual(visual::Pedido::Reler));
                    }
                }
                Pagina::Som => {
                    if tudo {
                        self.pedidos.push(Acao::Som(som::Pedido::Reler));
                    }
                }
                Pagina::Tela => {
                    if tudo {
                        self.pedidos.push(Acao::Tela(monitor::Pedido::Reler));
                    }
                    // As teclas do notebook e os botões do monitor mudam o brilho sem avisar.
                    self.ler_brilho();
                }
                Pagina::Rede => {
                    if tudo {
                        self.pedidos.push(Acao::Rede(rede::Pedido::Reler));
                        self.pedidos.push(Acao::Radio(radios::Pedido::Reler));
                    }
                    if nova || tudo {
                        self.pedidos.push(Acao::Wifi(wifi::Pedido::Procurar));
                    }
                }
                Pagina::Pc => self.pedidos.push(Acao::LerPc),
                Pagina::Aplicativos => self.pedidos.push(Acao::LerPadroes),
                Pagina::Atalhos => self.ler_atalhos(),
                Pagina::Voz => {
                    self.ler_atalhos();
                    self.ler_voz();
                }
                Pagina::Janelas => {
                    self.ler_atalhos();
                    self.ler_rolagem();
                }
                Pagina::Barra => self.ler_plugins(),
                Pagina::Windows => self.pedidos.push(Acao::LerWindows),
            }
        }
        self.ativou = false;
        self.recarregar = false;
    }
}

impl App for Ajustes {
    fn quadro(&mut self, q: &mut Quadro) {
        if self.motor.is_none() {
            self.motor = Some(motor::Motor::novo(self.modo, q.punho, &mut self.figuras));
            match self.inicial.take() {
                Some(busca::Destino::Linha(p, l)) => {
                    self.pagina = p;
                    self.ir(p, &l);
                }
                Some(busca::Destino::Windows(u)) => self.pedir(Acao::Abrir(u.into())),
                None => {}
            }
        }
        // Outro programa pode mudar a aparência; a nossa cópia vale enquanto a gravação não volta.
        if self.ap_vista.is_none_or(|a| a != q.t.ap) {
            self.ap = q.t.ap;
            self.ap_vista = Some(q.t.ap);
        }
        if self.ap != q.t.ap {
            q.t = Tema::de(self.ap);
        }
        self.receber(q);
        self.cuidar_do_brilho(q);
        if let Some(s) = self.som.assentar(&mut self.d, q.agora) {
            q.acordar_em(s);
        }
        self.olhar();
        self.moldura(q);
        let mut n = 0;
        while !self.pedidos.is_empty() && n < 8 {
            n += 1;
            for a in std::mem::take(&mut self.pedidos) {
                self.fazer(q, a);
            }
        }
    }
    fn dispositivo_novo(&mut self) {}
    fn fechar(&mut self, _: Punho) -> bool {
        if self.d.confirmar.is_some() || self.tela.experiencia {
            if let Some(m) = &mut self.motor {
                m.desfazer_tela();
            }
        }
        true
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, l: isize) -> Option<isize> {
        use windows::Win32::UI::WindowsAndMessaging::*;
        match m {
            _ if m == winshell::rolagem::aviso() || m == winshell::barra::aviso() => {
                self.ler_rolagem();
                p.redesenhar();
            }
            WM_COPYDATA => {
                let d = unica::pagina(l)?;
                match busca::destino(&d) {
                    Some(busca::Destino::Linha(g, linha)) => self.ir(g, &linha),
                    Some(busca::Destino::Windows(u)) => self.pedir(Acao::Abrir(u.into())),
                    None => {}
                }
                p.redesenhar();
                return Some(1);
            }
            WM_SIZE => {
                let mini = w == SIZE_MINIMIZED as usize;
                if mini != self.minimizada {
                    self.minimizada = mini;
                    p.redesenhar();
                    if mini {
                        self.olhar();
                        for a in std::mem::take(&mut self.pedidos) {
                            if let Some(m) = &mut self.motor {
                                m.pedir(&a);
                            }
                        }
                    }
                }
            }
            WM_ACTIVATE => {
                if w & 0xffff != 0 {
                    self.ativou = true;
                } else {
                    self.parar_de_gravar();
                }
                p.redesenhar();
            }
            WM_DISPLAYCHANGE => {
                self.pedidos.push(Acao::Tela(monitor::Pedido::Reler));
                p.redesenhar();
            }
            WM_SETTINGCHANGE => {
                if self.modo == Modo::Real {
                    winshell::ui::parede::acompanhar();
                }
                self.pedidos.push(Acao::Visual(visual::Pedido::Reler));
                p.redesenhar();
            }
            WM_DEVICECHANGE => {
                self.pedidos.push(Acao::Radio(radios::Pedido::Reler));
                self.pedidos.push(Acao::Wifi(wifi::Pedido::Reler));
                if self.pagina == Pagina::Pc {
                    self.pedidos.push(Acao::LerPc);
                }
                p.redesenhar();
            }
            WM_POWERBROADCAST => {
                if self.pagina == Pagina::Pc {
                    self.pedidos.push(Acao::LerPc);
                    p.redesenhar();
                }
            }
            _ => {}
        }
        None
    }
}

fn main() -> windows::core::Result<()> {
    let roteiro = std::env::args_os().any(|a| a == "--roteiro");
    if roteiro {
        escrita::so_leitura();
    }
    let mut args = ui_argumentos();
    if let [modo, chave] = &args[..] {
        if modo == "--testar-placa" {
            std::process::exit(gpu::testar(chave));
        }
    }
    let exemplo = cfg!(debug_assertions) && args.iter().any(|a| a == "--exemplo");
    args.retain(|a| a != "--exemplo");
    if exemplo {
        escrita::so_leitura();
    }
    let pedido = args.join(" ");
    let _unica = if roteiro {
        None
    } else {
        match unica::tomar(&pedido) {
            unica::Vez::Minha(m) => Some(m),
            unica::Vez::DeOutra => return Ok(()),
        }
    };
    winshell::ui::adiantar();
    // O cartão do tema do papel de parede já aparece com as cores dele.
    if !exemplo && !roteiro {
        winshell::ui::parede::acompanhar();
    }
    rodar(
        Opcoes {
            classe: unica::CLASSE,
            titulo: t!("Settings"),
            l: 1152.0,
            a: 752.0,
            min: (720.0, 560.0),
            lembrar: Some("Ajustes"),
            marca: Some((ic::AJUSTES, AZUL)),
            ..Default::default()
        },
        Ajustes::novo(if exemplo { Modo::Exemplo } else { Modo::Real }, busca::destino(&pedido).filter(|_| !pedido.is_empty())),
    )
}
use winshell::ui::{argumentos as ui_argumentos, janela::copiar};
