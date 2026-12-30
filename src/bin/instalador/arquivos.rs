//! Troca os programas por outros, ou tira todos. Ou entram todos, ou fica como estava. Sem `unsafe`, fora o pedido ao Windows para
//! apagar, no próximo início, o que está aberto agora.
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT},
};
use winshell::pacote::Item;

/// Tudo o que uma instalação pode ter posto na pasta, em qualquer versão.
pub const NOMES: [&str; 17] = [
    "winshell-player.exe",
    "winshell-captura.exe",
    "winshell.exe",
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
/// Sobras de trocas anteriores, de programas que estavam abertos.
fn sobras(casa: &Path) -> Vec<PathBuf> {
    let nossa = |n: &str| NOMES.iter().any(|x| n.starts_with(x.trim_end_matches(".exe"))) && (n.ends_with(".velho") || n.ends_with(".novo"));
    fs::read_dir(casa).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(nossa)).map(|e| e.path()).collect()
}
/// Põe os arquivos e devolve os que mudaram. O que já está igual não é tocado. Um programa aberto muda de nome e segue até você fechá-lo.
pub fn por(casa: &Path, itens: &[Item]) -> Result<Vec<String>, String> {
    fs::create_dir_all(casa).map_err(com_erro(casa))?;
    for p in sobras(casa) {
        let _ = fs::remove_file(p);
    }
    let muda: Vec<&Item> = itens.iter().filter(|i| fs::read(casa.join(&i.nome)).map_or(true, |a| a != i.dados)).collect();
    // Primeiro tudo ao lado, com outro nome: se o disco encher ou algo barrar, nada mudou.
    let novo = |i: &Item| casa.join(format!("{}.novo", i.nome));
    let limpar = |e: String| {
        for i in &muda {
            let _ = fs::remove_file(novo(i));
        }
        Err(e)
    };
    for i in &muda {
        let p = novo(i);
        if let Err(e) = fs::write(&p, &i.dados).and_then(|_| fs::read(&p)).and_then(|a| if a == i.dados { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }) {
            return limpar(com_erro(&p)(e));
        }
    }
    let marca = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut feitos: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    for i in &muda {
        let (alvo, velho) = (casa.join(&i.nome), casa.join(format!("{}.{marca}.velho", i.nome)));
        let havia = alvo.exists();
        let r = if havia { fs::rename(&alvo, &velho) } else { Ok(()) };
        let r = r.and_then(|_| fs::rename(novo(i), &alvo).inspect_err(|_| if havia { let _ = fs::rename(&velho, &alvo); }));
        if let Err(e) = r {
            for (alvo, velho) in feitos.into_iter().rev() {
                let _ = fs::remove_file(&alvo);
                if let Some(v) = velho {
                    let _ = fs::rename(v, alvo);
                }
            }
            return limpar(com_erro(&alvo)(e));
        }
        feitos.push((alvo, havia.then_some(velho)));
    }
    for v in feitos.iter().filter_map(|f| f.1.as_ref()) {
        let _ = fs::remove_file(v);
    }
    Ok(muda.iter().map(|i| i.nome.clone()).collect())
}
/// Tira os nossos arquivos, e só eles. O que está aberto (este instalador, por exemplo) o Windows apaga no próximo início.
pub fn tirar(casa: &Path, depois: impl Fn(&Path)) -> Result<(), String> {
    let anterior = casa.join("anterior");
    let mut v = sobras(casa);
    v.extend([casa, &anterior].iter().flat_map(|p| NOMES.iter().map(|n| p.join(n))).filter(|p| p.exists()));
    let mut ficou = false;
    for p in v {
        if fs::remove_file(&p).is_ok() {
            continue;
        }
        let q = if p.extension().is_some_and(|e| e == "velho") { p.clone() } else { p.with_file_name(format!("{}.0.velho", p.file_name().unwrap_or_default().to_string_lossy())) };
        if p != q {
            fs::rename(&p, &q).map_err(com_erro(&p))?;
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
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn se_um_falha_todos_voltam() {
        let p = pasta("b");
        por(&p, &[i("winshell.exe", "velho"), i("winshell-notas.exe", "velho")]).unwrap();
        // Preso por outro programa sem deixar nem mudar o nome.
        let preso = fs::OpenOptions::new().read(true).share_mode(1).open(p.join("winshell-notas.exe")).unwrap();
        assert!(por(&p, &[i("winshell.exe", "novo"), i("winshell-tarefas.exe", "novo"), i("winshell-notas.exe", "novo")]).is_err());
        drop(preso);
        assert_eq!(nomes(&p), ["winshell-notas.exe", "winshell.exe"]);
        assert_eq!(fs::read_to_string(p.join("winshell.exe")).unwrap(), "velho");
        fs::remove_dir_all(p).unwrap();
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
        fs::remove_dir_all(p).unwrap();
    }
}
