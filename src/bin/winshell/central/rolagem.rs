//! As janelas que o winshell arruma: liga os avisos do Windows à conta de `rolar` ou de `ladrilho` e manda `mover` pôr cada janela no lugar.
//! Diálogos e janelas de tamanho fixo ficam soltos. As abertas como administrador só entram com o ajudante. Ao desligar ou sair, cada janela
//! volta para onde estava. A arrumação é a do monitor da barra: levada para outro, com o mouse ou pelas teclas, a janela fica solta lá, e volta
//! a entrar quando você a traz.
use super::*;
use crate::motor::{
    ajudante, monitores,
    mover::{self, Impulso, Mover, Pedido},
    arranjo::Arranjo,
    ladrilho::Ladrilho,
    ponteiro::Ponteiro,
    rolar::{Caixa, Rolar},
};
use std::collections::HashSet;
use winshell::{
    rolagem::{Modo as Jeito, Rolagem, LARGURAS},
    tela::Preferencias,
};

pub struct Faixa {
    pub r: Box<dyn Arranjo>,
    cfg: Rolagem,
    mover: Mover,
    /// Onde cada janela estava antes de entrar.
    antes: HashMap<isize, WINDOWPLACEMENT>,
    /// Você tirou da faixa, ou elas não servem para ela.
    soltas: HashSet<isize>,
    /// A caminho de outro monitor, desde quando. O Windows as move sem pressa: até chegarem, elas não voltam a entrar.
    saindo: Vec<(isize, Caixa, Instant)>,
    /// A última janela da faixa que esteve em uso.
    foco: isize,
    contornada: isize,
    na_mao: isize,
    /// O tamanho dela quando você a pegou.
    pegou: (i32, i32),
    /// Mandada sair de maximizada: até ela obedecer, não conta como pedido seu.
    voltando: Option<(isize, Instant)>,
    /// Só com o foco seguindo o mouse.
    ponteiro: Option<Ponteiro>,
    /// A janela embaixo do ponteiro na última vez que ele andou.
    sob: isize,
    /// Onde o ponteiro estava quando as janelas andaram. Até ele sair dali, quem mudou de lugar foram elas, e não ele.
    parado: Option<(i32, i32)>,
}
impl Faixa {
    /// Esquece as que já chegaram ao outro monitor, e as que não vão chegar.
    fn por_saindo(&mut self) {
        self.saindo.retain(|(h, _, q)| q.elapsed().as_millis() < 1500 && mover::existe(*h) && mover::no_principal(*h));
    }
}
pub type Devolvida = (isize, WINDOWPLACEMENT, Vec<Caixa>);
/// O tamanho é o mesmo; o lugar pode vir empurrado pela altura de uma barra, para caber na área nova.
fn no_lugar(a: Caixa, b: Caixa) -> bool {
    (a.l - b.l).abs() <= 3 && (a.a - b.a).abs() <= 3 && (a.x - b.x).abs() <= 3 && (a.y - b.y).abs() <= 80
}
/// Está onde a arrumação a pôs?
fn ainda_arrumada(h: isize, arrumadas: &[Caixa]) -> bool {
    !mover::maximizada(h) && mover::a_mostra(h) && mover::lugar(h).is_some_and(|r| arrumadas.iter().any(|a| no_lugar(r, *a)))
}
/// Cada jeito lembra a própria arrumação.
fn chave_dos_lugares(m: Jeito) -> &'static str {
    if m == Jeito::Lado { "LugaresLado" } else { "Lugares" }
}
fn guardar_lugares(f: &Faixa, guarda: bool) {
    let Some(p) = Preferencias::abrir("Rolagem") else { return };
    let k = chave_dos_lugares(f.cfg.modo);
    if guarda {
        p.gravar_texto(k, &f.r.para_texto());
    } else {
        p.apagar(k);
    }
}
/// As mesmas janelas, nas mesmas áreas e na mesma ordem, com a mesma em uso.
fn passar_para(velho: &dyn Arranjo, novo: &mut dyn Arranjo) {
    let (_, ativa) = velho.areas();
    for (i, l) in velho.por_area().into_iter().enumerate() {
        novo.ir_area(i);
        for h in l {
            novo.entrar(h, false);
            // A próxima entra depois desta.
            novo.focou(h);
        }
    }
    novo.ir_area(ativa);
    if let Some(h) = velho.em_uso() {
        novo.focou(h);
    }
}
impl Central {
    /// Fora do ensaio, que não pode mexer nas suas janelas.
    fn com_faixa<R>(&self, f: impl FnOnce(&mut Faixa) -> R) -> Option<R> {
        self.rolar.try_borrow_mut().ok()?.as_mut().map(f)
    }
    /// Lê a escolha dos Ajustes: liga, desliga ou só refaz as contas.
    pub(super) fn ligar_rolagem(self: &Rc<Self>) {
        if self.modo == Modo::Ensaio {
            return;
        }
        let cfg = Rolagem::ler();
        if self.manda() {
            nativa::dispensar_encaixe(cfg.modo.arruma());
        }
        // Antes de a barra e o Dock mudarem a área livre, e com ela a arrumação.
        let era = self.com_faixa(|f| f.r.arrumar()).unwrap_or_default();
        self.por_modo(&cfg);
        if !cfg.modo.arruma() {
            // Ligar de novo traz a mesma arrumação.
            self.soltar_faixa(true);
            for (h, r) in era {
                if let Some(d) = self.devolvidas.borrow_mut().iter_mut().find(|d| d.0 == h) {
                    d.2.push(r);
                }
            }
            self.ligar_encaixe(Some(cfg.vao));
            return;
        }
        self.ligar_encaixe(None);
        let ((tela, livre), outros) = (mover::monitor(), mover::outros());
        let vao = cfg.vao as f32 * self.escala();
        let largura = LARGURAS[cfg.largura].1;
        let novo = || {
            let mut r: Box<dyn Arranjo> = match cfg.modo {
                Jeito::Lado => Box::new(Ladrilho::novo(livre, tela, vao)),
                _ => Box::new(Rolar::novo(livre, tela.a, vao, largura)),
            };
            r.vestir(livre, tela, &outros, vao, largura);
            r
        };
        if self
            .com_faixa(|f| {
                if f.cfg.modo == cfg.modo {
                    f.r.vestir(livre, tela, &outros, vao, largura);
                } else {
                    // De um jeito para o outro as janelas não voltam ao lugar antigo: cada uma vai direto ao novo, na mesma área.
                    guardar_lugares(f, true);
                    let velho = std::mem::replace(&mut f.r, novo());
                    passar_para(&*velho, &mut *f.r);
                    f.cfg.modo = cfg.modo;
                }
                f.cfg = cfg;
            })
            .is_some()
        {
            self.seguir_ponteiro();
            self.arrumar();
            return self.contornar();
        }
        // Trocou de novo antes de elas chegarem ao lugar: o lugar de antes continua sendo o primeiro.
        let antes = std::mem::take(&mut *self.devolvidas.borrow_mut()).into_iter().filter(|(h, _, a)| ainda_arrumada(*h, a)).map(|(h, p, _)| (h, p)).collect();
        let mut r = novo();
        let abertas = self.que_servem(&HashSet::new());
        if let Some(t) = Preferencias::abrir("Rolagem").and_then(|p| p.texto(chave_dos_lugares(cfg.modo))) {
            r.de_texto(&t, &abertas);
        }
        mover::marcar(true);
        *self.rolar.borrow_mut() = Some(Faixa {
            r,
            cfg,
            mover: Mover::novo(self.h.0 as isize),
            antes,
            soltas: HashSet::new(),
            saindo: vec![],
            foco: 0,
            contornada: 0,
            na_mao: 0,
            pegou: (0, 0),
            voltando: None,
            ponteiro: None,
            sob: 0,
            parado: None,
        });
        self.seguir_ponteiro();
        // As que já estavam abertas entram da esquerda para a direita, e as maximizadas ocupam a tela.
        let mut novas: Vec<isize> = abertas.into_iter().filter(|h| self.com_faixa(|f| !f.r.tem(*h)) == Some(true)).collect();
        novas.sort_by_key(|h| mover::lugar(*h).map(|c| c.x));
        self.com_faixa(|f| {
            for h in &novas {
                f.r.entrar(*h, mover::maximizada(*h));
                f.r.focou(*h);
            }
        });
        self.vigia.borrow_mut().seguir_mao(true);
        self.faixa_reler();
        self.faixa_frente();
    }
    /// Tudo volta para onde estava. `guarda` lembra a arrumação para quando o winshell abrir de novo.
    pub(super) fn soltar_faixa(&self, guarda: bool) {
        let Some(mut f) = self.rolar.borrow_mut().take() else { return };
        guardar_lugares(&f, guarda);
        let arrumadas: HashMap<isize, Caixa> = f.r.arrumar().into_iter().collect();
        // A linha que move acaba antes, para não desfazer o que vem agora.
        drop(f.mover);
        if f.contornada != 0 {
            mover::contornar(f.contornada, None);
        }
        let mut devolvidas = vec![];
        for h in f.r.todas() {
            if let Some(p) = f.antes.get(&h) {
                mover::devolver(h, p);
                devolvidas.extend(arrumadas.get(&h).map(|r| (h, *p, vec![*r])));
            }
        }
        *self.devolvidas.borrow_mut() = devolvidas;
        self.em(DEVOLVER, 700);
        ajudante::largar();
        self.vigia.borrow_mut().seguir_mao(false);
        mover::marcar(false);
        if self.com(|e| e.por_areas(None)) == Some(true) {
            self.redesenhar();
        }
    }
    /// Quando a área livre muda, como ao esconder o Dock, o Windows devolve algumas janelas ao último lugar que lembra para aquela área: o da
    /// arrumação. As que voltaram para lá são postas de novo onde você as tinha deixado; as outras não são tocadas.
    pub(super) fn conferir_devolvidas(&self) {
        self.devolvidas.borrow_mut().retain(|(h, antes, arrumadas)| {
            if !mover::existe(*h) {
                return false;
            }
            if ainda_arrumada(*h, arrumadas) {
                mover::devolver(*h, antes);
            }
            true
        });
    }
    fn que_servem(&self, fora: &HashSet<isize>) -> Vec<isize> {
        let l: Vec<isize> = self.com(|e| e.janelas.iter().map(|j| j.h).collect()).unwrap_or_default();
        l.into_iter().filter(|h| !fora.contains(h) && mover::a_mostra(*h) && mover::serve(*h)).collect()
    }
    /// A lista de janelas mudou.
    pub(super) fn faixa_reler(&self) {
        let Some((soltas, dentro, fora)) = self.com_faixa(|f| {
            f.soltas.retain(|h| mover::existe(*h));
            f.antes.retain(|h, _| mover::existe(*h));
            if !mover::existe(f.na_mao) {
                f.na_mao = 0;
            }
            f.por_saindo();
            // Uma que ainda está na sua mão só entra quando você a soltar.
            (f.soltas.clone(), f.r.todas(), f.saindo.iter().map(|s| s.0).chain([f.na_mao]).collect::<Vec<_>>())
        }) else {
            // Soltas, quem o ligou foi o encaixe de uma delas.
            if ajudante::pronto() && !self.com(|e| e.janelas.iter().any(|j| mover::de_administrador(j.h))).unwrap_or(true) {
                ajudante::largar();
            }
            return;
        };
        let l: Vec<isize> = self.com(|e| e.janelas.iter().map(|j| j.h).collect()).unwrap_or_default();
        // O ajudante só roda enquanto existe uma janela de administrador.
        if l.iter().any(|h| !soltas.contains(h) && mover::de_administrador(*h)) {
            ajudante::pedir(self.h.0 as isize);
        } else {
            ajudante::largar();
        }
        // Quem já entrou fica, mesmo que mude de jeito, como um vídeo que ocupa a tela.
        let entra = |h: isize| !fora.contains(&h) && mover::serve(h) && !mover::tela_cheia(h);
        let abertas: Vec<isize> = l.into_iter().filter(|h| !soltas.contains(h) && mover::a_mostra(*h) && (dentro.contains(h) || entra(*h))).collect();
        let frente = janelas::da_frente();
        let mudou = self.com_faixa(|f| {
            // Título novo ou janela solta não mexem na faixa, e chegam o tempo todo.
            let mudou = f.r.sincronizar(&abertas, &mover::existe) || abertas.iter().any(|h| !f.antes.contains_key(h)) || abertas.contains(&frente) && f.foco != frente;
            if !mudou {
                return false;
            }
            for h in &abertas {
                if let std::collections::hash_map::Entry::Vacant(v) = f.antes.entry(*h) {
                    if let Some(p) = mover::guardar(*h) {
                        v.insert(p);
                    }
                    if mover::maximizada(*h) && !mover::tela_cheia(*h) {
                        mover::restaurar(*h);
                        f.voltando = Some((*h, Instant::now()));
                    }
                }
            }
            if abertas.contains(&frente) {
                f.r.focou(frente);
                f.foco = frente;
            } else {
                f.r.acertar_foco();
            }
            true
        });
        if mudou == Some(true) {
            self.arrumar();
            self.contornar();
        }
    }
    /// Outra janela veio para a frente.
    pub(super) fn faixa_frente(&self) {
        let h = janelas::da_frente();
        let Some(vai) = self.com_faixa(|f| {
            if !f.r.tem(h) {
                return None;
            }
            // A que você usava fechou ou foi minimizada, e o Windows escolheu outra qualquer: vale a vizinha.
            if f.foco != h && f.foco != 0 && f.r.tem(f.foco) && mover::foi_embora(f.foco) {
                let foi = f.foco;
                let abertas: Vec<isize> = f.r.todas().into_iter().filter(|x| *x != foi && mover::a_mostra(*x)).collect();
                f.r.sincronizar(&abertas, &mover::existe);
                f.r.acertar_foco();
                return Some(f.r.em_uso());
            }
            f.r.focou(h);
            Some(Some(h))
        }) else {
            return;
        };
        match vai {
            None => return,
            Some(x) => self.usar(x),
        }
        self.arrumar();
        self.contornar();
    }
    /// Dá o teclado a uma janela da faixa, ou à área de trabalho.
    fn usar(&self, h: Option<isize>) {
        self.com_faixa(|f| f.foco = h.unwrap_or(0));
        match h {
            Some(h) if janelas::da_frente() != h => janelas::por_na_frente(HWND(h as _)),
            Some(_) => {}
            None => mover::largar_teclado(),
        }
    }
    pub(super) fn arrumar(&self) {
        self.arrumar_com(None);
    }
    /// `impulso`: para que lado a coluna em uso foi, e com que força (1 é levar de verdade).
    fn arrumar_com(&self, impulso: Option<(f32, f32)>) {
        let desliza = self.com(|e| e.ap.movimento).unwrap_or(true);
        let Some((n, atual)) = self.com_faixa(|f| {
            let mut lugares = f.r.arrumar();
            lugares.retain(|x| x.0 != f.na_mao);
            // Quem move é sempre a mesma linha: assim um pedido antigo não traz de volta a que está saindo.
            f.por_saindo();
            lugares.extend(f.saindo.iter().map(|s| (s.0, s.1)));
            f.parado = Some(mover::ponteiro());
            let v = f.r.vista();
            let impulso = impulso.map(|(x, y)| Impulso { janelas: f.r.da_coluna(), x: x * v.l as f32 * 0.09, y: y * v.a as f32 * 0.11 });
            f.mover.mandar(Pedido { lugares, vista: v, desliza, atravessa: f.r.passa_por_tras(), outros: mover::outros(), impulso });
            f.r.areas()
        }) else {
            return;
        };
        if self.com(|e| e.por_areas(Some((n, atual)))) == Some(true) {
            self.redesenhar();
        }
    }
    pub(super) fn contornar(&self) {
        let cor = self.com(|e| e.ap.destaque);
        self.com_faixa(|f| {
            let quer = if f.cfg.contorno { f.foco } else { 0 };
            if f.contornada != 0 && f.contornada != quer {
                mover::contornar(f.contornada, None);
            }
            if quer != 0 {
                mover::contornar(quer, cor);
            }
            f.contornada = quer;
        });
    }
    /// A barra, o monitor ou a escala mudaram.
    pub(super) fn vista_mudou(&self) {
        let e = self.escala();
        if self.com_faixa(|f| {
            let (tela, livre) = mover::monitor();
            f.r.vestir(livre, tela, &mover::outros(), f.cfg.vao as f32 * e, LARGURAS[f.cfg.largura].1)
        }) == Some(true)
        {
            self.arrumar();
        }
        if !self.devolvidas.borrow().is_empty() {
            self.em(DEVOLVER, 500);
        }
    }
    pub(super) fn faixa_minimo(&self, h: isize, l: i32, a: i32) {
        if self.com_faixa(|f| f.na_mao != h && f.r.minimo(h, l, a)) == Some(true) {
            self.arrumar();
        }
    }

    fn seguir_ponteiro(&self) {
        let central = self.h.0 as isize;
        self.com_faixa(|f| match (f.cfg.foco_mouse, &f.ponteiro) {
            (true, None) => f.ponteiro = Ponteiro::seguir(central),
            (false, Some(_)) => f.ponteiro = None,
            _ => {}
        });
    }
    /// O ponteiro andou. Entrar em outra janela da arrumação a põe em uso, como se você tivesse clicado, menos quando isso atrapalharia: com
    /// um botão apertado, um menu, um painel ou um diálogo aberto.
    pub(super) fn faixa_ponteiro(&self) {
        if mover::ocupada() || self.painel.get().is_some() || self.visao.get().is_some() || frente_da_casa() {
            return;
        }
        let frente = janelas::da_frente();
        let p = mover::ponteiro();
        let h = janelas::original(mover::sob(p));
        let vai = self.com_faixa(|f| {
            if !f.cfg.foco_mouse || f.na_mao != 0 {
                return false;
            }
            if f.parado.is_some_and(|q| (p.0 - q.0).abs().max((p.1 - q.1).abs()) < 12) {
                f.sob = h;
                return false;
            }
            f.parado = None;
            if std::mem::replace(&mut f.sob, h) == h || h == frente || !f.r.tem(h) || !(f.r.tem(frente) || mover::area_de_trabalho(frente)) {
                return false;
            }
            // Uma beirada que mal aparece não puxa a faixa: só a que está mais dentro do que fora.
            let v = f.r.vista();
            mover::lugar(h).is_some_and(|r| (r.direita().min(v.direita()) - r.x.max(v.x)) * 2 >= r.l)
        });
        if vai == Some(true) {
            janelas::por_na_frente(HWND(h as _));
        }
    }

    // Com o mouse ------------------------------------------------------------------------------------------------------------
    pub(super) fn faixa_pegou(&self, h: isize) {
        if self.com_faixa(|f| {
            f.na_mao = h;
            f.pegou = mover::lugar(h).map_or((0, 0), |r| (r.l, r.a));
            f.r.tem(h)
        }) == Some(true)
        {
            // Sem ela no pedido, nada mais a puxa da sua mão.
            self.arrumar();
        }
    }
    pub(super) fn faixa_soltou(&self, h: isize) {
        let Some((true, dentro, solta)) = self.com_faixa(|f| (std::mem::take(&mut f.na_mao) == h, f.r.tem(h), f.soltas.contains(&h))) else { return };
        let solto = mover::lugar(h);
        match (dentro, mover::no_principal(h)) {
            (true, true) => {}
            (true, false) => return self.sair_da_faixa(h, None),
            // Trazida de outro monitor: entra onde você a soltou.
            (false, true) if !solta && mover::serve(h) && !mover::tela_cheia(h) => {
                if !self.entrar_na_faixa(h) {
                    return;
                }
            }
            _ => return,
        }
        self.com_faixa(|f| {
            // Solta no topo da tela, o Windows a maximiza: isso é tratado como o botão de maximizar.
            if !mover::maximizada(h) {
                let era = f.r.arrumar().into_iter().find(|x| x.0 == h);
                if let (Some((_, era)), Some(mut r)) = (era, solto) {
                    // Só arrastada: se ela ainda não tinha o tamanho certo, isso não foi pedido seu.
                    if !dentro || (r.l - f.pegou.0).abs() <= 2 && (r.a - f.pegou.1).abs() <= 2 {
                        (r.l, r.a) = (era.l, era.a);
                    }
                    f.r.soltou(h, r, era, mover::ponteiro());
                    f.r.focou(h);
                }
            }
        });
        self.arrumar();
        self.juntar(CHEIA, 120);
    }

    // Outros monitores -------------------------------------------------------------------------------------------------------
    /// Foi para outro monitor e lá fica solta. `para`: onde pôr, se ela ainda não está lá.
    fn sair_da_faixa(&self, h: isize, para: Option<Caixa>) {
        self.com_faixa(|f| {
            f.r.sair(h);
            f.antes.remove(&h);
            if f.foco == h {
                f.foco = 0;
            }
            f.saindo.extend(para.map(|c| (h, c, Instant::now())));
        });
        self.arrumar();
        self.contornar();
    }
    /// Veio de outro monitor: entra na arrumação, ao lado da que está em uso. Devolve se ela é das que entram.
    fn entrar_na_faixa(&self, h: isize) -> bool {
        if self.com(|e| e.janelas.iter().any(|j| j.h == h)) != Some(true) {
            return false;
        }
        self.com_faixa(|f| {
            f.saindo.retain(|s| s.0 != h);
            if !f.r.tem(h) {
                f.r.entrar(h, false);
            }
        });
        self.faixa_reler();
        true
    }
    /// Leva a janela para o monitor daquele lado: a que está na ponta da faixa sai dela, e a que volta ao da barra entra. Devolve se havia
    /// para onde ir.
    fn para_o_monitor(&self, h: isize, lado: i32) -> bool {
        if !mover::obedece(h) || mover::tela_cheia(h) {
            return false;
        }
        let Some((de, para)) = mover::ao_lado(h, lado) else { return false };
        let barra = mover::monitor().0;
        if de.tela == barra {
            let Some(r) = mover::lugar(h) else { return false };
            self.sair_da_faixa(h, Some(monitores::levar(r, &de, &para)));
        } else if para.tela != barra || !self.entrar_na_faixa(h) {
            mover::levar_para(h, &de, &para);
        }
        true
    }
    /// O botão de maximizar faz a coluna ocupar a tela, e de novo desfaz.
    pub(super) fn faixa_maximizou(&self) {
        let h = janelas::da_frente();
        let mut depois = false;
        if self.com_faixa(|f| {
            if !f.r.tem(h) || f.na_mao == h || !mover::maximizada(h) || mover::tela_cheia(h) {
                return false;
            }
            if f.voltando.is_some_and(|v| v.0 == h && v.1.elapsed().as_millis() < 400) {
                // Pode ser ela ainda obedecendo, ou você clicando depressa: olha de novo daqui a pouco.
                depois = true;
                return false;
            }
            f.voltando = Some((h, Instant::now()));
            f.r.encher(h);
            mover::restaurar(h);
            true
        }) == Some(true)
        {
            self.arrumar();
        } else if depois {
            self.juntar(CHEIA, 420);
        }
    }

    // Com o teclado ----------------------------------------------------------------------------------------------------------
    pub(super) fn ir_area(&self, i: usize) -> bool {
        let Some(mudou) = self.com_faixa(|f| f.r.ir_area(i).then(|| f.r.em_uso())) else { return false };
        if let Some(h) = mudou {
            self.arrumar();
            self.usar(h);
            self.contornar();
        }
        true
    }
    /// Abre uma área vazia ao fim da faixa ou volta à que já está lá.
    pub(super) fn ir_vazia(&self) {
        if let Some(i) = self.com_faixa(|f| {
            let areas = f.r.por_area();
            areas.len() - usize::from(areas.last().is_some_and(Vec::is_empty))
        }) {
            self.ir_area(i);
        }
    }
    pub(super) fn levar_ate(&self, i: usize) {
        let Some((mudou, de)) = self.com_faixa(|f| {
            let de = f.r.areas().1;
            (f.r.levar_ate(i), de)
        }) else {
            return;
        };
        if mudou {
            self.arrumar_com(Some((0.0, if i > de { 1.0 } else { -1.0 })));
        }
    }
    pub(super) fn ordem_da_faixa(&self) -> Option<Vec<isize>> {
        self.com_faixa(|f| f.r.todas())
    }
    pub(super) fn faixa(self: &Rc<Self>, k: Fixo) {
        if k == Fixo::Todas {
            return self.alternar_visao();
        }
        if k == Fixo::Rolaveis {
            let mut c = Rolagem::ler();
            c.alternar();
            c.gravar();
            winshell::rolagem::avisar();
            return;
        }
        let frente = janelas::da_frente();
        if k == Fixo::Flutuar {
            return self.flutuar(frente);
        }
        let para = match k {
            Fixo::LevarEsquerda => -1,
            Fixo::LevarDireita => 1,
            _ => 0,
        };
        // Com você em outro monitor, levar mexe com a janela que você está usando, e não com uma que ficou na faixa.
        if para != 0 && mover::comum(frente) && !mover::no_principal(frente) && self.com_faixa(|f| !f.r.tem(frente)) == Some(true) {
            self.para_o_monitor(frente, para);
            return;
        }
        let Some(depois) = self.com_faixa(|f| {
            f.r.tecla(k).then(|| f.r.em_uso())
        })
        else {
            return;
        };
        // Levada, a coluna dá um impulso; no fim da faixa, só um toque, para você saber que não há mais nada ali.
        let lado = match k {
            Fixo::Esquerda | Fixo::LevarEsquerda => Some((-1.0, 0.0)),
            Fixo::Direita | Fixo::LevarDireita => Some((1.0, 0.0)),
            Fixo::Acima | Fixo::LevarAcima | Fixo::AreaAcima | Fixo::LevarAreaAcima => Some((0.0, -1.0)),
            Fixo::Abaixo | Fixo::LevarAbaixo | Fixo::AreaAbaixo | Fixo::LevarAreaAbaixo => Some((0.0, 1.0)),
            _ => None,
        };
        let Some(depois) = depois else {
            let em_uso = self.com_faixa(|f| f.r.em_uso()).flatten().filter(|_| para != 0);
            if em_uso.is_some_and(|h| self.para_o_monitor(h, para)) {
                return;
            }
            return self.arrumar_com(lado.map(|(x, y)| (x * 0.2, y * 0.2)));
        };
        let leva = matches!(k, Fixo::LevarEsquerda | Fixo::LevarDireita | Fixo::LevarAcima | Fixo::LevarAbaixo | Fixo::LevarAreaAcima | Fixo::LevarAreaAbaixo);
        self.arrumar_com(lado.filter(|_| leva));
        self.usar(depois);
        self.contornar();
    }
    fn flutuar(&self, h: isize) {
        let Some(mudou) = self.com_faixa(|f| {
            if f.soltas.remove(&h) {
                return true;
            }
            if !f.r.tem(h) {
                return false;
            }
            f.r.sair(h);
            f.soltas.insert(h);
            if let Some(p) = f.antes.remove(&h) {
                mover::devolver(h, &p);
            }
            true
        }) else {
            return;
        };
        if mudou {
            self.faixa_reler();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use winshell::atalhos::Fixo;
    /// Trocar o jeito de arrumar não perde janela nenhuma, nem a muda de área ou de ordem, e a que está em uso continua a mesma.
    #[test]
    fn de_um_jeito_para_o_outro() {
        let (v, t) = (Caixa { x: 0, y: 44, l: 1920, a: 1036 }, Caixa { x: 0, y: 0, l: 1920, a: 1080 });
        let mut s = 31u32;
        let mut acaso = |n: usize| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) as usize % n
        };
        for vez in 0..400 {
            let (mut velho, mut novo): (Box<dyn Arranjo>, Box<dyn Arranjo>) = (Box::new(Rolar::novo(v, t.a, 8.0, 0.5)), Box::new(Ladrilho::novo(v, t, 8.0)));
            if vez % 2 == 1 {
                std::mem::swap(&mut velho, &mut novo);
            }
            for h in 1..=acaso(12) as isize {
                velho.ir_area(acaso(4));
                velho.entrar(h, false);
                velho.focou(h);
                for _ in 0..3 {
                    velho.tecla(Fixo::TODOS[acaso(Fixo::TODOS.len())]);
                }
            }
            passar_para(&*velho, &mut *novo);
            let areas = |r: &dyn Arranjo| {
                let mut l = r.por_area();
                l.truncate(l.iter().rposition(|a| !a.is_empty()).map_or(0, |i| i + 1));
                (l, r.areas().1, r.em_uso())
            };
            assert_eq!(areas(&*novo), areas(&*velho), "{vez}");
        }
    }
    /// Ao soltar todas, só volta ao lugar antigo quem ainda está onde a arrumação pôs: a que você mudou fica onde você deixou.
    #[test]
    fn a_que_voce_mudou_fica() {
        let a = Caixa { x: 8, y: 52, l: 948, a: 1020 };
        for b in [a, Caixa { y: 8, ..a }, Caixa { y: 96, ..a }, Caixa { x: 10, l: 946, ..a }] {
            assert!(no_lugar(b, a), "{b:?}");
        }
        for b in [Caixa { x: 40, ..a }, Caixa { y: 200, ..a }, Caixa { l: 900, ..a }, Caixa { a: 900, ..a }] {
            assert!(!no_lugar(b, a), "{b:?}");
        }
    }
}
