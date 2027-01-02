//! O que o botão esquerdo quer dizer sobre os itens: escolher, abrir, levar ou cercar com o laço. Só lógica, sem tela: qualquer
//! sequência de gestos pode ser ensaiada.

/// Um item e a lista dele: o número do item recomeça em cada pasta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quem {
    pub carga: u32,
    pub id: u32,
}
/// Como o item estava quando o botão desceu nele.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aperto {
    pub quem: Quem,
    /// Já estava escolhido.
    pub ja: bool,
    /// Longe do nome: arrastar dali faz um laço.
    pub vazio: bool,
    /// Abre com um clique só, como as pastas do Início.
    pub um_clique: bool,
    pub ctrl: bool,
    pub shift: bool,
}
/// O que a janela faz em resposta.
#[derive(Clone, Debug, PartialEq)]
pub enum Faz {
    Nada,
    Clicar { quem: Quem, ctrl: bool, shift: bool },
    Abrir(Quem),
    /// Começa a levar os escolhidos.
    Levar(Quem),
    /// Começa o laço, que se soma a estes.
    Cercar(Vec<u32>),
    /// O laço foi cancelado: a seleção volta a ser esta.
    Voltar(Vec<u32>),
    /// Soltou o que levava.
    Largar,
}
#[derive(Clone, Debug, Default, PartialEq)]
enum Fase {
    #[default]
    Solto,
    Item(Aperto, Vec<u32>),
    Fundo(Vec<u32>),
    Laco(Vec<u32>),
    Arraste,
    /// Cancelado no meio: nada vale até o botão subir.
    Desistiu,
}
#[derive(Default)]
pub struct Gesto {
    fase: Fase,
    /// Onde caiu este aperto, e onde caiu o anterior.
    ultimo: Option<Quem>,
    anterior: Option<Quem>,
}

/// Os dois cliques de um duplo precisam cair no mesmo item: a lista pode ter andado embaixo do mouse.
fn duplo_vale(anterior: Option<Quem>, atual: Quem, duplo: bool) -> bool {
    duplo && anterior == Some(atual)
}

impl Gesto {
    /// O botão desceu em algum lugar da janela. Vem antes de `no_item` e de `no_fundo`.
    pub fn desceu(&mut self) {
        self.anterior = self.ultimo.take();
        self.fase = Fase::Solto;
    }
    /// `antes`: quem estava escolhido, se o aperto soma à seleção.
    pub fn no_item(&mut self, a: Aperto, duplo: bool, antes: Vec<u32>) -> Faz {
        self.ultimo = Some(a.quem);
        // O primeiro clique já abriu uma pasta: o segundo cairia no que surgiu embaixo do mouse.
        if duplo && self.anterior.is_some_and(|q| q.carga != a.quem.carga) {
            self.fase = Fase::Desistiu;
            return Faz::Nada;
        }
        if duplo_vale(self.anterior, a.quem, duplo) && !a.ctrl && !a.shift {
            self.fase = Fase::Desistiu;
            return Faz::Abrir(a.quem);
        }
        self.fase = Fase::Item(a, antes);
        // Se já estava escolhido, espera soltar: pode ser o começo de um arraste com todos.
        if a.ja {
            Faz::Nada
        } else {
            Faz::Clicar { quem: a.quem, ctrl: a.ctrl, shift: a.shift }
        }
    }
    pub fn no_fundo(&mut self, antes: Vec<u32>) {
        self.fase = Fase::Fundo(antes);
    }
    /// O mouse andou com o botão apertado. `quem`: o item em que o botão desceu, ou nenhum no fundo. `pode`: dá para levar o item.
    pub fn andou(&mut self, quem: Option<Quem>, pode: bool) -> Faz {
        match (std::mem::take(&mut self.fase), quem) {
            (Fase::Item(a, antes), Some(q)) if a.quem == q && a.vazio && !a.ja => {
                self.fase = Fase::Laco(antes.clone());
                Faz::Cercar(antes)
            }
            (Fase::Item(a, _), Some(q)) if a.quem == q && pode => {
                self.fase = Fase::Arraste;
                Faz::Levar(q)
            }
            (Fase::Fundo(antes), None) => {
                self.fase = Fase::Laco(antes.clone());
                Faz::Cercar(antes)
            }
            (Fase::Item(..) | Fase::Fundo(_), _) => {
                self.fase = Fase::Desistiu;
                Faz::Nada
            }
            (f, _) => {
                self.fase = f;
                Faz::Nada
            }
        }
    }
    /// O botão subiu. `em`: o item embaixo do mouse, se for o mesmo do aperto.
    pub fn subiu(&mut self, em: Option<Quem>) -> Faz {
        match std::mem::take(&mut self.fase) {
            Fase::Item(a, _) if a.um_clique && !a.ctrl && !a.shift => {
                if em == Some(a.quem) {
                    Faz::Abrir(a.quem)
                } else {
                    Faz::Nada
                }
            }
            Fase::Item(a, _) if a.ja => Faz::Clicar { quem: a.quem, ctrl: a.ctrl, shift: a.shift },
            Fase::Arraste => Faz::Largar,
            _ => Faz::Nada,
        }
    }
    /// Esc, o outro botão do mouse, ou a pasta trocada com o botão apertado.
    pub fn desistir(&mut self) -> Faz {
        let fase = std::mem::take(&mut self.fase);
        if fase != Fase::Solto {
            self.fase = Fase::Desistiu;
        }
        match fase {
            Fase::Laco(antes) => Faz::Voltar(antes),
            _ => Faz::Nada,
        }
    }
    /// O botão desceu na lista e ainda não subiu, mesmo que o gesto já tenha sido cancelado.
    pub fn apertado(&self) -> bool {
        self.fase != Fase::Solto
    }
    /// Há um aperto que ainda pode virar alguma coisa.
    pub fn no_meio(&self) -> bool {
        !matches!(self.fase, Fase::Solto | Fase::Desistiu)
    }
    pub fn levando(&self) -> bool {
        self.fase == Fase::Arraste
    }
    pub fn cercando(&self) -> bool {
        matches!(self.fase, Fase::Laco(_))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{
        itens::*,
        lista::{testes::Acaso, *},
    };

    /// Uma janela de mentira: a lista de verdade, obedecendo aos gestos como a tela obedece.
    struct Mesa {
        g: Gesto,
        l: Lista,
        carga: u32,
        /// O que está sendo levado, pelos nomes.
        leva: Option<Vec<String>>,
        laco: Option<Vec<u32>>,
        largou: Vec<Vec<String>>,
        abriu: Vec<String>,
        clique_abre: bool,
    }
    fn modo() -> Modo {
        Modo { forma: Forma::Detalhes, ordem: Ordem::Nome, desc: false, agrupar: None, ocultos: false, misto: false, filtro: String::new() }
    }
    impl Mesa {
        fn nova() -> Mesa {
            let mut m = Mesa { g: Gesto::default(), l: Lista::default(), carga: 0, leva: None, laco: None, largou: vec![], abriu: vec![], clique_abre: false };
            m.pasta("a", 8);
            m
        }
        /// Outra pasta na mesma janela: os números dos itens recomeçam.
        fn pasta(&mut self, letra: &str, n: usize) {
            self.carga += 1;
            self.l = Lista::default();
            self.l.receber((0..n).map(|k| Item::novo(format!("{letra}{k}"), false, 1, 1, 0, 0)).collect());
            self.l.arrumar(&modo(), &Relogio::novo());
            if !self.g.levando() {
                let f = self.g.desistir();
                self.fazer(f);
            }
        }
        fn quem(&self, pos: usize) -> Option<Quem> {
            self.l.em(pos).map(|i| Quem { carga: self.carga, id: i.id })
        }
        fn nomes(&self) -> Vec<String> {
            self.l.escolhidos().into_iter().map(|p| self.l.em(p).unwrap().nome.clone()).collect()
        }
        fn ids(&self) -> Vec<u32> {
            self.l.itens.iter().filter(|i| i.sel).map(|i| i.id).collect()
        }
        fn fazer(&mut self, f: Faz) -> Faz {
            let pos = |l: &Lista, q: Quem, c: u32| if q.carga == c { l.pos(q.id) } else { None };
            match &f {
                Faz::Nada => {}
                Faz::Clicar { quem, ctrl, shift } => {
                    if let Some(p) = pos(&self.l, *quem, self.carga) {
                        self.l.clicar(p, *ctrl, *shift);
                    }
                }
                Faz::Abrir(q) => {
                    if let Some(p) = pos(&self.l, *q, self.carga) {
                        self.l.so(p);
                        self.abriu.extend(self.nomes());
                    }
                }
                Faz::Levar(_) => self.leva = Some(self.nomes()),
                Faz::Cercar(a) => self.laco = Some(a.clone()),
                Faz::Voltar(a) => {
                    self.laco = None;
                    self.l.marcar(&[], a);
                }
                Faz::Largar => self.largou.extend(self.leva.take()),
            }
            f
        }
        fn aperta(&mut self, pos: usize, vazio: bool, duplo: bool, ctrl: bool, shift: bool) -> Faz {
            self.g.desceu();
            (self.leva, self.laco) = (None, None);
            let antes = if ctrl || shift { self.ids() } else { vec![] };
            let Some(quem) = self.quem(pos) else {
                if !ctrl && !shift {
                    self.l.nenhum();
                }
                self.g.no_fundo(antes);
                return Faz::Nada;
            };
            let a = Aperto { quem, ja: self.l.em(pos).unwrap().sel, vazio, um_clique: self.clique_abre, ctrl, shift };
            let f = self.g.no_item(a, duplo, antes);
            self.fazer(f)
        }
        /// `pos`: onde o botão desceu. `cerca`: o que o laço, se houver, toca agora.
        fn anda(&mut self, pos: usize, cerca: &[usize]) -> Faz {
            let f = self.g.andou(self.quem(pos), true);
            let f = self.fazer(f);
            if let Some(a) = &self.laco {
                self.l.marcar(cerca, a);
            }
            f
        }
        fn solta(&mut self, pos: usize) -> Faz {
            let f = self.g.subiu(self.quem(pos));
            self.laco = None;
            self.fazer(f)
        }
        fn esc(&mut self) {
            let f = self.g.desistir();
            self.leva = None;
            self.fazer(f);
        }
    }
    const FUNDO: usize = 99;

    #[test]
    fn dois_cliques_abrem_so_o_mesmo_item() {
        let mut m = Mesa::nova();
        m.aperta(2, false, false, false, false);
        m.solta(2);
        m.aperta(2, false, true, false, false);
        m.solta(2);
        assert_eq!(m.abriu, ["a2"]);
        // A lista andou entre um clique e outro: o segundo só escolhe.
        m.aperta(3, false, false, false, false);
        m.solta(3);
        m.aperta(4, false, true, false, false);
        m.solta(4);
        assert_eq!((m.abriu.len(), m.nomes()), (1, vec!["a4".to_string()]));
        // Um clique no fundo no meio também desfaz o par.
        m.aperta(FUNDO, false, false, false, false);
        m.solta(FUNDO);
        m.aperta(4, false, true, false, false);
        assert_eq!(m.abriu.len(), 1);
        // Com Ctrl, dois cliques marcam e desmarcam.
        m.solta(4);
        m.aperta(4, false, false, true, false);
        m.solta(4);
        m.aperta(4, false, true, true, false);
        m.solta(4);
        assert_eq!((m.abriu.len(), m.nomes()), (1, vec!["a4".to_string()]));
    }
    /// No Início um clique já abre a pasta. O segundo, de quem clica duas vezes por hábito, cai na lista que acabou de surgir.
    #[test]
    fn segundo_clique_nao_vale_para_a_pasta_que_surgiu() {
        let mut m = Mesa::nova();
        m.clique_abre = true;
        m.aperta(2, false, false, false, false);
        assert_eq!(m.solta(2), Faz::Abrir(m.quem(2).unwrap()));
        m.clique_abre = false;
        m.pasta("b", 8);
        assert_eq!(m.aperta(2, false, true, false, false), Faz::Nada);
        assert_eq!((m.anda(2, &[]), m.solta(2)), (Faz::Nada, Faz::Nada));
        assert_eq!((m.abriu.as_slice(), m.nomes().len()), (&["a2".to_string()][..], 0));
        // Dali em diante tudo volta ao normal.
        m.aperta(2, false, false, false, false);
        m.solta(2);
        m.aperta(2, false, true, false, false);
        assert_eq!(m.abriu, ["a2", "b2"]);
        // Soltar fora da pasta do Início não abre.
        m.clique_abre = true;
        m.aperta(1, false, false, false, false);
        assert_eq!(m.solta(3), Faz::Nada);
    }
    #[test]
    fn arrastar_um_ja_escolhido_leva_todos() {
        for (ctrl, shift) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut m = Mesa::nova();
            m.l.marcar(&[1, 3, 5], &[]);
            m.aperta(3, false, false, ctrl, shift);
            m.anda(3, &[]);
            assert_eq!(m.leva.as_deref(), Some(&["a1".to_string(), "a3".into(), "a5".into()][..]), "ctrl {ctrl} shift {shift}");
            m.solta(6);
            assert_eq!((m.largou.len(), m.nomes().len()), (1, 3));
        }
        // Sem arrastar, o clique vale ao soltar, com as teclas de quando desceu.
        let clica = |ctrl, shift| {
            let mut m = Mesa::nova();
            m.l.marcar(&[1, 3, 5], &[]);
            m.aperta(3, false, false, ctrl, shift);
            assert_eq!(m.nomes().len(), 3);
            m.solta(3);
            m.nomes()
        };
        assert_eq!(clica(false, false), ["a3"]);
        assert_eq!(clica(true, false), ["a1", "a5"]);
        assert_eq!(clica(false, true), ["a1", "a2", "a3"]);
    }
    #[test]
    fn arrastar_um_nao_escolhido_escolhe_antes() {
        let mut m = Mesa::nova();
        m.l.marcar(&[1, 3], &[]);
        m.aperta(5, false, false, false, false);
        m.anda(5, &[]);
        assert_eq!(m.leva.as_deref(), Some(&["a5".to_string()][..]));
        let mut m = Mesa::nova();
        m.l.marcar(&[1, 3], &[]);
        m.aperta(5, false, false, true, false);
        m.anda(5, &[]);
        assert_eq!(m.leva.as_ref().map(Vec::len), Some(3));
    }
    #[test]
    fn esc_vale_ate_soltar() {
        let mut m = Mesa::nova();
        m.aperta(2, false, false, false, false);
        m.anda(2, &[]);
        m.esc();
        for _ in 0..3 {
            assert_eq!(m.anda(2, &[]), Faz::Nada);
        }
        assert_eq!(m.solta(4), Faz::Nada);
        assert!(m.leva.is_none() && m.largou.is_empty());
        // O laço cancelado devolve a seleção de antes.
        m.l.marcar(&[0, 1], &[]);
        m.aperta(FUNDO, false, false, true, false);
        m.anda(FUNDO, &[4, 5, 6]);
        assert_eq!(m.nomes().len(), 5);
        m.esc();
        m.anda(FUNDO, &[4, 5, 6]);
        m.solta(FUNDO);
        assert_eq!(m.nomes(), ["a0", "a1"]);
        // Sem nada no meio, Esc não é do gesto.
        assert!(!m.g.no_meio());
        m.esc();
        assert_eq!(m.nomes().len(), 2);
    }
    #[test]
    fn laco_do_vazio_da_linha_soma_com_ctrl() {
        let mut m = Mesa::nova();
        m.l.marcar(&[6, 7], &[]);
        m.aperta(2, true, false, true, false);
        m.anda(2, &[2, 3]);
        assert_eq!(m.nomes(), ["a2", "a3", "a6", "a7"]);
        m.solta(2);
        // Sem Ctrl recomeça.
        m.aperta(1, true, false, false, false);
        m.anda(1, &[1]);
        assert_eq!(m.nomes(), ["a1"]);
        m.solta(1);
        // No vazio de quem já está escolhido, arrastar leva.
        m.aperta(1, true, false, false, false);
        assert_eq!(m.anda(1, &[]), Faz::Levar(m.quem(1).unwrap()));
    }
    /// Com o botão apertado a pasta mudou: o item de mesmo número na outra não tem nada com isso.
    #[test]
    fn pasta_trocada_com_o_botao_apertado() {
        let mut m = Mesa::nova();
        m.aperta(2, false, false, false, false);
        m.pasta("b", 8);
        assert_eq!((m.anda(2, &[]), m.solta(2)), (Faz::Nada, Faz::Nada));
        assert!(m.nomes().is_empty());
        // Quem já está sendo levado continua, para poder soltar na outra aba.
        m.aperta(2, false, false, false, false);
        m.anda(2, &[]);
        m.pasta("c", 8);
        assert_eq!(m.solta(5), Faz::Largar);
        assert_eq!(m.largou, [["b2"]]);
    }
    #[test]
    fn o_que_nao_se_leva_tambem_nao_vira_clique() {
        let mut m = Mesa::nova();
        m.l.marcar(&[1, 2], &[]);
        m.g.desceu();
        let a = Aperto { quem: m.quem(1).unwrap(), ja: true, vazio: false, um_clique: false, ctrl: false, shift: false };
        assert_eq!(m.g.no_item(a, false, vec![]), Faz::Nada);
        assert_eq!(m.g.andou(m.quem(1), false), Faz::Nada);
        assert_eq!(m.g.andou(m.quem(1), true), Faz::Nada);
        assert_eq!(m.g.subiu(m.quem(1)), Faz::Nada);
    }
    /// Gestos ao acaso, conferidos pelo que aconteceu e não pelo estado de dentro.
    #[test]
    fn ao_acaso() {
        for semente in 1..400u64 {
            let mut s = Acaso(semente * 104_729);
            let mut m = Mesa::nova();
            m.clique_abre = semente % 5 == 0;
            let mut onde = FUNDO;
            // O que se viu desde o último aperto.
            let (mut apertado, mut cancelado, mut comecou, mut antes) = (false, false, false, vec![]);
            let mut anterior: Option<Quem> = None;
            let mut par = false;
            let mut historia = vec![];
            for _ in 0..120 {
                let (abertos, largados) = (m.abriu.len(), m.largou.len());
                let gesto = s.de(9);
                historia.push(gesto);
                let f = match gesto {
                    0..=2 => {
                        onde = if s.de(5) == 0 { FUNDO } else { s.de(8) };
                        let quem = m.quem(onde);
                        par = quem.is_some() && quem == anterior;
                        anterior = quem;
                        antes = m.nomes();
                        (apertado, cancelado, comecou) = (true, false, false);
                        let duplo = s.de(2) == 0;
                        par &= duplo;
                        m.aperta(onde, s.de(3) == 0, duplo, s.de(4) == 0, s.de(4) == 0)
                    }
                    3 | 4 if apertado => {
                        let cerca = [s.de(8), s.de(8)];
                        m.anda(onde, &cerca)
                    }
                    5 | 6 if apertado => {
                        apertado = false;
                        m.solta(if s.de(4) == 0 { s.de(8) } else { onde })
                    }
                    7 if apertado => {
                        m.esc();
                        cancelado = true;
                        Faz::Nada
                    }
                    8 if s.de(3) == 0 => {
                        let levava = m.leva.clone();
                        m.pasta(["b", "c", "d"][s.de(3)], 8);
                        assert_eq!(m.leva, levava, "trocar de pasta não mexe no que está na mão");
                        cancelado |= levava.is_none();
                        Faz::Nada
                    }
                    _ => Faz::Nada,
                };
                let diz = || format!("semente {semente}: {historia:?} -> {f:?}");
                match &f {
                    Faz::Levar(q) => {
                        assert!(!cancelado && !comecou, "{}", diz());
                        comecou = true;
                        let leva = m.leva.clone().unwrap();
                        let nome = m.l.em(m.l.pos(q.id).unwrap()).unwrap().nome.clone();
                        assert!(leva.contains(&nome), "levou sem o item apertado. {}", diz());
                        // Quem já estava escolhido leva exatamente o que estava escolhido.
                        if antes.contains(&nome) {
                            assert_eq!(leva, antes, "{}", diz());
                        }
                    }
                    Faz::Cercar(_) => {
                        assert!(!cancelado && !comecou, "{}", diz());
                        comecou = true;
                    }
                    Faz::Largar => assert!(!cancelado && comecou && m.largou.len() == largados + 1, "{}", diz()),
                    Faz::Abrir(q) => {
                        assert!(!cancelado && !comecou, "{}", diz());
                        assert!(par || m.clique_abre, "{}", diz());
                        assert_eq!(m.abriu.len(), abertos + 1, "{}", diz());
                        assert_eq!(m.quem(m.l.pos(q.id).unwrap()), Some(*q));
                    }
                    Faz::Clicar { .. } => assert!(!cancelado && !comecou, "{}", diz()),
                    Faz::Nada | Faz::Voltar(_) => assert_eq!((m.abriu.len(), m.largou.len()), (abertos, largados), "{}", diz()),
                }
                assert!(m.leva.is_none() || m.g.levando(), "{}", diz());
                assert!(m.laco.is_none() || m.g.cercando(), "{}", diz());
            }
        }
    }
}
