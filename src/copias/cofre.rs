//! O histórico em disco.
//!
//!   chave.a, chave.b          a chave do histórico, em duas cópias, protegida pela sua conta do Windows
//!   historico/AAAA-MM-N.clip  registros acrescentados ao fim, nunca reescritos (salvo ao apagar um item)
//!   grandes/ID.clip           cópias grandes (imagens), uma por arquivo
//!   trava                     impede dois programas de gravar ao mesmo tempo
//!
//! A ordem da lista é a dos registros: a dos nomes dos arquivos e, em cada um, a de gravação. A hora de cada cópia não serve para isso, porque o
//! relógio do PC pode andar para trás.
use super::{
    cripto::{aleatorio, crc32, Chave},
    item::{Copia, Meta},
    registro,
};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
};

/// Resumo e cópia no mesmo registro.
const INTEIRO: u8 = 1;
/// Só o resumo: a cópia está em `grandes`.
const RESUMIDO: u8 = 2;
const AVULSO: u8 = 9;
const LIMITE_INTEIRO: usize = 64 * 1024;
const LIMITE_ARQUIVO: u64 = 32 * 1024 * 1024;
/// Quantas vezes se espera 50 ms por um arquivo que outro programa segura.
const FOLGA: u32 = 10;

#[derive(Clone)]
enum Onde {
    Historico { arq: Arc<PathBuf>, ini: usize, fim: usize, inteiro: bool },
    SoGrande,
}
pub struct Entrada {
    pub id: u64,
    pub meta: Arc<Meta>,
    onde: Onde,
}
#[derive(Debug)]
pub enum Erro {
    /// Há histórico, mas nenhuma das cópias da chave abre: só o código de recuperação resolve.
    PrecisaRecuperar,
    CodigoErrado,
    EmUso,
    Disco(io::Error),
}
impl From<io::Error> for Erro {
    fn from(e: io::Error) -> Self {
        Erro::Disco(e)
    }
}
pub struct Cofre {
    dir: PathBuf,
    chave: Chave,
    /// Da mais antiga para a mais nova.
    pub entradas: Vec<Entrada>,
    pub bytes_perdidos: usize,
    /// Arquivos que não deu para ler, quase sempre porque outro programa os segura. O que há neles volta com `reler`; até lá, nada se grava neles.
    pub presos: Vec<PathBuf>,
    arq: Arc<PathBuf>,
    _trava: File,
}
/// O que há no disco, na ordem da lista.
struct Lido {
    entradas: Vec<Entrada>,
    perdidos: usize,
    presos: Vec<PathBuf>,
}

/// Antivírus e cópia de segurança seguram um arquivo por um instante, mais ainda quando o PC liga: insiste enquanto houver `folga`.
fn insistir<T>(folga: &mut u32, mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        match f() {
            // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION e ERROR_LOCK_VIOLATION
            Err(e) if *folga > 0 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                *folga -= 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            r => return r,
        }
    }
}
/// Grava ao lado, força para o disco e só então troca: nunca existe um arquivo pela metade, nem fica para trás o que não deu certo.
fn gravar_atomico(p: &Path, d: &[u8]) -> io::Result<()> {
    let t = p.with_extension("tmp");
    let gravar = || {
        let mut f = File::create(&t)?;
        f.write_all(d)?;
        f.sync_all()
    };
    // SAFETY: os dois nomes terminam em zero e vivem até o fim da chamada.
    let trocar = |_| unsafe { MoveFileExW(&HSTRING::from(t.as_path()), &HSTRING::from(p), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) }.map_err(io::Error::from);
    gravar().and_then(trocar).inspect_err(|_| {
        let _ = fs::remove_file(&t);
    })
}
/// `Ok(None)`: não existe, está estragada ou é de outra conta. `Err`: está lá, mas não se consegue ler agora.
fn ler_chave(p: &Path, folga: &mut u32) -> io::Result<Option<Chave>> {
    let b = match insistir(folga, || fs::read(p)) {
        Err(e) if p.is_file() => return Err(e),
        r => r.unwrap_or_default(),
    };
    let Some((b, soma)) = b.split_last_chunk::<4>() else { return Ok(None) };
    Ok(if crc32(b).to_le_bytes() == *soma { Chave::desproteger(b) } else { None })
}
fn gravar_chave(p: &Path, k: &Chave) -> io::Result<()> {
    let mut b = k.proteger().ok_or_else(|| io::Error::other(t!("Windows couldn't protect the key")))?;
    b.extend_from_slice(&crc32(&b).to_le_bytes());
    gravar_atomico(p, &b)
}
fn clips(d: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = vec![];
    for e in fs::read_dir(d)? {
        let e = e?;
        let p = e.path();
        if p.extension().is_some_and(|x| x == "clip") && !e.file_type()?.is_dir() {
            v.push(p);
        }
    }
    v.sort();
    Ok(v)
}
/// Com ela na mão, só este programa grava. Some quando o arquivo é fechado.
fn travar(dir: &Path) -> Result<File, Erro> {
    OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(dir.join("trava")).map_err(|e| {
        // ERROR_SHARING_VIOLATION
        if e.raw_os_error() == Some(32) {
            Erro::EmUso
        } else {
            Erro::Disco(e)
        }
    })
}
fn carregar(dir: &Path, chave: &Chave) -> io::Result<Lido> {
    let (mut v, mut vistos, mut folga) = (vec![], HashSet::new(), FOLGA);
    let (mut perdidos, mut presos, mut hora) = (0, vec![], 0);
    for arq in clips(&dir.join("historico"))? {
        let Ok(b) = insistir(&mut folga, || fs::read(&arq)) else {
            presos.push(arq);
            continue;
        };
        let arq = Arc::new(arq);
        let (l, p) = registro::varrer_todos(chave, &b, |r| {
            let meta = Arc::new(Meta::desempacotar(&r.claro)?.0);
            Some(Entrada { id: r.id, meta, onde: Onde::Historico { arq: arq.clone(), ini: r.ini, fim: r.fim, inteiro: r.tipo == INTEIRO } })
        });
        perdidos += p;
        // Com o relógio atrasado, a cópia conta com a hora da que veio antes dela, mesmo de um arquivo para o outro: assim ninguém passa na frente.
        for e in l.into_iter().filter(|e| vistos.insert(e.id)) {
            hora = hora.max(e.meta.quando);
            v.push((hora, e));
        }
    }
    // Cópias grandes carregam o próprio resumo: sobrevivem mesmo sem o registro no histórico. Faltando um arquivo dele, não há como saber quais
    // ficaram sem registro, e ler todas para descobrir levaria minutos.
    for arq in if presos.is_empty() { clips(&dir.join("grandes"))? } else { vec![] } {
        let id = arq.file_stem().and_then(|s| u64::from_str_radix(&s.to_string_lossy(), 16).ok());
        if id.is_some_and(|i| vistos.contains(&i)) {
            continue;
        }
        let Ok(b) = insistir(&mut folga, || fs::read(&arq)) else {
            presos.push(arq);
            continue;
        };
        match registro::ler_em(chave, &b, 0).and_then(|r| Some((r.id, Meta::desempacotar(&r.claro)?.0))) {
            Some((id, meta)) => v.push((meta.quando, Entrada { id, meta: Arc::new(meta), onde: Onde::SoGrande })),
            None => perdidos += b.len(),
        }
    }
    v.sort_by_key(|e| e.0);
    Ok(Lido { entradas: v.into_iter().map(|e| e.1).collect(), perdidos, presos })
}

impl Cofre {
    pub fn abrir(dir: &Path) -> Result<Self, Erro> {
        Self::abrir_com(dir, None)
    }
    pub fn recuperar(dir: &Path, codigo: &str) -> Result<Self, Erro> {
        Self::abrir_com(dir, Some(Chave::de_codigo(codigo).ok_or(Erro::CodigoErrado)?))
    }
    fn abrir_com(dir: &Path, dada: Option<Chave>) -> Result<Self, Erro> {
        let (hist, grandes) = (dir.join("historico"), dir.join("grandes"));
        fs::create_dir_all(&hist)?;
        fs::create_dir_all(&grandes)?;
        let trava = travar(dir)?;
        // O que sobrou de uma gravação cortada no meio. Só com a trava na mão: antes dela, pode ser outro programa gravando agora.
        for d in [dir, &hist, &grandes] {
            for p in fs::read_dir(d)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tmp")) {
                let _ = fs::remove_file(p);
            }
        }
        let (a, b) = (dir.join("chave.a"), dir.join("chave.b"));
        let mut folga = FOLGA;
        let (ka, kb) = (ler_chave(&a, &mut folga), ler_chave(&b, &mut folga));
        let (falta_a, falta_b) = (matches!(ka, Ok(None)), matches!(kb, Ok(None)));
        let recuperando = dada.is_some();
        let chave = match (dada, ka, kb) {
            (Some(k), ..) | (_, Ok(Some(k)), _) | (_, _, Ok(Some(k))) => k,
            // Presa por outro programa não é perdida.
            (_, Err(e), _) | (_, _, Err(e)) => return Err(e.into()),
            // Nunca cria chave nova por cima de um histórico existente. Apagar tudo o que há em um arquivo o deixa com 0 byte.
            _ if clips(&hist)?.iter().chain(&clips(&grandes)?).all(|p| fs::metadata(p).is_ok_and(|m| m.len() == 0)) => Chave::nova(),
            _ => return Err(Erro::PrecisaRecuperar),
        };
        let l = carregar(dir, &chave)?;
        if recuperando && l.entradas.is_empty() {
            // Com tudo estragado, ou nada guardado, nenhum código abre nada: só há engano se um registro inteiro não abriu.
            for p in clips(&hist)?.iter().chain(&clips(&grandes)?) {
                if registro::tem_inteiro(&fs::read(p)?) {
                    return Err(Erro::CodigoErrado);
                }
            }
        }
        // As duas cópias da chave são folga: uma que não grava não impede de abrir. Sem nenhuma, o que se copiasse agora não abriria nunca mais.
        let (mut boas, mut falha) = (0, None);
        for (falta, p) in [(falta_a, a), (falta_b, b)] {
            match if recuperando || falta { gravar_chave(&p, &chave) } else { Ok(()) } {
                Ok(()) => boas += 1,
                Err(e) => falha = Some(e),
            }
        }
        if let Some(e) = falha.filter(|_| boas == 0) {
            return Err(e.into());
        }
        Ok(Cofre { dir: dir.into(), chave, entradas: l.entradas, bytes_perdidos: l.perdidos, presos: l.presos, arq: Default::default(), _trava: trava })
    }
    /// Deixa de lado um histórico que não abre mais, sem apagar nada: a pasta troca de nome, e o próximo `abrir` começa outro. Devolve o nome novo.
    pub fn aposentar(dir: &Path) -> Result<PathBuf, Erro> {
        // Só se ninguém está com ele. Ela mora dentro da pasta, e com um arquivo aberto lá o Windows não troca o nome.
        drop(travar(dir)?);
        let nome = dir.file_name().unwrap_or_default().to_string_lossy();
        let mut para = dir.with_file_name(format!("{nome}-old"));
        for n in 2.. {
            if !para.exists() {
                break;
            }
            para = dir.with_file_name(format!("{nome}-old{n}"));
        }
        insistir(&mut { FOLGA }, || fs::rename(dir, &para))?;
        Ok(para)
    }
    /// Tenta de novo os arquivos presos. `true`: algum voltou, e a lista mudou.
    pub fn reler(&mut self) -> bool {
        let solto = |p: &PathBuf| File::open(p).map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |_| true);
        if !self.presos.iter().any(solto) {
            return false;
        }
        match carregar(&self.dir, &self.chave) {
            Ok(l) if l.presos != self.presos => {
                (self.entradas, self.bytes_perdidos, self.presos) = (l.entradas, l.perdidos, l.presos);
                true
            }
            _ => false,
        }
    }
    fn grande(&self, id: u64) -> PathBuf {
        self.dir.join("grandes").join(format!("{id:016x}.clip"))
    }
    /// Onde a próxima cópia entra: no último arquivo, enquanto couber. A lista segue a ordem dos nomes, então não se volta a um anterior, nem com lugar
    /// sobrando nele, nem com o relógio atrasado.
    fn arquivo_atual(&mut self, quando: u64) -> io::Result<Arc<PathBuf>> {
        let hist = self.dir.join("historico");
        // O mês e o número, só dos nomes que são mesmo `AAAA-MM-N`.
        let parte = |p: &Path| {
            let (mes, n) = p.file_stem()?.to_str()?.split_at_checked(7)?;
            let nosso = mes.bytes().enumerate().all(|(i, b)| if i == 4 { b == b'-' } else { b.is_ascii_digit() });
            Some((mes.to_string(), n.strip_prefix('-')?.parse::<u32>().ok()?)).filter(|_| nosso)
        };
        let serve = |p: &Path| !self.presos.iter().any(|x| x == p) && fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() < LIMITE_ARQUIVO);
        let agora = (mes(quando), 0);
        let atual = parte(&self.arq);
        if atual.is_some_and(|a| a > agora) && serve(&self.arq) {
            return Ok(self.arq.clone());
        }
        let ultimo = fs::read_dir(&hist)?.flatten().filter_map(|e| parte(&e.path())).chain([agora]).max().unwrap_or_default();
        let nome = |n: u32| hist.join(format!("{}-{n:04}.clip", ultimo.0));
        let arq = Some(nome(ultimo.1)).filter(|p| serve(p)).unwrap_or_else(|| nome(ultimo.1 + 1));
        self.arq = Arc::new(arq);
        Ok(self.arq.clone())
    }
    /// Guarda uma cópia. Quando volta com `Ok(Some(id))`, ela já está no disco.
    /// `Ok(None)`: nada a guardar (sem texto nem imagem, ou igual à última).
    pub fn guardar(&mut self, copia: &Copia, origem: &str, quando: u64) -> io::Result<Option<u64>> {
        let Some(meta) = copia.meta(origem, quando) else { return Ok(None) };
        if self.entradas.last().is_some_and(|u| u.meta.hash == meta.hash) {
            return Ok(None);
        }
        let mut n = [0; 8];
        aleatorio(&mut n);
        let id = u64::from_le_bytes(n);
        let pacote = copia.empacotar().ok_or_else(|| io::Error::other(t!("Windows couldn't compress the copy")))?;
        let mut claro = meta.empacotar();
        let inteiro = pacote.len() <= LIMITE_INTEIRO;
        if inteiro {
            claro.extend_from_slice(&pacote);
        } else {
            let mut g = claro.clone();
            g.extend_from_slice(&pacote);
            gravar_atomico(&self.grande(id), &registro::montar(&self.chave, INTEIRO, id, &g)?)?;
        }
        let r = registro::montar(&self.chave, if inteiro { INTEIRO } else { RESUMIDO }, id, &claro)?;
        let arq = self.arquivo_atual(quando)?;
        let mut f = insistir(&mut { FOLGA }, || OpenOptions::new().create(true).append(true).open(&*arq))?;
        let ini = f.metadata()?.len() as usize;
        f.write_all(&r)?;
        f.sync_all()?;
        self.entradas.push(Entrada { id, meta: Arc::new(meta), onde: Onde::Historico { arq, ini, fim: ini + r.len(), inteiro } });
        Ok(Some(id))
    }
    /// Lê a cópia completa do disco. `None` se ela foi danificada.
    pub fn ler(&self, id: u64) -> Option<Copia> {
        let e = self.entradas.iter().find(|e| e.id == id)?;
        let b = match &e.onde {
            Onde::Historico { arq, ini, fim, inteiro: true } => {
                let mut f = insistir(&mut { FOLGA }, || File::open(&**arq)).ok()?;
                f.seek(SeekFrom::Start(*ini as u64)).ok()?;
                let mut b = vec![0; fim - ini];
                f.read_exact(&mut b).ok()?;
                b
            }
            _ => insistir(&mut { FOLGA }, || fs::read(self.grande(id))).ok()?,
        };
        let r = registro::ler_em(&self.chave, &b, 0).filter(|r| r.id == id)?;
        Copia::desempacotar(Meta::desempacotar(&r.claro)?.1)
    }
    /// Apaga um item de verdade: tira o trecho dele do arquivo, sem mudar os outros bytes. Se falhar, tudo fica como estava.
    pub fn apagar(&mut self, id: u64) -> io::Result<()> {
        let Some(p) = self.entradas.iter().position(|e| e.id == id) else { return Ok(()) };
        let registro = match self.entradas[p].onde.clone() {
            Onde::Historico { arq, ini, fim, .. } => {
                let mut b = fs::read(&*arq)?;
                if registro::ler_em(&self.chave, &b, ini).is_none_or(|r| r.id != id) {
                    return Err(io::Error::other(t!("the file changed; nothing was deleted")));
                }
                b.drain(ini..fim);
                Some((arq, ini, fim, b))
            }
            Onde::SoGrande => None,
        };
        // A imagem só troca de nome até o registro sair: se ele não sair, ela volta. Se faltar luz no meio, ela some ao abrir, com as outras sobras.
        let g = self.grande(id);
        let fora = g.with_extension("tmp");
        let tinha = match fs::rename(&g, &fora) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            r => r.is_ok(),
        };
        if let Some((arq, ini, fim, b)) = registro {
            if let Err(e) = gravar_atomico(&arq, &b) {
                if tinha {
                    let _ = fs::rename(&fora, &g);
                }
                return Err(e);
            }
            for e in &mut self.entradas {
                if let Onde::Historico { arq: a, ini: i, fim: f, .. } = &mut e.onde {
                    if *a == arq && *i > ini {
                        *i -= fim - ini;
                        *f -= fim - ini;
                    }
                }
            }
        }
        if tinha {
            let _ = fs::remove_file(&fora);
        }
        self.entradas.remove(p);
        Ok(())
    }
    pub fn codigo_recuperacao(&self) -> String {
        self.chave.codigo()
    }
    /// Arquivo cifrado avulso, como a lista de programas.
    pub fn gravar_extra(&self, nome: &str, d: &[u8]) -> io::Result<()> {
        gravar_atomico(&self.dir.join(nome), &registro::montar(&self.chave, AVULSO, 0, d)?)
    }
    pub fn ler_extra(&self, nome: &str) -> Option<Vec<u8>> {
        registro::ler_em(&self.chave, &insistir(&mut { FOLGA }, || fs::read(self.dir.join(nome))).ok()?, 0).filter(|r| r.tipo == AVULSO).map(|r| r.claro)
    }
}

/// "AAAA-MM" (UTC) de um instante em milissegundos.
fn mes(ms: u64) -> String {
    let (a, m, _) = data((ms / 86_400_000) as i64);
    format!("{a:04}-{m:02}")
}
/// Dias desde 1970 para ano, mês e dia (algoritmo de Howard Hinnant).
pub fn data(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let (era, d) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let j = d - (365 * y + y / 4 - y / 100);
    let mp = (5 * j + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + era * 400 + (m <= 2) as i64, m as u32, (j - (153 * mp + 2) / 5 + 1) as u32)
}
/// Milissegundos desde 1970.
pub fn agora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use crate::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_cofre() {
        let d = std::env::temp_dir().join(format!("winshell-medidas-cofre-{}", std::process::id()));
        let c = Cofre::abrir(&d).unwrap();
        let mut b = vec![];
        for (i, n) in nomes(5000).iter().enumerate() {
            let copia = Copia::de_texto(&n.repeat(1 + i % 60));
            let mut claro = copia.meta("app.exe", 1_800_000_000_000 + i as u64).unwrap().empacotar();
            claro.extend_from_slice(&copia.empacotar().unwrap());
            b.extend(registro::montar(&c.chave, INTEIRO, i as u64 + 1, &claro).unwrap());
        }
        fs::write(d.join("historico").join("2026-12-0001.clip"), &b).unwrap();
        drop(c);
        cronometrar("Clipboard: open a history with 5,000 copies", || {
            let c = Cofre::abrir(&d).unwrap();
            assert_eq!((c.entradas.len(), c.bytes_perdidos), (5000, 0));
        });
        let m = vec![7u8; 4 << 20];
        cronometrar("Clipboard: check 4 MB for damage", || crate::copias::cripto::crc32(&m));
        fs::remove_dir_all(&d).unwrap();
    }
}
