//! A barra inteira na memória, com um PC de mentira: o que se vê, o que o teclado alcança e o que cada clique pede. Nada daqui chega ao
//! Windows: o que as telas pedem só fica anotado.
use crate::{
    acao::Acao,
    amostra,
    estado::{Estado, Modo, Painel, Previa, Visao},
    mesa::Mesa,
    motor::{
        aparelhos::Radio,
        janelas::Janela,
        midia::Comando,
        sistema::{Bateria, Energia},
        Entrada,
    },
    telas,
};
use winshell::{
    atalhos::Fixo,
    barra::Barra,
    plugins::Plugin,
    rolagem,
    transferencia::ensaio::{self, Copiado},
    ui::{roteiro::Palco, *},
};

/// A tela toda com os dados de exemplo. O palco vem por último porque a placa de vídeo sai depois do programa.
struct Tela {
    m: Mesa,
    p: Palco,
}
impl Tela {
    fn nova() -> Tela {
        Tela::com(1366.0, 768.0, |_| {})
    }
    fn do_mac() -> Tela {
        Tela::com(1366.0, 768.0, jeito_mac)
    }
    /// A barra com os programas nela, que é um módulo à parte.
    fn com_programas() -> Tela {
        Tela::com(1366.0, 768.0, poe_programas)
    }
    /// Os dados do exemplo outra vez, na mesma tela: criar outra leva muito mais tempo.
    fn de_novo(&mut self, arruma: impl FnOnce(&mut Estado)) {
        self.m = Mesa::nova(exemplo(arruma));
        self.mandar("vidro 1; sai; assenta");
    }
    fn com(l: f32, a: f32, arruma: impl FnOnce(&mut Estado)) -> Tela {
        let mut p = Palco::novo(Opcoes { l, a, tipo: Tipo::Flutuante { foco: true }, ..Default::default() });
        let e = exemplo(|_| {});
        // Os nomes dos exemplos são de programas e aparelhos da pessoa: podem estar em qualquer idioma.
        p.da_pessoa = e.catalogo.iter().map(|a| a.nome.clone()).chain(e.janelas.iter().map(|j| j.titulo.clone())).chain(e.saidas.iter().map(|s| s.nome.clone())).collect();
        let mut t = Tela { m: Mesa::nova(exemplo(arruma)), p };
        t.mandar("assenta");
        t
    }
    #[track_caller]
    fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.m, r);
    }
    /// O que as telas pediram desde a última pergunta, fora as preferências guardadas.
    fn pediram(&mut self) -> Vec<Acao> {
        self.m.feitas.drain(..).filter(|a| !matches!(a, Acao::Guardar(..))).collect()
    }
    fn abrir(&mut self, p: Painel) {
        self.m.e.abrir_painel(p);
        self.mandar("assenta");
    }
    #[track_caller]
    fn onde(&self, nome: &str) -> Ret {
        self.p.peca(nome).unwrap_or_else(|| panic!("sem {nome}")).0
    }
    /// Anda com a seta pela barra até a peça `nome`.
    #[track_caller]
    fn leva_o_foco(&mut self, nome: &str) {
        for _ in 0..60 {
            self.mandar("tecla dir");
            if self.p.foco() == Some(nome) {
                return;
            }
        }
        panic!("o teclado não chega a {nome}");
    }
    /// Um ponto da barra sem módulo nenhum.
    fn vazio_da_barra(&self) -> (f32, f32) {
        let y = self.m.e.dock.a / 2.0;
        let livre = |x: f32| self.p.pecas().rev().find(|p| p.1.contem((x, y))).is_some_and(|p| p.0 == t!("Bar"));
        let x = (0..self.m.e.monitor.0 as i32).map(|x| x as f32).find(|x| livre(*x) && livre(*x + 8.0)).expect("a barra não tem lugar vazio");
        (x + 4.0, y)
    }
}
fn exemplo(arruma: impl FnOnce(&mut Estado)) -> Estado {
    let mut e = Estado::novo(false, true);
    amostra::por(&mut e);
    e.rede.nome = "Casa".into();
    arruma(&mut e);
    e
}
fn poe_programas(e: &mut Estado) {
    e.barra.por("programas", Some(0));
}
fn jeito_mac(e: &mut Estado) {
    e.modo = rolagem::Modo::Mac;
    e.barra = Barra::do_mac();
}

// A barra ----------------------------------------------------------------------------------------------------------------------
/// O clique no fundo da barra fecha o painel e acaba ali: a tecla Windows, logo depois, abre de novo.
#[test]
fn depois_de_um_clique_na_barra_a_tecla_abre_o_lancador() {
    let mut t = Tela::nova();
    for p in [Painel::Iniciar, Painel::Relogio] {
        t.abrir(p.clone());
        let (x, y) = t.vazio_da_barra();
        t.mandar(&format!("clique {x} {y}; assenta; passa 500"));
        assert_eq!(t.m.e.painel, None, "{p:?}");
        t.m.e.alternar_painel(p.clone());
        assert!(t.m.e.aberto(&p), "{p:?}: a primeira tecla não fez nada");
        t.mandar("tecla esc; assenta");
    }
}

/// Aberto de novo enquanto sumia, o painel é a mesma janela, já sem o teclado: a central precisa saber que ele foi aberto outra vez.
#[test]
fn painel_reaberto_pede_o_teclado_de_novo() {
    let mut t = Tela::nova();
    t.abrir(Painel::Iniciar);
    assert!(std::mem::take(&mut t.m.e.quer_teclado));
    t.m.e.fechar_painel();
    t.mandar("passa 50");
    assert!(t.m.e.painel.is_some() && !t.m.e.quer_teclado, "ainda está sumindo");
    t.m.e.alternar_painel(Painel::Iniciar);
    assert!(t.m.e.aberto(&Painel::Iniciar) && t.m.e.quer_teclado);
    t.mandar("assenta; texto calc; tecla enter");
    assert_eq!(t.pediram(), [Acao::Abrir { alvo: "cal".into(), admin: false }]);
}

// O lançador -------------------------------------------------------------------------------------------------------------------
#[test]
fn clique_duplo_no_lancador_abre_uma_vez() {
    for gesto in ["clique_em", "duplo_em"] {
        let mut t = Tela::nova();
        t.abrir(Painel::Iniciar);
        t.mandar(&format!("texto calc; assenta; {gesto} Calculator, Aplicativo; assenta"));
        assert_eq!(t.pediram(), [Acao::Abrir { alvo: "cal".into(), admin: false }], "{gesto}");
        assert_eq!(t.m.e.painel, None);
    }
}
/// O lançador que some não responde mais: nem Enter duas vezes, nem letra, nem Esc.
#[test]
fn painel_que_some_nao_recebe_mais_nada() {
    let mut t = Tela::nova();
    t.abrir(Painel::Iniciar);
    t.mandar("texto calc; assenta; tecla enter; tecla enter; repete enter; texto x; tecla esc; assenta");
    assert_eq!(t.pediram(), [Acao::Abrir { alvo: "cal".into(), admin: false }]);
}
#[test]
fn janela_fechada_sai_da_lista_do_lancador() {
    let mut t = Tela::nova();
    t.m.e.abrir_lancador(Modo::Janelas);
    t.mandar("assenta; tecla dir; tecla dir; assenta");
    let escolhida = |t: &Tela| t.m.e.iniciar.itens.get(t.m.e.iniciar.escolhido).map(|i| i.nome().to_string());
    assert_eq!(escolhida(&t).as_deref(), Some("Reading"));
    // O Windows conta que outra janela fechou: a escolhida continua a mesma, no lugar novo.
    let l: Vec<_> = t.m.e.janelas.iter().filter(|j| j.h != 2).cloned().collect();
    t.m.e.por_janelas(l, 1);
    assert_eq!((t.m.e.iniciar.itens.len(), escolhida(&t).as_deref()), (5, Some("Reading")));
    // Fecha a escolhida: a lista encolhe e a seguinte toma o lugar.
    t.mandar("tecla shift+del; repete shift+del; repete shift+del");
    assert_eq!(t.pediram(), [Acao::Fechar(vec![3])], "a tecla segurada não fecha as outras");
    let l: Vec<_> = t.m.e.janelas.iter().filter(|j| j.h != 3).cloned().collect();
    t.m.e.por_janelas(l, 1);
    assert_eq!((t.m.e.iniciar.itens.len(), escolhida(&t).as_deref()), (4, Some("Map")));
    t.mandar("assenta");
    assert!(!t.p.nomes().iter().any(|n| n.starts_with("Reading") || n.starts_with("Research")));
}
/// A conta copiada avisa e sai. Com a área de transferência presa por outro programa, o lançador diz que não deu e fica, para tentar de novo.
#[test]
fn a_conta_so_diz_copiado_se_copiou() {
    let mut t = Tela::nova();
    t.abrir(Painel::Iniciar);
    ensaio::presa();
    t.mandar("texto 12*12; assenta; tecla enter; passa 100");
    assert_eq!((ensaio::tem(), t.m.e.iniciar.copiou.map(|c| c.0)), (Copiado::Nada, Some(false)));
    t.mandar("passa 4000; assenta");
    assert!(t.m.e.aberto(&Painel::Iniciar) && t.m.e.iniciar.copiou.is_none());
    assert_eq!(t.m.e.iniciar.campo.texto(), "12*12");
    ensaio::com(None);
    t.mandar("tecla ctrl+c; passa 100");
    assert_eq!((ensaio::tem(), t.m.e.iniciar.copiou.map(|c| c.0)), (Copiado::Texto("144".into()), Some(true)));
    t.mandar("passa 1000; assenta");
    assert_eq!(t.m.e.painel, None);
    assert_eq!(t.pediram(), [Acao::Copiar("144".into()), Acao::Copiar("144".into()), Acao::Devolver]);
}
/// Quem segura o Enter em "Desligar" não pode confirmar a pergunta que ele mesmo abriu.
#[test]
fn desligar_sempre_espera_outro_enter() {
    for x in [Energia::Desligar, Energia::Reiniciar, Energia::Sair] {
        for do_menu in [false, true] {
            let mut t = if do_menu { Tela::do_mac() } else { Tela::nova() };
            if do_menu {
                t.abrir(Painel::Sistema);
                while t.p.foco() != Some(x.nome()) {
                    t.mandar("tecla baixo");
                }
            } else {
                t.m.e.abrir_lancador(Modo::Energia);
                t.mandar(&format!("assenta; texto {}; assenta", x.nome()));
            }
            t.mandar("tecla enter; repete enter; repete enter; repete espaco; assenta; repete enter");
            assert_eq!((t.pediram(), t.m.e.iniciar.confirmar), (vec![], Some(x)), "pelo menu: {do_menu}");
            t.mandar("tecla enter; assenta");
            assert_eq!((t.pediram(), &t.m.e.painel), (vec![Acao::Energia(x)], &None), "pelo menu: {do_menu}");
        }
    }
}

// As prévias -------------------------------------------------------------------------------------------------------------------
/// A última janela de um programa, fechada pela prévia dele: sem o programa não há mais o que mostrar, e uma prévia esquecida aberta
/// deixaria a barra, ou o Dock, à mostra para sempre.
#[test]
fn fechar_a_ultima_janela_fecha_a_previa() {
    for monta in [Tela::com_programas, Tela::do_mac] {
        let mut t = monta();
        // Um programa aberto que não está fixado: a vaga dele vai embora com a janela.
        let mut l = t.m.e.janelas.clone();
        l.push(Janela { h: 9, titulo: "Chess".into(), chave: "xadrez.exe".into(), z: 9 });
        t.m.e.por_janelas(l, 9);
        t.mandar("assenta; rato_em xadrez; passa 700; assenta; clique_em Fechar Chess");
        assert_eq!(t.pediram(), [Acao::Fechar(vec![9])]);
        assert!(t.m.e.previa.aberta);
        let l: Vec<_> = t.m.e.janelas.iter().filter(|j| j.h != 9).cloned().collect();
        t.m.e.por_janelas(l, 1);
        t.mandar("assenta; passa 2000; assenta");
        assert!(!t.m.e.previa.aberta, "jeito macOS: {}", t.m.e.mac());
    }
}
/// De um programa fixado a prévia continua: volta a ser só o nome dele.
#[test]
fn previa_de_programa_fixado_vira_nome() {
    let mut t = Tela::com_programas();
    t.mandar("rato_em Terminal; passa 700; assenta; clique_em Fechar Terminal");
    assert_eq!(t.pediram(), [Acao::Fechar(vec![5])]);
    let l: Vec<_> = t.m.e.janelas.iter().filter(|j| j.h != 5).cloned().collect();
    t.m.e.por_janelas(l, 1);
    t.mandar("assenta");
    assert!(!t.p.tem("Fechar Terminal"));
    // O ponteiro ficou onde estava o X, longe do nome e do ícone: a prévia se despede sozinha.
    t.mandar("passa 1500; assenta");
    assert!(!t.m.e.previa.aberta);
}

// A roda ----------------------------------------------------------------------------------------------------------------------
/// O touchpad manda a roda em frações. Um passo só conta quando elas somam um inteiro: um gesto curto não pode atravessar o ano.
#[test]
fn no_touchpad_a_roda_anda_um_passo_por_vez() {
    let gira = |t: &mut Tela, n: &str, v: f32, vezes: usize| {
        let (x, y) = t.onde(n).meio();
        t.mandar(&format!("roda {x} {y} {v}; ").repeat(vezes));
    };
    // O calendário.
    let mut t = Tela::nova();
    t.abrir(Painel::Relogio);
    gira(&mut t, "Próximo mês", -0.1, 9);
    assert_eq!(t.m.e.mes, 0, "ainda não deu um passo");
    gira(&mut t, "Próximo mês", -0.1, 3);
    assert_eq!(t.m.e.mes, 1);
    gira(&mut t, "Próximo mês", 1.0, 1);
    assert_eq!(t.m.e.mes, 0, "virar o sentido não gasta o que sobrou do outro");
    // As áreas de trabalho, as janelas de um programa e a faixa.
    let mut t = Tela::com_programas();
    gira(&mut t, "Área 2", -0.1, 12);
    assert_eq!(t.pediram(), [Acao::Area(0, 1)]);
    gira(&mut t, "Browser", -0.1, 12);
    assert_eq!(t.pediram(), [Acao::Trazer(2)]);
    let mut t = Tela::com(1366.0, 768.0, |e| {
        e.modo = rolagem::Modo::Rolar;
        e.por_areas(Some((3, 1)));
    });
    gira(&mut t, "Projects", 0.1, 12);
    assert_eq!(t.pediram(), [Acao::Faixa(Fixo::Esquerda)]);
    // Um plugin que usa a roda.
    let mut t = Tela::com(1366.0, 768.0, |e| {
        e.rodando.de_mentira(Plugin { chave: "clima".into(), sobe: "mais".into(), desce: "menos".into(), ..Default::default() })
    });
    gira(&mut t, "21 °C", 0.1, 12);
    gira(&mut t, "21 °C", -0.25, 4);
    assert_eq!(t.pediram(), ["mais", "menos"].map(|f| Acao::Plugin("clima".into(), f.into())));
}

// Os menus ---------------------------------------------------------------------------------------------------------------------
/// O menu nasce sob a peça e fica ali, mesmo que ela suma da barra com ele aberto.
#[test]
fn menu_aberto_nao_sai_do_lugar() {
    // Só o título da janela da frente está na barra, e a frente muda.
    let mut t = Tela::nova();
    t.mandar("direito_em Projects; assenta");
    let antes = t.onde("Abrir outra");
    let l = t.m.e.janelas.clone();
    t.m.e.por_janelas(l, 5);
    t.mandar("assenta");
    assert!(t.p.tem("Terminal") && !t.p.tem("Projects"));
    assert_eq!(t.onde("Abrir outra"), antes);
    // Ao sumir ele também não salta: nem da barra, nem do Dock.
    for monta in [Tela::com_programas, Tela::do_mac] {
        let mut t = monta();
        let mut l = t.m.e.janelas.clone();
        l.push(Janela { h: 9, titulo: "Chess".into(), chave: "xadrez.exe".into(), z: 9 });
        t.m.e.por_janelas(l.clone(), 1);
        t.mandar("assenta; direito_em xadrez; assenta");
        let antes = telas::lugar(&t.m.e, &Painel::Programa("xadrez.exe".into()), (292.0, 300.0));
        l.pop();
        t.m.e.por_janelas(l, 1);
        t.mandar("passa 40");
        assert!(t.m.e.fechando, "ainda está sumindo");
        assert_eq!(telas::lugar(&t.m.e, &Painel::Programa("xadrez.exe".into()), (292.0, 300.0)), antes);
        t.mandar("assenta");
        assert_eq!(t.m.e.painel, None);
    }
}
/// Com todos os ícones da bandeja na barra não há seta: quem quiser esconder um deles chega à escolha pelo menu da barra.
#[test]
fn da_para_esconder_um_icone_com_todos_na_barra() {
    let mut t = Tela::com(1366.0, 768.0, |e| e.a_vista = Some(e.bandeja.icones.iter().map(|i| i.chave.clone()).collect()));
    assert!(!t.p.tem("Ícones ocultos"));
    let (x, y) = t.vazio_da_barra();
    t.mandar(&format!("direito {x} {y}; assenta; clique_em Escolher os que ficam na barra; assenta"));
    assert!(t.m.e.aberto(&Painel::Bandeja) && t.m.e.escolhendo);
    // A seta aparece enquanto o painel existe, e ele fica parado embaixo dela enquanto os ícones entram e saem.
    let seta = t.onde("Ícones ocultos");
    let antes = t.onde("Pronto");
    t.mandar("clique_em Recorder; assenta");
    assert_eq!(t.m.e.icones_da_bandeja(), (vec![0, 1, 2, 4], vec![3]));
    t.mandar("clique_em Recorder; clique_em Chat; clique_em Chat; assenta");
    assert_eq!(t.m.e.icones_da_bandeja().1, Vec::<usize>::new());
    assert_eq!((t.onde("Pronto"), t.onde("Ícones ocultos").y), (antes, seta.y));
    t.mandar("tecla esc; assenta");
    assert!(!t.p.tem("Ícones ocultos"));
}
/// Sem ícone nenhum, ou com a bandeja fora da barra, a escolha não teria o que mostrar.
#[test]
fn a_escolha_da_bandeja_so_aparece_com_icones() {
    for (com, arruma) in [(true, (|_| {}) as fn(&mut Estado)), (false, |e| e.bandeja.icones.clear()), (false, |e| e.barra.por("bandeja", None))] {
        let mut t = Tela::com(1366.0, 768.0, arruma);
        t.abrir(Painel::Barra);
        assert_eq!(t.p.tem("Escolher os que ficam na barra"), com);
    }
}
/// Com o teclado na barra, a seta para baixo ou para cima e a tecla de menu valem o botão direito.
#[test]
fn o_menu_abre_pelo_teclado() {
    for tecla in ["cima", "baixo", "menu"] {
        let mut t = Tela::com_programas();
        t.m.e.teclado = true;
        t.leva_o_foco("Terminal");
        t.mandar(&format!("tecla {tecla}; assenta"));
        assert_eq!(t.m.e.painel, Some(Painel::Programa("ter".into())), "{tecla}");
        // O que não tem menu próprio mostra o da barra, embaixo dele.
        let mut t = Tela::nova();
        t.m.e.teclado = true;
        t.leva_o_foco("Área 2");
        t.mandar(&format!("tecla {tecla}; assenta"));
        assert_eq!(t.m.e.painel, Some(Painel::Barra), "{tecla}");
        assert!(t.onde("Sair do winshell").x < 300.0, "nasce perto da peça");
        // No som da barra o botão direito cala: pelo teclado ninguém espera isso.
        let mut t = Tela::nova();
        t.m.e.teclado = true;
        t.leva_o_foco("Casa · Volume 38");
        t.mandar(&format!("tecla {tecla}; assenta"));
        assert_eq!((t.pediram(), &t.m.e.painel), (vec![], &Some(Painel::Barra)), "{tecla}");
    }
    // Sem o teclado na barra, as setas não são dela.
    let mut t = Tela::com_programas();
    t.mandar("clique_em Terminal; tecla baixo; assenta");
    assert_eq!(t.m.e.painel, None);
}
/// Na bandeja, o menu do teclado é o do programa dono do ícone.
#[test]
fn o_menu_do_icone_abre_pelo_teclado() {
    let mut t = Tela::com(1366.0, 768.0, |e| e.a_vista = Some(e.bandeja.icones.iter().map(|i| i.chave.clone()).collect()));
    t.m.e.teclado = true;
    t.leva_o_foco("Recorder");
    t.mandar("tecla cima");
    assert_eq!(t.pediram(), [Acao::Icone { dono: 104, id: 4, direito: true }]);
}
/// Os arquivos recentes chegam depois, de outra linha: entram onde não empurram o que já estava sob o ponteiro.
#[test]
fn os_recentes_nao_empurram_o_menu() {
    for monta in [Tela::com_programas, Tela::do_mac] {
        let mut t = monta();
        let l = t.m.e.do_programa.remove("nav").expect("a amostra tem recentes");
        t.mandar("direito_em Browser; assenta");
        let antes = ["Abrir outra", "Fechar as 3 janelas", "Reading"].map(|n| t.onde(n));
        t.m.e.do_programa.insert("nav".into(), l);
        t.mandar("assenta");
        assert!(t.p.tem("Camera manual.pdf"));
        assert_eq!(["Abrir outra", "Fechar as 3 janelas", "Reading"].map(|n| t.onde(n)), antes, "jeito macOS: {}", t.m.e.mac());
    }
}
/// Segurar a seta em um menu que rola anda linha por linha, mesmo mais depressa do que a rolagem.
#[test]
fn segurar_a_seta_em_um_menu_comprido() {
    let nomes: Vec<String> = (0..40).map(|i| format!("Programa {i:02}")).collect();
    let mut t = Tela::com(1024.0, 600.0, |e| {
        e.barra.por("programas", Some(0));
        e.fixos = nomes.iter().map(|n| Entrada { chave: n.clone(), nome: n.clone(), abrir: n.clone() }).collect();
        e.montar();
    });
    t.mandar("clique_em programas; assenta; tecla baixo");
    let fora = t.m.e.sobram.clone();
    assert!(fora.len() > 25);
    t.mandar(&"repete baixo; ".repeat(20));
    t.mandar("assenta");
    assert_eq!(t.p.foco(), Some(&*fora[20]));
    t.mandar(&"repete cima; ".repeat(21));
    t.mandar("assenta");
    assert_eq!(t.p.foco(), Some(&**fora.last().unwrap()), "do primeiro para cima vai ao último");
    t.mandar("tecla enter; assenta");
    assert_eq!(t.pediram(), [Acao::Abrir { alvo: fora.last().unwrap().clone(), admin: false }]);
}

// A barra e o Dock, no resto ---------------------------------------------------------------------------------------------------
/// Passos seguidos da roda se somam, sem esperar o Windows confirmar cada um.
#[test]
fn a_roda_do_volume_soma() {
    let mut t = Tela::nova();
    let (x, y) = t.onde("Casa · Volume 38").meio();
    t.mandar(&format!("roda {x} {y} 1; ").repeat(3));
    let v: Vec<i32> = t.pediram().iter().map(|a| if let Acao::Volume(v) = a { (v * 100.0).round() as i32 } else { -1 }).collect();
    assert_eq!(v, [40, 42, 44]);
    assert!(t.p.tem("Casa · Volume 44"), "o número acompanha a mão");
    // Se o Windows não aceitou, o número volta ao de verdade.
    t.mandar("passa 1000; assenta");
    assert!(t.p.tem("Casa · Volume 38"));
}
/// Sem movimento o Dock não pula. E quem saiu dele não o deixa esperando um pulo que não vem, à mostra para sempre.
#[test]
fn o_dock_nao_pula_sem_movimento() {
    let mut t = Tela::do_mac();
    t.mandar("movimento 0; clique_em Notes; passa 30");
    assert_eq!((t.pediram().len(), t.m.e.pulando.len(), t.p.animando()), (1, 0, false));
    let mut t = Tela::do_mac();
    t.mandar("clique_em Notes; passa 100");
    assert_eq!(t.m.e.pulando.len(), 1);
    t.m.e.fixos.retain(|f| f.nome != "Notes");
    t.m.e.montar();
    t.mandar("passa 50");
    assert!(t.m.e.pulando.is_empty());
}
/// Programas que abrem e fecham o dia todo não deixam para trás as imagens dos ícones deles.
#[test]
fn as_imagens_da_bandeja_vao_com_os_icones() {
    let mut t = Tela::com(1366.0, 768.0, |e| e.a_vista = Some(e.bandeja.icones.iter().map(|i| i.chave.clone()).collect()));
    assert_eq!(t.m.e.imagens_bandeja.len(), 5);
    for i in 0..20 {
        t.m.e.bandeja.icones[4].id = 50 + i;
        t.mandar("passa 20");
    }
    assert_eq!(t.m.e.imagens_bandeja.len(), 5);
}
#[test]
fn o_vidro_desligado_fala_a_sua_lingua() {
    let mut t = Tela::nova();
    t.mandar("vidro 0");
    t.abrir(Painel::Rapido);
    assert!(t.p.tem("Vidro, Chapado"), "{:?}", t.p.nomes());
}
/// Com muitas janelas a prévia vira uma lista. Ela cabe em uma tela baixa, e a última linha diz quantas faltam e leva a todas.
#[test]
fn a_previa_diz_quantas_janelas_faltam() {
    let mut t = Tela::com(1024.0, 600.0, |_| {});
    for (n, mac) in [(15, false), (15, true), (30, false), (30, true), (6, false)] {
        t.de_novo(|e| {
            if mac {
                jeito_mac(e);
            } else {
                poe_programas(e);
            }
            e.por_janelas((0..n).map(|i| Janela { h: 100 + i, titulo: format!("Sessão {i}"), chave: "ter".into(), z: i as usize }).collect(), 100);
        });
        t.mandar("rato_em Terminal; passa 700; assenta");
        let barra = t.m.e.dock.a;
        let linhas = t.p.pecas().filter(|p| p.0.starts_with("Sessão") && p.1.y >= barra).count();
        let pe = t.p.pecas().filter(|p| p.1.y >= barra && p.0 != "").map(|p| p.1.base()).fold(0.0, f32::max);
        assert!(linhas > 4 && pe <= 600.0, "{n} {mac}: {linhas} linhas até {pe}");
        // A janela de verdade da prévia tem este limite.
        assert!(telas::previas::altura(&t.m.e) <= 600.0 - 120.0, "{n} {mac}");
        let faltam = n as usize - linhas;
        if n == 6 {
            assert_eq!(faltam, 0);
            continue;
        }
        t.mandar(&format!("clique_em Mais {faltam} janelas; assenta"));
        assert_eq!((t.m.e.iniciar.modo, &t.m.e.painel), (Modo::Janelas, &Some(Painel::Iniciar)), "{n} {mac}");
        assert_eq!(t.m.e.iniciar.itens.len(), n as usize);
    }
}

// Todas as janelas -------------------------------------------------------------------------------------------------------------
fn com_visao() -> Tela {
    let mut t = Tela::nova();
    let l = [(1, 80.0, 90.0), (2, 420.0, 160.0), (3, 200.0, 240.0), (4, 300.0, 400.0), (5, 640.0, 70.0), (6, 30.0, 380.0)];
    t.m.e.visao = Some(Visao::nova(l.map(|(h, x, y)| (h, ret(x, y, 560.0, 380.0))).to_vec(), 1, false));
    t.mandar("sai; assenta");
    t
}
impl Tela {
    fn na_visao(&self) -> isize {
        self.m.e.visao.as_ref().expect("a visão fechou").foco
    }
    /// O Windows conta que esta janela fechou.
    fn fechou(&mut self, h: isize) {
        let l: Vec<_> = self.m.e.janelas.iter().filter(|j| j.h != h).cloned().collect();
        let frente = l.first().map_or(0, |j| j.h);
        self.m.e.por_janelas(l, frente);
        self.mandar("assenta");
    }
}
/// O teclado só para em janelas que ainda existem, e quem fecha a da vez continua na vizinha.
#[test]
fn a_visao_pula_as_janelas_que_fecharam() {
    let mut t = com_visao();
    t.fechou(2);
    for _ in 0..4 {
        for d in ["dir", "baixo", "esq", "cima", "dir", "dir", "cima", "baixo", "esq"] {
            t.mandar(&format!("tecla {d}"));
            assert!(t.m.e.janelas.iter().any(|j| j.h == t.na_visao()), "parou em uma janela fechada");
        }
    }
    // Delete fecha só a da vez, ainda que a tecla continue apertada.
    while !t.m.e.janelas.is_empty() {
        let h = t.na_visao();
        t.mandar("tecla del; repete del; repete del");
        t.fechou(h);
        t.mandar("repete del");
        assert_eq!(t.pediram(), [Acao::Fechar(vec![h])]);
    }
    assert_eq!(t.na_visao(), 0);
    t.mandar("tecla enter; tecla del; tecla dir; assenta");
    assert_eq!((t.pediram(), t.m.e.visao.is_some()), (vec![], true));
    t.mandar("tecla esc; assenta");
    assert_eq!((t.pediram(), t.m.e.visao.is_some()), (vec![Acao::Devolver], false));
}
/// O ponteiro parado em cima de uma janela não desfaz o que as setas escolheram.
#[test]
fn as_setas_valem_com_o_ponteiro_parado() {
    let mut t = com_visao();
    t.mandar("rato_em Research; assenta");
    assert_eq!(t.na_visao(), 2);
    for d in ["dir", "esq", "baixo", "cima"] {
        t.mandar(&format!("tecla {d}"));
        if t.na_visao() != 2 {
            break;
        }
    }
    let h = t.na_visao();
    assert_ne!(h, 2);
    t.mandar("assenta; tecla enter; assenta");
    assert_eq!(t.pediram(), [Acao::Trazer(h)]);
}
/// O segundo clique de um clique duplo, com a visão já indo embora, não cria outra área nem troca de janela.
#[test]
fn a_visao_que_some_nao_responde() {
    for (nome, pede) in [("Nova área de trabalho", Acao::NovaArea), ("Área 2", Acao::Area(0, 1))] {
        let mut t = com_visao();
        let (x, y) = t.p.pecas().find(|p| p.0 == nome && p.1.y > t.m.e.dock.a).expect("sem a peça").1.meio();
        t.mandar(&format!("duplo {x} {y}; tecla enter; tecla del; assenta"));
        assert_eq!(t.pediram(), [Acao::Devolver, pede]);
        assert!(t.m.e.visao.is_none());
    }
}

// Os avisos e os programas -----------------------------------------------------------------------------------------------------
/// O aviso mostra o nome de quem mandou e abre pelo endereço dele no Windows, que é outro texto.
#[test]
fn o_aviso_abre_quem_mandou() {
    let mut t = Tela::nova();
    t.abrir(Painel::Relogio);
    t.mandar("clique_em Chat: You have 2 new messages; assenta");
    assert_eq!(t.pediram(), [Acao::Abrir { alvo: r"shell:AppsFolder\chat!App".into(), admin: false }]);
    assert_eq!(t.m.e.painel, None);
}
/// Sem lugar para todos, os programas encolhem e dizem quantos faltam. O módulo inteiro nunca some.
#[test]
fn os_programas_encolhem_para_caber() {
    let mut t = Tela::nova();
    for l in [1024.0, 1100.0, 1280.0, 1366.0, 1920.0] {
        t.mandar(&format!("movimento 0; tamanho {l} 768"));
        for n in [1, 7, 12, 40] {
            t.de_novo(|e| {
                poe_programas(e);
                e.fixos = (0..n).map(|i| Entrada { chave: format!("p{i}"), nome: format!("Programa {i}"), abrir: format!("p{i}") }).collect();
                e.por_janelas(vec![], 0);
                e.montar();
            });
            let a_vista = t.p.pecas().filter(|p| p.0.starts_with("Programa ")).count();
            assert!(a_vista > 0, "{l} {n}");
            assert_eq!(a_vista + t.m.e.sobram.len(), n, "{l} {n}");
            if !t.m.e.sobram.is_empty() {
                let (mais, relogio) = (t.onde("programas"), t.onde("23:42"));
                assert!(mais.direita() <= relogio.x, "{l} {n}: {mais:?} sob {relogio:?}");
            }
        }
    }
}

// Tudo, em toda parte ----------------------------------------------------------------------------------------------------------
const TAMANHOS: [(f32, f32); 3] = [(1024.0, 600.0), (1366.0, 768.0), (2560.0, 1440.0)];
/// As barras que vêm prontas, e a do winshell com os programas.
const BARRAS: [(&str, fn(&mut Estado)); 3] = [("winshell", |_| {}), ("com programas", poe_programas), ("macOS", |e| e.barra = Barra::do_mac())];
/// Cada coisa que se abre: o que fazer depois e uma peça que tem de estar lá.
const CENAS: [(&str, fn(&mut Estado), &str, &str); 20] = [
    ("só a barra", |_| {}, "", ""),
    ("lançador", |e| e.abrir_lancador(Modo::Tudo), "", "Terminal, Aplicativo"),
    ("busca", |e| e.abrir_lancador(Modo::Tudo), "texto t", "Terminal, Aplicativo"),
    ("busca sem nada", |e| e.abrir_lancador(Modo::Tudo), "texto zzzz", "Energia"),
    ("conta", |e| e.abrir_lancador(Modo::Tudo), "texto 2*3", "6, Conta"),
    ("lançador, janelas", |e| e.abrir_lancador(Modo::Janelas), "", "Janelas"),
    ("lançador, energia", |e| e.abrir_lancador(Modo::Energia), "", "Desligar, Energia"),
    ("lançador, pergunta", |e| (e.abrir_lancador(Modo::Energia), e.iniciar.confirmar = Some(Energia::Desligar)).0, "", "Cancelar"),
    ("lançador, menu", |e| e.abrir_lancador(Modo::Tudo), "tecla menu", "Abrir"),
    ("rápido", |e| e.abrir_painel(Painel::Rapido), "", "Som"),
    ("rápido, saídas", |e| (e.abrir_painel(Painel::Rapido), e.rapido.saidas = true).0, "", "Earbuds"),
    ("rápido, programas", |e| (e.abrir_painel(Painel::Rapido), e.rapido.programas = true).0, "", "Sons do Windows"),
    ("calendário", |e| e.abrir_painel(Painel::Relogio), "", "Próximo mês"),
    ("uso", |e| e.abrir_painel(Painel::Uso), "", "Gerenciador de tarefas"),
    ("bandeja", |e| e.abrir_painel(Painel::Bandeja), "", "Escolher os que ficam na barra"),
    ("bandeja, escolha", |e| (e.abrir_painel(Painel::Bandeja), e.escolhendo = true).0, "", "Pronto"),
    ("menu do programa", |e| e.abrir_painel(Painel::Programa("nav".into())), "", "Abrir outra"),
    ("menu da barra", |e| e.abrir_painel(Painel::Barra), "", "Sair do winshell"),
    ("menu do sistema", |e| e.abrir_painel(Painel::Sistema), "", "Bloquear"),
    ("visão", |e| e.visao = Some(Visao::nova(e.janelas.iter().map(|j| (j.h, ret(j.h as f32 * 20.0, 80.0, 700.0, 420.0))).collect(), e.frente, false)), "", "Todas as janelas abertas"),
];
impl Tela {
    /// Mostra uma cena, diz o que está errado nela e fecha. Ao sumir, um painel solta o que só ele usava: volta tudo antes da próxima.
    fn cena(&mut self, abre: fn(&mut Estado), roteiro: &str, confere: impl FnOnce(&Tela) -> Vec<String>) -> Vec<String> {
        let (canais, musica, recentes) = (self.m.e.canais.clone(), self.m.e.musica.clone(), self.m.e.do_programa.clone());
        abre(&mut self.m.e);
        self.mandar(&format!("sai; assenta; {roteiro}; assenta"));
        let mut v = self.erros();
        v.extend(confere(self));
        self.m.e.soltar_painel();
        self.m.e.visao = None;
        (self.m.e.canais, self.m.e.musica, self.m.e.do_programa) = (canais, musica, recentes);
        v
    }
    /// O que está errado no que se vê agora: fora da tela, pequeno demais, um por cima do outro na barra, sem nome ou sem tradução.
    fn erros(&self) -> Vec<String> {
        let (l, a) = self.m.e.monitor;
        // "Files" é o nome de um programa do exemplo mesmo no meio de uma frase.
        let dela = |d: &String| self.p.da_pessoa.iter().any(|n| d.starts_with(&format!("sem tradução: \"{n}\"")));
        let mut v: Vec<String> = self.p.defeitos().into_iter().filter(|d| !dela(d)).collect();
        let rola = self.p.tem(t!("Scroll bar"));
        let barra = self.m.e.dock.a;
        let mut na_barra: Vec<(&str, Ret)> = vec![];
        for (nome, r, papel) in self.p.pecas() {
            if r.x < -0.5 || r.y < -0.5 || r.direita() > l + 0.5 || r.base() > a + 0.5 {
                v.push(format!("fora da tela: \"{nome}\" {r:?}"));
            }
            if matches!(papel, Papel::Area | Papel::Titulo) {
                continue;
            }
            // Na ponta de uma lista que rola, a peça aparece pela metade.
            if r.l.min(r.a) < 24.0 && !rola {
                v.push(format!("pequena demais: \"{nome}\" {r:?}"));
            }
            if r.base() <= barra + 0.5 {
                if let Some(o) = na_barra.iter().find(|o| o.1.recuar(0.5).cruza(&r.recuar(0.5)).is_some()) {
                    v.push(format!("\"{}\" {:?} sob \"{nome}\" {r:?}", o.0, o.1));
                }
                na_barra.push((nome, r));
            } else if r.y < barra - 0.5 {
                v.push(format!("sobre a barra: \"{nome}\" {r:?}"));
            }
        }
        v
    }
}
/// Os dois estilos de barra, os quatro jeitos de arrumar janelas e três tamanhos de tela, com cada coisa aberta: tudo cabe e nada se
/// cobre. Com os dados de exemplo, de nomes curtos, nenhum texto perde o fim.
#[test]
fn tudo_cabe_em_qualquer_tela() {
    let erros: Vec<String> = std::thread::scope(|s| {
        let l: Vec<_> = TAMANHOS
            .into_iter()
            .flat_map(|t| BARRAS.into_iter().map(move |b| (t, b)))
            .map(|((l, a), (barra, arruma))| {
                s.spawn(move || {
                    let mut erros = vec![];
                    let mut t = Tela::com(l, a, arruma);
                    t.mandar("movimento 0");
                    for modo in rolagem::Modo::TODOS {
                        t.m.e.modo = modo;
                        t.m.e.por_areas(matches!(modo, rolagem::Modo::Rolar | rolagem::Modo::Lado).then_some((3, 1)));
                        for (cena, abre, roteiro, peca) in CENAS {
                            // Um módulo que não coubesse sumiria sem avisar.
                            let na_barra: &[&str] = match barra {
                                "macOS" => &["Files", "Ícones ocultos", "O que você copiou", "Casa · Volume", "23:42"],
                                "winshell" => &["Área 1", "Ícones ocultos", "O que você copiou", "Processador: 23%", "Casa · Volume", "23:42", "21 °C"],
                                _ => &["Área 1", "Browser", "Ícones ocultos", "O que você copiou", "Processador: 23%", "Casa · Volume", "23:42", "21 °C"],
                            };
                            let v = t.cena(abre, roteiro, |t| {
                                let tem = |n: &str| t.p.pecas().any(|p| p.0.starts_with(n) && p.1.base() <= t.m.e.dock.a + 0.5);
                                let menu = [if t.m.e.mac() { "Sistema" } else { "Lançador" }];
                                let mut v: Vec<String> = t.p.cortados().into_iter().map(|e| format!("cortado: \"{e}\"")).collect();
                                v.extend(menu.iter().chain(na_barra).filter(|n| !tem(n)).map(|n| format!("falta na barra: {n}")));
                                if !peca.is_empty() && t.p.peca(peca).is_none() {
                                    v.push(format!("não abriu: falta \"{peca}\""));
                                }
                                v
                            });
                            erros.extend(v.into_iter().map(|e| format!("{l}x{a}, barra {barra}, {}, {cena}: {e}", modo.nome())));
                        }
                    }
                    erros
                })
            })
            .collect();
        l.into_iter().flat_map(|l| l.join().unwrap()).collect()
    });
    assert!(erros.is_empty(), "{} erros:\n{}", erros.len(), erros.iter().take(600).cloned().collect::<Vec<_>>().join("\n"));
}
/// O mesmo com os casos difíceis: nada aberto, tudo cheio, sem rede e nomes que não cabem em lugar nenhum.
#[test]
fn tudo_cabe_nos_casos_dificeis() {
    let erros: Vec<String> = std::thread::scope(|s| {
        let l: Vec<_> = ["vazio", "cheio", "sem-rede", "nomes", "nova"]
            .into_iter()
            .flat_map(|c| BARRAS.into_iter().map(move |b| (c, b)))
            .map(|(caso, (barra, arruma))| {
                s.spawn(move || {
                    let mut erros = vec![];
                    for (l, a) in TAMANHOS {
                        let mut t = Tela::com(l, a, |e| {
                            arruma(e);
                            amostra::caso(e, caso);
                            if barra == "macOS" {
                                e.modo = rolagem::Modo::Mac;
                            }
                        });
                        t.mandar("movimento 0");
                        for (cena, abre, roteiro, _) in CENAS {
                            erros.extend(t.cena(abre, roteiro, |_| vec![]).into_iter().map(|e| format!("{caso}, {l}x{a}, barra {barra}, {cena}: {e}")));
                        }
                    }
                    erros
                })
            })
            .collect();
        l.into_iter().flat_map(|l| l.join().unwrap()).collect()
    });
    assert!(erros.is_empty(), "{} erros:\n{}", erros.len(), erros.iter().take(600).cloned().collect::<Vec<_>>().join("\n"));
}
/// O Tab chega a tudo o que cada painel tem, mesmo ao que só aparece rolando em uma tela baixa. Um teto de voltas: se ele ficar preso, falha.
#[test]
fn o_teclado_chega_a_tudo() {
    // Em uma tela grande nada rola: o que se vê nela é tudo o que o painel tem.
    let mut t = Tela::nova();
    t.mandar("movimento 0");
    let mut alcanca = |l: f32, a: f32, caso: &str, abre: fn(&mut Estado), anda: bool| -> Vec<String> {
        t.mandar(&format!("tamanho {l} {a}"));
        t.de_novo(|e| {
            if !caso.is_empty() {
                amostra::caso(e, caso);
            }
        });
        abre(&mut t.m.e);
        t.mandar("sai; assenta");
        let barra = t.m.e.dock.a;
        let do_painel = |t: &Tela| t.p.pecas().filter(|p| p.1.y >= barra && !matches!(p.2, Papel::Area | Papel::Titulo)).map(|p| p.0.to_string()).collect::<Vec<_>>();
        if !anda {
            return do_painel(&t);
        }
        let mut foi = vec![];
        for _ in 0..60 {
            t.mandar("tecla tab");
            let la = do_painel(&t);
            foi.extend(t.p.foco().map(str::to_string).filter(|n| la.contains(n)));
        }
        foi
    };
    let mut erros = vec![];
    // Estas listas rolam em qualquer tela: cobra cada item.
    let avisos = alcanca(1366.0, 768.0, "cheio", |e| e.abrir_painel(Painel::Relogio), true);
    erros.extend((4..15).map(|i| format!("Chat: Message {i} Alert text")).filter(|n| !avisos.contains(n)).map(|n| format!("o Tab não chega a \"{n}\"")));
    let escolha: fn(&mut Estado) = |e| {
        let um = e.bandeja.icones[0].clone();
        e.bandeja.icones = (0..30).map(|i| crate::motor::bandeja::Icone { id: i, dica: format!("Ícone {i:02}"), chave: format!("p{i}.exe|1"), ..um.clone() }).collect();
        e.abrir_painel(Painel::Bandeja);
        e.escolhendo = true;
    };
    let icones = alcanca(1024.0, 600.0, "", escolha, true);
    erros.extend((0..30).map(|i| format!("Ícone {i:02}")).filter(|n| !icones.contains(n)).map(|n| format!("o Tab não chega a \"{n}\"")));
    for caso in ["", "cheio", "sem-rede"] {
        for (cena, abre, _, _) in CENAS {
            // No lançador o Tab troca o que se lista, e as setas andam.
            if cena.contains("lançador") || cena.contains("busca") || cena == "conta" || cena == "só a barra" || cena == "visão" {
                continue;
            }
            let todas = alcanca(2560.0, 1440.0, caso, abre, false);
            assert!(!todas.is_empty(), "{cena}");
            let foi = alcanca(1024.0, 600.0, caso, abre, true);
            erros.extend(todas.iter().filter(|n| !foi.contains(n)).map(|n| format!("{caso} {cena}: o Tab não chega a \"{n}\"")));
        }
    }
    assert!(erros.is_empty(), "{} erros:\n{}", erros.len(), erros.join("\n"));
}

/// Só o Tab faz a lista andar: um clique perto da beira não a tira de baixo do ponteiro.
#[test]
fn o_clique_nao_rola_o_painel() {
    let mut t = Tela::com(1024.0, 600.0, |e| amostra::caso(e, "cheio"));
    t.mandar("movimento 0");
    t.abrir(Painel::Relogio);
    let avisos = |t: &Tela| t.p.pecas().filter(|p| p.2 == Papel::Item && p.0.contains(": ")).map(|p| (p.0.to_string(), p.1)).collect::<Vec<_>>();
    let antes = avisos(&t);
    let (nome, r) = antes.last().expect("sem avisos");
    t.mandar(&format!("aperta {} {}; assenta", r.x + 20.0, r.y + 6.0));
    assert_eq!(t.p.foco(), Some(&**nome));
    assert_eq!(avisos(&t), antes);
}

// O que cada clique pede -------------------------------------------------------------------------------------------------------
/// Um a um, na barra e em cada painel: o que o clique pede, e o que fica aberto depois dele.
#[test]
fn cada_clique_pede_a_acao_certa() {
    use Acao::*;
    let abrir = |a: &str| Abrir { alvo: a.into(), admin: false };
    let icone = |direito| Icone { dono: 104, id: 4, direito };
    let (barra, mac): (fn(&mut Estado), fn(&mut Estado)) = (poe_programas, jeito_mac);
    let nada: fn(&mut Estado) = |_| {};
    let rapido: fn(&mut Estado) = |e| e.abrir_painel(Painel::Rapido);
    let canais: fn(&mut Estado) = |e| (e.abrir_painel(Painel::Rapido), e.rapido.programas = true).0;
    let saidas: fn(&mut Estado) = |e| (e.abrir_painel(Painel::Rapido), e.rapido.saidas = true).0;
    let calendario: fn(&mut Estado) = |e| e.abrir_painel(Painel::Relogio);
    let uso: fn(&mut Estado) = |e| e.abrir_painel(Painel::Uso);
    let bandeja: fn(&mut Estado) = |e| e.abrir_painel(Painel::Bandeja);
    let menu: fn(&mut Estado) = |e| e.abrir_painel(Painel::Barra);
    let sistema: fn(&mut Estado) = |e| e.abrir_painel(Painel::Sistema);
    let nav: fn(&mut Estado) = |e| e.abrir_painel(Painel::Programa("nav".into()));
    let (fecha, fica) = (None::<Painel>, |p: Painel| Some(p));
    #[rustfmt::skip]
    let l: Vec<(fn(&mut Estado), fn(&mut Estado), &str, Vec<Acao>, Option<Painel>)> = vec![
        // A barra.
        (barra, nada, "clique_em Lançador", vec![], fica(Painel::Iniciar)),
        (mac, nada, "clique_em Sistema", vec![], fica(Painel::Sistema)),
        (barra, nada, "clique_em Área 1", vec![], None),
        (barra, nada, "clique_em Área 2", vec![Area(0, 1)], None),
        (barra, nada, "meio_em Área 1", vec![FecharArea], None),
        (barra, nada, "meio_em Área 2", vec![], None),
        (barra, nada, "clique_em Nova área de trabalho", vec![NovaArea], None),
        (barra, nada, "clique_em Files", vec![Minimizar(1)], None),
        (barra, nada, "clique_em Terminal", vec![Trazer(5)], None),
        (barra, nada, "clique_em Browser", vec![Trazer(2)], None),
        (barra, nada, "clique_em Notes", vec![abrir("winshell-notas.exe")], None),
        (barra, nada, "meio_em Terminal", vec![abrir("ter")], None),
        (barra, nada, "direito_em Terminal", vec![], fica(Painel::Programa("ter".into()))),
        (barra, nada, "clique_em Projects", vec![], fica(Painel::Iniciar)),
        (barra, nada, "meio_em Projects", vec![Fechar(vec![1])], None),
        (barra, nada, "direito_em Projects", vec![], fica(Painel::Programa("winshell-arquivos.exe".into()))),
        (barra, nada, "clique_em 23:42", vec![], fica(Painel::Relogio)),
        (barra, nada, "clique_em Processador", vec![], fica(Painel::Uso)),
        (barra, nada, "meio_em Processador", vec![Gerenciador], None),
        (barra, nada, "clique_em O que você copiou", vec![Copias], None),
        (barra, nada, "clique_em Casa · Volume", vec![], fica(Painel::Rapido)),
        (barra, nada, "direito_em Casa · Volume", vec![Mudo(true)], None),
        (barra, nada, "meio_em Casa · Volume", vec![Mudo(true)], None),
        (barra, nada, "clique_em Ícones ocultos", vec![], fica(Painel::Bandeja)),
        (barra, |e| amostra::caso(e, "nova"), "clique_em Chegou o winshell", vec![Atualizar], None),

        // O Dock: o clique traz e nunca esconde.
        (mac, nada, "clique_em Lançador", vec![], fica(Painel::Iniciar)),
        (mac, nada, "clique_em Files", vec![Trazer(1)], None),
        (mac, nada, "clique_em Terminal", vec![Trazer(5)], None),
        (mac, nada, "clique_em Notes", vec![abrir("winshell-notas.exe")], None),
        (mac, nada, "meio_em Terminal", vec![abrir("ter")], None),
        (mac, nada, "direito_em Terminal", vec![], fica(Painel::Programa("ter".into()))),
        (mac, nada, "direito_em Lixeira", vec![], None),
        // O painel rápido: o que só abre uma tela do Windows fecha o painel.
        (barra, rapido, "clique_em Rede, Com fio", vec![Ajustes("rede")], fecha.clone()),
        (barra, rapido, "clique_em Silêncio", vec![abrir("ms-settings:notifications")], None),
        (barra, rapido, "clique_em Luz noturna", vec![abrir("ms-settings:nightlight")], None),
        (barra, rapido, "vidro 1; clique_em Vidro", vec![Vidro(false)], fica(Painel::Rapido)),
        (barra, rapido, "vidro 0; clique_em Vidro", vec![Vidro(true)], fica(Painel::Rapido)),
        (barra, rapido, "direito_em Vidro", vec![Ajustes("aparencia")], None),
        (barra, |e| { e.radios = vec![Radio { bluetooth: true, ligado: false }]; e.abrir_painel(Painel::Rapido) }, "clique_em Bluetooth", vec![Bluetooth(true)], fica(Painel::Rapido)),
        (barra, |e| { e.radios = vec![Radio { bluetooth: true, ligado: false }]; e.abrir_painel(Painel::Rapido) }, "direito_em Bluetooth", vec![abrir("ms-settings:bluetooth")], None),
        (barra, |e| { e.radios = vec![Radio { bluetooth: false, ligado: true }]; e.abrir_painel(Painel::Rapido) }, "clique_em Rede", vec![abrir("ms-availablenetworks:")], None),
        (barra, rapido, "clique_em Desligar o som", vec![Mudo(true)], fica(Painel::Rapido)),
        (barra, rapido, "clique_em Próxima", vec![Midia(Comando::Proxima)], fica(Painel::Rapido)),
        (barra, rapido, "clique_em Pausar", vec![Midia(Comando::Alternar)], fica(Painel::Rapido)),
        (barra, rapido, "clique_em Anterior", vec![Midia(Comando::Anterior)], fica(Painel::Rapido)),
        (barra, rapido, "clique_em Ajustes", vec![Ajustes("aparencia")], None),
        (barra, saidas, "clique_em Earbuds", vec![Saida("b".into())], fica(Painel::Rapido)),
        (barra, saidas, "clique_em Speakers", vec![], fica(Painel::Rapido)),
        (barra, canais, "clique_em Silenciar Browser", vec![Canal("nav".into(), None, Some(true))], fica(Painel::Rapido)),
        (barra, canais, "clique_em Ligar o som de Music", vec![Canal("mus".into(), None, Some(false))], fica(Painel::Rapido)),
        // O calendário e os avisos.
        (barra, calendario, "clique_em Próximo mês", vec![], fica(Painel::Relogio)),
        (barra, calendario, "clique_em Tirar o aviso de Chat", vec![TirarAvisos(vec![2])], fica(Painel::Relogio)),
        (barra, calendario, "clique_em Limpar", vec![TirarAvisos(vec![1, 2, 3])], fica(Painel::Relogio)),
        (barra, |e| { amostra::caso(e, "sem-rede"); e.abrir_painel(Painel::Relogio) }, "clique_em Abrir os avisos do Windows", vec![abrir("ms-actioncenter:")], None),
        // O uso: quem tem janela vem para a frente; os outros, só pelo gerenciador.
        (barra, uso, "clique_em Browser, 11,4%", vec![Trazer(2)], None),
        (barra, uso, "clique_em Code Editor", vec![Gerenciador], None),
        (barra, uso, "clique_em Gerenciador de tarefas", vec![Gerenciador], None),
        (barra, uso, "clique_em Memória", vec![], fica(Painel::Uso)),
        // A bandeja.
        (barra, bandeja, "clique_em Recorder", vec![icone(false)], fica(Painel::Bandeja)),
        (barra, bandeja, "direito_em Recorder", vec![icone(true)], fica(Painel::Bandeja)),
        // Os menus.
        (barra, menu, "clique_em Gerenciador de tarefas", vec![Gerenciador], None),
        (barra, menu, "clique_em Organizar a barra", vec![Ajustes("barra")], None),
        (barra, menu, "clique_em Ajustes", vec![Ajustes("aparencia")], None),
        (barra, menu, "clique_em Mostrar área de trabalho", vec![AreaDeTrabalho], None),
        (barra, menu, "clique_em Escolher os que ficam na barra", vec![], fica(Painel::Bandeja)),
        (barra, menu, "clique_em Esconder a barra sozinha", vec![Esconder(true)], fica(Painel::Barra)),
        (barra, menu, "clique_em Roláveis", vec![Jeito(rolagem::Modo::Rolar)], None),
        (barra, menu, "clique_em Lado a lado", vec![Jeito(rolagem::Modo::Lado)], None),
        (barra, menu, "clique_em macOS", vec![Jeito(rolagem::Modo::Mac)], None),
        (barra, menu, "clique_em Soltas", vec![Jeito(rolagem::Modo::Soltas)], None),
        (barra, menu, "clique_em Sair do winshell", vec![Sair], None),
        (mac, sistema, "clique_em Ajustes", vec![Ajustes("aparencia")], None),
        (mac, sistema, "clique_em Dock e janelas", vec![Ajustes("janelas")], None),
        (mac, sistema, "clique_em Gerenciador de tarefas", vec![Gerenciador], None),
        (mac, sistema, "clique_em Todas as janelas abertas", vec![Faixa(Fixo::Todas)], None),
        (mac, sistema, "clique_em Mostrar área de trabalho", vec![AreaDeTrabalho], None),
        (mac, sistema, "clique_em Suspender", vec![Energia(crate::motor::sistema::Energia::Suspender)], None),
        (mac, sistema, "clique_em Bloquear", vec![Energia(crate::motor::sistema::Energia::Bloquear)], None),
        (mac, sistema, "clique_em Reiniciar", vec![], fica(Painel::Iniciar)),
        (barra, nav, "clique_em Abrir outra", vec![abrir("nav")], None),
        (barra, nav, "clique_em Abrir como administrador", vec![Abrir { alvo: "nav".into(), admin: true }], None),
        (barra, nav, "clique_em Tirar da barra", vec![Devolver], None),
        (barra, nav, "clique_em Map", vec![Trazer(4)], None),
        (barra, nav, "clique_em Fechar Map", vec![Fechar(vec![4])], fica(Painel::Programa("nav".into()))),
        (barra, nav, "meio_em Map", vec![Fechar(vec![4])], fica(Painel::Programa("nav".into()))),
        (barra, nav, "clique_em Fechar as 3 janelas", vec![Fechar(vec![2, 3, 4]), Devolver], None),
        (barra, nav, "clique_em Camera manual.pdf", vec![abrir(r"C:\Sample\Camera manual.pdf")], None),
    ];
    let mut erros = vec![];
    let mut t = Tela::nova();
    t.mandar("movimento 0");
    for (estilo, prepara, roteiro, pede, fica) in l {
        t.de_novo(estilo);
        prepara(&mut t.m.e);
        t.mandar(&format!("assenta; {roteiro}; assenta"));
        let (pediu, ficou) = (t.pediram(), t.m.e.painel.clone().filter(|_| !t.m.e.fechando));
        if pediu != pede || ficou != fica {
            erros.push(format!("{roteiro}\n  pediu {pediu:?}, devia {pede:?}\n  ficou {ficou:?}, devia {fica:?}"));
        }
    }
    assert!(erros.is_empty(), "{} erros:\n{}", erros.len(), erros.join("\n"));
}
/// No jeito macOS o nome do programa em uso, na barra, abre as opções dele. No Dock há outra peça com o mesmo nome.
#[test]
fn o_nome_do_programa_abre_o_menu_dele() {
    for botao in ["clique", "direito"] {
        let mut t = Tela::do_mac();
        let (x, y) = t.p.pecas().find(|p| p.0 == "Files" && p.1.y < 40.0).expect("o nome não está na barra").1.meio();
        t.mandar(&format!("{botao} {x} {y}; assenta"));
        assert_eq!((t.pediram(), t.m.e.painel.clone()), (vec![], Some(Painel::Programa("winshell-arquivos.exe".into()))));
    }
}
/// A Lixeira do Dock abre pelo programa de arquivos.
#[test]
fn a_lixeira_do_dock_abre_os_arquivos() {
    let mut t = Tela::do_mac();
    t.mandar("clique_em Lixeira; assenta");
    let l = t.pediram();
    assert!(matches!(&l[..], [Acao::AbrirCom(_, o)] if o == "shell:RecycleBinFolder"), "{l:?}");
}
/// Cada painel abre pelo clique na peça dele e fecha de quatro jeitos: outro clique nela, Esc, um clique fora e o clique em outra peça,
/// que troca um pelo outro. Nenhum deixa nada para trás.
#[test]
fn os_paineis_abrem_e_fecham() {
    for (monta, l) in [
        (Tela::com_programas as fn() -> Tela, vec![("Lançador", Painel::Iniciar), ("Casa · Volume", Painel::Rapido), ("23:42", Painel::Relogio), ("Processador", Painel::Uso), ("Ícones ocultos", Painel::Bandeja)]),
        (Tela::do_mac, vec![("Sistema", Painel::Sistema), ("Casa · Volume", Painel::Rapido), ("23:42", Painel::Relogio), ("Ícones ocultos", Painel::Bandeja)]),
    ] {
        for movimento in [0, 1] {
            let mut t = monta();
            t.mandar(&format!("movimento {movimento}"));
            for (i, (peca, painel)) in l.iter().enumerate() {
                let (x, y) = t.onde(peca).meio();
                let clica = format!("clique {x} {y}; assenta");
                let fora = format!("clique 12 {}; assenta", t.m.e.monitor.1 - 12.0);
                for fecha in [&clica, "tecla esc; assenta", &fora] {
                    t.mandar(&clica);
                    assert!(t.m.e.aberto(painel), "{peca}: não abriu");
                    t.mandar(fecha);
                    assert_eq!(t.m.e.painel, None, "{peca}: não fechou com {fecha}");
                    assert!(t.pediram().iter().all(|a| *a == Acao::Devolver), "{peca}");
                }
                // De um para o outro.
                let (outra, para) = &l[(i + 1) % l.len()];
                let (ox, oy) = t.onde(outra).meio();
                t.mandar(&format!("{clica}; clique {ox} {oy}; assenta"));
                assert!(t.m.e.aberto(para), "de {peca} para {outra}");
                t.mandar("tecla esc; assenta");
                t.pediram();
            }
        }
    }
}

/// Um programa com dezenas de janelas: o menu dele rola, seja o da barra, seja o do Dock, e nunca passa por cima da barra.
#[test]
fn o_menu_de_muitas_janelas_cabe() {
    let mut t = Tela::com(1024.0, 600.0, |_| {});
    t.mandar("movimento 0");
    for (estilo, caso) in [(poe_programas as fn(&mut Estado), "barra"), (jeito_mac, "Dock")] {
        for (l, a) in TAMANHOS {
            t.mandar(&format!("tamanho {l} {a}"));
            t.de_novo(|e| {
                estilo(e);
                e.por_janelas((0..40).map(|h| Janela { h: h + 1, titulo: format!("Janela {h}"), chave: "ter".into(), z: h as usize }).collect(), 1);
            });
            t.mandar("direito_em Terminal; assenta");
            assert!(t.m.e.aberto(&Painel::Programa("ter".into())), "{caso} {l}x{a}");
            assert_eq!(t.erros(), Vec::<String>::new(), "{caso} {l}x{a}");
            // A janela de verdade do painel: cabe no monitor, abaixo da barra, e tem o painel inteiro dentro dela.
            let (e, r) = (&t.m.e, t.p.pecas().find(|p| p.2 == Papel::Area && p.1.l == 292.0).expect("o menu não abriu").1);
            let j = telas::janela(e, &Painel::Programa("ter".into()), r);
            assert!(r.y >= e.dock.a && j.y <= r.y && j.base() >= r.base() && j.base() <= a, "{caso} {l}x{a}: {r:?} em {j:?}");
        }
    }
}
/// O nome e as imagens esperam o ponteiro parar, trocam na hora de um programa para outro, e somem um pouco depois de ele sair.
#[test]
fn a_previa_espera_o_ponteiro() {
    for (estilo, da_doca) in [(poe_programas as fn(&mut Estado), false), (jeito_mac, true)] {
        let mut t = Tela::nova();
        t.de_novo(estilo);
        t.mandar("movimento 0");
        let aberta = |t: &Tela| t.m.e.previa.aberta.then(|| t.m.e.previa.chave.clone());
        t.mandar("rato_em Terminal; passa 200");
        assert_eq!(aberta(&t), None, "cedo demais");
        t.mandar("passa 250");
        assert_eq!((aberta(&t), t.m.e.previa.da_doca), (Some("ter".into()), da_doca));
        t.mandar("rato_em Browser; passa 20");
        assert_eq!(aberta(&t), Some("nav".into()), "de um para o outro não espera de novo");
        // Sai: dá tempo de chegar à prévia.
        t.mandar("rato 683 400; passa 150");
        assert_eq!(aberta(&t), Some("nav".into()));
        t.mandar("passa 300");
        assert_eq!(t.m.e.previa, Previa::default());
        // De passagem não abre nada.
        t.mandar("rato_em Terminal; passa 100; rato 683 400; passa 600");
        assert_eq!(aberta(&t), None);
        // Com um painel aberto, nem prévia nem nome.
        t.mandar("rato_em Terminal; passa 600");
        assert!(aberta(&t).is_some());
        t.m.e.abrir_painel(Painel::Relogio);
        t.mandar("passa 600");
        assert_eq!(aberta(&t), None);
    }
}

// A bateria --------------------------------------------------------------------------------------------------------------------
fn com_bateria(carga: u8, tomada: bool, carregando: bool) -> Option<Bateria> {
    Some(Bateria { carga, tomada, carregando, resta: None })
}
/// De vazia a cheia, solta, só ligada ou carregando: a barra e o painel dizem a mesma coisa, e tudo cabe.
#[test]
fn a_bateria_em_todos_os_estados() {
    for monta in [Tela::nova, Tela::do_mac] {
        let mut t = monta();
        t.mandar("movimento 0");
        for carga in [0, 1, 9, 20, 21, 50, 99, 100] {
            for (tomada, carregando, diz) in [(false, false, ""), (true, false, ", na tomada"), (true, true, ", carregando")] {
                t.m.e.bateria = com_bateria(carga, tomada, carregando);
                t.abrir(Painel::Rapido);
                let nome = format!("Casa · Volume 38 · Bateria {carga}%{diz}");
                assert!(t.p.tem(&nome), "{nome}: {:?}", t.p.nomes());
                let textos = t.p.textos();
                assert!(textos.contains(&&*carga.to_string()) && textos.contains(&&*format!("{carga}%{diz}")), "{nome}: {textos:?}");
                assert_eq!((t.erros(), t.p.cortados()), (vec![], vec![]), "{nome}");
                t.m.e.soltar_painel();
            }
        }
        t.m.e.bateria = None;
        t.abrir(Painel::Rapido);
        assert!(!t.p.nomes().iter().any(|n| n.contains("Bateria")) && !t.p.textos().contains(&"100%"));
    }
}
/// Em pixels, na barra e no painel: na tomada há um raio verde que se vê; fora dela, não há. Vale em todos os temas. Com vidro, só no
/// primeiro: no verde acinzentado de outros cai também a borda do desenho branco sobre um fundo colorido.
#[test]
fn o_raio_da_bateria_aparece() {
    // Uma tela pequena, só com o que interessa: ler os pixels custa pelo tamanho dela.
    let mut t = Tela::com(480.0, 360.0, |e| {
        e.barra = Barra { lados: [vec![], vec![], vec!["estado".into()]], ..Barra::default() };
        (e.musica, e.brilho) = (None, None);
    });
    t.abrir(Painel::Rapido);
    t.mandar("movimento 0; sai; assenta");
    let painel = t.p.pecas().find(|p| p.2 == Papel::Area && p.1.l == 368.0).expect("o painel não abriu").1;
    let mut casos = vec![];
    for carga in [5, 60, 100] {
        casos.extend([(0, 0, carga), (0, 1, carga)]);
    }
    casos.extend((1..temas::TEMAS.len()).map(|tema| (tema, 0, 60)));
    for (tema, vidro, carga) in casos {
        let cores = &temas::TEMAS[tema];
        // Quantos pixels têm a cor do raio, na barra e no lugar do ícone no painel.
        let mut verdes = |tomada, carregando| {
            t.m.e.bateria = com_bateria(carga, tomada, carregando);
            t.mandar(&format!("vidro {vidro}; tema {tema}; assenta"));
            let px = t.p.pixels(&mut t.m).unwrap();
            let pe = t.onde("Ajustes");
            [t.onde("· Bateria"), ret(painel.x + 14.0, pe.y, 32.0, pe.a)].map(|r| {
                let linhas = (r.y as usize..r.base() as usize).map(|y| &px.dados[(y * px.l as usize + r.x as usize) * 4..][..r.l as usize * 4]);
                linhas.flat_map(|l| l.chunks_exact(4)).filter(|c| (0..3).all(|k| c[k].abs_diff((cores.cores[3] >> (8 * k)) as u8) < 24)).count()
            })
        };
        let caso = format!("{}, vidro {vidro}, {carga}%", cores.nome);
        assert_eq!(verdes(false, false), [0, 0], "{caso}: raio sem tomada");
        for carregando in [false, true] {
            let v = verdes(true, carregando);
            assert!(v.iter().all(|n| *n >= 10), "{caso}: pixels de raio na barra e no painel: {v:?}");
        }
        // Um raio da cor do fundo também teria os seus pixels.
        let luz = |c: u32| 0.299 * (c >> 16) as f32 + 0.587 * (c >> 8 & 255) as f32 + 0.114 * (c & 255) as f32;
        assert!((luz(cores.cores[3]) - luz(cores.fundo)).abs() > 80.0, "{caso}: o raio some no fundo");
    }
}

// O macaco ---------------------------------------------------------------------------------------------------------------------
/// Gestos ao acaso por toda a barra, com cada coisa aberta. Nada do que ele pede acontece: só fica anotado.
#[test]
fn o_macaco_nao_derruba_a_barra() {
    std::thread::scope(|s| {
        for (n, (_, arruma)) in BARRAS.into_iter().enumerate() {
            for (c, caso) in ["", "cheio", "vazio"].into_iter().enumerate() {
                s.spawn(move || {
                    let mut t = Tela::com(1100.0, 700.0, |e| {
                        arruma(e);
                        e.modo = [rolagem::Modo::Soltas, rolagem::Modo::Rolar, rolagem::Modo::Mac][n];
                        if !caso.is_empty() {
                            amostra::caso(e, caso);
                        }
                    });
                    t.mandar("movimento 0");
                    // Nomes que não são também palavras nossas: as frases com eles passam pela conferência da tradução.
                    let e = &mut t.m.e;
                    for a in e.catalogo.iter_mut().chain(&mut e.fixos).chain(e.fixos_menu.iter_mut().flatten()) {
                        a.nome += " 2";
                    }
                    e.montar();
                    for (i, (_, abre, roteiro, _)) in CENAS.into_iter().enumerate() {
                        abre(&mut t.m.e);
                        t.mandar(&format!("assenta; {roteiro}"));
                        let semente = (n * 1000 + c * 100 + i) as u32;
                        t.p.macaco(&mut t.m, semente, 12);
                        // Os programas e as janelas continuam indo e vindo enquanto isso.
                        let mut l = t.m.e.janelas.clone();
                        if i % 3 == 0 {
                            l.pop();
                        } else {
                            l.push(Janela { h: 500 + i as isize, titulo: format!("Outra {i}"), chave: format!("p{}", i % 4), z: 0 });
                        }
                        t.m.e.por_janelas(l, 500 + i as isize);
                    }
                });
            }
        }
    });
}
