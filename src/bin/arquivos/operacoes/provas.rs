//! As operações em arquivos de verdade, cada teste em uma pasta temporária só dele.
use super::*;
use std::fs;

/// A pasta de um teste. No fim, mesmo quando ele falha, ela some, e sai da Lixeira, de vez, só o que ele pôs lá.
pub struct Mesa(PathBuf);
impl Mesa {
    pub fn nova(nome: &str, arquivos: &[(&str, &str)]) -> Mesa {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // A pasta temporária pode vir com nomes curtos (`RUNNER~1`), e a Lixeira anota por extenso de onde cada um veio.
        let m = Mesa(por_extenso(&std::env::temp_dir()).join(format!("winshell-op-{nome}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&m.0);
        fs::create_dir_all(&m.0).unwrap();
        m.por(arquivos);
        m
    }
    /// Escreve arquivos; um nome com barra no fim é uma pasta vazia.
    pub fn por(&self, arquivos: &[(&str, &str)]) {
        for (n, texto) in arquivos {
            let p = self.join(n);
            if n.ends_with('/') {
                fs::create_dir_all(p).unwrap();
            } else {
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, texto).unwrap();
            }
        }
    }
    /// Tudo o que há aqui, em ordem: `pasta/` e `arquivo=conteúdo`.
    pub fn ver(&self) -> Vec<String> {
        fn olhar(d: &Path, antes: &str, v: &mut Vec<String>) {
            for e in fs::read_dir(longo(d)).unwrap().map(|e| e.unwrap()) {
                let n = format!("{antes}{}", e.file_name().to_string_lossy());
                if e.file_type().unwrap().is_dir() {
                    v.push(format!("{n}/"));
                    olhar(&e.path(), &format!("{n}/"), v);
                } else {
                    v.push(format!("{n}={}", texto(longo(&e.path()))));
                }
            }
        }
        let mut v = vec![];
        olhar(self, "", &mut v);
        v.sort();
        v
    }
    pub fn alvos(&self, nomes: &[&str]) -> Vec<Alvo> {
        nomes.iter().map(|n| Alvo::de(&self.caminho(n))).collect()
    }
    /// O caminho como o Windows escreve, com a barra dele.
    pub fn caminho(&self, n: &str) -> PathBuf {
        self.join(n.replace('/', "\\"))
    }
}
impl std::ops::Deref for Mesa {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}
impl Drop for Mesa {
    fn drop(&mut self) {
        let meus: Vec<_> = RECICLADOS.lock().unwrap_or_else(|e| e.into_inner()).extract_if(.., |p| de_onde_veio(p).is_some_and(|o| dentro(&self.0, &o))).collect();
        for p in meus {
            let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            let _ = fs::remove_file(anotacao(&p).unwrap());
        }
        // Um teste que falhou no meio pode ainda ter um arquivo aberto em outra linha.
        for _ in 0..40 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
/// De que itens desta pasta a Lixeira guarda o arquivo (`$R`) ou só a anotação (`$I`).
fn na_lixeira(d: &Path) -> (usize, usize) {
    let (mut inteiros, mut sobras) = (0, 0);
    for conta in fs::read_dir(r"C:\$Recycle.Bin").unwrap().flatten() {
        for a in fs::read_dir(conta.path()).into_iter().flatten().flatten() {
            let n = a.file_name().to_string_lossy().into_owned();
            let Some(resto) = n.strip_prefix("$I") else { continue };
            if fs::read(a.path()).ok().and_then(|b| origem_anotada(&b)).is_some_and(|o| dentro(d, &o)) {
                let inteiro = ha(&a.path().with_file_name(format!("$R{resto}")));
                inteiros += inteiro as usize;
                sobras += !inteiro as usize;
            }
        }
    }
    (inteiros, sobras)
}

fn obra() -> Obra {
    Obra { a: Default::default(), canal: None, dono: HWND::default(), lixeira: Default::default() }
}
pub fn faz(p: Pedido) -> Resultado {
    obra().fazer(p).ok().expect("perguntou sobre nomes repetidos")
}
fn levar(itens: Vec<Alvo>, para: PathBuf, mover: bool, conflito: Option<Conflito>) -> Resultado {
    faz(Pedido::Levar { itens, para, mover, conflito })
}
/// A mesa de sempre: o que há em `de` e o que já está em `para`.
fn de_para(nome: &str) -> Mesa {
    Mesa::nova(
        nome,
        &[("de/a.txt", "a"), ("de/b.txt", "b novo"), ("de/pasta/x.txt", "x novo"), ("de/pasta/y.txt", "y"), ("para/b.txt", "b"), ("para/pasta/x.txt", "x")],
    )
}
const TUDO: [&str; 3] = ["de/a.txt", "de/b.txt", "de/pasta"];

/// O próprio cuidado dos testes: nada fica na Lixeira da pessoa, nem do que um teste deixou lá, nem do que um Desfazer mandou.
#[test]
fn a_mesa_tira_da_lixeira_o_que_pos() {
    let m = Mesa::nova("mesa", &[("a.txt", "a"), ("b.txt", "b"), ("p/c.txt", "c")]);
    faz(Pedido::Excluir { itens: m.alvos(&["a.txt", "p"]), de_vez: false });
    let r = faz(Pedido::Criar { em: m.to_path_buf(), nome: "nova".into(), pasta: true });
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!((m.ver(), na_lixeira(&m)), (vec!["b.txt=b".to_string()], (3, 0)));
    let pasta = m.to_path_buf();
    drop(m);
    assert!(!pasta.exists());
    assert_eq!(na_lixeira(&pasta), (0, 0));
}

#[test]
fn plano_junta_pastas_e_conta_repetidos() {
    let m = de_para("plano");
    let (tudo, para) = (m.alvos(&TUDO), m.join("para"));
    let p = planejar(&tudo, &para, true, None, &Parar::default());
    assert_eq!(p.repetidos, 2);
    assert_eq!(p.nomes, ["b.txt", "x.txt"]);
    let p = planejar(&tudo, &para, true, Some(Conflito::Pular), &Parar::default());
    let n: Vec<_> = p.passos.iter().map(|p| p.alvo.nome.as_str()).collect();
    assert_eq!(n, ["a.txt", "y.txt"]);
    assert_eq!(p.limpar, [m.caminho("de/pasta")]);
    let p = planejar(&tudo, &para, false, Some(Conflito::Manter), &Parar::default());
    assert_eq!(p.passos[1].nome.as_deref(), Some("b (2).txt"));
    let p = planejar(&tudo, &m.join("de"), false, None, &Parar::default());
    assert_eq!(p.passos[2].nome.as_deref(), Some("pasta (2)"));
    assert!(planejar(&tudo, &m.join("de"), true, None, &Parar::default()).passos.is_empty());
    let p = planejar(&m.alvos(&["de"]), &m.caminho("de/pasta"), true, None, &Parar::default());
    assert_eq!((p.passos.len(), p.erros.len()), (0, 1));
}
/// Listar pastas enormes pode levar minutos: cancelar tem de valer já ali, sem depois perguntar o que fazer com os repetidos.
#[test]
fn cancelar_enquanto_ainda_faz_o_plano() {
    let m = de_para("plano cancelado");
    let antes = m.ver();
    for mover in [false, true] {
        for conflito in [None, Some(Conflito::Substituir), Some(Conflito::Manter), Some(Conflito::Pular)] {
            let o = obra();
            o.a.parar.parar();
            let r = o.fazer(Pedido::Levar { itens: m.alvos(&TUDO), para: m.join("para"), mover, conflito });
            let r = r.ok().expect("perguntou depois de cancelado");
            assert!(r.cancelado && r.feitos == 0 && r.erros.is_empty() && r.voltas.is_empty());
            assert_eq!(m.ver(), antes);
        }
    }
}
#[test]
fn copia_com_troca_e_desfaz() {
    let m = de_para("copia");
    let antes = m.ver();
    let pedido = Pedido::Levar { itens: m.alvos(&TUDO), para: m.join("para"), mover: false, conflito: None };
    assert_eq!(obra().fazer(pedido).err().unwrap().quantos, 2);
    let r = levar(m.alvos(&TUDO), m.join("para"), false, Some(Conflito::Substituir));
    assert_eq!((r.feitos, &r.erros[..]), (4, &[][..]));
    assert_eq!(m.ver()[6..], ["para/", "para/a.txt=a", "para/b.txt=b novo", "para/pasta/", "para/pasta/x.txt=x novo", "para/pasta/y.txt=y"]);
    let v = faz(Pedido::Desfazer(r.voltas));
    assert_eq!((v.erros, m.ver()), (vec![], antes));
}
#[test]
fn move_renomeia_e_desfaz() {
    let m = de_para("move");
    let antes = m.ver();
    let r = levar(m.alvos(&TUDO), m.join("para"), true, Some(Conflito::Manter));
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(
        m.ver(),
        [
            "de/",
            "para/",
            "para/a.txt=a",
            "para/b (2).txt=b novo",
            "para/b.txt=b",
            "para/pasta/",
            "para/pasta/x (2).txt=x novo",
            "para/pasta/x.txt=x",
            "para/pasta/y.txt=y"
        ]
    );
    let v = faz(Pedido::Desfazer(r.voltas));
    assert_eq!((v.erros, m.ver()), (vec![], antes.clone()));
    let nomes = ["Ação.txt", "B.txt"].map(String::from);
    let r = faz(Pedido::Renomear(m.alvos(&TUDO[..2]).into_iter().zip(nomes).collect()));
    assert_eq!((r.feitos, r.erros), (2, vec![]));
    assert_eq!(m.ver()[1..3], ["de/Ação.txt=a", "de/B.txt=b novo"].map(String::from));
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
#[test]
fn exclui_e_volta_da_lixeira() {
    let m = de_para("lixo");
    let antes = m.ver();
    let r = faz(Pedido::Excluir { itens: m.alvos(&["de/a.txt", "de/pasta"]), de_vez: false });
    assert_eq!((r.feitos, r.erros.len(), r.voltas.len()), (2, 0, 2), "{:?}", r.erros);
    assert!(!m.join("de/a.txt").exists());
    let v = faz(Pedido::Desfazer(r.voltas));
    assert_eq!((v.erros, m.ver()), (vec![], antes));
    let r = faz(Pedido::Excluir { itens: m.alvos(&["de/a.txt"]), de_vez: true });
    assert_eq!((r.feitos, r.voltas.len()), (1, 0));
    assert!(!m.join("de/a.txt").exists() && na_lixeira(&m).0 == 0);
}
#[test]
fn arquivo_em_uso_e_criar() {
    use std::os::windows::fs::OpenOptionsExt;
    let m = de_para("uso");
    let preso = fs::OpenOptions::new().read(true).share_mode(1).open(m.join("de/a.txt")).unwrap();
    let r = faz(Pedido::Excluir { itens: m.alvos(&TUDO[..2]), de_vez: true });
    assert_eq!(r.erros, [("a.txt".to_string(), "outro programa está usando".to_string())]);
    assert!(m.join("de/a.txt").exists() && !m.join("de/b.txt").exists());
    drop(preso);
    let r = faz(Pedido::Criar { em: m.join("de"), nome: "pasta".into(), pasta: true });
    assert_eq!(r.criados, [m.join("de").join("pasta (2)")]);
    let o = obra();
    o.a.parar.parar();
    let r = o.fazer(Pedido::Levar { itens: m.alvos(&TUDO[..1]), para: m.caminho("de/pasta"), mover: false, conflito: None }).ok().unwrap();
    assert!(r.cancelado && r.erros.is_empty() && !m.join("de/pasta/a.txt").exists());
}

// Nomes repetidos no mesmo pedido ------------------------------------------------------------------------------------
/// Dois arquivos de mesmo nome, vindos de pastas diferentes: antes um passava por cima do outro, e ao mover ele sumia de vez.
#[test]
fn dois_de_mesmo_nome_chegam_os_dois() {
    for mover in [false, true] {
        let m = Mesa::nova(
            "gemeos",
            &[("1/nota.txt", "um"), ("2/NOTA.txt", "dois"), ("3/nota (2).txt", "três"), ("1/fotos/a", "a1"), ("2/fotos/a", "a2"), ("para/", "")],
        );
        let antes = m.ver();
        let r = levar(m.alvos(&["1/nota.txt", "2/NOTA.txt", "3/nota (2).txt", "1/fotos", "2/fotos"]), m.join("para"), mover, None);
        assert_eq!((r.feitos, r.erros), (5, vec![]));
        let l: Vec<_> = m.ver().into_iter().filter(|n| n.starts_with("para/")).collect();
        // O número não toma o nome de quem também vem.
        assert_eq!(
            l,
            [
                "para/",
                "para/NOTA (3).txt=dois",
                "para/fotos (2)/",
                "para/fotos (2)/a=a2",
                "para/fotos/",
                "para/fotos/a=a1",
                "para/nota (2).txt=três",
                "para/nota.txt=um"
            ]
        );
        let v = faz(Pedido::Desfazer(r.voltas));
        assert_eq!((v.erros, m.ver()), (vec![], antes));
    }
}
/// Juntar pastas com "manter os dois": o número dado ao repetido não pode ser o nome de outro arquivo que também vem.
#[test]
fn manter_os_dois_nao_engole_o_vizinho() {
    for mover in [false, true] {
        let m = Mesa::nova("vizinho", &[("de/p/x.txt", "x novo"), ("de/p/x (2).txt", "x2 novo"), ("para/p/x.txt", "x velho")]);
        let r = levar(m.alvos(&["de/p"]), m.join("para"), mover, Some(Conflito::Manter));
        assert_eq!((r.feitos, r.erros), (2, vec![]));
        let l: Vec<_> = m.ver().into_iter().filter(|n| n.starts_with("para/p/x")).collect();
        assert_eq!(l, ["para/p/x (2).txt=x2 novo", "para/p/x (3).txt=x novo", "para/p/x.txt=x velho"]);
    }
}
/// Duas pastas de mesmo nome que se juntam à que já existe: os arquivos iguais entre elas também ficam.
#[test]
fn duas_pastas_iguais_se_juntam_sem_perder() {
    let m = Mesa::nova("juntas", &[("1/p/a", "a1"), ("1/p/s/b", "b1"), ("2/p/a", "a2"), ("2/p/s/b", "b2"), ("para/p/z", "z")]);
    let r = levar(m.alvos(&["1/p", "2/p"]), m.join("para"), true, None);
    assert_eq!((r.feitos, r.erros), (4, vec![]));
    assert_eq!(
        m.ver(),
        ["1/", "2/", "para/", "para/p/", "para/p/a (2)=a2", "para/p/a=a1", "para/p/s (2)/", "para/p/s (2)/b=b2", "para/p/s/", "para/p/s/b=b1", "para/p/z=z"]
    );
}
/// Uma pasta nunca toma o lugar de um arquivo, nem o contrário, responda você o que responder: ficam os dois, ou nada muda.
#[test]
fn pasta_e_arquivo_de_mesmo_nome() {
    for mover in [false, true] {
        for resposta in [Conflito::Substituir, Conflito::SubstituirDeVez, Conflito::Manter, Conflito::Pular] {
            let m = Mesa::nova(
                "pasta contra arquivo",
                &[("de/x/z.txt", "z"), ("de/y", "novo"), ("de/p/w/k.txt", "k"), ("para/x", "velho"), ("para/y/w.txt", "w"), ("para/p/w", "de dentro")],
            );
            let antes = m.ver();
            let r = levar(m.alvos(&["de/x", "de/y", "de/p"]), m.join("para"), mover, Some(resposta));
            let la: Vec<_> = m.ver().into_iter().filter(|n| n.starts_with("para/") && n != "para/").collect();
            let velhos = ["para/p/", "para/p/w=de dentro", "para/x=velho", "para/y/", "para/y/w.txt=w"];
            assert!(velhos.iter().all(|n| la.iter().any(|l| l == n)), "{la:?}");
            assert!(r.erros.is_empty() && r.trocas.is_empty() && r.sem_lixeira.is_empty(), "{:?}", r.erros);
            if resposta == Conflito::Pular {
                assert_eq!((r.feitos, la.len()), (0, velhos.len()));
                // A pasta que se juntou à outra ficou com o que foi pulado.
                assert_eq!(m.ver(), antes);
                continue;
            }
            let novos = ["para/p/w (2)/", "para/p/w (2)/k.txt=k", "para/x (2)/", "para/x (2)/z.txt=z", "para/y (2)=novo"];
            assert_eq!((r.feitos, la.len()), (3, velhos.len() + novos.len()), "{la:?}");
            assert!(novos.iter().all(|n| la.iter().any(|l| l == n)), "{la:?}");
            assert_eq!(m.ver().iter().any(|n| n.ends_with(".txt=z") && n.starts_with("de/")), !mover);
            faz(Pedido::Desfazer(r.voltas));
            assert_eq!(m.ver(), antes);
        }
    }
}
/// Uma miniatura, o antivírus, a nossa prévia ou a música que acabou de parar seguram o arquivo só por um instante. O Windows espera um pouco ao
/// renomear e ao mover; excluir e substituir precisam esperar também, ou escolher uma foto e apertar Delete logo em seguida dá erro.
#[test]
fn preso_por_um_instante() {
    let m = Mesa::nova("instante", &[("a.txt", "a"), ("p/b.txt", "b"), ("q/d/e.txt", "e"), ("de/c.txt", "novo"), ("c.txt", "velho")]);
    let excluir = |n: &str| Pedido::Excluir { itens: m.alvos(&[n]), de_vez: false };
    let trocar = Pedido::Levar { itens: m.alvos(&["de/c.txt"]), para: m.to_path_buf(), mover: true, conflito: Some(Conflito::Substituir) };
    // O último de cada linha: quem abriu deixa apagar? Mesmo assim a pasta em que ele está não sai do lugar.
    for (aberto, pedido, deixa) in [("a.txt", excluir("a.txt"), false), ("p/b.txt", excluir("p"), false), ("q/d/e.txt", excluir("q"), true), ("c.txt", trocar, false)] {
        let f = if deixa { fs::File::open(m.join(aberto)).unwrap() } else { preso(m.join(aberto)) };
        let solta = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            drop(f);
        });
        let r = faz(pedido);
        assert_eq!((r.feitos, r.erros), (1, vec![]), "{aberto}");
        solta.join().unwrap();
    }
    assert_eq!(m.ver(), ["c.txt=novo", "de/"]);
}
/// Quem não solta: nada muda, e o motivo é o verdadeiro, não a falta de uma permissão que ninguém pode dar.
#[test]
fn pasta_com_um_aberto_dentro_fica() {
    let m = Mesa::nova("aberto dentro", &[("p/a.txt", "a"), ("p/q/b.txt", "b"), ("c.txt", "c")]);
    let antes = m.ver();
    let aberto = fs::File::open(m.join("p/q/b.txt")).unwrap();
    let r = faz(Pedido::Excluir { itens: m.alvos(&["p", "c.txt"]), de_vez: false });
    assert_eq!((r.feitos, r.erros), (1, vec![("p".to_string(), motivo(EM_USO))]));
    drop(aberto);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// Apagar "x", criar outro "x", apagar de novo e restaurar os dois: antes o segundo passava por cima do primeiro.
#[test]
fn dois_de_mesmo_nome_voltam_da_lixeira() {
    let m = Mesa::nova("voltam", &[("x.txt", "primeiro")]);
    let mut voltas = faz(Pedido::Excluir { itens: m.alvos(&["x.txt"]), de_vez: false }).voltas;
    m.por(&[("x.txt", "segundo")]);
    voltas.extend(faz(Pedido::Excluir { itens: m.alvos(&["x.txt"]), de_vez: false }).voltas);
    let itens = voltas.into_iter().map(|v| match v {
        Volta::Restaurar { pidl, para } => (Alvo { caminho: para.clone(), nome: "x.txt".into(), pasta: false, tam: 0, pidl: Some(pidl) }, para),
        v => panic!("{v:?}"),
    });
    let r = faz(Pedido::Restaurar(itens.collect()));
    assert_eq!((r.feitos, r.erros), (2, vec![]));
    assert_eq!(m.ver(), ["x (2).txt=segundo", "x.txt=primeiro"]);
}
/// Com as extensões escondidas no Windows, a Lixeira pode mostrar "$x.gz" como "$x". Ele volta com o nome inteiro, que está anotado lá.
#[test]
fn volta_da_lixeira_com_o_nome_inteiro() {
    let m = Mesa::nova("nome inteiro", &[("p/$x.gz", "a")]);
    let antes = m.ver();
    let r = faz(Pedido::Excluir { itens: m.alvos(&["p/$x.gz"]), de_vez: false });
    let [Volta::Restaurar { pidl, .. }] = &r.voltas[..] else { panic!("{:?}", r.voltas) };
    let alvo = Alvo { caminho: onde_esta(pidl), nome: "$x".into(), pasta: false, tam: 1, pidl: Some(pidl.clone()) };
    let r = faz(Pedido::Restaurar(vec![(alvo, m.join("p/$x"))]));
    assert_eq!((r.feitos, r.erros, m.ver()), (1, vec![], antes));
}
/// Uma página salva tem ao lado a pasta com as imagens. O Windows leva as duas juntas sem dizer, e passava por cima da pasta da página que já estava lá.
#[test]
fn pagina_salva_nao_arrasta_a_pasta_dela() {
    for mover in [false, true] {
        let m = Mesa::nova("pagina", &[("de/p.htm", "nova"), ("de/p_files/i", "i nova"), ("para/p.htm", "velha"), ("para/p_files/i", "i velha")]);
        let r = levar(m.alvos(&["de/p.htm"]), m.join("para"), mover, Some(Conflito::Manter));
        assert_eq!((r.feitos, r.erros), (1, vec![]));
        let l: Vec<_> = m.ver().into_iter().filter(|n| !n.ends_with('/')).collect();
        let resto = ["de/p_files/i=i nova", "para/p (2).htm=nova", "para/p.htm=velha", "para/p_files/i=i velha"];
        assert_eq!(l[mover as usize ^ 1..], resto);
    }
    // Excluir de vez é só o que a pergunta disse.
    let m = Mesa::nova("pagina", &[("p.htm", "nova"), ("p_files/i", "i nova")]);
    faz(Pedido::Excluir { itens: m.alvos(&["p.htm"]), de_vez: true });
    assert_eq!(m.ver(), ["p_files/", "p_files/i=i nova"]);
}

// Renomear ----------------------------------------------------------------------------------------------------------
pub fn preso(p: PathBuf) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap()
}
fn renomear(m: &Mesa, v: &[(&str, &str)]) -> Resultado {
    faz(Pedido::Renomear(v.iter().map(|(de, para)| (Alvo::de(&m.caminho(de)), para.to_string())).collect()))
}
/// Os nomes de quem ficou de fora.
fn de_fora(r: &Resultado) -> Vec<&str> {
    r.erros.iter().map(|e| e.0.as_str()).collect()
}
/// "Renomear vários" por cima de um arquivo que não fazia parte apagava esse arquivo de vez.
#[test]
fn renomear_nao_passa_por_cima_de_ninguem() {
    let m = Mesa::nova("cima", &[("a.jpg", "a"), ("b.jpg", "b"), ("F (1).jpg", "de outro"), ("p/1", "1"), ("q/2", "2")]);
    let antes = m.ver();
    let r = renomear(&m, &[("a.jpg", "F (1).jpg"), ("b.jpg", "F (2).jpg"), ("p", "Q")]);
    assert_eq!((r.feitos, de_fora(&r)), (1, vec!["a.jpg", "p"]));
    assert_eq!(r.erros[0].1, "já existe um com esse nome");
    assert_eq!(m.ver(), ["F (1).jpg=de outro", "F (2).jpg=b", "a.jpg=a", "p/", "p/1=1", "q/", "q/2=2"]);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
    // Dois querem o mesmo nome: o primeiro leva.
    let r = renomear(&m, &[("a.jpg", "c.jpg"), ("b.jpg", "C.JPG")]);
    assert_eq!((r.feitos, de_fora(&r)), (1, vec!["b.jpg"]));
    assert_eq!(m.ver()[1..3], ["b.jpg=b", "c.jpg=a"]);
}
/// Os nomes andam uma casa, trocam entre si ou dão a volta: cada conteúdo tem de chegar ao nome pedido, e o Desfazer, ao de antes.
#[test]
fn renomear_em_fila_e_em_circulo() {
    let m = Mesa::nova("fila", &[("P 1", "1"), ("P 2", "2"), ("P 3", "3"), ("x", "x"), ("y", "y"), ("i/", ""), ("j/f", "f"), ("só.txt", "s")]);
    let antes = m.ver();
    let fila = [("P 1", "P 2"), ("P 2", "P 3"), ("P 3", "P 4")];
    let trocas = [("x", "y"), ("y", "x"), ("i", "j"), ("j", "i"), ("só.txt", "SÓ.txt")];
    let r = renomear(&m, &[&fila[..], &trocas].concat());
    assert_eq!((r.feitos, r.erros), (8, vec![]));
    assert_eq!(m.ver(), ["P 2=1", "P 3=2", "P 4=3", "SÓ.txt=s", "i/", "i/f=f", "j/", "x=y", "y=x"]);
    let v = faz(Pedido::Desfazer(r.voltas));
    assert_eq!((v.feitos, v.erros, m.ver()), (8, vec![], antes.clone()));
    let r = renomear(&m, &[("P 1", "P 2"), ("P 2", "P 3"), ("P 3", "P 1")]);
    assert_eq!((r.feitos, r.erros, &m.ver()[..3]), (3, vec![], &["P 1=3", "P 2=1", "P 3=2"].map(String::from)[..]));
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// Um deles está aberto em outro programa: quem esperava o nome dele também fica, e ninguém fica com um nome inventado.
#[test]
fn renomear_com_um_preso_no_meio() {
    let m = Mesa::nova("fila preso", &[("1", "um"), ("2", "dois"), ("3", "três"), ("x", "x"), ("y", "y"), ("z", "z")]);
    let antes = m.ver();
    let (a, b) = (preso(m.join("2")), preso(m.join("y")));
    let r = renomear(&m, &[("1", "2"), ("2", "3"), ("3", "4"), ("x", "y"), ("y", "x"), ("z", "w")]);
    drop((a, b));
    let mut fora = de_fora(&r);
    fora.sort();
    assert_eq!((r.feitos, fora), (2, vec!["1", "2", "x", "y"]));
    assert_eq!(m.ver(), ["1=um", "2=dois", "4=três", "w=z", "x=x", "y=y"]);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// Um número de 0 a `n` - 1, sempre a mesma sequência.
fn dados(semente: u64) -> impl FnMut(usize) -> usize {
    let mut s = semente;
    move |n| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as usize % n
    }
}
/// A conta de quem pode ir, em milhares de pedidos ao acaso, sobre um disco de mentira.
#[test]
fn a_vez_de_cada_nome() {
    let mut dado = dados(3);
    for _ in 0..5000 {
        let n = 1 + dado(8);
        let quantos = 1 + dado(n);
        // O nome de cada um no disco; os `quantos` primeiros são os pedidos.
        let mut disco: Vec<String> = (0..n).map(|i| format!("n{i}")).collect();
        let pedido: Vec<String> = (0..quantos).map(|_| format!("n{}", dado(10))).collect();
        let mut faltam: Vec<usize> = (0..quantos).collect();
        let mut fora = vec![];
        while !faltam.is_empty() {
            let pares: Vec<_> = faltam.iter().map(|i| (disco[*i].clone(), pedido[*i].clone())).collect();
            let vez = quem_pode(&pares, |k| disco.contains(&pares[k].1));
            let todos = vez.vao.len() + vez.recusados.len();
            assert!(todos == pares.len() || (todos < pares.len() && vez.circulo.is_some()), "{pares:?} {vez:?}");
            for k in &vez.vao {
                let i = faltam[*k];
                assert!(disco[i] == pedido[i] || !disco.contains(&pedido[i]), "{i} passou por cima: {disco:?} {pedido:?}");
                disco[i] = pedido[i].clone();
            }
            for k in &vez.recusados {
                // Só fica de fora quem quer o nome de alguém que continua lá, ou que outro já pediu.
                let (i, p) = (faltam[*k], &pares[*k].1);
                assert!((0..n).any(|j| j != i && disco[j] == *p) || pares.iter().filter(|x| x.1 == *p).count() > 1, "{disco:?} {pedido:?}");
                fora.push(i);
            }
            if let (true, Some(k)) = (vez.vao.is_empty(), vez.circulo) {
                disco[faltam[k]] = format!("provisório {k}");
            }
            faltam = faltam.iter().enumerate().filter(|(k, _)| !vez.vao.contains(k) && !vez.recusados.contains(k)).map(|(_, i)| *i).collect();
        }
        for i in (0..quantos).filter(|i| !fora.contains(i)) {
            assert_eq!(disco[i], pedido[i]);
        }
        assert_eq!(disco.iter().collect::<HashSet<_>>().len(), n, "dois com o mesmo nome: {disco:?}");
    }
}
/// Nomes ao acaso, com arquivos de fora e um preso: nenhum conteúdo some, nenhum nome sai diferente do pedido, e o Desfazer devolve tudo.
#[test]
fn renomear_ao_acaso_nao_perde_nada() {
    let m = Mesa::nova("acaso nomes", &[]);
    let mut dado = dados(7);
    for rodada in 0..12 {
        let _ = fs::remove_dir_all(&*m);
        let nomes: Vec<String> = (0..7).map(|i| format!("n{i}")).collect();
        let n = 3 + dado(5).min(4);
        for (i, nome) in nomes[..n].iter().enumerate() {
            m.por(&[(nome, &format!("c{i}"))]);
        }
        let antes = m.ver();
        // Os `quantos` primeiros são os escolhidos; os outros estão só no caminho.
        let quantos = 1 + dado(n);
        let pedido: Vec<(String, String)> = (0..quantos).map(|i| (nomes[i].clone(), if dado(6) == 0 { nomes[i].to_uppercase() } else { nomes[dado(7)].clone() })).collect();
        let p: Vec<(&str, &str)> = pedido.iter().map(|(a, b)| (a.as_str(), b.as_str())).filter(|(a, b)| a != b).collect();
        let trava = (dado(3) == 0).then(|| preso(m.join(&nomes[dado(n)])));
        let r = renomear(&m, &p);
        drop(trava);
        let depois = m.ver();
        let conteudos = |v: &[String]| {
            let mut c: Vec<String> = v.iter().map(|l| l.split('=').nth(1).unwrap().into()).collect();
            c.sort();
            c
        };
        assert_eq!(conteudos(&depois), conteudos(&antes), "rodada {rodada}: {p:?}");
        assert_eq!(r.feitos + r.erros.len(), p.len(), "rodada {rodada}: {p:?} {:?}", r.erros);
        for (i, nome) in nomes[..n].iter().enumerate() {
            let pedido = p.iter().find(|x| x.0 == nome).map_or(nome.as_str(), |x| x.1);
            let fora = de_fora(&r).contains(&nome.as_str());
            let quer = format!("{}=c{i}", if fora { nome } else { pedido });
            assert!(depois.contains(&quer), "rodada {rodada}: {p:?} deu {depois:?}, sem {quer}");
        }
        let v = faz(Pedido::Desfazer(r.voltas));
        assert_eq!((v.erros, m.ver()), (vec![], antes), "rodada {rodada}: {p:?}");
    }
}

// A Lixeira ----------------------------------------------------------------------------------------------------------
/// Um arquivo de `tam` bytes que não ocupa quase nada: o resto é um buraco.
fn esparso(p: &Path, tam: u64) {
    use std::os::windows::io::AsRawHandle;
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let f = fs::File::create(p).unwrap();
    let mut n = 0;
    unsafe {
        windows::Win32::System::IO::DeviceIoControl(HANDLE(f.as_raw_handle()), windows::Win32::System::Ioctl::FSCTL_SET_SPARSE, None, 0, None, 0, Some(&mut n), None)
    }
    .unwrap();
    f.set_len(tam).unwrap();
}
/// Uma pasta como as do OneDrive: tem a marca de desvio, mas não leva a outro lugar.
pub fn pasta_da_nuvem(d: &Path) {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    let marcas = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let f = fs::OpenOptions::new().access_mode(GENERIC_WRITE.0).custom_flags(marcas.0).open(d).unwrap();
    // O tipo (o bit 0x1000_0000 deixa a pasta ter coisas dentro), o tamanho do dado, um GUID qualquer e o dado.
    let b = [&0x1000_0042u32.to_le_bytes()[..], &4u32.to_le_bytes(), &[7; 16], &[1, 2, 3, 4]].concat();
    let r = unsafe {
        windows::Win32::System::IO::DeviceIoControl(
            HANDLE(f.as_raw_handle()),
            windows::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT,
            Some(b.as_ptr() as _),
            b.len() as u32,
            None,
            0,
            None,
            None,
        )
    };
    r.unwrap();
}
/// Uma pasta com uma subpasta do OneDrive e uma junção que dá voltas: a primeira é de verdade, a segunda não leva a nada novo.
pub fn com_onedrive(nome: &str) -> Mesa {
    let m = Mesa::nova(nome, &[("raiz/solto.txt", "12"), ("raiz/Documentos/contrato.txt", "345"), ("raiz/Documentos/2026/nota.txt", "6789")]);
    pasta_da_nuvem(&m.join("raiz/Documentos"));
    juncao(&m.join("raiz/Documentos/volta"), &m.join("raiz"));
    m
}
pub fn juncao(elo: &Path, alvo: &Path) {
    let barras = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let s = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &barras(elo), &barras(alvo)]).output().unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
}
fn nomes(v: &[Alvo]) -> Vec<&str> {
    v.iter().map(|a| a.nome.as_str()).collect()
}
/// O que não cabe na Lixeira era apagado de vez, e o aviso dizia que tinha ido para ela.
#[test]
fn o_que_nao_cabe_na_lixeira_fica_onde_esta() {
    let m = Mesa::nova("cabe", &[("a.txt", "a"), ("p/b.txt", "b"), ("z.txt", "z")]);
    esparso(&m.join("enorme.bin"), 2 << 40);
    esparso(&m.join("cheia/enorme.bin"), 2 << 40);
    let antes: Vec<_> = m.ver().into_iter().filter(|n| !n.contains("enorme")).collect();
    let r = faz(Pedido::Excluir { itens: m.alvos(&["a.txt", "enorme.bin", "p", "cheia", "z.txt"]), de_vez: false });
    assert_eq!((r.feitos, r.erros, nomes(&r.sem_lixeira)), (3, vec![], vec!["enorme.bin", "cheia"]));
    assert!(ha(&m.join("enorme.bin")) && ha(&m.join("cheia/enorme.bin")));
    assert_eq!(na_lixeira(&m).0, 3);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver().into_iter().filter(|n| !n.contains("enorme")).collect::<Vec<_>>(), antes);
}
/// Cada tipo de item vai inteiro e volta igual; o que não vai fica no lugar, com o motivo.
#[test]
fn a_lixeira_guarda_inteiro_ou_diz_por_que_nao() {
    let m = Mesa::nova("inteiro", &[("so leitura.txt", "l"), ("oculto.txt", "o"), ("alvo/dentro.txt", "d"), ("aberto.txt", "x"), ("com aberto/y.txt", "y")]);
    let fundo = (0..12).fold(m.join("fundo"), |p, _| p.join("uma pasta de nome comprido"));
    fs::create_dir_all(longo(&fundo)).unwrap();
    fs::write(longo(&fundo.join("f.txt")), "f").unwrap();
    let marcar = |n: &str, a: FILE_FLAGS_AND_ATTRIBUTES| unsafe { SetFileAttributesW(&largo(&m.join(n)), a) }.unwrap();
    marcar("so leitura.txt", FILE_ATTRIBUTE_READONLY);
    marcar("oculto.txt", FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
    juncao(&m.join("elo"), &m.join("alvo"));
    let (a, b) = (preso(m.join("aberto.txt")), preso(m.join("com aberto/y.txt")));
    let itens = m.alvos(&["so leitura.txt", "aberto.txt", "oculto.txt", "fundo", "com aberto", "elo", "sumiu.txt"]);
    let r = faz(Pedido::Excluir { itens, de_vez: false });
    drop((a, b));
    assert_eq!((r.feitos, r.sem_lixeira.len(), na_lixeira(&m).0), (4, 0, 4));
    let uso = "outro programa está usando".to_string();
    assert_eq!(r.erros, [("aberto.txt".into(), uso.clone()), ("com aberto".into(), uso), ("sumiu.txt".into(), "não existe mais".into())]);
    // A junção vai sozinha: o que ela mostra não é dela.
    assert_eq!(m.ver(), ["aberto.txt=x", "alvo/", "alvo/dentro.txt=d", "com aberto/", "com aberto/y.txt=y"]);
    let v = faz(Pedido::Desfazer(r.voltas));
    assert_eq!((v.feitos, v.erros), (4, vec![]));
    assert_eq!(fs::read_to_string(longo(&fundo.join("f.txt"))).unwrap(), "f");
    assert!(fs::symlink_metadata(m.join("elo")).unwrap().file_type().is_symlink() && ha(&m.join("elo/dentro.txt")));
    assert!(fs::metadata(m.join("so leitura.txt")).unwrap().permissions().readonly());
    marcar("so leitura.txt", FILE_ATTRIBUTE_NORMAL);
}
/// Escolher uma pasta e o que está dentro dela (na busca é comum): tudo vai uma vez só, sem reclamar do que já foi junto.
#[test]
fn excluir_a_pasta_e_o_que_ha_nela() {
    let m = Mesa::nova("aninhado", &[("p/a.txt", "a"), ("p/s/b.txt", "b"), ("pa.txt", "fora")]);
    let antes = m.ver();
    let r = faz(Pedido::Excluir { itens: m.alvos(&["p/a.txt", "p", "p/s/b.txt", "p", "pa.txt"]), de_vez: false });
    assert_eq!((r.feitos, r.erros, m.ver()), (2, vec![], vec![]));
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
#[test]
fn cancelar_a_exclusao_deixa_o_resto() {
    let m = Mesa::nova("cancelar", &[("a.txt", "a")]);
    let o = obra();
    o.a.parar.parar();
    let r = o.fazer(Pedido::Excluir { itens: m.alvos(&["a.txt"]), de_vez: false }).ok().unwrap();
    assert_eq!((r.feitos, r.cancelado, r.erros, m.ver()), (0, true, vec![], vec!["a.txt=a".to_string()]));
}

// Substituir ---------------------------------------------------------------------------------------------------------
fn texto(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap_or_else(|_| "?".into())
}
/// O novo não pôde vir (aberto em outro programa): antes, o antigo já tinha ido para a Lixeira e ninguém ficava no lugar.
#[test]
fn substituir_so_tira_o_antigo_quando_o_novo_chegou() {
    for mover in [false, true] {
        let m = Mesa::nova("troca presa", &[("de/a.txt", "a novo"), ("de/b.txt", "b novo"), ("para/a.txt", "a velho"), ("para/b.txt", "b velho")]);
        let antes = m.ver();
        let aberto = preso(m.join("de/a.txt"));
        let r = levar(m.alvos(&["de/a.txt", "de/b.txt"]), m.join("para"), mover, Some(Conflito::Substituir));
        drop(aberto);
        assert_eq!((r.feitos, r.erros), (1, vec![("a.txt".into(), "outro programa está usando".into())]));
        assert_eq!([texto(m.join("para/a.txt")), texto(m.join("para/b.txt"))], ["a velho", "b novo"]);
        faz(Pedido::Desfazer(r.voltas));
        assert_eq!(m.ver(), antes);
    }
}
/// O antigo é que está aberto: ele fica, e o novo nem vem ocupar o disco com outro nome.
#[test]
fn substituir_um_arquivo_aberto_nao_muda_nada() {
    for mover in [false, true] {
        let m = Mesa::nova("antigo preso", &[("de/a.txt", "a novo"), ("de/b.txt", "b novo"), ("para/a.txt", "a velho"), ("para/b.txt", "b velho")]);
        let antes = m.ver();
        let aberto = preso(m.join("para/a.txt"));
        let r = levar(m.alvos(&["de/a.txt", "de/b.txt"]), m.join("para"), mover, Some(Conflito::Substituir));
        drop(aberto);
        assert_eq!((r.feitos, de_fora(&r)), (1, vec!["a.txt"]));
        assert!(!ha(&m.join("para/a (2).txt")) && texto(m.join("para/a.txt")) == "a velho" && texto(m.join("de/a.txt")) == "a novo");
        faz(Pedido::Desfazer(r.voltas));
        assert_eq!(m.ver(), antes);
    }
}
/// Dois de mesmo nome sobre um que já está lá: o primeiro troca, o segundo fica ao lado, e o antigo volta com o Desfazer.
#[test]
fn substituir_com_dois_de_mesmo_nome() {
    let m = Mesa::nova("troca dupla", &[("1/a.txt", "um"), ("2/a.txt", "dois"), ("para/a.txt", "velho"), ("para/a (2).txt", "vizinho")]);
    let antes = m.ver();
    let r = levar(m.alvos(&["1/a.txt", "2/a.txt"]), m.join("para"), true, Some(Conflito::Substituir));
    assert_eq!((r.feitos, r.erros), (2, vec![]));
    assert_eq!(m.ver()[3..], ["para/a (2).txt=vizinho", "para/a (3).txt=dois", "para/a.txt=um"].map(String::from));
    assert_eq!(na_lixeira(&m).0, 1);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// O antigo não cabe na Lixeira: sem licença ele não some. Ficam os dois, e a pergunta vem depois.
#[test]
fn substituir_o_que_nao_cabe_na_lixeira_pergunta() {
    let m = Mesa::nova("troca enorme", &[("de/f.bin", "novo"), ("de/g.bin", "g novo"), ("para/g.bin", "g velho")]);
    esparso(&m.join("para/f.bin"), 2 << 40);
    let r = levar(m.alvos(&["de/f.bin", "de/g.bin"]), m.join("para"), false, Some(Conflito::Substituir));
    assert_eq!((r.feitos, r.erros), (2, vec![]));
    let troca = Troca { novo: m.caminho("para/f (2).bin"), antigo: m.caminho("para/f.bin") };
    assert_eq!(r.trocas, [troca.clone()]);
    assert_eq!(fs::metadata(&troca.antigo).unwrap().len(), 2 << 40);
    assert_eq!([texto(troca.novo.clone()), texto(m.join("para/g.bin"))], ["novo", "g novo"]);
    // "Excluir de vez": o antigo sai e o novo fica com o nome. Desfazer só devolve o nome de chegada.
    let t = faz(Pedido::Trocar(r.trocas));
    assert_eq!((t.feitos, t.erros, t.criados), (1, vec![], vec![troca.antigo.clone()]));
    assert!(texto(troca.antigo.clone()) == "novo" && !ha(&troca.novo));
    faz(Pedido::Desfazer(t.voltas));
    assert!(texto(troca.novo) == "novo" && !ha(&troca.antigo));
}
/// Onde não há Lixeira a pergunta já avisa, e quem escolhe substituir assim não ouve outra.
#[test]
fn substituir_de_vez_troca_sem_perguntar_de_novo() {
    let m = Mesa::nova("troca de vez", &[("de/f.bin", "novo"), ("de/g.bin", "g novo"), ("para/g.bin", "g velho")]);
    esparso(&m.join("para/f.bin"), 2 << 40);
    let r = levar(m.alvos(&["de/f.bin", "de/g.bin"]), m.join("para"), true, Some(Conflito::SubstituirDeVez));
    assert_eq!((r.feitos, r.erros, r.trocas.len()), (2, vec![], 0));
    assert_eq!(m.ver(), ["de/", "para/", "para/f.bin=novo", "para/g.bin=g novo"]);
    // O que cabe na Lixeira vai para ela mesmo assim.
    assert_eq!(na_lixeira(&m).0, 1);
    assert!(tem_lixeira(&m) && tem_lixeira(&(0..12).fold(m.to_path_buf(), |p, _| p.join("uma pasta de nome comprido"))) && !tem_lixeira(Path::new(r"Q:\x")));
}
/// Cancelar no meio de uma leva: cada nome fica com o antigo ou com o novo inteiro, nunca sem ninguém, e o Desfazer devolve tudo.
#[test]
fn cancelar_no_meio_de_substituir() {
    let m = Mesa::nova("troca cancelada", &[]);
    // Pequenos: se a Lixeira do PC estiver quase cheia, o que entra nela expulsa o que já estava.
    let (velho, novo) = ("v".repeat(10), "n".repeat(64 << 10));
    let quais: Vec<String> = (0..40).map(|i| format!("{i}.bin")).collect();
    for n in &quais {
        m.por(&[(&format!("de/{n}"), &novo), (&format!("para/{n}"), &velho)]);
    }
    let o = obra();
    let a = o.a.clone();
    let vigia = std::thread::spawn(move || {
        while a.feito.load(Relaxed) < 800 << 10 && !a.parar.parou() {
            std::thread::yield_now();
        }
        a.parar.parar();
    });
    let itens = quais.iter().map(|n| Alvo::de(&m.join("de").join(n))).collect();
    let r = o.fazer(Pedido::Levar { itens, para: m.join("para"), mover: false, conflito: Some(Conflito::Substituir) }).ok().unwrap();
    o.a.parar.parar();
    vigia.join().unwrap();
    let mut trocados = 0;
    for n in &quais {
        let t = texto(m.join("para").join(n));
        assert!(t == velho || t == novo, "{n} ficou pela metade");
        trocados += (t == novo) as usize;
    }
    assert_eq!((trocados, na_lixeira(&m).0, fs::read_dir(m.join("para")).unwrap().count()), (r.feitos, r.feitos, 40));
    faz(Pedido::Desfazer(r.voltas));
    assert!(quais.iter().all(|n| texto(m.join("para").join(n)) == velho));
}
/// A pergunta fica na tela, e enquanto isso o novo some: sem ele, o antigo não sai.
#[test]
fn trocar_sem_o_novo_nao_tira_o_antigo() {
    let m = Mesa::nova("troca sem novo", &[("f.bin", "velho"), ("g.bin", "g velho"), ("g (2).bin", "g novo")]);
    let troca = |n: &str| Troca { novo: m.caminho(&format!("{n} (2).bin")), antigo: m.caminho(&format!("{n}.bin")) };
    let r = faz(Pedido::Trocar(vec![troca("f"), troca("g")]));
    assert_eq!((r.feitos, r.erros), (1, vec![("f (2).bin".into(), "não existe mais".into())]));
    assert_eq!(m.ver(), ["f.bin=velho", "g.bin=g novo"]);
}
/// Cada um cabe na Lixeira, mas não todos: para o último entrar, o Windows apagaria de vez os primeiros, que tinham acabado de ir.
#[test]
fn o_que_entra_na_lixeira_nao_expulsa_o_que_foi_junto() {
    let m = Mesa::nova("expulsa", &[("a.txt", "aaaa"), ("p/q/b.txt", "bbbb"), ("c.txt", "cccc"), ("r/d.txt", "dddd"), ("e.txt", "e"), ("vazio.txt", "")]);
    let antes = m.ver();
    let o = obra();
    o.lixeira.borrow_mut().discos.insert(raiz(&m), (0, 10));
    let r = o.fazer(Pedido::Excluir { itens: m.alvos(&["a.txt", "p", "c.txt", "r", "e.txt", "vazio.txt"]), de_vez: false }).ok().unwrap();
    assert_eq!((r.feitos, r.erros, nomes(&r.sem_lixeira)), (4, vec![], vec!["c.txt", "r"]));
    assert_eq!(m.ver(), ["c.txt=cccc", "r/", "r/d.txt=dddd"]);
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// O mesmo ao substituir, somando todas as levas: o antigo que não cabe fica, ao lado do novo.
#[test]
fn substituir_soma_o_que_cada_leva_pos_na_lixeira() {
    let m = Mesa::nova("expulsa levas", &[]);
    let quais: Vec<String> = (10..50).map(|i| format!("{i}.txt")).collect();
    for n in &quais {
        m.por(&[(&format!("de/{n}"), "novo"), (&format!("para/{n}"), "v")]);
    }
    let o = obra();
    o.lixeira.borrow_mut().discos.insert(raiz(&m), (0, 35));
    let itens = quais.iter().map(|n| Alvo::de(&m.join("de").join(n))).collect();
    let r = o.fazer(Pedido::Levar { itens, para: m.join("para"), mover: false, conflito: Some(Conflito::Substituir) }).ok().unwrap();
    assert_eq!((r.feitos, r.erros, r.trocas.len(), na_lixeira(&m).0), (40, vec![], 5, 35));
    assert!(r.trocas.iter().all(|t| texto(t.antigo.clone()) == "v" && texto(t.novo.clone()) == "novo"));
}
/// O limite vem de onde o Windows guarda o da Lixeira de cada disco.
#[test]
fn o_limite_da_lixeira_deste_disco() {
    let m = Mesa::nova("limite", &[("p/a.txt", "12345"), ("p/q/b.txt", "678")]);
    assert!(limite(&raiz(&m)).is_none_or(|l| l > 1 << 20), "{:?}", limite(&raiz(&m)));
    assert_eq!(limite(r"Q:\"), None);
    juncao(&m.join("p/elo"), &m.join("p/q"));
    assert_eq!((tamanho(&m.join("p"), &Parar::default()), tamanho(&m.join("p/a.txt"), &Parar::default())), (8, 5));
}

// Desfazer -----------------------------------------------------------------------------------------------------------
/// Um não pode sair agora: quem precisava do lugar dele espera junto, e desfazer de novo termina o serviço.
#[test]
fn desfazer_com_um_preso_guarda_o_que_falta() {
    for mover in [false, true] {
        let m = Mesa::nova("volta presa", &[("de/a.txt", "a novo"), ("de/b.txt", "b novo"), ("para/a.txt", "a velho"), ("para/b.txt", "b velho")]);
        let antes = m.ver();
        let r = levar(m.alvos(&["de/a.txt", "de/b.txt"]), m.join("para"), mover, Some(Conflito::Substituir));
        let aberto = preso(m.join("para/a.txt"));
        let d = faz(Pedido::Desfazer(r.voltas));
        drop(aberto);
        assert_eq!(d.erros, [("a.txt".into(), "outro programa está usando".into())]);
        assert_eq!([texto(m.join("para/a.txt")), texto(m.join("para/b.txt"))], ["a novo", "b velho"]);
        assert!(!ha(&m.join("para/a (2).txt")) && d.voltas.len() == 2, "{:?}", d.voltas);
        let d = faz(Pedido::Desfazer(d.voltas));
        assert_eq!((m.ver(), d.erros, d.voltas), (antes, vec![], vec![]));
    }
}
#[test]
fn desfazer_cancelado_fica_para_depois() {
    let m = Mesa::nova("volta cancelada", &[("a.txt", "a"), ("p/b.txt", "b"), ("para/a.txt", "velho")]);
    let antes = m.ver();
    let r = levar(m.alvos(&["a.txt", "p"]), m.join("para"), true, Some(Conflito::Substituir));
    let (depois, voltas) = (m.ver(), r.voltas.clone());
    let o = obra();
    o.a.parar.parar();
    let d = o.fazer(Pedido::Desfazer(r.voltas)).ok().unwrap();
    assert_eq!((d.cancelado, d.feitos, &d.voltas, m.ver()), (true, 0, &voltas, depois));
    faz(Pedido::Desfazer(d.voltas));
    assert_eq!(m.ver(), antes);
}
/// O que já não existe não volta nem trava a fila: só é contado.
#[test]
fn desfazer_sem_um_deles_volta_os_outros() {
    let m = Mesa::nova("volta sem um", &[("a.txt", "a"), ("b.txt", "b"), ("c.txt", "c"), ("d.txt", "d"), ("para/z.txt", "z")]);
    let movidos = levar(m.alvos(&["a.txt", "b.txt"]), m.join("para"), true, None);
    fs::remove_file(m.join("para/a.txt")).unwrap();
    let d = faz(Pedido::Desfazer(movidos.voltas));
    assert_eq!((d.feitos, d.erros, d.voltas), (1, vec![("a.txt".into(), "não existe mais".into())], vec![]));
    let fora = faz(Pedido::Excluir { itens: m.alvos(&["c.txt", "d.txt"]), de_vez: false });
    // Alguém tirou um deles da Lixeira.
    let la = RECICLADOS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|p| de_onde_veio(p) == Some(m.caminho("c.txt"))).cloned().unwrap();
    fs::remove_file(anotacao(&la).unwrap()).unwrap();
    fs::remove_file(la).unwrap();
    let d = faz(Pedido::Desfazer(fora.voltas));
    assert_eq!((d.feitos, d.erros, d.voltas), (1, vec![("c.txt".into(), "não existe mais".into())], vec![]));
    assert_eq!(m.ver(), ["b.txt=b", "d.txt=d", "para/", "para/z.txt=z"]);
}
/// Entre dois discos, uma pasta com um arquivo aberto vai só em parte. A volta junta o que foi com o que ficou.
#[test]
fn desfazer_junta_a_pasta_que_foi_em_parte() {
    let m = Mesa::nova("volta em parte", &[("de/p/preso.txt", "ficou"), ("para/p (2)/a.txt", "a"), ("para/p (2)/q/b.txt", "b")]);
    let d = faz(Pedido::Desfazer(vec![Volta::Levar { de: m.caminho("para/p (2)"), para: m.caminho("de/p") }]));
    assert_eq!((d.erros, d.voltas), (vec![], vec![]));
    assert_eq!(m.ver(), ["de/", "de/p/", "de/p/a.txt=a", "de/p/preso.txt=ficou", "de/p/q/", "de/p/q/b.txt=b", "para/"]);
}
/// Cada arquivo que voltava deixava na Lixeira a anotação dele, que ninguém mais via nem apagava.
#[test]
fn voltar_da_lixeira_nao_deixa_sobra() {
    let m = Mesa::nova("sobra", &[("a.txt", "a"), ("p/b.txt", "b"), ("para/a.txt", "velho")]);
    let antes = m.ver();
    let r = levar(m.alvos(&["a.txt"]), m.join("para"), false, Some(Conflito::Substituir));
    let x = faz(Pedido::Excluir { itens: m.alvos(&["p"]), de_vez: false });
    assert_eq!(na_lixeira(&m), (2, 0));
    faz(Pedido::Desfazer(x.voltas));
    faz(Pedido::Desfazer(r.voltas));
    // Só a cópia que o Desfazer tirou continua lá.
    assert_eq!((na_lixeira(&m), m.ver()), ((1, 0), antes));
}
/// Copiado de dentro da Lixeira, um arquivo chegava com o nome que só ela entende ($RX1.txt). E desfazer depois de tirar um de lá não podia
/// devolvê-lo com esse nome: sem a anotação, ele ficaria ocupando espaço onde ninguém o vê.
#[test]
fn colar_o_que_veio_da_lixeira() {
    let m = Mesa::nova("da lixeira", &[("a.txt", "a"), ("pasta/b.txt", "b"), ("para/", "")]);
    let r = faz(Pedido::Excluir { itens: m.alvos(&["a.txt", "pasta"]), de_vez: false });
    let la: Vec<_> = r.voltas.iter().map(|v| if let Volta::Restaurar { pidl, .. } = v { onde_esta(pidl) } else { panic!("{v:?}") }).collect();
    let tudo = ["para/", "para/a.txt=a", "para/pasta/", "para/pasta/b.txt=b"];
    for mover in [false, true] {
        let r = levar(la.iter().map(|p| Alvo::so(p)).collect(), m.join("para"), mover, None);
        assert_eq!((r.feitos, r.erros, m.ver()), (2, vec![], tudo.map(String::from).to_vec()), "{mover}");
        let antes = na_lixeira(&m);
        assert_eq!(antes, if mover { (2, 0) } else { (2, 0) }, "{mover}");
        let r = faz(Pedido::Desfazer(r.voltas));
        assert_eq!((r.erros, m.ver(), na_lixeira(&m)), (vec![], vec!["para/".to_string()], (4, 0)), "{mover}");
    }
}
/// Colar de novo o que já foi: avisa que não está mais lá, sem perguntar se troca um arquivo por nada.
#[test]
fn o_que_sumiu_nao_vira_pergunta() {
    let m = Mesa::nova("sumiu", &[("de/b.txt", "b"), ("para/a.txt", "a")]);
    for mover in [false, true] {
        let itens = ["de/a.txt", "de/b.txt"].map(|n| Alvo::so(&m.caminho(n))).to_vec();
        let r = obra().fazer(Pedido::Levar { itens, para: m.join("para"), mover, conflito: None }).ok().expect("perguntou por um arquivo que não existe");
        assert_eq!((r.feitos, &r.erros[..]), (1, &[("a.txt".to_string(), motivo(SEM_ARQUIVO))][..]), "{mover}");
        faz(Pedido::Desfazer(r.voltas));
        assert_eq!(m.ver(), ["de/", "de/b.txt=b", "para/", "para/a.txt=a"]);
    }
}
/// O que há nos arquivos da mesa e nos que ela tem na Lixeira.
fn conteudos(m: &Mesa) -> Vec<String> {
    fn junta(p: &Path, v: &mut Vec<String>) {
        if p.is_dir() {
            fs::read_dir(p).unwrap().flatten().for_each(|e| junta(&e.path(), v));
        } else {
            v.push(texto(p.into()));
        }
    }
    let mut v = vec![];
    junta(m, &mut v);
    let la: Vec<_> = RECICLADOS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|p| ha(p) && de_onde_veio(p).is_some_and(|o| dentro(m, &o))).cloned().collect();
    la.iter().for_each(|p| junta(p, &mut v));
    v
}
/// Pedidos ao acaso sobre poucos nomes, que se repetem muito, com arquivos abertos no meio, na ida e na volta: nada some, e desfazer até o
/// fim deixa tudo como era. As sementes correm lado a lado: com cada arquivo aberto o Windows insiste um tempo antes de desistir.
#[test]
fn levar_ao_acaso_nao_perde_nada_e_volta_igual() {
    std::thread::scope(|s| {
        for semente in 0..10 {
            s.spawn(move || {
                let mut dado = dados(semente);
                (0..3).for_each(|n| uma_rodada(&format!("acaso {semente} {n}"), &mut dado));
            });
        }
    });
}
fn uma_rodada(nome: &str, dado: &mut impl FnMut(usize) -> usize) {
    const NOMES: [&str; 9] = ["a.txt", "a (2).txt", "A (3).TXT", "b.txt", "c", "p/a.txt", "p/a (2).txt", "p/q/b.txt", "c/a.txt"];
    let m = Mesa::nova(nome, &[("1/", ""), ("2/", ""), ("para/", "")]);
    let mut todos = vec![];
    for lugar in ["1", "2", "para"] {
        for _ in 0..1 + dado(6) {
            let n = format!("{lugar}/{}", NOMES[dado(NOMES.len())]);
            // "c" às vezes é pasta e às vezes é arquivo.
            if !ha(&m.join(&n)) && !m.join(&n).ancestors().skip(1).any(|p| p.is_file()) {
                m.por(&[(&n, &format!("era {n}"))]);
                todos.push(n);
            }
        }
    }
    let (antes, mut havia) = (m.ver(), conteudos(&m));
    let dos_dois = ["1", "2"].iter().flat_map(|l| fs::read_dir(m.join(l)).unwrap().flatten().map(|e| Alvo::de(&e.path())).collect::<Vec<_>>());
    let itens: Vec<_> = dos_dois.filter(|_| dado(5) > 0).collect();
    let conflito = [Conflito::Substituir, Conflito::Manter, Conflito::Pular][dado(3)];
    let (mover, na_ida) = (dado(2) == 0, dado(2) == 0);
    let abertos: Vec<_> = todos.iter().filter(|_| na_ida && dado(6) == 0).map(|n| preso(m.join(n))).collect();
    let caso = format!("{nome}: mover={mover} {conflito:?} abertos={} {antes:#?}", abertos.len());
    let r = levar(itens, m.join("para"), mover, Some(conflito));
    drop(abertos);
    let agora = conteudos(&m);
    havia.retain(|c| !agora.contains(c));
    assert!(havia.is_empty(), "sumiu {havia:?} em {caso}\n{:#?}", m.ver());
    let mut voltas = r.voltas;
    for vez in 0..3 {
        let arquivos: Vec<_> = m.ver().iter().filter_map(|n| n.split_once('=')).map(|(n, _)| m.join(n)).collect();
        let abertos: Vec<_> = arquivos.into_iter().filter(|_| vez == 0 && dado(6) == 0).map(preso).collect();
        voltas = faz(Pedido::Desfazer(voltas)).voltas;
        drop(abertos);
    }
    assert_eq!((m.ver(), voltas), (antes, vec![]), "{caso}");
}

// Dois caminhos para o mesmo lugar -----------------------------------------------------------------------------------
fn e_juncao(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}
/// A pasta de destino é a de origem, por um atalho de pasta: mover não muda nada, copiar faz outro ao lado, e ninguém pergunta se substitui
/// um arquivo por ele mesmo.
#[test]
fn destino_que_e_a_propria_pasta_por_outro_caminho() {
    let m = Mesa::nova("mesma pasta", &[("real/x.txt", "o único"), ("real/p/y.txt", "y")]);
    juncao(&m.join("atalho"), &m.join("real"));
    let antes = m.ver();
    for conflito in [None, Some(Conflito::Substituir), Some(Conflito::Pular)] {
        let r = levar(m.alvos(&["real/x.txt", "real/p"]), m.join("atalho"), true, conflito);
        assert_eq!((r.feitos, r.erros, m.ver(), na_lixeira(&m)), (0, vec![], antes.clone(), (0, 0)));
    }
    let r = levar(m.alvos(&["real/x.txt", "real/p"]), m.join("atalho"), false, None);
    assert_eq!((r.feitos, r.erros), (2, vec![]));
    assert!(texto(m.join("real/x.txt")) == "o único" && texto(m.join("real/x (2).txt")) == "o único" && ha(&m.join("real/p (2)/y.txt")));
    faz(Pedido::Desfazer(r.voltas));
    assert_eq!(m.ver(), antes);
}
/// Levar uma pasta para dentro dela mesma por um atalho copiava sem parar, até o caminho não caber mais.
#[test]
fn pasta_nao_entra_nela_mesma_por_outro_caminho() {
    let m = Mesa::nova("dentro dela", &[("real/x.txt", "x"), ("real/sub/y.txt", "y"), ("outra/z.txt", "z")]);
    juncao(&m.join("atalho"), &m.join("real"));
    let antes = m.ver();
    for (de, para) in [("real", "atalho/sub"), ("real", "atalho"), ("atalho", "real/sub"), ("atalho/sub", "real/sub")] {
        for mover in [false, true] {
            // A junção em si pode mudar de lugar: só o que ela mostra não cabe lá dentro.
            if mover && de == "atalho" {
                continue;
            }
            let r = levar(m.alvos(&[de, "outra/z.txt"]), m.join(para), mover, None);
            let nome = de.rsplit('/').next().unwrap().to_string();
            assert_eq!((r.feitos, r.erros), (1, vec![(nome, "uma pasta não cabe dentro dela mesma".into())]), "{de} para {para}, mover={mover}");
            faz(Pedido::Desfazer(r.voltas));
            assert_eq!(m.ver(), antes, "{de} para {para}, mover={mover}");
        }
    }
}
/// Mover uma junção sobre uma pasta de mesmo nome levava embora os arquivos do lugar que ela só mostrava.
#[test]
fn mover_uma_juncao_nao_mexe_no_que_ela_mostra() {
    let m = Mesa::nova("so a juncao", &[("longe/x.txt", "x"), ("longe/q/y.txt", "y"), ("de/r/", ""), ("para/p/z.txt", "z"), ("para/r/p/w.txt", "w")]);
    juncao(&m.join("de/p"), &m.join("longe"));
    juncao(&m.join("de/r/p"), &m.join("longe"));
    let antes = m.ver();
    for conflito in [Conflito::Substituir, Conflito::Manter] {
        let r = levar(m.alvos(&["de/p", "de/r"]), m.join("para"), true, Some(conflito));
        assert_eq!((r.feitos, r.erros), (2, vec![]));
        assert!(e_juncao(&m.join("para/p (2)")) && !ha(&m.join("de/p")) && texto(m.join("para/p/z.txt")) == "z");
        // Também quando ela está dentro de uma pasta que se junta a outra.
        assert!(e_juncao(&m.join("para/r/p (2)")) && !ha(&m.join("de/r")) && texto(m.join("para/r/p/w.txt")) == "w");
        assert_eq!([texto(m.join("longe/x.txt")), texto(m.join("longe/q/y.txt"))], ["x", "y"]);
        faz(Pedido::Desfazer(r.voltas));
        assert!(e_juncao(&m.join("de/p")) && e_juncao(&m.join("de/r/p")));
        assert_eq!(m.ver(), antes);
    }
}

// Nomes que o Windows comum não alcança ------------------------------------------------------------------------------
/// Com "x" e "x." na mesma pasta, excluir "x." mandava embora o "x": o Windows tira o ponto e o espaço do fim do caminho.
#[test]
fn nome_terminado_em_ponto_ou_espaco() {
    let m = Mesa::nova("ponto", &[("x", "sem ponto"), ("p/a.txt", "outra pasta"), ("para/", "")]);
    for (n, t) in [("x.", "com ponto"), ("x ", "com espaço"), (r"p.\a.txt", "a")] {
        let p = PathBuf::from(format!(r"\\?\{}", m.caminho(n).display()));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
    let antes = m.ver();
    assert_eq!(antes, ["p./", "p./a.txt=a", "p/", "p/a.txt=outra pasta", "para/", "x =com espaço", "x.=com ponto", "x=sem ponto"]);
    // A Lixeira não guarda um nome assim: pergunta se é para apagar de vez, e aí apaga o certo.
    let r = faz(Pedido::Excluir { itens: m.alvos(&["x.", "p."]), de_vez: false });
    assert_eq!((r.feitos, r.erros, nomes(&r.sem_lixeira), m.ver()), (0, vec![], vec!["x.", "p."], antes.clone()));
    // Copiar e mover também não alcançam; o motivo diz o que fazer.
    let porque = "o nome termina em ponto ou espaço: renomeie antes".to_string();
    for mover in [false, true] {
        let c = levar(m.alvos(&["x.", "p./a.txt"]), m.join("para"), mover, None);
        assert_eq!((c.feitos, c.erros), (0, vec![("x.".into(), porque.clone()), ("a.txt".into(), porque.clone())]));
        assert_eq!(m.ver(), antes);
    }
    let r = faz(Pedido::Excluir { itens: r.sem_lixeira, de_vez: true });
    assert_eq!((r.feitos, r.erros, m.ver()), (2, vec![], vec!["p/", "p/a.txt=outra pasta", "para/", "x =com espaço", "x=sem ponto"].into_iter().map(String::from).collect()));
    // Renomear resolve, e desfazer volta ao nome de antes.
    let r = renomear(&m, &[("x ", "z.txt")]);
    assert_eq!((r.feitos, r.erros, texto(m.join("z.txt")), texto(m.join("x"))), (1, vec![], "com espaço".into(), "sem ponto".into()));
    faz(Pedido::Desfazer(r.voltas));
    assert!(m.ver().contains(&"x =com espaço".to_string()) && !ha(&m.join("z.txt")));
    // E ninguém cria outro por engano: do nome digitado sai o que sobra no fim.
    let r = renomear(&m, &[("x", "novo. .")]);
    assert_eq!((r.feitos, r.criados), (1, vec![m.caminho("novo")]));
}
