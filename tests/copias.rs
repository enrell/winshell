//! Truncar, estragar e interromper: o histórico íntegro tem de sobreviver.
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use winshell::copias::{
    cofre::{Cofre, Erro},
    cripto::Chave,
    item::Copia,
    registro,
};

struct Pasta(PathBuf);
impl Pasta {
    fn nova(n: &str) -> Self {
        let p = std::env::temp_dir().join(format!("winshell-copias-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
}
impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn imagem(n: u32) -> Copia {
    // ruído: não comprime, então vai para "grandes"
    let (l, a) = (200u32, 150u32);
    let mut d = vec![];
    for v in [40, l, a, 1 | 32 << 16, 0, l * a * 4, 0, 0, 0, 0] {
        d.extend_from_slice(&v.to_le_bytes())
    }
    let mut x = n.wrapping_mul(2_654_435_761) | 1;
    for _ in 0..l * a {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        d.extend_from_slice(&x.to_le_bytes())
    }
    Copia(vec![("#8".into(), d)])
}
fn texto(i: usize) -> String {
    format!("item {i} ação ✓ {}", "x".repeat(i * 7 % 50))
}
fn cria(p: &Path, n: usize) {
    let mut c = Cofre::abrir(p).unwrap();
    for i in 0..n {
        c.guardar(&Copia::de_texto(&texto(i)), "teste.exe", 1000 + i as u64).unwrap().unwrap();
    }
}
fn textos(c: &Cofre) -> Vec<String> {
    c.entradas.iter().map(|e| c.ler(e.id).unwrap().texto().unwrap()).collect()
}
fn hist(p: &Path) -> PathBuf {
    fs::read_dir(p.join("historico")).unwrap().next().unwrap().unwrap().path()
}

#[test]
fn guarda_e_le_texto_e_imagem() {
    let p = Pasta::nova("basico");
    let img = imagem(1);
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        c.guardar(&Copia::de_texto("olá"), "a", 1).unwrap();
        c.guardar(&img, "b", 2).unwrap();
        assert!(c.guardar(&img, "b", 3).unwrap().is_none(), "repetida");
    }
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(c.entradas.len(), 2);
    assert_eq!(c.ler(c.entradas[1].id).unwrap(), img);
    assert_eq!((c.entradas[1].meta.largura, c.entradas[1].meta.altura), (200, 150));
}
#[test]
fn corte_em_qualquer_byte_so_perde_o_ultimo() {
    let k = Chave::nova();
    let mut b = vec![];
    let mut fins = vec![];
    for i in 0..12u64 {
        b.extend(registro::montar(&k, 1, i, texto(i as usize).as_bytes()).unwrap());
        fins.push(b.len())
    }
    for corte in 0..=b.len() {
        let mut ids = vec![];
        registro::varrer(&k, &b[..corte], |r| ids.push(r.id));
        let esperado: Vec<u64> = (0..fins.iter().filter(|f| **f <= corte).count() as u64).collect();
        assert_eq!(ids, esperado, "corte em {corte}");
    }
}
#[test]
fn estragar_qualquer_byte_perde_no_maximo_um() {
    let k = Chave::nova();
    let mut b = vec![];
    for i in 0..12u64 {
        b.extend(registro::montar(&k, 1, i, texto(i as usize).as_bytes()).unwrap())
    }
    for p in 0..b.len() {
        for m in [1u8, 0x80, 0xFF] {
            b[p] ^= m;
            let mut n = 0;
            registro::varrer(&k, &b, |r| {
                assert_eq!(r.claro, texto(r.id as usize).as_bytes());
                n += 1
            });
            assert_eq!(n, 11, "byte {p}");
            b[p] ^= m;
        }
    }
}
#[test]
fn depois_do_corte_continua_gravando() {
    let p = Pasta::nova("corte");
    cria(&p.0, 10);
    let h = hist(&p.0);
    let b = fs::read(&h).unwrap();
    for tira in [1, 5, 60, 130] {
        fs::write(&h, &b[..b.len() - tira]).unwrap();
        {
            let mut c = Cofre::abrir(&p.0).unwrap();
            assert!(c.entradas.len() >= 8 && c.bytes_perdidos > 0);
            c.guardar(&Copia::de_texto("novo"), "t", 5000).unwrap().unwrap();
        }
        let c = Cofre::abrir(&p.0).unwrap();
        let t = textos(&c);
        assert_eq!(t.last().unwrap(), "novo");
        assert_eq!(t[0], texto(0));
    }
}
#[test]
fn bloco_zerado_lixo_e_buraco() {
    let p = Pasta::nova("bloco");
    cria(&p.0, 200);
    let h = hist(&p.0);
    let orig = fs::read(&h).unwrap();
    let meio = orig.len() / 2;
    let mut zero = orig.clone();
    zero[meio..meio + 4096].fill(0);
    let mut lixo = orig.clone();
    lixo.splice(meio..meio, imagem(9).0[0].1[..5000].to_vec());
    let mut buraco = orig.clone();
    buraco.drain(meio..meio + 3000);
    let mut marcas = orig.clone();
    marcas.splice(meio..meio, registro::MARCA.repeat(500));
    for (n, b, min) in [("zero", zero, 170), ("lixo", lixo, 199), ("buraco", buraco, 170), ("marcas falsas", marcas, 199)] {
        fs::write(&h, b).unwrap();
        let c = Cofre::abrir(&p.0).unwrap();
        let t = textos(&c);
        assert!(t.len() >= min && t.len() <= 200, "{n}: {}", t.len());
        assert_eq!((t[0].as_str(), t.last().unwrap().as_str()), (texto(0).as_str(), texto(199).as_str()));
    }
}
#[test]
fn arquivo_inteiro_destruido_nao_leva_os_outros() {
    let p = Pasta::nova("meses");
    let mes = 31 * 86_400_000u64;
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        for m in 0..3 {
            c.guardar(&Copia::de_texto(&texto(m)), "t", m as u64 * mes + 1).unwrap();
            c.guardar(&imagem(m as u32 + 1), "t", m as u64 * mes + 2).unwrap();
        }
    }
    let mut a: Vec<_> = fs::read_dir(p.0.join("historico")).unwrap().map(|e| e.unwrap().path()).collect();
    a.sort();
    assert_eq!(a.len(), 3);
    fs::write(&a[1], b"").unwrap();
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(c.entradas.len(), 5, "só o texto do mês destruído some; a imagem volta pelo arquivo próprio");
    assert!(c.entradas.iter().all(|e| c.ler(e.id).is_some()));
}
#[test]
fn imagem_estragada_nao_afeta_o_resto() {
    let p = Pasta::nova("img");
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        c.guardar(&Copia::de_texto("a"), "t", 1).unwrap();
        c.guardar(&imagem(3), "t", 2).unwrap();
        c.guardar(&Copia::de_texto("b"), "t", 3).unwrap();
    }
    let g = fs::read_dir(p.0.join("grandes")).unwrap().next().unwrap().unwrap().path();
    let mut b = fs::read(&g).unwrap();
    let m = b.len() / 2;
    b[m] ^= 1;
    fs::write(&g, b).unwrap();
    let c = Cofre::abrir(&p.0).unwrap();
    let l: Vec<bool> = c.entradas.iter().map(|e| c.ler(e.id).is_some()).collect();
    assert_eq!(l, [true, false, true]);
}
#[test]
fn chave_perdida_e_recuperada() {
    let p = Pasta::nova("chave");
    cria(&p.0, 5);
    let cod = Cofre::abrir(&p.0).unwrap().codigo_recuperacao();
    let (a, b) = (p.0.join("chave.a"), p.0.join("chave.b"));
    fs::write(&a, b"lixo").unwrap();
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 5);
    fs::remove_file(&b).unwrap();
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 5, "a cópia A foi refeita");
    fs::remove_file(&a).unwrap();
    fs::write(&b, b"").unwrap();
    let antes = fs::read(hist(&p.0)).unwrap();
    assert!(matches!(Cofre::abrir(&p.0), Err(Erro::PrecisaRecuperar)));
    assert!(matches!(Cofre::recuperar(&p.0, &Chave::nova().codigo()), Err(Erro::CodigoErrado)));
    assert!(!a.exists(), "código errado não pode gravar chave");
    assert_eq!(fs::read(hist(&p.0)).unwrap(), antes);
    assert_eq!(Cofre::recuperar(&p.0, &cod).unwrap().entradas.len(), 5);
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 5);
}
#[test]
fn apagar_remove_so_o_item() {
    let p = Pasta::nova("apagar");
    cria(&p.0, 6);
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        let id = c.entradas[2].id;
        c.apagar(id).unwrap();
        let id = c.entradas[3].id;
        c.apagar(id).unwrap();
        assert_eq!(textos(&c), [0, 1, 3, 5].map(texto));
        c.guardar(&imagem(4), "t", 9000).unwrap();
        let id = c.entradas[4].id;
        c.apagar(id).unwrap();
    }
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(textos(&c), [0, 1, 3, 5].map(texto));
    assert_eq!(fs::read_dir(p.0.join("grandes")).unwrap().count(), 0);
}
#[test]
fn nada_legivel_no_disco() {
    let p = Pasta::nova("cifra");
    let s = "senha-super-secreta-42";
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        c.guardar(&Copia::de_texto(s), "programa-origem.exe", 1).unwrap();
    }
    let u16s: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let b = fs::read(hist(&p.0)).unwrap();
    for a in [s.as_bytes(), &u16s, b"programa-origem"] {
        assert!(!b.windows(a.len()).any(|j| j == a))
    }
}
#[test]
fn dois_ao_mesmo_tempo_nao() {
    let p = Pasta::nova("trava");
    let _c = Cofre::abrir(&p.0).unwrap();
    assert!(matches!(Cofre::abrir(&p.0), Err(Erro::EmUso)));
}

/// Mata o processo no meio das gravações. Tudo o que ele confirmou tem de estar lá.
#[test]
fn morte_subita_durante_a_gravacao() {
    if let Ok(d) = std::env::var("GC_FILHO") {
        let mut c = Cofre::abrir(Path::new(&d)).unwrap();
        let mut o = std::io::stdout();
        // Continua de onde o anterior morreu: uma cópia igual à última não é guardada de novo.
        for i in c.entradas.len() as u64.. {
            let x = if i % 4 == 3 { imagem(i as u32) } else { Copia::de_texto(&format!("{i} {}", "y".repeat(3000))) };
            let id = c.guardar(&x, "t", 1000 + i).unwrap().unwrap();
            writeln!(o, "\nOK {id}").unwrap();
            o.flush().unwrap();
        }
    }
    let p = Pasta::nova("morte");
    let mut total = std::collections::HashSet::new();
    for r in 0..12u64 {
        let mut f = Command::new(std::env::current_exe().unwrap())
            .args(["morte_subita_durante_a_gravacao", "--exact", "--nocapture"])
            .env("GC_FILHO", &p.0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut saida = BufReader::new(f.stdout.take().unwrap());
        let (manda, chega) = mpsc::channel();
        let leitor = std::thread::spawn(move || {
            let mut l = String::new();
            // Uma linha cortada pela morte não confirma nada.
            while saida.read_line(&mut l).is_ok() && l.ends_with('\n') {
                if let Some(id) = l.trim().strip_prefix("OK ").and_then(|x| x.parse::<u64>().ok()) {
                    let _ = manda.send(id);
                }
                l.clear();
            }
        });
        // O tempo só conta depois da primeira confirmação: em um disco lento, abrir e gravar demoram mais que qualquer espera fixa.
        let primeiro = chega.recv_timeout(Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(r * 37));
        let _ = f.kill();
        f.wait().unwrap();
        leitor.join().unwrap();
        total.insert(primeiro.unwrap_or_else(|e| panic!("nada gravado na rodada {r}: {e}")));
        total.extend(chega.try_iter());
        let c = Cofre::abrir(&p.0).unwrap();
        for id in &total {
            assert!(c.ler(*id).is_some(), "item confirmado sumiu na rodada {r}")
        }
    }
    assert!(total.len() >= 12, "gravou pouco: {}", total.len());
    eprintln!("{} itens confirmados, nenhum perdido em 12 mortes", total.len());
}
#[test]
fn guarda_todos_os_formatos() {
    let p = Pasta::nova("formatos");
    let com = |html: &str| {
        let mut c = Copia::de_texto("**oi**");
        for (n, d) in [("HTML Format", html), ("Rich Text Format", "{\\rtf1 oi}"), ("text/markdown", "**oi**"), ("Csv", "a;b")] {
            c.0.push((n.into(), d.as_bytes().to_vec()))
        }
        c
    };
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        assert!(c.guardar(&com("<b>oi</b>"), "t", 1).unwrap().is_some());
        assert!(c.guardar(&com("<b>oi</b>"), "t", 2).unwrap().is_none());
        assert!(c.guardar(&com("<i>oi</i>"), "t", 3).unwrap().is_some(), "outra formatação é outra cópia");
    }
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(c.ler(c.entradas[0].id).unwrap(), com("<b>oi</b>"));
    assert_eq!(c.entradas.len(), 2);
}
