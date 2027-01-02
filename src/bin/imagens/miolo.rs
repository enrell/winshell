//! O que se lê e se muda direto nos bytes de um JPEG ou de um PNG, sem decodificar: se está inteiro, o que vem depois do fim, se é animado, a
//! marca de posição e as informações da câmera. Só contas, sem `unsafe`.

const JPEG: &[u8] = &[0xFF, 0xD8];
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const EXIF: &[u8] = b"Exif\0\0";

/// O arquivo chega até o fim. Nestes dois formatos o decodificador do Windows pinta o que falta e não avisa; nos outros, ele mesmo reclama.
pub fn inteiro(b: &[u8]) -> bool {
    if b.starts_with(JPEG) { fim_do_jpeg(b).is_some() } else if b.starts_with(PNG) { pedacos(b).any(|(n, _)| n == b"IEND") } else { true }
}
/// O que vem depois da imagem em um JPEG: o vídeo das fotos com movimento, mapas de HDR e de profundidade, recados da câmera.
pub fn resto_do_jpeg(b: &[u8]) -> &[u8] { fim_do_jpeg(b).map_or(&[], |i| &b[i..]) }

/// Os segmentos de um JPEG até o fim da imagem: o marcador, onde o conteúdo começa e onde acaba. O último é o fim da imagem (D9), se ela chegar
/// até lá.
fn segmentos(b: &[u8]) -> impl Iterator<Item = (u8, usize, usize)> + '_ {
    let mut i = if b.starts_with(JPEG) { 2 } else { b.len() };
    std::iter::from_fn(move || loop {
        i += b.get(i..)?.iter().position(|x| *x == 0xFF)? + 1;
        let m = *b.get(i)?;
        i += 1;
        match m {
            0xD9 => { let fim = i; i = b.len(); return Some((m, fim, fim)); }
            // Dentro dos dados, FF 00 e os reinícios (D0 a D7) não contam.
            0x00 | 0x01 | 0xD0..=0xD8 => {}
            // Um FF a mais é só enchimento.
            0xFF => i -= 1,
            _ => {
                let t = u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize;
                let (de, ate) = (i + 2, i + t.max(2));
                i = ate;
                return b.get(de..ate).map(|_| (m, de, ate));
            }
        }
    })
}
/// Onde a imagem acaba. Percorre os segmentos em vez de olhar os últimos bytes: celulares guardam outras coisas depois dela.
fn fim_do_jpeg(b: &[u8]) -> Option<usize> { segmentos(b).find(|s| s.0 == 0xD9).map(|s| s.1) }
/// Os que vêm antes dos dados da imagem, ou nada se ela não chegar a começar.
fn cabecalho(b: &[u8]) -> Option<Vec<(u8, usize, usize)>> {
    let mut v = vec![];
    for s in segmentos(b) { if s.0 == 0xDA { return Some(v); } v.push(s); }
    None
}
/// O cabeçalho JFIF, se houver, precisa continuar sendo o primeiro: o que entra vai depois dele.
fn depois_do_jfif(s: &[(u8, usize, usize)]) -> usize { s.first().filter(|s| s.0 == 0xE0).map_or(2, |s| s.2) }

/// Nome e conteúdo de cada pedaço de um PNG, até o primeiro que não cabe no arquivo.
fn pedacos(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut i = PNG.len();
    std::iter::from_fn(move || {
        let t = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        let (nome, dados) = (b.get(i + 4..i + 8)?, b.get(i + 8..(i + 8).checked_add(t)?)?);
        // Os quatro bytes depois do conteúdo só servem para conferir.
        i += 12 + t;
        Some((nome, dados))
    })
}
/// PNG com mais de um quadro. O Windows só lê o primeiro e não conta os outros.
pub fn png_animado(b: &[u8]) -> bool { b.starts_with(PNG) && pedacos(b).take_while(|(n, _)| *n != b"IDAT").any(|(n, _)| n == b"acTL") }

/// O mesmo JPEG com outra marca de posição (1 a 8). O resto continua igual, byte por byte, até o que vem depois do fim da imagem.
/// `None` se o EXIF que já está nele não deixar.
pub fn com_posicao(b: &[u8], posicao: u16) -> Option<Vec<u8>> {
    let s = cabecalho(b)?;
    if let Some((_, de, ate)) = s.iter().find(|s| s.0 == 0xE1 && b[s.1..s.2].starts_with(EXIF)) { return no_exif(b, *de, *ate, posicao); }
    // Não há EXIF: entra um só com a posição.
    let comeco = depois_do_jfif(&s);
    let mut v = Vec::with_capacity(b.len() + 36);
    v.extend_from_slice(&b[..comeco]);
    v.extend_from_slice(b"\xFF\xE1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01");
    v.extend(Ordem(true).posicao(posicao));
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&b[comeco..]);
    Some(v)
}
/// O jeito de guardar números em um EXIF: com o byte mais alto primeiro (MM) ou por último (II).
#[derive(Clone, Copy)]
struct Ordem(bool);
impl Ordem {
    fn de(x: &[u8]) -> Option<Ordem> { match x.get(..4)? { b"MM\0*" => Some(Ordem(true)), b"II*\0" => Some(Ordem(false)), _ => None } }
    fn n16(self, x: &[u8], i: usize) -> Option<u16> {
        let v = x.get(i..i + 2)?.try_into().ok()?;
        Some(if self.0 { u16::from_be_bytes(v) } else { u16::from_le_bytes(v) })
    }
    fn n32(self, x: &[u8], i: usize) -> Option<usize> {
        let v = x.get(i..i + 4)?.try_into().ok()?;
        Some(if self.0 { u32::from_be_bytes(v) } else { u32::from_le_bytes(v) } as usize)
    }
    fn b16(self, n: u16) -> [u8; 2] { if self.0 { n.to_be_bytes() } else { n.to_le_bytes() } }
    fn b32(self, n: u32) -> [u8; 4] { if self.0 { n.to_be_bytes() } else { n.to_le_bytes() } }
    /// A marca 274, da posição.
    fn posicao(self, p: u16) -> [u8; 12] {
        let mut c = [0; 12];
        for (i, v) in [(0, 274), (2, 3), (8, p)] { c[i..i + 2].copy_from_slice(&self.b16(v)); }
        c[4..8].copy_from_slice(&self.b32(1));
        c
    }
    /// Onde está cada campo do índice que começa em `i`, e o endereço que vem depois do último. Cada campo tem 12 bytes.
    fn indice(self, x: &[u8], i: usize) -> Option<(impl Iterator<Item = usize> + Clone, usize)> {
        let fim = i + 2 + self.n16(x, i)? as usize * 12;
        x.get(fim..fim + 4).map(|_| ((i + 2..fim).step_by(12), fim))
    }
}
/// O segmento do EXIF tem o conteúdo de `de` até `ate`.
fn no_exif(b: &[u8], de: usize, ate: usize, posicao: u16) -> Option<Vec<u8>> {
    // Todos os endereços lá dentro contam a partir deste ponto.
    let base = de + EXIF.len();
    let x = &b[base..ate];
    let o = Ordem::de(x)?;
    let i = o.n32(x, 4)?;
    let (mut campos, fim) = o.indice(x, i)?;
    if let Some(c) = campos.clone().find(|c| o.n16(x, *c) == Some(274)) {
        let mut v = b.to_vec();
        v[base + c..base + c + 12].copy_from_slice(&o.posicao(posicao));
        return Some(v);
    }
    // Não há lugar para a marca: o índice é refeito no fim do EXIF, com ela dentro. Nada sai de onde está, e os outros endereços continuam valendo.
    let c = campos.find(|c| o.n16(x, *c) > Some(274)).unwrap_or(fim);
    let novo = x.len().next_multiple_of(2);
    let conta = o.b16(o.n16(x, i)? + 1);
    let indice = [&conta, &x[i + 2..c], &o.posicao(posicao), &x[c..fim + 4]].concat();
    let mut v = Vec::with_capacity(b.len() + indice.len() + 1);
    v.extend_from_slice(&b[..ate]);
    v[de - 2..de].copy_from_slice(&u16::try_from(2 + EXIF.len() + novo + indice.len()).ok()?.to_be_bytes());
    v[base + 4..base + 8].copy_from_slice(&o.b32(novo as u32));
    v.resize(base + novo, 0);
    v.extend(indice);
    v.extend_from_slice(&b[ate..]);
    Some(v)
}

/// O JPEG refeito com as informações que vinham no original, byte por byte como estavam: câmera, data, lugar, legendas, recados do fabricante. Ficam
/// de fora as que só valiam para a imagem antiga. `None` se os bytes não forem de dois JPEGs.
pub fn com_informacoes(novo: &[u8], original: &[u8], medida: (u32, u32)) -> Option<Vec<u8>> {
    let comeco = depois_do_jfif(&cabecalho(novo)?);
    let mut v = novo[..comeco].to_vec();
    for (m, de, ate) in cabecalho(original)? {
        let s = &original[de..ate];
        // O perfil de cor e o jeito de guardar as cores (JFIF e Adobe) o arquivo novo já tem. O índice das outras imagens e o mapa de HDR foram
        // feitos para a imagem antiga: aplicados na nova, deixariam manchas.
        let da_antiga = [&b"ICC_PROFILE\0"[..], b"MPF\0", b"urn:iso:std:iso:ts:21496"].iter().any(|n| s.starts_with(n));
        if !matches!(m, 0xE1..=0xED | 0xEF | 0xFE) || m == 0xE2 && da_antiga { continue; }
        let i = v.len() + 4;
        v.extend_from_slice(&original[de - 4..ate]);
        if s.starts_with(EXIF) { atualizar_exif(&mut v[i + EXIF.len()..], medida); }
        if s.starts_with(b"http://ns.adobe.com/xap/") { for n in ["tiff:Orientation", "hdrgm:Version"] { apagar_do_xmp(&mut v[i..], n); } }
    }
    v.extend_from_slice(&novo[comeco..]);
    Some(v)
}
/// Acerta a posição, que já foi aplicada, e a medida, e apaga a miniatura, que mostraria a foto antiga. Muda tudo no lugar: os recados do fabricante
/// guardam endereços, e nada pode andar.
fn atualizar_exif(x: &mut [u8], (l, a): (u32, u32)) -> Option<()> {
    let o = Ordem::de(x)?;
    let (campos, fim) = o.indice(x, o.n32(x, 4)?)?;
    let mut todos: Vec<usize> = campos.collect();
    let fotografia = todos.iter().find(|c| o.n16(x, **c) == Some(34665)).and_then(|c| o.n32(x, c + 8));
    if let Some((c, _)) = fotografia.and_then(|i| o.indice(x, i)) { todos.extend(c); }
    for c in todos {
        let n = match o.n16(x, c)? { 274 => 1, 256 | 40962 => l, 257 | 40963 => a, _ => continue };
        // O número ocupa dois ou quatro bytes, conforme o tipo do campo.
        match o.n16(x, c + 2)? { 3 => x[c + 8..c + 10].copy_from_slice(&o.b16(n as u16)), 4 => x[c + 8..c + 12].copy_from_slice(&o.b32(n)), _ => {} }
    }
    let mini = o.n32(x, fim)?;
    x[fim..fim + 4].fill(0);
    let campos: Vec<usize> = o.indice(x, mini).filter(|_| mini > 0)?.0.collect();
    let valor = |x: &[u8], n: u16| campos.iter().find(|c| o.n16(x, **c) == Some(n)).and_then(|c| o.n32(x, c + 8));
    // Em JPEG ou sem compressão: onde ela começa e quantos bytes tem.
    for (onde, quanto) in [(513, 514), (273, 279)] {
        if let (Some(i), Some(n)) = (valor(x, onde), valor(x, quanto)) { if let Some(m) = x.get_mut(i..i + n) { m.fill(0); } }
    }
    Some(())
}
/// Troca por espaços um campo do XMP, escrito como atributo ou como elemento. O texto continua do mesmo tamanho.
fn apagar_do_xmp(x: &mut [u8], nome: &str) {
    let achar = |x: &[u8], t: &str, de: usize| x.get(de..)?.windows(t.len()).position(|j| j == t.as_bytes()).map(|i| de + i);
    for (abre, fecha) in [(format!("{nome}=\""), "\"".into()), (format!("{nome}='"), "'".into()), (format!("<{nome}>"), format!("</{nome}>"))] {
        while let Some(de) = achar(x, &abre, 0) {
            let Some(ate) = achar(x, &fecha, de + abre.len()) else { break };
            x[de..ate + fecha.len()].fill(b' ');
        }
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;
    fn conferencia(b: &[u8]) -> u32 {
        !b.iter().fold(!0u32, |c, x| (0..8).fold(c ^ *x as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
    }
    /// Um pedaço de PNG pronto para entrar em um arquivo.
    pub fn pedaco(nome: &[u8], dados: &[u8]) -> Vec<u8> {
        let m = [nome, dados].concat();
        [&(dados.len() as u32).to_be_bytes()[..], &m, &conferencia(&m).to_be_bytes()].concat()
    }
    /// O mesmo PNG com outros pedaços logo depois do cabeçalho.
    pub fn com_pedacos(png: &[u8], novos: &[Vec<u8>]) -> Vec<u8> { [&png[..33], &novos.concat(), &png[33..]].concat() }
    /// Um JPEG com outro segmento logo no começo, antes de tudo.
    pub fn com_segmento(b: &[u8], marca: u8, dados: &[u8]) -> Vec<u8> {
        [&b[..2], &[0xFF, marca], &(dados.len() as u16 + 2).to_be_bytes(), dados, &b[2..]].concat()
    }
    /// Um EXIF com fabricante e, se pedido, a posição, na ordem de bytes pedida. O texto fica depois do índice, como nas câmeras.
    fn exif(maior: bool, posicao: Option<u16>) -> Vec<u8> {
        let (u2, u4) = (|n: u16| if maior { n.to_be_bytes() } else { n.to_le_bytes() }, |n: u32| if maior { n.to_be_bytes() } else { n.to_le_bytes() });
        let n = 1 + posicao.is_some() as u32;
        let mut t = if maior { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        t.extend(u4(8)); t.extend(u2(n as u16));
        for x in [u2(271), u2(2)] { t.extend(x); }
        for x in [u4(7), u4(8 + 2 + n * 12 + 4)] { t.extend(x); }
        if let Some(p) = posicao { t.extend(Ordem(maior).posicao(p)); }
        t.extend(u4(0)); t.extend(b"camera\0"); t
    }
    fn com_exif(t: &[u8]) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE1]; v.extend((t.len() as u16 + 8).to_be_bytes()); v.extend(b"Exif\0\0"); v.extend(t);
        v.extend(CAUDA); v
    }
    /// Uma tabela, os dados com um FF 00 e um reinício, o fim da imagem e o que o celular guardou depois.
    const CAUDA: &[u8] = b"\xFF\xDB\0\x04\xFF\xD9\xFF\xDA\0\x03\x01abc\xFF\0d\xFF\xD3e\xFF\xD9video \xFF\xD8\xFF\xD9";

    #[test]
    fn fim_do_jpeg_ignora_o_que_vem_dentro_e_depois() {
        let b = com_exif(&exif(true, None));
        assert_eq!(resto_do_jpeg(&b), b"video \xFF\xD8\xFF\xD9");
        let fim = b.len() - 10;
        for n in 0..b.len() { assert_eq!(inteiro(&b[..n]), n < 2 || n >= fim, "{n}"); }
        assert!(resto_do_jpeg(b"outro formato").is_empty() && inteiro(b"outro formato") && inteiro(b""));
    }
    #[test]
    fn png_inteiro_e_animado() {
        let png = |p: &[(&[u8], &[u8])]| { let mut v = PNG.to_vec(); for (n, d) in p { v.extend(pedaco(n, d)); } v };
        let b = png(&[(b"IHDR", &[0; 13]), (b"IDAT", b"IENDacTL"), (b"IEND", b"")]);
        assert!(!png_animado(&b), "o nome só vale como nome de pedaço");
        // Sem os quatro bytes de conferência do último pedaço, a imagem ainda está toda lá.
        for n in 8..b.len() { assert_eq!(inteiro(&b[..n]), n >= b.len() - 4, "{n}"); }
        assert!(png_animado(&png(&[(b"IHDR", &[0; 13]), (b"acTL", &[0; 8]), (b"IDAT", b"x"), (b"IEND", b"")])));
        assert!(!png_animado(&png(&[(b"IHDR", &[0; 13]), (b"IDAT", b"x"), (b"acTL", &[0; 8]), (b"IEND", b"")])), "depois dos dados ela não vale");
        // Um tamanho absurdo não estoura a conta.
        let mut b = PNG.to_vec(); b.extend([0xFF; 20]); assert!(!inteiro(&b) && !png_animado(&b));
    }
    #[test]
    fn posicao_muda_sem_tocar_no_resto() {
        for maior in [true, false] {
            // Já tem a marca: muda só o número dela.
            let b = com_exif(&exif(maior, Some(1))); let v = com_posicao(&b, 6).unwrap();
            assert_eq!((v.len(), v.iter().zip(&b).filter(|(a, b)| a != b).count()), (b.len(), 1));
            assert_eq!(v, com_exif(&exif(maior, Some(6))));
            // Não tem: o índice vai para o fim do EXIF, em ordem, e o texto do fabricante continua no mesmo endereço.
            let b = com_exif(&exif(maior, None)); let v = com_posicao(&b, 8).unwrap(); assert!(v.ends_with(CAUDA));
            let t = u16::from_be_bytes([v[4], v[5]]) as usize; let x = &v[12..4 + t]; assert_eq!(&v[4 + t..], CAUDA);
            let n16 = |i: usize| { let v = [x[i], x[i + 1]]; if maior { u16::from_be_bytes(v) } else { u16::from_le_bytes(v) } };
            let i = if maior { u32::from_be_bytes(x[4..8].try_into().unwrap()) } else { u32::from_le_bytes(x[4..8].try_into().unwrap()) } as usize;
            assert_eq!((i % 2, n16(i), n16(i + 2), n16(i + 14), n16(i + 14 + 8), &x[26..33]), (0, 2, 271, 274, 8, &b"camera\0"[..]));
            assert_eq!(x.len(), i + 2 + 24 + 4); assert_eq!(com_posicao(&v, 3).unwrap().len(), v.len());
        }
    }
    #[test]
    fn posicao_em_jpeg_sem_exif() {
        let jfif = b"\xFF\xE0\0\x04ab";
        for antes in [&b""[..], jfif] {
            let mut b = JPEG.to_vec(); b.extend(antes); b.extend(CAUDA); let v = com_posicao(&b, 6).unwrap();
            assert!(v.starts_with(&b[..2 + antes.len()]) && v.ends_with(CAUDA)); assert_eq!(v.len(), b.len() + 36);
            // Agora ela tem lugar: a próxima vez muda um número só.
            let w = com_posicao(&v, 3).unwrap(); assert_eq!(v.iter().zip(&w).filter(|(a, b)| a != b).count(), 1);
        }
    }
    #[test]
    fn exif_estragado_nao_e_mexido() {
        let bom = exif(false, None);
        for (n, t) in [
            ("sem ordem", b"XX*\0\x08\0\0\0\0\0".to_vec()), ("índice fora", b"II*\0\xFF\xFF\xFF\xFF".to_vec()), ("campos a mais", b"II*\0\x08\0\0\0\xFF\xFF\0\0".to_vec()),
            ("sem o endereço do fim", bom[..8 + 2 + 12].to_vec()), ("cheio", [&bom[..], &[0; 65_490]].concat())
        ] { assert!(com_posicao(&com_exif(&t), 6).is_none(), "{n}"); }
        assert!(com_posicao(b"\x89PNG", 6).is_none() && com_posicao(JPEG, 6).is_none() && com_posicao(b"\xFF\xD8\xFF\xE1\0\0\0", 6).is_none());
    }
    #[test]
    fn informacoes_passam_inteiras_menos_as_da_imagem_antiga() {
        for maior in [true, false] {
            let o = Ordem(maior); let campo = |c: u16, tipo: u16, v: u32| [&o.b16(c)[..], &o.b16(tipo), &o.b32(1), &if tipo == 3 { [o.b16(v as u16), [0; 2]].concat() } else { o.b32(v).to_vec() }].concat();
            // Índice principal em 8, o da fotografia em 50, a miniatura em 80, e a nota do fabricante no fim.
            let exif = |posicao: u16, l: u32, a: u32, mini: u32, foto: &[u8]| [
                if maior { &b"MM\0*"[..] } else { b"II*\0" }, &o.b32(8), &o.b16(3), &o.posicao(posicao), &campo(34665, 4, 50), &campo(40961, 3, 1), &o.b32(mini),
                &o.b16(2), &campo(40962, 3, l), &campo(40963, 4, a), &o.b32(0), &o.b16(2), &campo(513, 4, 110), &campo(514, 4, 7), &o.b32(0), foto, b"nota"
            ].concat();
            let original = com_exif(&exif(6, 400, 300, 80, b"de mim!")); let novo = [&b"\xFF\xD8\xFF\xE0\0\x04jf"[..], CAUDA].concat();
            let b = com_informacoes(&novo, &original, (30, 20)).unwrap();
            // Entra depois do JFIF, sem mudar de tamanho, e a miniatura vira zeros.
            let t = exif(1, 30, 20, 0, &[0; 7]); assert!(b == [&novo[..8], &[0xFF, 0xE1], &(t.len() as u16 + 8).to_be_bytes(), EXIF, &t, CAUDA].concat(), "{maior}");
        }
        let x = b"http://ns.adobe.com/xap/1.0/\0<d tiff:Orientation='6' a=\"1\"><hdrgm:Version>1.0</hdrgm:Version><b/></d>"; let b = com_segmento(&com_exif(b""), 0xE1, x);
        let b = com_informacoes(&com_exif(b"")[..], &b, (1, 1)).unwrap(); let t = String::from_utf8_lossy(&b); let limpo: String = t.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
        assert!(b.len() == com_exif(b"").len() * 2 - CAUDA.len() - 2 + 4 + x.len() && limpo.contains("<d a=\"1\"> <b/></d>"), "{limpo}");
        assert!(com_informacoes(b"PNG", &com_exif(b""), (1, 1)).is_none() && com_informacoes(&com_exif(b""), b"PNG", (1, 1)).is_none());
    }
    #[test]
    fn bytes_ao_acaso_nao_derrubam() {
        let mut s = 0x1234_5678_9ABC_DEFu64; let mut n = move |ate: usize| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % ate as u64) as usize };
        for k in 0..20_000 {
            let mut b = match k % 3 { 0 => com_exif(&exif(k % 2 == 0, None)), 1 => com_exif(&exif(k % 2 == 0, Some(1))), _ => [PNG, &[0, 0, 0, 2], b"IDATab1234", &[0; 4], b"IEND"].concat() };
            for _ in 0..1 + n(5) { let i = n(b.len()); if n(4) == 0 { b.truncate(i); b.push(0xFF); } else { b[i] = [0, 1, 0x7F, 0xFF, n(256) as u8][n(5)]; } }
            let (r, v) = (resto_do_jpeg(&b).to_vec(), com_posicao(&b, 6)); let _ = (inteiro(&b), png_animado(&b));
            if let Some(v) = v { assert!(v.len() >= b.len() && v.ends_with(&r)); }
            if let Some(v) = com_informacoes(&com_exif(b""), &b, (9, 9)) { assert!(v.ends_with(CAUDA)); }
        }
    }
}
