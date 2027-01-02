//! Os modelos de voz: um pacote para cada grupo de línguas. O que serve ao seu Windows é escolhido pela lista de idiomas dele.
//! São baixados do Hugging Face, sempre da mesma revisão, e conferidos com a soma que está aqui. Sem `unsafe`.
use crate::{
    copias::cripto::sha256,
    deflate::{inflar, Crc},
    rede,
};
use std::{
    io,
    path::{Path, PathBuf},
};

const SITIO: &str = "huggingface.co";
/// A revisão fixa: um arquivo trocado lá não chega aqui.
const CASA: &str = "/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models";
/// Nenhum pacote passa de 40 MB.
const MAXIMO: usize = 64 << 20;

#[derive(Debug, PartialEq)]
pub struct Pacote {
    pub nome: &'static str,
    /// O tamanho do download.
    pub bytes: usize,
    soma: &'static str,
    /// As línguas, com o nome que o modelo dá a cada uma.
    pub linguas: &'static [&'static str],
    /// O motor da placa de vídeo conhece este tipo de modelo.
    pub na_placa: bool,
}
const fn p(nome: &'static str, bytes: usize, soma: &'static str, linguas: &'static [&'static str], na_placa: bool) -> Pacote {
    Pacote { nome, bytes, soma, linguas, na_placa }
}
/// Onde uma língua está em dois pacotes, vale o primeiro da lista, menos para `en`: veja `da_etiqueta`.
#[rustfmt::skip]
pub const TODOS: &[Pacote] = &[
    p("am", 36730123, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827", &["am"], false),
    p("ar", 31288180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3", &["ar", "ar-EG", "ar-Levantine", "ar-Gulf", "ar-IQ", "ar-MA", "ar-DZ", "ar-TN", "ar-LY", "ar-SD", "ar-YE", "ar-MR"], true),
    p("be", 36771925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744", &["be"], false),
    p("bg-sr-hr-bs-sl-mk", 36792910, "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189", &["bg", "sr", "sr_latn", "hr", "bs", "sl", "mk"], false),
    p("bn", 35834382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", &["bn"], false),
    p("el", 35845004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", &["el"], false),
    p("en-es-it-pt", 32201841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", &["en", "es", "it", "pt"], true),
    p("en-ru-uk", 33400935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", &["en", "ru", "uk"], true),
    p("en-km", 30127841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590", &["en", "km"], true),
    p("fa", 35815690, "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f", &["fa"], false),
    p("fr-de", 32274593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", &["fr", "de"], true),
    p("gu-bn-pa-si-or-as", 38290793, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d", &["gu", "bn", "pa", "si", "or", "as"], false),
    p("he", 37799563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", &["he"], false),
    p("hi-mr-ur", 31845582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed", &["hi", "hi-Deva", "mr", "mr-Deva", "ur"], true),
    p("hu-fi-et", 37774766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", &["hu", "fi", "et"], false),
    p("id-ms", 31307736, "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac", &["id", "ms"], true),
    p("ja", 38764152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", &["ja", "ja-Hira", "ja-Kana"], false),
    p("ka-hy", 36813389, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b", &["ka", "hy"], false),
    p("kk-ky", 37766858, "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12", &["kk", "ky"], false),
    p("ko", 37771646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", &["ko"], false),
    p("ku", 36787158, "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8", &["ku-Kurmanji", "ku-Sorani"], false),
    p("lt-lv", 36807639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", &["lt", "lv"], false),
    p("mn", 36715471, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295", &["mn"], false),
    p("my", 35838550, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce", &["my"], false),
    p("nl-sv-no-da-is-af", 38278216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", &["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"], false),
    p("pl-cs-sk", 31813763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd", &["pl", "cs", "sk"], true),
    p("ro-sq", 36809390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", &["ro", "sq"], false),
    p("ta-te-kn-ml", 38749394, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853", &["ta", "te", "kn", "ml"], false),
    p("tg", 36742394, "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69", &["tg"], false),
    p("th-lo", 36804870, "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8", &["th", "lo"], false),
    p("tk", 36778359, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967", &["tk"], false),
    p("tr-az", 31313496, "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78", &["tr", "az"], true),
    p("tt-ba", 37754681, "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052", &["tt", "ba"], false),
    p("uz", 34192838, "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546", &["en", "uz-Latn", "uz-Latin-Russian", "uz-Cyrl"], true),
    p("vi", 36794068, "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe", &["vi"], false),
    p("yue", 39728127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e", &["yue"], false),
    p("zh", 37248428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59", &["zh-Hans", "zh-Hant"], true),
];
/// Os dois arquivos que servem a todos: quem separa fala de silêncio e quem reconhece a língua.
const COMUNS: [(&str, usize, &str); 2] = [
    ("silero_vad.onnx", 1936861, "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"),
    ("tinylid.bin", 3877996, "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876"),
];

pub fn achar(nome: &str) -> Option<&'static Pacote> {
    TODOS.iter().find(|p| p.nome == nome)
}
/// De uma etiqueta do Windows, como "pt-BR", para o pacote e a língua dele.
pub fn da_etiqueta(t: &str) -> Option<(&'static Pacote, &'static str)> {
    let t = t.to_ascii_lowercase();
    let partes: Vec<&str> = t.split('-').collect();
    let tem = |x: &str| partes[1..].contains(&x);
    let lingua = match partes[0] {
        // O inglês está em quatro pacotes; neste ele erra menos.
        "en" => return achar("en-ru-uk").map(|p| (p, p.linguas[0])),
        "zh" if tem("hant") || tem("tw") || tem("hk") || tem("mo") => "zh-Hant",
        "zh" => "zh-Hans",
        "no" | "nb" => "no-Bokmål",
        "nn" => "no-Nynorsk",
        "sr" if tem("latn") => "sr_latn",
        "uz" if tem("cyrl") => "uz-Cyrl",
        "uz" => "uz-Latn",
        "ku" if tem("arab") => "ku-Sorani",
        "ckb" => "ku-Sorani",
        "ku" | "kmr" => "ku-Kurmanji",
        "iw" => "he",
        x => x,
    };
    TODOS.iter().find_map(|p| Some((p, *p.linguas.iter().find(|l| **l == lingua)?)))
}
/// O primeiro da sua lista de idiomas do Windows que algum pacote conhece. Sem nenhum, inglês.
pub fn da_lista(l: &str) -> (&'static Pacote, &'static str) {
    l.split('\0').filter(|s| !s.is_empty()).find_map(da_etiqueta).unwrap_or((&TODOS[7], "en"))
}
pub fn do_windows() -> (&'static Pacote, &'static str) {
    da_lista(&crate::idioma::lista_do_windows().unwrap_or_default())
}

impl Pacote {
    /// As línguas entre as quais escolher sozinho: a do seu Windows e o inglês; se nenhuma das duas estiver aqui, todas.
    pub fn automaticas(&self, do_windows: &str) -> Vec<&'static str> {
        let v: Vec<_> = self.linguas.iter().copied().filter(|l| *l == do_windows).chain(self.linguas.iter().copied().filter(|l| *l == "en" && *l != do_windows)).collect();
        if v.iter().any(|l| *l == do_windows) {
            v
        } else {
            self.linguas.to_vec()
        }
    }
    /// Uma soma nova é outro arquivo: o de uma versão antiga não é confundido com o desta.
    fn arquivo(&self) -> String {
        format!("{}-{}.tzf", self.nome, &self.soma[..8])
    }
    pub fn caminho(&self, pasta: &Path) -> PathBuf {
        pasta.join(self.arquivo())
    }
    /// Está inteiro no PC?
    pub fn pronto(&self, pasta: &Path) -> bool {
        self.caminho(pasta).is_file() && COMUNS.iter().all(|c| pasta.join(c.0).is_file())
    }
    /// Quanto falta baixar.
    pub fn falta(&self, pasta: &Path) -> usize {
        let comuns: usize = COMUNS.iter().filter(|c| !pasta.join(c.0).is_file()).map(|c| c.1).sum();
        comuns + if self.caminho(pasta).is_file() { 0 } else { self.bytes }
    }
    /// Baixa o que falta, confere e só então põe no lugar. Os outros pacotes saem: fica um só.
    pub fn baixar(&self, pasta: &Path, conta: &dyn Fn(f32)) -> Result<(), String> {
        let meu = Peca { la: format!("{}.tzf", self.nome), bytes: self.bytes, soma: self.soma, aqui: self.arquivo() };
        let comuns = COMUNS.iter().map(|c| Peca { la: c.0.into(), bytes: c.1, soma: c.2, aqui: c.0.into() });
        let rede = |la: &str, conta: &dyn Fn(f32)| rede::pedir(SITIO, &format!("{CASA}/{la}.gz"), true, MAXIMO, conta).filter(|r| r.codigo == 200).map(|r| r.corpo);
        trazer(pasta, &comuns.chain([meu]).collect::<Vec<_>>(), &rede, conta)
    }
}
/// Um arquivo para baixar: o nome lá, o tamanho, a soma e o nome aqui.
struct Peca<'a> {
    la: String,
    bytes: usize,
    soma: &'a str,
    aqui: String,
}
/// `rede`: o nome lá e quem recebe o andamento. `None`: não veio.
fn trazer(pasta: &Path, lista: &[Peca], rede: &dyn Fn(&str, &dyn Fn(f32)) -> Option<Vec<u8>>, conta: &dyn Fn(f32)) -> Result<(), String> {
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let falta: Vec<&Peca> = lista.iter().filter(|p| !pasta.join(&p.aqui).is_file()).collect();
    let (total, mut feito) = (falta.iter().map(|p| p.bytes).sum::<usize>() as f32, 0);
    for p in falta {
        let gz = rede(&p.la, &|q| conta((feito as f32 + q * p.bytes as f32) / total)).ok_or(t!("Couldn't download the voice model. Check your connection and try again."))?;
        let dados = abrir(&gz, p.soma).ok_or(t!("The voice model arrived damaged, so it wasn't kept. Try again."))?;
        gravar(&pasta.join(&p.aqui), &dados).map_err(|e| e.to_string())?;
        feito += p.bytes;
    }
    // Saem os outros pacotes e o que um download interrompido deixou.
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".novo") || n.ends_with(".tzf") && !lista.iter().any(|p| p.aqui == n) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    conta(1.0);
    Ok(())
}
fn gravar(para: &Path, dados: &[u8]) -> io::Result<()> {
    let novo = para.with_extension("novo");
    let r = std::fs::write(&novo, dados).and_then(|_| std::fs::rename(&novo, para));
    if r.is_err() {
        // São até 40 MB, e o mais comum é ter falhado por falta de espaço.
        let _ = std::fs::remove_file(&novo);
    }
    r
}
/// Confere a soma do que chegou e descompacta.
fn abrir(gz: &[u8], soma: &str) -> Option<Vec<u8>> {
    let hexa: String = sha256(gz).iter().map(|b| format!("{b:02x}")).collect();
    if hexa != soma {
        return None;
    }
    desembrulhar(gz)
}
/// O formato gzip: cabeçalho, deflate, soma e tamanho.
fn desembrulhar(gz: &[u8]) -> Option<Vec<u8>> {
    if gz.len() < 18 || gz[..3] != [0x1f, 0x8b, 8] {
        return None;
    }
    let marcas = gz[3];
    let mut i = 10;
    if marcas & 4 != 0 {
        i += 2 + u16::from_le_bytes([*gz.get(i)?, *gz.get(i + 1)?]) as usize;
    }
    // Nome e comentário, terminados em zero.
    for m in [8, 16] {
        if marcas & m != 0 {
            i += gz.get(i..)?.iter().position(|b| *b == 0)? + 1;
        }
    }
    if marcas & 2 != 0 {
        i += 2;
    }
    let fim = gz.len() - 8;
    let n = |i: usize| u32::from_le_bytes([gz[i], gz[i + 1], gz[i + 2], gz[i + 3]]);
    // O tamanho vem do arquivo: não reserva mais do que um modelo ocupa.
    let mut v = Vec::with_capacity((n(fim + 4) as usize).min(MAXIMO));
    inflar(gz.get(i..fim)?, &mut v).ok()?;
    let mut c = Crc::novo();
    c.somar(&v);
    (c.valor() == n(fim) && v.len() as u32 == n(fim + 4)).then_some(v)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn pelo_idioma_do_windows() {
        for (t, pacote, lingua) in [
            ("pt-BR", "en-es-it-pt", "pt"),
            ("pt-PT", "en-es-it-pt", "pt"),
            ("en-US", "en-ru-uk", "en"),
            ("en", "en-ru-uk", "en"),
            ("de-AT", "fr-de", "de"),
            ("zh-Hans-CN", "zh", "zh-Hans"),
            ("zh-TW", "zh", "zh-Hant"),
            ("nb-NO", "nl-sv-no-da-is-af", "no-Bokmål"),
            ("sr-Latn-RS", "bg-sr-hr-bs-sl-mk", "sr_latn"),
            ("sr-Cyrl-RS", "bg-sr-hr-bs-sl-mk", "sr"),
            ("ar-SA", "ar", "ar"),
            ("bn-BD", "bn", "bn"),
            ("uz-Latn-UZ", "uz", "uz-Latn"),
        ] {
            let (p, l) = da_etiqueta(t).unwrap_or_else(|| panic!("{t}"));
            assert_eq!((p.nome, l), (pacote, lingua), "{t}");
        }
        assert_eq!(da_etiqueta("fil-PH"), None);
        // O primeiro da lista que existe em algum pacote.
        assert_eq!(da_lista("fil-PH\0pt-BR\0en-US\0\0").1, "pt");
        let (p, l) = da_lista("");
        assert_eq!((p.nome, l), ("en-ru-uk", "en"));
    }
    #[test]
    fn linguas_automaticas() {
        let pt = achar("en-es-it-pt").unwrap();
        assert_eq!(pt.automaticas("pt"), ["pt", "en"]);
        assert_eq!(pt.automaticas("en"), ["en"]);
        // Um pacote escolhido à mão, sem a língua do Windows.
        assert_eq!(pt.automaticas("de"), pt.linguas);
        assert_eq!(achar("fr-de").unwrap().automaticas("de"), ["de"]);
    }
    #[test]
    fn a_tabela() {
        for p in TODOS {
            assert!(p.soma.len() == 64 && p.bytes < MAXIMO && !p.linguas.is_empty(), "{}", p.nome);
            assert_eq!(TODOS.iter().filter(|x| x.nome == p.nome).count(), 1);
        }
    }
    /// Em gzip, com nome no cabeçalho, num bloco sem compressão; e a soma do resultado.
    fn embrulhar(t: &str) -> (Vec<u8>, String) {
        let mut c = Crc::novo();
        c.somar(t.as_bytes());
        let n = t.len() as u16;
        let mut g = vec![0x1f, 0x8b, 8, 8, 0, 0, 0, 0, 0, 0, b'x', 0, 1];
        g.extend([n.to_le_bytes(), (!n).to_le_bytes()].concat());
        g.extend(t.as_bytes());
        g.extend(c.valor().to_le_bytes());
        g.extend((n as u32).to_le_bytes());
        let soma = sha256(&g).iter().map(|b| format!("{b:02x}")).collect();
        (g, soma)
    }
    #[test]
    fn so_abre_o_que_confere() {
        let (g, soma) = embrulhar("ola");
        assert_eq!(desembrulhar(&g).as_deref(), Some(&b"ola"[..]));
        assert!(abrir(&g, &soma).is_some());
        for i in 0..g.len() {
            let mut ruim = g.clone();
            ruim[i] ^= 1;
            assert!(abrir(&ruim, &soma).is_none(), "{i}");
            // Sem a soma de fora, nada pode quebrar.
            let _ = desembrulhar(&ruim);
            let _ = desembrulhar(&g[..i]);
        }
    }
    struct Pasta(PathBuf);
    impl Pasta {
        fn nova(n: &str) -> Pasta {
            let p = std::env::temp_dir().join(format!("winshell-voz-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Pasta(p)
        }
        fn tem(&self) -> Vec<String> {
            let mut v: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        }
    }
    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn o_que_falta_baixar() {
        let (d, pt) = (Pasta::nova("falta"), achar("en-es-it-pt").unwrap());
        let comuns: usize = COMUNS.iter().map(|c| c.1).sum();
        assert_eq!((pt.pronto(&d.0), pt.falta(&d.0)), (false, comuns + pt.bytes));
        // O mesmo pacote de uma versão antiga, com outra soma, não serve; nem uma pasta com o nome certo.
        std::fs::write(d.0.join("en-es-it-pt-00000000.tzf"), "x").unwrap();
        std::fs::create_dir(pt.caminho(&d.0)).unwrap();
        assert_eq!((pt.pronto(&d.0), pt.falta(&d.0)), (false, comuns + pt.bytes));
        std::fs::remove_dir(pt.caminho(&d.0)).unwrap();
        std::fs::write(pt.caminho(&d.0), "x").unwrap();
        assert_eq!((pt.pronto(&d.0), pt.falta(&d.0)), (false, comuns));
        for c in COMUNS {
            assert!(!pt.pronto(&d.0));
            std::fs::write(d.0.join(c.0), "x").unwrap();
        }
        assert_eq!((pt.pronto(&d.0), pt.falta(&d.0)), (true, 0));
        assert!(!achar("fr-de").unwrap().pronto(&d.0));
        // A pasta nem existe.
        assert!(!pt.pronto(&d.0.join("nada")) && pt.falta(&d.0.join("nada")) == comuns + pt.bytes);
    }
    #[test]
    fn baixar_em_uma_rede_de_mentira() {
        let d = Pasta::nova("rede");
        let (a, b) = (embrulhar("o que todos usam"), embrulhar("o pacote"));
        let lista = [Peca { la: "comum".into(), bytes: 100, soma: &a.1, aqui: "comum.onnx".into() }, Peca { la: "p.tzf".into(), bytes: 300, soma: &b.1, aqui: "p-1234.tzf".into() }];
        let (pedidos, andamento) = (std::cell::RefCell::new(vec![]), std::cell::RefCell::new(vec![]));
        let baixar = |p: Option<Vec<u8>>| {
            pedidos.borrow_mut().clear();
            andamento.borrow_mut().clear();
            let rede = |la: &str, conta: &dyn Fn(f32)| {
                pedidos.borrow_mut().push(la.to_string());
                conta(0.5);
                if la == "comum" { Some(a.0.clone()) } else { p.clone() }
            };
            trazer(&d.0, &lista, &rede, &|q| andamento.borrow_mut().push(q))
        };
        // O pacote de antes, um resto de download interrompido e um arquivo que não é nosso.
        for n in ["outro-9999.tzf", "q-5555.novo", "leia.txt"] {
            std::fs::write(d.0.join(n), "x").unwrap();
        }
        // A rede cai no segundo, ou ele chega estragado: o de antes continua servindo, e nada pela metade fica.
        for ruim in [None, Some(a.0.clone()), Some(vec![])] {
            assert!(baixar(ruim).is_err());
            assert_eq!(d.tem(), ["comum.onnx", "leia.txt", "outro-9999.tzf", "q-5555.novo"]);
        }
        // O que já tinha chegado não é pedido de novo.
        assert_eq!(*pedidos.borrow(), ["p.tzf"]);
        std::fs::remove_file(d.0.join("comum.onnx")).unwrap();
        baixar(Some(b.0.clone())).unwrap();
        assert_eq!((&*pedidos.borrow(), &*andamento.borrow()), (&vec!["comum".to_string(), "p.tzf".into()], &vec![0.125, 0.625, 1.0]));
        assert_eq!(d.tem(), ["comum.onnx", "leia.txt", "p-1234.tzf"]);
        assert_eq!(std::fs::read(d.0.join("p-1234.tzf")).unwrap(), b"o pacote");
        // Com tudo no lugar, nem encosta na rede.
        baixar(None).unwrap();
        assert!(pedidos.borrow().is_empty() && *andamento.borrow() == [1.0]);
    }
    /// Até 40 MB que ninguém mais tiraria dali.
    #[test]
    fn gravar_que_falha_nao_deixa_resto() {
        let d = Pasta::nova("resto");
        // Uma pasta no lugar do arquivo: a troca de nome não passa.
        std::fs::create_dir(d.0.join("p.tzf")).unwrap();
        assert!(gravar(&d.0.join("p.tzf"), b"modelo").is_err());
        assert_eq!(d.tem(), ["p.tzf"]);
        gravar(&d.0.join("q.tzf"), b"modelo").unwrap();
        assert_eq!(d.tem(), ["p.tzf", "q.tzf"]);
    }
    /// A rede de verdade: `cargo test --lib voz -- --ignored`. Baixa 38 MB para uma pasta temporária.
    #[test]
    #[ignore = "usa a internet"]
    fn do_hugging_face() {
        let d = std::env::temp_dir().join(format!("winshell-voz-{}", std::process::id()));
        let p = achar("en-es-it-pt").unwrap();
        assert!(!p.pronto(&d) && p.falta(&d) > p.bytes);
        let ultimo = std::cell::Cell::new(0.0);
        p.baixar(&d, &|q| ultimo.set(q)).unwrap();
        assert!(p.pronto(&d) && p.falta(&d) == 0 && ultimo.get() == 1.0);
        std::fs::remove_dir_all(d).unwrap();
    }
}
