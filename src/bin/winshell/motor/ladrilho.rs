//! A conta das janelas lado a lado, sem tocar em janela nenhuma. Em cada área a tela inteira é dividida entre as janelas abertas:
//! a nova fica com metade do espaço da que está em uso, cortado no lado mais comprido. As áreas têm número fixo e a última à mostra
//! está sempre vazia. Quem move de verdade é `mover`.
//! Cada programa tem um tamanho mínimo, e nem toda divisão respeita o de todos: quando a de costume não cabe, `planejar` procura outra
//! em que ninguém fique por cima de ninguém.
use super::{
    arranjo::Arranjo,
    monitores::{sumir, ALEM},
    rolar::Caixa,
};
use std::collections::{HashMap, HashSet};
use winshell::atalhos::Fixo;

#[derive(Clone, Debug, PartialEq)]
enum No {
    Janela(isize),
    /// Dois pedaços. `lado`: um ao lado do outro, um embaixo do outro, ou o que o formato do espaço pedir.
    Par { lado: Option<bool>, parte: f32, um: Box<No>, dois: Box<No> },
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Area {
    raiz: Option<No>,
    foco: isize,
    /// A janela em uso cobre as outras.
    cheia: bool,
}
#[derive(Clone, Debug)]
pub struct Ladrilho {
    areas: Vec<Area>,
    ativa: usize,
    vista: Caixa,
    tela: Caixa,
    vao: f32,
    /// As áreas esperam dos lados. Com outro monitor, que pode estar ao lado, elas apareceriam nele: esperam em cima e embaixo de todos.
    outros: Vec<Caixa>,
    /// Existem, mas não estão à mostra: o lugar delas na divisão fica guardado.
    sumidas: HashSet<isize>,
    /// O menor tamanho que cada programa aceitou.
    minimos: HashMap<isize, (f32, f32)>,
}
/// Win + 1 a 9.
const AREAS: usize = 9;
const PASSO: f32 = 0.04;
const MENOR: f32 = 0.08;
const PASSOS: [f32; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pedaco {
    x: f32,
    y: f32,
    l: f32,
    a: f32,
}
/// Como um espaço é dividido em dois.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Corte {
    AoLado,
    EmCima,
    /// Não cabem nem ao lado nem em cima: ocupam o mesmo lugar, e aparece a que está em uso.
    Pilha,
}
impl Corte {
    fn de(deitado: bool) -> Corte {
        if deitado { Corte::AoLado } else { Corte::EmCima }
    }
}
/// O corte de cada par à mostra, pela chave dele, e o espaço entre as janelas.
#[derive(Clone, Debug)]
struct Plano {
    vao: f32,
    cortes: HashMap<isize, Corte>,
}
impl Plano {
    fn corte(&self, dois: &No) -> Corte {
        self.cortes.get(&dois.primeira()).copied().unwrap_or(Corte::AoLado)
    }
    fn cortar(&self, p: Pedaco, corte: Corte, parte: f32) -> (Pedaco, Pedaco) {
        match corte {
            Corte::AoLado => {
                let l = (p.l - self.vao) * parte;
                (Pedaco { l, ..p }, Pedaco { x: p.x + l + self.vao, l: p.l - self.vao - l, ..p })
            }
            Corte::EmCima => {
                let a = (p.a - self.vao) * parte;
                (Pedaco { a, ..p }, Pedaco { y: p.y + a + self.vao, a: p.a - self.vao - a, ..p })
            }
            Corte::Pilha => (p, p),
        }
    }
}
/// Quantas divisões podem virar para tudo caber: são 2 elevado a isto tentativas.
const VIRAM: usize = 7;
/// Até quantas janelas vale procurar outro agrupamento: com mais, elas já não cabem ou a conta fica cara.
const REAGRUPA: usize = VIRAM + 1;
impl No {
    /// A primeira janela. A do segundo pedaço de um par não se repete em nenhum outro par: serve de chave dele.
    fn primeira(&self) -> isize {
        match self {
            No::Janela(h) => *h,
            No::Par { um, .. } => um.primeira(),
        }
    }
    fn janelas(&self, v: &mut Vec<isize>) {
        match self {
            No::Janela(h) => v.push(*h),
            No::Par { um, dois, .. } => {
                um.janelas(v);
                dois.janelas(v);
            }
        }
    }
    fn tem(&self, h: isize) -> bool {
        match self {
            No::Janela(j) => *j == h,
            No::Par { um, dois, .. } => um.tem(h) || dois.tem(h),
        }
    }
    fn folha(&mut self, h: isize) -> Option<&mut No> {
        match self {
            No::Janela(j) if *j == h => Some(self),
            No::Janela(_) => None,
            No::Par { um, dois, .. } => {
                if um.tem(h) {
                    um.folha(h)
                } else {
                    dois.folha(h)
                }
            }
        }
    }
    /// Sem a janela, o vizinho fica com o espaço todo. `None`: não sobrou nada.
    fn sem(self, h: isize) -> Option<No> {
        match self {
            No::Janela(j) => (j != h).then_some(self),
            No::Par { lado, parte, um, dois } => match (um.sem(h), dois.sem(h)) {
                (Some(a), Some(b)) => Some(No::Par { lado, parte, um: Box::new(a), dois: Box::new(b) }),
                (a, b) => a.or(b),
            },
        }
    }
    /// `h` divide o espaço de `com`. `antes`: fica à esquerda ou em cima.
    fn dividir(&mut self, com: isize, h: isize, lado: Option<bool>, antes: bool) -> bool {
        let Some(f) = self.folha(com) else { return false };
        let (a, b) = if antes { (h, com) } else { (com, h) };
        *f = No::Par { lado, parte: 0.5, um: Box::new(No::Janela(a)), dois: Box::new(No::Janela(b)) };
        true
    }
    fn trocar(&mut self, a: isize, b: isize) {
        match self {
            No::Janela(j) if *j == a => *j = b,
            No::Janela(j) if *j == b => *j = a,
            No::Janela(_) => {}
            No::Par { um, dois, .. } => {
                um.trocar(a, b);
                dois.trocar(a, b);
            }
        }
    }
}

impl Ladrilho {
    pub fn novo(vista: Caixa, tela: Caixa, vao: f32) -> Ladrilho {
        Ladrilho { areas: vec![Area::default()], ativa: 0, vista, tela, vao, outros: vec![], sumidas: HashSet::new(), minimos: HashMap::new() }
    }
    fn onde(&self, h: isize) -> Option<usize> {
        self.areas.iter().position(|a| a.raiz.as_ref().is_some_and(|r| r.tem(h)))
    }
    fn da_area(&self, a: usize) -> Vec<isize> {
        let mut v = vec![];
        if let Some(r) = &self.areas[a].raiz {
            r.janelas(&mut v);
        }
        v
    }
    fn vivas(&self, a: usize) -> Vec<isize> {
        self.da_area(a).into_iter().filter(|h| !self.sumidas.contains(h)).collect()
    }
    fn viva(&self, n: &No) -> bool {
        match n {
            No::Janela(h) => !self.sumidas.contains(h),
            No::Par { um, dois, .. } => self.viva(um) || self.viva(dois),
        }
    }
    /// Ficam as áreas até a última com janelas ou até a área ativa.
    fn ordenar(&mut self) {
        let cheia = self.areas.iter().rposition(|a| a.raiz.is_some()).map_or(0, |i| i + 1);
        let n = cheia.max(self.ativa + 1);
        self.areas.resize(n, Area::default());
        self.ativa = self.ativa.min(n - 1);
    }
    fn tirar(&mut self, h: isize) {
        let Some(a) = self.onde(h) else { return };
        // Quem fica com o espaço dela fica também com o teclado.
        let herdeira = self.vizinha_na_arvore(a, h);
        let area = &mut self.areas[a];
        area.raiz = area.raiz.take().and_then(|r| r.sem(h));
        if area.foco == h {
            area.foco = herdeira.unwrap_or(0);
            area.cheia = false;
        }
    }
    fn vizinha_na_arvore(&self, a: usize, h: isize) -> Option<isize> {
        fn busca(n: &No, h: isize) -> Option<&No> {
            match n {
                No::Janela(_) => None,
                No::Par { um, dois, .. } => {
                    if **um == No::Janela(h) {
                        Some(dois)
                    } else if **dois == No::Janela(h) {
                        Some(um)
                    } else {
                        busca(um, h).or_else(|| busca(dois, h))
                    }
                }
            }
        }
        let mut v = vec![];
        busca(self.areas[a].raiz.as_ref()?, h)?.janelas(&mut v);
        v.into_iter().find(|j| !self.sumidas.contains(j))
    }

    // Conta ------------------------------------------------------------------------------------------------------------------
    fn inteiro(&self, vao: f32) -> Pedaco {
        let v = self.vista;
        Pedaco { x: v.x as f32 + vao, y: v.y as f32 + vao, l: v.l as f32 - 2.0 * vao, a: v.a as f32 - 2.0 * vao }
    }
    /// O menor espaço em que estas janelas cabem.
    fn minimo_de(&self, n: &No, pl: &Plano) -> (f32, f32) {
        match n {
            No::Janela(h) => self.minimos.get(h).copied().unwrap_or((0.0, 0.0)),
            No::Par { um, dois, .. } => {
                if !self.viva(um) {
                    return self.minimo_de(dois, pl);
                }
                if !self.viva(dois) {
                    return self.minimo_de(um, pl);
                }
                let (a, b) = (self.minimo_de(um, pl), self.minimo_de(dois, pl));
                match pl.corte(dois) {
                    Corte::AoLado => (a.0 + b.0 + pl.vao, a.1.max(b.1)),
                    Corte::EmCima => (a.0.max(b.0), a.1 + b.1 + pl.vao),
                    Corte::Pilha => (a.0.max(b.0), a.1.max(b.1)),
                }
            }
        }
    }
    /// Os cortes de costume. `i` é o espaço que cada par teria com tudo dividido por igual: é o formato dele que decide o lado. Assim,
    /// mudar um tamanho nunca vira uma divisão de lado.
    fn de_costume(&self, n: &No, i: Pedaco, pl: &mut Plano, ordem: &mut Vec<isize>) {
        let No::Par { lado, um, dois, .. } = n else { return };
        match (self.viva(um), self.viva(dois)) {
            (true, true) => {
                let c = Corte::de(lado.unwrap_or(i.l >= i.a));
                pl.cortes.insert(dois.primeira(), c);
                ordem.push(dois.primeira());
                let (a, b) = pl.cortar(i, c, 0.5);
                self.de_costume(um, a, pl, ordem);
                self.de_costume(dois, b, pl, ordem);
            }
            (true, _) => self.de_costume(um, i, pl, ordem),
            _ => self.de_costume(dois, i, pl, ordem),
        }
    }
    fn cabe(&self, n: &No, pl: &Plano) -> bool {
        let (m, p) = (self.minimo_de(n, pl), self.inteiro(pl.vao));
        m.0 <= p.l + 0.5 && m.1 <= p.a + 0.5
    }
    /// A divisão desta área. A de costume, se todas as janelas cabem nela. Senão, a que vira menos coisas e menos encolhe alguém; se nem
    /// virando cabe, o espaço entre as janelas diminui; por último, as que sobram dividem o mesmo lugar.
    fn planejar(&self, n: &No) -> Plano {
        let mut pl = Plano { vao: self.vao, cortes: HashMap::new() };
        let mut ordem = vec![];
        self.de_costume(n, self.inteiro(self.vao), &mut pl, &mut ordem);
        if self.cabe(n, &pl) || ordem.is_empty() {
            return pl;
        }
        // Quanto cada uma teria se nenhuma tivesse mínimo.
        let mut queria = vec![];
        self.por(n, self.inteiro(self.vao), &pl, false, &mut queria);
        let nota = |p: &Plano, viradas: u32| {
            let mut r = vec![];
            self.por(n, self.inteiro(p.vao), p, true, &mut r);
            let pior = r.iter().zip(&queria).map(|((_, a), (_, q))| {
                let forma = (4.0 * a.l.min(a.a) / a.l.max(a.a).max(1.0)).min(1.0);
                (a.l * a.a / (q.l * q.a).max(1.0)).min(1.0) * forma
            });
            pior.fold(1.0f32, f32::min) * 0.97f32.powi(viradas as i32)
        };
        let melhor = |base: &Plano, pares: &[isize]| {
            let mut m: Option<(f32, Plano)> = None;
            let pares = &pares[..pares.len().min(VIRAM)];
            for quais in 0u32..1 << pares.len() {
                let mut p = base.clone();
                for (_, k) in pares.iter().enumerate().filter(|(j, _)| quais >> j & 1 == 1) {
                    let c = p.cortes[k];
                    p.cortes.insert(*k, Corte::de(c != Corte::AoLado));
                }
                if self.cabe(n, &p) {
                    let x = nota(&p, quais.count_ones());
                    if m.as_ref().is_none_or(|m| x > m.0) {
                        m = Some((x, p));
                    }
                }
            }
            m
        };
        for k in [1.0, 0.5, 0.0] {
            if let Some((_, p)) = melhor(&Plano { vao: self.vao * k, ..pl.clone() }, &ordem) {
                return p;
            }
        }
        // Uma pilha de cada vez, até caber.
        while !ordem.is_empty() {
            let uma = (0..ordem.len()).filter_map(|j| {
                let mut p = pl.clone();
                p.cortes.insert(ordem[j], Corte::Pilha);
                let resto: Vec<isize> = ordem.iter().copied().filter(|k| *k != ordem[j]).collect();
                melhor(&p, &resto)
            });
            if let Some((_, p)) = uma.max_by(|a, b| a.0.total_cmp(&b.0)) {
                return p;
            }
            if let Some(k) = ordem.pop() {
                pl.cortes.insert(k, Corte::Pilha);
            }
        }
        pl
    }
    /// Virar não bastou: procura quem dividir com quem para todas caberem sem pilha. Só muda a divisão guardada quando acha.
    fn reagrupar(&mut self, a: usize) {
        let Some(n) = self.areas[a].raiz.as_ref().filter(|n| self.viva(n)) else { return };
        let v = self.vivas(a);
        if !(3..=REAGRUPA).contains(&v.len()) || !self.planejar(n).cortes.values().any(|c| *c == Corte::Pilha) {
            return;
        }
        let Some(novo) = [1.0, 0.5, 0.0].iter().find_map(|k| self.agrupar(&v, self.vao * k)) else { return };
        // As que não estão à mostra continuam na área, no fim.
        let mut todas = vec![];
        n.janelas(&mut todas);
        let par = |um, h| No::Par { lado: None, parte: 0.5, um: Box::new(um), dois: Box::new(No::Janela(h)) };
        self.areas[a].raiz = Some(todas.into_iter().filter(|h| !v.contains(h)).fold(novo, par));
    }
    /// De todas as divisões em que as janelas cabem com esse espaço, a que deixa a menor delas maior.
    fn agrupar(&self, v: &[isize], vao: f32) -> Option<No> {
        /// O tamanho que um grupo pede, e de que dois grupos ele é feito: qual, e qual jeito dele.
        type Jeito = (f32, f32, Option<((usize, usize), (usize, usize))>);
        fn montar(t: &[Vec<Jeito>], v: &[isize], (g, i): (usize, usize)) -> No {
            match t[g][i].2 {
                None => No::Janela(v[g.trailing_zeros() as usize]),
                Some((a, b)) => No::Par { lado: None, parte: 0.5, um: Box::new(montar(t, v, a)), dois: Box::new(montar(t, v, b)) },
            }
        }
        let p = self.inteiro(vao);
        let mut t: Vec<Vec<Jeito>> = vec![vec![]; 1 << v.len()];
        for g in 1..t.len() {
            let mut r: Vec<Jeito> = vec![];
            if g.is_power_of_two() {
                let m = self.minimos.get(&v[g.trailing_zeros() as usize]).copied().unwrap_or((0.0, 0.0));
                r.push((m.0, m.1, None));
            }
            // Cada grupo em dois; o primeiro fica com a janela que vem antes.
            let mut a = (g - 1) & g;
            while a > 0 {
                let b = g ^ a;
                if a & (g & g.wrapping_neg()) != 0 {
                    for (i, x) in t[a].iter().enumerate() {
                        for (j, y) in t[b].iter().enumerate() {
                            let de = Some(((a, i), (b, j)));
                            for n in [(x.0 + y.0 + vao, x.1.max(y.1), de), (x.0.max(y.0), x.1 + y.1 + vao, de)] {
                                if n.0 <= p.l + 0.5 && n.1 <= p.a + 0.5 && !r.iter().any(|o| o.0 <= n.0 && o.1 <= n.1) {
                                    r.retain(|o| !(n.0 <= o.0 && n.1 <= o.1));
                                    r.push(n);
                                }
                            }
                        }
                    }
                }
                a = (a - 1) & g;
            }
            t[g] = r;
        }
        let tudo = t.len() - 1;
        let justa = p.l * p.a / v.len() as f32;
        let nota = |n: &No| {
            let pl = self.planejar(n);
            let mut r = vec![];
            self.por(n, self.inteiro(pl.vao), &pl, true, &mut r);
            r.iter().map(|(_, a)| (a.l * a.a / justa).min(1.0) * (4.0 * a.l.min(a.a) / a.l.max(a.a).max(1.0)).min(1.0)).fold(1.0f32, f32::min)
        };
        (0..t[tudo].len()).map(|i| montar(&t, v, (tudo, i))).map(|n| (nota(&n), n)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// A divisão de verdade: ninguém fica menor do que aceita.
    fn dividido(&self, p: Pedaco, parte: f32, um: &No, dois: &No, pl: &Plano, minimos: bool) -> (Corte, Pedaco, Pedaco) {
        let corte = pl.corte(dois);
        let (ma, mb) = if minimos { (self.minimo_de(um, pl), self.minimo_de(dois, pl)) } else { ((0.0, 0.0), (0.0, 0.0)) };
        let (livre, ma, mb) = if corte == Corte::EmCima { (p.a - pl.vao, ma.1, mb.1) } else { (p.l - pl.vao, ma.0, mb.0) };
        let parte = if livre <= 0.0 {
            0.5
        } else if ma + mb > livre {
            ma / (ma + mb)
        } else {
            // Justos, os dois limites se cruzam por um arredondamento: `clamp` não aceitaria.
            parte.min(1.0 - mb / livre).max(ma / livre)
        };
        let (a, b) = pl.cortar(p, corte, parte);
        (corte, a, b)
    }
    fn por(&self, n: &No, p: Pedaco, pl: &Plano, minimos: bool, r: &mut Vec<(isize, Pedaco)>) {
        match n {
            No::Janela(h) => r.push((*h, p)),
            No::Par { parte, um, dois, .. } => match (self.viva(um), self.viva(dois)) {
                (true, true) => {
                    let (_, a, b) = self.dividido(p, *parte, um, dois, pl, minimos);
                    self.por(um, a, pl, minimos, r);
                    self.por(dois, b, pl, minimos, r);
                }
                (true, false) => self.por(um, p, pl, minimos, r),
                (false, true) => self.por(dois, p, pl, minimos, r),
                _ => {}
            },
        }
    }
    fn lugares(&self, a: usize) -> Vec<(isize, Pedaco)> {
        let mut r = vec![];
        if let Some(n) = self.areas[a].raiz.as_ref().filter(|n| self.viva(n)) {
            let pl = self.planejar(n);
            self.por(n, self.inteiro(pl.vao), &pl, true, &mut r);
        }
        r
    }

    // Direções ---------------------------------------------------------------------------------------------------------------
    /// A janela encostada na que está em uso, naquele lado: a que divide a borda mais comprida com ela.
    fn ao_lado(&self, x: i32, y: i32) -> Option<isize> {
        let l = self.lugares(self.ativa);
        let foco = self.areas[self.ativa].foco;
        let eu = l.iter().find(|j| j.0 == foco)?.1;
        let junto = |a0: f32, a1: f32, b0: f32, b1: f32| a1.min(b1) - a0.max(b0);
        l.iter()
            .filter(|j| j.0 != foco)
            .filter_map(|(h, p)| {
                let (longe, comum) = if x != 0 {
                    (if x > 0 { p.x - (eu.x + eu.l) } else { eu.x - (p.x + p.l) }, junto(eu.y, eu.y + eu.a, p.y, p.y + p.a))
                } else {
                    (if y > 0 { p.y - (eu.y + eu.a) } else { eu.y - (p.y + p.a) }, junto(eu.x, eu.x + eu.l, p.x, p.x + p.l))
                };
                (longe > -1.0 && comum > 1.0).then_some((*h, longe, comum))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|j| j.0)
    }
    fn andar(&mut self, x: i32, y: i32) -> bool {
        if self.areas[self.ativa].cheia {
            // Com uma cobrindo a tela, as setas passam pelas outras, uma a uma.
            let v = self.vivas(self.ativa);
            let Some(i) = v.iter().position(|h| *h == self.areas[self.ativa].foco) else { return false };
            let j = i as i32 + x + y;
            if j < 0 || j as usize >= v.len() {
                return false;
            }
            self.areas[self.ativa].foco = v[j as usize];
            return true;
        }
        let Some(h) = self.ao_lado(x, y).or_else(|| self.na_pilha(x + y)) else { return false };
        self.areas[self.ativa].foco = h;
        true
    }
    /// A seguinte, ou a anterior, das que dividem o mesmo lugar com a que está em uso.
    fn na_pilha(&self, d: i32) -> Option<isize> {
        let l = self.lugares(self.ativa);
        let foco = self.areas[self.ativa].foco;
        let i = l.iter().position(|j| j.0 == foco)?;
        let igual = |j: &&(isize, Pedaco)| j.1 == l[i].1;
        if d > 0 { l[i + 1..].iter().find(igual) } else { l[..i].iter().rev().find(igual) }.map(|j| j.0)
    }
    /// Troca de lugar com a vizinha.
    fn levar(&mut self, x: i32, y: i32) -> bool {
        let Some(h) = self.ao_lado(x, y).filter(|_| !self.areas[self.ativa].cheia) else { return false };
        let a = &mut self.areas[self.ativa];
        let foco = a.foco;
        if let Some(r) = &mut a.raiz {
            r.trocar(foco, h);
        }
        true
    }

    // Tamanho ----------------------------------------------------------------------------------------------------------------
    /// Mexe na divisão mais próxima que corta naquele sentido. `borda`: só a divisão daquele lado da janela (-1 esquerda ou cima, 1 o
    /// outro, 0 qualquer uma). `f` recebe a parte da janela e o tamanho do espaço dividido, e devolve a parte nova.
    fn repartir(&mut self, h: isize, deitado: bool, borda: i32, f: &dyn Fn(f32, f32) -> f32) -> bool {
        let Some(a) = self.onde(h) else { return false };
        let Some(mut raiz) = self.areas[a].raiz.take() else { return false };
        let pl = self.planejar(&raiz);
        let mudou = self.repartir_em(&mut raiz, self.inteiro(pl.vao), &pl, h, deitado, borda, f);
        self.areas[a].raiz = Some(raiz);
        mudou
    }
    #[allow(clippy::too_many_arguments)]
    fn repartir_em(&self, n: &mut No, p: Pedaco, pl: &Plano, h: isize, quer: bool, borda: i32, f: &dyn Fn(f32, f32) -> f32) -> bool {
        let No::Par { parte, um, dois, .. } = n else { return false };
        let no_um = um.tem(h);
        if !no_um && !dois.tem(h) {
            return false;
        }
        match (self.viva(um), self.viva(dois)) {
            (true, true) => {}
            (true, _) => return self.repartir_em(um, p, pl, h, quer, borda, f),
            _ => return self.repartir_em(dois, p, pl, h, quer, borda, f),
        }
        let (corte, a, b) = self.dividido(p, *parte, um, dois, pl, true);
        // A divisão mais de dentro tem preferência: é a que encosta na janela.
        if if no_um { self.repartir_em(um, a, pl, h, quer, borda, f) } else { self.repartir_em(dois, b, pl, h, quer, borda, f) } {
            return true;
        }
        let deitado = corte == Corte::AoLado;
        if corte == Corte::Pilha || deitado != quer || borda != 0 && (borda > 0) != no_um {
            return false;
        }
        let livre = if deitado { p.l } else { p.a } - pl.vao;
        let agora = if deitado { a.l } else { a.a } / livre.max(1.0);
        let minha = if no_um { agora } else { 1.0 - agora };
        let nova = f(minha, livre).clamp(MENOR, 1.0 - MENOR);
        if (nova - minha).abs() < 0.002 {
            return false;
        }
        *parte = if no_um { nova } else { 1.0 - nova };
        true
    }
    /// Vira a divisão em que a janela está: de lado a lado para uma em cima da outra.
    fn virar(&mut self) -> bool {
        let (a, h) = (self.ativa, self.areas[self.ativa].foco);
        let Some(mut raiz) = self.areas[a].raiz.take() else { return false };
        let pl = self.planejar(&raiz);
        let ok = self.virar_em(&mut raiz, &pl, h);
        self.areas[a].raiz = Some(raiz);
        ok
    }
    fn virar_em(&self, n: &mut No, pl: &Plano, h: isize) -> bool {
        let No::Par { lado, um, dois, .. } = n else { return false };
        let (vu, vd) = (self.viva(um), self.viva(dois));
        if !(vu && vd) {
            return self.virar_em(if vu { um } else { dois }, pl, h);
        }
        if um.tem(h) && self.virar_em(um, pl, h) || dois.tem(h) && self.virar_em(dois, pl, h) {
            return true;
        }
        if !um.tem(h) && !dois.tem(h) {
            return false;
        }
        *lado = Some(pl.corte(dois) != Corte::AoLado);
        true
    }
    /// Todas do mesmo tamanho: cada divisão dá a cada lado conforme quantas janelas ele tem.
    fn igualar(&mut self) -> bool {
        fn em(n: &mut No, viva: &dyn Fn(isize) -> bool) -> f32 {
            match n {
                No::Janela(h) => viva(*h) as u8 as f32,
                No::Par { parte, um, dois, .. } => {
                    let (a, b) = (em(um, viva), em(dois, viva));
                    if a > 0.0 && b > 0.0 {
                        *parte = a / (a + b);
                    }
                    a + b
                }
            }
        }
        let s = &self.sumidas;
        let Some(r) = &mut self.areas[self.ativa].raiz else { return false };
        em(r, &|h| !s.contains(&h)) > 1.0
    }
}

impl Arranjo for Ladrilho {
    fn vestir(&mut self, vista: Caixa, tela: Caixa, outros: &[Caixa], vao: f32, _: f32) -> bool {
        let mudou = (self.vista, self.tela, self.vao) != (vista, tela, vao) || self.outros != outros;
        (self.vista, self.tela, self.vao) = (vista, tela, vao);
        self.outros = outros.to_vec();
        mudou
    }
    fn vista(&self) -> Caixa {
        self.vista
    }
    fn passa_por_tras(&self) -> bool {
        false
    }
    fn areas(&self) -> (usize, usize) {
        (self.areas.len(), self.ativa)
    }
    fn tem(&self, h: isize) -> bool {
        self.onde(h).is_some()
    }
    fn todas(&self) -> Vec<isize> {
        (0..self.areas.len()).flat_map(|a| self.da_area(a)).collect()
    }
    fn por_area(&self) -> Vec<Vec<isize>> {
        (0..self.areas.len()).map(|a| self.da_area(a)).collect()
    }
    fn em_uso(&self) -> Option<isize> {
        let a = &self.areas[self.ativa];
        (a.foco != 0 && a.raiz.as_ref().is_some_and(|r| r.tem(a.foco)) && !self.sumidas.contains(&a.foco)).then_some(a.foco)
    }
    fn da_coluna(&self) -> Vec<isize> {
        self.em_uso().into_iter().collect()
    }
    fn entrar(&mut self, h: isize, cheia: bool) {
        if self.tem(h) {
            return;
        }
        let vivas = self.vivas(self.ativa);
        let a = &mut self.areas[self.ativa];
        match &mut a.raiz {
            None => a.raiz = Some(No::Janela(h)),
            Some(r) => {
                // Divide com a que está em uso; se ela não estiver à mostra, com a última.
                let com = if vivas.contains(&a.foco) { a.foco } else { vivas.last().copied().unwrap_or(0) };
                if !r.dividir(com, h, None, false) {
                    let velha = std::mem::replace(r, No::Janela(h));
                    *r = No::Par { lado: None, parte: 0.5, um: Box::new(velha), dois: Box::new(No::Janela(h)) };
                }
            }
        }
        a.foco = h;
        a.cheia = cheia && vivas.is_empty();
        self.ordenar();
    }
    fn sair(&mut self, h: isize) {
        self.tirar(h);
        self.sumidas.remove(&h);
        self.minimos.remove(&h);
        self.ordenar();
    }
    fn sincronizar(&mut self, abertas: &[isize], existe: &dyn Fn(isize) -> bool) -> bool {
        let mut mudou = false;
        for h in self.todas() {
            if abertas.contains(&h) {
                mudou |= self.sumidas.remove(&h);
            } else if existe(h) {
                mudou |= self.sumidas.insert(h);
            } else {
                self.sair(h);
                mudou = true;
            }
        }
        for h in abertas {
            if !self.tem(*h) {
                self.entrar(*h, false);
                mudou = true;
            }
        }
        mudou
    }
    fn focou(&mut self, h: isize) -> bool {
        let Some(a) = self.onde(h) else { return false };
        let mudou = (self.ativa, self.areas[a].foco) != (a, h);
        // Outra janela veio para a frente: a que cobria a tela volta ao lugar dela.
        if self.areas[a].foco != h {
            self.areas[a].cheia = false;
        }
        self.areas[a].foco = h;
        self.ir_area(a);
        mudou
    }
    fn acertar_foco(&mut self) {
        let vivas = self.vivas(self.ativa);
        let foco = self.areas[self.ativa].foco;
        if !vivas.contains(&foco) {
            let v = self.vizinha_na_arvore(self.ativa, foco).or_else(|| vivas.last().copied());
            self.areas[self.ativa].foco = v.unwrap_or(0);
        }
    }
    fn ir_area(&mut self, i: usize) -> bool {
        let i = i.min(AREAS - 1);
        if i == self.ativa {
            return false;
        }
        if i >= self.areas.len() {
            self.areas.resize(i + 1, Area::default());
        }
        self.ativa = i;
        self.ordenar();
        self.acertar_foco();
        true
    }
    fn levar_ate(&mut self, i: usize) -> bool {
        let i = i.min(AREAS - 1);
        let Some(h) = self.em_uso().filter(|_| i != self.ativa) else { return false };
        self.tirar(h);
        if i >= self.areas.len() {
            self.areas.resize(i + 1, Area::default());
        }
        self.ativa = i;
        self.acertar_foco();
        self.entrar(h, false);
        true
    }
    fn encher(&mut self, h: isize) -> bool {
        let Some(a) = self.onde(h) else { return false };
        let a = &mut self.areas[a];
        a.cheia = !(a.cheia && a.foco == h);
        a.foco = h;
        true
    }
    fn minimo(&mut self, h: isize, l: i32, a: i32) -> bool {
        if !self.tem(h) {
            return false;
        }
        let m = self.minimos.entry(h).or_default();
        let antes = *m;
        if l > 0 {
            m.0 = l as f32;
        }
        if a > 0 {
            m.1 = a as f32;
        }
        antes != *m
    }
    fn soltou(&mut self, h: isize, r: Caixa, era: Caixa, ponto: (i32, i32)) {
        let mudou = |a: i32, b: i32| (a - b).abs() > 8;
        if mudou(r.l, era.l) || mudou(r.a, era.a) {
            for (deitado, novo, velho, comeco) in [(true, r.l, era.l, mudou(r.x, era.x)), (false, r.a, era.a, mudou(r.y, era.y))] {
                if mudou(novo, velho) {
                    let d = (novo - velho) as f32;
                    let muda = |minha: f32, livre: f32| minha + d / livre.max(1.0);
                    let borda = if comeco { -1 } else { 1 };
                    let _ = self.repartir(h, deitado, borda, &muda);
                }
            }
            return;
        }
        if !mudou(r.x, era.x) && !mudou(r.y, era.y) {
            return;
        }
        let Some(a) = self.onde(h) else { return };
        let (x, y) = (ponto.0 as f32, ponto.1 as f32);
        let Some((alvo, p)) = self.lugares(a).into_iter().find(|(j, p)| *j != h && x >= p.x && x < p.x + p.l && y >= p.y && y < p.y + p.a) else { return };
        // No meio da outra, as duas trocam; perto de uma borda, divide o espaço dela daquele lado.
        let (fx, fy) = ((x - p.x) / p.l, (y - p.y) / p.a);
        let bordas = [(fx, true, true), (1.0 - fx, true, false), (fy, false, true), (1.0 - fy, false, false)];
        let perto = bordas.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 < 0.3);
        let area = &mut self.areas[a];
        match perto {
            None => {
                if let Some(r) = &mut area.raiz {
                    r.trocar(h, alvo);
                }
            }
            Some((_, deitado, antes)) => {
                area.raiz = area.raiz.take().and_then(|r| r.sem(h));
                if let Some(r) = &mut area.raiz {
                    r.dividir(alvo, h, Some(deitado), antes);
                }
            }
        }
        area.foco = h;
    }
    fn tecla(&mut self, k: Fixo) -> bool {
        let foco = self.em_uso();
        let mut tamanho = |deitado: bool, d: f32| foco.is_some_and(|h| self.repartir(h, deitado, 0, &|p, _| p + d));
        match k {
            Fixo::MaisEstreita => tamanho(true, -PASSO),
            Fixo::MaisLarga => tamanho(true, PASSO),
            Fixo::MaisBaixa => tamanho(false, -PASSO),
            Fixo::MaisAlta => tamanho(false, PASSO),
            Fixo::Largura => {
                let proxima = |p: f32, _: f32| PASSOS.into_iter().find(|x| *x > p + 0.02).unwrap_or(PASSOS[0]);
                foco.is_some_and(|h| self.repartir(h, true, 0, &proxima))
            }
            Fixo::Esquerda => self.andar(-1, 0),
            Fixo::Direita => self.andar(1, 0),
            Fixo::Acima => self.andar(0, -1),
            Fixo::Abaixo => self.andar(0, 1),
            Fixo::LevarEsquerda => self.levar(-1, 0),
            Fixo::LevarDireita => self.levar(1, 0),
            Fixo::LevarAcima => self.levar(0, -1),
            Fixo::LevarAbaixo => self.levar(0, 1),
            Fixo::AreaAcima => self.ativa > 0 && self.ir_area(self.ativa - 1),
            Fixo::AreaAbaixo => (self.ativa + 1 < self.areas.len() || self.areas[self.ativa].raiz.is_some()) && self.ir_area(self.ativa + 1),
            Fixo::LevarAreaAcima => self.ativa > 0 && self.levar_ate(self.ativa - 1),
            Fixo::LevarAreaAbaixo => self.levar_ate(self.ativa + 1),
            Fixo::Encher => foco.is_some_and(|h| self.encher(h)),
            Fixo::Centro => self.igualar(),
            Fixo::Juntar => self.virar(),
            _ => false,
        }
    }
    fn arrumar(&mut self) -> Vec<(isize, Caixa)> {
        let mut r = vec![];
        let (sobe, desce) = sumir(self.tela.a, &self.outros);
        for a in 0..self.areas.len() {
            self.reagrupar(a);
            let (dx, dy) = match (a as i32 - self.ativa as i32).signum() {
                0 => (0, 0),
                lado if self.outros.is_empty() => (lado * (self.tela.l + ALEM), 0),
                lado => (0, if lado < 0 { -sobe } else { desce }),
            };
            let area = &self.areas[a];
            for (h, p) in self.lugares(a) {
                let p = if area.cheia && area.foco == h { self.inteiro(self.vao) } else { p };
                let (x0, y0, x1, y1) = (p.x.round() as i32, p.y.round() as i32, (p.x + p.l).round() as i32, (p.y + p.a).round() as i32);
                r.push((h, Caixa { x: x0 + dx, y: y0 + dy, l: (x1 - x0).max(1), a: (y1 - y0).max(1) }));
            }
        }
        r
    }
    fn para_texto(&self) -> String {
        fn no(n: &No, t: &mut String) {
            match n {
                No::Janela(h) => *t += &format!(" {h}"),
                No::Par { lado, parte, um, dois } => {
                    *t += &format!(" {}{parte:.4}", match lado { None => 'x', Some(true) => 'l', Some(false) => 'a' });
                    no(um, t);
                    no(dois, t);
                }
            }
        }
        let linha = |a: &Area| {
            let mut t = format!("{} {}", a.foco, a.cheia as u8);
            if let Some(r) = &a.raiz {
                no(r, &mut t);
            }
            t
        };
        std::iter::once(self.ativa.to_string()).chain(self.areas.iter().map(linha)).collect::<Vec<_>>().join("\n")
    }
    fn de_texto(&mut self, t: &str, abertas: &[isize]) {
        /// `Err`: o texto não faz sentido. `Ok(None)`: as janelas daquele pedaço já fecharam.
        fn no(p: &mut std::str::SplitWhitespace, fundo: u32, vale: &mut dyn FnMut(isize) -> bool) -> Result<Option<No>, ()> {
            let x = p.next().filter(|_| fundo < 64).ok_or(())?;
            let lado = match x.as_bytes().first() {
                Some(b'x') => None,
                Some(b'l') => Some(true),
                Some(b'a') => Some(false),
                _ => {
                    let h = x.parse().map_err(|_| ())?;
                    return Ok(vale(h).then_some(No::Janela(h)));
                }
            };
            let parte: f32 = x[1..].parse().map_err(|_| ())?;
            let (um, dois) = (no(p, fundo + 1, vale)?, no(p, fundo + 1, vale)?);
            Ok(match (um, dois) {
                (Some(a), Some(b)) => {
                    let parte = if parte.is_finite() { parte.clamp(MENOR, 1.0 - MENOR) } else { 0.5 };
                    Some(No::Par { lado, parte, um: Box::new(a), dois: Box::new(b) })
                }
                (a, b) => a.or(b),
            })
        }
        let mut l = t.lines();
        let ativa = l.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
        let mut vistas = HashSet::new();
        self.areas = l
            .take(AREAS)
            .map(|l| {
                let mut p = l.split_whitespace();
                let foco = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let cheia = p.next() == Some("1");
                let raiz = no(&mut p, 0, &mut |h| abertas.contains(&h) && vistas.insert(h)).ok().flatten();
                Area { cheia: cheia && raiz.as_ref().is_some_and(|r| r.tem(foco)), raiz, foco }
            })
            .collect();
        self.ativa = ativa.min(AREAS - 1);
        self.ordenar();
        self.acertar_foco();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    const V: Caixa = Caixa { x: 0, y: 44, l: 1920, a: 1036 };
    const T: Caixa = Caixa { x: 0, y: 0, l: 1920, a: 1080 };
    fn com(n: isize) -> Ladrilho {
        let mut r = Ladrilho::novo(V, T, 8.0);
        for h in 1..=n {
            r.sincronizar(&(1..=h).collect::<Vec<_>>(), &|_| true);
        }
        r
    }
    fn de(r: &mut Ladrilho, h: isize) -> Caixa {
        r.arrumar().iter().find(|x| x.0 == h).unwrap().1
    }
    /// Nenhuma por cima da outra, todas na tela, e a tela toda usada.
    fn certo(r: &mut Ladrilho) {
        let l: Vec<Caixa> = r.arrumar().into_iter().map(|x| x.1).filter(|c| c.cruza(&V)).collect();
        for (i, a) in l.iter().enumerate() {
            assert!(a.x >= 8 && a.y >= 52 && a.direita() <= 1912 && a.base() <= 1072, "{a:?}");
            assert!(l[i + 1..].iter().all(|b| !a.cruza(b)), "{l:?}");
        }
    }
    #[test]
    fn divide_a_tela_no_lado_comprido() {
        let mut r = com(1);
        assert_eq!(de(&mut r, 1), Caixa { x: 8, y: 52, l: 1904, a: 1020 });
        r = com(3);
        assert_eq!(de(&mut r, 1), Caixa { x: 8, y: 52, l: 948, a: 1020 });
        assert_eq!(de(&mut r, 2), Caixa { x: 964, y: 52, l: 948, a: 506 });
        assert_eq!(de(&mut r, 3), Caixa { x: 964, y: 566, l: 948, a: 506 });
        for n in 1..=9 {
            certo(&mut com(n));
        }
        // Fechar devolve o espaço à vizinha, que fica com o teclado.
        r.sincronizar(&[1, 2], &|h| h != 3);
        assert_eq!((de(&mut r, 2).a, r.em_uso()), (1020, Some(2)));
        // Minimizar também, mas o lugar fica guardado.
        r = com(3);
        r.sincronizar(&[1, 3], &|_| true);
        assert_eq!(de(&mut r, 3).a, 1020);
        r.sincronizar(&[1, 2, 3], &|_| true);
        assert_eq!(de(&mut r, 2), de(&mut com(3), 2));
    }
    #[test]
    fn setas_andam_e_levam() {
        let mut r = com(3);
        assert!(r.tecla(Fixo::Acima) && r.em_uso() == Some(2));
        assert!(!r.tecla(Fixo::Acima) && !r.tecla(Fixo::Direita));
        assert!(r.tecla(Fixo::Esquerda) && r.em_uso() == Some(1));
        let era = de(&mut r, 1);
        assert!(r.tecla(Fixo::LevarDireita));
        assert_eq!(r.em_uso(), Some(1));
        assert_ne!(de(&mut r, 1), era);
        certo(&mut r);
        assert!(!com(1).tecla(Fixo::LevarDireita));
    }
    #[test]
    fn tamanho_com_teclas_e_mouse() {
        let mut r = com(3);
        r.focou(1);
        assert!(r.tecla(Fixo::MaisLarga));
        assert!(de(&mut r, 1).l > 1000);
        assert!(!r.tecla(Fixo::MaisAlta), "nada acima nem abaixo");
        r.focou(3);
        let era = de(&mut r, 3);
        assert!(r.tecla(Fixo::MaisLarga) && r.tecla(Fixo::MaisAlta));
        let c = de(&mut r, 3);
        assert!(c.l > era.l && c.a > era.a);
        certo(&mut r);
        // Puxando a borda da esquerda da 3, a 1 encolhe.
        let mut r = com(3);
        let era = de(&mut r, 3);
        r.soltou(3, Caixa { x: era.x - 200, l: era.l + 200, ..era }, era, (0, 0));
        assert!((de(&mut r, 3).l - era.l - 200).abs() <= 2);
        assert!((de(&mut r, 1).l - 748).abs() <= 2);
        for _ in 0..100 {
            r.tecla(Fixo::MaisLarga);
        }
        assert!(de(&mut r, 1).l > 100);
        r.tecla(Fixo::Centro);
        assert!((de(&mut r, 1).l - 632).abs() <= 2);
        assert!(r.tecla(Fixo::Largura));
        certo(&mut r);
    }
    #[test]
    fn vira_e_enche() {
        let mut r = com(2);
        assert!(r.tecla(Fixo::Juntar));
        assert_eq!((de(&mut r, 1).l, de(&mut r, 2).l), (1904, 1904));
        assert!(r.tecla(Fixo::Juntar));
        assert_eq!(de(&mut r, 1).l, 948);
        assert!(r.tecla(Fixo::Encher));
        assert_eq!(de(&mut r, 2), Caixa { x: 8, y: 52, l: 1904, a: 1020 });
        r.focou(1);
        assert_eq!(de(&mut r, 2).l, 948);
        assert!(!com(1).tecla(Fixo::Juntar));
    }
    #[test]
    fn areas_tem_numero_fixo() {
        let mut r = com(2);
        assert_eq!(r.areas(), (1, 0));
        assert!(r.ir_area(1));
        assert_eq!((r.areas(), r.em_uso()), ((2, 1), None));
        assert!(r.ir_area(0));
        assert_eq!(r.areas(), (1, 0));
        assert!(r.levar_ate(4));
        assert_eq!((r.areas(), r.em_uso()), ((5, 4), Some(2)));
        assert!(!de(&mut r, 1).cruza(&T) && de(&mut r, 1).x < 0);
        // Voltar não renumera: a 5 continua sendo a 5.
        r.ir_area(0);
        assert_eq!((r.areas(), r.em_uso()), ((5, 0), Some(1)));
        r.focou(2);
        assert_eq!(r.areas().1, 4);
        assert!(r.tecla(Fixo::AreaAcima) && r.em_uso().is_none());
        assert!(!r.tecla(Fixo::LevarAreaAbaixo));
        r.ir_area(50);
        assert_eq!(r.areas(), (9, 8));
        r.sair(2);
        r.ir_area(0);
        assert_eq!(r.areas(), (1, 0));
    }
    #[test]
    fn arrastar_troca_ou_divide() {
        let mut r = com(2);
        let (um, dois) = (de(&mut r, 1), de(&mut r, 2));
        r.soltou(1, Caixa { x: 900, ..um }, um, (1400, 560));
        assert_eq!((de(&mut r, 1), de(&mut r, 2)), (dois, um));
        // Perto do topo da outra: fica em cima dela.
        let era = de(&mut r, 1);
        r.soltou(1, Caixa { x: 0, ..era }, era, (400, 60));
        assert_eq!((de(&mut r, 1).l, de(&mut r, 1).y, de(&mut r, 2).y), (1904, 52, 566));
        certo(&mut r);
        // Solta onde não há outra, volta ao lugar.
        let era = de(&mut r, 1);
        r.soltou(1, Caixa { x: 700, ..era }, era, (900, 100));
        assert_eq!(de(&mut r, 1), era);
    }
    #[test]
    fn minimos_empurram() {
        let mut r = com(3);
        assert!(r.minimo(2, 1300, 0) && !r.minimo(2, 1300, 0));
        assert!(de(&mut r, 2).l >= 1299);
        r.minimo(3, 0, 700);
        assert!(de(&mut r, 3).a >= 699);
        certo(&mut r);
        // Lado a lado não cabe: passam a ficar uma em cima da outra.
        r.minimo(1, 1500, 0);
        certo(&mut r);
        assert_eq!(de(&mut r, 1).l, 1904);
    }
    /// Os mínimos de um navegador, um terminal, um programa de conversa e os Ajustes: lado a lado pediriam 1971 pixels, fora os vãos.
    #[test]
    fn quatro_que_nao_cabem_como_de_costume() {
        for vao in [0.0, 8.0, 14.0, 24.0, 64.0] {
            let mut r = Ladrilho::novo(V, T, vao);
            r.sincronizar(&[1, 2, 3, 4], &|_| true);
            let min = [(1, 663, 120), (2, 362, 242), (3, 602, 400), (4, 706, 553)];
            for (h, l, a) in min {
                r.minimo(h, l, a);
            }
            let l = r.arrumar();
            for (h, ml, ma) in min {
                let c = de(&mut r, h);
                assert!(c.l >= ml - 1 && c.a >= ma - 1, "vão {vao}: {h} {c:?}");
                assert!(c.x >= 0 && c.y >= 44 && c.direita() <= 1920 && c.base() <= 1080, "vão {vao}: {c:?}");
                assert!(l.iter().all(|(j, b)| *j == h || !b.cruza(&c)), "vão {vao}: {l:?}");
            }
            // O espaço escolhido continua valendo entre todas, se cabe.
            if vao <= 24.0 {
                assert!(l.iter().all(|(_, c)| c.x as f32 >= vao && 1920.0 - c.direita() as f32 >= vao - 1.0), "{l:?}");
            }
            // A que fechou devolve a divisão de costume.
            r.sincronizar(&[1, 2, 3], &|h| h != 4);
            assert!(de(&mut r, 1).a as f32 >= 1035.0 - 2.0 * vao);
        }
    }
    /// Os programas do winshell: só cabem duas em cima e duas embaixo, e a divisão de costume é uma dentro da outra.
    #[test]
    fn reagrupa_antes_de_empilhar() {
        let inteiras = |r: &mut Ladrilho| {
            let l = r.arrumar();
            for (i, (_, a)) in l.iter().enumerate() {
                assert!(a.x >= 0 && a.y >= 36 && a.direita() <= 1920 && a.base() <= 1080, "{a:?}");
                assert!(l[i + 1..].iter().all(|(_, b)| !a.cruza(b)), "{l:?}");
            }
            l
        };
        for vao in [0.0, 8.0, 14.0, 24.0] {
            let mut r = com(4);
            r.vao = vao;
            for (h, l, a) in [(1, 546, 373), (2, 766, 513), (3, 706, 553), (4, 626, 433)] {
                r.minimo(h, l, a);
            }
            assert_eq!(inteiras(&mut r), r.arrumar());
            // Uma fechou: as outras ficam com o lugar dela.
            r.sincronizar(&[1, 2, 4], &|h| h != 3);
            let usado: i64 = inteiras(&mut r).iter().map(|(_, c)| c.l as i64 * c.a as i64).sum();
            assert!(usado > 1920 * 1036 * 85 / 100, "{vao}: {usado}");
        }
        // Uma minimizada não some da área.
        let mut r = com(5);
        r.sincronizar(&[1, 2, 3, 4], &|_| true);
        for (h, l, a) in [(1, 546, 373), (2, 766, 513), (3, 706, 553), (4, 626, 433)] {
            r.minimo(h, l, a);
        }
        certo(&mut r);
        assert!(r.tem(5));
    }
    /// Nem virando cabe: as que sobram dividem o lugar, inteiras na tela, e as setas passam por elas.
    #[test]
    fn sem_espaco_vira_pilha() {
        let mut r = com(5);
        for h in 1..=5 {
            r.minimo(h, 900, 700);
        }
        let l = r.arrumar();
        for (i, (_, a)) in l.iter().enumerate() {
            assert!(a.l >= 899 && a.a >= 699 && a.x >= 0 && a.direita() <= 1920 && a.base() <= 1080, "{a:?}");
            assert!(l[i + 1..].iter().all(|(_, b)| a == b || !a.cruza(b)), "{l:?}");
        }
        let mut vistas = HashSet::from([r.em_uso().unwrap()]);
        for k in [Fixo::Esquerda, Fixo::Direita] {
            while r.tecla(k) && vistas.insert(r.em_uso().unwrap()) {}
        }
        for k in [Fixo::Acima, Fixo::Abaixo, Fixo::Esquerda, Fixo::Acima] {
            for _ in 0..5 {
                r.tecla(k);
                vistas.insert(r.em_uso().unwrap());
            }
        }
        assert_eq!(vistas.len(), 5);
        // Nada disto pode custar caro, nem com muitas janelas.
        let mut r = com(12);
        for h in 1..=12 {
            r.minimo(h, 700, 500);
        }
        let t = std::time::Instant::now();
        r.arrumar();
        assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
    }
    #[test]
    fn guarda_e_volta() {
        let mut r = com(4);
        r.tecla(Fixo::MaisLarga);
        r.levar_ate(2);
        r.ir_area(0);
        let t = r.para_texto();
        let mut n = Ladrilho::novo(V, T, 8.0);
        n.de_texto(&t, &[1, 2, 3, 4]);
        assert_eq!((n.arrumar(), n.areas(), n.em_uso()), (r.arrumar(), r.areas(), r.em_uso()));
        n.de_texto(&t, &[2]);
        assert_eq!((n.todas(), de(&mut n, 2).l), (vec![2], 1904));
        for t in ["", "0", "x", "0\nl", "0\n1 0 l0.5 1", "0\n1 0 lNaN 1 2", "7\n1 1 zz", "0\n1 1 é"] {
            let mut n = Ladrilho::novo(V, T, 8.0);
            n.de_texto(t, &[1, 2]);
            certo(&mut n);
        }
        let fundo = format!("0\n1 0{}", " l0.5".repeat(5000));
        n.de_texto(&fundo, &[1]);
        assert!(n.todas().is_empty());
    }
    /// Ligado um segundo monitor, as áreas deixam de esperar ao lado, onde apareceriam nele.
    #[test]
    fn com_outro_monitor_as_areas_esperam_em_cima_e_embaixo() {
        let mut r = com(2);
        r.levar_ate(1);
        r.ir_area(0);
        let era = r.arrumar();
        assert!(era.iter().any(|(_, c)| c.x >= 1920 + ALEM));
        let outro = [Caixa { x: 1920, y: 200, l: 1920, a: 1200 }];
        assert!(r.vestir(V, T, &outro, 8.0, 0.0) && !r.vestir(V, T, &outro, 8.0, 0.0));
        let l = r.arrumar();
        assert_eq!(l.iter().filter(|(_, c)| c.y >= 1400 + ALEM && c.x < 1920).count(), 1, "{l:?}");
        r.ir_area(1);
        assert_eq!(r.arrumar().iter().filter(|(_, c)| c.base() <= -ALEM).count(), 1);
        // Desligado, voltam para o lado.
        r.ir_area(0);
        assert!(r.vestir(V, T, &[], 8.0, 0.0));
        assert_eq!(r.arrumar(), era);
    }
    /// Milhares de comandos ao acaso nunca quebram a conta, perdem uma janela ou a deixam aparecer em outro monitor.
    #[test]
    fn aguenta_qualquer_ordem() {
        let mut s = 12345u32;
        let mut acaso = |n: u32| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) % n
        };
        let mut r = Ladrilho::novo(V, T, 8.0);
        let c = |x, y, l, a| Caixa { x, y, l, a };
        r.outros = vec![c(1920, 0, 1920, 1080), c(0, -1440, 2560, 1440)];
        let mut abertas: Vec<isize> = vec![];
        let mut nova = 0;
        for _ in 0..6000 {
            match acaso(8) {
                0 if abertas.len() < 12 => {
                    nova += 1;
                    abertas.push(nova);
                }
                1 if !abertas.is_empty() => {
                    abertas.remove(acaso(abertas.len() as u32) as usize);
                }
                2 => {
                    r.ir_area(acaso(10) as usize);
                }
                3 => {
                    r.levar_ate(acaso(10) as usize);
                }
                4 if !abertas.is_empty() => {
                    let h = abertas[acaso(abertas.len() as u32) as usize];
                    if let Some(era) = r.arrumar().into_iter().find(|x| x.0 == h).map(|x| x.1) {
                        let d = acaso(400) as i32 - 200;
                        r.soltou(h, Caixa { x: era.x + d, l: era.l + if d % 2 == 0 { d } else { 0 }, ..era }, era, (acaso(1920) as i32, acaso(1080) as i32));
                    }
                }
                _ => {
                    r.tecla(Fixo::TODOS[acaso(Fixo::TODOS.len() as u32) as usize]);
                }
            }
            r.sincronizar(&abertas, &|h| abertas.contains(&h));
            let mut t = r.todas();
            t.sort();
            assert_eq!(t, abertas);
            let (n, a) = r.areas();
            assert!(a < n && n <= AREAS);
            let l = r.arrumar();
            assert!(l.iter().all(|(_, c)| !r.outros.iter().any(|o| o.cruza(c))), "{l:?}");
        }
        for h in abertas.clone() {
            r.focou(h);
            if r.areas[r.ativa].cheia {
                r.encher(h);
            }
            certo(&mut r);
        }
    }
}
