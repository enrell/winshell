//! Troca os programas por outros, ou tira todos. Ou entram todos, ou fica como estava. Sem `unsafe`, fora o pedido ao Windows para
//! apagar, no próximo início, o que está aberto agora.
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, ERROR_USER_MAPPED_FILE},
        Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT},
    },
};
use winshell::pacote::Item;

/// Tudo o que uma instalação pode ter posto na pasta, em qualquer versão.
pub const NOMES: [&str; 18] = [
    "winshell-player.exe",
    "winshell-captura.exe",
    "winshell.exe",
    "winshell-guarda.exe",
    "winshell-copias.exe",
    "winshell-voz.exe",
    "winshell-arquivos.exe",
    "winshell-ajustes.exe",
    "winshell-imagens.exe",
    "winshell-inicio.exe",
    "winshell-notas.exe",
    "winshell-tarefas.exe",
    "winshell-janelas.exe",
    "winshell-sensores.exe",
    "winshell-setup.exe",
    "IntelMSR.bin",
    "IntelMSR-license.txt",
    "IntelMSR-licenca.txt",
];

fn com_erro(p: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}
/// Por quanto tempo insistir, no total, com um arquivo que outro programa segura.
const PACIENCIA: Duration = Duration::from_secs(10);
/// Alguém está com o arquivo aberto. Costuma passar sozinho: o antivírus, a busca e a cópia de segurança leem o que acabou de ser gravado.
fn lido(e: &io::Error) -> bool {
    e.raw_os_error().is_some_and(|c| [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0].contains(&(c as u32)))
}
/// O mesmo para gravar e mudar de nome, em que a recusa também chega como "acesso negado".
fn passageira(e: &io::Error) -> bool {
    lido(e) || e.raw_os_error().is_some_and(|c| [ERROR_ACCESS_DENIED.0, ERROR_USER_MAPPED_FILE.0].contains(&(c as u32)))
}
/// Faz de novo enquanto a recusa for das que `vale` esperar, até a hora `fim`. Qualquer outro erro volta na hora.
fn insistir<T>(fim: Instant, vale: fn(&io::Error) -> bool, mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut pausa = Duration::from_millis(5);
    loop {
        match f() {
            Err(e) if vale(&e) && Instant::now() < fim => std::thread::sleep(pausa),
            r => return r,
        }
        pausa = (pausa * 2).min(Duration::from_millis(200));
    }
}
/// Apaga, esperando um pouco por quem só está lendo. Um programa em uso é recusado com "acesso negado", e com ele não adianta esperar.
fn apagar(p: &Path) -> io::Result<()> {
    insistir(Instant::now() + Duration::from_secs(2), lido, || fs::remove_file(p))
}
/// Sobras de trocas anteriores, de programas que estavam abertos.
fn sobras(casa: &Path) -> Vec<PathBuf> {
    let nossa = |n: &str| NOMES.iter().any(|x| n.starts_with(x.trim_end_matches(".exe"))) && (n.ends_with(".velho") || n.ends_with(".novo"));
    fs::read_dir(casa).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(nossa)).map(|e| e.path()).collect()
}
/// Põe os arquivos e devolve os que mudaram. O que já está igual não é tocado. Um programa aberto muda de nome e segue até você fechá-lo.
pub fn por(casa: &Path, itens: &[Item]) -> Result<Vec<String>, String> {
    por_com(casa, itens, PACIENCIA)
}
fn por_com(casa: &Path, itens: &[Item], paciencia: Duration) -> Result<Vec<String>, String> {
    let fim = Instant::now() + paciencia;
    fs::create_dir_all(casa).map_err(com_erro(casa))?;
    for p in sobras(casa) {
        let _ = fs::remove_file(p);
    }
    let muda: Vec<&Item> = itens.iter().filter(|i| fs::read(casa.join(&i.nome)).map_or(true, |a| a != i.dados)).collect();
    // Primeiro tudo ao lado, com outro nome: se o disco encher ou algo barrar, nada mudou.
    let novo = |i: &Item| casa.join(format!("{}.novo", i.nome));
    let limpar = |e: String| {
        for i in &muda {
            let _ = apagar(&novo(i));
        }
        Err(e)
    };
    for i in &muda {
        let p = novo(i);
        if let Err(e) = insistir(fim, passageira, || fs::write(&p, &i.dados)).and_then(|_| insistir(fim, passageira, || fs::read(&p))).and_then(|a| if a == i.dados { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }) {
            return limpar(com_erro(&p)(e));
        }
    }
    let marca = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut feitos: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    for i in &muda {
        let (alvo, velho) = (casa.join(&i.nome), casa.join(format!("{}.{marca}.velho", i.nome)));
        let havia = alvo.exists();
        // Voltar também insiste, e com tempo próprio: pior que não atualizar é ficar sem o programa de antes.
        let volta = |de: &Path, para: &Path| {
            let _ = insistir(Instant::now() + paciencia, passageira, || fs::rename(de, para));
        };
        let r = if havia { insistir(fim, passageira, || fs::rename(&alvo, &velho)) } else { Ok(()) };
        let r = r.and_then(|_| insistir(fim, passageira, || fs::rename(novo(i), &alvo)).inspect_err(|_| if havia { volta(&velho, &alvo); }));
        if let Err(e) = r {
            for (alvo, velho) in feitos.into_iter().rev() {
                match velho {
                    Some(v) => volta(&v, &alvo),
                    None => drop(insistir(Instant::now() + paciencia, passageira, || fs::remove_file(&alvo))),
                }
            }
            return limpar(com_erro(&alvo)(e));
        }
        feitos.push((alvo, havia.then_some(velho)));
    }
    for v in feitos.iter().filter_map(|f| f.1.as_ref()) {
        let _ = apagar(v);
    }
    Ok(muda.iter().map(|i| i.nome.clone()).collect())
}
/// Tira os nossos arquivos, e só eles. O que está aberto (este instalador, por exemplo) o Windows apaga no próximo início.
pub fn tirar(casa: &Path, depois: impl Fn(&Path)) -> Result<(), String> {
    let anterior = casa.join("anterior");
    let mut v = sobras(casa);
    v.extend([casa, &anterior].iter().flat_map(|p| NOMES.iter().map(|n| p.join(n))).filter(|p| p.exists()));
    let (mut ficou, fim) = (false, Instant::now() + PACIENCIA);
    for p in v {
        if apagar(&p).is_ok() {
            continue;
        }
        let q = if p.extension().is_some_and(|e| e == "velho") { p.clone() } else { p.with_file_name(format!("{}.0.velho", p.file_name().unwrap_or_default().to_string_lossy())) };
        if p != q {
            insistir(fim, passageira, || fs::rename(&p, &q)).map_err(com_erro(&p))?;
        }
        depois(&q);
        ficou = true;
    }
    let _ = fs::remove_dir(anterior);
    // Só sai se estiver vazia: algo que você tenha posto lá continua.
    if fs::remove_dir(casa).is_err() && ficou {
        depois(casa);
    }
    Ok(())
}
pub fn no_proximo_inicio(p: &Path) {
    unsafe {
        let _ = MoveFileExW(&HSTRING::from(p), None, MOVEFILE_DELAY_UNTIL_REBOOT);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    fn pasta(n: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("winshell-instalar-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }
    fn i(n: &str, d: &str) -> Item {
        Item { nome: n.into(), dados: d.into() }
    }
    /// Um programa novo entra no pacote, ganha nome e versão, e quem remove sabe dele.
    #[test]
    fn todo_programa_esta_em_todas_as_listas() {
        let cargo = include_str!("../../../Cargo.toml").replace('\r', "");
        let nomes: Vec<&str> = cargo.split("[[bin]]\nname = \"").skip(1).filter_map(|t| t.split('"').next()).collect();
        assert!(nomes.len() > 10);
        for n in nomes {
            assert!(NOMES.contains(&format!("{n}.exe").as_str()), "{n}: NOMES");
            assert!(include_str!("../../../build.rs").contains(&format!("(\"{n}\", \"")), "{n}: build.rs");
            assert!(n == "winshell-setup" || include_str!("../../../examples/empacotar.rs").contains(&format!("\"{n}\"")), "{n}: empacotar.rs");
        }
    }
    /// O antivírus também lê o que os testes gravam.
    fn limpar(p: &Path) {
        insistir(Instant::now() + Duration::from_secs(10), passageira, || fs::remove_dir_all(p)).unwrap();
    }
    fn nomes(p: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }
    #[test]
    fn instala_atualiza_e_tira() {
        let p = pasta("a");
        let v = [i("winshell.exe", "um"), i("winshell-notas.exe", "n")];
        assert_eq!(por(&p, &v).unwrap().len(), 2);
        assert!(por(&p, &v).unwrap().is_empty());
        assert_eq!(por(&p, &[i("winshell.exe", "dois"), i("winshell-notas.exe", "n")]).unwrap(), ["winshell.exe"]);
        assert_eq!((nomes(&p).len(), fs::read_to_string(p.join("winshell.exe")).unwrap()), (2, "dois".into()));
        // Um arquivo seu na pasta não é nosso.
        fs::write(p.join("meu.txt"), "x").unwrap();
        tirar(&p, |_| panic!("nada estava aberto")).unwrap();
        assert_eq!(nomes(&p), ["meu.txt"]);
        limpar(&p);
    }
    #[test]
    fn se_um_falha_todos_voltam() {
        let p = pasta("b");
        por(&p, &[i("winshell.exe", "velho"), i("winshell-notas.exe", "velho")]).unwrap();
        // Preso por outro programa sem deixar nem mudar o nome.
        let preso = fs::OpenOptions::new().read(true).share_mode(1).open(p.join("winshell-notas.exe")).unwrap();
        let itens = [i("winshell.exe", "novo"), i("winshell-tarefas.exe", "novo"), i("winshell-notas.exe", "novo")];
        let e = por_com(&p, &itens, Duration::from_millis(60)).unwrap_err();
        assert!(e.contains("winshell-notas.exe"), "{e}");
        drop(preso);
        assert_eq!(nomes(&p), ["winshell-notas.exe", "winshell.exe"]);
        assert_eq!(fs::read_to_string(p.join("winshell.exe")).unwrap(), "velho");
        limpar(&p);
    }
    /// O antivírus abre o que acabou de ser gravado e solta logo depois. Isso não pode derrubar uma atualização.
    #[test]
    fn espera_quem_segura_por_um_instante() {
        let p = pasta("d");
        por(&p, &[i("winshell.exe", "velho"), i("winshell-notas.exe", "velho")]).unwrap();
        let preso = fs::OpenOptions::new().read(true).share_mode(1).open(p.join("winshell.exe")).unwrap();
        let solta = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            drop(preso);
        });
        let antes = Instant::now();
        assert_eq!(por(&p, &[i("winshell.exe", "novo"), i("winshell-notas.exe", "novo")]).unwrap().len(), 2);
        assert!(antes.elapsed() >= Duration::from_millis(200), "não esperou");
        solta.join().unwrap();
        assert_eq!((nomes(&p).len(), fs::read_to_string(p.join("winshell.exe")).unwrap()), (2, "novo".into()));
        limpar(&p);
    }
    #[test]
    fn insiste_so_no_que_passa() {
        let erro = |c: i32| io::Error::from_raw_os_error(c);
        let depois = || Instant::now() + Duration::from_secs(5);
        for c in [5, 32, 33, 1224] {
            let mut n = 0;
            assert_eq!(insistir(depois(), passageira, || { n += 1; if n < 4 { Err(erro(c)) } else { Ok(n) } }).unwrap(), 4, "erro {c}");
        }
        // Disco cheio, caminho que não existe, arquivo que não existe: esperar não muda nada.
        for c in [112, 3, 2] {
            let mut n = 0;
            assert!(insistir::<()>(depois(), passageira, || { n += 1; Err(erro(c)) }).is_err() && n == 1, "erro {c}");
        }
        // Sem prazo, tenta uma vez; com prazo, desiste nele e conta o último erro.
        let mut n = 0;
        assert_eq!(insistir::<()>(Instant::now(), passageira, || { n += 1; Err(erro(32)) }).unwrap_err().raw_os_error(), Some(32));
        assert_eq!(n, 1);
    }
    /// Ao desinstalar, um arquivo que alguém está lendo é esperado e sai na hora; só o que está em uso fica para o próximo início.
    #[test]
    fn tirar_espera_quem_so_le() {
        let p = pasta("e");
        por(&p, &[i("winshell.exe", "um"), i("winshell-notas.exe", "n")]).unwrap();
        let preso = fs::OpenOptions::new().read(true).share_mode(1).open(p.join("winshell.exe")).unwrap();
        let solta = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(preso);
        });
        tirar(&p, |x| panic!("ficou para depois: {}", x.display())).unwrap();
        solta.join().unwrap();
        assert!(!p.exists());
        // "Acesso negado", a resposta de um programa em uso, não faz esperar.
        let mut n = 0;
        assert!(insistir::<()>(Instant::now() + PACIENCIA, lido, || { n += 1; Err(io::Error::from_raw_os_error(5)) }).is_err() && n == 1);
    }
    /// Um programa aberto não pode ser apagado, mas pode mudar de nome: é assim que a troca não fecha a sua janela.
    #[test]
    fn programa_aberto_nao_impede() {
        let p = pasta("c");
        let ping = fs::read(r"C:\Windows\System32\ping.exe").unwrap();
        por(&p, &[Item { nome: "winshell.exe".into(), dados: ping }]).unwrap();
        let mut f = std::process::Command::new(p.join("winshell.exe")).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let troca = por(&p, &[i("winshell.exe", "novo")]);
        let texto = fs::read_to_string(p.join("winshell.exe"));
        let espera = std::cell::RefCell::new(vec![]);
        let saiu = tirar(&p, |x| espera.borrow_mut().push(x.to_path_buf()));
        f.kill().unwrap();
        f.wait().unwrap();
        assert_eq!((troca.unwrap(), texto.unwrap()), (vec!["winshell.exe".to_string()], "novo".into()));
        saiu.unwrap();
        // A sobra aberta e a pasta ficam para o próximo início.
        assert_eq!(espera.borrow().len(), 2);
        limpar(&p);
    }
}
