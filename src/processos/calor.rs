//! Temperaturas. Placas de vídeo e SSDs o Windows entrega sem administrador. O processador só um driver lê, e os HDs antigos só contam a um
//! administrador: esses vêm do `winshell-sensores`. Sem ele, a do processador ainda vem do MSI Afterburner, se estiver aberto.
//! `unsafe` aqui: consultas ao driver de vídeo e aos discos, cada uma em um bloco nosso, e a leitura da memória que o Afterburner publica.
use crate::canal::{chamar, Lado};
use std::{
    ffi::c_void,
    io::Read,
    mem::{offset_of, size_of, size_of_val},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    sync::{
        atomic::{AtomicBool, Ordering::*},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Wdk::Graphics::Direct3D::*,
    Win32::{
        Foundation::*,
        System::{Ioctl::*, Memory::*, Power::GetDevicePowerState, IO::DeviceIoControl},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Peca {
    Processador,
    Video,
    Disco,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Calor {
    pub peca: Peca,
    pub nome: String,
    pub graus: f64,
    /// A partir daqui o fabricante considera quente demais.
    pub limite: Option<f64>,
    /// Giros por minuto da ventoinha, se a peça tiver uma.
    pub giros: Option<u32>,
}
impl Peca {
    pub fn nome(self) -> &'static str {
        [t!("Processor"), t!("Graphics"), t!("Disk")][self as usize]
    }
}
/// O programa que lê como administrador, e a tarefa que o liga.
pub const LEITOR: &str = "winshell-sensores";
/// O que ele conta: do processador (`disco` vazio) ou do disco com aquele número.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medida {
    pub disco: Option<u8>,
    pub graus: f64,
    pub limite: Option<f64>,
}
/// Um byte com quantas são e 5 para cada: quem, e graus e limite em décimos.
pub fn escrever(l: &[Medida]) -> Vec<u8> {
    let l = &l[..l.len().min(32)];
    let mut b = vec![l.len() as u8];
    for m in l {
        b.push(m.disco.map_or(0, |d| d.saturating_add(1)));
        b.extend(((m.graus * 10.0) as i16).to_le_bytes());
        b.extend(((m.limite.unwrap_or(0.0) * 10.0) as i16).to_le_bytes());
    }
    b
}
pub fn entender(b: &[u8]) -> Option<Vec<Medida>> {
    let (n, resto) = b.split_first()?;
    if resto.len() != *n as usize * 5 {
        return None;
    }
    let d = |a: u8, b: u8| i16::from_le_bytes([a, b]) as f64 / 10.0;
    let l = resto.chunks_exact(5).map(|m| Medida { disco: m[0].checked_sub(1), graus: d(m[1], m[2]), limite: Some(d(m[3], m[4])).filter(|l| *l > 0.0) });
    Some(l.filter(|m| possivel(m.graus)).collect())
}
/// O leitor com administrador, ligado enquanto isto existir. Só existe com as temperaturas à vista.
pub struct Leitor {
    vivo: Arc<AtomicBool>,
}
impl Drop for Leitor {
    fn drop(&mut self) {
        self.vivo.store(false, Release);
    }
}
impl Leitor {
    /// `contou`: onde fica o que ele contou por último, para quem mede em outra linha.
    pub fn ligar(contou: Arc<Mutex<Vec<Medida>>>) -> Leitor {
        let l = Leitor { vivo: Arc::new(AtomicBool::new(true)) };
        let vivo = l.vivo.clone();
        std::thread::spawn(move || {
            let guardar = |v: Vec<Medida>| {
                if let Ok(mut r) = contou.lock() {
                    *r = v;
                }
            };
            let mut falhas = 0;
            while vivo.load(Acquire) {
                if let Some(mut f) = chamar(LEITOR, Lado::SoFala) {
                    falhas = 0;
                    let mut b = [0u8; 256];
                    while let (true, Ok(n @ 1..)) = (vivo.load(Acquire), f.read(&mut b)) {
                        if let Some(v) = entender(&b[..n]) {
                            guardar(v);
                        }
                    }
                }
                guardar(vec![]);
                falhas += 1;
                // Sem o leitor instalado, tentar sem parar só gastaria.
                for _ in 0..if falhas < 4 { 10 } else { 300 } {
                    if !vivo.load(Acquire) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        });
        l
    }
}
struct Placa {
    adaptador: u32,
    nome: String,
    limite: Option<f64>,
}
struct Disco {
    indice: u8,
    nome: String,
    /// A que ele conta a qualquer um. Sem ela, só o leitor com administrador a alcança.
    medida: Option<Medida>,
}
pub struct Sensores {
    placas: Vec<Placa>,
    discos: Vec<Disco>,
    lidos: Option<Instant>,
}
impl Default for Sensores {
    fn default() -> Self {
        Sensores { placas: placas(), discos: vec![], lidos: None }
    }
}
impl Drop for Sensores {
    fn drop(&mut self) {
        for p in &self.placas {
            unsafe {
                let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: p.adaptador });
            }
        }
    }
}
/// Fora disso não é leitura: é um sensor que não existe ou responde um número qualquer.
fn possivel(g: f64) -> bool {
    (1.0..=130.0).contains(&g)
}
impl Sensores {
    /// `remoto`: o que o leitor com administrador contou por último.
    pub fn ler(&mut self, remoto: &[Medida]) -> Vec<Calor> {
        self.ler_com(remoto, Instant::now(), discos)
    }
    fn ler_com(&mut self, remoto: &[Medida], agora: Instant, discos: impl Fn() -> Vec<Disco>) -> Vec<Calor> {
        let do_leitor = remoto.iter().find(|m| m.disco.is_none()).map(|m| Calor {
            peca: Peca::Processador,
            nome: Peca::Processador.nome().into(),
            graus: m.graus,
            limite: m.limite,
            giros: None,
        });
        let mut v: Vec<Calor> = do_leitor.or_else(processador).into_iter().collect();
        for p in &self.placas {
            let mut d = D3DKMT_ADAPTER_PERFDATA::default();
            if perguntar(p.adaptador, KMTQAITYPE_ADAPTERPERFDATA, &mut d) && possivel(d.Temperature as f64 / 10.0) {
                v.push(Calor { peca: Peca::Video, nome: p.nome.clone(), graus: d.Temperature as f64 / 10.0, limite: p.limite, giros: (d.FanRPM > 0 && d.FanRPM < 20_000).then_some(d.FanRPM) });
            }
        }
        // Discos esquentam devagar, e perguntar toda hora só atrapalha. A lista vem junto: um pode ter sido posto ou tirado.
        if self.lidos.is_none_or(|q| agora - q > Duration::from_secs(5)) {
            (self.lidos, self.discos) = (Some(agora), discos());
        }
        for d in &self.discos {
            if let Some(m) = d.medida.as_ref().or_else(|| remoto.iter().find(|m| m.disco == Some(d.indice))) {
                v.push(Calor { peca: Peca::Disco, nome: d.nome.clone(), graus: m.graus, limite: m.limite, giros: None });
            }
        }
        v
    }
}
/// Só para o leitor com administrador, que alcança também os discos antigos.
pub fn dos_discos() -> Vec<Medida> {
    discos().into_iter().filter_map(|d| d.medida).collect()
}

// Placas de vídeo --------------------------------------------------------------------------------------------------------
fn perguntar<T>(adaptador: u32, tipo: KMTQUERYADAPTERINFOTYPE, d: &mut T) -> bool {
    let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: adaptador, Type: tipo, pPrivateDriverData: d as *mut T as _, PrivateDriverDataSize: size_of::<T>() as u32 };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok()
}
fn placas() -> Vec<Placa> {
    let mut l = [D3DKMT_ADAPTERINFO::default(); 16];
    let mut e = D3DKMT_ENUMADAPTERS2 { NumAdapters: l.len() as u32, pAdapters: l.as_mut_ptr() };
    if unsafe { D3DKMTEnumAdapters2(&mut e) }.is_err() {
        return vec![];
    }
    let mut v: Vec<Placa> = vec![];
    for a in &l[..(e.NumAdapters as usize).min(l.len())] {
        let mut d = D3DKMT_ADAPTER_PERFDATA::default();
        let mut r = Box::new(D3DKMT_ADAPTERREGISTRYINFO::default());
        // Sem temperatura (vídeo de programa, vídeo do processador): fica de fora.
        if !perguntar(a.hAdapter, KMTQAITYPE_ADAPTERPERFDATA, &mut d) || d.Temperature == 0 || !perguntar(a.hAdapter, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut *r) {
            unsafe {
                let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter });
            }
            continue;
        }
        let mut c = D3DKMT_ADAPTER_PERFDATACAPS::default();
        perguntar(a.hAdapter, KMTQAITYPE_ADAPTERPERFDATA_CAPS, &mut c);
        let limite = [c.TemperatureWarning, c.TemperatureMax].into_iter().map(|t| t as f64 / 10.0).find(|t| (60.0..=125.0).contains(t));
        let t = &{ r.AdapterString };
        let fim = t.iter().position(|c| *c == 0).unwrap_or(t.len());
        v.push(Placa { adaptador: a.hAdapter, nome: String::from_utf16_lossy(&t[..fim]), limite });
    }
    v
}

// Discos -----------------------------------------------------------------------------------------------------------------
fn consultar(f: &std::fs::File, qual: STORAGE_PROPERTY_ID, b: &mut [u64]) -> bool {
    let q = STORAGE_PROPERTY_QUERY { PropertyId: qual, QueryType: PropertyStandardQuery, ..Default::default() };
    let mut n = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(f.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&q as *const _ as *const c_void),
            size_of_val(&q) as u32,
            Some(b.as_mut_ptr() as _),
            size_of_val(b) as u32,
            Some(&mut n),
            None,
        )
    }
    .is_ok()
        && n >= 16
}
/// Cada um é aberto, perguntado e fechado: um disco aberto aqui impediria de remover o pen drive com segurança.
fn discos() -> Vec<Disco> {
    let mut v = vec![];
    for i in 0..16u8 {
        // Sem pedir leitura nem escrita: basta para perguntar, e não exige administrador.
        let Ok(arquivo) = std::fs::OpenOptions::new().access_mode(0).share_mode(7).open(format!(r"\\.\PhysicalDrive{i}")) else { continue };
        let mut b = [0u64; 128];
        let nome = if consultar(&arquivo, StorageDeviceProperty, &mut b) {
            // SAFETY: o bloco é maior que a estrutura e está alinhado; o texto é procurado só dentro dele.
            let d = unsafe { &*(b.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
            texto_em(&b, d.ProductIdOffset as usize)
        } else {
            String::new()
        };
        v.push(Disco { indice: i, nome: if nome.is_empty() { tf!("Disk {i}", i) } else { nome }, medida: do_disco(i, &arquivo) });
    }
    v
}
fn texto_em(b: &[u64], de: usize) -> String {
    let b: Vec<u8> = b.iter().flat_map(|x| x.to_ne_bytes()).collect();
    if de == 0 || de >= b.len() {
        return String::new();
    }
    let fim = b[de..].iter().position(|c| *c == 0).map_or(b.len(), |n| de + n);
    String::from_utf8_lossy(&b[de..fim]).trim().to_string()
}
fn do_disco(indice: u8, f: &std::fs::File) -> Option<Medida> {
    // Um disco parado continua parado.
    let mut ligado = BOOL(1);
    if unsafe { GetDevicePowerState(HANDLE(f.as_raw_handle()), &mut ligado) }.as_bool() && !ligado.as_bool() {
        return None;
    }
    let mut b = [0u64; 64];
    if !consultar(f, StorageDeviceTemperatureProperty, &mut b) {
        let graus = do_smart(f)?;
        return Some(Medida { disco: Some(indice), graus, limite: Some(60.0) });
    }
    // SAFETY: bloco maior que a estrutura, alinhado, e quantos sensores cabem é conferido.
    let d = unsafe { &*(b.as_ptr() as *const STORAGE_TEMPERATURE_DATA_DESCRIPTOR) };
    let cabem = (size_of_val(&b) - offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo)) / size_of::<STORAGE_TEMPERATURE_INFO>();
    let l = unsafe { std::slice::from_raw_parts(d.TemperatureInfo.as_ptr(), (d.InfoCount as usize).min(cabem)) };
    let graus = l.iter().map(|t| t.Temperature as f64).find(|t| possivel(*t))?;
    let limite = Some(d.WarningTemperature as f64).filter(|t| (40.0..=110.0).contains(t));
    Some(Medida { disco: Some(indice), graus, limite })
}

/// HDs antigos só contam pela tabela SMART. Perguntar não acorda nem muda nada no disco.
fn do_smart(f: &std::fs::File) -> Option<f64> {
    let mut d = STORAGE_PREDICT_FAILURE::default();
    let mut n = 0;
    unsafe {
        DeviceIoControl(HANDLE(f.as_raw_handle()), IOCTL_STORAGE_PREDICT_FAILURE, None, 0, Some(&mut d as *mut _ as _), size_of_val(&d) as u32, Some(&mut n), None).ok()?;
    }
    (n as usize >= 4 + 362).then(|| da_tabela(&d.VendorSpecific)).flatten()
}
/// Trinta medidas de 12 bytes depois de 2 de versão. A 194 é a temperatura, e a 190 a do ar; o valor está no primeiro byte cru.
fn da_tabela(b: &[u8; 512]) -> Option<f64> {
    let de = |qual: u8| b[2..362].chunks_exact(12).find(|a| a[0] == qual).map(|a| a[5] as f64).filter(|t| possivel(*t));
    de(194).or_else(|| de(190))
}

// Processador ------------------------------------------------------------------------------------------------------------
/// A memória que o MSI Afterburner publica para outros programas enquanto está aberto.
fn processador() -> Option<Calor> {
    unsafe {
        let m = OpenFileMappingW(FILE_MAP_READ.0, false, w!("MAHMSharedMemory")).ok()?;
        let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0);
        let mut r = None;
        if !v.Value.is_null() {
            let mut i = MEMORY_BASIC_INFORMATION::default();
            if VirtualQuery(Some(v.Value), &mut i, size_of_val(&i)) != 0 {
                // Copiado antes de ler: o Afterburner pode estar escrevendo.
                let mut b = vec![0u8; i.RegionSize.min(1 << 20)];
                std::ptr::copy_nonoverlapping(v.Value as *const u8, b.as_mut_ptr(), b.len());
                r = do_afterburner(&b);
            }
            let _ = UnmapViewOfFile(v);
        }
        let _ = CloseHandle(m);
        r
    }
    .map(|graus| Calor { peca: Peca::Processador, nome: t!("Processor").into(), graus, limite: Some(95.0), giros: None })
}
/// Cabeçalho com assinatura, tamanho dele, quantas medidas e o tamanho de cada uma. Cada medida: cinco textos de 260 e o valor.
fn do_afterburner(b: &[u8]) -> Option<f64> {
    let n = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    if n(0)? != 0x4D41484D {
        return None;
    }
    let (inicio, quantas, passo) = (n(8)?, n(12)?.min(1024), n(16)?);
    (0..quantas).find_map(|i| {
        let e = b.get(inicio + i * passo..)?;
        let nome = e.get(..260)?;
        let fim = nome.iter().position(|c| *c == 0)?;
        if &nome[..fim] != b"CPU temperature" {
            return None;
        }
        let g = f32::from_le_bytes(e.get(1300..1304)?.try_into().ok()?) as f64;
        possivel(g).then_some(g)
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn memoria_do_afterburner() {
        let mut b = vec![0u8; 32 + 2 * 1324];
        for (i, n) in [0x4D41484Du32, 0x20000, 32, 2, 1324].into_iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&n.to_le_bytes());
        }
        let e = 32 + 1324;
        b[32..47].copy_from_slice(b"GPU temperature");
        b[e..e + 15].copy_from_slice(b"CPU temperature");
        b[e + 1300..e + 1304].copy_from_slice(&61.5f32.to_le_bytes());
        assert_eq!(do_afterburner(&b), Some(61.5));
        // Cortada, vazia, com outra assinatura ou com um valor sem sentido.
        assert_eq!(do_afterburner(&b[..e + 900]), None);
        assert_eq!(do_afterburner(&[]), None);
        b[e + 1300..e + 1304].copy_from_slice(&f32::MAX.to_le_bytes());
        assert_eq!(do_afterburner(&b), None);
        b[0] = 0;
        assert_eq!(do_afterburner(&b), None);
    }
    #[test]
    fn o_que_o_leitor_conta() {
        let l = vec![Medida { disco: None, graus: 47.0, limite: Some(100.0) }, Medida { disco: Some(0), graus: 33.5, limite: None }];
        assert_eq!(entender(&escrever(&l)), Some(l));
        assert_eq!(entender(&[]), None);
        assert_eq!(entender(&[2, 0, 0, 0, 0, 0]), None);
        assert_eq!(entender(&[1, 0, 255, 127, 0, 0]), Some(vec![]));
    }
    #[test]
    fn tabela_smart() {
        let mut b = [0u8; 512];
        assert_eq!(da_tabela(&b), None);
        (b[2], b[2 + 5]) = (1, 77);
        (b[14], b[14 + 5]) = (190, 31);
        assert_eq!(da_tabela(&b), Some(31.0));
        (b[26], b[26 + 5]) = (194, 33);
        assert_eq!(da_tabela(&b), Some(33.0));
        b[26 + 5] = 0;
        assert_eq!(da_tabela(&b), Some(31.0));
    }
    #[test]
    fn disco_posto_e_tirado_com_a_tela_aberta() {
        let d = |indice, graus: Option<f64>| Disco { indice, nome: format!("d{indice}"), medida: graus.map(|graus| Medida { disco: Some(indice), graus, limite: None }) };
        let mut s = Sensores { placas: vec![], discos: vec![], lidos: None };
        let t = Instant::now();
        let mut ver = |seg, remoto: &[Medida], discos: &dyn Fn() -> Vec<Disco>| {
            let v = s.ler_com(remoto, t + Duration::from_secs(seg), discos);
            v.into_iter().filter(|c| c.peca == Peca::Disco).map(|c| (c.nome, c.graus)).collect::<Vec<_>>()
        };
        let n = |v: &[(&str, f64)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
        assert_eq!(ver(0, &[], &|| vec![d(0, Some(40.0))]), n(&[("d0", 40.0)]));
        // Logo em seguida ninguém é incomodado.
        assert_eq!(ver(2, &[], &|| panic!("cedo demais")), n(&[("d0", 40.0)]));
        // Um HD antigo ligado agora, que só o leitor com administrador mede.
        let remoto = [Medida { disco: None, graus: 50.0, limite: None }, Medida { disco: Some(1), graus: 33.0, limite: None }];
        assert_eq!(ver(6, &remoto, &|| vec![d(0, Some(41.0)), d(1, None)]), n(&[("d0", 41.0), ("d1", 33.0)]));
        assert_eq!(ver(12, &remoto, &|| vec![d(0, Some(42.0))]), n(&[("d0", 42.0)]));
    }
    #[test]
    fn texto_so_de_dentro_do_bloco() {
        let b = [u64::from_le_bytes(*b"12345 Di"), u64::from_le_bytes(*b"sco X\0yz"), u64::from_le_bytes(*b"sem zero")];
        assert_eq!((texto_em(&b, 5), texto_em(&b, 16), texto_em(&b, 23)), ("Disco X".into(), "sem zero".into(), "o".into()));
        // Zero é como o Windows diz que não há; além do bloco, o disco contou um lugar que não existe.
        assert!([0, 13, 24, 25, usize::MAX].iter().all(|de| texto_em(&b, *de).is_empty()));
    }
    /// O que este computador informar tem de fazer sentido; não informar nada também vale.
    #[test]
    fn leitura_de_verdade() {
        let mut s = Sensores::default();
        for c in s.ler(&[]) {
            println!("{c:?}");
            assert!(possivel(c.graus) && !c.nome.is_empty(), "{c:?}");
        }
    }
}
