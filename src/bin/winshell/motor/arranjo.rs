//! O que um jeito de arrumar janelas precisa saber fazer. São dois: `rolar` (colunas numa faixa que rola) e `ladrilho` (a tela
//! dividida entre todas). Os dois são só conta; quem mexe nas janelas é `mover`.
use super::rolar::{Caixa, Rolar};
use winshell::atalhos::Fixo;

pub trait Arranjo {
    /// Tela sem a barra, tela inteira, os outros monitores, espaço entre as janelas e largura das novas. Devolve se algo mudou.
    fn vestir(&mut self, vista: Caixa, tela: Caixa, outros: &[Caixa], vao: f32, largura: f32) -> bool;
    fn vista(&self) -> Caixa;
    /// Quem troca de um lado para o outro da tela passa à vista, por trás das outras.
    fn passa_por_tras(&self) -> bool;
    /// Quantas áreas há e qual é a sua.
    fn areas(&self) -> (usize, usize);
    fn tem(&self, h: isize) -> bool;
    fn todas(&self) -> Vec<isize>;
    /// As de cada área, na ordem em que estão.
    fn por_area(&self) -> Vec<Vec<isize>>;
    /// A janela em uso na área da vez.
    fn em_uso(&self) -> Option<isize>;
    /// As que andam junto com a que está em uso.
    fn da_coluna(&self) -> Vec<isize>;
    fn entrar(&mut self, h: isize, cheia: bool);
    fn sair(&mut self, h: isize);
    /// `abertas`: as à mostra agora. `existe` diz se uma que faltou ainda vive. Devolve se algo mudou.
    fn sincronizar(&mut self, abertas: &[isize], existe: &dyn Fn(isize) -> bool) -> bool;
    /// Outra janela veio para a frente.
    fn focou(&mut self, h: isize) -> bool;
    fn acertar_foco(&mut self);
    fn ir_area(&mut self, i: usize) -> bool;
    fn levar_ate(&mut self, i: usize) -> bool;
    fn encher(&mut self, h: isize) -> bool;
    /// O programa não aceitou ficar menor do que isto. Zero: naquele lado coube.
    fn minimo(&mut self, h: isize, l: i32, a: i32) -> bool;
    /// Você soltou a janela, no ponto da tela dado, depois de arrastar ou de mudar o tamanho dela.
    fn soltou(&mut self, h: isize, r: Caixa, era: Caixa, ponto: (i32, i32));
    /// Um atalho. Devolve se algo mudou.
    fn tecla(&mut self, k: Fixo) -> bool;
    /// Onde cada janela à mostra deve ficar.
    fn arrumar(&mut self) -> Vec<(isize, Caixa)>;
    fn para_texto(&self) -> String;
    fn de_texto(&mut self, t: &str, abertas: &[isize]);
}

impl Arranjo for Rolar {
    fn vestir(&mut self, vista: Caixa, tela: Caixa, outros: &[Caixa], vao: f32, largura: f32) -> bool {
        let mudou = (self.vista, self.tela, self.vao, self.largura) != (vista, tela.a, vao, largura) || self.outros != outros;
        (self.vista, self.tela, self.vao, self.largura) = (vista, tela.a, vao, largura);
        self.outros = outros.to_vec();
        mudou
    }
    fn vista(&self) -> Caixa {
        self.vista
    }
    fn passa_por_tras(&self) -> bool {
        true
    }
    fn areas(&self) -> (usize, usize) {
        (self.areas.len(), self.ativa)
    }
    fn tem(&self, h: isize) -> bool {
        Rolar::tem(self, h)
    }
    fn todas(&self) -> Vec<isize> {
        Rolar::todas(self)
    }
    fn por_area(&self) -> Vec<Vec<isize>> {
        self.areas.iter().map(|a| a.colunas.iter().flat_map(|c| c.janelas.iter().copied()).collect()).collect()
    }
    fn em_uso(&self) -> Option<isize> {
        Rolar::em_uso(self)
    }
    fn da_coluna(&self) -> Vec<isize> {
        Rolar::da_coluna(self)
    }
    fn entrar(&mut self, h: isize, cheia: bool) {
        Rolar::entrar(self, h, cheia)
    }
    fn sair(&mut self, h: isize) {
        Rolar::sair(self, h)
    }
    fn sincronizar(&mut self, abertas: &[isize], existe: &dyn Fn(isize) -> bool) -> bool {
        Rolar::sincronizar(self, abertas, existe)
    }
    fn focou(&mut self, h: isize) -> bool {
        Rolar::focou(self, h)
    }
    fn acertar_foco(&mut self) {
        Rolar::acertar_foco(self)
    }
    fn ir_area(&mut self, i: usize) -> bool {
        Rolar::ir_area(self, i)
    }
    fn levar_ate(&mut self, i: usize) -> bool {
        Rolar::levar_ate(self, i)
    }
    fn encher(&mut self, h: isize) -> bool {
        Rolar::encher(self, h)
    }
    fn minimo(&mut self, h: isize, l: i32, a: i32) -> bool {
        (l > 0 && Rolar::minimo(self, h, l)) | (a > 0 && self.minimo_a(h, a))
    }
    fn soltou(&mut self, h: isize, r: Caixa, era: Caixa, _: (i32, i32)) {
        Rolar::soltou(self, h, r, era)
    }
    fn tecla(&mut self, k: Fixo) -> bool {
        match k {
            Fixo::Esquerda => self.andar(-1),
            Fixo::Direita => self.andar(1),
            Fixo::Acima => self.subir(-1),
            Fixo::Abaixo => self.subir(1),
            Fixo::LevarEsquerda => self.levar(-1),
            Fixo::LevarDireita => self.levar(1),
            Fixo::LevarAcima => self.levar_vertical(-1),
            Fixo::LevarAbaixo => self.levar_vertical(1),
            Fixo::AreaAcima => self.passar(-1),
            Fixo::AreaAbaixo => self.passar(1),
            Fixo::LevarAreaAcima => self.levar_area(-1),
            Fixo::LevarAreaAbaixo => self.levar_area(1),
            Fixo::MaisEstreita => self.alargar_um(-1),
            Fixo::MaisLarga => self.alargar_um(1),
            Fixo::MaisBaixa => self.crescer_um(-1),
            Fixo::MaisAlta => self.crescer_um(1),
            Fixo::Largura => self.alargar(),
            Fixo::Encher => Rolar::em_uso(self).is_some_and(|h| Rolar::encher(self, h)),
            Fixo::Centro => self.centrar(),
            Fixo::Juntar => self.juntar(),
            _ => false,
        }
    }
    fn arrumar(&mut self) -> Vec<(isize, Caixa)> {
        Rolar::arrumar(self)
    }
    fn para_texto(&self) -> String {
        Rolar::para_texto(self)
    }
    fn de_texto(&mut self, t: &str, abertas: &[isize]) {
        Rolar::de_texto(self, t, abertas)
    }
}

#[cfg(test)]
mod testes {
    use super::{super::ladrilho::Ladrilho, *};
    const V: Caixa = Caixa { x: 0, y: 44, l: 1920, a: 1036 };
    const T: Caixa = Caixa { x: 0, y: 0, l: 1920, a: 1080 };
    type Um = Box<dyn Arranjo>;
    fn os_dois() -> [(&'static str, Um); 2] {
        [("rolar", Box::new(Rolar::novo(V, T.a, 8.0, 0.5))), ("ladrilho", Box::new(Ladrilho::novo(V, T, 8.0)))]
    }
    fn com(r: &mut Um, n: isize) {
        for h in 1..=n {
            r.sincronizar(&(1..=h).collect::<Vec<_>>(), &|_| true);
            r.focou(h);
        }
    }
    fn de(r: &mut Um, h: isize) -> Caixa {
        r.arrumar().iter().find(|x| x.0 == h).unwrap().1
    }
    /// O mesmo atalho faz a mesma coisa nos dois jeitos de arrumar, e diz que mudou só quando mudou. Só a ponta de baixo é diferente: na faixa que
    /// rola, depois da última vem a área seguinte.
    #[test]
    fn cada_tecla_faz_o_que_diz() {
        use Fixo::*;
        for (qual, mut r) in os_dois() {
            com(&mut r, 2);
            let lado_a_lado = |r: &mut Um, a: isize, b: isize| {
                let (a, b) = (de(r, a), de(r, b));
                assert!(a.direita() <= b.x && a.y == b.y && a.a == b.a, "{qual}: {a:?} {b:?}");
            };
            let fundo = |r: &mut Um| {
                let passa = qual == "rolar";
                assert_eq!((r.tecla(Abaixo), r.areas().1), (passa, passa as usize), "{qual}");
                assert_eq!((r.tecla(Acima), r.areas().1, r.em_uso()), (passa, 0, Some(2)), "{qual}");
            };
            lado_a_lado(&mut r, 1, 2);
            fundo(&mut r);
            for (k, mudou, em_uso) in [(Esquerda, true, 1), (Esquerda, false, 1), (Direita, true, 2), (Direita, false, 2), (Acima, false, 2)] {
                assert_eq!((r.tecla(k), r.em_uso()), (mudou, Some(em_uso)), "{qual}: {k:?}");
            }
            assert!(!r.tecla(LevarDireita) && r.tecla(LevarEsquerda) && r.em_uso() == Some(2), "{qual}");
            lado_a_lado(&mut r, 2, 1);
            assert!(r.tecla(LevarDireita), "{qual}");
            lado_a_lado(&mut r, 1, 2);
            let l = de(&mut r, 2).l;
            assert!(r.tecla(MaisLarga) && de(&mut r, 2).l > l, "{qual}");
            assert!(r.tecla(MaisEstreita) && r.tecla(MaisEstreita) && de(&mut r, 2).l < l, "{qual}");
            assert!(r.tecla(Largura), "{qual}");
            assert!(r.tecla(Encher) && de(&mut r, 2).l > 1850, "{qual}");
            assert!(r.tecla(Encher) && de(&mut r, 2).l < 1400, "{qual}");
            // Uma em cima da outra, e de volta.
            let mut r = os_dois().into_iter().find(|x| x.0 == qual).unwrap().1;
            com(&mut r, 2);
            let empilhadas = |r: &mut Um, a: isize, b: isize| {
                let (a, b) = (de(r, a), de(r, b));
                assert!(a.base() <= b.y && a.x == b.x && a.l == b.l, "{qual}: {a:?} {b:?}");
            };
            assert!(r.tecla(Juntar), "{qual}");
            empilhadas(&mut r, 1, 2);
            for (k, mudou, em_uso) in [(Acima, true, 1), (Acima, false, 1), (Abaixo, true, 2), (Esquerda, false, 2), (Direita, false, 2)] {
                assert_eq!((r.tecla(k), r.em_uso()), (mudou, Some(em_uso)), "{qual}: {k:?}");
            }
            assert!(r.tecla(LevarAcima) && !r.tecla(LevarAreaAcima), "{qual}");
            empilhadas(&mut r, 2, 1);
            assert!(r.tecla(LevarAbaixo), "{qual}");
            empilhadas(&mut r, 1, 2);
            let a = de(&mut r, 2).a;
            assert!(r.tecla(MaisAlta) && de(&mut r, 2).a > a, "{qual}");
            assert!(r.tecla(MaisBaixa) && r.tecla(MaisBaixa) && de(&mut r, 2).a < a, "{qual}");
            assert!(r.tecla(Juntar), "{qual}");
            lado_a_lado(&mut r, 1, 2);
            // As áreas: ir e voltar não leva nada; com Shift, a janela em uso vai junto.
            assert!(r.tecla(AreaAbaixo) && r.areas().1 == 1 && r.em_uso().is_none(), "{qual}");
            assert!(r.tecla(AreaAcima) && r.areas().1 == 0 && r.em_uso() == Some(2) && !r.tecla(AreaAcima), "{qual}");
            assert!(!r.tecla(LevarAreaAcima) && r.tecla(LevarAreaAbaixo), "{qual}");
            assert_eq!((r.areas().1, r.em_uso(), r.por_area()[..2].to_vec()), (1, Some(2), vec![vec![1], vec![2]]), "{qual}");
            assert!(r.tecla(LevarAreaAcima), "{qual}");
            assert_eq!((r.areas().1, r.em_uso(), r.por_area()[0].len()), (0, Some(2), 2), "{qual}");
            // As outras não são daqui.
            let antes = r.para_texto();
            assert!(Fixo::TODOS.into_iter().filter(|k| !k.da_rolagem() || matches!(k, Flutuar | Rolaveis)).all(|k| !r.tecla(k)), "{qual}");
            assert_eq!(r.para_texto(), antes, "{qual}");
        }
    }
    /// Quem devolve que nada mudou não muda nada: por causa disso, a tela nem é refeita. E o que se guarda volta igual.
    #[test]
    fn so_cala_quando_nada_mudou() {
        for (qual, mut r) in os_dois() {
            let mut s = 2026u32;
            let mut acaso = |n: u32| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 16) % n
            };
            let (mut abertas, mut todas): (Vec<isize>, Vec<isize>) = (vec![], vec![]);
            let caixas = [V, Caixa { a: 980, ..V }, Caixa { y: 0, ..V }];
            let mut vista = 0;
            for passo in 1..5000isize {
                let foto = |r: &mut Um| (r.arrumar(), r.em_uso(), r.areas(), r.da_coluna(), r.por_area());
                r.acertar_foco();
                let antes = foto(&mut r);
                assert_eq!(foto(&mut r), antes, "{qual}, {passo}: arrumar duas vezes dá no mesmo");
                let uma = |l: &[isize], n: u32| l.get(n as usize % l.len().max(1)).copied().unwrap_or(-1);
                let (feito, mudou) = match acaso(12) {
                    0 | 1 if todas.len() < 10 => {
                        todas.push(passo);
                        abertas.push(passo);
                        ("abrir".into(), r.sincronizar(&abertas, &|_| true))
                    }
                    2 if !todas.is_empty() => {
                        let h = todas.remove(acaso(todas.len() as u32) as usize);
                        abertas.retain(|x| *x != h);
                        ("fechar".into(), r.sincronizar(&abertas, &|x| x != h))
                    }
                    3 if !abertas.is_empty() => {
                        abertas.remove(acaso(abertas.len() as u32) as usize);
                        ("minimizar".into(), r.sincronizar(&abertas, &|_| true))
                    }
                    4 => {
                        abertas = todas.clone();
                        ("trazer todas".into(), r.sincronizar(&abertas, &|_| true))
                    }
                    5 => ("focar".into(), r.focou(uma(&abertas, acaso(99)))),
                    6 => ("ir à área".into(), r.ir_area(acaso(11) as usize)),
                    7 => ("levar à área".into(), r.levar_ate(acaso(11) as usize)),
                    8 => ("encher".into(), r.encher(uma(&abertas, acaso(99)))),
                    9 if acaso(4) == 0 => {
                        vista = acaso(3) as usize;
                        ("vestir".into(), r.vestir(caixas[vista], T, &[], 8.0, 0.5))
                    }
                    _ => {
                        let k = Fixo::TODOS[acaso(Fixo::TODOS.len() as u32) as usize];
                        (format!("{k:?}"), r.tecla(k))
                    }
                };
                let depois = foto(&mut r);
                assert!(mudou || depois == antes, "{qual}, {passo}, {feito}:\n{antes:?}\n{depois:?}");
                let mut t = r.todas();
                t.sort_unstable();
                assert!(t == todas && todas.iter().all(|h| r.tem(*h)) && !r.tem(-1), "{qual}, {passo}, {feito}");
                assert!(r.em_uso().is_none_or(|h| r.da_coluna().contains(&h) && r.por_area()[r.areas().1].contains(&h)), "{qual}, {passo}, {feito}");
                if passo % 20 == 0 && abertas == todas {
                    let mut novo = os_dois().into_iter().find(|x| x.0 == qual).unwrap().1;
                    novo.vestir(caixas[vista], T, &[], 8.0, 0.5);
                    novo.de_texto(&r.para_texto(), &abertas);
                    r.acertar_foco();
                    assert_eq!((novo.por_area(), novo.areas(), novo.em_uso()), (r.por_area(), r.areas(), r.em_uso()), "{qual}, {passo}");
                }
            }
        }
    }
    /// Zero quer dizer que daquele lado coube: não apaga o que já se sabia do outro.
    #[test]
    fn o_minimo_de_cada_lado() {
        for (qual, mut r) in os_dois() {
            com(&mut r, 2);
            assert!(!r.minimo(2, 0, 0) && !r.minimo(9, 500, 500), "{qual}");
            assert!(r.minimo(2, 1300, 0) && !r.minimo(2, 1300, 0), "{qual}");
            assert!(de(&mut r, 2).l >= 1300, "{qual}");
            assert!(r.tecla(Fixo::Juntar) && r.minimo(2, 0, 700) && !r.minimo(2, 0, 700), "{qual}");
            let c = de(&mut r, 2);
            assert!(c.l >= 1300 && c.a >= 700, "{qual}: {c:?}");
            assert!(r.tecla(Fixo::Juntar) && de(&mut r, 2).l >= 1300, "{qual}");
        }
    }
    #[test]
    fn vestir_diz_se_mudou() {
        for (qual, mut r) in os_dois() {
            com(&mut r, 2);
            let outro = [Caixa { x: 1920, ..T }];
            assert!(!r.vestir(V, T, &[], 8.0, 0.5), "{qual}");
            for (vista, tela, outros, vao) in [(Caixa { a: 900, ..V }, T, &[][..], 8.0), (V, Caixa { a: 1200, ..T }, &[], 8.0), (V, T, &outro, 8.0), (V, T, &[], 20.0)] {
                assert!(r.vestir(vista, tela, outros, vao, 0.5) && !r.vestir(vista, tela, outros, vao, 0.5) && r.vista() == vista, "{qual}");
                assert!(r.vestir(V, T, &[], 8.0, 0.5), "{qual}");
            }
        }
    }
}
