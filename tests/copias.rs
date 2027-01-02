//! Truncar, estragar e interromper: o histórico íntegro tem de sobreviver.
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use winshell::copias::{
    cofre::{Cofre, Erro},
    cripto::Chave,
    item::{Copia, Tipo, IMAGEM},
    permissoes::{Permissoes, Regra},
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
/// Os nomes do que há em uma pasta, em ordem.
fn nomes(p: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
/// Outro programa com o arquivo aberto, como um antivírus. `deixa`: 0, nem ler; 1, ler, mas não trocar nem apagar.
fn prender(p: &Path, deixa: u32) -> fs::File {
    fs::OpenOptions::new().read(true).share_mode(deixa).open(p).unwrap()
}
/// O Windows foi reinstalado: as chaves continuam lá, mas esta conta não as abre.
fn outra_conta(p: &Path) {
    for c in ["chave.a", "chave.b"] {
        fs::write(p.join(c), b"de outra conta").unwrap();
    }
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
/// Sem nada guardado não há o que recuperar: pedir o código prenderia a pessoa em uma tela sem saída.
#[test]
fn sem_nada_guardado_a_chave_nao_faz_falta() {
    let p = Pasta::nova("nada");
    drop(Cofre::abrir(&p.0).unwrap());
    outra_conta(&p.0);
    let cod = {
        let mut c = Cofre::abrir(&p.0).unwrap();
        let id = c.guardar(&Copia::de_texto("um"), "a", 1).unwrap().unwrap();
        c.apagar(id).unwrap();
        c.codigo_recuperacao()
    };
    // Apagar tudo deixa um arquivo vazio, que também não é histórico.
    assert_eq!(fs::metadata(hist(&p.0)).unwrap().len(), 0);
    outra_conta(&p.0);
    assert!(Cofre::recuperar(&p.0, &cod).is_ok(), "o código certo foi recusado");
    outra_conta(&p.0);
    Cofre::abrir(&p.0).unwrap().guardar(&Copia::de_texto("dois"), "a", 2).unwrap().unwrap();
    assert_eq!(textos(&Cofre::abrir(&p.0).unwrap()), ["dois"]);
}
/// Sem o código, começa outro: o antigo só troca de nome, e ainda abre se o código aparecer.
#[test]
fn comecar_outro_guarda_o_antigo() {
    let p = Pasta::nova("outro");
    let d = p.0.join(".guarda-clip");
    cria(&d, 3);
    let cod = Cofre::abrir(&d).unwrap().codigo_recuperacao();
    outra_conta(&d);
    let (antes, b) = (nomes(&d), fs::read(hist(&d)).unwrap());
    assert!(matches!(Cofre::abrir(&d), Err(Erro::PrecisaRecuperar)));
    // Com alguém usando, ou com um arquivo aberto lá dentro, nada sai do lugar.
    let preso = prender(&d.join("trava"), 0);
    assert!(matches!(Cofre::aposentar(&d), Err(Erro::EmUso)));
    drop(preso);
    let preso = prender(&hist(&d), 1);
    assert!(matches!(Cofre::aposentar(&d), Err(Erro::Disco(_))));
    drop(preso);
    assert_eq!((nomes(&p.0), nomes(&d)), (vec![".guarda-clip".to_string()], antes.clone()));
    let velho = Cofre::aposentar(&d).unwrap();
    assert_eq!((velho.clone(), nomes(&velho), fs::read(hist(&velho)).unwrap()), (p.0.join(".guarda-clip-old"), antes, b));
    // O novo é outro, com outra chave, e aposentar de novo não passa por cima do primeiro.
    cria(&d, 1);
    assert_ne!(Cofre::abrir(&d).unwrap().codigo_recuperacao(), cod);
    assert_eq!(Cofre::aposentar(&d).unwrap(), p.0.join(".guarda-clip-old2"));
    assert_eq!(textos(&Cofre::recuperar(&velho, &cod).unwrap()), [0, 1, 2].map(texto));
}
/// Tudo estragado não é o mesmo que código errado: sem um registro inteiro não há como saber.
#[test]
fn o_codigo_so_e_recusado_com_prova() {
    let p = Pasta::nova("prova");
    cria(&p.0, 2);
    let cod = Cofre::abrir(&p.0).unwrap().codigo_recuperacao();
    outra_conta(&p.0);
    let errado = Chave::nova().codigo();
    let inteiro = fs::read(hist(&p.0)).unwrap();
    // Um registro estragado e o outro inteiro: ainda dá para saber.
    let mut b = inteiro.clone();
    b[60] ^= 1;
    fs::write(hist(&p.0), &b).unwrap();
    assert!(matches!(Cofre::recuperar(&p.0, &errado), Err(Erro::CodigoErrado)));
    b[inteiro.len() - 20] ^= 1;
    fs::write(hist(&p.0), &b).unwrap();
    let c = Cofre::recuperar(&p.0, &cod).unwrap();
    assert_eq!((c.entradas.len(), c.bytes_perdidos), (0, inteiro.len()));
}
/// Um antivírus segura arquivos quando o PC liga. Os outros abrem, e no que está preso nada se grava.
#[test]
fn arquivo_preso_nao_leva_os_outros() {
    let p = Pasta::nova("preso");
    let mes = 31 * 86_400_000u64;
    {
        let mut c = Cofre::abrir(&p.0).unwrap();
        for m in 0..3 {
            c.guardar(&Copia::de_texto(&texto(m)), "t", m as u64 * mes + 1).unwrap();
        }
    }
    let h = p.0.join("historico");
    assert_eq!(nomes(&h), ["1970-01-0001.clip", "1970-02-0001.clip", "1970-03-0001.clip"]);
    let preso = prender(&h.join("1970-03-0001.clip"), 0);
    let mut c = Cofre::abrir(&p.0).expect("um arquivo preso derrubou o histórico");
    assert_eq!(textos(&c), [0, 1].map(texto));
    c.guardar(&Copia::de_texto("depois"), "t", 2 * mes + 2).unwrap().unwrap();
    assert_eq!(textos(&c), [texto(0), texto(1), "depois".into()]);
    assert_eq!((c.presos.clone(), c.bytes_perdidos), (vec![h.join("1970-03-0001.clip")], 0), "preso não é estragado");
    assert!(!c.reler());
    drop(preso);
    // Solto, volta sem reabrir nada, no lugar dele, e o que vem depois continua certo.
    assert!(c.reler() && c.presos.is_empty() && !c.reler());
    let todos = [texto(0), texto(1), texto(2), "depois".into()];
    assert_eq!(textos(&c), todos);
    c.apagar(c.entradas[2].id).unwrap();
    c.guardar(&Copia::de_texto("fim"), "t", 2 * mes + 3).unwrap().unwrap();
    drop(c);
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!((textos(&c), c.bytes_perdidos), (vec![texto(0), texto(1), "depois".into(), "fim".into()], 0));
}
/// Outro programa pega o arquivo bem na hora de gravar, e logo solta: a cópia não se perde.
#[test]
fn preso_por_um_instante() {
    let p = Pasta::nova("instante");
    let mut c = Cofre::abrir(&p.0).unwrap();
    c.guardar(&Copia::de_texto("um"), "t", 1).unwrap().unwrap();
    let solta = |preso: fs::File| {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            drop(preso);
        })
    };
    let s = solta(prender(&hist(&p.0), 1));
    c.guardar(&Copia::de_texto("dois"), "t", 2).unwrap().unwrap();
    s.join().unwrap();
    // Nem se diz que está estragada a que só não se conseguiu ler na hora.
    let s = solta(prender(&hist(&p.0), 0));
    assert_eq!(textos(&c), ["um", "dois"]);
    s.join().unwrap();
}
/// O que a pessoa guarda na pasta, com um nome quase igual, não vira o arquivo em que se grava.
#[test]
fn nomes_parecidos() {
    let p = Pasta::nova("parecidos");
    cria(&p.0, 1);
    let h = p.0.join("historico");
    let b = fs::read(h.join("1970-01-0001.clip")).unwrap();
    let outros = ["1970-01-0001 - Cópia.clip", "1970-01-x.clip", "exporta-9.clip", "9999x01-1.clip"];
    for n in outros {
        fs::write(h.join(n), &b).unwrap();
    }
    let mut c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(textos(&c), [texto(0)], "a cópia de segurança não repete os itens");
    c.guardar(&Copia::de_texto("novo"), "t", 5000).unwrap().unwrap();
    assert!(fs::metadata(h.join("1970-01-0001.clip")).unwrap().len() > b.len() as u64);
    assert!(outros.iter().all(|n| fs::read(h.join(n)).unwrap() == b));
    assert_eq!(nomes(&h).len(), 5);
}
/// Uma pasta com nome de arquivo nosso não é nossa: nem impede de abrir, nem recebe cópias.
#[test]
fn pasta_com_nome_de_arquivo() {
    let p = Pasta::nova("pasta");
    cria(&p.0, 2);
    fs::create_dir(p.0.join("historico").join("1970-01-0002.clip")).unwrap();
    fs::create_dir(p.0.join("grandes").join("0123456789abcdef.clip")).unwrap();
    let mut c = Cofre::abrir(&p.0).unwrap();
    assert_eq!((c.entradas.len(), c.bytes_perdidos), (2, 0));
    c.guardar(&Copia::de_texto("três"), "t", 5000).unwrap().unwrap();
    drop(c);
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 3);
}
/// Com a chave presa por outro programa, pedir o código de recuperação seria um susto à toa, e criar outra chave, um desastre.
#[test]
fn chave_presa_nao_e_chave_perdida() {
    let p = Pasta::nova("chave-presa");
    cria(&p.0, 2);
    let presas = ["chave.a", "chave.b"].map(|c| prender(&p.0.join(c), 0));
    assert!(matches!(Cofre::abrir(&p.0), Err(Erro::Disco(_))));
    let [a, b] = presas;
    drop(a);
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 2, "uma só basta");
    drop(b);
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 2);
}
/// As duas cópias da chave são folga: não poder gravar uma delas não tira o histórico de ninguém. Sem nenhuma, ele não abriria nunca mais.
#[test]
fn uma_das_chaves_nao_grava() {
    let p = Pasta::nova("segunda");
    cria(&p.0, 2);
    fs::remove_file(p.0.join("chave.b")).unwrap();
    fs::create_dir(p.0.join("chave.b")).unwrap();
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 2);
    let p = Pasta::nova("nenhuma");
    for c in ["chave.a", "chave.b"] {
        fs::create_dir(p.0.join(c)).unwrap();
    }
    assert!(matches!(Cofre::abrir(&p.0), Err(Erro::Disco(_))));
}
/// O relógio anda para trás quando o PC acerta a hora. O mais novo continua sendo o último que se copiou.
#[test]
fn relogio_para_tras() {
    let p = Pasta::nova("relogio");
    // 1º de fevereiro de 2027, à meia-noite: com 3 h de adiantamento, o relógio já mudou de mês.
    let (fev, hora) = (1_801_440_000_000, 3_600_000);
    let passos = [("antes", fev - 9 * hora), ("adiantado", fev + hora), ("acertou", fev - hora), ("agora sim", fev + 2 * hora), ("depois", fev + 3 * hora)];
    for (t, quando) in passos {
        // Abrindo de novo a cada uma, a ordem tem de vir só do disco.
        let mut c = Cofre::abrir(&p.0).unwrap();
        c.guardar(&Copia::de_texto(t), "t", quando).unwrap().unwrap();
        assert!(c.guardar(&Copia::de_texto(t), "t", quando).unwrap().is_none(), "a última é a que acabou de entrar");
    }
    assert_eq!(textos(&Cofre::abrir(&p.0).unwrap()), passos.map(|x| x.0));
}
/// Uma imagem que só existe na pasta das grandes não tem lugar na fila: entra pela data.
#[test]
fn avulsa_entra_pela_data() {
    let p = Pasta::nova("avulsa");
    let quem = |c: &Cofre| c.entradas.iter().map(|e| e.meta.quando).collect::<Vec<_>>();
    let k = {
        let mut c = Cofre::abrir(&p.0).unwrap();
        // O mesmo mês, com o relógio andando para trás no meio.
        for (i, q) in [10, 40, 20, 50].into_iter().enumerate() {
            c.guardar(&Copia::de_texto(&texto(i)), "t", q).unwrap().unwrap();
        }
        Chave::de_codigo(&c.codigo_recuperacao()).unwrap()
    };
    for q in [30, 45] {
        let i = imagem(q);
        let mut claro = i.meta("t", q as u64).unwrap().empacotar();
        claro.extend(i.empacotar().unwrap());
        fs::write(p.0.join("grandes").join(format!("{q:016x}.clip")), registro::montar(&k, 1, q as u64, &claro).unwrap()).unwrap();
    }
    assert_eq!(quem(&Cofre::abrir(&p.0).unwrap()), [10, 30, 40, 20, 45, 50]);
}
/// Um arquivo cheio passa a vez ao seguinte, e um que ganhou lugar depois não volta a receber: a ordem dos nomes é a ordem da lista.
#[test]
fn arquivo_cheio_passa_para_o_seguinte() {
    let p = Pasta::nova("cheio");
    let h = p.0.join("historico");
    let mut c = Cofre::abrir(&p.0).unwrap();
    c.guardar(&Copia::de_texto("um"), "t", 1).unwrap().unwrap();
    // Um registro só, de 32 MB, com a chave deste histórico.
    let k = Chave::de_codigo(&c.codigo_recuperacao()).unwrap();
    let dois = Copia::de_texto("dois");
    let mut claro = dois.meta("t", 2).unwrap().empacotar();
    claro.extend(dois.empacotar().unwrap());
    claro.resize(32 << 20, 0);
    let mut f = fs::OpenOptions::new().append(true).open(h.join("1970-01-0001.clip")).unwrap();
    f.write_all(&registro::montar(&k, 1, 2, &claro).unwrap()).unwrap();
    drop(f);
    c.guardar(&Copia::de_texto("três"), "t", 3).unwrap().unwrap();
    assert_eq!(nomes(&h), ["1970-01-0001.clip", "1970-01-0002.clip"]);
    drop(c);
    let mut c = Cofre::abrir(&p.0).unwrap();
    assert_eq!(c.entradas.iter().map(|e| e.meta.resumo.as_str()).collect::<Vec<_>>(), ["um", "dois", "três"]);
    c.apagar(2).unwrap();
    assert!(fs::metadata(h.join("1970-01-0001.clip")).unwrap().len() < 1000);
    c.guardar(&Copia::de_texto("quatro"), "t", 4).unwrap().unwrap();
    drop(c);
    let mut c = Cofre::abrir(&p.0).unwrap();
    c.guardar(&Copia::de_texto("cinco"), "t", 5).unwrap().unwrap();
    drop(c);
    assert_eq!(textos(&Cofre::abrir(&p.0).unwrap()), ["um", "três", "quatro", "cinco"]);
    assert_eq!(nomes(&h).len(), 2);
}
/// Uma gravação que não dá certo não deixa o pedaço dela no disco.
#[test]
fn gravacao_que_falha_nao_deixa_resto() {
    let p = Pasta::nova("resto");
    let c = Cofre::abrir(&p.0).unwrap();
    fs::create_dir(p.0.join("programas.clip")).unwrap();
    assert!(c.gravar_extra("programas.clip", b"x").is_err());
    assert_eq!(nomes(&p.0), ["chave.a", "chave.b", "grandes", "historico", "programas.clip", "trava"]);
    fs::remove_dir(p.0.join("programas.clip")).unwrap();
    for v in [&b"um"[..], b"outro"] {
        c.gravar_extra("programas.clip", v).unwrap();
        assert_eq!(c.ler_extra("programas.clip").as_deref(), Some(v));
    }
    // Um registro do histórico com esse nome não passa por lista de programas.
    let k = Chave::de_codigo(&c.codigo_recuperacao()).unwrap();
    fs::write(p.0.join("programas.clip"), registro::montar(&k, 1, 0, b"x").unwrap()).unwrap();
    assert_eq!((c.ler_extra("programas.clip"), c.ler_extra("outro.clip")), (None, None));
}
/// O que sobrou de uma gravação cortada por falta de luz sai ao abrir. Nunca com o histórico na mão de outro: pode ser dele, no meio do trabalho.
#[test]
fn sobras_saem_ao_abrir() {
    let p = Pasta::nova("sobras");
    cria(&p.0, 2);
    let sobras = ["programas.tmp", "historico/2026-12-0001.tmp", "grandes/0123456789abcdef.tmp"].map(|s| p.0.join(s));
    let c = Cofre::abrir(&p.0).unwrap();
    for s in &sobras {
        fs::write(s, b"metade").unwrap();
    }
    fs::write(p.0.join("anotações.txt"), b"da pessoa").unwrap();
    assert!(matches!(Cofre::abrir(&p.0), Err(Erro::EmUso)));
    assert!(sobras.iter().all(|s| s.exists()));
    drop(c);
    assert_eq!(Cofre::abrir(&p.0).unwrap().entradas.len(), 2);
    assert!(!sobras.iter().any(|s| s.exists()));
    assert!(p.0.join("anotações.txt").exists());
}
/// Apagar é tudo ou nada: se o registro não sai do arquivo, a imagem dele continua lá.
#[test]
fn apagar_que_falha_nao_estraga_nada() {
    let p = Pasta::nova("apagar-falha");
    let mut c = Cofre::abrir(&p.0).unwrap();
    c.guardar(&Copia::de_texto("a"), "t", 1).unwrap();
    let id = c.guardar(&imagem(7), "t", 2).unwrap().unwrap();
    let g = p.0.join("grandes").join(format!("{id:016x}.clip"));
    for quem in [hist(&p.0), g.clone()] {
        let antes = (fs::read(hist(&p.0)).unwrap(), fs::read(&g).unwrap());
        let preso = prender(&quem, 1);
        assert!(c.apagar(id).is_err(), "{}", quem.display());
        drop(preso);
        assert_eq!(c.entradas.len(), 2);
        assert!((fs::read(hist(&p.0)).unwrap(), fs::read(&g).unwrap()) == antes, "{}", quem.display());
        assert_eq!(c.ler(id), Some(imagem(7)));
        assert_eq!((nomes(&p.0.join("historico")).len(), nomes(&p.0.join("grandes")).len()), (1, 1), "ficou resto");
    }
    c.apagar(id).unwrap();
    assert_eq!((textos(&c), nomes(&p.0.join("grandes")).len()), (vec!["a".to_string()], 0));
    drop(c);
    assert_eq!(textos(&Cofre::abrir(&p.0).unwrap()), ["a"]);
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
/// `tests/historico-0.6` foi gravado pela versão 0.6.2, com uma chave só dele. As chaves ficaram de fora: só abririam na conta que as fez.
const CODIGO_DO_ANTIGO: &str = "CXX7-F3ZE-T6GY-8Y34-S50G-QB7X-ZSEC-93KJ-GK9W-WWZQ-4MPZ-49ZH-DYBV-J30F";
fn antigo(p: &Path) {
    let de = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/historico-0.6");
    for d in ["", "historico", "grandes"] {
        fs::create_dir_all(p.join(d)).unwrap();
        for e in fs::read_dir(de.join(d)).unwrap().map(|e| e.unwrap().path()).filter(|e| e.is_file()) {
            fs::copy(&e, p.join(d).join(e.file_name().unwrap())).unwrap();
        }
    }
}
/// O formato dos arquivos não pode mudar: o histórico de quem já usa tem de abrir inteiro, e o que entra depois vai só no fim.
#[test]
fn historico_da_versao_0_6() {
    let p = Pasta::nova("antigo");
    antigo(&p.0);
    let janeiro = p.0.join("historico").join("2027-01-0001.clip");
    let antes = fs::read(&janeiro).unwrap();
    let mut c = Cofre::recuperar(&p.0, CODIGO_DO_ANTIGO).unwrap();
    assert_eq!(c.bytes_perdidos, 0);
    let (dez, jan) = (1_797_336_000_000, 1_798_804_800_000);
    let (um, dois, tres) = (r"C:\Programas\Um.exe", r"C:\Programas\Dois.exe", r"C:\Programas\Três.exe");
    let v: Vec<_> = c.entradas.iter().map(|e| (e.id, e.meta.quando, e.meta.origem.as_str(), e.meta.tipo, (e.meta.largura, e.meta.altura), e.meta.total, e.meta.resumo.as_str())).collect();
    assert_eq!(
        v,
        [
            (0x9dc0_e0a2_c9fc_d6f7, dez, um, Tipo::Texto, (0, 0), 23, "primeira cópia ✓ ação 😀"),
            (0xbe3a_fc30_5912_209f, dez + 1000, dois, Tipo::Texto, (0, 0), 11, "com formato"),
            (0x2419_0b81_9099_ccad, dez + 2000, "", Tipo::Imagem, (20, 10), 840, ""),
            // Esta só existe na pasta das grandes.
            (0xfedc_ba98_7654_3210, dez + 3000, tres, Tipo::Imagem, (30, 12), 1480, ""),
            (0x0123_4567_89ab_cdef, jan, tres, Tipo::Imagem, (30, 12), 1480, ""),
            (0x822e_f575_5d85_bd11, jan + 1000, um, Tipo::Texto, (0, 0), 6, "última"),
        ]
    );
    let ler = |i: usize| c.ler(c.entradas[i].id).unwrap();
    assert_eq!(ler(0), Copia::de_texto("primeira cópia ✓ ação 😀"));
    let mut formatada = Copia::de_texto("com formato");
    formatada.0.push(("HTML Format".into(), b"<b>com formato</b>".to_vec()));
    formatada.0.push(("Rich Text Format".into(), b"{\\rtf1 com formato}".to_vec()));
    assert_eq!(ler(1), formatada);
    for (i, cor) in [(2, [1, 2, 3, 0]), (3, [4, 5, 6, 0]), (4, [9, 8, 7, 0])] {
        assert!(ler(i).pega(IMAGEM).unwrap()[40..].chunks(4).all(|p| p == cor), "{i}");
    }
    let r = Permissoes::desempacotar(&c.ler_extra("programas.clip").unwrap());
    assert_eq!([um, dois, tres].map(|e| r.regra(e)), [Some(Regra::Permitido), Some(Regra::Barrado), Some(Regra::Monitor)]);
    // A conta que diz se é repetida continua dando o mesmo resultado.
    assert!(c.guardar(&Copia::de_texto("última"), "outro.exe", jan + 2000).unwrap().is_none());
    c.guardar(&Copia::de_texto("nova"), um, jan + 3000).unwrap().unwrap();
    drop(c);
    assert!(fs::read(&janeiro).unwrap().starts_with(&antes));
    // Aberto uma vez, a chave já é a da sua conta.
    let c = Cofre::abrir(&p.0).unwrap();
    assert_eq!((c.entradas.len(), c.bytes_perdidos), (7, 0));
    assert_eq!(c.ler(c.entradas[6].id).unwrap().texto().as_deref(), Some("nova"));
}
