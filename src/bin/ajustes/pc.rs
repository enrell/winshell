//! O que é este PC: peças, discos, versão do Windows, energia. Só leitura.
//! `unsafe` aqui: consultas ao Windows com estruturas de tamanho conhecido e punhos fechados na mesma função.
use crate::{
    nucleo::{servir, Acao, Canal, Novidade, Servico},
    wmi,
};
use std::sync::mpsc::Receiver;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Ioctl::*, Power::*, SystemInformation::*, IO::DeviceIoControl},
    },
};
use winshell::registro::Chave;

const GB: f64 = 1073741824.0;
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disco {
    pub letra: String,
    pub nome: String,
    pub total: u64,
    pub livre: u64,
    /// SSD ou HD; `None` se o disco não diz.
    pub rapido: Option<bool>,
    pub removivel: bool,
    pub sistema: bool,
}
impl Disco {
    pub fn cheio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.total - self.livre) as f32 / self.total as f32
        }
    }
}
pub use winshell::ui::gpu::Placa;
pub use winshell::energia::Bateria;
/// Minutos até apagar a tela e suspender; 0 é nunca.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Espera {
    pub tela: u32,
    pub suspender: u32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub nome: String,
    pub modelo: String,
    pub processador: String,
    pub nucleos: usize,
    pub fios: usize,
    pub mhz: u32,
    pub memoria: u64,
    /// Capacidade de cada pente e a velocidade em MT/s.
    pub pentes: Vec<u64>,
    pub ritmo: u32,
    pub placas: Vec<Placa>,
    pub discos: Vec<Disco>,
    pub edicao: String,
    pub versao: String,
    pub compilacao: String,
    /// Segundos desde 1970.
    pub instalado: Option<u32>,
    pub bateria: Option<Bateria>,
    pub tomada: Espera,
    pub na_bateria: Espera,
    pub plano: String,
    pub arquitetura: &'static str,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
}

/// "Intel(R) Core(TM) i5-12400 CPU @ 2.50GHz" vira "Intel Core i5-12400".
fn limpo(n: &str) -> String {
    let n = n.replace("(R)", "").replace("(TM)", "").replace("(r)", "").replace("(tm)", "").replace('®', "").replace('™', "");
    let n = n.split(" @ ").next().unwrap_or("");
    n.split_whitespace().filter(|p| !matches!(*p, "CPU" | "Processor")).collect::<Vec<_>>().join(" ")
}
/// Placas-mãe de loja gravam frases de fábrica no lugar do modelo.
fn de_fabrica(t: &str) -> bool {
    let t = t.trim().to_lowercase();
    t.is_empty()
        || ["to be filled", "default string", "system product name", "system manufacturer", "not applicable", "o.e.m", "none", "unknown"]
            .iter()
            .any(|r| t.contains(r))
}
/// Núcleos e linhas do PC inteiro. A função antiga do Windows só conta até 64 processadores.
fn nucleos() -> (usize, usize) {
    unsafe {
        let mut n = 0;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut n);
        // Palavras de 8 bytes, para o endereço servir às estruturas do Windows.
        let mut v = vec![0u64; n as usize / 8 + 1];
        if n == 0 || GetLogicalProcessorInformationEx(RelationProcessorCore, Some(v.as_mut_ptr() as _), &mut n).is_err() {
            return (0, 0);
        }
        contar_nucleos(std::slice::from_raw_parts(v.as_ptr() as *const u8, (n as usize).min(v.len() * 8)))
    }
}
/// Cada núcleo é um registro de tamanho próprio: o tipo, o tamanho e, adiante, uma máscara por grupo de até 64 processadores.
fn contar_nucleos(mut b: &[u8]) -> (usize, usize) {
    let u32_em = |b: &[u8], i: usize| b.get(i..i + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let (mut c, mut l) = (0, 0);
    loop {
        let tam = u32_em(b, 4);
        if tam < 32 || tam > b.len() {
            return (c, l);
        }
        let (este, resto) = b.split_at(tam);
        if u32_em(este, 0) == RelationProcessorCore.0 as usize {
            let grupos = u16::from_le_bytes([este[30], este[31]]) as usize;
            c += 1;
            l += este[32..].chunks_exact(16).take(grupos).map(|g| g[..8].iter().map(|x| x.count_ones() as usize).sum::<usize>()).sum::<usize>();
        }
        b = resto;
    }
}
pub fn memoria() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
    } else {
        (0, 0)
    }
}
pub fn ligado_ha() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}
/// A de mais memória primeiro.
fn placas() -> Vec<Placa> {
    let mut v = winshell::ui::gpu::placas();
    for p in &mut v {
        p.nome = limpo(&p.nome);
    }
    v.sort_by_key(|p| std::cmp::Reverse(p.memoria));
    v
}
fn ate_zero(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]))
}

/// Pergunta ao disco se ele gira, sem abrir nenhum arquivo dele.
fn rapido(letra: &str) -> Option<bool> {
    unsafe {
        let h =
            CreateFileW(&HSTRING::from(format!(r"\\.\{letra}")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        let mut d = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        let mut n = 0;
        let r = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&q as *const _ as _),
            size_of_val(&q) as u32,
            Some(&mut d as *mut _ as _),
            size_of_val(&d) as u32,
            Some(&mut n),
            None,
        );
        let _ = CloseHandle(h);
        r.is_ok().then_some(d.IncursSeekPenalty == 0)
    }
}
fn discos() -> Vec<Disco> {
    let mut v = vec![];
    let m = unsafe { GetLogicalDrives() };
    let sistema = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    for i in 0..26 {
        if m & 1 << i == 0 {
            continue;
        }
        let letra = format!("{}:", (b'A' + i) as char);
        let raiz = HSTRING::from(format!(r"{letra}\"));
        let tipo = unsafe { GetDriveTypeW(&raiz) };
        if tipo != 2 && tipo != 3 {
            continue;
        } // removível ou fixo; discos de rede podem demorar
        let (mut livre, mut total) = (0, 0);
        if unsafe { GetDiskFreeSpaceExW(&raiz, None, Some(&mut total), Some(&mut livre)) }.is_err() || total == 0 {
            continue;
        }
        let mut n = [0u16; 261];
        unsafe {
            let _ = GetVolumeInformationW(&raiz, Some(&mut n), None, None, None, None);
        }
        v.push(Disco {
            nome: ate_zero(&n),
            total,
            livre: livre.min(total),
            rapido: rapido(&letra),
            removivel: tipo == 2,
            sistema: letra.eq_ignore_ascii_case(&sistema),
            letra,
        });
    }
    v.sort_by_key(|d| (!d.sistema, d.letra.clone()));
    v
}

const SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const APAGAR: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);
const SUB_SONO: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const SUSPENDER: GUID = GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da);
fn energia() -> (Espera, Espera, String) {
    unsafe {
        let mut p = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p).is_err() || p.is_null() {
            return Default::default();
        }
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p as _)));
        let ac = |s: &GUID, k: &GUID| {
            let mut v = 0;
            let _ = PowerReadACValueIndex(None, Some(&g), Some(s), Some(k), &mut v);
            v / 60
        };
        let dc = |s: &GUID, k: &GUID| {
            let mut v = 0;
            let _ = PowerReadDCValueIndex(None, Some(&g), Some(s), Some(k), &mut v);
            v / 60
        };
        let mut b = [0u16; 256];
        let mut n = 512;
        let nome = if PowerReadFriendlyName(None, Some(&g), None, None, Some(b.as_mut_ptr() as _), &mut n).is_ok() { ate_zero(&b) } else { String::new() };
        (
            Espera { tela: ac(&SUB_VIDEO, &APAGAR), suspender: ac(&SUB_SONO, &SUSPENDER) },
            Espera { tela: dc(&SUB_VIDEO, &APAGAR), suspender: dc(&SUB_SONO, &SUSPENDER) },
            nome,
        )
    }
}

pub fn ler() -> Estado {
    let m = Chave::maquina();
    let nt = m.abrir(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok();
    let t = |n: &str| nt.as_ref().and_then(|k| k.texto(n)).unwrap_or_default();
    let cpu = m.abrir(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").ok();
    let bios = m.abrir(r"HARDWARE\DESCRIPTION\System\BIOS").ok();
    let b = |n: &str| bios.as_ref().and_then(|k| k.texto(n)).filter(|t| !de_fabrica(t)).unwrap_or_default();
    let mut modelo = format!("{} {}", b("SystemManufacturer"), b("SystemProductName")).trim().to_string();
    if modelo.is_empty() {
        modelo = format!("{} {}", b("BaseBoardManufacturer"), b("BaseBoardProduct")).trim().to_string();
    }
    let compilacao = t("CurrentBuildNumber"); // O nome no registro ainda diz "Windows 10"; o número da compilação é que vale.
    let edicao = if compilacao.parse::<u32>().unwrap_or(0) >= 22000 { t("ProductName").replace("Windows 10", "Windows 11") } else { t("ProductName") };
    let ubr = nt.as_ref().and_then(|k| k.numero("UBR"));
    let (nucleos, fios) = nucleos();
    let (_, total) = memoria();
    let mut nome = [0u16; 256];
    let mut n = 256;
    unsafe {
        let _ = GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(PWSTR(nome.as_mut_ptr())), &mut n);
    }
    let pentes =
        wmi::ligar(r"root\cimv2").and_then(|s| wmi::objetos(&s, "SELECT Capacity, ConfiguredClockSpeed, Speed FROM Win32_PhysicalMemory")).unwrap_or_default();
    let (tomada, na_bateria, plano) = energia();
    let mut si = SYSTEM_INFO::default();
    unsafe {
        GetNativeSystemInfo(&mut si);
    }
    Estado {
        nome: ate_zero(&nome),
        modelo,
        processador: limpo(&cpu.as_ref().and_then(|k| k.texto("ProcessorNameString")).unwrap_or_default()),
        nucleos,
        fios,
        mhz: cpu.as_ref().and_then(|k| k.numero("~MHz")).unwrap_or(0),
        memoria: total,
        ritmo: pentes.iter().filter_map(|p| wmi::numero(p, "ConfiguredClockSpeed").or(wmi::numero(p, "Speed"))).max().unwrap_or(0) as u32,
        pentes: pentes.iter().filter_map(|p| wmi::numero(p, "Capacity")).collect(),
        placas: placas(),
        discos: discos(),
        edicao,
        versao: t("DisplayVersion"),
        compilacao: ubr.map_or(compilacao.clone(), |u| format!("{compilacao}.{u}")),
        instalado: nt.as_ref().and_then(|k| k.numero("InstallDate")),
        bateria: winshell::energia::bateria(),
        tomada,
        na_bateria,
        plano,
        arquitetura: match unsafe { si.Anonymous.Anonymous.wProcessorArchitecture.0 } {
            9 => "64 bits",
            12 => "64 bits, ARM",
            0 => "32 bits",
            _ => "",
        },
    }
}
/// Para colar em um pedido de ajuda. Sem número de série, usuário nem endereço de rede.
pub fn resumo(e: &Estado, telas: &[crate::monitor::Monitor]) -> String {
    let mut v = vec![tf!("{} {} (build {})"; e.edicao, e.versao, e.compilacao)];
    if !e.modelo.is_empty() {
        v.push(format!("PC: {}", e.modelo));
    }
    v.push(tf!("Processor: {} ({} cores, {} threads)"; e.processador, e.nucleos, e.fios));
    v.push(tf!("Memory: {} GB{}"; (e.memoria as f64 / GB).ceil(), if e.ritmo > 0 { format!(", {} MT/s", e.ritmo) } else { String::new() }));
    for p in &e.placas {
        v.push(tf!("Graphics: {}{}"; p.nome, if p.memoria as f64 >= GB { format!(" ({:.0} GB)", p.memoria as f64 / GB) } else { String::new() }));
    }
    for d in &e.discos {
        v.push(tf!("Disk {} {} free of {}{}"; d.letra, crate::pecas::tamanho(d.livre as f64), crate::pecas::tamanho(d.total as f64), match d.rapido {
                Some(true) => ", SSD",
                Some(false) => t!(", hard drive"),
                None => "",
            }));
    }
    for t in telas {
        v.push(tf!("Display: {} × {} at {} Hz, scale {}%"; t.atual.l, t.atual.a, t.atual.hz, t.escala));
    }
    v.join("\r\n")
}
/// 93784 vira "1 dia e 2 horas".
pub fn duracao(s: u64) -> String {
    use crate::pecas::plural;
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    let p = |n: u64, a: &str, b: &str| plural(n as usize, a, b);
    match (d, h, m) {
        (0, 0, 0) => t!("less than a minute").into(),
        (0, 0, m) => p(m, t!("minute"), t!("minutes")),
        (0, h, 0) => p(h, t!("hour"), t!("hours")),
        (0, h, m) => tf!("{} and {}"; p(h, t!("hour"), t!("hours")), p(m, t!("minute"), t!("minutes"))),
        (d, 0, _) => p(d, t!("day"), t!("days")),
        (d, h, _) => tf!("{} and {}"; p(d, t!("day"), t!("days")), p(h, t!("hour"), t!("hours"))),
    }
}

pub struct Real;
impl Servico for Real {
    type Pedido = Pedido;
    fn atender(&mut self, _: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        Ok(None)
    }
    fn estado(&mut self) -> Option<Novidade> {
        Some(Novidade::Pc(Box::new(ler())))
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Real, &rx, c));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nucleos_de_um_pc_grande() {
        // Um registro por núcleo: tipo, tamanho, marcas, classe, 20 reservados, quantos grupos e as máscaras.
        let r = |tipo: u32, mascaras: &[u64]| {
            let mut b = vec![];
            b.extend(tipo.to_le_bytes());
            b.extend((32 + 16 * mascaras.len() as u32).to_le_bytes());
            b.extend([0; 22]);
            b.extend((mascaras.len() as u16).to_le_bytes());
            for (g, m) in mascaras.iter().enumerate() {
                b.extend(m.to_le_bytes());
                b.extend((g as u64).to_le_bytes());
            }
            b
        };
        // 128 núcleos de duas linhas, em mais de um grupo: a função antiga parava em 64 linhas.
        let muitos: Vec<u8> = (0..128).flat_map(|i| r(0, &[3 << (i * 2 % 64)])).collect();
        assert_eq!(contar_nucleos(&muitos), (128, 256));
        assert_eq!(contar_nucleos(&[r(0, &[1]), r(3, &[u64::MAX]), r(0, &[1, 1])].concat()), (2, 3), "só os núcleos contam");
        // Um registro cortado ou de tamanho zero encerra a conta, sem ler fora.
        assert_eq!(contar_nucleos(&muitos[..70]), (1, 2));
        assert_eq!(contar_nucleos(&[0; 40]), (0, 0));
        assert_eq!(contar_nucleos(&[]), (0, 0));
        let (c, l) = nucleos();
        assert!(c >= 1 && l >= c && l >= std::thread::available_parallelism().unwrap().get());
    }
    #[test]
    fn nomes_limpos() {
        assert_eq!(limpo("13th Gen Intel(R) Core(TM) i5-13400F CPU @ 2.50GHz"), "13th Gen Intel Core i5-13400F");
        assert_eq!(limpo("AMD Radeon(TM) RX 6600"), "AMD Radeon RX 6600");
        assert!(de_fabrica("To Be Filled By O.E.M."));
        assert!(de_fabrica("  "));
        assert!(!de_fabrica("Latitude 5400"));
    }
    #[test]
    fn duracoes() {
        assert_eq!(duracao(20), "menos de 1 minuto");
        assert_eq!(duracao(60), "1 minuto");
        assert_eq!(duracao(3660), "1 hora e 1 minuto");
        assert_eq!(duracao(93784), "1 dia e 2 horas");
        assert_eq!(duracao(172800), "2 dias");
    }
    #[test]
    fn resumo_sem_dados_pessoais() {
        let e = Estado { nome: "PC-DE-ALGUEM".into(), processador: "X".into(), memoria: 32 << 30, ..Default::default() };
        let t = resumo(&e, &[]);
        assert!(!t.contains("PC-DE-ALGUEM"));
        assert!(t.contains("Memória: 32 GB"));
        assert_eq!(Disco::default().cheio(), 0.0);
    }
}
