//! As janelas roláveis de verdade: liga os avisos do Windows à conta de `rolar` e manda `mover` pôr cada janela no lugar.
//! Diálogos e janelas de tamanho fixo ficam soltos. As abertas como administrador só entram com o ajudante. Ao desligar ou sair, cada janela
//! volta para onde estava.
use super::*;
use crate::motor::{
    ajudante,
    mover::{self, Impulso, Mover, Pedido},
    rolar::Rolar,
};
use std::collections::HashSet;
use winshell::{
    rolagem::{Rolagem, LARGURAS},
    tela::Preferencias,
};

pub struct Faixa {
    pub r: Rolar,
    cfg: Rolagem,
    mover: Mover,
    /// Onde cada janela estava antes de entrar.
    antes: HashMap<isize, WINDOWPLACEMENT>,
    /// Você tirou da faixa, ou elas não servem para ela.
    soltas: HashSet<isize>,
    /// A última janela da faixa que esteve em uso.
    foco: isize,
    contornada: isize,
    na_mao: isize,
    /// Mandada sair de maximizada: até ela obedecer, não conta como pedido seu.
    voltando: Option<(isize, Instant)>,
}
impl Central {
    /// Fora do ensaio, que não pode mexer nas suas janelas.
    fn com_faixa<R>(&self, f: impl FnOnce(&mut Faixa) -> R) -> Option<R> {
        self.rolar.try_borrow_mut().ok()?.as_mut().map(f)
    }
    /// Lê a escolha dos Ajustes: liga, desliga ou só refaz as contas.
    pub(super) fn ligar_rolagem(&self) {
        if self.modo == Modo::Ensaio {
            return;
        }
        let cfg = Rolagem::ler();
        if !cfg.ligada {
            // Ligar de novo traz a mesma arrumação.
            self.soltar_faixa(true);
            return;
        }
        let (tela, livre) = mover::monitor();
        let vao = cfg.vao as f32 * self.escala();
        let largura = LARGURAS[cfg.largura].1;
        if self.com_faixa(|f| (f.r.vao, f.r.largura, f.cfg) = (vao, largura, cfg)).is_some() {
            self.arrumar();
            return self.contornar();
        }
        let mut r = Rolar::novo(livre, tela.a, vao, largura);
        let abertas = self.que_servem(&HashSet::new());
        if let Some(t) = Preferencias::abrir("Rolagem").and_then(|p| p.texto("Lugares")) {
            r.de_texto(&t, &abertas);
        }
        mover::marcar(true);
        *self.rolar.borrow_mut() = Some(Faixa {
            r,
            cfg,
            mover: Mover::novo(self.h.0 as isize),
            antes: HashMap::new(),
            soltas: HashSet::new(),
            foco: 0,
            contornada: 0,
            na_mao: 0,
            voltando: None,
        });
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
        let Some(f) = self.rolar.borrow_mut().take() else { return };
        if let Some(p) = Preferencias::abrir("Rolagem") {
            if guarda {
                p.gravar_texto("Lugares", &f.r.para_texto());
            } else {
                p.apagar("Lugares");
            }
        }
        // A linha que move acaba antes, para não desfazer o que vem agora.
        drop(f.mover);
        if f.contornada != 0 {
            mover::contornar(f.contornada, None);
        }
        for h in f.r.todas() {
            if let Some(p) = f.antes.get(&h) {
                mover::devolver(h, p);
            }
        }
        ajudante::largar();
        self.vigia.borrow_mut().seguir_mao(false);
        mover::marcar(false);
        if self.com(|e| e.por_areas(None)) == Some(true) {
            self.redesenhar();
        }
    }
    fn que_servem(&self, fora: &HashSet<isize>) -> Vec<isize> {
        let l: Vec<isize> = self.com(|e| e.janelas.iter().map(|j| j.h).collect()).unwrap_or_default();
        l.into_iter().filter(|h| !fora.contains(h) && mover::a_mostra(*h) && mover::serve(*h)).collect()
    }
    /// A lista de janelas mudou.
    pub(super) fn faixa_reler(&self) {
        let Some((soltas, dentro)) = self.com_faixa(|f| {
            f.soltas.retain(|h| mover::existe(*h));
            f.antes.retain(|h, _| mover::existe(*h));
            (f.soltas.clone(), f.r.todas())
        }) else {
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
        let abertas: Vec<isize> =
            l.into_iter().filter(|h| !soltas.contains(h) && mover::a_mostra(*h) && (dentro.contains(h) || mover::serve(*h) && !mover::tela_cheia(*h))).collect();
        let frente = janelas::da_frente();
        let mudou = self.com_faixa(|f| {
            // Título novo ou janela solta não mexem na faixa, e chegam o tempo todo.
            let mudou = f.r.sincronizar(&abertas, mover::existe) || abertas.iter().any(|h| !f.antes.contains_key(h)) || abertas.contains(&frente) && f.foco != frente;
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
            if f.na_mao != 0 && !mover::existe(f.na_mao) {
                f.na_mao = 0;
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
                f.r.sincronizar(&abertas, mover::existe);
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
            let v = f.r.vista;
            let impulso = impulso.map(|(x, y)| Impulso { janelas: f.r.da_coluna(), x: x * v.l as f32 * 0.09, y: y * v.a as f32 * 0.11 });
            f.mover.mandar(Pedido { lugares, vista: v, desliza, impulso });
            (f.r.areas.len(), f.r.ativa)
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
            let vao = f.cfg.vao as f32 * e;
            let mudou = (f.r.vista, f.r.tela, f.r.vao) != (livre, tela.a, vao);
            (f.r.vista, f.r.tela, f.r.vao) = (livre, tela.a, vao);
            mudou
        }) == Some(true)
        {
            self.arrumar();
        }
    }
    pub(super) fn faixa_minimo(&self, h: isize, l: i32, a: i32) {
        if self.com_faixa(|f| f.na_mao != h && ((l > 0 && f.r.minimo(h, l)) | (a > 0 && f.r.minimo_a(h, a)))) == Some(true) {
            self.arrumar();
        }
    }

    // Com o mouse ------------------------------------------------------------------------------------------------------------
    pub(super) fn faixa_pegou(&self, h: isize) {
        self.com_faixa(|f| {
            if f.r.tem(h) {
                f.na_mao = h;
            }
        });
    }
    pub(super) fn faixa_soltou(&self, h: isize) {
        if self.com_faixa(|f| {
            if std::mem::take(&mut f.na_mao) != h {
                return false;
            }
            // Solta no topo da tela, o Windows a maximiza: isso é tratado como o botão de maximizar.
            if !mover::maximizada(h) {
                let era = f.r.arrumar().into_iter().find(|x| x.0 == h);
                if let (Some((_, era)), Some(r)) = (era, mover::lugar(h)) {
                    f.r.soltou(h, r, era);
                    f.r.focou(h);
                }
            }
            true
        }) == Some(true)
        {
            self.arrumar();
            self.juntar(CHEIA, 120);
        }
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
    pub(super) fn levar_ate(&self, i: usize) {
        let Some((mudou, de)) = self.com_faixa(|f| {
            let de = f.r.ativa;
            (f.r.levar_ate(i), de)
        }) else {
            return;
        };
        if mudou {
            self.arrumar_com(Some((0.0, if i > de { 1.0 } else { -1.0 })));
        }
    }
    pub(super) fn faixa(&self, k: Fixo) {
        if k == Fixo::Rolaveis {
            let mut c = Rolagem::ler();
            c.ligada = !c.ligada;
            c.gravar();
            winshell::rolagem::avisar();
            return;
        }
        let frente = janelas::da_frente();
        if k == Fixo::Flutuar {
            return self.flutuar(frente);
        }
        let Some(depois) = self.com_faixa(|f| {
            let r = &mut f.r;
            let mudou = match k {
                Fixo::Esquerda => r.andar(-1),
                Fixo::Direita => r.andar(1),
                Fixo::Acima => r.subir(-1),
                Fixo::Abaixo => r.subir(1),
                Fixo::LevarEsquerda => r.levar(-1),
                Fixo::LevarDireita => r.levar(1),
                Fixo::LevarAcima => r.levar_vertical(-1),
                Fixo::LevarAbaixo => r.levar_vertical(1),
                Fixo::AreaAcima => r.passar(-1),
                Fixo::AreaAbaixo => r.passar(1),
                Fixo::LevarAreaAcima => r.levar_area(-1),
                Fixo::LevarAreaAbaixo => r.levar_area(1),
                Fixo::MaisEstreita => r.alargar_um(-1),
                Fixo::MaisLarga => r.alargar_um(1),
                Fixo::MaisBaixa => r.crescer_um(-1),
                Fixo::MaisAlta => r.crescer_um(1),
                Fixo::Largura => r.alargar(),
                Fixo::Encher => r.em_uso().is_some_and(|h| r.encher(h)),
                Fixo::Centro => r.centrar(),
                Fixo::Juntar => r.juntar(),
                _ => false,
            };
            mudou.then(|| r.em_uso())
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
