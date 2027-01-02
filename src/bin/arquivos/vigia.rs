//! Fica de olho em uma pasta e conta o que mudou, já com os dados novos: a janela não toca no disco.
//! Olhar segura a pasta aberta, e isso impediria de renomear, mover ou excluir as que estão acima dela. Por isso a vigia solta assim que alguém
//! precisa, e volta a olhar depois: no disco do PC é o próprio Windows que avisa; na rede e em pendrives, quem vai mexer pede antes.
//! `unsafe` aqui: leitura assíncrona de avisos. Os espaços das respostas vivem até elas terminarem ou serem canceladas.
use super::itens::largo;
use super::{enderecos::dentro, fundo::*, listar};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, Weak},
    time::{Duration, Instant},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Ioctl::*, Threading::*, IO::*},
    },
};

/// Quanto esperar para olhar de novo depois de soltar, e o máximo enquanto a pasta não volta.
const LOGO: u32 = 200;
const DEPOIS: u32 = 2000;

/// Um evento ou uma pasta aberta: fecha sozinho.
struct Cabo(HANDLE);
// SAFETY: um evento do Windows pode ser usado de qualquer linha; a pasta aberta não sai da sua.
unsafe impl Send for Cabo {}
unsafe impl Sync for Cabo {}
impl Drop for Cabo {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Cabo {
    fn evento() -> Result<Cabo> {
        unsafe { CreateEventW(None, true, false, None) }.map(Cabo)
    }
    fn por(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }
    fn tirar(&self) {
        let _ = unsafe { ResetEvent(self.0) };
    }
    fn esperar(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}
struct Olho {
    pasta: PathBuf,
    carga: u32,
    canal: Canal,
    /// Ninguém mais quer saber.
    fim: Cabo,
    /// Pedido para soltar a pasta, e a resposta de que ela está solta.
    solte: Cabo,
    solta: Cabo,
    trava: bool,
}
/// Para de vigiar quando some.
pub struct Vigia(Arc<Olho>);
impl Drop for Vigia {
    fn drop(&mut self) {
        self.0.fim.por();
    }
}
static OLHOS: Mutex<Vec<Weak<Olho>>> = Mutex::new(vec![]);
/// Pastas que uma operação está mudando de lugar: enquanto isso, nada dentro delas é vigiado.
static MEXENDO: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
fn abrir<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn vigiar(pasta: PathBuf, carga: u32, canal: Canal) -> Option<Vigia> {
    vigiar_com(pasta, carga, canal, true)
}
fn vigiar_com(pasta: PathBuf, carga: u32, canal: Canal, trava: bool) -> Option<Vigia> {
    let o = Arc::new(Olho { pasta, carga, canal, fim: Cabo::evento().ok()?, solte: Cabo::evento().ok()?, solta: Cabo::evento().ok()?, trava });
    let mut v = abrir(&OLHOS);
    v.retain(|o| o.strong_count() > 0);
    v.push(Arc::downgrade(&o));
    drop(v);
    let p = o.clone();
    std::thread::Builder::new().name("vigia".into()).spawn(move || p.laco()).ok()?;
    Some(Vigia(o))
}
/// Enquanto existir, as vigias de dentro destas pastas ficam soltas.
pub struct Licenca(Vec<PathBuf>);
pub fn dar_licenca(pastas: Vec<PathBuf>) -> Licenca {
    abrir(&MEXENDO).extend(pastas.iter().cloned());
    let v: Vec<_> = abrir(&OLHOS).iter().filter_map(Weak::upgrade).filter(|o| pastas.iter().any(|p| dentro(p, &o.pasta))).collect();
    v.iter().for_each(|o| o.solte.por());
    // Soltar é imediato; o limite é para uma rede que não responde.
    for o in &v {
        o.solta.esperar(1000);
    }
    Licenca(pastas)
}
impl Drop for Licenca {
    fn drop(&mut self) {
        let mut v = abrir(&MEXENDO);
        for p in &self.0 {
            if let Some(i) = v.iter().position(|x| x == p) {
                v.swap_remove(i);
            }
        }
    }
}

impl Olho {
    /// A pasta pode sumir e voltar: renomeada, apagada e refeita, o pendrive tirado. Enquanto a janela quiser saber dela, espera.
    fn laco(&self) {
        let mut espera = LOGO;
        // O que a janela sabe: se a pasta está lá. No começo, ela mesma acabou de ler.
        let (mut sabe, mut perdeu) = (None, false);
        loop {
            // Nesta ordem: um pedido que chegue agora ou é visto aqui embaixo, ou acorda a leitura.
            self.solte.tirar();
            self.solta.tirar();
            if !abrir(&MEXENDO).iter().any(|p| dentro(p, &self.pasta)) {
                let quem = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
                let como = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
                let h = unsafe { CreateFileW(&largo(&self.pasta), FILE_LIST_DIRECTORY.0, quem, None, OPEN_EXISTING, como, None) }.map(Cabo);
                let contar = perdeu || sabe.is_some_and(|s| s != h.is_ok());
                sabe = Some(h.is_ok());
                perdeu = h.is_ok();
                let desde = Instant::now();
                match h {
                    Ok(h) => {
                        if unsafe { self.olhar(&h, contar) }.unwrap_or(false) {
                            return;
                        }
                    }
                    Err(_) => {
                        if contar && !self.canal.mandar(Novidade::Refazer(self.carga)) {
                            return;
                        }
                    }
                }
                // Quem é interrompido toda hora vai ficando mais calmo: cada volta lê a pasta inteira de novo.
                espera = if desde.elapsed() > Duration::from_secs(5) { LOGO } else { (espera * 2).min(DEPOIS) };
            }
            self.solta.por();
            if self.fim.esperar(espera) {
                return;
            }
        }
    }
    /// Conta as mudanças até ser preciso soltar a pasta. `true`: ninguém mais quer saber. Com `contar`, pede antes que a janela leia tudo.
    unsafe fn olhar(&self, pasta: &Cabo, contar: bool) -> Result<bool> {
        let (h, chegou, quebrou) = (pasta.0, Cabo::evento()?, Cabo::evento()?);
        let onde = lugar(h);
        // Alinhado a 8 bytes, como o Windows pede. 32 KB: mais que isso falha em algumas pastas de rede.
        let mut b = vec![0u64; 4096];
        let o_que = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let (mut ov, mut lendo) = (OVERLAPPED { hEvent: chegou.0, ..Default::default() }, false);
        let (mut ot, mut travada, mut aviso) = (OVERLAPPED { hEvent: quebrou.0, ..Default::default() }, false, REQUEST_OPLOCK_OUTPUT_BUFFER::default());
        let mut mudou: HashSet<String> = HashSet::new();
        let mut tudo = contar;
        let mut desde: Option<Instant> = None;
        let sair = loop {
            if !lendo {
                chegou.tirar();
                if ReadDirectoryChangesW(h, b.as_mut_ptr() as _, (b.len() * 8) as u32, false, o_que, None, Some(&mut ov), None).is_err() {
                    break false;
                }
                lendo = true;
                // Só depois de começar a olhar: nada do que muda enquanto a janela lê se perde.
                if std::mem::take(&mut tudo) && desde.is_none() && !self.canal.mandar(Novidade::Refazer(self.carga)) {
                    break true;
                }
            }
            if self.trava && !travada && desde.is_none() {
                travada = trava(h, REQUEST_OPLOCK_INPUT_FLAG_REQUEST, &mut aviso, &mut ot);
                // Mudou de nome enquanto estava sem: a que está aberta já não é a que a janela mostra.
                if travada && lugar(h) != onde {
                    break false;
                }
            }
            // Junta as mudanças por um instante: copiar mil arquivos não refaz a tela mil vezes.
            let espera = desde.map_or(INFINITE, |d| 120u32.saturating_sub(d.elapsed().as_millis() as u32));
            let r = WaitForMultipleObjects(&[self.fim.0, self.solte.0, quebrou.0, chegou.0], false, espera);
            let mut n = 0;
            match r.0.wrapping_sub(WAIT_OBJECT_0.0) {
                0 => break true,
                1 => break false,
                2 => {
                    travada = false;
                    quebrou.tirar();
                    // Sobrou a parte de ler: alguém quer mudar esta pasta de lugar, ou uma acima dela, e só espera por nós.
                    if GetOverlappedResult(h, &ot, &mut n, false).is_err() || aviso.NewOplockLevel != 0 {
                        break false;
                    }
                    // Só mudou algo aqui dentro. Confirma, e pede outra depois de contar.
                    trava(h, REQUEST_OPLOCK_INPUT_FLAG_ACK, &mut aviso, &mut ot);
                    desde.get_or_insert_with(Instant::now);
                }
                3 => {
                    lendo = false;
                    if GetOverlappedResult(h, &ov, &mut n, false).is_err() {
                        // A pasta foi apagada ou o disco saiu.
                        break false;
                    }
                    if n == 0 {
                        tudo = true;
                    } else {
                        nomes(std::slice::from_raw_parts(b.as_ptr() as *const u8, n as usize), &mut mudou);
                    }
                    desde.get_or_insert_with(Instant::now);
                }
                _ if r == WAIT_TIMEOUT => {
                    desde = None;
                    let ok = if tudo || mudou.len() > 400 {
                        self.canal.mandar(Novidade::Refazer(self.carga))
                    } else if !mudou.is_empty() {
                        self.canal.mandar(Novidade::Mudou(self.carga, mudou.iter().map(|n| (n.clone(), listar::um(&self.pasta.join(n)))).collect()))
                    } else {
                        true
                    };
                    mudou.clear();
                    tudo = false;
                    if !ok {
                        break true;
                    }
                }
                _ => break false,
            }
        };
        // SAFETY: o Windows ainda pode escrever nos espaços daqui; só saem depois que cada pedido no ar responde.
        let _ = CancelIoEx(h, None);
        for (o, no_ar) in [(&ov, lendo), (&ot, travada)] {
            if no_ar {
                let _ = GetOverlappedResult(h, o, &mut 0, true);
            }
        }
        Ok(sair)
    }
}
/// Onde a pasta aberta está agora, qualquer que fosse o nome dela ao abrir.
unsafe fn lugar(h: HANDLE) -> Option<Vec<u16>> {
    let mut b = vec![0u16; 1024];
    let n = GetFinalPathNameByHandleW(h, &mut b, FILE_NAME_NORMALIZED) as usize;
    b.truncate(n);
    (n > 0 && n < 1024).then_some(b)
}
/// Uma *oplock*: o Windows segura quem quer renomear ou excluir até nós soltarmos a pasta. `true` quando o aviso ficou no ar.
unsafe fn trava(h: HANDLE, pedido: u32, aviso: &mut REQUEST_OPLOCK_OUTPUT_BUFFER, ot: &mut OVERLAPPED) -> bool {
    let tam = size_of::<REQUEST_OPLOCK_INPUT_BUFFER>() as u32;
    let nivel = if pedido == REQUEST_OPLOCK_INPUT_FLAG_REQUEST { OPLOCK_LEVEL_CACHE_READ | OPLOCK_LEVEL_CACHE_HANDLE } else { 0 };
    let e = REQUEST_OPLOCK_INPUT_BUFFER { StructureVersion: REQUEST_OPLOCK_CURRENT_VERSION as u16, StructureLength: tam as u16, RequestedOplockLevel: nivel, Flags: pedido };
    let r = DeviceIoControl(h, FSCTL_REQUEST_OPLOCK, Some(&e as *const _ as _), tam, Some(aviso as *mut _ as _), size_of_val(aviso) as u32, None, Some(ot));
    r.is_err_and(|e| e.code() == ERROR_IO_PENDING.to_hresult())
}
/// Tira os nomes da resposta do Windows: registros em sequência, cada um com a distância até o próximo.
fn nomes(b: &[u8], v: &mut HashSet<String>) {
    let n32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let mut i = 0;
    while let (Some(prox), Some(t)) = (n32(i), n32(i + 8)) {
        if let Some(x) = b.get(i + 12..i + 12 + t) {
            let u: Vec<u16> = x.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            v.insert(String::from_utf16_lossy(&u));
        }
        if prox == 0 {
            break;
        }
        i += prox;
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::operacoes::{
        provas::{faz, Mesa},
        Pedido,
    };
    use std::sync::mpsc::channel;
    use winshell::ui::Punho;
    #[test]
    fn conta_o_que_mudou() {
        let d = std::env::temp_dir().join(format!("winshell-vigia-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("some.txt"), "x").unwrap();
        let (tx, rx) = channel();
        let v = vigiar(d.clone(), 7, Canal { tx, av: Punho { h: Default::default() }.avisador() }).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(d.join("ação.txt"), "abc").unwrap();
        std::fs::remove_file(d.join("some.txt")).unwrap();
        let mut m = std::collections::HashMap::new();
        while m.len() < 2 {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Novidade::Mudou(7, l) => m.extend(l),
                _ => panic!(),
            }
        }
        assert_eq!(m["ação.txt"].as_ref().unwrap().tam, 3);
        assert!(m["some.txt"].is_none());
        drop(v);
        while rx.recv_timeout(Duration::from_secs(5)).is_ok() {}
        std::fs::remove_dir_all(&d).unwrap();
    }
    /// Uma pasta vigiada de verdade e o que a vigia conta. `trava` falso é como na rede e em pendrives, onde o Windows não avisa antes.
    struct Posto {
        m: Mesa,
        _v: Vigia,
        rx: std::sync::mpsc::Receiver<Novidade>,
    }
    fn posto(nome: &str, pasta: &str, trava: bool) -> Posto {
        let m = Mesa::nova(nome, &[("mae/filha/a.txt", "a")]);
        let (tx, rx) = channel();
        let v = vigiar_com(m.caminho(pasta), 7, Canal { tx, av: Punho { h: Default::default() }.avisador() }, trava);
        let p = Posto { m, _v: v.unwrap(), rx };
        p.esperar_mudanca(pasta);
        p
    }
    impl Posto {
        /// Mexe na pasta até a vigia contar: prova que ela está olhando.
        fn esperar_mudanca(&self, pasta: &str) {
            for n in 0..200 {
                std::fs::write(self.m.join(pasta).join(format!("prova{n}.txt")), "x").unwrap();
                while let Ok(x) = self.rx.recv_timeout(Duration::from_millis(50)) {
                    if matches!(x, Novidade::Mudou(7, _)) {
                        return;
                    }
                }
            }
            panic!("a vigia não conta mais nada");
        }
        fn refazer(&self) {
            loop {
                if let Novidade::Refazer(7) = self.rx.recv_timeout(Duration::from_secs(5)).expect("a vigia não avisou") {
                    return;
                }
            }
        }
    }
    /// Com uma aba em mae\filha, ninguém conseguia renomear, mover ou excluir a mae: o Windows dizia que ela estava em uso.
    #[test]
    fn a_vigia_nao_prende_as_pastas_de_cima() {
        for pasta in ["mae/filha", "mae"] {
            let p = posto("vigia prende", pasta, true);
            // Logo depois de uma mudança, o aviso do Windows leva um instante para ser renovado.
            let muda = || std::fs::rename(p.m.join("mae"), p.m.join("outra"));
            assert!((0..20).any(|n| muda().inspect_err(|_| std::thread::sleep(Duration::from_millis(n))).is_ok()), "{pasta}");
            // Sumiu: a lista precisa saber. Voltou: também, e a vigia recomeça.
            p.refazer();
            std::fs::rename(p.m.join("outra"), p.m.join("mae")).unwrap();
            p.refazer();
            p.esperar_mudanca(pasta);
            std::fs::remove_dir_all(p.m.join("mae")).unwrap();
            assert!(!p.m.join("mae").exists());
        }
    }
    /// Apagada e refeita por outro programa, a pasta ficava aberta na janela sem nunca mais se atualizar.
    #[test]
    fn a_vigia_volta_com_a_pasta() {
        for trava in [true, false] {
            let p = posto("vigia volta", "mae/filha", trava);
            std::fs::remove_dir_all(p.m.join("mae/filha")).unwrap();
            p.refazer();
            std::thread::sleep(Duration::from_millis(300));
            std::fs::create_dir(p.m.join("mae/filha")).unwrap();
            p.refazer();
            p.esperar_mudanca("mae/filha");
        }
    }
    /// Onde o Windows não avisa antes, quem vai mexer pede licença, e ninguém dentro da pasta volta a olhar até acabar.
    #[test]
    fn com_licenca() {
        let p = posto("vigia licenca", "mae/filha", false);
        let muda = || std::fs::rename(p.m.join("mae"), p.m.join("outra"));
        assert!(muda().is_err(), "este teste não prova nada se a vigia não prende");
        {
            let _l = dar_licenca(vec![p.m.caminho("mae")]);
            std::thread::sleep(Duration::from_millis(600));
            muda().unwrap();
        }
        p.refazer();
        std::fs::rename(p.m.join("outra"), p.m.join("mae")).unwrap();
        p.refazer();
        p.esperar_mudanca("mae/filha");
        // A licença para uma pasta não solta as outras.
        let _l = dar_licenca(vec![p.m.caminho("mae/filha/outra"), p.m.caminho("ma")]);
        p.esperar_mudanca("mae/filha");
    }
    /// Renomear, mover, excluir e desfazer pedem licença por conta própria, e a vigia recomeça quando a pasta volta.
    #[test]
    fn as_operacoes_pedem_licenca() {
        let p = posto("vigia operacoes", "mae/filha", false);
        std::fs::create_dir(p.m.join("para")).unwrap();
        let itens = || p.m.alvos(&["mae"]);
        for pedido in [
            Pedido::Renomear(vec![(itens().remove(0), "outra".into())]),
            Pedido::Levar { itens: itens(), para: p.m.join("para"), mover: true, conflito: None },
            Pedido::Excluir { itens: itens(), de_vez: false },
        ] {
            let qual = format!("{pedido:?}");
            let r = faz(pedido);
            assert!(r.erros.is_empty() && r.feitos == 1 && !p.m.join("mae").exists(), "{qual} {:?}", r.erros);
            let r = faz(Pedido::Desfazer(r.voltas));
            assert!(r.erros.is_empty() && p.m.join("mae/filha").exists(), "{qual} {:?}", r.erros);
            p.esperar_mudanca("mae/filha");
        }
    }
    /// A resposta do Windows pode vir cortada: nunca pode ler fora dela nem dar voltas.
    #[test]
    fn nomes_de_uma_resposta_cortada() {
        let registro = |prox: u32, n: &str| {
            let t: Vec<u8> = n.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [&prox.to_le_bytes()[..], &3u32.to_le_bytes(), &(t.len() as u32).to_le_bytes(), &t].concat()
        };
        let (a, b) = (registro(20, "aço1"), registro(0, "b"));
        let tudo = [&a[..], &b].concat();
        let ler = |b: &[u8]| {
            let mut v = HashSet::new();
            nomes(b, &mut v);
            let mut v: Vec<_> = v.into_iter().collect();
            v.sort();
            v
        };
        assert_eq!(ler(&tudo), ["aço1", "b"]);
        for n in 0..tudo.len() {
            assert!(ler(&tudo[..n]).iter().all(|x| x == "aço1"), "{n}");
        }
        // Um tamanho e uma distância absurdos.
        assert!(ler(&[&0u32.to_le_bytes()[..], &[0; 4], &u32::MAX.to_le_bytes(), b"ab"].concat()).is_empty());
        assert_eq!(ler(&registro(u32::MAX - 3, "x")), ["x"]);
    }
}
