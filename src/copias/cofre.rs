//! O histórico em disco.
//!
//!   chave.a, chave.b          a chave do histórico, em duas cópias, protegida pela sua conta do Windows
//!   historico/AAAA-MM-N.clip  registros acrescentados ao fim, nunca reescritos (salvo ao apagar um item)
//!   grandes/ID.clip           cópias grandes (imagens), uma por arquivo
//!   trava                     impede dois programas de gravar ao mesmo tempo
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
    arq: Arc<PathBuf>,
    _trava: File,
}

/// Grava ao lado, força para o disco e só então troca: nunca existe um arquivo pela metade.
fn gravar_atomico(p: &Path, d: &[u8]) -> io::Result<()> {
    let t = p.with_extension("tmp");
    let mut f = File::create(&t)?;
    f.write_all(d)?;
    f.sync_all()?;
    drop(f);
    // SAFETY: os dois nomes terminam em zero e vivem até o fim da chamada.
    unsafe { MoveFileExW(&HSTRING::from(t.as_path()), &HSTRING::from(p), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) }.map_err(io::Error::from)
}
fn ler_chave(p: &Path) -> Option<Chave> {
    let b = fs::read(p).ok()?;
    let n = b.len().checked_sub(4)?;
    if crc32(&b[..n]).to_le_bytes() != b[n..] {
        return None;
    }
    Chave::desproteger(&b[..n])
}
fn gravar_chave(p: &Path, k: &Chave) -> io::Result<()> {
    let mut b = k.proteger().ok_or_else(|| io::Error::other(t!("Windows couldn't protect the key")))?;
    b.extend_from_slice(&crc32(&b).to_le_bytes());
    gravar_atomico(p, &b)
}
fn clips(d: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = vec![];
    for e in fs::read_dir(d)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "clip") {
            v.push(p);
        }
    }
    v.sort();
    Ok(v)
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
        let trava = OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(dir.join("trava")).map_err(|e| {
            // ERROR_SHARING_VIOLATION
            if e.raw_os_error() == Some(32) {
                Erro::EmUso
            } else {
                Erro::Disco(e)
            }
        })?;
        let (a, b) = (dir.join("chave.a"), dir.join("chave.b"));
        let (ka, kb) = (ler_chave(&a), ler_chave(&b));
        let (falta_a, falta_b) = (ka.is_none(), kb.is_none());
        let vazio = clips(&hist)?.is_empty() && clips(&grandes)?.is_empty();
        let recuperando = dada.is_some();
        let chave = match dada.or(ka).or(kb) {
            Some(k) => k,
            // Nunca cria chave nova por cima de um histórico existente.
            None if vazio && !a.exists() && !b.exists() => Chave::nova(),
            None => return Err(Erro::PrecisaRecuperar),
        };
        let mut c = Cofre { dir: dir.into(), chave, entradas: vec![], bytes_perdidos: 0, arq: Default::default(), _trava: trava };
        c.carregar()?;
        if recuperando && !vazio && c.entradas.is_empty() {
            return Err(Erro::CodigoErrado);
        }
        for (falta, p) in [(falta_a, a), (falta_b, b)] {
            if recuperando || falta {
                gravar_chave(&p, &c.chave)?;
            }
        }
        Ok(c)
    }
    fn carregar(&mut self) -> io::Result<()> {
        let (mut v, mut vistos) = (vec![], HashSet::new());
        self.bytes_perdidos = 0;
        for arq in clips(&self.dir.join("historico"))? {
            let b = fs::read(&arq)?;
            let arq = Arc::new(arq);
            self.bytes_perdidos += registro::varrer(&self.chave, &b, |r| {
                let Some((meta, _)) = Meta::desempacotar(&r.claro) else { return };
                if vistos.insert(r.id) {
                    let onde = Onde::Historico { arq: arq.clone(), ini: r.ini, fim: r.fim, inteiro: r.tipo == INTEIRO };
                    v.push(Entrada { id: r.id, meta: Arc::new(meta), onde });
                }
            });
        }
        // Cópias grandes carregam o próprio resumo: sobrevivem mesmo sem o registro no histórico.
        for arq in clips(&self.dir.join("grandes"))? {
            let id = arq.file_stem().and_then(|s| u64::from_str_radix(&s.to_string_lossy(), 16).ok());
            if id.is_some_and(|i| vistos.contains(&i)) {
                continue;
            }
            let b = fs::read(&arq)?;
            match registro::ler_em(&self.chave, &b, 0).and_then(|r| Some((r.id, Meta::desempacotar(&r.claro)?.0))) {
                Some((id, meta)) => v.push(Entrada { id, meta: Arc::new(meta), onde: Onde::SoGrande }),
                None => self.bytes_perdidos += b.len(),
            }
        }
        v.sort_by_key(|e| e.meta.quando);
        self.entradas = v;
        Ok(())
    }
    fn grande(&self, id: u64) -> PathBuf {
        self.dir.join("grandes").join(format!("{id:016x}.clip"))
    }
    fn arquivo_atual(&mut self, quando: u64) -> io::Result<Arc<PathBuf>> {
        let mes = mes(quando);
        let cabe = |p: &Path| fs::metadata(p).map_or(true, |m| m.len() < LIMITE_ARQUIVO);
        if self.arq.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&mes)) && self.arq.is_file() && cabe(&self.arq) {
            return Ok(self.arq.clone());
        }
        let achado = (1..100_000).map(|n| self.dir.join("historico").join(format!("{mes}-{n:04}.clip"))).find(|p| cabe(p));
        self.arq = Arc::new(achado.ok_or_else(|| io::Error::other(t!("too many files this month")))?);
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
        let mut f = OpenOptions::new().create(true).append(true).open(&*arq)?;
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
                let mut f = File::open(&**arq).ok()?;
                f.seek(SeekFrom::Start(*ini as u64)).ok()?;
                let mut b = vec![0; fim - ini];
                f.read_exact(&mut b).ok()?;
                b
            }
            _ => fs::read(self.grande(id)).ok()?,
        };
        let r = registro::ler_em(&self.chave, &b, 0).filter(|r| r.id == id)?;
        Copia::desempacotar(Meta::desempacotar(&r.claro)?.1)
    }
    /// Apaga um item de verdade: tira o trecho dele do arquivo, sem mudar os outros bytes.
    pub fn apagar(&mut self, id: u64) -> io::Result<()> {
        let Some(p) = self.entradas.iter().position(|e| e.id == id) else { return Ok(()) };
        match fs::remove_file(self.grande(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        if let Onde::Historico { arq, ini, fim, .. } = self.entradas[p].onde.clone() {
            let mut b = fs::read(&*arq)?;
            if registro::ler_em(&self.chave, &b, ini).is_none_or(|r| r.id != id) {
                return Err(io::Error::other(t!("the file changed; nothing was deleted")));
            }
            b.drain(ini..fim);
            gravar_atomico(&arq, &b)?;
            for e in &mut self.entradas {
                if let Onde::Historico { arq: a, ini: i, fim: f, .. } = &mut e.onde {
                    if *a == arq && *i > ini {
                        *i -= fim - ini;
                        *f -= fim - ini;
                    }
                }
            }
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
        registro::ler_em(&self.chave, &fs::read(self.dir.join(nome)).ok()?, 0).filter(|r| r.tipo == AVULSO).map(|r| r.claro)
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
