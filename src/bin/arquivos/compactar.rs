//! Cria e abre arquivos .zip, inclusive com mais de 4 GB e com acentos nos nomes. Nomes de dentro do .zip são tratados
//! como suspeitos: nada é gravado fora da pasta de destino, e a marca de "veio da internet" passa para cada arquivo.
use winshell::deflate::*;
use super::{
    enderecos::{nome_livre, numerar},
    fundo::*,
    itens::*,
    listar,
    operacoes::{renomear_sem_trocar, EM_USO, JA_EXISTE},
};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::{
    Foundation::{E_ACCESSDENIED, FILETIME},
    Globalization::{MultiByteToWideChar, CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS},
    Storage::FileSystem::{FileTimeToLocalFileTime, GetDiskFreeSpaceExW, LocalFileTimeToFileTime},
    System::WindowsProgramming::{DosDateTimeToFileTime, FileTimeToDosDateTime},
};

/// Você cancelou. Não pode ser `Interrupted`: a biblioteca padrão tenta de novo quando vê esse.
const PAROU: io::ErrorKind = io::ErrorKind::ConnectionAborted;

#[derive(Debug, PartialEq)]
pub enum Erro {
    Cancelado,
    /// Em qual arquivo, e por quê.
    Falha(String, String),
}
type Passo<'a> = &'a mut dyn FnMut(u64, u64, &str) -> bool;
fn falha(nome: &str, e: io::Error) -> Erro {
    if e.kind() == PAROU {
        return Erro::Cancelado;
    }
    let m = if e.raw_os_error().is_some() { texto_do_erro(&e.into()).to_lowercase() } else { e.to_string() };
    Erro::Falha(nome.into(), m)
}
fn estragado() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, t!("the file is damaged"))
}

// Criar --------------------------------------------------------------------------------------------------------------
struct Entrada {
    nome: Vec<u8>,
    pasta: bool,
    metodo: u16,
    hora: u32,
    crc: u32,
    dentro: u64,
    fora: u64,
    onde: u64,
}
/// Conta o que passa, para saber tamanho e posição sem perguntar ao disco.
struct Conta<W> {
    w: W,
    n: u64,
}
impl<W: Write> Write for Conta<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let k = self.w.write(b)?;
        self.n += k as u64;
        Ok(k)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}
fn hora_dos(t: i64) -> u32 {
    let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut l, mut d, mut h) = (FILETIME::default(), 0u16, 0u16);
    let ok = unsafe { FileTimeToLocalFileTime(&f, &mut l).and_then(|_| FileTimeToDosDateTime(&l, &mut d, &mut h)).is_ok() };
    if ok {
        (d as u32) << 16 | h as u32
    } else {
        0x0021_0000
    }
}
/// Já comprimidos por natureza: tentar de novo só gasta tempo.
fn guardar_puro(n: &str) -> bool {
    matches!(Tipo::de_nome(n), Tipo::Video | Tipo::Compactado)
        || n.rsplit_once('.').is_some_and(|(_, e)| {
            ["jpg", "jpeg", "png", "webp", "heic", "avif", "mp3", "m4a", "aac", "ogg", "opus", "flac", "docx", "xlsx", "pptx", "msix"]
                .contains(&e.to_ascii_lowercase().as_str())
        })
}
/// Põe arquivos e pastas em um .zip novo. Devolve quantos arquivos entraram e onde ele ficou. Se parar no meio, não deixa resto.
pub fn compactar(itens: &[PathBuf], zip: &Path, parar: &Parar, passo: Passo) -> Result<(usize, PathBuf), Erro> {
    let mut lista: Vec<(PathBuf, String, Item)> = vec![];
    // Da busca vêm itens de pastas diferentes com o mesmo nome: um ganha um número, que não toma o nome de nenhum outro.
    let trazidos: HashSet<String> = itens.iter().filter_map(|p| Some(p.file_name()?.to_string_lossy().to_lowercase())).collect();
    let mut dados = HashSet::new();
    for p in itens {
        let i = Item::de_caminho(p).map_err(|e| falha(&p.to_string_lossy(), e))?;
        let nome = numerar(&i.nome, i.pasta, |n| {
            let c = n.to_lowercase();
            dados.contains(&c) || (n != i.nome && trazidos.contains(&c))
        });
        dados.insert(nome.to_lowercase());
        juntar(p, nome, i, parar, &mut lista, 0)?;
    }
    let total: u64 = lista.iter().map(|x| x.2.tam).sum();
    let (onde, nome) = (zip.parent().unwrap_or(zip), zip.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    // Só vira .zip quando está inteiro: se o PC desligar no meio, ninguém confia no que sobrou.
    let meio = onde.join(nome_livre(onde, &format!("{nome}.tmp"), false));
    let f = fs::OpenOptions::new().write(true).create_new(true).open(longo(&meio)).map_err(|e| falha(&nome, e))?;
    let r = escrever(f, &lista, total, passo).and_then(|n| Ok((n, dar_nome(&meio, onde, &nome)?)));
    if r.is_err() {
        let _ = fs::remove_file(longo(&meio));
    }
    r
}
/// O nome de verdade, ou o próximo livre, se outro programa o tomou enquanto isso.
fn dar_nome(meio: &Path, onde: &Path, nome: &str) -> Result<PathBuf, Erro> {
    let desde = Instant::now();
    loop {
        let z = onde.join(nome_livre(onde, nome, false));
        match renomear_sem_trocar(meio, &z) {
            Ok(()) => return Ok(z),
            // O antivírus costuma abrir o que acabou de ser gravado, e solta logo.
            Err(e) if [JA_EXISTE, EM_USO, E_ACCESSDENIED].contains(&e.code()) && desde.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(Erro::Falha(nome.into(), texto_do_erro(&e).to_lowercase())),
        }
    }
}
fn juntar(p: &Path, nome: String, i: Item, parar: &Parar, v: &mut Vec<(PathBuf, String, Item)>, nivel: u32) -> Result<(), Erro> {
    let pasta = i.pasta;
    v.push((p.into(), nome.clone(), i));
    // Atalhos de pasta podem dar voltas; 128 níveis passam de qualquer pasta de verdade.
    if !pasta || nivel > 128 {
        return Ok(());
    }
    let mut filhos = vec![];
    listar::pasta(p, parar, &mut |i| {
        filhos.push(i);
        true
    })
    .map_err(|e| Erro::Falha(nome.clone(), texto_do_erro(&e).to_lowercase()))?;
    if parar.parou() {
        return Err(Erro::Cancelado);
    }
    for f in filhos {
        if f.pasta && f.ponte {
            continue;
        }
        juntar(&p.join(&f.nome), format!("{nome}/{}", f.nome), f, parar, v, nivel + 1)?;
    }
    Ok(())
}
fn escrever(f: File, lista: &[(PathBuf, String, Item)], total: u64, passo: Passo) -> Result<usize, Erro> {
    let mut w = Conta { w: BufWriter::with_capacity(256 * 1024, f), n: 0 };
    let mut es: Vec<Entrada> = vec![];
    let mut feito = 0u64;
    for (p, nome, i) in lista {
        let e = |e| falha(&i.nome, e);
        // Pastas e arquivos vazios não passam pelo aviso de dentro da leitura.
        if !passo(feito, total, &i.nome) {
            return Err(Erro::Cancelado);
        }
        let mut n = nome.replace('\\', "/").into_bytes();
        if i.pasta {
            n.push(b'/');
        }
        let mut x = Entrada {
            nome: n,
            pasta: i.pasta,
            metodo: if i.pasta || i.tam == 0 || guardar_puro(&i.nome) { 0 } else { 8 },
            hora: hora_dos(i.modif),
            crc: 0,
            dentro: 0,
            fora: 0,
            onde: w.n,
        };
        // Espaço para tamanhos de 64 bits só quando o arquivo pode precisar.
        let grande = i.tam > 0xf000_0000;
        local(&mut w, &x, grande).map_err(e)?;
        if !i.pasta {
            let antes = w.n;
            let entrada = File::open(longo(p)).map_err(e)?;
            let mut r = Soma { r: entrada, crc: Crc::novo(), n: 0 };
            let mut anda = |k: u64| passo(feito + k, total, &i.nome);
            if x.metodo == 8 {
                desinflar(&mut r, &mut w, &mut anda).map_err(e)?;
            } else {
                let mut b = vec![0u8; 256 * 1024];
                loop {
                    let k = r.read(&mut b).map_err(e)?;
                    if k == 0 {
                        break;
                    }
                    w.write_all(&b[..k]).map_err(e)?;
                    if !anda(r.n) {
                        return Err(Erro::Cancelado);
                    }
                }
            }
            (x.crc, x.fora, x.dentro) = (r.crc.valor(), r.n, w.n - antes);
            feito += r.n;
            if !grande && x.fora.max(x.dentro) >= 0xffff_ffff {
                return Err(Erro::Falha(i.nome.clone(), t!("its size changed during the copy").into()));
            }
            // Volta ao começo para escrever os números que só agora se sabem.
            let fim = w.n;
            w.w.seek(SeekFrom::Start(x.onde)).map_err(e)?;
            local(&mut w, &x, grande).map_err(e)?;
            w.w.seek(SeekFrom::Start(fim)).map_err(e)?;
            w.n = fim;
        }
        es.push(x);
    }
    let fecho = |w: &mut Conta<BufWriter<File>>| -> io::Result<()> {
        let inicio = w.n;
        for e in &es {
            central(w, e)?;
        }
        let (tam, n) = (w.n - inicio, es.len() as u64);
        if n >= 0xffff || inicio >= 0xffff_ffff || tam >= 0xffff_ffff {
            let onde = w.n;
            w.write_all(&0x0606_4b50u32.to_le_bytes())?;
            w.write_all(&44u64.to_le_bytes())?;
            for v in [45u16, 45] {
                w.write_all(&v.to_le_bytes())?;
            }
            w.write_all(&[0; 8])?;
            for v in [n, n, tam, inicio] {
                w.write_all(&v.to_le_bytes())?;
            }
            w.write_all(&0x0706_4b50u32.to_le_bytes())?;
            w.write_all(&[0; 4])?;
            w.write_all(&onde.to_le_bytes())?;
            w.write_all(&1u32.to_le_bytes())?;
        }
        w.write_all(&0x0605_4b50u32.to_le_bytes())?;
        w.write_all(&[0; 4])?;
        for _ in 0..2 {
            w.write_all(&(n.min(0xffff) as u16).to_le_bytes())?;
        }
        for v in [tam, inicio] {
            w.write_all(&(v.min(0xffff_ffff) as u32).to_le_bytes())?;
        }
        w.write_all(&[0; 2])?;
        w.flush()
    };
    fecho(&mut w).map_err(|e| falha("", e))?;
    Ok(es.iter().filter(|e| !e.pasta).count())
}
fn local(w: &mut impl Write, e: &Entrada, grande: bool) -> io::Result<()> {
    let mut b = 0x0403_4b50u32.to_le_bytes().to_vec();
    // O bit 11 diz que o nome está em UTF-8.
    for v in [if grande { 45u16 } else { 20 }, 1 << 11, e.metodo] {
        b.extend(v.to_le_bytes());
    }
    b.extend(e.hora.to_le_bytes());
    b.extend(e.crc.to_le_bytes());
    for v in [e.dentro, e.fora] {
        b.extend((if grande { u32::MAX } else { v as u32 }).to_le_bytes());
    }
    b.extend((e.nome.len() as u16).to_le_bytes());
    b.extend((if grande { 20u16 } else { 0 }).to_le_bytes());
    b.extend(&e.nome);
    if grande {
        for v in [1u16, 16] {
            b.extend(v.to_le_bytes());
        }
        for v in [e.fora, e.dentro] {
            b.extend(v.to_le_bytes());
        }
    }
    w.write_all(&b)
}
fn central(w: &mut impl Write, e: &Entrada) -> io::Result<()> {
    let grande = e.fora.max(e.dentro).max(e.onde) >= 0xffff_ffff;
    let mut b = 0x0201_4b50u32.to_le_bytes().to_vec();
    for v in [45u16, if grande { 45 } else { 20 }, 1 << 11, e.metodo] {
        b.extend(v.to_le_bytes());
    }
    b.extend(e.hora.to_le_bytes());
    b.extend(e.crc.to_le_bytes());
    for v in [e.dentro, e.fora] {
        b.extend((if grande { u32::MAX } else { v as u32 }).to_le_bytes());
    }
    b.extend((e.nome.len() as u16).to_le_bytes());
    b.extend((if grande { 28u16 } else { 0 }).to_le_bytes());
    b.extend([0; 6]);
    b.extend((if e.pasta { 0x10u32 } else { 0x20 }).to_le_bytes());
    b.extend((if grande { u32::MAX } else { e.onde as u32 }).to_le_bytes());
    b.extend(&e.nome);
    if grande {
        for v in [1u16, 24] {
            b.extend(v.to_le_bytes());
        }
        for v in [e.fora, e.dentro, e.onde] {
            b.extend(v.to_le_bytes());
        }
    }
    w.write_all(&b)
}
struct Soma<R> {
    r: R,
    crc: Crc,
    n: u64,
}
impl<R: Read> Read for Soma<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let k = self.r.read(b)?;
        self.crc.somar(&b[..k]);
        self.n += k as u64;
        Ok(k)
    }
}

// Abrir --------------------------------------------------------------------------------------------------------------
struct Achada {
    nome: String,
    pasta: bool,
    marcas: u16,
    metodo: u16,
    hora: u32,
    crc: u32,
    dentro: u64,
    fora: u64,
    onde: u64,
    elo: bool,
}
fn n16(b: &[u8], i: usize) -> io::Result<u64> {
    b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u64).ok_or_else(estragado)
}
fn n32(b: &[u8], i: usize) -> io::Result<u64> {
    Ok(n16(b, i)? | n16(b, i + 2)? << 16)
}
fn n64(b: &[u8], i: usize) -> io::Result<u64> {
    Ok(n32(b, i)? | n32(b, i + 4)? << 32)
}
fn indice(f: &mut File) -> io::Result<Vec<Achada>> {
    let tam = f.metadata()?.len();
    let cauda = tam.min(66_000);
    f.seek(SeekFrom::Start(tam - cauda))?;
    let mut b = vec![];
    f.take(cauda).read_to_end(&mut b)?;
    // O comentário do fim pode ter dentro dele até esta marca: a certa é a que fecha a conta.
    let marcas = || (0..b.len().saturating_sub(21)).rev().filter(|i| b[*i..].starts_with(b"PK\x05\x06"));
    let i = marcas()
        .find(|i| n16(&b, i + 20).is_ok_and(|c| i + 22 + c as usize == b.len()))
        .or_else(|| marcas().next())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, t!("it isn't a .zip file")))?;
    let (mut n, mut t, mut onde) = (n16(&b, i + 10)?, n32(&b, i + 12)?, n32(&b, i + 16)?);
    // Nem todo programa passa para 64 bits quando precisa: aí a contagem dá a volta, e só o resto dela vale.
    let mut volta = 1 << 16;
    if i >= 20 && b[i - 20..].starts_with(b"PK\x06\x07") {
        f.seek(SeekFrom::Start(n64(&b, i - 12)?))?;
        let mut c = [0u8; 56];
        f.read_exact(&mut c)?;
        if !c.starts_with(b"PK\x06\x06") {
            return Err(estragado());
        }
        (n, t, onde, volta) = (n64(&c, 32)?, n64(&c, 40)?, n64(&c, 48)?, u64::MAX);
    }
    if onde.checked_add(t).is_none_or(|f| f > tam) {
        return Err(estragado());
    }
    f.seek(SeekFrom::Start(onde))?;
    let mut c = vec![];
    f.take(t).read_to_end(&mut c)?;
    let mut v = Vec::with_capacity(n.min(100_000) as usize);
    let mut i = 0;
    while c.get(i..i + 4) == Some(b"PK\x01\x02") {
        let (ln, lx, lc) = (n16(&c, i + 28)? as usize, n16(&c, i + 30)? as usize, n16(&c, i + 32)? as usize);
        let bruto = c.get(i + 46..i + 46 + ln).ok_or_else(estragado)?;
        let marcas = n16(&c, i + 8)? as u16;
        let nome = nome_de(bruto, marcas & 1 << 11 != 0);
        let mut e = Achada {
            pasta: nome.ends_with(['/', '\\']),
            nome,
            marcas,
            metodo: n16(&c, i + 10)? as u16,
            hora: n32(&c, i + 12)? as u32,
            crc: n32(&c, i + 16)? as u32,
            dentro: n32(&c, i + 20)?,
            fora: n32(&c, i + 24)?,
            onde: n32(&c, i + 42)?,
            elo: n16(&c, i + 40)? & 0xf000 == 0xa000 && n16(&c, i + 4)? >> 8 == 3,
        };
        let mut x = c.get(i + 46 + ln..i + 46 + ln + lx).ok_or_else(estragado)?;
        while x.len() >= 4 {
            let k = n16(x, 2)? as usize;
            if n16(x, 0)? == 1 {
                let mut j = 4;
                for v in [&mut e.fora, &mut e.dentro, &mut e.onde] {
                    if *v == u32::MAX as u64 {
                        *v = n64(x, j)?;
                        j += 8;
                    }
                }
            }
            x = x.get(4 + k..).unwrap_or_default();
        }
        v.push(e);
        i += 46 + ln + lx + lc;
    }
    if v.len() as u64 % volta != n {
        return Err(estragado());
    }
    Ok(v)
}
/// Programas antigos gravam o nome na página de código do DOS.
fn nome_de(b: &[u8], utf8: bool) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.into(),
        Err(_) if utf8 => String::from_utf8_lossy(b).into(),
        Err(_) => {
            let mut u = vec![0u16; b.len() + 1];
            let n = unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut u)) };
            String::from_utf16_lossy(&u[..n.max(0) as usize])
        }
    }
}
/// O caminho de dentro do .zip, só se ficar mesmo dentro do destino. Vazio é o próprio destino.
fn seguro(nome: &str) -> Option<PathBuf> {
    let mut p = PathBuf::new();
    if nome.starts_with(['/', '\\']) {
        return None;
    }
    for parte in nome.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        if parte == ".." {
            return None;
        }
        // Letras que o Windows não aceita viram "_". Isso inclui ":", que abriria outro disco ou um fluxo escondido.
        let mut s: String = parte.chars().map(|c| if c < ' ' || r#":*?"<>|"#.contains(c) { '_' } else { c }).collect();
        while s.ends_with(['.', ' ']) {
            s.pop();
        }
        if s.is_empty() {
            s.push('_');
        }
        if super::enderecos::nome_invalido(&s).is_some() {
            s.insert(0, '_');
        }
        p.push(s);
    }
    Some(p)
}
/// Não deixa um arquivo escrever mais do que prometeu: é assim que as "bombas" enchem o disco.
struct Teto<'a> {
    w: BufWriter<File>,
    crc: Crc,
    resta: u64,
    n: u64,
    anda: &'a mut dyn FnMut(u64) -> bool,
}
impl Write for Teto<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.resta = self.resta.checked_sub(b.len() as u64).ok_or_else(estragado)?;
        self.crc.somar(b);
        self.w.write_all(b)?;
        self.n += b.len() as u64;
        if !(self.anda)(self.n) {
            return Err(PAROU.into());
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}
/// Extrai para a pasta `para`, que é criada. Devolve quantos arquivos saíram. Se falhar, apaga o que tinha criado.
pub fn extrair(zip: &Path, para: &Path, passo: Passo) -> Result<usize, Erro> {
    let nome = zip.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let e = |e| falha(&nome, e);
    let diz = |m: &str| Erro::Falha(nome.clone(), m.into());
    let mut f = File::open(longo(zip)).map_err(e)?;
    let mut v = indice(&mut f).map_err(e)?;
    v.retain(|e| !e.elo && !e.nome.starts_with("__MACOSX/"));
    if v.iter().any(|e| e.marcas & 1 != 0) {
        return Err(diz(t!("it has a password; open it with the program that created it")));
    }
    if v.iter().any(|e| !matches!(e.metodo, 0 | 8)) {
        return Err(diz(t!("it uses a kind of compression we can't open yet")));
    }
    let total: u64 = v.iter().map(|e| e.fora).fold(0, u64::saturating_add);
    let mut livre = u64::MAX;
    unsafe {
        let _ = GetDiskFreeSpaceExW(&largo(para.parent().unwrap_or(para)), Some(&mut livre), None, None);
    }
    if total > livre {
        return Err(diz(&tf!("it needs {} free on the disk"; tamanho(total))));
    }
    let mut itens = vec![];
    for x in v {
        let Some(p) = seguro(&x.nome) else { return Err(Erro::Falha(x.nome, t!("it points outside the folder; nothing was extracted").into())) };
        if !x.pasta && p.as_os_str().is_empty() {
            return Err(e(estragado()));
        }
        itens.push((p, x));
    }
    // Quando tudo já está em uma pasta com o mesmo nome, não cria uma dentro da outra.
    let raiz = zip.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let nela = |p: &Path, pasta: bool| {
        let mut c = p.components();
        c.next().is_none_or(|c| c.as_os_str().to_string_lossy().to_lowercase() == raiz) && (pasta || c.next().is_some())
    };
    if itens.iter().all(|(p, x)| nela(p, x.pasta)) {
        itens.iter_mut().for_each(|(p, _)| *p = p.components().skip(1).collect());
    }
    let zona = fs::read(fluxo(zip)).ok();
    fs::create_dir(longo(para)).map_err(e)?;
    let r = tirar_todos(&mut f, &itens, para, total, zona.as_deref(), passo);
    if r.is_err() {
        let _ = fs::remove_dir_all(longo(para));
    }
    r
}
fn fluxo(p: &Path) -> PathBuf {
    let mut c = longo(p).into_os_string();
    c.push(":Zone.Identifier");
    c.into()
}
fn tirar_todos(f: &mut File, v: &[(PathBuf, Achada)], para: &Path, total: u64, zona: Option<&[u8]>, passo: Passo) -> Result<usize, Erro> {
    let (mut feito, mut n) = (0, 0);
    for (p, x) in v {
        if !passo(feito, total, &x.nome) {
            return Err(Erro::Cancelado);
        }
        let e = |e| falha(&x.nome, e);
        let alvo = para.join(p);
        if x.pasta {
            fs::create_dir_all(longo(&alvo)).map_err(e)?;
            continue;
        }
        let pasta = alvo.parent().unwrap_or(para);
        fs::create_dir_all(longo(pasta)).map_err(e)?;
        // Dois nomes que só diferem em maiúsculas não cabem na mesma pasta do Windows.
        let alvo = pasta.join(nome_livre(pasta, &alvo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), false));
        f.seek(SeekFrom::Start(x.onde)).map_err(e)?;
        let mut c = [0u8; 30];
        f.read_exact(&mut c).map_err(e)?;
        if !c.starts_with(b"PK\x03\x04") {
            return Err(e(estragado()));
        }
        let pula = n16(&c, 26).map_err(e)? + n16(&c, 28).map_err(e)?;
        f.seek(SeekFrom::Current(pula as i64)).map_err(e)?;
        let dados = BufReader::with_capacity(256 * 1024, (&*f).take(x.dentro));
        let saida = fs::OpenOptions::new().write(true).create_new(true).open(longo(&alvo)).map_err(e)?;
        let ja = feito;
        let mut anda = |k: u64| passo(ja + k, total, &x.nome);
        let mut w = Teto { w: BufWriter::with_capacity(256 * 1024, saida), crc: Crc::novo(), resta: x.fora, n: 0, anda: &mut anda };
        if x.metodo == 8 {
            inflar(dados, &mut w).map_err(e)?;
        } else {
            let mut dados = dados;
            io::copy(&mut dados, &mut w).map_err(e)?;
        }
        w.flush().map_err(e)?;
        if w.crc.valor() != x.crc || w.resta != 0 {
            return Err(e(estragado()));
        }
        // A data por último: gravar a marca da internet conta como mexer no arquivo.
        if let Some(z) = zona {
            let _ = fs::write(fluxo(&alvo), z);
        }
        if let Some(t) = hora_de(x.hora) {
            let _ = w.w.get_ref().set_modified(t);
        }
        feito += w.n;
        n += 1;
    }
    Ok(n)
}
fn hora_de(h: u32) -> Option<SystemTime> {
    let (mut l, mut u) = (FILETIME::default(), FILETIME::default());
    unsafe {
        DosDateTimeToFileTime((h >> 16) as u16, h as u16, &mut l).ok()?;
        LocalFileTimeToFileTime(&l, &mut u).ok()?;
    }
    let t = (u.dwHighDateTime as u64) << 32 | u.dwLowDateTime as u64;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(t.checked_sub(116_444_736_000_000_000)?.checked_mul(100)?))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::operacoes::provas::Mesa;
    fn base(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winshell-zip-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("coisas/vazia")).unwrap();
        fs::create_dir_all(d.join("coisas/ação")).unwrap();
        fs::write(d.join("coisas/ação/maçã.txt"), "maçã ".repeat(5000)).unwrap();
        fs::write(d.join("coisas/foto.jpg"), [0xff, 0xd8, 1, 2, 3]).unwrap();
        fs::write(d.join("solto.md"), "").unwrap();
        d
    }
    #[test]
    fn vai_e_volta() {
        let d = base("volta");
        let z = d.join("coisas.zip");
        assert_eq!(compactar(&[d.join("coisas"), d.join("solto.md")], &z, &Parar::default(), &mut |_, _, _| true), Ok((3, z.clone())));
        assert!(z.metadata().unwrap().len() < 2000);
        fs::write(fluxo(&z), "[ZoneTransfer]\nZoneId=3\n").unwrap();
        assert_eq!(extrair(&z, &d.join("saida"), &mut |_, _, _| true), Ok(3));
        assert_eq!(fs::read_to_string(d.join("saida/coisas/ação/maçã.txt")).unwrap(), "maçã ".repeat(5000));
        assert!(d.join("saida/coisas/vazia").is_dir() && d.join("saida/solto.md").metadata().unwrap().len() == 0);
        assert!(fs::read_to_string(fluxo(&d.join("saida/coisas/foto.jpg"))).unwrap().contains("ZoneId=3"));
        let dif = |a: &str, b: &str| (Item::de_caminho(&d.join(a)).unwrap().modif - Item::de_caminho(&d.join(b)).unwrap().modif).abs();
        assert!(dif("coisas/foto.jpg", "saida/coisas/foto.jpg") <= 2 * SEGUNDO);
        // Uma pasta só, com o nome do .zip: não repete.
        fs::remove_file(&z).unwrap();
        compactar(&[d.join("coisas")], &z, &Parar::default(), &mut |_, _, _| true).unwrap();
        extrair(&z, &d.join("de novo"), &mut |_, _, _| true).unwrap();
        assert!(d.join("de novo/foto.jpg").exists());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn cancelar_nao_deixa_resto() {
        let d = base("cancela");
        let z = d.join("a.zip");
        assert_eq!(compactar(&[d.join("coisas")], &z, &Parar::default(), &mut |f, _, _| f == 0), Err(Erro::Cancelado));
        assert!(!z.exists());
        compactar(&[d.join("coisas")], &z, &Parar::default(), &mut |_, _, _| true).unwrap();
        assert_eq!(extrair(&z, &d.join("s"), &mut |f, _, _| f == 0), Err(Erro::Cancelado));
        assert!(!d.join("s").exists());
        // Um byte trocado no meio dos dados é percebido.
        let mut b = fs::read(&z).unwrap();
        for i in 100..140 {
            b[i] ^= 0xff;
        }
        fs::write(&z, b).unwrap();
        assert!(matches!(extrair(&z, &d.join("s"), &mut |_, _, _| true), Err(Erro::Falha(..))));
        assert!(!d.join("s").exists());
        fs::write(&z, "nada").unwrap();
        assert!(matches!(extrair(&z, &d.join("s"), &mut |_, _, _| true), Err(Erro::Falha(_, m)) if m.contains("não é")));
        fs::remove_dir_all(d).unwrap();
    }
    fn por_no_zip(m: &Mesa, v: &[&str]) -> Result<usize, Erro> {
        let v: Vec<PathBuf> = v.iter().map(|n| m.join(n)).collect();
        compactar(&v, &m.join("x.zip"), &Parar::default(), &mut |_, _, _| true).map(|x| x.0)
    }
    fn tirar(m: &Mesa) -> Result<usize, Erro> {
        extrair(&m.join("x.zip"), &m.join("saida"), &mut |_, _, _| true)
    }
    /// Um arquivo de um .zip montado à mão, para mentir onde for preciso.
    #[derive(Clone)]
    struct Mao {
        nome: Vec<u8>,
        dados: Vec<u8>,
        marcas: u16,
        metodo: u16,
        fora: u32,
        crc: u32,
        elo: bool,
    }
    fn mao(nome: &str, dados: &str) -> Mao {
        let mut crc = Crc::novo();
        crc.somar(dados.as_bytes());
        Mao { nome: nome.into(), dados: dados.into(), marcas: 1 << 11, metodo: 0, fora: dados.len() as u32, crc: crc.valor(), elo: false }
    }
    /// Tudo de 1º de janeiro de 2024. `conta` é quantos o fim diz que são.
    fn a_mao(z: &Path, v: &[Mao], conta: u16, comentario: &[u8]) {
        let (mut b, mut c) = (vec![], vec![]);
        for x in v {
            let onde = b.len() as u32;
            let mut meio: Vec<u8> = [20, x.marcas, x.metodo].into_iter().flat_map(u16::to_le_bytes).collect();
            meio.extend([0x5821_0000, x.crc, x.dados.len() as u32, x.fora, x.nome.len() as u32].into_iter().flat_map(u32::to_le_bytes));
            b.extend([b"PK\x03\x04", &meio[..], &x.nome, &x.dados].concat());
            let (feito, atributos) = if x.elo { (3, 0xa1ff_0000) } else { (0, 0x20) };
            c.extend([b"PK\x01\x02\x14", &[feito][..], &meio, &[0; 6], &u32::to_le_bytes(atributos), &onde.to_le_bytes(), &x.nome].concat());
        }
        let fim = [c.len() as u32, b.len() as u32].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        let (conta, sobra) = (conta.to_le_bytes(), (comentario.len() as u16).to_le_bytes());
        fs::write(z, [&b[..], &c, b"PK\x05\x06\0\0\0\0", &conta, &conta, &fim, &sobra, comentario].concat()).unwrap();
    }
    /// Sem ZIP64, a contagem do fim só tem 16 bits: 65.543 arquivos aparecem como 7, e só 7 eram extraídos, sem aviso.
    #[test]
    fn mais_arquivos_do_que_a_contagem_diz() {
        let m = Mesa::nova("zip conta", &[]);
        let z = m.join("x.zip");
        a_mao(&z, &vec![mao("a.txt", "x"); 65_543], 7, b"");
        assert_eq!(indice(&mut File::open(&z).unwrap()).unwrap().len(), 65_543);
        for conta in [2, 4] {
            a_mao(&z, &[mao("a.txt", "1"), mao("b.txt", "2"), mao("c.txt", "3")], conta, b"");
            assert!(matches!(tirar(&m), Err(Erro::Falha(..))), "{conta}");
            assert!(!m.join("saida").exists());
        }
    }
    #[test]
    fn comentario_com_a_marca_do_fim() {
        let m = Mesa::nova("zip comentario", &[]);
        a_mao(&m.join("x.zip"), &[mao("a.txt", "1")], 1, b"feito por mim PK\x05\x06 com 22 letras depois da marca");
        assert_eq!(tirar(&m), Ok(1));
        // Com lixo depois do fim, ainda abre.
        a_mao(&m.join("x.zip"), &[mao("a.txt", "1")], 1, b"");
        let b = fs::read(m.join("x.zip")).unwrap();
        fs::write(m.join("x.zip"), [&b[..], b"\r\n"].concat()).unwrap();
        fs::remove_dir_all(m.join("saida")).unwrap();
        assert_eq!(tirar(&m), Ok(1));
    }
    /// Da busca vêm itens de pastas diferentes com o mesmo nome. Os dois iam com o mesmo nome, e um cobria o outro ao extrair.
    #[test]
    fn dois_itens_de_mesmo_nome_no_zip() {
        let m = Mesa::nova(
            "zip nomes",
            &[("a/nota.txt", "de a"), ("b/NOTA.txt", "de b"), ("c/nota (2).txt", "de c"), ("a/fotos/1.txt", "fotos de a"), ("b/fotos/1.txt", "fotos de b")],
        );
        assert_eq!(por_no_zip(&m, &["a/nota.txt", "b/NOTA.txt", "c/nota (2).txt", "a/fotos", "b/fotos"]), Ok(5));
        let mut f = File::open(m.join("x.zip")).unwrap();
        let mut nomes: Vec<String> = indice(&mut f).unwrap().into_iter().map(|x| x.nome.to_lowercase()).collect();
        nomes.sort();
        nomes.dedup();
        assert_eq!(nomes.len(), 7, "{nomes:?}");
        assert_eq!(tirar(&m), Ok(5));
        let mut v: Vec<String> = m.ver().iter().filter(|l| l.starts_with("saida")).filter_map(|l| Some(l.split_once('=')?.1.to_string())).collect();
        v.sort();
        assert_eq!(v, ["de a", "de b", "de c", "fotos de a", "fotos de b"]);
    }
    /// `tar -a -cf x.zip .` põe um "./" na frente de tudo.
    #[test]
    fn zip_que_comeca_em_ponto_barra() {
        let m = Mesa::nova("zip ponto", &[]);
        a_mao(&m.join("x.zip"), &[mao("./", ""), mao("./a.txt", "1"), mao("./sub/", ""), mao("./sub/b.txt", "2")], 4, b"");
        assert_eq!(tirar(&m), Ok(2));
        assert_eq!(fs::read_to_string(m.join("saida/a.txt")).unwrap() + &fs::read_to_string(m.join("saida/sub/b.txt")).unwrap(), "12");
        // Mesmo assim, a pasta com o nome do .zip não se repete.
        fs::remove_dir_all(m.join("saida")).unwrap();
        a_mao(&m.join("x.zip"), &[mao("./", ""), mao("./X/", ""), mao("./X/a.txt", "1")], 3, b"");
        assert_eq!(tirar(&m), Ok(1));
        assert!(m.join("saida/a.txt").exists());
        // Um arquivo sem nome não tem para onde ir: melhor avisar.
        fs::remove_dir_all(m.join("saida")).unwrap();
        a_mao(&m.join("x.zip"), &[mao("a.txt", "1"), mao(".", "2")], 2, b"");
        assert!(tirar(&m).is_err() && !m.join("saida").exists());
    }
    /// A marca de "veio da internet" mexe na data do arquivo: gravada por último, tudo parecia de hoje.
    #[test]
    fn a_data_de_dentro_do_zip_vale() {
        let m = Mesa::nova("zip data", &[]);
        a_mao(&m.join("x.zip"), &[mao("a.txt", "1")], 1, b"");
        for (zona, para) in [(false, "sem"), (true, "com")] {
            if zona {
                fs::write(fluxo(&m.join("x.zip")), "[ZoneTransfer]\nZoneId=3\n").unwrap();
            }
            extrair(&m.join("x.zip"), &m.join(para), &mut |_, _, _| true).unwrap();
            let a = m.join(para).join("a.txt");
            let quando = fs::metadata(&a).unwrap().modified().unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
            // 2024-01-01, com um dia de folga para o fuso.
            assert!(quando.abs_diff(1_704_067_200) <= 86_400, "{para}: {quando}");
            assert_eq!(fs::read_to_string(fluxo(&a)).is_ok(), zona);
        }
    }
    #[test]
    fn o_que_nao_se_pode_abrir_nao_deixa_nada() {
        let m = Mesa::nova("zip recusa", &[]);
        let bom = mao("bom.txt", "bom");
        let casos = [
            ("senha", Mao { marcas: 1, ..mao("a.txt", "1") }),
            ("método", Mao { metodo: 12, ..mao("a.txt", "1") }),
            ("promete menos", Mao { fora: 2, ..mao("a.txt", "12345") }),
            ("promete mais", Mao { fora: 9, ..mao("a.txt", "12345") }),
            ("soma", Mao { crc: 1, ..mao("a.txt", "1") }),
            ("para fora", mao("../fora.txt", "1")),
            ("para fora pelo meio", mao("a/../../fora.txt", "1")),
            ("dados que não abrem", Mao { metodo: 8, ..mao("a.txt", "isto não é deflate") }),
        ];
        for (qual, x) in casos {
            a_mao(&m.join("x.zip"), &[bom.clone(), x], 2, b"");
            assert!(matches!(tirar(&m), Err(Erro::Falha(..))), "{qual}");
            assert_eq!(fs::read_dir(&*m).unwrap().count(), 1, "{qual}");
            assert!(!m.parent().unwrap().join("fora.txt").exists());
        }
        // Atalhos de Linux ficam de fora, e maiúsculas não fazem um cobrir o outro.
        a_mao(&m.join("x.zip"), &[mao("A.txt", "1"), mao("a.txt", "2"), Mao { elo: true, ..mao("elo", "/etc") }], 3, b"");
        assert_eq!(tirar(&m), Ok(2));
        assert_eq!(fs::read_to_string(m.join("saida/a (2).txt")).unwrap(), "2");
    }
    /// Mais de 65.535 itens pedem o fim de 64 bits.
    #[test]
    fn contagem_de_64_bits() {
        let m = Mesa::nova("zip 64", &[]);
        let z = m.join("x.zip");
        let pasta = Item { pasta: true, ..Default::default() };
        let lista: Vec<_> = (0..65_600).map(|n| (PathBuf::new(), format!("p{n}"), pasta.clone())).collect();
        escrever(File::create(&z).unwrap(), &lista, 0, &mut |_, _, _| true).unwrap();
        let v = indice(&mut File::open(&z).unwrap()).unwrap();
        assert!(v.len() == 65_600 && v.iter().all(|x| x.pasta) && v[65_599].nome == "p65599/");
    }
    /// Enquanto não está pronto, o .zip não tem o nome de um .zip: se o PC desligar no meio, ninguém acha que está inteiro.
    #[test]
    fn so_ganha_o_nome_quando_esta_pronto() {
        let m = Mesa::nova("zip nome", &[("a.txt", "1"), ("b.txt", "2")]);
        let z = m.join("x.zip");
        let mut vistos = 0;
        let r = compactar(&[m.join("a.txt"), m.join("b.txt")], &z, &Parar::default(), &mut |_, _, _| {
            vistos += 1;
            assert!(!z.exists());
            true
        });
        assert!(r == Ok((2, z.clone())) && vistos > 0);
        // Outro programa fez um arquivo com esse nome enquanto isso: os dois ficam.
        fs::remove_file(&z).unwrap();
        let r = compactar(&[m.join("a.txt")], &z, &Parar::default(), &mut |_, _, _| fs::write(&z, "de outro").is_ok());
        assert_eq!(r, Ok((1, m.join("x (2).zip"))));
        assert_eq!(fs::read_to_string(&z).unwrap(), "de outro");
        assert_eq!(fs::read_dir(&*m).unwrap().count(), 4);
    }
    #[test]
    fn cancelar_enquanto_ainda_olha_as_pastas() {
        let m = Mesa::nova("zip cancela", &[("raiz/a.txt", "1"), ("raiz/sub/b.txt", "2")]);
        let p = Parar::default();
        p.parar();
        let mut passos = 0;
        let r = compactar(&[m.join("raiz")], &m.join("x.zip"), &p, &mut |_, _, _| {
            passos += 1;
            true
        });
        assert_eq!((r, passos), (Err(Erro::Cancelado), 0));
        assert!(!m.join("x.zip").exists());
    }
    /// Um nome qualquer nunca sai do destino, e sempre é um nome que o Windows aceita.
    #[test]
    fn nomes_ao_acaso_ficam_dentro() {
        let pedacos = ["..", ".", "/", "\\", "a", " ", "...", "C:", "con", "nul.txt", ":", "é", "\0", "x.", "*", "aux", "~", "\u{202e}", "\n"];
        let mut n = 7u64;
        for _ in 0..20_000 {
            let mut nome = String::new();
            for _ in 0..=n >> 40 & 7 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                nome += pedacos[(n >> 33) as usize % pedacos.len()];
            }
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let Some(p) = seguro(&nome) else { continue };
            for c in p.components() {
                let std::path::Component::Normal(c) = c else { panic!("{nome:?} virou {p:?}") };
                let c = c.to_string_lossy();
                assert!(super::super::enderecos::nome_invalido(&c).is_none() && !c.ends_with(['.', ' ']) && !c.contains(|c| c < ' '), "{nome:?} virou {p:?}");
            }
        }
    }
    /// Bytes trocados ao acaso: ou abre, ou avisa sem deixar nada; nunca trava nem grava fora.
    #[test]
    fn estragado_de_qualquer_jeito() {
        let m = Mesa::nova("zip ao acaso", &[("raiz/a.txt", "um texto que se repete, que se repete, que se repete"), ("raiz/sub/b.txt", "outro")]);
        por_no_zip(&m, &["raiz"]).unwrap();
        let certo = fs::read(m.join("x.zip")).unwrap();
        let mut n = 11u64;
        for volta in 0..120 {
            let mut b = certo.clone();
            for _ in 0..=volta % 4 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let i = (n >> 33) as usize % b.len();
                b[i] = (n >> 25) as u8;
            }
            if volta % 9 == 0 {
                b.truncate((n >> 33) as usize % certo.len());
            }
            fs::write(m.join("x.zip"), b).unwrap();
            if tirar(&m).is_ok() {
                fs::remove_dir_all(m.join("saida")).unwrap();
            }
            let mut v: Vec<_> = fs::read_dir(&*m).unwrap().flatten().map(|e| e.file_name()).collect();
            v.sort();
            assert_eq!(v, ["raiz", "x.zip"], "volta {volta}");
        }
    }
    /// As pastas do OneDrive têm a mesma marca de um atalho de pasta, e ficavam de fora sem ninguém avisar.
    #[test]
    fn pastas_do_onedrive_entram() {
        let m = crate::operacoes::provas::com_onedrive("zip onedrive");
        assert_eq!(por_no_zip(&m, &["raiz"]), Ok(3));
        assert_eq!(extrair(&m.join("x.zip"), &m.join("saida"), &mut |_, _, _| true), Ok(3));
        assert_eq!(fs::read_to_string(m.join("saida/raiz/Documentos/2026/nota.txt")).unwrap(), "6789");
        assert!(m.join("saida/raiz/Documentos").is_dir() && !m.join("saida/raiz/Documentos/volta").exists());
    }
    #[test]
    fn nomes_perigosos() {
        for n in ["../x", "a/../../x", "/x", "\\\\casa\\x", "a\\..\\..\\b", "./../x", "//", ".."] {
            assert_eq!(seguro(n), None, "{n}");
        }
        assert_eq!(seguro("C:/Windows/x"), Some(PathBuf::from("C_\\Windows\\x")));
        assert_eq!(seguro("a/con.txt"), Some(PathBuf::from("a\\_con.txt")));
        assert_eq!(seguro("a. /b:c"), Some(PathBuf::from("a\\b_c")));
        assert_eq!(nome_de(&[0x87, b'a'], false), "ça");
    }
}
