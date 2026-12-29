//! O tema tirado do papel de parede. As contas são em OKLCH, onde claridade, força e matiz andam separadas e um passo parece igual em
//! qualquer cor: a claridade de cada papel (fundo, painel, texto) é fixa, e por isso a leitura não depende da imagem; dela só vêm os matizes.
//!
//! - Duas cores: a que ocupa mais vira a base, bem apagada, e a outra o destaque.
//! - Uma cor sobre preto, branco ou cinza: a base fica neutra e a cor é o destaque.
//! - Uma cor só, por toda parte: ela é a base e o destaque é a vizinha dela, para o lado do amarelo, como os tons claros se comportam na luz.
//! - Nenhuma cor: nada é inventado. O destaque é o tom claro, e o contraste faz o trabalho.
//!
//! Só lógica, fora achar a imagem em uso. Sem `unsafe`.
use super::{base::*, imagem, temas::{self, Paleta}, Pixels};
use crate::{registro::Chave, tela::Preferencias};
use std::path::{Path, PathBuf};

/// Claridade, força e matiz em graus.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lch(f32, f32, f32);
fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn de_rgb(r: f32, g: f32, b: f32) -> Lch {
    let (r, g, b) = (linear(r), linear(g), linear(b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let (x, y) = (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
    Lch(0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, x.hypot(y), y.atan2(x).to_degrees().rem_euclid(360.0))
}
/// A cor, com a força que couber na tela sem mudar o matiz nem a claridade.
fn hex(Lch(l, c, h): Lch) -> u32 {
    let em = |c: f32| {
        let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
        let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z, -1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z, -0.004_196_086 * x - 0.703_418_6 * y + 1.707_614_7 * z]
    };
    let cabe = |v: [f32; 3]| v.iter().all(|x| (-0.0005..=1.0005).contains(x));
    let (mut de, mut ate) = (0.0, c);
    if !cabe(em(c)) {
        for _ in 0..16 {
            let m = (de + ate) / 2.0;
            if cabe(em(m)) { de = m } else { ate = m }
        }
        ate = de;
    }
    let [r, g, b] = em(ate).map(|v| if v <= 0.003_130_8 { v.max(0.0) * 12.92 } else { 1.055 * v.min(1.0).powf(1.0 / 2.4) - 0.055 });
    Cor { r, g, b, a: 1.0 }.para_hex()
}
/// Quantos graus de `a` até `b`, pelo lado mais curto.
fn volta(a: f32, b: f32) -> f32 {
    (b - a + 180.0).rem_euclid(360.0) - 180.0
}

/// Um matiz da imagem: que parte dela ele ocupa e com que força.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Matiz {
    graus: f32,
    area: f32,
    forca: f32,
    claro: f32,
}
/// O que a imagem tem de cor: a principal e, se houver outra bem diferente, a segunda.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cena {
    SemCor,
    Uma(Matiz),
    Duas(Matiz, Matiz),
}
const FATIAS: usize = 36;
/// Abaixo desta força o olho vê cinza.
const CINZA: f32 = 0.035;
fn olhar(px: &Pixels) -> Cena {
    // De cada fatia de dez graus: área, força, a direção média e a claridade.
    let mut f = [[0f32; 5]; FATIAS];
    let mut n = 0f32;
    for p in px.dados.chunks_exact(4) {
        n += 1.0;
        let v = |i: usize| p[i] as f32 / 255.0;
        let Lch(l, c, h) = de_rgb(v(2), v(1), v(0));
        // No quase preto e no quase branco o matiz é só ruído da compressão.
        if c < CINZA || !(0.16..0.985).contains(&l) {
            continue;
        }
        let x = &mut f[(h / 10.0) as usize % FATIAS];
        let (s, k) = h.to_radians().sin_cos();
        for (x, v) in x.iter_mut().zip([1.0, c, s * c, k * c, l]) {
            *x += v;
        }
    }
    // Cada matiz junta as fatias vizinhas; o maior é o que pesa mais, em área e força.
    let junto = |i: usize| {
        let mut t = [0f32; 5];
        for d in [FATIAS - 2, FATIAS - 1, 0, 1, 2] {
            (0..5).for_each(|k| t[k] += f[(i + d) % FATIAS][k]);
        }
        Matiz { graus: t[2].atan2(t[3]).to_degrees().rem_euclid(360.0), area: t[0] / n.max(1.0), forca: t[1] / t[0].max(1.0), claro: t[4] / t[0].max(1.0) }
    };
    let peso = |m: &Matiz| m.area * m.forca;
    let maior = |serve: &dyn Fn(&Matiz) -> bool| (0..FATIAS).map(junto).filter(|m| m.area > 0.004 && serve(m)).max_by(|a, b| peso(a).total_cmp(&peso(b)));
    let Some(a) = maior(&|_| true) else { return Cena::SemCor };
    match maior(&|m| volta(a.graus, m.graus).abs() >= 45.0 && peso(m) >= peso(&a) * 0.07) {
        Some(b) => Cena::Duas(a, b),
        None => Cena::Uma(a),
    }
}

fn compor(c: Cena) -> Paleta {
    // O matiz e a força da base, e os do destaque.
    let (base, tom) = match c {
        Cena::SemCor => ((0.0, 0.0), None),
        Cena::Uma(m) if m.area < 0.35 => ((m.graus, 0.006), Some(m)),
        Cena::Uma(m) => {
            let passo = volta(m.graus, 95.0).clamp(-30.0, 30.0);
            ((m.graus, m.forca), Some(Matiz { graus: (m.graus + passo).rem_euclid(360.0), claro: m.claro.max(0.78), ..m }))
        }
        Cena::Duas(a, b) => {
            let (a, b) = if b.area > a.area { (b, a) } else { (a, b) };
            // Pouca área colorida sobre preto ou branco: a base mal se tinge.
            ((a.graus, if a.area < 0.2 { 0.02 } else { a.forca }), Some(b))
        }
    };
    let (h, cb) = (base.0, (base.1 * 0.3).min(0.032));
    let papel = |l: f32, x: f32| hex(Lch(l, cb * x, h));
    let destaque = match tom {
        // Fica tão claro quanto na imagem, até onde ainda se lê sobre ele e ele aparece no fundo. Amarelos só parecem vivos bem claros.
        Some(m) => Lch(m.claro.clamp(0.665 + 0.11 * volta(m.graus, 100.0).to_radians().cos().max(0.0), 0.87), (m.forca * 1.1).clamp(0.09, 0.2), m.graus),
        None => Lch(0.9, 0.0, 0.0),
    };
    // As outras cores servem para distinguir. Inclinam para o destaque e seguem a força dele: parecem da mesma família.
    let forca = tom.map_or(0.06, |_| (destaque.1 * 0.8).clamp(0.07, 0.125));
    let outra = |g: f32| {
        let v = tom.map_or(0.0, |m| volta(g, m.graus));
        let g = g + (v / 2.0).clamp(-12.0, 12.0);
        // Muito perto do destaque, ela fica mais funda, ou mais clara, para não se confundir com ele.
        let perto = tom.is_some_and(|m| volta(g, m.graus).abs() < 24.0);
        hex(Lch(if !perto { 0.78 } else if destaque.0 > 0.76 { 0.69 } else { 0.84 }, forca, g.rem_euclid(360.0)))
    };
    Paleta {
        nome: marca!("Wallpaper"),
        fundo: papel(0.185, 1.0),
        campo: papel(0.26, 1.1),
        ativo: papel(0.33, 1.2),
        borda: papel(0.47, 1.2),
        texto: papel(0.97, 0.25),
        fraco: papel(0.86, 0.45),
        apagado: papel(0.67, 0.7),
        tinta: papel(0.135, 0.8),
        cores: [hex(destaque), outra(22.0), outra(255.0), outra(158.0), outra(302.0), outra(55.0)],
        marinho: hex(Lch(0.33, if tom.is_none() { 0.0 } else { (cb * 2.0).max(0.04) }, h)),
        destaque: 0,
    }
}

/// As cores que combinam com esta imagem.
pub fn de_pixels(px: &Pixels) -> Paleta {
    compor(olhar(px))
}
/// Reduzida antes de olhar: tramas de pontos viram o tom que o olho vê, e a conta leva poucos milésimos. Demora: fora da linha da janela.
pub fn de_arquivo(p: &Path) -> Option<Paleta> {
    imagem::abrir_arquivo(p, Some(160)).ok().map(|p| de_pixels(&p))
}

// A imagem em uso --------------------------------------------------------------------------------------------------------------
enum Fundo {
    Imagem(PathBuf),
    /// Sem imagem, o Windows pinta uma cor só.
    Cor([u8; 3]),
}
/// O Windows guarda uma cópia do que está na tela, mesmo quando as imagens se revezam ou o arquivo original foi apagado.
fn em_uso() -> Option<Fundo> {
    let u = Chave::usuario();
    let nome = u.abrir(r"Control Panel\Desktop").ok().and_then(|k| k.texto("WallPaper")).unwrap_or_default();
    if nome.is_empty() {
        let t = u.abrir(r"Control Panel\Colors").ok()?.texto("Background")?;
        let v: Vec<u8> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        return Some(Fundo::Cor(v.try_into().ok()?));
    }
    let copia = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    [copia, nome.into()].into_iter().find(|p| p.is_file()).map(Fundo::Imagem)
}
/// Muda quando a imagem muda, sem abri-la.
fn marca_de(f: &Fundo) -> String {
    match f {
        Fundo::Cor(c) => format!("1 {c:?}"),
        Fundo::Imagem(p) => {
            let m = p.metadata().ok();
            let quando = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
            format!("1 {} {} {quando}", p.display(), m.map_or(0, |m| m.len()))
        }
    }
}
/// Confere se a imagem mudou e, nesse caso, guarda as cores novas para todos os programas. Devolve se mudaram. Lê o disco.
pub fn conferir() -> bool {
    let (Some(k), Some(f)) = (Preferencias::abrir("Aparencia"), em_uso()) else { return false };
    let marca = marca_de(&f);
    if k.texto("ParedeDe").as_ref() == Some(&marca) && k.texto("Parede").is_some_and(|t| de_texto(&t).is_some()) {
        return false;
    }
    let p = match f {
        Fundo::Imagem(p) => de_arquivo(&p),
        Fundo::Cor([r, g, b]) => Some(de_pixels(&Pixels { l: 1, a: 1, dados: vec![b, g, r, 255] })),
    };
    let Some(p) = p else { return false };
    k.gravar_texto("Parede", &para_texto(&p));
    k.gravar_texto("ParedeDe", &marca);
    true
}
/// Confere em outra linha de execução e, se mudou, avisa os programas abertos.
pub fn acompanhar() {
    std::thread::spawn(|| {
        // O aviso do Windows pode chegar antes de a cópia da imagem estar pronta.
        std::thread::sleep(std::time::Duration::from_millis(400));
        if conferir() {
            super::janela::avisar_aparencia();
        }
    });
}
/// Põe em uso as cores guardadas da última vez.
pub(super) fn ler(k: &Preferencias) {
    if let Some(p) = k.texto("Parede").and_then(|t| de_texto(&t)) {
        temas::por_parede(p);
    }
}
fn para_texto(p: &Paleta) -> String {
    let v = [p.fundo, p.campo, p.ativo, p.borda, p.texto, p.fraco, p.apagado, p.tinta, p.marinho];
    v.iter().chain(&p.cores).map(|x| format!("{x:06x}")).collect::<Vec<_>>().join(" ")
}
fn de_texto(t: &str) -> Option<Paleta> {
    let v: Vec<u32> = t.split(' ').map(|x| u32::from_str_radix(x, 16).ok().filter(|x| *x <= 0xffffff)).collect::<Option<_>>()?;
    let [fundo, campo, ativo, borda, texto, fraco, apagado, tinta, marinho, ref c @ ..] = v[..] else { return None };
    Some(Paleta { nome: marca!("Wallpaper"), fundo, campo, ativo, borda, texto, fraco, apagado, tinta, marinho, cores: c.try_into().ok()?, destaque: 0 })
}
/// Enquanto nenhuma imagem foi olhada.
pub(super) fn neutra() -> Paleta {
    compor(Cena::SemCor)
}

#[cfg(test)]
pub(super) mod testes {
    use super::*;
    /// Uma imagem com estas cores, cada uma na sua parte de cem.
    fn quadro(l: &[(u32, usize)]) -> Pixels {
        let dados = l.iter().flat_map(|(c, n)| std::iter::repeat_n([*c as u8, (*c >> 8) as u8, (*c >> 16) as u8, 255], *n * 10)).flatten().collect();
        Pixels { l: 100, a: 10, dados }
    }
    fn lch(x: u32) -> Lch {
        let c = Cor::hex(x);
        de_rgb(c.r, c.g, c.b)
    }
    fn perto(a: f32, b: f32, max: f32) -> bool {
        volta(a, b).abs() <= max
    }
    /// Tudo o que uma imagem pode dar: usado também para conferir a leitura em `temas`.
    pub fn varias() -> Vec<Paleta> {
        let mut v = vec![neutra()];
        for g in (0..360).step_by(15) {
            for forca in [0.04, 0.12, 0.3] {
                let m = |g: f32, area: f32| Matiz { graus: g, area, forca, claro: if g % 45.0 < 20.0 { 0.45 } else { 0.9 } };
                let g = g as f32;
                v.extend([Cena::Uma(m(g, 0.05)), Cena::Uma(m(g, 0.9)), Cena::Duas(m(g, 0.6), m((g + 90.0) % 360.0, 0.2)), Cena::Duas(m(g, 0.5), m((g + 180.0) % 360.0, 0.5))].map(compor));
            }
        }
        v
    }
    #[test]
    fn vai_e_volta() {
        for x in [0x000000, 0xffffff, 0x808080, 0xff0000, 0x00ff00, 0x0000ff, 0xffd21f, 0x1b2a6b] {
            let (a, b) = (Cor::hex(x), Cor::hex(hex(lch(x))));
            assert!((a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 0.02, "{x:06x}");
        }
        // Não cabe na tela: perde força, e o matiz fica.
        let Lch(l, _, h) = lch(hex(Lch(0.8, 0.4, 260.0)));
        assert!((l - 0.8).abs() < 0.01 && perto(h, 260.0, 3.0));
    }
    #[test]
    fn preto_e_branco_nao_inventa_cor() {
        let p = de_pixels(&quadro(&[(0x000000, 70), (0xffffff, 30)]));
        for x in [p.fundo, p.campo, p.ativo, p.borda, p.texto, p.cores[0], p.marinho] {
            assert!(lch(x).1 < 0.003, "{x:06x}");
        }
        assert!(lch(p.cores[0]).0 > 0.85);
    }
    #[test]
    fn duas_cores_dividem_os_papeis() {
        // Azul em três quartos, laranja no resto: base azulada e destaque laranja.
        let (azul, laranja) = (0x1d3f8f, 0xf08a24);
        let p = de_pixels(&quadro(&[(azul, 75), (laranja, 25)]));
        assert!(perto(lch(p.fundo).2, lch(azul).2, 14.0) && perto(lch(p.cores[0]).2, lch(laranja).2, 8.0));
        // Trocadas as áreas, trocam os papéis.
        let p = de_pixels(&quadro(&[(azul, 25), (laranja, 75)]));
        assert!(perto(lch(p.fundo).2, lch(laranja).2, 14.0) && perto(lch(p.cores[0]).2, lch(azul).2, 8.0));
    }
    #[test]
    fn uma_cor_sobre_preto_e_o_destaque() {
        let p = de_pixels(&quadro(&[(0x050505, 95), (0xd0202c, 5)]));
        assert!(lch(p.fundo).1 < 0.01 && perto(lch(p.cores[0]).2, lch(0xd0202c).2, 8.0));
        // Continua vermelho, sem virar rosa.
        assert!(lch(p.cores[0]).0 < 0.72 && lch(p.cores[0]).1 > 0.15);
    }
    #[test]
    fn uma_cor_so_pede_a_vizinha() {
        let verde = 0x2f7d4f;
        let p = de_pixels(&quadro(&[(verde, 60), (0x245f3c, 40)]));
        let g = volta(lch(verde).2, lch(p.cores[0]).2);
        assert!(perto(lch(p.fundo).2, lch(verde).2, 14.0) && (-34.0..-20.0).contains(&g), "{g}");
    }
    #[test]
    fn guarda_e_le() {
        for p in varias() {
            let q = de_texto(&para_texto(&p)).unwrap();
            assert_eq!(para_texto(&q), para_texto(&p));
        }
        for ruim in ["", "zz", "112233 445566", "1000000"] {
            assert!(de_texto(ruim).is_none());
        }
    }
}
