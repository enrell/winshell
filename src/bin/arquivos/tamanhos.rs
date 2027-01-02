//! Quanto cada pasta ocupa no disco. Regras para nunca pesar no PC:
//! - só mede o que está à vista, em segundo plano, com prioridade baixa de processador e de disco;
//! - trabalha em fatias: uma pasta enorme não segura a fila das pequenas, e sair da pasta interrompe a conta;
//! - guarda o resultado de cada subpasta que custou a medir: entrar nela, ou medir a de cima de novo, aproveita;
//! - quanto mais demorou, por mais tempo vale. Repetir medidas nunca passa de meio por cento do tempo.
use super::{fundo::*, itens::*, listar};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use windows::Win32::Storage::FileSystem::*;

const FATIA: Duration = Duration::from_millis(80);
const TETO: usize = 40_000;

/// O que a lista mostra. `certo` é falso enquanto a conta anda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ocupa {
    pub bytes: u64,
    pub certo: bool,
    /// O Windows não deixou ler a pasta.
    pub negado: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub caminho: PathBuf,
    pub modif: i64,
    pub tem: Option<Ocupa>,
}
/// Uma pasta já medida.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Medida {
    bytes: u64,
    /// A data da pasta quando foi medida: se mudou, algo entrou ou saiu dela.
    modif: i64,
    quando: i64,
    custo_ms: u32,
    negado: bool,
}
impl Medida {
    fn vale(&self, modif: i64, agora: i64) -> bool {
        let vida = (self.custo_ms as i64 * 200 / 1000).clamp(120, 86_400) * SEGUNDO;
        self.modif == modif && agora >= self.quando && agora - self.quando < vida
    }
}
/// Uma pasta aberta no meio da conta.
struct Nivel {
    caminho: PathBuf,
    modif: i64,
    soma: u64,
    filhas: Vec<(PathBuf, i64)>,
    custo: Duration,
    negado: bool,
}
struct Conta {
    raiz: PathBuf,
    pilha: Vec<Nivel>,
    /// Já existe um valor na tela: o parcial, menor, só confundiria.
    calada: bool,
    disse: Option<Instant>,
}
#[derive(Default)]
struct Estado {
    guardadas: HashMap<String, Medida>,
    fila: VecDeque<Conta>,
    querem: HashSet<PathBuf>,
    /// Nas mãos de um trabalhador.
    curso: HashSet<PathBuf>,
    leu_disco: bool,
    mudou: bool,
    fechado: bool,
}
struct Dentro {
    estado: Mutex<Estado>,
    chegou: Condvar,
    arquivo: Option<PathBuf>,
}
pub struct Medidor {
    dentro: Arc<Dentro>,
    canal: Canal,
    ligado: bool,
}

fn chave(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches('\\').to_lowercase()
}
/// Em `%LOCALAPPDATA%\winshell`. Só nomes de pasta e números, e só neste PC.
fn arquivo() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let n = if cfg!(debug_assertions) { "tamanhos-teste.txt" } else { "tamanhos.txt" };
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("winshell").join(n))
}
/// Pastas de outro computador não: percorrê-las encheria a rede.
pub fn mede(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let b = s.as_bytes();
    if b.len() < 3 || b[1] != b':' {
        return false;
    }
    let raiz = windows::core::HSTRING::from(&s[..3]);
    !matches!(unsafe { GetDriveTypeW(&raiz) }, 0 | 1 | 4)
}

impl Dentro {
    fn abrir(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn ler(&self) {
        let t = self.arquivo.as_ref().and_then(|a| std::fs::read_to_string(a).ok()).unwrap_or_default();
        let v = t.lines().filter_map(de_linha);
        let mut e = self.abrir();
        for (k, m) in v.take(TETO) {
            e.guardadas.entry(k).or_insert(m);
        }
        e.leu_disco = true;
    }
    fn gravar(&self) {
        let Some(a) = &self.arquivo else { return };
        let mut t = String::new();
        {
            let mut e = self.abrir();
            if !e.mudou || !e.leu_disco {
                return;
            }
            e.mudou = false;
            for (k, m) in &e.guardadas {
                use std::fmt::Write;
                let _ = writeln!(t, "{}|{}|{}|{}|{}|{k}", m.bytes, m.modif, m.quando, m.custo_ms, m.negado as u8);
            }
        }
        // Grava ao lado e troca: uma queda no meio não deixa metade do arquivo.
        let novo = a.with_extension(format!("{}.novo", std::process::id()));
        let _ = a.parent().map(std::fs::create_dir_all);
        if std::fs::write(&novo, t).and_then(|_| std::fs::rename(&novo, a)).is_err() {
            let _ = std::fs::remove_file(&novo);
        }
    }
    fn guardada(&self, p: &Path, modif: i64) -> Option<Medida> {
        self.abrir().guardadas.get(&chave(p)).copied().filter(|m| m.vale(modif, agora()))
    }
    fn guardar(&self, n: &Nivel) {
        let mut e = self.abrir();
        let m = Medida { bytes: n.soma, modif: n.modif, quando: agora(), custo_ms: n.custo.as_millis().min(u32::MAX as u128) as u32, negado: n.negado };
        e.guardadas.insert(chave(&n.caminho), m);
        e.mudou = true;
        if e.guardadas.len() > TETO {
            let mut v: Vec<i64> = e.guardadas.values().map(|m| m.quando).collect();
            let meio = v.len() / 3;
            let corte = *v.select_nth_unstable(meio).1;
            e.guardadas.retain(|_, m| m.quando > corte);
        }
    }
}
fn de_linha(l: &str) -> Option<(String, Medida)> {
    let mut p = l.splitn(6, '|');
    let mut n = || p.next()?.parse::<i64>().ok();
    let (bytes, modif, quando, custo, negado) = (n()?, n()?, n()?, n()?, n()?);
    let k = p.next().filter(|k| !k.is_empty())?;
    Some((k.into(), Medida { bytes: bytes.max(0) as u64, modif, quando, custo_ms: custo.clamp(0, u32::MAX as i64) as u32, negado: negado != 0 }))
}

impl Medidor {
    pub fn novo(canal: &Canal) -> Medidor {
        Medidor { dentro: Arc::new(Dentro { estado: Mutex::default(), chegou: Condvar::new(), arquivo: arquivo() }), canal: canal.clone(), ligado: false }
    }
    /// Troca o que interessa agora. O que saiu da tela para de ser medido.
    pub fn querer(&mut self, v: Vec<Pedido>) {
        if !self.ligado {
            if v.is_empty() {
                return;
            }
            // Só quem mostra pastas em lista paga por isto.
            self.ligado = true;
            for k in 0..listar::maos().clamp(2, 4) {
                let (d, c) = (self.dentro.clone(), self.canal.clone());
                trabalhar("tamanhos", move || {
                    if k == 0 {
                        d.ler();
                        d.chegou.notify_all();
                    }
                    baixa_prioridade();
                    trabalhador(&d, &c, k == 0);
                });
            }
        }
        let mut e = self.dentro.abrir();
        e.querem = v.iter().map(|p| p.caminho.clone()).collect();
        let ja: HashSet<PathBuf> = e.fila.iter().map(|c| c.raiz.clone()).chain(e.curso.iter().cloned()).collect();
        for p in v {
            if !ja.contains(&p.caminho) {
                let n = Nivel { caminho: p.caminho.clone(), modif: p.modif, soma: 0, filhas: vec![], custo: Duration::ZERO, negado: false };
                e.fila.push_back(Conta { raiz: p.caminho, pilha: vec![n], calada: p.tem.is_some(), disse: None });
            }
        }
        drop(e);
        self.dentro.chegou.notify_all();
    }
    /// O valor guardado, mesmo velho, e se ele ainda vale.
    pub fn sabe(&self, p: &Path, modif: i64) -> Option<(Ocupa, bool)> {
        let m = *self.dentro.abrir().guardadas.get(&chave(p))?;
        Some((Ocupa { bytes: m.bytes, certo: true, negado: m.negado }, m.vale(modif, agora())))
    }
    /// Você pediu para atualizar: tudo aqui dentro é medido de novo, mantendo o número antigo à vista.
    pub fn duvidar(&self, base: &Path) {
        let b = chave(base) + "\\";
        for (k, m) in &mut self.dentro.abrir().guardadas {
            if k.starts_with(&b) {
                m.quando = 0;
            }
        }
    }
}
impl Drop for Medidor {
    fn drop(&mut self) {
        self.dentro.abrir().fechado = true;
        self.dentro.chegou.notify_all();
        self.dentro.gravar();
    }
}

fn trabalhador(d: &Dentro, canal: &Canal, grava: bool) {
    let mut espaco = listar::espaco();
    let mut gravou = Instant::now();
    loop {
        let mut c = {
            let mut e = d.abrir();
            loop {
                if e.fechado {
                    return;
                }
                if e.leu_disco {
                    let Estado { fila, querem, .. } = &mut *e;
                    fila.retain(|c| querem.contains(&c.raiz));
                    if let Some(c) = e.fila.pop_front() {
                        e.curso.insert(c.raiz.clone());
                        break c;
                    }
                }
                let gravar = grava && e.mudou;
                e = d.chegou.wait_timeout(e, if gravar { Duration::from_secs(3) } else { Duration::from_secs(3600) }).unwrap_or_else(|e| e.into_inner()).0;
                if gravar && e.fila.is_empty() && !e.fechado {
                    drop(e);
                    d.gravar();
                    e = d.abrir();
                }
            }
        };
        // O número da última vez, lido do disco agora, já serve enquanto a conta nova anda.
        if !c.calada && c.disse.is_none() {
            let velha = d.abrir().guardadas.get(&chave(&c.raiz)).copied();
            if let Some(m) = velha {
                c.calada = true;
                if !canal.mandar(Novidade::Tamanho(c.raiz.clone(), Ocupa { bytes: m.bytes, certo: true, negado: m.negado })) {
                    return;
                }
            }
        }
        let fim = c.andar(d, &mut espaco, FATIA);
        let parcial = c.pilha.iter().map(|n| n.soma).sum::<u64>();
        let novo = match fim {
            Some(o) => Some(o),
            None if !c.calada && parcial > 0 && c.disse.is_none_or(|t| t.elapsed() > Duration::from_millis(400)) => {
                c.disse = Some(Instant::now());
                Some(Ocupa { bytes: parcial, certo: false, negado: false })
            }
            None => None,
        };
        let raiz = c.raiz.clone();
        {
            let mut e = d.abrir();
            e.curso.remove(&raiz);
            if fim.is_none() && !e.fechado {
                e.fila.push_back(c);
            }
        }
        if novo.is_some_and(|o| !canal.mandar(Novidade::Tamanho(raiz, o))) {
            return;
        }
        if grava && gravou.elapsed() > Duration::from_secs(30) {
            gravou = Instant::now();
            d.gravar();
        }
    }
}
impl Conta {
    /// Anda por no máximo `fatia`. Devolve o total quando termina.
    fn andar(&mut self, d: &Dentro, espaco: &mut [u64], fatia: Duration) -> Option<Ocupa> {
        let desde = Instant::now();
        // A raiz é lida na primeira fatia.
        if self.disse.is_none() && self.pilha.len() == 1 && self.pilha[0].custo.is_zero() {
            let n = &mut self.pilha[0];
            if let Some(m) = d.guardada(&n.caminho, n.modif) {
                return Some(Ocupa { bytes: m.bytes, certo: true, negado: m.negado });
            }
            n.ler(espaco);
        }
        while desde.elapsed() < fatia {
            let nivel = self.pilha.len();
            let n = self.pilha.last_mut()?;
            if let Some((p, modif)) = n.filhas.pop() {
                if let Some(m) = d.guardada(&p, modif) {
                    n.soma += m.bytes;
                    continue;
                }
                let mut f = Nivel { caminho: p, modif, soma: 0, filhas: vec![], custo: Duration::ZERO, negado: false };
                f.ler(espaco);
                self.pilha.push(f);
                continue;
            }
            let n = self.pilha.pop()?;
            // As de cima você logo abre; as outras só se custaram a medir.
            if nivel <= 2 || n.custo.as_millis() >= 30 {
                d.guardar(&n);
            }
            match self.pilha.last_mut() {
                Some(pai) => {
                    pai.soma += n.soma;
                    pai.custo += n.custo;
                }
                None => return Some(Ocupa { bytes: n.soma, certo: true, negado: n.negado }),
            }
        }
        None
    }
}
impl Nivel {
    fn ler(&mut self, espaco: &mut [u64]) {
        let t = Instant::now();
        let (mut soma, mut filhas) = (0u64, vec![]);
        let r = listar::cru(&self.caminho, espaco, &mut |i| {
            if !i.pasta() {
                soma += i.ocupa;
                return true;
            }
            if i.entra() {
                filhas.push((String::from_utf16_lossy(i.nome), i.modif));
            }
            true
        });
        // Aberta e lida até onde deu: só a que nem abriu conta como negada.
        let ok = !matches!(r, Err((_, false)));
        let base = &self.caminho;
        self.filhas = filhas.into_iter().map(|(n, m)| (base.join(n), m)).collect();
        self.soma += soma;
        self.negado = !ok;
        self.custo += t.elapsed().max(Duration::from_nanos(1));
    }
}
#[cfg(test)]
mod testes {
    use super::*;
    fn dentro() -> Dentro {
        Dentro { estado: Mutex::default(), chegou: Condvar::new(), arquivo: None }
    }
    fn conta(p: &Path) -> Conta {
        Conta { raiz: p.into(), pilha: vec![Nivel { caminho: p.into(), modif: 7, soma: 0, filhas: vec![], custo: Duration::ZERO, negado: false }], calada: false, disse: None }
    }
    fn medir(d: &Dentro, p: &Path, fatia: Duration) -> Ocupa {
        let mut c = conta(p);
        let mut b = vec![0u64; 8192];
        for _ in 0..100_000 {
            if let Some(o) = c.andar(d, &mut b, fatia) {
                return o;
            }
        }
        panic!("nunca acabou");
    }
    #[test]
    fn soma_tudo_guarda_e_aproveita() {
        let r = std::env::temp_dir().join(format!("winshell-tam-{}", std::process::id()));
        std::fs::create_dir_all(r.join("a/b/c")).unwrap();
        std::fs::write(r.join("um.bin"), vec![1u8; 100_000]).unwrap();
        std::fs::write(r.join("a/b/c/dois.bin"), vec![1u8; 300_000]).unwrap();
        // Muitos nomes: a lista não cabe em uma leitura só.
        for n in 0..900 {
            std::fs::write(r.join(format!("a/arquivo com um nome bem comprido para encher {n:04}.bin")), [1u8; 5000]).unwrap();
        }
        let d = dentro();
        let o = medir(&d, &r, Duration::from_micros(1));
        assert!(o.certo && !o.negado);
        let min = 400_000 + 900 * 5000;
        assert!(o.bytes >= min && o.bytes < min * 2, "{}", o.bytes);
        // Guardada: a segunda vez responde sem ler o disco.
        std::fs::remove_dir_all(&r).unwrap();
        assert_eq!(medir(&d, &r, FATIA), o);
        // Mudou a data da pasta: não vale mais.
        assert!(d.guardada(&r, 8).is_none());
        assert!(medir(&dentro(), &r, FATIA).negado);
    }
    #[test]
    fn quem_custou_mais_vale_por_mais_tempo() {
        let m = |c| Medida { bytes: 1, modif: 5, quando: 1000 * SEGUNDO, custo_ms: c, negado: false };
        let em = |s: i64| (1000 + s) * SEGUNDO;
        assert!(m(1).vale(5, em(100)) && !m(1).vale(5, em(130)) && !m(1).vale(6, em(1)));
        assert!(m(30_000).vale(5, em(5900)) && !m(30_000).vale(5, em(6100)));
        assert!(!m(u32::MAX).vale(5, em(90_000)) && !m(1).vale(5, em(-5)));
    }
    #[test]
    fn linha_do_arquivo() {
        let (k, m) = de_linha(r"10|2|3|4|1|c:\a|b").unwrap();
        assert_eq!((k.as_str(), m), (r"c:\a|b", Medida { bytes: 10, modif: 2, quando: 3, custo_ms: 4, negado: true }));
        for l in ["", "1|2|3", "x|1|1|1|0|c", "1|1|1|1|0|"] {
            assert!(de_linha(l).is_none());
        }
    }
    fn nivel(p: &str, soma: u64) -> Nivel {
        Nivel { caminho: p.into(), modif: soma as i64 - 1, soma, filhas: vec![], custo: Duration::from_millis(soma), negado: soma == 2 }
    }
    /// O que foi medido volta igual na próxima vez, com qualquer nome de pasta.
    #[test]
    fn ida_e_volta_pelo_arquivo() {
        let pasta = std::env::temp_dir().join(format!("winshell-tam-volta-{}", std::process::id()));
        let arq = pasta.join("nova/tamanhos.txt");
        let com = || Dentro { arquivo: Some(arq.clone()), ..dentro() };
        let a = com();
        let nomes = [r"C:\", r"C:\Ação\😀", r"D:\a|b|1|2", r"C:\ espaços no começo e no fim ", "C:\\linha\u{85}que\u{2028}não quebra", r"\\?\C:\x"];
        for (k, n) in nomes.iter().enumerate() {
            a.guardar(&nivel(n, k as u64));
        }
        // Ainda não leu o que havia ali: gravar agora apagaria as medidas de antes.
        a.gravar();
        assert!(!arq.exists());
        a.ler();
        a.gravar();
        let b = com();
        b.guardar(&nivel(r"c:\AÇÃO\😀", 77));
        b.ler();
        // Entre a medida lida e a que acabou de ser feita, vale a nova.
        assert_eq!(b.abrir().guardadas.remove(&chave(Path::new(nomes[1]))).map(|m| m.bytes), Some(77));
        let tirada = a.abrir().guardadas.remove(&chave(Path::new(nomes[1])));
        assert!(tirada.is_some() && a.abrir().guardadas.len() == nomes.len() - 1);
        assert_eq!(a.abrir().guardadas, b.abrir().guardadas);
        // Uma linha estragada não leva as outras, e nada fica ao lado do arquivo.
        let t = std::fs::read_to_string(&arq).unwrap();
        std::fs::write(&arq, format!("lixo\n1|2|\n{t}\n9|9|9|9|9")).unwrap();
        let c = com();
        c.ler();
        assert_eq!(c.abrir().guardadas.len(), nomes.len());
        assert_eq!(std::fs::read_dir(arq.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(&pasta).unwrap();
    }
    /// Cheio, o mais antigo dá lugar; o que acabou de ser medido fica.
    #[test]
    fn cheio_esquece_o_mais_antigo() {
        let d = dentro();
        let velha = |k: usize| (format!("c:\\{k}"), Medida { bytes: 1, modif: 1, quando: k as i64 + 1, custo_ms: 1, negado: false });
        d.abrir().guardadas.extend((0..TETO).map(velha));
        d.guardar(&nivel(r"C:\nova", 5));
        let e = d.abrir();
        assert!(e.guardadas.len() > TETO / 2 && e.guardadas.len() < TETO * 3 / 4, "{}", e.guardadas.len());
        assert!(e.guardadas.contains_key(r"c:\nova") && e.guardadas.contains_key(&velha(TETO - 1).0) && !e.guardadas.contains_key(&velha(0).0));
    }
    /// O caminho inteiro: mede o que está à vista e guarda; quem duvida mede de novo, com o número antigo na tela.
    #[test]
    fn mede_o_que_esta_a_vista() {
        let mesa = crate::operacoes::provas::Mesa::nova("medidor", &[("a/", ""), ("b/", "")]);
        let por = |n: &str, bytes| std::fs::write(mesa.join(n), vec![1u8; bytes]).unwrap();
        por("a/x.bin", 50_000);
        por("b/y.bin", 200_000);
        let (tx, rx) = std::sync::mpsc::channel();
        let mut d = Medidor::novo(&Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() });
        let (a, b) = (mesa.caminho("a"), mesa.caminho("b"));
        let pedir = |d: &mut Medidor, tem| d.querer([&a, &b].map(|p| Pedido { caminho: p.clone(), modif: 1, tem }).to_vec());
        let ler = || {
            let mut v = HashMap::new();
            while v.len() < 2 {
                match rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                    Novidade::Tamanho(p, o) if o.certo => v.insert(p, o.bytes),
                    _ => None,
                };
            }
            v
        };
        d.querer(vec![]);
        assert!(!d.ligado);
        pedir(&mut d, None);
        let v = ler();
        assert!((50_000..90_000).contains(&v[&a]) && (200_000..240_000).contains(&v[&b]), "{v:?}");
        let (antigo, vale) = d.sabe(&a, 1).unwrap();
        assert!(vale && antigo.bytes == v[&a] && !d.sabe(&a, 2).unwrap().1);
        por("a/z.bin", 300_000);
        d.duvidar(&mesa);
        assert_eq!(d.sabe(&a, 1), Some((antigo, false)));
        pedir(&mut d, Some(antigo));
        let w = ler();
        assert!(w[&a] >= 350_000 && w[&b] == v[&b], "{w:?}");
        assert!(d.sabe(&a, 1).unwrap().1);
    }
    #[test]
    fn rede_nao_e_medida() {
        assert!(!mede(Path::new(r"\\servidor\x")) && !mede(Path::new("x")) && mede(Path::new(r"C:\Windows")));
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use std::sync::mpsc::channel;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_tamanhos() {
        let r = winshell::ui::medidas::arvore(2000, 30).join("raiz");
        winshell::ui::medidas::cronometrar("Files: measure 2,000 folders with 60,000 files", || {
            let (tx, rx) = channel();
            let c = Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() };
            let mut m = Medidor { dentro: Arc::new(Dentro { estado: Mutex::default(), chegou: Condvar::new(), arquivo: None }), canal: c, ligado: false };
            let v: Vec<Pedido> = std::fs::read_dir(&r).unwrap().flatten().map(|d| Pedido { caminho: d.path(), modif: 1, tem: None }).collect();
            let mut faltam = v.len();
            m.querer(v);
            while faltam > 0 {
                if let Novidade::Tamanho(_, o) = rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                    faltam -= o.certo as usize;
                }
            }
        });
    }
}
