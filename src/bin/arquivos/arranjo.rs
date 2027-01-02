//! Onde fica cada item: contas de linhas, grades e fileiras de fotos, sem desenhar nada. Com 50 mil itens, tudo aqui
//! continua instantâneo porque só as fotos guardam posição; o resto é calculado.
use super::lista::*;
use std::ops::Range;
use winshell::ui::{ret, Ret};

/// Tamanhos que mudam com o controle de tamanho (0 a 100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medidas {
    pub tam: f32,
}
impl Medidas {
    pub fn linha(&self) -> f32 {
        (30.0 + self.tam * 0.178).round()
    }
    pub fn icone_linha(&self) -> f32 {
        (14.0 + self.tam * 0.178).round()
    }
    pub fn icone_grade(&self) -> f32 {
        (40.0 + self.tam * 0.72).round()
    }
    pub fn grade(&self) -> (f32, f32) {
        (96.0 + self.tam * 0.9, 14.0 + self.icone_grade() + 8.0 + 36.0 + 8.0)
    }
    pub fn foto(&self) -> f32 {
        80.0 + self.tam * 1.3
    }
    pub fn video(&self) -> f32 {
        160.0 + self.tam * 1.334
    }
}

enum Jeito {
    /// Colunas iguais: largura e altura da célula, e o espaço entre elas.
    Reto { colunas: usize, l: f32, a: f32, vx: f32, vy: f32 },
    /// Fileiras de alturas iguais e larguras livres.
    Livre(Vec<Ret>),
}
pub struct Bloco {
    pub ini: usize,
    pub n: usize,
    /// Onde começa o título e a altura dele.
    pub y: f32,
    pub topo: f32,
    corpo: f32,
    fim: f32,
    jeito: Jeito,
}
#[derive(Default)]
pub struct Arranjo {
    pub blocos: Vec<Bloco>,
    pub altura: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rumo {
    Esquerda,
    Direita,
    Cima,
    Baixo,
}

/// Grade que enche a largura: quantas colunas cabem e a largura de cada uma.
fn colunas(l: f32, min: f32, vao: f32, max: usize) -> (usize, f32) {
    let n = (((l + vao) / (min + vao)).floor() as usize).clamp(1, max);
    (n, (l - vao * (n - 1) as f32) / n as f32)
}
pub fn altura_topo(t: Topo, celula: Celula) -> f32 {
    match t {
        Topo::Nada => 0.0,
        Topo::Pequeno => 32.0,
        Topo::Medio if celula == Celula::Linha => 40.0,
        Topo::Medio => 34.0,
        Topo::Grande => 42.0,
        Topo::Album => 192.0,
    }
}

impl Arranjo {
    /// `aspecto` diz a largura dividida pela altura de uma foto.
    pub fn novo(grupos: &[Grupo], l: f32, m: &Medidas, aspecto: impl Fn(usize) -> f32) -> Arranjo {
        let mut y = 0.0;
        let mut blocos = Vec::with_capacity(grupos.len());
        let ultimo = grupos.len().saturating_sub(1);
        for (i, g) in grupos.iter().enumerate() {
            let topo = altura_topo(g.topo, g.celula);
            let corpo = y + topo;
            let reto = |min: f32, a: f32, vx: f32, vy: f32, max: usize| {
                let (colunas, l) = colunas(l, min, vx, max);
                Jeito::Reto { colunas, l, a, vx, vy }
            };
            let jeito = match g.celula {
                Celula::Linha => Jeito::Reto { colunas: 1, l, a: m.linha(), vx: 0.0, vy: 0.0 },
                Celula::Faixa => Jeito::Reto { colunas: 1, l, a: 42.0, vx: 0.0, vy: 0.0 },
                Celula::Disco => Jeito::Reto { colunas: 1, l, a: if l < 640.0 { 184.0 } else { 160.0 }, vx: 0.0, vy: 6.0 },
                Celula::Grade => reto(m.grade().0, m.grade().1, 4.0, 4.0, usize::MAX),
                Celula::Fixada => reto(112.0, 104.0, 8.0, 8.0, usize::MAX),
                Celula::Cartao => reto(190.0, 150.0, 12.0, 14.0, 6),
                Celula::Video => {
                    let (n, c) = colunas(l, m.video().min(l), 14.0, usize::MAX);
                    Jeito::Reto { colunas: n, l: c, a: (c * 9.0 / 16.0 + 46.0).round(), vx: 14.0, vy: 18.0 }
                }
                Celula::Foto => Jeito::Livre(fileiras(g.ini..g.ini + g.n, l, m.foto(), &aspecto, corpo)),
            };
            let a = match &jeito {
                Jeito::Reto { colunas, a, vy, .. } => {
                    let f = g.n.div_ceil(*colunas) as f32;
                    f * a + (f - 1.0).max(0.0) * vy
                }
                Jeito::Livre(v) => v.last().map_or(0.0, |r| r.base() - corpo),
            };
            let fim = corpo + a;
            let vao = match g.celula {
                Celula::Linha | Celula::Faixa => 14.0,
                Celula::Grade => 16.0,
                _ => 24.0,
            };
            blocos.push(Bloco { ini: g.ini, n: g.n, y, topo, corpo, fim, jeito });
            y = fim + if i == ultimo { 0.0 } else { vao };
        }
        Arranjo { blocos, altura: y }
    }
    fn bloco(&self, pos: usize) -> Option<&Bloco> {
        let i = self.blocos.partition_point(|b| b.ini + b.n <= pos);
        self.blocos.get(i).filter(|b| pos >= b.ini)
    }
    /// A célula de um item, em relação ao começo do conteúdo.
    pub fn ret(&self, pos: usize) -> Ret {
        self.bloco(pos).map(|b| b.ret(pos - b.ini)).unwrap_or_default()
    }
    /// O que aparece entre duas alturas: o grupo e as posições dele.
    pub fn visiveis(&self, y0: f32, y1: f32) -> Vec<(usize, Range<usize>)> {
        let de = self.blocos.partition_point(|b| b.fim < y0);
        let mut v = vec![];
        for (i, b) in self.blocos.iter().enumerate().skip(de).take_while(|(_, b)| b.y < y1) {
            let r = b.entre(y0, y1);
            v.push((i, b.ini + r.start..b.ini + r.end));
        }
        v
    }
    /// Todos os itens que o retângulo toca.
    pub fn dentro(&self, r: Ret) -> Vec<usize> {
        self.visiveis(r.y, r.base()).into_iter().flat_map(|(_, f)| f).filter(|p| self.ret(*p).cruza(&r).is_some()).collect()
    }
    /// O item vizinho naquela direção, passando de um grupo para o outro.
    pub fn vizinho(&self, pos: usize, rumo: Rumo) -> Option<usize> {
        let total = self.blocos.last().map_or(0, |b| b.ini + b.n);
        let b = self.bloco(pos)?;
        let i = self.blocos.partition_point(|b| b.ini + b.n <= pos);
        let uma = matches!(b.jeito, Jeito::Reto { colunas: 1, .. });
        match rumo {
            Rumo::Esquerda => (!uma).then(|| pos.checked_sub(1)).flatten(),
            Rumo::Direita => (!uma && pos + 1 < total).then_some(pos + 1),
            Rumo::Cima | Rumo::Baixo => {
                let x = b.ret(pos - b.ini).meio().0;
                let f = b.fileira(pos - b.ini);
                let alvo = if rumo == Rumo::Baixo {
                    if f.end < b.n {
                        b.ini + b.fileira(f.end).start..b.ini + b.fileira(f.end).end
                    } else {
                        let c = self.blocos.get(i + 1)?;
                        c.ini + c.fileira(0).start..c.ini + c.fileira(0).end
                    }
                } else if f.start > 0 {
                    b.ini + b.fileira(f.start - 1).start..b.ini + b.fileira(f.start - 1).end
                } else {
                    let c = self.blocos.get(i.checked_sub(1)?)?;
                    c.ini + c.fileira(c.n - 1).start..c.ini + c.fileira(c.n - 1).end
                };
                let longe = |p: &usize| (self.ret(*p).meio().0 - x).abs();
                alvo.min_by(|a, b| longe(a).total_cmp(&longe(b)))
            }
        }
    }
    /// O item uma página acima ou abaixo.
    pub fn pagina(&self, pos: usize, altura: f32, desce: bool) -> usize {
        let y = self.ret(pos).y;
        let mut p = pos;
        while let Some(n) = self.vizinho(p, if desce { Rumo::Baixo } else { Rumo::Cima }) {
            if (self.ret(n).y - y).abs() > altura && p != pos {
                break;
            }
            p = n;
        }
        p
    }
}
impl Bloco {
    pub fn ret(&self, i: usize) -> Ret {
        match &self.jeito {
            Jeito::Reto { colunas, l, a, vx, vy } => ret((i % colunas) as f32 * (l + vx), self.corpo + (i / colunas) as f32 * (a + vy), *l, *a),
            Jeito::Livre(v) => v.get(i).copied().unwrap_or_default(),
        }
    }
    /// Os itens na mesma fileira.
    fn fileira(&self, i: usize) -> Range<usize> {
        match &self.jeito {
            Jeito::Reto { colunas, .. } => i / colunas * colunas..((i / colunas + 1) * colunas).min(self.n),
            Jeito::Livre(v) => {
                let y = v[i].y;
                v.partition_point(|r| r.y < y - 0.5)..v.partition_point(|r| r.y < y + 0.5)
            }
        }
    }
    fn entre(&self, y0: f32, y1: f32) -> Range<usize> {
        match &self.jeito {
            Jeito::Reto { colunas, a, vy, .. } => {
                let passo = a + vy;
                let de = (((y0 - self.corpo) / passo).floor().max(0.0) as usize * colunas).min(self.n);
                let ate = (((y1 - self.corpo) / passo).ceil().max(0.0) as usize * colunas).min(self.n);
                de..ate.max(de)
            }
            Jeito::Livre(v) => {
                let de = v.partition_point(|r| r.base() < y0);
                de..v.partition_point(|r| r.y < y1).max(de)
            }
        }
    }
}
/// Fileiras de fotos com a mesma altura, esticadas para encher a largura sem cortar demais.
fn fileiras(p: Range<usize>, l: f32, alvo: f32, aspecto: &impl Fn(usize) -> f32, y0: f32) -> Vec<Ret> {
    const VAO: f32 = 6.0;
    let mut v: Vec<Ret> = Vec::with_capacity(p.len());
    let mut linha: Vec<f32> = vec![];
    let mut y = y0;
    let mut fechar = |linha: &mut Vec<f32>, cheia: bool, y: &mut f32| {
        if linha.is_empty() {
            return;
        }
        let soma: f32 = linha.iter().sum();
        let util = l - VAO * (linha.len() - 1) as f32;
        // A última fileira não estica: três fotos não viram gigantes.
        let a = if cheia { util / soma } else { alvo.min(util / soma) };
        let mut x = 0.0;
        for s in linha.drain(..) {
            v.push(ret(x, *y, s * a, a));
            x += s * a + VAO;
        }
        *y += a + VAO;
    };
    for i in p {
        // Panorâmicas e recibos compridos são cortados para não quebrar a fileira.
        let s = aspecto(i).clamp(0.45, 3.2);
        let com = linha.iter().sum::<f32>() + s;
        let largura = com * alvo + VAO * linha.len() as f32;
        if largura > l && !linha.is_empty() {
            // Fecha antes ou depois desta foto, o que deixar a altura mais perto da pedida.
            let sem = (l - VAO * (linha.len() - 1) as f32) / (com - s);
            let junto = (l - VAO * linha.len() as f32) / com;
            if (sem - alvo).abs() <= (junto - alvo).abs() {
                fechar(&mut linha, true, &mut y);
                linha.push(s);
            } else {
                linha.push(s);
                fechar(&mut linha, true, &mut y);
            }
        } else {
            linha.push(s);
        }
    }
    fechar(&mut linha, false, &mut y);
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    const M: Medidas = Medidas { tam: 45.0 };
    fn g(ini: usize, n: usize, celula: Celula, topo: Topo) -> Grupo {
        Grupo { titulo: String::new(), nota: String::new(), ini, n, celula, topo }
    }
    #[test]
    fn linhas_e_visiveis() {
        let a = Arranjo::novo(&[g(0, 50_000, Celula::Linha, Topo::Nada)], 800.0, &M, |_| 1.0);
        assert_eq!(M.linha(), 38.0);
        assert_eq!(a.altura, 50_000.0 * 38.0);
        let v = a.visiveis(38.0 * 1000.0 + 1.0, 38.0 * 1010.0);
        assert_eq!(v, [(0, 1000..1010)]);
        assert_eq!(a.vizinho(5, Rumo::Baixo), Some(6));
        assert_eq!(a.vizinho(0, Rumo::Cima), None);
        assert_eq!(a.vizinho(5, Rumo::Direita), None);
        assert_eq!(a.vizinho(49_999, Rumo::Baixo), None);
        assert_eq!(a.pagina(0, 380.0, true), 10);
        assert_eq!(a.dentro(ret(0.0, 10.0, 5.0, 40.0)), [0, 1]);
    }
    #[test]
    fn grade_enche_a_largura() {
        let a = Arranjo::novo(&[g(0, 10, Celula::Grade, Topo::Nada), g(10, 3, Celula::Linha, Topo::Pequeno)], 600.0, &M, |_| 1.0);
        let r = a.ret(3);
        assert!((r.direita() - 600.0).abs() < 0.1, "{r:?}");
        assert_eq!(a.vizinho(1, Rumo::Baixo), Some(5));
        assert_eq!(a.vizinho(9, Rumo::Baixo), Some(10));
        assert_eq!(a.vizinho(10, Rumo::Cima), Some(9));
        assert_eq!(a.vizinho(3, Rumo::Direita), Some(4));
        assert!(a.ret(10).y > a.ret(9).base());
    }
    #[test]
    fn fotos_justificadas() {
        let s = [1.5, 0.66, 1.0, 1.77, 3.0, 9.0, 0.1, 1.5];
        let a = Arranjo::novo(&[g(0, 8, Celula::Foto, Topo::Grande)], 700.0, &M, |i| s[i]);
        let mut fim = 0.0f32;
        for i in 0..8 {
            let r = a.ret(i);
            assert!(r.l > 0.0 && r.direita() <= 700.5 && r.a < 280.0, "{i} {r:?}");
            if i > 0 && r.y > a.ret(i - 1).y {
                assert!((a.ret(i - 1).direita() - 700.0).abs() < 0.5);
            }
            fim = fim.max(r.base());
        }
        assert!((a.altura - fim).abs() < 0.1);
        let baixo = a.vizinho(0, Rumo::Baixo).unwrap();
        assert!(a.ret(baixo).y > a.ret(0).y);
        assert_eq!(a.vizinho(baixo, Rumo::Cima), Some(0));
        assert_eq!(Arranjo::novo(&[], 100.0, &M, |_| 1.0).altura, 0.0);
        assert_eq!(a.visiveis(0.0, 50.0)[0].1.start, 0);
    }
    #[test]
    fn largura_minima() {
        for c in [Celula::Grade, Celula::Video, Celula::Cartao, Celula::Fixada, Celula::Disco] {
            let a = Arranjo::novo(&[g(0, 3, c, Topo::Nada)], 90.0, &M, |_| 1.0);
            assert!(a.ret(2).l <= 90.1 && a.ret(2).y > 0.0, "{c:?}");
        }
    }

    /// As contas rápidas dão o mesmo que olhar item por item, em listas de todo jeito.
    #[test]
    fn contas_rapidas_iguais_as_lentas() {
        let mut s = 0x2545_F491u32;
        let mut sorte = |n: u32| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s >> 3) % n
        };
        let celulas = [Celula::Linha, Celula::Grade, Celula::Foto, Celula::Faixa, Celula::Video, Celula::Disco, Celula::Cartao, Celula::Fixada];
        for volta in 0..300 {
            let mut ini = 0;
            let grupos: Vec<Grupo> = (0..sorte(5))
                .map(|_| {
                    let n = 1 + sorte(30) as usize;
                    ini += n;
                    g(ini - n, n, celulas[sorte(8) as usize], [Topo::Nada, Topo::Pequeno, Topo::Medio, Topo::Grande][sorte(4) as usize])
                })
                .collect();
            let (l, m) = (60.0 + sorte(1500) as f32, Medidas { tam: sorte(101) as f32 });
            let a = Arranjo::novo(&grupos, l, &m, |i| 0.3 + (i * 7 % 11) as f32 * 0.35);
            let todos: Vec<Ret> = (0..ini).map(|p| a.ret(p)).collect();
            for (p, r) in todos.iter().enumerate() {
                assert!(r.l > 0.0 && r.a > 0.0 && r.x >= 0.0 && r.direita() <= l + 0.6 && r.base() <= a.altura + 0.1, "{volta} {p} {r:?} em {l}");
                assert!(todos[..p].iter().all(|o| o.cruza(&r.recuar(0.6)).is_none()), "{volta}: {p} em cima de outro");
            }
            assert_eq!(a.ret(ini), Ret::default());
            for _ in 0..10 {
                let y = sorte(a.altura as u32 + 50) as f32;
                let r = ret(sorte(l as u32) as f32, y, 1.0 + sorte(400) as f32, 1.0 + sorte(600) as f32);
                let certo: Vec<usize> = (0..ini).filter(|p| todos[*p].cruza(&r).is_some()).collect();
                assert_eq!(a.dentro(r), certo, "{volta} {r:?}");
                let vistos: Vec<usize> = a.visiveis(r.y, r.base()).into_iter().flat_map(|v| v.1).collect();
                assert!(certo.iter().all(|p| vistos.contains(p)) && vistos.windows(2).all(|w| w[0] + 1 == w[1]), "{volta} {vistos:?}");
            }
            for p in 0..ini {
                for rumo in [Rumo::Esquerda, Rumo::Direita, Rumo::Cima, Rumo::Baixo] {
                    let Some(v) = a.vizinho(p, rumo) else { continue };
                    let (r, o) = (todos[p], todos[v]);
                    assert!(v < ini && match rumo { Rumo::Cima => o.y < r.y, Rumo::Baixo => o.y > r.y, Rumo::Esquerda => v + 1 == p, Rumo::Direita => v == p + 1 }, "{volta} {p} {v}");
                }
                // Uma página anda sempre, menos na beirada, e nunca pula o que não se viu.
                for desce in [true, false] {
                    let n = a.pagina(p, 300.0, desce);
                    let passo = a.vizinho(p, if desce { Rumo::Baixo } else { Rumo::Cima });
                    assert_eq!(n == p, passo.is_none());
                    assert!((todos[n].y - todos[p].y).abs() <= 300.0 || Some(n) == passo, "{volta} {p} {n}");
                }
            }
        }
    }
}
