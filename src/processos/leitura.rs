//! Todos os processos de uma vez, e a conta do que cada um gastou desde a leitura anterior.
//! `unsafe` aqui: as chamadas do Windows que enchem um bloco de memória e a leitura desse bloco.
use super::{contadores::*, detalhe::por_processo, *};
use std::{collections::HashSet, ffi::c_void, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        Storage::FileSystem::*,
        System::{ProcessStatus::*, SystemInformation::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

// `ntdll` entrega todos os processos de uma vez, inclusive os que a conta não pode abrir. É a mesma fonte do gerenciador nativo.
windows::core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(classe: i32, dados: *mut c_void, tamanho: u32, devolvido: *mut u32) -> i32);
#[repr(C)]
struct Registro {
    proximo: u32,
    threads: u32,
    privado: i64,
    _falhas: u32,
    _pico_threads: u32,
    _ciclos: u64,
    criacao: i64,
    usuario: i64,
    nucleo: i64,
    nome_bytes: u16,
    _nome_max: u16,
    nome: *const u16,
    _prioridade: i32,
    pid: usize,
    pai: usize,
    identificadores: u32,
    sessao: u32,
    _chave: usize,
    _memoria: [usize; 12],
    _operacoes: [i64; 3],
    lidos: i64,
    gravados: i64,
    _outros: i64,
}
const _: () = assert!(size_of::<Registro>() == 256);
/// Vem logo depois do registro, um para cada thread.
#[repr(C)]
struct Fio {
    _tempos: [i64; 3],
    _espera: u32,
    _endereco: usize,
    _dono: [usize; 2],
    _prioridades: [i32; 2],
    _trocas: u32,
    estado: u32,
    motivo: u32,
}
const _: () = assert!(size_of::<Fio>() == 80);

pub(super) struct Bruto {
    pub id: Id,
    pai: u32,
    nome: String,
    tempo: i64,
    memoria: u64,
    es: u64,
    threads: u32,
    identificadores: u32,
    sessao: u32,
    pausado: bool,
}
pub(super) fn brutos() -> Vec<Bruto> {
    unsafe {
        let mut n = 1 << 20;
        let mut b: Vec<u64>;
        let cabe = loop {
            b = vec![0; n / 8];
            let mut devolvido = 0;
            let r = NtQuerySystemInformation(5, b.as_mut_ptr() as _, n as u32, &mut devolvido);
            if r == 0 {
                break n;
            }
            if r != 0xC0000004u32 as i32 || n > 1 << 27 {
                return vec![];
            }
            n = (devolvido as usize + (1 << 17)).max(n * 2) & !7;
        };
        let inicio = b.as_ptr() as *const u8;
        let mut v = vec![];
        let mut em = 0;
        loop {
            // O sistema alinha cada registro em 8 bytes e o nome aponta para dentro do mesmo bloco.
            let r = &*(inicio.add(em) as *const Registro);
            let nome = if r.pid == 0 {
                t!("Idle").into()
            } else if r.nome.is_null() {
                t!("System").into()
            } else {
                String::from_utf16_lossy(std::slice::from_raw_parts(r.nome, r.nome_bytes as usize / 2))
            };
            // 5 e 5: a thread espera, e o motivo é ter sido suspensa.
            let fios = em + size_of::<Registro>();
            let quantos = r.threads as usize;
            let pausado = quantos > 0
                && fios + quantos * size_of::<Fio>() <= cabe
                && std::slice::from_raw_parts(inicio.add(fios) as *const Fio, quantos).iter().all(|f| f.estado == 5 && f.motivo == 5);
            v.push(Bruto {
                id: Id { pid: r.pid as u32, criacao: r.criacao },
                pai: r.pai as u32,
                nome,
                tempo: r.usuario + r.nucleo,
                memoria: r.privado.max(0) as u64,
                es: (r.lidos + r.gravados) as u64,
                threads: r.threads,
                identificadores: r.identificadores,
                sessao: r.sessao,
                pausado,
            });
            if r.proximo == 0 {
                break;
            }
            em += r.proximo as usize;
        }
        v
    }
}

/// Janelas de cada processo, e se alguma não responde.
#[derive(Default)]
struct Janelas(HashMap<u32, (bool, Vec<isize>)>);
unsafe extern "system" fn uma_janela(h: HWND, l: LPARAM) -> BOOL {
    let j = &mut *(l.0 as *mut Janelas);
    if !IsWindowVisible(h).as_bool()
        || GetWindow(h, GW_OWNER).is_ok_and(|x| !x.is_invalid())
        || GetWindowTextLengthW(h) == 0
        || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
    {
        return true.into();
    }
    let mut oculta = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut _ as _, 4);
    if oculta != 0 {
        return true.into();
    }
    // Aplicativos da Loja moram dentro de uma moldura de outro processo.
    let dono = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None).unwrap_or(h);
    let mut pid = 0;
    GetWindowThreadProcessId(dono, Some(&mut pid));
    let g = j.0.entry(pid).or_default();
    g.0 |= IsHungAppWindow(h).as_bool();
    g.1.push(h.0 as isize);
    true.into()
}
fn janelas() -> HashMap<u32, (bool, Vec<isize>)> {
    let mut j = Janelas::default();
    unsafe {
        let _ = EnumWindows(Some(uma_janela), LPARAM(&mut j as *mut _ as isize));
    }
    j.0
}

pub fn caminho(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = vec![0u16; 32768];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_ok() {
            String::from_utf16_lossy(&b[..n as usize])
        } else {
            String::new()
        }
    }
}
/// Descrição gravada no executável ("Firefox"). Arquivos na rede não são abertos.
pub fn descricao(c: &str) -> String {
    texto_do_executavel(c, &["FileDescription"]).swap_remove(0)
}
/// Textos gravados no executável, como `CompanyName`. O que falta volta vazio. Uma pasta de rede não é lida: poderia demorar minutos.
pub fn texto_do_executavel(c: &str, nomes: &[&str]) -> Vec<String> {
    let nada = || vec![String::new(); nomes.len()];
    unsafe {
        if c.as_bytes().get(1..3) != Some(b":\\") || GetDriveTypeW(&HSTRING::from(&c[..3])) == 4 /* DRIVE_REMOTE */ {
            return nada();
        }
        let f = HSTRING::from(c);
        let n = GetFileVersionInfoSizeW(&f, None);
        if n == 0 || n > 1 << 20 {
            return nada();
        }
        let mut b = vec![0u8; n as usize];
        if GetFileVersionInfoW(&f, None, n, b.as_mut_ptr() as _).is_err() {
            return nada();
        }
        let ler = |s: &str| {
            let mut p = std::ptr::null_mut();
            let mut t = 0;
            (VerQueryValueW(b.as_ptr() as _, &HSTRING::from(s), &mut p, &mut t).as_bool() && !p.is_null()).then_some((p, t as usize))
        };
        let dita = ler(r"\VarFileInfo\Translation").filter(|(_, t)| *t >= 4).map(|(p, _)| {
            let l = std::slice::from_raw_parts(p as *const u16, 2);
            (l[0], l[1])
        });
        // Há programas que não dizem a língua dos textos, ou dizem uma que não têm.
        let linguas = dita.into_iter().chain([(0x0416, 0x04b0), (0x0409, 0x04b0)]);
        let campo = |nome: &str, (lingua, pagina): (u16, u16)| {
            let (p, t) = ler(&format!(r"\StringFileInfo\{lingua:04x}{pagina:04x}\{nome}"))?;
            // O tamanho vem do arquivo, e alguns o gravam em dobro: nunca além do nosso bloco.
            let cabem = (b.as_ptr_range().end as usize).saturating_sub(p as usize) / 2;
            Some(ate_o_zero(std::slice::from_raw_parts(p as *const u16, t.min(cabem)))).filter(|s| !s.is_empty())
        };
        nomes.iter().map(|nome| linguas.clone().find_map(|l| campo(nome, l)).unwrap_or_default()).collect()
    }
}
/// O que vem depois do primeiro zero já é de outro campo.
fn ate_o_zero(t: &[u16]) -> String {
    String::from_utf16_lossy(t.split(|c| *c == 0).next().unwrap_or_default()).trim().to_string()
}

pub struct Medidor {
    antes: HashMap<Id, (i64, u64)>,
    sistema: (u64, u64),
    nucleos: Vec<(i64, i64)>,
    rede: Rede,
    quando: Instant,
    arquivos: HashMap<Id, String>,
    /// Os que estavam acabando na leitura anterior. Quem sai normalmente não aparece em duas.
    acabando: HashSet<Id>,
    descricoes: HashMap<String, String>,
    contadores: Option<Contadores>,
    /// Velocidade de fábrica, em GHz.
    base: Option<f64>,
}
impl Default for Medidor {
    fn default() -> Self {
        let base = crate::registro::Chave::maquina().abrir(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").ok().and_then(|k| k.numero("~MHz"));
        Self {
            antes: brutos().into_iter().map(|b| (b.id, (b.tempo, b.es))).collect(),
            sistema: tempos(),
            nucleos: nucleos(),
            rede: rede(),
            quando: Instant::now(),
            arquivos: HashMap::new(),
            acabando: HashSet::new(),
            descricoes: HashMap::new(),
            contadores: Contadores::novo(),
            base: base.map(|m| m as f64 / 1000.0),
        }
    }
}
fn tempos() -> (u64, u64) {
    let (mut o, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut o), Some(&mut k), Some(&mut u));
    }
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    (n(o), n(k) + n(u))
}
/// Tempo parado e tempo total de cada núcleo.
fn nucleos() -> Vec<(i64, i64)> {
    let mut b = vec![[0i64; 6]; 256];
    let mut n = 0;
    let r = unsafe { NtQuerySystemInformation(8, b.as_mut_ptr() as _, (b.len() * 48) as u32, &mut n) };
    // Cada registro: parado, núcleo (que já conta o parado), usuário.
    if r == 0 {
        b.iter().take(n as usize / 48).map(|x| (x[0], x[1] + x[2])).collect()
    } else {
        vec![]
    }
}
/// Quanto de cada núcleo foi usado entre duas leituras.
fn uso_dos_nucleos(antes: &[(i64, i64)], agora: &[(i64, i64)]) -> Vec<f32> {
    if antes.len() != agora.len() {
        return vec![0.0; agora.len()];
    }
    antes
        .iter()
        .zip(agora)
        .map(|(a, b)| {
            let (parado, total) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
            if total <= 0.0 {
                0.0
            } else {
                ((total - parado) * 100.0 / total).clamp(0.0, 100.0)
            }
        })
        .collect()
}
impl Medidor {
    pub fn medir(&mut self) -> Amostra {
        // Estes demoram, e cada vez um tanto: vêm antes.
        let mut j = janelas();
        let conexoes = por_processo();
        let c = self.contadores.as_ref().map(|c| c.ler()).unwrap_or_default();
        // O gasto de cada um é dividido pelo tempo e pelo gasto de todos: têm de ser do mesmo instante.
        let brutos = brutos();
        let (agora, n, r, quando) = (tempos(), nucleos(), rede(), Instant::now());
        let seg = (quando - self.quando).as_secs_f64().max(0.001);
        let total = agora.1.saturating_sub(self.sistema.1).max(1) as f64;
        let ocioso = agora.0.saturating_sub(self.sistema.0) as f64;
        let (baixou, enviou) = passou(&self.rede, &r);
        let mut novos = HashMap::with_capacity(brutos.len());
        let mut processos = Vec::with_capacity(brutos.len());
        let mut arquivos = HashMap::with_capacity(brutos.len());
        let mut acabando = HashSet::new();
        for b in brutos {
            novos.insert(b.id, (b.tempo, b.es));
            if b.id.pid == 0 {
                continue;
            }
            let a = self.antes.get(&b.id).copied().unwrap_or((b.tempo, b.es));
            let cam = self.arquivos.remove(&b.id).unwrap_or_else(|| caminho(b.id.pid));
            let descricao =
                if cam.is_empty() { String::new() } else { self.descricoes.entry(cam.to_lowercase()).or_insert_with(|| descricao(&cam)).clone() };
            arquivos.insert(b.id, cam.clone());
            let (travado, janelas) = j.remove(&b.id.pid).unwrap_or_default();
            let acaba = acoes::acabando(b.id.pid);
            if acaba {
                acabando.insert(b.id);
            }
            processos.push(Processo {
                id: b.id,
                pai: b.pai,
                descricao,
                cpu: ((b.tempo - a.0).max(0) as f64 * 100.0 / total).min(100.0),
                memoria: b.memoria,
                disco: b.es.saturating_sub(a.1) as f64 / seg,
                gpu: c.gpu_de.get(&b.id.pid).copied().unwrap_or(0.0),
                gpu_memoria: c.gpu_memoria_de.get(&b.id.pid).copied().unwrap_or(0),
                conexoes: conexoes.get(&b.id.pid).copied().unwrap_or(0),
                threads: b.threads,
                identificadores: b.identificadores,
                sessao: b.sessao,
                janela: !cam.is_empty() && !janelas.is_empty(),
                janelas,
                travado,
                pausado: b.pausado,
                preso: acaba && self.acabando.contains(&b.id),
                nome: b.nome,
                caminho: cam,
            });
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let mut p = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
            let _ = GetPerformanceInfo(&mut p, p.cb);
        }
        let paginas = |n: usize| (n * p.PageSize) as u64;
        let geral = Geral {
            calores: vec![],
            cpu: ((total - ocioso) * 100.0 / total).clamp(0.0, 100.0),
            nucleos: uso_dos_nucleos(&self.nucleos, &n),
            ghz: c.velocidade.zip(self.base).map(|(v, b)| v * b / 100.0),
            memoria_usada: m.ullTotalPhys - m.ullAvailPhys,
            memoria_total: m.ullTotalPhys,
            cache: paginas(p.SystemCache),
            reservada: paginas(p.CommitTotal),
            reservavel: paginas(p.CommitLimit),
            disco: c.discos.iter().map(|d| d.1).reduce(f64::max),
            discos: c.discos,
            lendo: c.lendo,
            gravando: c.gravando,
            baixando: baixou as f64 / seg,
            enviando: enviou as f64 / seg,
            gpu: c.gpu,
            gpu_memoria: c.gpu_memoria,
            ligado_ha: unsafe { GetTickCount64() } / 1000,
        };
        (self.antes, self.arquivos, self.acabando, self.sistema, self.rede, self.quando, self.nucleos) = (novos, arquivos, acabando, agora, r, quando, n);
        Amostra { processos, geral }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn le_este_processo_e_mede() {
        let mut m = Medidor::default();
        let t = Instant::now();
        let mut x = 0u64;
        while t.elapsed().as_millis() < 400 {
            x = std::hint::black_box(x.wrapping_add(1));
        }
        let a = m.medir();
        let e = a.processos.iter().find(|p| p.id.pid == std::process::id()).unwrap();
        let n = std::thread::available_parallelism().unwrap().get();
        assert!(e.caminho.eq_ignore_ascii_case(std::env::current_exe().unwrap().to_str().unwrap()));
        assert!(e.cpu > 40.0 / n as f64 && e.memoria > 100_000 && e.identificadores > 10 && !e.pausado, "{e:?}");
        let g = &a.geral;
        assert!(g.cpu > 0.0 && g.memoria_usada < g.memoria_total && g.cache < g.memoria_total && a.processos.len() > 20);
        assert!(g.reservada > 0 && g.reservada <= g.reservavel);
        assert_eq!(g.nucleos.len(), n);
        assert!(g.nucleos.iter().any(|v| *v > 0.0));
        assert!(!g.discos.is_empty() && g.discos.iter().all(|d| (0.0..=100.0).contains(&d.1)), "{:?}", g.discos);
        assert!(a.processos.iter().any(|p| p.descricao.len() > 2));
    }
    #[test]
    fn o_nome_acaba_no_primeiro_zero() {
        let u = |t: &str| t.encode_utf16().collect::<Vec<_>>();
        // Com o tamanho em dobro, o campo seguinte vinha junto.
        assert_eq!(ate_o_zero(&u("Casa do Som\0\0$\u{1}FileVersion\0\0001.0")), "Casa do Som");
        assert_eq!((ate_o_zero(&u(" Um ")), ate_o_zero(&u("\0resto")), ate_o_zero(&[])), ("Um".into(), String::new(), String::new()));
        assert_eq!(texto_do_executavel(r"C:\Windows\System32\kernel32.dll", &["CompanyName", "NadaDisso"]), ["Microsoft Corporation", ""]);
        assert_eq!(texto_do_executavel(r"C:\não há.exe", &["CompanyName"]), [""]);
    }
    #[test]
    fn conta_dos_nucleos() {
        assert_eq!(uso_dos_nucleos(&[(0, 0), (0, 0)], &[(25, 100), (0, 0)]), [75.0, 0.0]);
        assert_eq!(uso_dos_nucleos(&[], &[(25, 100)]), [0.0]);
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_processos() {
        let mut m = super::Medidor::default();
        crate::ui::medidas::cronometrar("Tasks: read every running program", || m.medir().processos.len());
    }
}
