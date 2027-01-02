//! A conta das janelas roláveis, sem tocar em janela nenhuma: áreas empilhadas, colunas lado a lado em cada uma e janelas
//! empilhadas em cada coluna. Áreas são abertas sob demanda. Quem move de verdade é `mover`.
use super::monitores::{sumir, ALEM};
use std::collections::{HashMap, HashSet};

/// Um retângulo em pixels da tela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caixa {
    pub x: i32,
    pub y: i32,
    pub l: i32,
    pub a: i32,
}
impl Caixa {
    pub fn direita(&self) -> i32 {
        self.x + self.l
    }
    pub fn base(&self) -> i32 {
        self.y + self.a
    }
    pub fn cruza(&self, o: &Caixa) -> bool {
        self.x < o.direita() && o.x < self.direita() && self.y < o.base() && o.y < self.base()
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Coluna {
    pub janelas: Vec<isize>,
    pub foco: usize,
    /// Parte da tela.
    pub largura: f32,
    pub cheia: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    pub colunas: Vec<Coluna>,
    pub foco: usize,
    /// Quanto a faixa já rolou.
    rolo: f32,
    /// Você pediu esta coluna no meio: vale até o foco mudar.
    no_meio: bool,
}
#[derive(Clone, Debug)]
pub struct Rolar {
    pub areas: Vec<Area>,
    pub ativa: usize,
    /// Onde as janelas podem ficar: a tela sem a barra.
    pub vista: Caixa,
    /// Altura da tela inteira: as outras áreas esperam acima e abaixo dela.
    pub tela: i32,
    /// Os outros monitores: nada daqui pode aparecer neles.
    pub outros: Vec<Caixa>,
    pub vao: f32,
    pub largura: f32,
    /// Existem, mas não estão à mostra: minimizadas ou em outra área do Windows. O lugar delas fica guardado.
    sumidas: HashSet<isize>,
    /// A menor largura que cada programa aceitou.
    minimos: HashMap<isize, f32>,
    /// E a menor altura.
    minimos_a: HashMap<isize, f32>,
    /// Peso da altura de cada janela na pilha dela; sem nada, 1.
    pesos: HashMap<isize, f32>,
}
const PASSOS: [f32; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];
/// Vai junto com o que é guardado, para saber de que versão veio.
const FORMATO: &str = "2";
/// Quanto cada toque muda no tamanho, em parte da tela.
const PASSO: f32 = 0.05;
/// Só o que a conta precisa para não passar de zero. O menor tamanho de verdade quem diz é cada programa.
const MIUDA: f32 = 40.0;
/// Com menos que isto ao lado, a janela nova não aproveita o que sobrou.
const SOBRA: f32 = 0.25;

impl Rolar {
    pub fn novo(vista: Caixa, tela: i32, vao: f32, largura: f32) -> Rolar {
        Rolar { areas: vec![Area::default()], ativa: 0, vista, tela, outros: vec![], vao, largura, sumidas: HashSet::new(), minimos: HashMap::new(), minimos_a: HashMap::new(), pesos: HashMap::new() }
    }
    fn onde(&self, h: isize) -> Option<(usize, usize, usize)> {
        self.areas
            .iter()
            .enumerate()
            .find_map(|(a, x)| x.colunas.iter().enumerate().find_map(|(c, y)| y.janelas.iter().position(|j| *j == h).map(|j| (a, c, j))))
    }
    pub fn tem(&self, h: isize) -> bool {
        self.onde(h).is_some()
    }
    pub fn todas(&self) -> Vec<isize> {
        self.areas.iter().flat_map(|a| &a.colunas).flat_map(|c| c.janelas.iter().copied()).collect()
    }
    fn viva(&self, c: &Coluna) -> bool {
        c.janelas.iter().any(|j| !self.sumidas.contains(j))
    }
    /// A janela em uso na área da vez.
    pub fn em_uso(&self) -> Option<isize> {
        let a = &self.areas[self.ativa];
        let c = a.colunas.get(a.foco).filter(|c| self.viva(c))?;
        c.janelas.get(c.foco).copied().filter(|j| !self.sumidas.contains(j))
    }

    /// As janelas à mostra da coluna em uso.
    pub fn da_coluna(&self) -> Vec<isize> {
        let a = &self.areas[self.ativa];
        a.colunas.get(a.foco).map(|c| c.janelas.iter().copied().filter(|j| !self.sumidas.contains(j)).collect()).unwrap_or_default()
    }

    // Entrar e sair ----------------------------------------------------------------------------------------------------------
    /// Uma janela nova entra à direita da que está em uso. Com metade da tela por padrão, ela ocupa exatamente o que sobra ao lado dessa: as
    /// duas aparecem inteiras, mesmo que você tenha mudado o tamanho da primeira.
    pub fn entrar(&mut self, h: isize, cheia: bool) {
        let mut largura = self.largura.min(1.0);
        let a = &self.areas[self.ativa];
        if let Some(c) = a.colunas.get(a.foco).filter(|c| largura == 0.5 && !c.cheia && self.viva(c)) {
            let sobra = 1.0 - (self.largura_da(c) + self.vao) / (self.vista.l as f32 - self.vao).max(1.0);
            if (SOBRA..=1.0 - SOBRA).contains(&sobra) {
                largura = sobra;
            }
        }
        let c = Coluna { janelas: vec![h], foco: 0, largura: if largura >= 1.0 { 0.5 } else { largura }, cheia: cheia || largura >= 1.0 };
        let a = &mut self.areas[self.ativa];
        let i = if a.colunas.is_empty() { 0 } else { a.foco + 1 };
        a.colunas.insert(i, c);
    }
    pub fn sair(&mut self, h: isize) {
        self.sumidas.remove(&h);
        self.minimos.remove(&h);
        self.minimos_a.remove(&h);
        self.pesos.remove(&h);
        self.tirar(h);
        self.ordenar();
    }
    /// Tira da coluna; a coluna vazia some e o foco passa para a da esquerda.
    fn tirar(&mut self, h: isize) -> Option<Coluna> {
        let (a, c, j) = self.onde(h)?;
        let area = &mut self.areas[a];
        let col = &mut area.colunas[c];
        col.janelas.remove(j);
        if j < col.foco || col.foco >= col.janelas.len() {
            col.foco = col.foco.saturating_sub(1);
        }
        let mut eu = Coluna { janelas: vec![h], foco: 0, ..col.clone() };
        eu.cheia &= col.janelas.is_empty();
        if col.janelas.is_empty() {
            area.colunas.remove(c);
            if c <= area.foco {
                area.foco = area.foco.saturating_sub(1);
            }
            area.no_meio = false;
        }
        Some(eu)
    }
    /// `abertas`: as que estão à mostra agora, na ordem em que devem entrar. `existe` diz se uma que faltou ainda vive.
    /// Devolve se algo mudou.
    pub fn sincronizar(&mut self, abertas: &[isize], existe: impl Fn(isize) -> bool) -> bool {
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
        let novas: Vec<isize> = abertas.iter().copied().filter(|h| !self.tem(*h)).collect();
        // Cada uma entra logo à direita da que está em uso: de trás para a frente, ficam na ordem em que vieram. Numa área vazia, a primeira abre o lugar.
        let abre = self.areas[self.ativa].colunas.is_empty() as usize;
        for h in novas.iter().take(abre).chain(novas.iter().skip(abre).rev()) {
            self.entrar(*h, false);
        }
        mudou | !novas.is_empty()
    }
    /// Descarta as áreas vazias no fim da faixa, depois da ativa, mantendo a numeração das demais.
    fn ordenar(&mut self) {
        let ocupadas = self.areas.iter().rposition(|a| !a.colunas.is_empty()).map_or(0, |i| i + 1);
        self.areas.truncate(ocupadas.max(self.ativa + 1));
    }

    // Foco -------------------------------------------------------------------------------------------------------------------
    /// Outra janela veio para a frente: a faixa rola até ela. Devolve se algo mudou.
    pub fn focou(&mut self, h: isize) -> bool {
        let Some((a, c, j)) = self.onde(h) else { return false };
        let area = &mut self.areas[a];
        let mudou = (self.ativa, area.foco, area.colunas[c].foco) != (a, c, j);
        if area.foco != c {
            area.no_meio = false;
        }
        area.foco = c;
        area.colunas[c].foco = j;
        self.ir_area(a);
        mudou
    }
    fn vizinha(&self, para: i32) -> Option<usize> {
        let a = &self.areas[self.ativa];
        let mut i = a.foco as i32 + para;
        while i >= 0 && (i as usize) < a.colunas.len() {
            if self.viva(&a.colunas[i as usize]) {
                return Some(i as usize);
            }
            i += para;
        }
        None
    }
    pub fn andar(&mut self, para: i32) -> bool {
        let Some(i) = self.vizinha(para) else { return false };
        let a = &mut self.areas[self.ativa];
        (a.foco, a.no_meio) = (i, false);
        self.acertar_foco();
        true
    }
    /// O foco nunca fica em uma janela que não está à mostra, se houver outra.
    pub fn acertar_foco(&mut self) {
        let a = &self.areas[self.ativa];
        if a.colunas.is_empty() {
            return;
        }
        let mut foco = a.foco.min(a.colunas.len() - 1);
        if !self.viva(&a.colunas[foco]) {
            foco = self.vizinha(-1).or_else(|| self.vizinha(1)).unwrap_or(foco);
        }
        let c = &a.colunas[foco];
        let j = if self.sumidas.contains(&c.janelas[c.foco]) { c.janelas.iter().position(|j| !self.sumidas.contains(j)).unwrap_or(c.foco) } else { c.foco };
        let a = &mut self.areas[self.ativa];
        a.foco = foco;
        a.colunas[foco].foco = j;
    }
    /// A próxima da coluna em uso. As minimizadas guardam o lugar, mas ninguém as vê.
    fn na_pilha(&self, para: i32) -> Option<usize> {
        let a = &self.areas[self.ativa];
        let c = a.colunas.get(a.foco)?;
        let mut i = c.foco.checked_add_signed(para as isize)?;
        while self.sumidas.contains(c.janelas.get(i)?) {
            i = i.checked_add_signed(para as isize)?;
        }
        Some(i)
    }
    /// Dentro da coluna; na ponta dela, passa para a área acima ou abaixo.
    pub fn subir(&mut self, para: i32) -> bool {
        let Some(i) = self.na_pilha(para) else { return self.passar(para) };
        let a = &mut self.areas[self.ativa];
        a.colunas[a.foco].foco = i;
        true
    }
    pub fn passar(&mut self, para: i32) -> bool {
        let i = self.ativa as i32 + para;
        i >= 0 && ((i as usize) < self.areas.len() || !self.areas[self.ativa].colunas.is_empty()) && self.ir_area(i as usize)
    }
    pub fn ir_area(&mut self, i: usize) -> bool {
        let i = i.min(self.areas.len());
        if i == self.ativa {
            return false;
        }
        if i == self.areas.len() {
            self.areas.push(Area::default());
        }
        self.ativa = i;
        self.ordenar();
        self.acertar_foco();
        true
    }

    // Levar ------------------------------------------------------------------------------------------------------------------
    pub fn levar(&mut self, para: i32) -> bool {
        let Some(i) = self.vizinha(para) else { return false };
        let a = &mut self.areas[self.ativa];
        let c = a.colunas.remove(a.foco);
        a.colunas.insert(i, c);
        a.foco = i;
        true
    }
    pub fn levar_vertical(&mut self, para: i32) -> bool {
        let Some(i) = self.na_pilha(para) else { return self.levar_area(para) };
        let a = &mut self.areas[self.ativa];
        let c = &mut a.colunas[a.foco];
        c.janelas.swap(c.foco, i);
        c.foco = i;
        true
    }
    /// A coluna inteira vai para a área ao lado, e você vai junto.
    pub fn levar_area(&mut self, para: i32) -> bool {
        let i = self.ativa as i32 + para;
        i >= 0 && (i as usize) <= self.areas.len() && self.levar_ate(i as usize)
    }
    /// Além da última, leva para uma área nova quando a coluna pode mudar de lugar.
    pub fn levar_ate(&mut self, i: usize) -> bool {
        let i = i.min(self.areas.len());
        if i == self.ativa || self.areas[self.ativa].colunas.is_empty() {
            return false;
        }
        if self.areas[self.ativa].colunas.len() == 1 && self.areas.get(i).is_none_or(|a| a.colunas.is_empty()) {
            return false;
        }
        if i == self.areas.len() {
            self.areas.push(Area::default());
        }
        let a = &mut self.areas[self.ativa];
        let c = a.colunas.remove(a.foco);
        a.foco = a.foco.saturating_sub(1);
        a.no_meio = false;
        let b = &mut self.areas[i];
        let onde = if b.colunas.is_empty() { 0 } else { b.foco + 1 };
        b.colunas.insert(onde, c);
        (b.foco, b.no_meio) = (onde, false);
        self.ativa = i;
        self.ordenar();
        true
    }
    /// A janela em uso entra embaixo da coluna da esquerda; se já está em uma pilha, sai dela.
    pub fn juntar(&mut self) -> bool {
        if self.separar() {
            return true;
        }
        let (Some(h), Some(i)) = (self.em_uso(), self.vizinha(-1)) else { return false };
        self.tirar(h);
        let a = &mut self.areas[self.ativa];
        let c = &mut a.colunas[i];
        c.janelas.push(h);
        c.foco = c.janelas.len() - 1;
        a.foco = i;
        true
    }
    /// Sai da coluna e vira uma, à direita.
    fn separar(&mut self) -> bool {
        let Some(h) = self.em_uso().filter(|_| self.da_coluna().len() > 1) else { return false };
        let Some(eu) = self.tirar(h) else { return false };
        let a = &mut self.areas[self.ativa];
        a.foco += 1;
        a.colunas.insert(a.foco, eu);
        true
    }

    // Tamanho ----------------------------------------------------------------------------------------------------------------
    fn da_vez(&mut self) -> Option<&mut Coluna> {
        let a = &mut self.areas[self.ativa];
        a.colunas.get_mut(a.foco)
    }
    /// Um terço, metade, dois terços e de novo.
    pub fn alargar(&mut self) -> bool {
        let Some(c) = self.da_vez() else { return false };
        c.largura = if c.cheia { PASSOS[0] } else { PASSOS.into_iter().find(|p| *p > c.largura + 0.02).unwrap_or(PASSOS[0]) };
        c.cheia = false;
        true
    }
    /// Um passo mais larga (1) ou mais estreita (-1), a partir do que se vê na tela.
    pub fn alargar_um(&mut self, para: i32) -> bool {
        let a = &self.areas[self.ativa];
        let Some(c) = a.colunas.get(a.foco) else { return false };
        let era = self.largura_da(c);
        let agora = (era + self.vao) / (self.vista.l as f32 - self.vao);
        // O Windows não deixa uma janela passar da largura da tela.
        let nova = (agora + PASSO * para as f32).min(1.0);
        let fica = self.largura_da(&Coluna { janelas: c.janelas.clone(), foco: c.foco, largura: nova, cheia: false });
        if (fica - era).abs() < 1.0 {
            return false;
        }
        if let Some(c) = self.da_vez() {
            (c.largura, c.cheia) = (nova, false);
        }
        true
    }
    fn peso(&self, h: isize) -> f32 {
        self.pesos.get(&h).copied().unwrap_or(1.0)
    }
    /// Muda a parte da pilha que cabe a uma janela; as outras dividem o resto como já dividiam.
    fn repartir(&mut self, h: isize, quer: impl Fn(f32) -> f32) -> bool {
        let Some((a, c, _)) = self.onde(h) else { return false };
        let vivas: Vec<isize> = self.areas[a].colunas[c].janelas.iter().copied().filter(|j| !self.sumidas.contains(j)).collect();
        let outras: f32 = vivas.iter().filter(|j| **j != h).map(|j| self.peso(*j)).sum();
        if outras <= 0.0 {
            return false;
        }
        let livre = self.vista.a as f32 - self.vao * (vivas.len() as f32 + 1.0);
        let agora = self.alturas(&vivas).iter().zip(&vivas).find(|x| *x.1 == h).map_or(0.5, |x| x.0 / livre);
        // Cada uma vai até o mínimo que o programa dela aceita.
        let parte = |j: &isize| self.minimos_a.get(j).copied().unwrap_or(MIUDA) / livre;
        let (menor, maior) = (parte(&h), 1.0 - vivas.iter().filter(|j| **j != h).map(parte).sum::<f32>());
        if menor >= maior {
            return false;
        }
        let nova = quer(agora).clamp(menor, maior);
        self.pesos.insert(h, nova / (1.0 - nova) * outras);
        (nova - agora).abs() > 0.005
    }
    /// Um passo mais alta (1) ou mais baixa (-1), se estiver em uma pilha.
    pub fn crescer_um(&mut self, para: i32) -> bool {
        self.em_uso().is_some_and(|h| self.repartir(h, |p| p + PASSO * para as f32))
    }
    pub fn encher(&mut self, h: isize) -> bool {
        let Some((a, c, _)) = self.onde(h) else { return false };
        let c = &mut self.areas[a].colunas[c];
        c.cheia = !c.cheia;
        true
    }
    pub fn centrar(&mut self) -> bool {
        let a = &mut self.areas[self.ativa];
        a.no_meio = !a.no_meio && !a.colunas.is_empty();
        !a.colunas.is_empty()
    }
    /// O programa não aceitou ficar mais estreito do que isto.
    pub fn minimo(&mut self, h: isize, l: i32) -> bool {
        let Some((a, c, _)) = self.onde(h) else { return false };
        if self.minimos.insert(h, l as f32) == Some(l as f32) {
            return false;
        }
        // As duas cabiam na tela e esta pede mais: a vizinha cede o que puder, para nenhuma ficar com um pedaço de fora.
        let v = (self.vista.l as f32 - self.vao).max(1.0);
        let pede = (l as f32 + self.vao) / v;
        let col = &self.areas[a].colunas;
        if !col[c].cheia && pede > col[c].largura {
            let par = [c.checked_sub(1), Some(c + 1)].into_iter().flatten().find(|j| {
                col.get(*j).is_some_and(|o| !o.cheia && self.viva(o) && o.largura + col[c].largura <= 1.001 && o.largura + pede > 1.0 && 1.0 - pede >= SOBRA)
            });
            if let Some(j) = par {
                self.areas[a].colunas[j].largura = 1.0 - pede;
            }
        }
        true
    }
    /// Você soltou a janela depois de arrastar ou de mudar o tamanho dela com o mouse.
    pub fn soltou(&mut self, h: isize, r: Caixa, era: Caixa) {
        let Some((a, c, _)) = self.onde(h) else { return };
        let parte = (r.a as f32 + self.vao) / (self.vista.a as f32 - self.vao);
        let mexeu = (r.a - era.a).abs() > 8 && self.repartir(h, |_| parte);
        if mexeu && (r.l - era.l).abs() <= 8 {
            return;
        }
        if (r.l - era.l).abs() > 8 {
            let col = &mut self.areas[a].colunas[c];
            col.largura = ((r.l as f32 + self.vao) / (self.vista.l as f32 - self.vao)).clamp(0.0, 1.0);
            col.cheia = false;
            for j in &col.janelas {
                self.minimos.remove(j);
            }
            return;
        }
        if (r.x - era.x).abs() < 24 {
            return;
        }
        let meio = r.x + r.l / 2;
        let lugares = self.colunas(a);
        // Solta em cima de outra coluna, com o topo bem abaixo do dela: empilha.
        let sobre = lugares.iter().find(|(i, x, l)| *i != c && meio as f32 > *x + l * 0.25 && (meio as f32) < *x + l * 0.75);
        if let Some((i, ..)) = sobre.filter(|_| r.y > self.vista.y + self.vista.a / 4).copied() {
            let sozinha = self.areas[a].colunas[c].janelas.len() == 1;
            self.tirar(h);
            let i = if sozinha && i > c { i - 1 } else { i };
            let col = &mut self.areas[a].colunas[i];
            col.janelas.push(h);
            col.foco = col.janelas.len() - 1;
            self.areas[a].foco = i;
            return;
        }
        let antes = lugares.iter().filter(|(i, x, l)| *i != c && x + l / 2.0 < meio as f32).map(|x| x.0 + 1).max().unwrap_or(0);
        let sozinha = self.areas[a].colunas[c].janelas.len() == 1;
        let Some(eu) = self.tirar(h) else { return };
        let i = if sozinha && antes > c { antes - 1 } else { antes }.min(self.areas[a].colunas.len());
        self.areas[a].colunas.insert(i, eu);
        self.areas[a].foco = i;
    }

    /// O programa não aceitou ficar mais baixo do que isto.
    pub fn minimo_a(&mut self, h: isize, a: i32) -> bool {
        self.tem(h) && self.minimos_a.insert(h, a as f32) != Some(a as f32)
    }

    // Conta ------------------------------------------------------------------------------------------------------------------
    fn largura_da(&self, c: &Coluna) -> f32 {
        let v = self.vista.l as f32;
        let quer = if c.cheia { v - 2.0 * self.vao } else { (v - self.vao) * c.largura - self.vao };
        let min = c.janelas.iter().filter(|j| !self.sumidas.contains(j)).filter_map(|j| self.minimos.get(j)).fold(0.0f32, |a, b| a.max(*b));
        quer.max(min).max(120.0)
    }
    /// A altura de cada janela de uma pilha: pelos pesos, sem ninguém abaixo do mínimo dela enquanto couber.
    fn alturas(&self, vivas: &[isize]) -> Vec<f32> {
        let livre = self.vista.a as f32 - self.vao * (vivas.len() as f32 + 1.0);
        let min: Vec<f32> = vivas.iter().map(|h| self.minimos_a.get(h).copied().unwrap_or(0.0)).collect();
        let cabe = min.iter().sum::<f32>() <= livre;
        let mut presa = vec![false; vivas.len()];
        loop {
            let (mut resto, mut pesos) = (livre, 0.0);
            for (i, h) in vivas.iter().enumerate() {
                if presa[i] { resto -= min[i] } else { pesos += self.peso(*h) }
            }
            let v: Vec<f32> = vivas.iter().enumerate().map(|(i, h)| if presa[i] { min[i] } else { resto * self.peso(*h) / pesos }).collect();
            let mut mudou = false;
            for i in 0..v.len() {
                if cabe && !presa[i] && v[i] < min[i] {
                    (presa[i], mudou) = (true, true);
                }
            }
            if !mudou {
                return v;
            }
        }
    }
    /// Índice, posição na tela e largura das colunas à mostra de uma área.
    fn colunas(&self, a: usize) -> Vec<(usize, f32, f32)> {
        let area = &self.areas[a];
        let mut x = self.vista.x as f32 + self.vao - area.rolo;
        area.colunas
            .iter()
            .enumerate()
            .filter(|(_, c)| self.viva(c))
            .map(|(i, c)| {
                let l = self.largura_da(c);
                let r = (i, x, l);
                x += l + self.vao;
                r
            })
            .collect()
    }
    /// Onde cada janela à mostra deve ficar.
    pub fn arrumar(&mut self) -> Vec<(isize, Caixa)> {
        let (v, vao) = (self.vista, self.vao);
        let (sobe, desce) = sumir(self.tela, &self.outros);
        let mut r = vec![];
        for a in 0..self.areas.len() {
            self.rolar_ate_o_foco(a);
            let dy = match a.cmp(&self.ativa) {
                std::cmp::Ordering::Less => -sobe,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => desce,
            };
            for (i, x, l) in self.colunas(a) {
                // Longe da tela basta estar fora dela: números enormes confundem alguns programas.
                let x = (x.round() as i32).clamp(v.x - l as i32 - ALEM, v.direita() + ALEM);
                // Nem só a ponta da coluna pode aparecer em outro monitor: ela espera embaixo de todos. A que está em uso fica.
                let invade = dy == 0 && i != self.areas[a].foco && self.outros.iter().any(|o| o.cruza(&Caixa { x, l: l.round() as i32, ..v }));
                let dy = if invade { desce } else { dy };
                let vivas: Vec<isize> = self.areas[a].colunas[i].janelas.iter().copied().filter(|j| !self.sumidas.contains(j)).collect();
                let mut y = v.y as f32 + vao;
                for (alto, h) in self.alturas(&vivas).into_iter().zip(vivas) {
                    let (y0, y1) = (y.round() as i32, (y + alto).round() as i32);
                    r.push((h, Caixa { x, y: y0 + dy, l: l.round() as i32, a: y1 - y0 }));
                    y += alto + vao;
                }
            }
        }
        r
    }
    /// Rola o mínimo para a coluna em uso caber inteira. Se tudo cabe, começa da esquerda: o que sobra fica livre para a próxima janela.
    fn rolar_ate_o_foco(&mut self, a: usize) {
        let l = self.colunas(a);
        let (Some(ultima), Some(primeira)) = (l.last(), l.first()) else { return };
        let v = self.vista.l as f32;
        let rolo = self.areas[a].rolo;
        let total = ultima.1 + ultima.2 - primeira.1 + 2.0 * self.vao;
        let foco = l.iter().find(|c| c.0 == self.areas[a].foco).unwrap_or(primeira);
        // Posição dela na faixa, sem a rolagem.
        let x = foco.1 - self.vista.x as f32 + rolo;
        self.areas[a].rolo = if self.areas[a].no_meio {
            x + foco.2 / 2.0 - v / 2.0
        } else if total <= v + 0.5 {
            0.0
        } else if foco.2 + 2.0 * self.vao >= v {
            x - self.vao
        } else {
            rolo.clamp(x + foco.2 + self.vao - v, x - self.vao).clamp(0.0, total - v)
        };
    }

    // Guardar ----------------------------------------------------------------------------------------------------------------
    /// Para a próxima vez que o winshell abrir na mesma sessão do Windows.
    pub fn para_texto(&self) -> String {
        let col = |c: &Coluna| format!("{:.4},{},{},{}", c.largura, c.cheia as u8, c.foco, c.janelas.iter().map(|h| h.to_string()).collect::<Vec<_>>().join(","));
        let linhas = self.areas.iter().map(|a| format!("{}|{}", a.foco, a.colunas.iter().map(col).collect::<Vec<_>>().join(";")));
        std::iter::once(format!("{} {FORMATO}", self.ativa)).chain(linhas).collect::<Vec<_>>().join("\n")
    }
    /// Só volta quem ainda está em `abertas`.
    pub fn de_texto(&mut self, t: &str, abertas: &[isize]) {
        let mut l = t.lines();
        let mut p = l.next().unwrap_or("").split(' ');
        let ativa = p.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
        // Até a 0.2.0 um arrasto podia gravar larguras que você não pediu: delas só vale a ordem das janelas.
        let velho = p.next() != Some(FORMATO);
        let padrao = self.largura.min(1.0);
        let mut vistas: HashSet<isize> = HashSet::new();
        let coluna = |t: &str, vistas: &mut HashSet<isize>| {
            let mut p = t.split(',');
            let largura = p.next()?.parse::<f32>().ok().filter(|l| (0.0..=1.0).contains(l))?;
            let cheia = p.next()? == "1";
            let foco = p.next()?.parse::<usize>().ok()?;
            let janelas: Vec<isize> = p.filter_map(|h| h.parse().ok()).filter(|h| abertas.contains(h) && vistas.insert(*h)).collect();
            let (largura, cheia) = if velho { (if padrao >= 1.0 { 0.5 } else { padrao }, padrao >= 1.0) } else { (largura, cheia) };
            (!janelas.is_empty()).then(|| Coluna { foco: foco.min(janelas.len() - 1), janelas, largura, cheia })
        };
        self.areas = l
            .take(100)
            .filter_map(|l| {
                let (foco, c) = l.split_once('|')?;
                let colunas: Vec<Coluna> = c.split(';').filter_map(|c| coluna(c, &mut vistas)).collect();
                Some(Area { foco: foco.parse::<usize>().ok()?.min(colunas.len().saturating_sub(1)), colunas, ..Default::default() })
            })
            .collect();
        if self.areas.is_empty() {
            self.areas.push(Area::default());
        }
        self.ativa = ativa.min(self.areas.len() - 1);
        self.ordenar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    const V: Caixa = Caixa { x: 0, y: 44, l: 1920, a: 1036 };
    fn com(n: isize) -> Rolar {
        let mut r = Rolar::novo(V, 1080, 8.0, 0.5);
        for h in 1..=n {
            r.sincronizar(&(1..=h).collect::<Vec<_>>(), |_| true);
            r.focou(h);
        }
        r
    }
    fn de(l: &[(isize, Caixa)], h: isize) -> Caixa {
        l.iter().find(|x| x.0 == h).unwrap().1
    }
    fn colunas(r: &Rolar, a: usize) -> Vec<Vec<isize>> {
        r.areas[a].colunas.iter().map(|c| c.janelas.clone()).collect()
    }
    /// A segunda janela ocupa exatamente o que a primeira deixou, com qualquer espaço entre elas.
    #[test]
    fn metades_exatas() {
        for vao in [0.0, 8.0, 14.0, 24.0] {
            for mexe in [0, 3, -4] {
                let mut r = Rolar::novo(V, 1080, vao, 0.5);
                r.sincronizar(&[1], |_| true);
                r.focou(1);
                for _ in 0..i32::abs(mexe) {
                    r.alargar_um(mexe.signum());
                }
                r.sincronizar(&[1, 2], |_| true);
                r.focou(2);
                let l = r.arrumar();
                let (a, b, v) = (de(&l, 1), de(&l, 2), vao as i32);
                assert!((a.x - v).abs() <= 1 && (b.x - a.direita() - v).abs() <= 1 && (b.direita() - 1920 + v).abs() <= 1, "vão {vao}, {mexe}: {a:?} {b:?}");
                assert!(mexe != 0 || (a.l - b.l).abs() <= 1);
                // A segunda pede mais do que a metade: a primeira cede.
                if mexe == 0 {
                    assert!(r.minimo(2, 1100));
                    let l = r.arrumar();
                    assert!(de(&l, 1).x >= 0 && de(&l, 2).l >= 1100 && de(&l, 2).direita() <= 1921 - v, "{l:?}");
                }
            }
        }
        // Com um terço por padrão, continua sendo um terço.
        let mut r = Rolar::novo(V, 1080, 8.0, 1.0 / 3.0);
        r.sincronizar(&[1, 2, 3], |_| true);
        assert!(r.arrumar().iter().all(|x| (x.1.l - 629).abs() <= 1));
        // O que uma versão antiga guardou vale pela ordem, não pelas larguras.
        let mut r = Rolar::novo(V, 1080, 8.0, 0.5);
        r.de_texto("0\n1|1.0000,0,0,1;0.4615,1,0,2", &[1, 2]);
        assert!(r.arrumar().iter().all(|x| x.1.l == 948 && x.1.x >= 8 && x.1.direita() <= 1912));
    }
    #[test]
    fn lado_a_lado_e_rola_so_o_preciso() {
        let mut r = com(1);
        // Sozinha, ocupa a metade da esquerda e deixa a outra livre.
        let l = r.arrumar();
        assert_eq!((de(&l, 1).x, de(&l, 1).l), (8, 948));
        let mut r2 = com(2);
        let l = r2.arrumar();
        assert_eq!((de(&l, 1).x, de(&l, 2).x, de(&l, 2).direita()), (8, 964, 1912));
        assert_eq!((de(&l, 1).y, de(&l, 1).base()), (52, 1072));
        // A terceira não encolhe ninguém: a faixa rola.
        r = com(3);
        let l = r.arrumar();
        assert_eq!((de(&l, 3).direita(), de(&l, 3).l, de(&l, 2).x), (1912, 948, 8));
        assert!(!de(&l, 1).cruza(&V));
        // Voltar uma já à mostra não rola.
        assert!(r.andar(-1));
        assert_eq!(r.arrumar(), l);
        r.andar(-1);
        assert_eq!(de(&r.arrumar(), 1).x, 8);
        assert!(!r.andar(-1));
    }
    #[test]
    fn nova_entra_ao_lado_da_que_esta_em_uso() {
        let mut r = com(3);
        r.focou(1);
        r.sincronizar(&[1, 2, 3, 4], |_| true);
        assert_eq!(colunas(&r, 0), [[1], [4], [2], [3]]);
        assert_eq!(r.em_uso(), Some(1));
        r.focou(4);
        // Fechar devolve o foco à da esquerda.
        r.sincronizar(&[1, 2, 3], |_| false);
        assert_eq!(r.em_uso(), Some(1));
        // Várias de uma vez, como ao ligar a arrumação, ficam na ordem em que vieram.
        r.sincronizar(&[1, 2, 3, 5, 6, 7], |_| true);
        assert_eq!(colunas(&r, 0), [[1], [5], [6], [7], [2], [3]]);
        let mut r = com(0);
        r.sincronizar(&[1, 2, 3, 4], |_| true);
        assert_eq!((colunas(&r, 0), r.em_uso()), (vec![vec![1], vec![2], vec![3], vec![4]], Some(1)));
    }
    #[test]
    fn areas_dinamicas() {
        let mut r = com(3);
        assert_eq!(r.areas.len(), 1);
        assert!(r.levar_area(1));
        assert_eq!((r.ativa, r.areas.len(), r.em_uso()), (1, 2, Some(3)));
        // Sozinha na última: não há por que descer mais.
        assert!(!r.levar_ate(1) && !r.levar_ate(9));
        assert!(!r.levar_area(1));
        assert!(r.passar(1));
        assert_eq!((r.ativa, r.areas.len(), r.em_uso()), (2, 3, None));
        assert!(!r.passar(1));
        r.passar(-1);
        assert_eq!((r.ativa, r.areas.len()), (1, 2));
        // Volta a coluna: a área que esvaziou some.
        assert!(r.levar_area(-1));
        assert_eq!((r.ativa, r.areas.len()), (0, 1));
        // A de baixo conserva seu número quando a de cima esvazia.
        r.focou(1);
        r.levar_area(1);
        r.focou(2);
        r.levar_area(1);
        assert_eq!((r.ativa, colunas(&r, 0), colunas(&r, 1)), (1, vec![vec![3]], vec![vec![1], vec![2]]));
        r.focou(3);
        r.levar_area(1);
        assert_eq!((r.ativa, r.areas.len(), r.areas[1].colunas.len()), (1, 2, 3));
    }
    #[test]
    fn area_nova_so_fica_se_tiver_janelas() {
        let mut r = com(0);
        for existentes in [vec![], vec![1]] {
            r.sincronizar(&existentes, |_| false);
            assert_eq!((r.ativa, r.areas.len()), (0, 1));
            assert!(r.ir_area(1));
            assert_eq!((r.ativa, r.areas.len(), r.em_uso()), (1, 2, None));
            assert!(r.ir_area(0));
            assert_eq!((r.ativa, r.areas.len()), (0, 1));
        }
        r.ir_area(1);
        r.sincronizar(&[1, 2], |_| false);
        r.ir_area(0);
        assert_eq!(colunas(&r, 1), [[2]]);
        assert_eq!((r.ativa, r.areas.len(), r.em_uso()), (0, 2, Some(1)));
        r.sincronizar(&[1], |h| h == 2);
        assert_eq!(r.areas.len(), 2, "uma janela minimizada mantém a área");
        r.sincronizar(&[1], |_| false);
        assert_eq!(r.areas.len(), 1);
    }
    #[test]
    fn as_outras_areas_esperam_fora_da_tela() {
        let mut r = com(2);
        r.levar_area(1);
        let tela = Caixa { x: 0, y: 0, l: 1920, a: 1080 };
        let l = r.arrumar();
        assert!(!de(&l, 1).cruza(&tela) && de(&l, 2).cruza(&tela));
        r.focou(1);
        let l = r.arrumar();
        assert!(de(&l, 1).cruza(&tela) && !de(&l, 2).cruza(&tela));
    }
    #[test]
    fn empilhar_e_separar() {
        let mut r = com(3);
        assert!(r.juntar());
        assert_eq!(colunas(&r, 0), [vec![1], vec![2, 3]]);
        let l = r.arrumar();
        assert_eq!((de(&l, 2).x, de(&l, 2).base() + 8), (de(&l, 3).x, de(&l, 3).y));
        assert_eq!(de(&l, 3).base(), 1072);
        r.levar_vertical(-1);
        assert_eq!(colunas(&r, 0)[1], [3, 2]);
        r.subir(1);
        assert_eq!(r.em_uso(), Some(2));
        assert!(r.juntar());
        assert_eq!((colunas(&r, 0), r.em_uso()), (vec![vec![1], vec![3], vec![2]], Some(2)));
        assert!(!r.separar());
        // Na ponta da coluna, passa para a área de baixo.
        r.subir(1);
        assert_eq!(r.ativa, 1);
    }
    #[test]
    fn minimizar_guarda_o_lugar() {
        let mut r = com(3);
        r.focou(2);
        r.sincronizar(&[1, 3], |_| true);
        assert_eq!(r.arrumar().len(), 2);
        r.acertar_foco();
        assert_eq!(r.em_uso(), Some(1));
        assert!(r.andar(1));
        assert_eq!(r.em_uso(), Some(3));
        r.sincronizar(&[1, 2, 3], |_| true);
        assert_eq!(colunas(&r, 0), [[1], [2], [3]]);
        // Todas minimizadas: nada a pôr, nada quebra.
        r.sincronizar(&[], |_| true);
        r.acertar_foco();
        assert_eq!((r.arrumar().len(), r.em_uso(), r.areas.len()), (0, None, 1));
    }
    #[test]
    fn larguras() {
        let mut r = com(1);
        let l = |r: &mut Rolar| de(&r.arrumar(), 1).l;
        assert_eq!(l(&mut r), 948);
        r.alargar();
        assert_eq!(l(&mut r), 1267);
        r.alargar();
        assert_eq!(l(&mut r), 629);
        r.encher(1);
        assert_eq!((l(&mut r), de(&r.arrumar(), 1).x), (1904, 8));
        r.encher(1);
        // O programa não aceita menos de 800.
        assert!(r.minimo(1, 800) && !r.minimo(1, 800));
        assert_eq!(l(&mut r), 800);
        r.alargar();
        assert_eq!(l(&mut r), 948);
    }
    #[test]
    fn tamanho_pelo_teclado() {
        let mut r = com(2);
        let l = |r: &mut Rolar, h| de(&r.arrumar(), h);
        assert!(r.alargar_um(1));
        assert_eq!(l(&mut r, 2).l, 1044);
        assert!(r.alargar_um(-1) && r.alargar_um(-1));
        assert_eq!(l(&mut r, 2).l, 852);
        // De tela cheia, encolhe um passo; na largura toda, não cresce mais.
        r.encher(2);
        assert!(!r.alargar_um(1) && r.alargar_um(-1));
        assert_eq!(l(&mut r, 2).l, 1808);
        // Um mínimo do programa não deixa a conta escapar: crescer responde no primeiro toque.
        r.minimo(2, 1700);
        for _ in 0..9 {
            r.alargar_um(-1);
        }
        assert_eq!(l(&mut r, 2).l, 1700);
        r.alargar_um(1);
        assert_eq!(l(&mut r, 2).l, 1796);
        // Altura: só em uma pilha, e a pilha continua ocupando tudo.
        assert!(!r.crescer_um(1));
        r.juntar();
        assert!(r.crescer_um(1));
        let (a, b) = (l(&mut r, 1), l(&mut r, 2));
        assert_eq!((b.a, a.a, b.base(), a.base() + 8), (557, 455, 1072, b.y));
        for _ in 0..30 {
            r.crescer_um(1);
        }
        // Vai até a outra ficar só com o título; se o programa dela não aceita, para no mínimo dele e nada se sobrepõe.
        assert!(l(&mut r, 1).a <= 41 && !r.crescer_um(1));
        assert!(r.minimo_a(1, 200) && !r.minimo_a(1, 200));
        let (a, b) = (l(&mut r, 1), l(&mut r, 2));
        assert_eq!((a.a, b.base(), a.base() + 8), (200, 1072, b.y));
        assert!(!r.crescer_um(1) && r.crescer_um(-1));
        // Largura: estreita até onde o programa deixa, sem parar em 15% da tela.
        r.minimos.clear();
        for _ in 0..30 {
            r.alargar_um(-1);
        }
        assert!(l(&mut r, 2).l <= 121 && !r.alargar_um(-1));
        for _ in 0..30 {
            r.alargar_um(1);
        }
        assert_eq!(l(&mut r, 2).l, 1904);
        r.alargar();
        // Com o mouse, a borda entre as duas.
        let era = l(&mut r, 2);
        r.soltou(2, Caixa { y: 566, a: 506, ..era }, era);
        assert!((l(&mut r, 2).a - 506).abs() < 3);
    }
    #[test]
    fn centro_vale_ate_mudar_o_foco() {
        let mut r = com(4);
        r.focou(1);
        r.arrumar();
        r.centrar();
        assert_eq!(de(&r.arrumar(), 1).x, 486);
        r.focou(2);
        assert_eq!(de(&r.arrumar(), 1).x, 8);
    }
    #[test]
    fn soltar_com_o_mouse() {
        let mut r = com(3);
        r.focou(1);
        let l = r.arrumar();
        let era = de(&l, 1);
        r.soltou(1, Caixa { x: 1500, ..era }, era);
        assert_eq!((colunas(&r, 0), r.em_uso()), (vec![vec![2], vec![1], vec![3]], Some(1)));
        r.soltou(1, Caixa { l: 600, ..era }, era);
        assert!((r.areas[0].colunas[1].largura - 608.0 / 1912.0).abs() < 0.001);
        // Um tremor do mouse não muda nada.
        let antes = colunas(&r, 0);
        r.soltou(1, Caixa { x: era.x + 10, ..era }, era);
        assert_eq!(colunas(&r, 0), antes);
        // Em cima de outra, no meio da tela: empilha.
        r.focou(2);
        let l = r.arrumar();
        let (era, alvo) = (de(&l, 2), de(&l, 1));
        r.soltou(2, Caixa { x: alvo.x + alvo.l / 2 - era.l / 2, y: 500, ..era }, era);
        assert_eq!(colunas(&r, 0), [vec![1, 2], vec![3]]);
    }
    #[test]
    fn guarda_e_volta() {
        let mut r = com(4);
        r.levar_area(1);
        r.focou(3);
        r.juntar();
        r.encher(1);
        let t = r.para_texto();
        let mut n = Rolar::novo(V, 1080, 8.0, 0.5);
        n.de_texto(&t, &[1, 2, 3, 4]);
        assert_eq!((&n.areas, n.ativa), (&{ let mut a = r.areas.clone(); a.iter_mut().for_each(|a| a.rolo = 0.0); a }, r.ativa));
        // Uma fechou enquanto isso, e lixo não derruba.
        n.de_texto(&t, &[1, 4]);
        assert_eq!((colunas(&n, 0), colunas(&n, 1)), (vec![vec![1]], vec![vec![4]]));
        for lixo in ["", "9", "x|y\n|||", "0\n0|1,1,9,1,1,1;;,,;NaN,0,0,1"] {
            n.de_texto(lixo, &[1]);
            n.arrumar();
            assert!(n.ativa < n.areas.len());
        }
    }
    /// Com um monitor à direita, as colunas que não cabem ali esperam embaixo; à esquerda, onde não há nada, ficam ao lado como sempre.
    #[test]
    fn nada_cobre_o_outro_monitor() {
        let mut r = com(5);
        let so = r.arrumar();
        r.outros = vec![Caixa { x: 1920, y: -400, l: 2560, a: 1600 }];
        // No fim da faixa, as escondidas estão todas à esquerda: nada muda.
        assert_eq!(r.arrumar(), so);
        r.focou(1);
        let l = r.arrumar();
        assert_eq!((de(&l, 1).x, de(&l, 2).x, de(&l, 1).y, de(&l, 2).y), (8, 964, 52, 52));
        for h in 3..=5 {
            let c = de(&l, h);
            assert!(c.y >= 1200 + ALEM && c.x > 1900, "{c:?}");
        }
        // Uma larga aparece só em parte: a ponta dela não fica no outro monitor.
        r.focou(2);
        r.alargar();
        r.focou(1);
        let l = r.arrumar();
        assert!(de(&l, 1).y == 52 && de(&l, 2).y > 1200, "{l:?}");
        // As áreas de cima e de baixo também passam longe dele.
        r.ir_area(9);
        assert!(r.arrumar().iter().all(|(_, c)| c.base() <= -400 - ALEM));
        // Uma que não aceita caber continua à vista: é a que está em uso.
        let mut r = com(2);
        r.outros = vec![Caixa { x: 1920, y: 0, l: 1920, a: 1080 }];
        r.minimo(2, 2100);
        let l = r.arrumar();
        assert!(de(&l, 2).y == 52 && de(&l, 2).l == 2100 && !de(&l, 1).cruza(&r.outros[0]));
    }
    /// As minimizadas guardam o lugar na coluna, mas cada comando conta só o que se vê.
    #[test]
    fn minimizada_na_coluna_nao_engole_o_comando() {
        let mut r = com(4);
        for h in [3, 4] {
            r.focou(h);
            assert!(r.juntar());
        }
        assert_eq!(colunas(&r, 0), [vec![1], vec![2, 3, 4]]);
        r.sincronizar(&[1, 2, 4], |_| true);
        r.focou(2);
        assert!(r.levar_vertical(1));
        assert_eq!(r.da_coluna(), [4, 2]);
        assert!(r.levar_vertical(-1));
        assert_eq!((r.da_coluna(), r.em_uso()), (vec![2, 4], Some(2)));
        // Só ela à mostra na coluna: levar passa de área, e juntar a põe na coluna da esquerda.
        r.sincronizar(&[1, 2], |_| true);
        let mut n = r.clone();
        assert!(n.levar_vertical(1));
        assert_eq!(n.ativa, 1);
        assert!(r.juntar());
        assert_eq!((colunas(&r, 0), r.em_uso()), (vec![vec![1, 2], vec![3, 4]], Some(2)));
        // As que voltam aparecem onde estavam.
        r.sincronizar(&[1, 2, 3, 4], |_| true);
        assert_eq!(r.arrumar().len(), 4);
        // Com duas à mostra, juntar tira a em uso da pilha, como sempre.
        assert!(r.juntar());
        assert_eq!(colunas(&r, 0), [vec![1], vec![2], vec![3, 4]]);
    }
    /// Milhares de passos ao acaso: nenhuma janela some, se repete ou aparece em outro monitor, e não sobram áreas vazias no fim.
    #[test]
    fn ao_acaso() {
        let mut s = 12345u32;
        let mut sorte = |n: u32| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) % n
        };
        let mut r = Rolar::novo(V, 1080, 8.0, 0.5);
        let mut abertas: Vec<isize> = vec![];
        let mut vivas: Vec<isize> = vec![];
        let c = |x, y, l, a| Caixa { x, y, l, a };
        let monitores = [vec![], vec![c(1920, 0, 1920, 1080)], vec![c(-2560, -300, 2560, 1440), c(0, -1080, 1920, 1080)], vec![c(-1280, 0, 1280, 1024), c(1920, 500, 1080, 1920)]];
        for passo in 1..6000isize {
            r.outros = monitores[passo as usize / 40 % 4].clone();
            match sorte(16) {
                0 | 1 if vivas.len() < 12 => {
                    abertas.push(passo);
                    vivas.push(passo);
                }
                2 if !vivas.is_empty() => {
                    let h = vivas.remove(sorte(vivas.len() as u32) as usize);
                    abertas.retain(|x| *x != h);
                }
                3 if !abertas.is_empty() => {
                    abertas.remove(sorte(abertas.len() as u32) as usize);
                }
                4 => abertas = vivas.clone(),
                5 => drop(r.andar(sorte(2) as i32 * 2 - 1)),
                6 => drop(r.levar(sorte(2) as i32 * 2 - 1)),
                7 => drop(r.subir(sorte(2) as i32 * 2 - 1)),
                8 => drop(r.levar_vertical(sorte(2) as i32 * 2 - 1)),
                9 => drop(r.levar_area(sorte(2) as i32 * 2 - 1)),
                10 => drop(r.juntar()),
                11 => drop(r.separar()),
                12 => drop(r.alargar()),
                13 => drop(r.ir_area(sorte(5) as usize)),
                14 if !vivas.is_empty() => {
                    let h = vivas[sorte(vivas.len() as u32) as usize];
                    let era = Caixa { x: 0, y: 52, l: 900, a: 1000 };
                    r.soltou(h, Caixa { x: sorte(2000) as i32, y: sorte(900) as i32, ..era }, era);
                }
                _ => drop(r.centrar()),
            }
            r.sincronizar(&abertas, |h| vivas.contains(&h));
            r.acertar_foco();
            let l = r.arrumar();
            let da_coluna = r.da_coluna();
            for (h, c) in &l {
                let ve = c.cruza(&Caixa { x: 0, y: 0, l: 1920, a: 1080 });
                assert!(ve || !da_coluna.contains(h), "passo {passo}: a em uso sumiu, {c:?}");
                assert!(da_coluna.contains(h) || !r.outros.iter().any(|o| o.cruza(c)), "passo {passo}: {c:?} aparece em outro monitor");
            }
            let mut l: Vec<isize> = l.iter().map(|x| x.0).collect();
            l.sort_unstable();
            let mut a = abertas.clone();
            a.sort_unstable();
            assert_eq!(l, a, "passo {passo}");
            assert_eq!(r.todas().len(), vivas.len());
            assert!(r.ativa < r.areas.len());
            assert!(r.ativa + 1 == r.areas.len() || !r.areas.last().unwrap().colunas.is_empty());
            assert!(r.areas.iter().flat_map(|a| &a.colunas).all(|c| c.foco < c.janelas.len()));
        }
    }
}
