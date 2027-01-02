//! As imagens de uma pasta, na ordem do Explorador, e o aviso de quando a pasta muda.
//! `unsafe` aqui: avisos do sistema de arquivos; os identificadores são fechados onde nascem.
use std::{cmp::Ordering, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc}};
use windows::Win32::{Foundation::*, Storage::FileSystem::*, System::Threading::*};
use winshell::nomes::{chave_natural, largo};

use crate::ler::{e_imagem, Falha};

/// Um arquivo de imagem, sem abri-lo.
#[derive(Clone, Debug, PartialEq)]
pub struct Foto { pub caminho: PathBuf, pub nome: String, pub tam: u64, /// Data da última mudança, como o Windows conta (100 ns desde 1601).
    pub mudou: u64, pub criou: u64 }

impl Foto {
    pub fn de(p: &Path) -> std::io::Result<Foto> { let m = std::fs::metadata(p)?; Ok(Foto::com(p.to_path_buf(), &m)) }
    pub fn com(caminho: PathBuf, m: &std::fs::Metadata) -> Foto {
        Foto { nome: nome(&caminho), caminho, tam: m.file_size(), mudou: m.last_write_time(), criou: m.creation_time() }
    }
    /// Um arquivo que não dá para examinar ainda entra na lista: a tela explica o motivo.
    pub fn talvez(p: &Path) -> Foto { Foto::de(p).unwrap_or_else(|_| Foto { nome: nome(p), caminho: p.to_path_buf(), tam: 0, mudou: 0, criou: 0 }) }
    /// Identifica este conteúdo: se o arquivo for regravado, a chave muda e o que estava guardado deixa de valer.
    pub fn chave(&self) -> u64 { winshell::ui::id((&self.caminho, self.tam, self.mudou)) }
}
pub fn nome(p: &Path) -> String { p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned() }


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ordem { #[default] Nome, /// Da mais nova para a mais antiga.
    Data, /// Da maior para a menor.
    Tamanho }
/// Nomes na ordem que o Explorador usa: "2" vem antes de "10".
pub fn ordenar(v: &mut [Arc<Foto>], o: Ordem) {
    // Uma conta só por nome: em pastas grandes a comparação roda dezenas de milhares de vezes.
    let mut c: Vec<(Vec<u8>, Arc<Foto>)> = v.iter().map(|f| (chave_natural(&f.nome), f.clone())).collect();
    c.sort_by(|a, b| {
        let antes = match o { Ordem::Nome => Ordering::Equal, Ordem::Data => b.1.mudou.cmp(&a.1.mudou), Ordem::Tamanho => b.1.tam.cmp(&a.1.tam) };
        antes.then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.caminho.cmp(&b.1.caminho))
    });
    for (d, (_, f)) in v.iter_mut().zip(c) { *d = f; }
}

/// As imagens da pasta. Escondidas e de sistema ficam de fora, menos `aberta`, que o usuário pediu.
pub fn listar(pasta: &Path, aberta: Option<&Path>, o: Ordem) -> std::result::Result<Vec<Arc<Foto>>, Falha> {
    let mut v = vec![];
    for e in std::fs::read_dir(pasta).map_err(|e| Falha::de_io(&e))?.flatten() {
        let p = e.path();
        let pedida = aberta.is_some_and(|a| a == p);
        if !pedida && !e_imagem(&p) { continue; }
        let Ok(m) = e.metadata() else { continue };
        let escondida = m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0;
        if m.is_dir() || (escondida && !pedida) { continue; }
        v.push(Arc::new(Foto::com(p, &m)));
    }
    ordenar(&mut v, o);
    Ok(v)
}

/// Avisa quando algo muda na pasta. Dorme no Windows até lá; ao ser solto, para.
pub struct Vigia { fim: usize, acabou: Arc<AtomicBool> }
impl Vigia {
    /// A pasta sumiu ou o disco saiu: daqui não vem mais aviso, mesmo que ela volte.
    pub fn acabou(&self) -> bool { self.acabou.load(Relaxed) }
    /// `mudou` é chamado em outra linha de execução, no máximo umas cinco vezes por segundo.
    pub fn novo(pasta: &Path, mudou: impl Fn() + Send + 'static) -> Option<Vigia> {
        // SAFETY: os dois identificadores são criados aqui e fechados pela linha de execução, que é a última a usá-los.
        unsafe {
            let sinais = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
            let n = FindFirstChangeNotificationW(&largo(pasta), false, sinais).ok()?;
            let Ok(fim) = CreateEventW(None, true, false, None) else { let _ = FindCloseChangeNotification(n); return None };
            // A linha de execução fica com uma cópia própria do aviso de fim, para poder fechá-la sem combinar com ninguém.
            let mut copia = HANDLE::default();
            if DuplicateHandle(GetCurrentProcess(), fim, GetCurrentProcess(), &mut copia, 0, false, DUPLICATE_SAME_ACCESS).is_err() {
                let _ = CloseHandle(fim);
                let _ = FindCloseChangeNotification(n);
                return None;
            }
            let (n, c) = (n.0 as usize, copia.0 as usize);
            let acabou = Arc::new(AtomicBool::new(false));
            let a = acabou.clone();
            std::thread::spawn(move || {
                let (n, c) = (HANDLE(n as _), HANDLE(c as _));
                while WaitForMultipleObjects(&[c, n], false, INFINITE) == WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                    // Uma cópia grande gera centenas de avisos: espera juntar.
                    if WaitForSingleObject(c, 200) == WAIT_OBJECT_0 { break; }
                    if FindNextChangeNotification(n).is_err() { a.store(true, Relaxed); mudou(); break; }
                    mudou();
                }
                let _ = FindCloseChangeNotification(n);
                let _ = CloseHandle(c);
            });
            Some(Vigia { fim: fim.0 as usize, acabou })
        }
    }
}
impl Drop for Vigia { fn drop(&mut self) { unsafe { let h = HANDLE(self.fim as _); let _ = SetEvent(h); let _ = CloseHandle(h); } } }

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ler::testes::Pasta;
    fn nomes(v: &[Arc<Foto>]) -> Vec<&str> { v.iter().map(|f| f.nome.as_str()).collect() }
    #[test]
    fn ordem_do_explorador() {
        let d = Pasta::nova("lista");
        for n in ["foto 10.jpg", "foto 2.jpg", "Foto 1.png", "árvore.jpg", "zebra.JPG", "nota.txt", "b.heic", "oculta.jpg"] {
            std::fs::write(d.0.join(n), n).unwrap();
        }
        std::fs::create_dir(d.0.join("pasta.jpg")).unwrap();
        unsafe { SetFileAttributesW(&largo(&d.0.join("oculta.jpg")), FILE_ATTRIBUTE_HIDDEN).unwrap(); }
        assert_eq!(nomes(&listar(&d.0, None, Ordem::Nome).unwrap()), ["árvore.jpg", "b.heic", "Foto 1.png", "foto 2.jpg", "foto 10.jpg", "zebra.JPG"]);
        // A pedida entra mesmo escondida ou sem extensão de imagem.
        assert_eq!(listar(&d.0, Some(&d.0.join("oculta.jpg")), Ordem::Nome).unwrap().len(), 7);
        assert_eq!(listar(&d.0, Some(&d.0.join("nota.txt")), Ordem::Nome).unwrap().len(), 7);
        std::fs::write(d.0.join("b.heic"), "um conteudo bem maior que os outros").unwrap();
        assert_eq!(nomes(&listar(&d.0, None, Ordem::Tamanho).unwrap())[0], "b.heic");
        assert_eq!(listar(&d.0.join("nada"), None, Ordem::Nome).err(), Some(Falha::Sumiu));
    }
    /// A comparação pronta do Windows se contradiz com "²" e "½", e uma ordenação que se contradiz derruba o programa.
    #[test]
    fn nomes_estranhos_nao_param_a_ordenacao() {
        let mut s = 7u32; let mut sorte = |n: usize| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s >> 3) as usize % n };
        const P: [&str; 16] = ["1", "2", "10", "02", "²", "½", "³", "º", "ª", "a", "B", "á", "-", " ", "_", "٣"];
        for _ in 0..60 {
            let mut v: Vec<_> = (0..400).map(|i| { let n: String = (0..1 + sorte(4)).map(|_| P[sorte(P.len())]).collect(); Arc::new(Foto { caminho: format!("{i}").into(), nome: n, tam: 0, mudou: 0, criou: 0 }) }).collect();
            ordenar(&mut v, Ordem::Nome); let certa = nomes(&v).join("|"); v.reverse(); ordenar(&mut v, Ordem::Nome); assert_eq!(nomes(&v).join("|"), certa);
        }
    }
    #[test]
    fn ordem_por_data() {
        let f = |n: &str, m| Arc::new(Foto { caminho: n.into(), nome: n.into(), tam: 1, mudou: m, criou: 0 });
        let mut v = vec![f("a", 1), f("b", 3), f("c", 3)];
        ordenar(&mut v, Ordem::Data);
        assert_eq!(nomes(&v), ["b", "c", "a"]);
    }
    #[test]
    fn chave_muda_com_o_conteudo() {
        let d = Pasta::nova("chave");
        let p = d.0.join("a.jpg");
        std::fs::write(&p, "1").unwrap();
        let a = Foto::de(&p).unwrap().chave();
        assert_eq!(a, Foto::de(&p).unwrap().chave());
        std::fs::write(&p, "12").unwrap();
        assert_ne!(a, Foto::de(&p).unwrap().chave());
    }
    /// Acima de 260 letras o Windows diz que nada existe, se a pessoa nunca ligou os caminhos longos.
    #[test]
    fn caminho_longo_abre_e_avisa() {
        let d = Pasta::nova("longo"); let funda = d.funda(); let p = funda.join("foto.png");
        winshell::ui::Pixels { l: 3, a: 2, dados: vec![255; 24] }.gravar_png(&p).unwrap();
        assert_eq!(nomes(&listar(&funda, None, Ordem::Nome).unwrap()), ["foto.png"]);
        assert_eq!(crate::ler::abrir(&p, None).ok().map(|a| a.medida), Some((3, 2)));
        let (tx, rx) = std::sync::mpsc::channel(); let _v = Vigia::novo(&funda, move || { let _ = tx.send(()); }).expect("sem aviso de mudança");
        let nova = crate::acoes::renomear(&p, "outra.png").unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(winshell::ui::imagem::abrir_arquivo(&nova, None).map(|p| (p.l, p.a)).ok(), Some((3, 2)));
    }
    #[test]
    fn vigia_avisa_e_para() {
        let d = Pasta::nova("vigia"); let (tx, rx) = std::sync::mpsc::channel(); let v = Vigia::novo(&d.0, move || { let _ = tx.send(()); }).unwrap();
        std::fs::write(d.0.join("nova.jpg"), "1").unwrap(); rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(); drop(v);
        // Solto, o canal fecha: a linha de execução terminou.
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                Ok(()) => {}
                Err(e) => { assert_eq!(e, std::sync::mpsc::RecvTimeoutError::Disconnected); break; }
            }
        }
        assert!(Vigia::novo(&d.0.join("nada"), || {}).is_none());
    }
}
