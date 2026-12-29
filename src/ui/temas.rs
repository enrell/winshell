//! Temas prontos. Os programas continuam pedindo as cores do winshell (`AZUL`, `CORAL`, o fundo de sempre); no instante de pintar,
//! cada uma vira a cor de mesmo papel do tema escolhido. Assim nenhuma tela sabe que há temas, e a troca vale na hora.
//! Só lógica, sem `unsafe`. O tema é de cada linha de execução: um teste não mexe na cor do outro.
use super::base::*;
use std::{
    cell::{Cell, RefCell},
    sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc, LazyLock, RwLock},
};

#[derive(Clone, Copy, Debug)]
pub struct Paleta {
    pub nome: &'static str,
    /// Fundo da janela, campos e painéis, item ativo e contorno.
    pub fundo: u32,
    pub campo: u32,
    pub ativo: u32,
    pub borda: u32,
    pub texto: u32,
    pub fraco: u32,
    pub apagado: u32,
    /// Quase preto do tema, para escrever sobre as cores.
    pub tinta: u32,
    /// Amarelo, coral, azul, verde, violeta e laranja.
    pub cores: [u32; 6],
    /// Azul escuro das ilustrações.
    pub marinho: u32,
    /// Qual das seis é o destaque natural do tema.
    pub destaque: usize,
}
#[allow(clippy::too_many_arguments)]
const fn p(nome: &'static str, [fundo, campo, ativo, borda]: [u32; 4], [texto, fraco, apagado, tinta]: [u32; 4], cores: [u32; 6], marinho: u32, destaque: usize) -> Paleta {
    Paleta { nome, fundo, campo, ativo, borda, texto, fraco, apagado, tinta, cores, marinho, destaque }
}
/// O número de cada um fica gravado nas preferências: os novos entram no fim. Os nomes são próprios e não se traduzem.
pub static TEMAS: [Paleta; 16] = [
    p("winshell", [0x131318, 0x24242c, 0x33333e, 0x55555f], [0xffffff, 0xcdcdd8, 0x8c8c9a, 0x0c0c0f], [0xffd21f, 0xff5a5f, 0x4c8dff, 0x2ee59d, 0xa97bff, 0xff8f2b], 0x1b2a6b, 0),
    p("Catppuccin Mocha", [0x1e1e2e, 0x313244, 0x45475a, 0x6c7086], [0xcdd6f4, 0xbac2de, 0x9399b2, 0x11111b], [0xf9e2af, 0xf38ba8, 0x89b4fa, 0xa6e3a1, 0xcba6f7, 0xfab387], 0x2b3a67, 4),
    p("Catppuccin Macchiato", [0x24273a, 0x363a4f, 0x494d64, 0x6e738d], [0xcad3f5, 0xb8c0e0, 0x939ab7, 0x181926], [0xeed49f, 0xed8796, 0x8aadf4, 0xa6da95, 0xc6a0f6, 0xf5a97f], 0x2f3d6b, 2),
    p("Tokyo Night", [0x1a1b26, 0x292e42, 0x3b4261, 0x565f89], [0xc0caf5, 0xa9b1d6, 0x8089b3, 0x0f0f14], [0xe0af68, 0xf7768e, 0x7aa2f7, 0x9ece6a, 0xbb9af7, 0xff9e64], 0x283457, 2),
    p("Gruvbox", [0x282828, 0x3c3836, 0x504945, 0x7c6f64], [0xfbf1c7, 0xd5c4a1, 0xa89984, 0x1d2021], [0xfabd2f, 0xfb4934, 0x83a598, 0xb8bb26, 0xd3869b, 0xfe8019], 0x2f4a4f, 5),
    p("Nord", [0x2e3440, 0x3b4252, 0x4c566a, 0x677691], [0xeceff4, 0xd8dee9, 0x9aa5ba, 0x242933], [0xebcb8b, 0xd57780, 0x88c0d0, 0xa3be8c, 0xb48ead, 0xd08770], 0x3b5578, 2),
    p("Dracula", [0x282a36, 0x3a3d4f, 0x4a4e69, 0x6272a4], [0xf8f8f2, 0xd6d6e3, 0x9aa3c7, 0x191a21], [0xf1fa8c, 0xff6e6e, 0x8be9fd, 0x50fa7b, 0xbd93f9, 0xffb86c], 0x3b3f73, 4),
    p("Rosé Pine", [0x191724, 0x26233a, 0x403d52, 0x6e6a86], [0xe0def4, 0xc4c0dc, 0x908caa, 0x12101b], [0xf6c177, 0xeb6f92, 0x9ccfd8, 0x7fc8a9, 0xc4a7e7, 0xebbcba], 0x31506b, 5),
    p("Everforest", [0x2d353b, 0x3d484d, 0x4f585e, 0x7a8478], [0xe6dcc0, 0xd3c6aa, 0x9da9a0, 0x1e2326], [0xdbbc7f, 0xe67e80, 0x7fbbb3, 0xa7c080, 0xd699b6, 0xe69875], 0x3a515d, 3),
    p("Kanagawa", [0x1f1f28, 0x2a2a37, 0x363646, 0x54546d], [0xdcd7ba, 0xc8c093, 0x938aa9, 0x16161d], [0xe6c384, 0xe46876, 0x7e9cd8, 0x98bb6c, 0x957fb8, 0xffa066], 0x223249, 2),
    p("Synthwave '84", [0x241b2f, 0x34294f, 0x463465, 0x6d5a99], [0xffffff, 0xd9cdf0, 0xa58fd0, 0x120c1c], [0xfede5d, 0xfe4450, 0x36f9f6, 0x72f1b8, 0xff7edb, 0xff8b39], 0x2a2a6b, 4),
    p("One Dark", [0x282c34, 0x353b45, 0x434a57, 0x636d83], [0xe6e9ef, 0xc3c8d2, 0x969daa, 0x1b1e23], [0xe5c07b, 0xe06c75, 0x61afef, 0x98c379, 0xc678dd, 0xd19a66], 0x2c4260, 2),
    p("Ayu Dark", [0x0d1017, 0x1b212c, 0x2a3240, 0x4b5668], [0xe6e1cf, 0xc3c0b3, 0x8a919c, 0x07090d], [0xffb454, 0xf07178, 0x59c2ff, 0xaad94c, 0xd2a6ff, 0xff8f40], 0x13344f, 0),
    p("Solarized Dark", [0x002b36, 0x0a3f4c, 0x15505f, 0x3f7280], [0xfdf6e3, 0xc9d1c8, 0x93a1a1, 0x001e26], [0xd9a514, 0xea5c58, 0x46a5e6, 0xa4b71a, 0x8f94e0, 0xe5703a], 0x0f4b75, 2),
    p("Monokai", [0x272822, 0x3a3b33, 0x4d4e44, 0x75715e], [0xf8f8f2, 0xd8d8c8, 0xa6a28c, 0x1a1b16], [0xe6db74, 0xf92672, 0x66d9ef, 0xa6e22e, 0xae81ff, 0xfd971f], 0x2d4a55, 3),
    p("Matte Black", [0x121212, 0x1f1f1f, 0x303030, 0x505050], [0xf2f2f2, 0xbebebe, 0x8a8a8d, 0x0a0a0a], [0xffc107, 0xd35f5f, 0x8fa9c4, 0x9dbf8f, 0xb8a1c9, 0xf59e0b], 0x2a3442, 5),
];

/// O tema que segue o papel de parede (veja `parede`). Bem longe dos números dos prontos, que crescem.
pub const PAREDE: usize = 1000;
/// As cores de um tema, pronto ou do papel de parede.
pub fn paleta(tema: usize) -> Paleta {
    if tema == PAREDE { VIVA.read().map_or_else(|_| super::parede::neutra(), |v| v.0) } else { TEMAS[valido(tema)] }
}
/// Um número guardado por outra versão pode não existir aqui.
pub fn valido(tema: usize) -> usize {
    if tema == PAREDE || tema < TEMAS.len() { tema } else { 0 }
}

fn c(x: u32) -> Cor {
    Cor::hex(x)
}
impl Paleta {
    /// O destaque natural, dito pela cor do winshell que faz o mesmo papel: é o que fica gravado, e por isso segue o tema.
    pub fn destaque(&self) -> Cor {
        PALETA[self.destaque].1
    }
    /// De cada cor do winshell para a deste tema, das mais pedidas para as menos.
    fn trocas(&self) -> Vec<(Cor, Cor)> {
        let (fundo, campo, ativo, borda) = (c(self.fundo), c(self.campo), c(self.ativo), c(self.borda));
        let (texto, fraco, apagado, tinta) = (c(self.texto), c(self.fraco), c(self.apagado), c(self.tinta));
        let [amarelo, coral, azul, verde, violeta, laranja] = self.cores.map(c);
        let escura = |x: Cor, t: f32| x.mescla(tinta, t);
        let clara = |x: Cor, t: f32| x.mescla(texto, t);
        // Avisos de erro são escritos sobre qualquer fundo: clareia até ler bem.
        let mut erro = clara(coral, 0.25);
        while erro.razao(ativo) < 4.6 && erro != texto {
            let mais = erro.mescla(texto, 0.12);
            if mais.razao(texto) < 1.05 {
                break;
            }
            erro = mais;
        }
        vec![
            (BRANCO, texto),
            (TINTA, tinta),
            (c(0x131318), fundo),
            (c(0x24242c), campo),
            (c(0x2a2a33), campo.mescla(ativo, 0.4)),
            (c(0x33333e), ativo),
            (c(0x55555f), borda),
            (c(0xcdcdd8), fraco),
            (c(0x8c8c9a), apagado),
            (AMARELO, amarelo),
            (CORAL, coral),
            (AZUL, azul),
            (VERDE, verde),
            (VIOLETA, violeta),
            (LARANJA, laranja),
            (MARINHO, c(self.marinho)),
            (c(0x3a3a46), ativo.mescla(borda, 0.2)),
            (c(0x4a4a55), ativo.mescla(borda, 0.7)),
            (c(0x4a4a58), ativo.mescla(borda, 0.7)),
            (c(0x46464f), ativo.mescla(borda, 0.5)),
            (c(0x3a3a42), ativo.mescla(borda, 0.2)),
            (c(0x62626e), borda.mescla(apagado, 0.25)),
            (c(0x77778a), borda.mescla(apagado, 0.6)),
            (c(0x1c1c22), fundo.mescla(campo, 0.5)),
            (c(0x0e0e14), fundo.mescla(tinta, 0.5)),
            (c(0xff8a8e), erro),
            (c(0xd6ac00), escura(amarelo, 0.17)),
            (c(0xc79a00), escura(amarelo, 0.23)),
            (c(0xe0b400), escura(amarelo, 0.13)),
            (c(0xcc3338), escura(coral, 0.24)),
            (c(0xb92a30), escura(coral, 0.32)),
            (c(0xb3161c), escura(coral, 0.42)),
            (c(0x1fb87b), escura(verde, 0.22)),
            (c(0x17a56c), escura(verde, 0.28)),
            (c(0x2b62c4), escura(azul, 0.27)),
            (c(0x7646d6), escura(violeta, 0.26)),
            (c(0xcc6405), escura(laranja, 0.24)),
            (c(0xb4b4c0), escura(texto, 0.28)),
            (c(0x9df3cd), clara(verde, 0.5)),
            (c(0xbcd4ff), clara(azul, 0.6)),
            (c(0xdfe4ff), texto.mescla(azul, 0.12)),
            (c(0xf4f4f8), texto),
            (c(0xe4e4ea), texto.mescla(tinta, 0.1)),
            (c(0xc9c9d6), fraco),
            // Só dos Ajustes, para as páginas não repetirem cor.
            (c(0x7fdcff), clara(azul, 0.4)),
            (c(0x5ee0c0), verde.mescla(azul, 0.4)),
            (c(0xff9ad5), coral.mescla(violeta, 0.5)),
        ]
    }
}

static TROCAS: LazyLock<Vec<Vec<(Cor, Cor)>>> = LazyLock::new(|| TEMAS.iter().map(Paleta::trocas).collect());
type Viva = (Paleta, Arc<Vec<(Cor, Cor)>>);
/// As do papel de parede, trocadas com o programa aberto.
static VIVA: LazyLock<RwLock<Viva>> = LazyLock::new(|| RwLock::new(viva(super::parede::neutra())));
static VEZ: AtomicU32 = AtomicU32::new(1);
fn viva(p: Paleta) -> Viva {
    let mut t = p.trocas();
    // Uma cor já trocada passa de novo pelo pincel. Se calhasse de ser uma do winshell, viraria outra: um tom ao lado resolve.
    let origens: Vec<Cor> = t.iter().map(|x| x.0).collect();
    for (_, para) in &mut t {
        while origens.iter().any(|o| o.para_hex() == para.para_hex()) {
            *para = c(para.para_hex() ^ 1);
            if origens.iter().any(|o| o.para_hex() == para.para_hex()) {
                *para = c(para.para_hex() ^ 2);
            }
        }
    }
    (p, Arc::new(t))
}
/// Troca as cores do tema do papel de parede em todo o programa.
pub(super) fn por_parede(p: Paleta) {
    let v = viva(p);
    if let Ok(mut a) = VIVA.write() {
        if a.1 != v.1 {
            *a = v;
            VEZ.fetch_add(1, Relaxed);
        }
    }
}
thread_local! {
    static ATUAL: Cell<usize> = const { Cell::new(0) };
    /// As do papel de parede como estavam no último `usar`: um quadro não muda de cor no meio.
    static DAQUI: RefCell<(u32, Arc<Vec<(Cor, Cor)>>)> = RefCell::default();
}

/// Vale para tudo o que esta linha de execução pintar daqui em diante.
pub fn usar(tema: usize) {
    let tema = valido(tema);
    ATUAL.with(|a| a.set(tema));
    if tema == PAREDE {
        DAQUI.with_borrow_mut(|d| {
            let vez = VEZ.load(Relaxed);
            if d.0 != vez {
                if let Ok(v) = VIVA.read() {
                    *d = (vez, v.1.clone());
                }
            }
        });
    }
}
pub fn atual() -> usize {
    ATUAL.with(Cell::get)
}
/// A cor que `x` é no tema em uso. As que não são do winshell (uma foto, um tom que você escolheu) ficam como estão.
pub(super) fn trocar(x: Cor) -> Cor {
    let t = atual();
    if t == 0 {
        return x;
    }
    if t == PAREDE { DAQUI.with_borrow(|d| trocar_por(&d.1, x)) } else { trocar_em(t, x) }
}
fn trocar_em(t: usize, x: Cor) -> Cor {
    trocar_por(&TROCAS[t], x)
}
fn trocar_por(l: &[(Cor, Cor)], x: Cor) -> Cor {
    l.iter().find(|(de, _)| de.r == x.r && de.g == x.g && de.b == x.b).map_or(x, |(_, para)| para.alfa(x.a))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_original_nao_muda() {
        for (n, x) in PALETA {
            assert_eq!(trocar(x), x, "{n}");
        }
        assert_eq!(TEMAS[0].destaque(), AMARELO);
        // A tabela do original leva cada cor principal a ela mesma: prova que os papéis estão certos.
        for (de, para) in &TROCAS[0][..16] {
            if *de != c(0x2a2a33) {
                assert_eq!(de, para);
            }
        }
    }
    #[test]
    fn da_para_ler_em_todos() {
        let ruins = std::cell::RefCell::new(Vec::new());
        // Os prontos e tudo o que um papel de parede pode dar.
        for (t, l) in TEMAS.iter().map(|t| (*t, Arc::new(t.trocas()))).chain(super::super::parede::testes::varias().into_iter().map(viva)) {
            let x = |v: u32| trocar_por(&l, c(v));
            let k = |a: Cor, b: Cor, min: f32, o: &str| {
                if a.razao(b) < min {
                    ruins.borrow_mut().push(format!("{}: {o} {:.2} < {min}", t.nome, a.razao(b)));
                }
            };
            for f in [0x131318, 0x24242c, 0x2a2a33] {
                k(x(0xffffff), x(f), 5.5, "texto");
                k(x(0xcdcdd8), x(f), 4.5, "fraco");
                k(x(0xff8a8e), x(f), 4.5, "erro");
                k(x(0x8c8c9a), x(f), 3.0, "apagado");
            }
            k(x(0xffffff), x(0x33333e), 4.5, "texto no ativo");
            k(x(0x55555f), x(0x131318), 1.7, "contorno");
            for (n, p) in PALETA {
                let p = trocar_por(&l, p);
                k(p, x(0x131318), 3.0, n);
                k(p, x(0x0c0c0f), 4.5, n);
            }
        }
        assert!(ruins.borrow().is_empty(), "{:#?}", ruins.borrow());
    }
    #[test]
    fn cada_troca_acontece_uma_vez_so() {
        // Uma cor já trocada passa de novo pelo pincel: se fosse igual a uma do winshell, viraria outra.
        for t in 1..TEMAS.len() {
            for (_, para) in &TROCAS[t] {
                assert_eq!(trocar_em(t, *para), *para, "{} {:06x}", TEMAS[t].nome, para.para_hex());
            }
        }
        for p in super::super::parede::testes::varias() {
            let l = viva(p).1;
            for (_, para) in l.iter() {
                assert_eq!(trocar_por(&l, *para), *para, "{:06x}", para.para_hex());
            }
        }
    }
    #[test]
    fn segue_a_transparencia_e_deixa_o_resto() {
        usar(1);
        assert_eq!(trocar(AZUL.alfa(0.3)), c(0x89b4fa).alfa(0.3));
        assert_eq!(trocar(c(0x123456)), c(0x123456));
        assert_eq!(trocar(AZUL.fixa()).para_hex(), 0x4c8dff);
        usar(999);
        assert_eq!(atual(), 0);
    }
}
