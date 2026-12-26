//! A conta das janelas lado a lado, sem tocar em janela nenhuma. Em cada área a tela inteira é dividida entre as janelas abertas:
//! a nova fica com metade do espaço da que está em uso, cortado no lado mais comprido. As áreas têm número fixo e a última à mostra
//! está sempre vazia. Quem move de verdade é `mover`.
use super::{arranjo::Arranjo, rolar::Caixa};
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
    /// As áreas esperam dos lados. Com outro monitor ao lado elas apareceriam nele: esperam em cima e embaixo.
    de_lado: bool,
    /// Existem, mas não estão à mostra: o lugar delas na divisão fica guardado.
    sumidas: HashSet<isize>,
    /// O menor tamanho que cada programa aceitou.
    minimos: HashMap<isize, (f32, f32)>,
}
/// Win + 1 a 9.
const AREAS: usize = 9;
const ALEM: i32 = 60;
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
/// O espaço de verdade e o que seria com tudo dividido por igual.
type Lugar = (Pedaco, Pedaco);
impl No {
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
    pub fn novo(vista: Caixa, tela: Caixa, vao: f32, de_lado: bool) -> Ladrilho {
        Ladrilho { areas: vec![Area::default()], ativa: 0, vista, tela, vao, de_lado, sumidas: HashSet::new(), minimos: HashMap::new() }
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
    /// Ficam as áreas até a última com janelas, ou até a sua, e mais uma vazia.
    fn ordenar(&mut self) {
        let cheia = self.areas.iter().rposition(|a| a.raiz.is_some()).map_or(0, |i| i + 1);
        let n = (cheia + 1).max(self.ativa + 1).min(AREAS);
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
    fn inteiro(&self) -> Pedaco {
        let v = self.vista;
        Pedaco { x: v.x as f32 + self.vao, y: v.y as f32 + self.vao, l: v.l as f32 - 2.0 * self.vao, a: v.a as f32 - 2.0 * self.vao }
    }
    /// O menor espaço em que estas janelas cabem. `i` é o espaço que elas teriam com tudo dividido por igual: é o formato dele que
    /// decide o lado de cada corte. Assim, mudar um tamanho nunca vira uma divisão de lado.
    fn minimo_de(&self, n: &No, i: Pedaco) -> (f32, f32) {
        match n {
            No::Janela(h) => self.minimos.get(h).copied().unwrap_or((0.0, 0.0)),
            No::Par { lado, um, dois, .. } => {
                if !self.viva(um) {
                    return self.minimo_de(dois, i);
                }
                if !self.viva(dois) {
                    return self.minimo_de(um, i);
                }
                let deitado = lado.unwrap_or(i.l >= i.a);
                let (a, b) = self.cortar(i, deitado, 0.5);
                let (a, b) = (self.minimo_de(um, a), self.minimo_de(dois, b));
                if deitado { (a.0 + b.0 + self.vao, a.1.max(b.1)) } else { (a.0.max(b.0), a.1 + b.1 + self.vao) }
            }
        }
    }
    fn cortar(&self, p: Pedaco, deitado: bool, parte: f32) -> (Pedaco, Pedaco) {
        if deitado {
            let l = (p.l - self.vao) * parte;
            (Pedaco { l, ..p }, Pedaco { x: p.x + l + self.vao, l: p.l - self.vao - l, ..p })
        } else {
            let a = (p.a - self.vao) * parte;
            (Pedaco { a, ..p }, Pedaco { y: p.y + a + self.vao, a: p.a - self.vao - a, ..p })
        }
    }
    /// A divisão de verdade: ninguém fica menor do que aceita, enquanto couber.
    fn dividido(&self, (p, i): Lugar, lado: Option<bool>, parte: f32, um: &No, dois: &No) -> (bool, Lugar, Lugar) {
        let deitado = lado.unwrap_or(i.l >= i.a);
        let (ia, ib) = self.cortar(i, deitado, 0.5);
        let (ma, mb) = (self.minimo_de(um, ia), self.minimo_de(dois, ib));
        let (livre, ma, mb) = if deitado { (p.l - self.vao, ma.0, mb.0) } else { (p.a - self.vao, ma.1, mb.1) };
        let parte = if livre <= 0.0 {
            0.5
        } else if ma + mb > livre {
            ma / (ma + mb)
        } else {
            parte.clamp(ma / livre, 1.0 - mb / livre)
        };
        let (a, b) = self.cortar(p, deitado, parte);
        (deitado, (a, ia), (b, ib))
    }
    fn por(&self, n: &No, p: Lugar, r: &mut Vec<(isize, Pedaco)>) {
        match n {
            No::Janela(h) => r.push((*h, p.0)),
            No::Par { lado, parte, um, dois } => match (self.viva(um), self.viva(dois)) {
                (true, true) => {
                    let (_, a, b) = self.dividido(p, *lado, *parte, um, dois);
                    self.por(um, a, r);
                    self.por(dois, b, r);
                }
                (true, false) => self.por(um, p, r),
                (false, true) => self.por(dois, p, r),
                _ => {}
            },
        }
    }
    fn lugares(&self, a: usize) -> Vec<(isize, Pedaco)> {
        let mut r = vec![];
        if let Some(n) = self.areas[a].raiz.as_ref().filter(|n| self.viva(n)) {
            self.por(n, (self.inteiro(), self.inteiro()), &mut r);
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
        let Some(h) = self.ao_lado(x, y) else { return false };
        self.areas[self.ativa].foco = h;
        true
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
        let mudou = self.repartir_em(&mut raiz, (self.inteiro(), self.inteiro()), h, deitado, borda, f);
        self.areas[a].raiz = Some(raiz);
        mudou
    }
    fn repartir_em(&self, n: &mut No, p: Lugar, h: isize, quer: bool, borda: i32, f: &dyn Fn(f32, f32) -> f32) -> bool {
        let No::Par { lado, parte, um, dois } = n else { return false };
        let no_um = um.tem(h);
        if !no_um && !dois.tem(h) {
            return false;
        }
        match (self.viva(um), self.viva(dois)) {
            (true, true) => {}
            (true, _) => return self.repartir_em(um, p, h, quer, borda, f),
            _ => return self.repartir_em(dois, p, h, quer, borda, f),
        }
        let (deitado, a, b) = self.dividido(p, *lado, *parte, um, dois);
        // A divisão mais de dentro tem preferência: é a que encosta na janela.
        if if no_um { self.repartir_em(um, a, h, quer, borda, f) } else { self.repartir_em(dois, b, h, quer, borda, f) } {
            return true;
        }
        if deitado != quer || borda != 0 && (borda > 0) != no_um {
            return false;
        }
        let livre = if deitado { p.0.l } else { p.0.a } - self.vao;
        let agora = if deitado { a.0.l } else { a.0.a } / livre.max(1.0);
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
        let ok = self.virar_em(&mut raiz, (self.inteiro(), self.inteiro()), h);
        self.areas[a].raiz = Some(raiz);
        ok
    }
    fn virar_em(&self, n: &mut No, p: Lugar, h: isize) -> bool {
        let No::Par { lado, parte, um, dois } = n else { return false };
        let (vu, vd) = (self.viva(um), self.viva(dois));
        if !(vu && vd) {
            return self.virar_em(if vu { um } else { dois }, p, h);
        }
        let (deitado, a, b) = self.dividido(p, *lado, *parte, um, dois);
        if um.tem(h) && self.virar_em(um, a, h) || dois.tem(h) && self.virar_em(dois, b, h) {
            return true;
        }
        if !um.tem(h) && !dois.tem(h) {
            return false;
        }
        *lado = Some(!deitado);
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
    fn vestir(&mut self, vista: Caixa, tela: Caixa, vao: f32, _: f32) -> bool {
        let mudou = (self.vista, self.tela, self.vao) != (vista, tela, vao);
        (self.vista, self.tela, self.vao) = (vista, tela, vao);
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
            self.minimos.remove(&h);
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
            Fixo::AreaAbaixo => self.ativa + 1 < self.areas.len() && self.ir_area(self.ativa + 1),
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
        for a in 0..self.areas.len() {
            let lado = (a as i32 - self.ativa as i32).signum();
            let (dx, dy) = if self.de_lado { (lado * (self.tela.l + ALEM), 0) } else { (0, lado * (self.tela.a + ALEM)) };
            let area = &self.areas[a];
            for (h, p) in self.lugares(a) {
                let p = if area.cheia && area.foco == h { self.inteiro() } else { p };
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
        let mut r = Ladrilho::novo(V, T, 8.0, true);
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
        assert_eq!(r.areas(), (2, 0));
        assert!(r.levar_ate(4));
        assert_eq!((r.areas(), r.em_uso()), ((6, 4), Some(2)));
        assert!(!de(&mut r, 1).cruza(&T) && de(&mut r, 1).x < 0);
        // Voltar não renumera: a 5 continua sendo a 5.
        r.ir_area(0);
        assert_eq!((r.areas(), r.em_uso()), ((6, 0), Some(1)));
        r.focou(2);
        assert_eq!(r.areas().1, 4);
        assert!(r.tecla(Fixo::AreaAcima) && r.em_uso().is_none());
        assert!(!r.tecla(Fixo::LevarAreaAbaixo));
        r.ir_area(50);
        assert_eq!(r.areas(), (9, 8));
        r.sair(2);
        r.ir_area(0);
        assert_eq!(r.areas(), (2, 0));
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
        // Não cabe: divide conforme o que cada uma pede, sem passar da tela.
        r.minimo(1, 1500, 0);
        certo(&mut r);
    }
    #[test]
    fn guarda_e_volta() {
        let mut r = com(4);
        r.tecla(Fixo::MaisLarga);
        r.levar_ate(2);
        r.ir_area(0);
        let t = r.para_texto();
        let mut n = Ladrilho::novo(V, T, 8.0, true);
        n.de_texto(&t, &[1, 2, 3, 4]);
        assert_eq!((n.arrumar(), n.areas(), n.em_uso()), (r.arrumar(), r.areas(), r.em_uso()));
        n.de_texto(&t, &[2]);
        assert_eq!((n.todas(), de(&mut n, 2).l), (vec![2], 1904));
        for t in ["", "0", "x", "0\nl", "0\n1 0 l0.5 1", "0\n1 0 lNaN 1 2", "7\n1 1 zz", "0\n1 1 é"] {
            let mut n = Ladrilho::novo(V, T, 8.0, true);
            n.de_texto(t, &[1, 2]);
            certo(&mut n);
        }
        let fundo = format!("0\n1 0{}", " l0.5".repeat(5000));
        n.de_texto(&fundo, &[1]);
        assert!(n.todas().is_empty());
    }
    /// Milhares de comandos ao acaso nunca quebram a conta nem perdem uma janela.
    #[test]
    fn aguenta_qualquer_ordem() {
        let mut s = 12345u32;
        let mut acaso = |n: u32| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) % n
        };
        let mut r = Ladrilho::novo(V, T, 8.0, false);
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
