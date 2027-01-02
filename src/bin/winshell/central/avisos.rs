//! O que fazer com cada aviso do Windows: janelas que mudam, ícones da bandeja, minuto, bateria, aparência, monitor e Explorer.
use super::*;
use crate::motor::{ajudante, mover, ponteiro};
use winshell::atualizacao;

impl Central {
    pub(super) fn reler(&self) {
        let l = self.rastro.borrow_mut().ler();
        let f = janelas::da_frente();
        let eu = frente_da_casa();
        // Uma janela nossa na frente não tira a marca do programa que você estava usando.
        let mudou = self.com(|e| {
            let f = if eu { e.frente } else { f };
            let antes = decisoes::vista(e);
            e.por_janelas(l, f) && decisoes::vista(e) != antes
        });
        if mudou == Some(true) {
            self.redesenhar();
        }
        self.faixa_reler();
    }
    pub(super) fn da_frente(&self) {
        self.vigia.borrow_mut().seguir_frente(janelas::da_frente());
        self.ver_tela_cheia();
        self.faixa_frente();
        self.reler_logo();
        self.largar_teclado(true);
    }
    pub(super) fn chamar(&self, h: isize) {
        if self.com(|e| e.janelas.iter().all(|j| j.h != h)) == Some(true) {
            self.reler();
        }
        if self.com(|e| {
            let nova = e.frente != h && e.janelas.iter().any(|j| j.h == h) && e.piscando.iter().all(|p| p.0 != h);
            if nova {
                let t = e.agora;
                e.piscando.push((h, t));
            }
            nova
        }) == Some(true)
        {
            self.trazer_barra();
            self.em(RECOLHER, 4200);
        }
    }
    pub(super) fn ler_icones(&self) {
        // Com a barra ocupada eles esperam na fila, em vez de se perder.
        if self.e.try_borrow_mut().is_err() {
            self.postar(bandeja::CHEGARAM, 0, 0);
            return;
        }
        let v = bandeja::chegaram();
        if v.is_empty() {
            return;
        }
        let forma = |e: &Estado| {
            let (a, b) = e.icones_da_bandeja();
            (
                a.iter()
                    .map(|i| {
                        let i = &e.bandeja.icones[*i];
                        (i.dono, i.id, i.imagem.as_ref().map(|r| Rc::as_ptr(r) as usize))
                    })
                    .collect::<Vec<_>>(),
                b.len(),
            )
        };
        let Some((mudou, painel)) = self.com(|e| {
            let antes = forma(e);
            let m = e.bandeja.receber(v);
            (m && forma(e) != antes, m && e.aberto(&Painel::Bandeja))
        }) else {
            return;
        };
        if mudou {
            if let Some(b) = self.barra.get() {
                b.redesenhar();
            }
        }
        if painel {
            self.redesenhar();
        }
        self.vigiar_donos();
    }
    pub(super) fn vigiar_donos(&self) {
        let mut l: Vec<u32> = self.com(|e| e.bandeja.icones.iter().map(|i| bandeja::processo(i.dono)).collect()).unwrap_or_default();
        l.sort_unstable();
        l.dedup();
        if *self.donos.borrow() != l {
            self.vigia.borrow_mut().seguir_donos(&l);
            *self.donos.borrow_mut() = l;
        }
    }
    pub(super) fn minuto(&self) {
        if self.com(|e| e.relogio()) == Some(true) {
            self.redesenhar();
        }
        self.em(MINUTO, tempo::ate_o_minuto());
        self.energia();
        // As imagens que se revezam nem sempre avisam.
        self.seguir_parede();
        if self.manda() {
            self.cuidar_copias();
            self.cuidar_voz();
            self.guardar_lugar();
            self.em(RESERVA, 700);
            self.procurar_versao();
        }
    }
    /// No máximo uma vez por dia, em outra linha. Sem resposta, tenta de novo dali a um tempo: o PC pode ter acabado de ligar.
    fn procurar_versao(&self) {
        const DE_NOVO: u64 = 15 * 60;
        if self.perguntou.get().is_some_and(|t| t.elapsed().as_secs() < DE_NOVO) || !atualizacao::na_hora() {
            return;
        }
        self.perguntou.set(Some(Instant::now()));
        // Quem acha avisa todas as nossas janelas, e esta relê.
        let _ = std::thread::Builder::new().name("versao".into()).spawn(atualizacao::procurar);
    }
    pub(super) fn por_novidade(&self) {
        if self.modo == Modo::Ensaio {
            return;
        }
        let nova = atualizacao::oferecida();
        if self.com(|e| std::mem::replace(&mut e.nova, nova) != nova) == Some(true) {
            self.redesenhar();
        }
    }
    /// As cores do papel de parede, quando o tema é esse. Sem mudança na imagem, custa uma pergunta ao disco, em outra linha.
    pub(super) fn seguir_parede(&self) {
        if self.manda() && self.com(|e| e.ap.tema == winshell::ui::temas::PAREDE) == Some(true) {
            winshell::ui::parede::acompanhar();
        }
    }
    /// A barra do Explorer escondida e a nossa bandeja à frente da dele.
    pub(super) fn guardar_lugar(&self) {
        let perdeu = self.bandeja_na_frente();
        if self.manda() {
            nativa::manter_escondida();
            // Enquanto a do Explorer esteve na frente, foi ela quem recebeu os ícones. Pedir faz cada programa trabalhar: no máximo um por minuto.
            if perdeu && self.pedido.get().is_some_and(|t| t.elapsed().as_secs() >= 60) {
                self.tentativas.set(0);
                self.em(PEDIR, 500);
            }
        }
    }
    /// O lançador antecipa a troca. A primeira janela também cobre a partida a frio do ChatGPT
    /// e a abertura por fora do winshell. Cada aviso renova o mesmo relógio.
    pub(super) fn ceder_bandeja(&self) {
        if bandeja::ceder(self.bandeja.get()) {
            self.cedida.set(true);
            self.em(RETOMAR_BANDEJA, 1500);
        }
    }
    fn retomar_bandeja(&self) {
        if self.cedida.replace(false) {
            self.bandeja_na_frente();
            // Os programas podem ter mandado ícones só ao Explorer durante a troca.
            if self.manda() {
                self.tentativas.set(0);
                self.pedir_icones();
            }
        }
    }
    /// Põe a nossa bandeja à frente. Devolve se ela tinha ficado para trás.
    fn bandeja_na_frente(&self) -> bool {
        let b = self.bandeja.get();
        !self.cedida.get() && !b.is_invalid() && bandeja::manter_na_frente(b)
    }
    /// Os programas só respondem uma vez, a quem estiver na frente naquela hora: o pedido espera a nossa vez, e depois confere.
    fn pedir_icones(&self) {
        if self.cedida.get() {
            return;
        }
        self.bandeja_na_frente();
        if self.tentativas.get() < INSISTIR && !bandeja::na_frente(self.bandeja.get()) {
            self.tentativas.set(self.tentativas.get() + 1);
            self.em(PEDIR, 250);
            return;
        }
        self.pedido.set(Some(Instant::now()));
        bandeja::pedir_icones();
        self.em(CONFERIR, 1000);
    }
    /// O Windows às vezes perde o pedido, como logo depois de o winshell reabrir, e as janelas entrariam por baixo da barra.
    fn conferir_reserva(&self) {
        use lugares::Lado;
        let falta: Vec<(Punho, RECT, Lado)> = [(self.barra.get(), self.reservado.get(), Lado::Topo), (self.doca.get(), self.reservado_doca.get(), Lado::Baixo)]
            .into_iter()
            .filter_map(|(p, r, l)| Some((p?, r?, l)))
            .filter(|(_, r, l)| !lugares::reservada(*r, *l))
            .collect();
        if !self.manda() || falta.is_empty() {
            self.sem_reserva.set(0);
            return;
        }
        bandeja::com_a_do_explorer(self.bandeja.get(), || {
            for (p, r, l) in &falta {
                lugares::liberar(p.h);
                lugares::reservar(p.h, *r, *l);
            }
        });
        // Insiste por uns segundos; depois, uma vez por minuto.
        let n = self.sem_reserva.get().saturating_add(1);
        self.sem_reserva.set(n);
        if n < 8 {
            self.em(RESERVA, 1000);
        }
    }
    fn conferir_icones(&self) {
        if self.bandeja_na_frente() && self.tentativas.get() < INSISTIR {
            self.tentativas.set(self.tentativas.get() + 5);
            self.em(PEDIR, 250);
        }
    }
    /// O carregador foi ligado ou solto, ou a carga mudou. O Windows avisa da tomada na hora, mas só conta que está carregando um pouco depois,
    /// e disso não avisa: olha de novo daqui a pouco.
    fn avisou_energia(&self) {
        self.energia();
        self.olhadas.set(OLHADAS);
        self.em(ENERGIA, OLHAR_DE_NOVO);
    }
    pub(super) fn olhar_energia(&self) {
        self.energia();
        let n = self.olhadas.get().saturating_sub(1);
        self.olhadas.set(n);
        if n > 0 {
            self.em(ENERGIA, OLHAR_DE_NOVO);
        }
    }
    pub(super) fn energia(&self) {
        let b = sistema::bateria();
        if self.com(|e| {
            let m = e.bateria != b;
            e.bateria = b;
            m
        }) == Some(true)
        {
            self.redesenhar();
        }
    }
    pub(super) fn por_aparencia(&self) {
        let a = Aparencia::ler();
        // O idioma pode ter mudado junto: os nossos programas mudam de nome.
        let nossos = crate::motor::apps::nossos();
        let mudou = self.com(|e| {
            for x in &mut e.catalogo {
                if let Some(n) = nossos.iter().find(|n| n.chave == x.chave) {
                    x.nome = n.nome.clone();
                }
            }
            let m = e.ap.barra_esconde != a.barra_esconde;
            e.ap = a;
            m
        });
        if mudou == Some(true) {
            self.lugar();
            if a.barra_esconde {
                self.em(RECOLHER, 1200);
            }
        }
        self.contornar();
        self.redesenhar();
    }

    pub(super) fn mensagem(self: &Rc<Self>, m: u32, w: usize, l: isize) -> Option<isize> {
        // No meio de um quadro o estado está em uso: a mensagem volta para a fila.
        if (WM_APP..WM_APP + 0x100).contains(&m) && self.e.try_borrow_mut().is_err() {
            self.postar(m, w, l);
            return Some(0);
        }
        if m == self.shell {
            let pisca = w & 0x8000 != 0;
            if w as u32 & 0x7FFF == HSHELL_REDRAW && pisca {
                self.chamar(l);
            }
            if w as u32 == HSHELL_REDRAW {
                self.juntar(JANELAS, 500);
            } else {
                self.reler_logo();
            }
            return Some(0);
        }
        // O Explorer reiniciou: ele esqueceu o espaço reservado e trouxe a barra dele de volta.
        if m == self.renasceu {
            if self.manda() {
                nativa::esconder();
                self.vigia.borrow_mut().seguir_nativa();
                self.guardar_lugar();
                self.reservado.set(None);
                self.reservado_doca.set(None);
                self.lugar();
                // O nosso próprio pedido também chega aqui; só o do Explorer precisa de outro.
                if self.pedido.get().is_some_and(|t| t.elapsed().as_secs() >= 5) {
                    self.tentativas.set(0);
                    self.em(PEDIR, 1500);
                }
            }
            return Some(0);
        }
        if m == self.aparencia {
            self.por_aparencia();
            return Some(0);
        }
        match m {
            MENU => self.tecla(w),
            recado::ESTADO => {
                let s = recado::Estado::de(w);
                self.com(|e| (e.copias.aberto, e.copias.parado) = (s.aberto, s.parado));
                if s.saindo {
                    self.em(COPIAS, 1500);
                } else if s.aberto {
                    self.trazer_barra();
                } else {
                    self.em(RECOLHER, 500);
                }
                self.redesenhar();
            }
            recado::NOVA => {
                self.com(|e| e.copias.novas = e.copias.novas.wrapping_add(1));
                self.redesenhar();
            }
            ATUALIZAR => self.atualizar(),
            LUGAR => self.lugar(),
            mover::MINIMO => {
                let min = (l as i32, (l as i64 >> 32) as i32);
                self.faixa_minimo(w as isize, min.0, min.1);
                self.encaixe_minimo(w as isize, min);
            }
            ponteiro::ANDOU => self.faixa_ponteiro(),
            ajudante::LIGOU => self.faixa_reler(),
            bandeja::CHEGARAM => self.ler_icones(),
            SAIU => self.em(if w == 1 { RECOLHER_DOCA } else { RECOLHER }, 500),
            CHEGOU => {
                if self.com(|e| e.receber()) == Some(true) {
                    self.redesenhar();
                }
            }
            FECHAR => {
                let painel = self.painel.get().is_some_and(|p| p.h.0 as isize == l);
                let barra = self.barra.get().is_some_and(|p| p.h.0 as isize == l);
                let visao = self.visao.get().is_some_and(|p| p.h.0 as isize == l);
                if self.com(|e| {
                    if painel {
                        e.fechar_painel();
                    }
                    if let Some(v) = e.visao.as_mut().filter(|_| visao) {
                        v.fechando = true;
                    }
                    let t = barra && std::mem::take(&mut e.teclado);
                    painel || visao || t
                }) == Some(true)
                {
                    self.em(RECOLHER, 500);
                    self.redesenhar();
                }
            }
            APPBAR => match w as u32 {
                ABN_POSCHANGED => self.lugar(),
                ABN_FULLSCREENAPP => self.juntar(CHEIA, 80),
                _ => {}
            },
            vigia::AVISO => match w {
                vigia::FRENTE => self.da_frente(),
                vigia::JANELAS => self.reler_logo(),
                vigia::TAMANHO => self.juntar(CHEIA, 120),
                vigia::NATIVA => self.juntar(NATIVA, 60),
                vigia::SKYDIVE if self.skydive.replace(l as u32) != l as u32 => self.ceder_bandeja(),
                vigia::TERMINOU => self.juntar(LIMPAR, 100),
                vigia::PEGOU => {
                    self.faixa_pegou(l);
                    self.encaixe_pegou(l);
                }
                vigia::SOLTOU => {
                    self.faixa_soltou(l);
                    self.encaixe_soltou(l);
                }
                vigia::MINIMIZOU => self.reler_logo(),
                vigia::ERGUER => janelas::trazer(l),
                _ => {}
            },
            WM_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.h), w);
                }
                self.armados.set(self.armados.get() & !(1u32.checked_shl(w as u32).unwrap_or(0)));
                match w {
                    MINUTO => self.minuto(),
                    ENERGIA => self.olhar_energia(),
                    JANELAS => {
                        self.reler();
                        self.ver_tela_cheia();
                    }
                    RECOLHER => self.talvez_recolher(),
                    RECOLHER_DOCA => self.talvez_recolher_doca(),
                    CHEIA => {
                        self.ver_tela_cheia();
                        self.faixa_maximizou();
                    }
                    NATIVA => self.guardar_lugar(),
                    RETOMAR_BANDEJA => self.retomar_bandeja(),
                    PEDIR => self.pedir_icones(),
                    CONFERIR => self.conferir_icones(),
                    COPIAS => self.cuidar_copias(),
                    VOZ => self.cuidar_voz(),
                    RESERVA => self.conferir_reserva(),
                    DEVOLVER => self.conferir_devolvidas(),
                    ENCAIXE => self.encaixe_arrastando(),
                    LIMPAR => {
                        if self.com(|e| e.bandeja.limpar()) == Some(true) {
                            self.redesenhar();
                        }
                        self.vigiar_donos();
                    }
                    SOLTAR => {
                        if let Some(p) = self.previas.get().filter(|p| !p.visivel()) {
                            self.previas.set(None);
                            self.escalas.borrow_mut().remove(&(p.h.0 as isize));
                            p.fechar();
                        }
                    }
                    _ => {}
                }
            }
            WM_DISPLAYCHANGE => self.lugar(),
            WM_TIMECHANGE => self.minuto(),
            _ if m == winshell::barra::aviso() => {
                self.com(|e| e.montar_barra());
                self.lugar();
            }
            _ if m == atualizacao::aviso() => self.por_novidade(),
            _ if m == winshell::atalhos::aviso() => teclado::reler(),
            _ if m == voz::recado::aviso() => {
                teclado::reler();
                self.voz_aberta.set(Default::default());
                self.em(VOZ, 300);
            }
            _ if m == winshell::rolagem::aviso() => {
                teclado::reler();
                self.ligar_rolagem();
            }
            WM_SETTINGCHANGE if nativa::aviso_do_encaixe(w) => {}
            WM_SETTINGCHANGE => {
                self.seguir_parede();
                self.vista_mudou();
                self.minuto();
                if self.tela.get().dpi != Tela::principal().dpi {
                    self.lugar();
                }
            }
            WM_POWERBROADCAST => {
                self.avisou_energia();
                if w as u32 == PBT_APMRESUMEAUTOMATIC {
                    teclado::refazer();
                    self.minuto();
                    self.lugar();
                }
                return Some(1);
            }
            // A sessão vai acabar: a barra do Windows volta antes.
            WM_ENDSESSION => {
                if w != 0 && self.manda() {
                    self.soltar_faixa(false);
                    nativa::devolver();
                }
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.h);
            },
            WM_DESTROY => self.acabar(),
            _ => return None,
        }
        Some(0)
    }
    /// Primeiro o Windows de volta como era, depois as nossas janelas.
    pub(super) fn acabar(&self) {
        unsafe {
            let _ = DeregisterShellHookWindow(self.h);
            self.soltar_faixa(true);
            self.ligar_encaixe(None);
            if let Some(b) = self.barra.get() {
                if self.reservado.take().is_some() {
                    lugares::liberar(b.h);
                }
            }
            if let Some(p) = self.doca.get().filter(|_| self.reservado_doca.take().is_some()) {
                lugares::liberar(p.h);
            }
            let t = self.bandeja.replace(HWND::default());
            if !t.is_invalid() {
                bandeja::fechar(t);
            }
            if self.manda() {
                nativa::devolver();
            }
            *self.vigia.borrow_mut() = Vigia::default();
            let l: Vec<Punho> = self.janelas().collect();
            self.barra.set(None);
            self.painel.set(None);
            self.previas.set(None);
            self.doca.set(None);
            self.visao.set(None);
            for p in l {
                let _ = DestroyWindow(p.h);
            }
            for b in [self.borda.replace(HWND::default()), self.borda_baixo.replace(HWND::default())] {
                if !b.is_invalid() {
                    let _ = DestroyWindow(b);
                }
            }
            // Com a barra do Windows de volta a área livre muda, e ele pode tirar do lugar as janelas que acabamos de devolver.
            for _ in 0..5 {
                if self.devolvidas.borrow().is_empty() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                self.conferir_devolvidas();
            }
            PostQuitMessage(0);
        }
    }
}
