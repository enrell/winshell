//! Contadores de desempenho do Windows (PDH): placa de vídeo, discos e velocidade do processador. E os bytes das placas de rede.
//! `unsafe` aqui: a consulta é aberta e fechada por `Contadores`, e cada resposta é lida do bloco que nós mesmos reservamos.
use std::collections::HashMap;
use windows::{
    core::*,
    Win32::{NetworkManagement::IpHelper::*, System::Performance::*},
};

#[derive(Default)]
pub struct Leitura {
    pub discos: Vec<(String, f64)>,
    pub lendo: f64,
    pub gravando: f64,
    pub gpu: Option<f64>,
    pub gpu_de: HashMap<u32, f64>,
    pub gpu_memoria: Option<u64>,
    pub gpu_memoria_de: HashMap<u32, u64>,
    /// Em relação à velocidade de fábrica: 110 é 10% acima.
    pub velocidade: Option<f64>,
}
pub struct Contadores {
    consulta: PDH_HQUERY,
    discos: Option<PDH_HCOUNTER>,
    lendo: Option<PDH_HCOUNTER>,
    gravando: Option<PDH_HCOUNTER>,
    gpu: Option<PDH_HCOUNTER>,
    gpu_memoria: Option<PDH_HCOUNTER>,
    gpu_memoria_de: Option<PDH_HCOUNTER>,
    velocidade: Option<PDH_HCOUNTER>,
}
impl Contadores {
    pub fn novo() -> Option<Self> {
        unsafe {
            let mut c = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut c) != 0 {
                return None;
            }
            let abrir = |n: PCWSTR| {
                let mut k = PDH_HCOUNTER::default();
                (PdhAddEnglishCounterW(c, n, 0, &mut k) == 0).then_some(k)
            };
            let r = Self {
                consulta: c,
                discos: abrir(w!(r"\PhysicalDisk(*)\% Idle Time")),
                lendo: abrir(w!(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec")),
                gravando: abrir(w!(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec")),
                gpu: abrir(w!(r"\GPU Engine(*)\Utilization Percentage")),
                gpu_memoria: abrir(w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
                gpu_memoria_de: abrir(w!(r"\GPU Process Memory(*)\Dedicated Usage")),
                velocidade: abrir(w!(r"\Processor Information(_Total)\% Processor Performance")),
            };
            PdhCollectQueryData(c);
            Some(r)
        }
    }
    pub fn ler(&self) -> Leitura {
        if unsafe { PdhCollectQueryData(self.consulta) } != 0 {
            return Leitura::default();
        }
        let motores = lista(self.gpu);
        let memorias = lista(self.gpu_memoria);
        let mut gpu_memoria_de: HashMap<u32, u64> = HashMap::new();
        for (n, v) in lista(self.gpu_memoria_de) {
            if let Some(p) = pid_do_nome(&n) {
                *gpu_memoria_de.entry(p).or_default() += v.max(0.0) as u64;
            }
        }
        let mut discos: Vec<(String, f64)> = lista(self.discos)
            .into_iter()
            .filter(|d| d.0 != "_Total")
            .map(|(n, v)| (nome_do_disco(&n), (100.0 - v).clamp(0.0, 100.0)))
            .collect();
        discos.sort_by(|a, b| a.0.cmp(&b.0));
        Leitura {
            discos,
            lendo: um(self.lendo).unwrap_or(0.0),
            gravando: um(self.gravando).unwrap_or(0.0),
            gpu: self.gpu.map(|_| maior_motor(&motores)),
            gpu_de: por_pid(&motores),
            // Com mais de uma placa, a que está em uso é a que mais guarda.
            gpu_memoria: memorias.iter().map(|m| m.1 as u64).max(),
            gpu_memoria_de,
            velocidade: um(self.velocidade),
        }
    }
}
impl Drop for Contadores {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.consulta);
        }
    }
}
fn um(k: Option<PDH_HCOUNTER>) -> Option<f64> {
    let mut v = PDH_FMT_COUNTERVALUE::default();
    unsafe { (PdhGetFormattedCounterValue(k?, PDH_FMT_DOUBLE, None, &mut v) == 0 && v.CStatus <= 1).then(|| v.Anonymous.doubleValue) }
}
fn lista(k: Option<PDH_HCOUNTER>) -> Vec<(String, f64)> {
    let Some(k) = k else { return vec![] };
    let (mut n, mut itens) = (0, 0);
    unsafe {
        PdhGetFormattedCounterArrayW(k, PDH_FMT_DOUBLE, &mut n, &mut itens, None);
        if n == 0 {
            return vec![];
        }
        let mut b = vec![0u64; n as usize / 8 + 1];
        let p = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(k, PDH_FMT_DOUBLE, &mut n, &mut itens, Some(p)) != 0 {
            return vec![];
        }
        std::slice::from_raw_parts(p, itens as usize)
            .iter()
            .filter(|i| i.FmtValue.CStatus <= 1)
            .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue))
            .collect()
    }
}
/// `pid_1234_luid_0x…` → 1234.
fn pid_do_nome(n: &str) -> Option<u32> {
    n.strip_prefix("pid_")?.split('_').next()?.parse().ok()
}
/// `0 C: D:` → `C: D:`. Um disco sem letra fica com o número.
fn nome_do_disco(n: &str) -> String {
    match n.split_once(' ') {
        Some((_, l)) => l.to_string(),
        None => tf!("Disk {n}", n),
    }
}
/// Soma os processos em cada motor da placa e fica com o mais ocupado, como o gerenciador nativo.
fn maior_motor(l: &[(String, f64)]) -> f64 {
    let mut m: HashMap<&str, f64> = HashMap::new();
    for (n, v) in l {
        *m.entry(n.split_once("_luid_").map_or(n.as_str(), |x| x.1)).or_default() += v;
    }
    m.values().copied().fold(0.0, f64::max).min(100.0)
}
/// De cada processo, o motor que ele mais usa.
fn por_pid(l: &[(String, f64)]) -> HashMap<u32, f64> {
    let mut m: HashMap<u32, f64> = HashMap::new();
    for (n, v) in l {
        if let Some(p) = pid_do_nome(n).filter(|_| *v > 0.0) {
            let x = m.entry(p).or_default();
            *x = x.max(v.min(100.0));
        }
    }
    m
}

/// Bytes que cada placa física ativa já recebeu e enviou, pelo número que o Windows dá a ela.
pub type Rede = HashMap<u64, (u64, u64)>;
pub fn rede() -> Rede {
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() {
            return Rede::new();
        }
        let v = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let s = v
            .iter()
            .filter(|i| i.InterfaceAndOperStatusFlags._bitfield & 1 != 0 /* HardwareInterface */ && i.OperStatus.0 == 1)
            .map(|i| (i.InterfaceLuid.Value, (i.InOctets, i.OutOctets)))
            .collect();
        FreeMibTable(t as _);
        s
    }
}
/// Quanto passou entre duas leituras. Uma placa que acaba de voltar traz tudo o que já somou: ela só conta a partir da próxima.
pub fn passou(antes: &Rede, agora: &Rede) -> (u64, u64) {
    let dupla = agora.iter().filter_map(|(k, b)| Some((antes.get(k)?, b)));
    dupla.fold((0, 0), |s, (a, b)| (s.0 + b.0.saturating_sub(a.0), s.1 + b.1.saturating_sub(a.1)))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn a_rede_que_volta_nao_faz_um_pico() {
        let r = |v: &[(u64, u64, u64)]| v.iter().map(|x| (x.0, (x.1, x.2))).collect::<Rede>();
        let (cabo, wifi) = ((1, 1000, 100), (2, 5_000_000_000, 7_000_000));
        assert_eq!(passou(&r(&[cabo, wifi]), &r(&[(1, 1500, 130), (2, 5_000_000_200, 7_000_010)])), (700, 40));
        // O Wi-Fi caiu, voltou com tudo o que já tinha somado e, a seguir, conta de novo.
        assert_eq!(passou(&r(&[cabo, wifi]), &r(&[(1, 1500, 130)])), (500, 30));
        assert_eq!(passou(&r(&[cabo]), &r(&[(1, 1500, 130), wifi])), (500, 30));
        // Recomeçou do zero.
        assert_eq!(passou(&r(&[wifi]), &r(&[(2, 10, 10)])), (0, 0));
        assert_eq!(passou(&Rede::new(), &rede()), (0, 0));
    }
    #[test]
    fn motores_da_placa() {
        let l = [("pid_1_luid_a_eng_0", 30.0), ("pid_2_luid_a_eng_0", 20.0), ("pid_1_luid_a_eng_1", 40.0)].map(|(n, v)| (n.to_string(), v));
        assert_eq!(maior_motor(&l), 50.0);
        assert_eq!(por_pid(&l), HashMap::from([(1, 40.0), (2, 20.0)]));
    }
    #[test]
    fn nomes() {
        assert_eq!((nome_do_disco("0 C: D:").as_str(), nome_do_disco("1").as_str()), ("C: D:", "Disco 1"));
        assert_eq!((pid_do_nome("pid_77_luid_x"), pid_do_nome("luid_x")), (Some(77), None));
    }
}
