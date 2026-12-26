//! O que um jeito de arrumar janelas precisa saber fazer. São dois: `rolar` (colunas numa faixa que rola) e `ladrilho` (a tela
//! dividida entre todas). Os dois são só conta; quem mexe nas janelas é `mover`.
use super::rolar::{Caixa, Rolar};
use winshell::atalhos::Fixo;

pub trait Arranjo {
    /// Tela sem a barra, tela inteira, espaço entre as janelas e largura das novas. Devolve se algo mudou.
    fn vestir(&mut self, vista: Caixa, tela: Caixa, vao: f32, largura: f32) -> bool;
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
    fn vestir(&mut self, vista: Caixa, tela: Caixa, vao: f32, largura: f32) -> bool {
        let mudou = (self.vista, self.tela, self.vao, self.largura) != (vista, tela.a, vao, largura);
        (self.vista, self.tela, self.vao, self.largura) = (vista, tela.a, vao, largura);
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
