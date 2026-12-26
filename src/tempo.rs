//! Datas em português, calendário do mês e há quanto tempo algo aconteceu. Só lógica, fora `agora` e `de_filetime`.
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{SystemInformation::GetLocalTime, Time::*},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Data {
    pub ano: i32,
    pub mes: u32,
    pub dia: u32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Momento {
    pub data: Data,
    pub hora: u32,
    pub min: u32,
}

pub const MESES: [&str; 12] =
    [marca!("January"), marca!("February"), marca!("March"), marca!("April"), marca!("May"), marca!("June"), marca!("July"), marca!("August"), marca!("September"), marca!("October"), marca!("November"), marca!("December")];
pub const CURTOS: [&str; 12] = [marca!("Jan"), marca!("Feb"), marca!("Mar"), marca!("Apr"), marca!("May|short"), marca!("Jun"), marca!("Jul"), marca!("Aug"), marca!("Sep"), marca!("Oct"), marca!("Nov"), marca!("Dec")];
pub const SEMANA: [&str; 7] = [marca!("Sunday"), marca!("Monday"), marca!("Tuesday"), marca!("Wednesday"), marca!("Thursday"), marca!("Friday"), marca!("Saturday")];
pub const SEMANA_CURTA: [&str; 7] = [marca!("Sun"), marca!("Mon"), marca!("Tue"), marca!("Wed"), marca!("Thu"), marca!("Fri"), marca!("Sat")];

fn de_sistema(s: &SYSTEMTIME) -> Momento {
    Momento {
        data: Data { ano: s.wYear as i32, mes: (s.wMonth as u32).clamp(1, 12), dia: (s.wDay as u32).clamp(1, 31) },
        hora: s.wHour as u32,
        min: s.wMinute as u32,
    }
}
pub fn agora() -> Momento {
    de_sistema(&unsafe { GetLocalTime() })
}
/// Milissegundos que faltam para o relógio mudar de minuto.
pub fn ate_o_minuto() -> u32 {
    let s = unsafe { GetLocalTime() };
    (60_000u32.saturating_sub(s.wSecond as u32 * 1000 + s.wMilliseconds as u32)).max(20) + 15
}
/// `v` conta de 100 em 100 ns desde 1601, em UTC, como nos arquivos.
pub fn de_filetime(v: u64) -> Option<Momento> {
    let f = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    let (mut u, mut l) = Default::default();
    unsafe {
        FileTimeToSystemTime(&f, &mut u).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &u, &mut l).ok()?;
    }
    Some(de_sistema(&l))
}

impl Data {
    /// Dias desde 1º de janeiro de 1970 no calendário gregoriano.
    pub fn dias(&self) -> i64 {
        let a = self.ano as i64 - (self.mes <= 2) as i64;
        let era = a.div_euclid(400);
        let ae = a.rem_euclid(400);
        let m = (self.mes as i64 + 9) % 12;
        let d = (153 * m + 2) / 5 + self.dia as i64 - 1;
        era * 146_097 + ae * 365 + ae / 4 - ae / 100 + d - 719_468
    }
    /// 0 é domingo.
    pub fn semana(&self) -> usize {
        (self.dias() + 4).rem_euclid(7) as usize
    }
    /// Semana do ano pela regra ISO, usada no Brasil: a que tem a primeira quinta-feira é a semana 1.
    #[cfg(test)]
    pub fn numero_da_semana(&self) -> u32 {
        semana_iso(self.dias(), self.ano)
    }
    pub fn mais_meses(&self, n: i32) -> Data {
        let t = self.ano * 12 + self.mes as i32 - 1 + n;
        let (ano, mes) = (t.div_euclid(12), t.rem_euclid(12) as u32 + 1);
        Data { ano, mes, dia: self.dia.min(dias_do_mes(ano, mes)) }
    }
    /// `sex.` e `25 dez.`, como no relógio da barra.
    pub fn curta(&self) -> (&'static str, String) {
        (t!(SEMANA_CURTA[self.semana()]), tf!("{mes} {dia}", dia = self.dia, mes = t!(CURTOS[self.mes as usize - 1])))
    }
}
fn semana_iso(d: i64, ano: i32) -> u32 {
    let quinta = d - (d + 3).rem_euclid(7) + 3;
    let mut a = ano + 1;
    while (Data { ano: a, mes: 1, dia: 1 }).dias() > quinta {
        a -= 1;
    }
    ((quinta - Data { ano: a, mes: 1, dia: 1 }.dias()) / 7 + 1) as u32
}
pub fn dias_do_mes(ano: i32, mes: u32) -> u32 {
    match mes {
        2 => 28 + (ano % 4 == 0 && (ano % 100 != 0 || ano % 400 == 0)) as u32,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// Semanas do mês, de domingo a sábado, com o número de cada uma. `None` é dia de outro mês.
pub fn mes(ano: i32, m: u32) -> Vec<(u32, [Option<u32>; 7])> {
    let um = Data { ano, mes: m, dia: 1 };
    let antes = um.semana();
    let n = dias_do_mes(ano, m);
    let mut v = vec![];
    let mut d = 1i32 - antes as i32;
    while d <= n as i32 {
        let s = std::array::from_fn(|i| {
            let x = d + i as i32;
            (1..=n as i32).contains(&x).then_some(x as u32)
        });
        v.push((semana_iso(um.dias() + d as i64 + 3, ano), s));
        d += 7;
    }
    v
}
/// `Hoje, 23:10`, `Ontem`, `20 dez.` ou `20 dez. 2024`.
pub fn relativo(m: Momento, hoje: Data) -> String {
    match hoje.dias() - m.data.dias() {
        0 => tf!("Today, {}:{}"; format_args!("{:02}", m.hora), format_args!("{:02}", m.min)),
        1 => t!("Yesterday").into(),
        _ if m.data.ano == hoje.ano => m.data.curta().1,
        _ => tf!("{mes} {dia}, {ano}", dia = m.data.dia, mes = t!(CURTOS[m.data.mes as usize - 1]), ano = m.data.ano),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn d(ano: i32, mes: u32, dia: u32) -> Data {
        Data { ano, mes, dia }
    }
    #[test]
    fn dias_e_semanas() {
        assert_eq!(d(1970, 1, 1).dias(), 0);
        assert_eq!(d(2000, 3, 1).dias(), 11017);
        assert_eq!(SEMANA[d(2026, 12, 25).semana()], "Friday");
        assert_eq!(SEMANA[d(2024, 2, 29).semana()], "Thursday");
        for (x, n) in
            [(d(2026, 1, 1), 1), (d(2027, 1, 1), 53), (d(2024, 12, 30), 1), (d(2023, 1, 1), 52), (d(2020, 12, 31), 53), (d(2026, 12, 25), 52)]
        {
            assert_eq!(x.numero_da_semana(), n, "{x:?}");
        }
    }
    #[test]
    fn meses() {
        let m = mes(2026, 12);
        assert_eq!(m.len(), 5);
        assert_eq!(m[0].1, [None, None, Some(1), Some(2), Some(3), Some(4), Some(5)]);
        assert_eq!(m[0].0, 49);
        assert_eq!(m[4].1[4], Some(31));
        assert_eq!(mes(2026, 2).len(), 4);
        assert_eq!(mes(2026, 8).len(), 6);
        let j = mes(2027, 1);
        assert_eq!((j[0].0, j[1].0, j[5].0), (53, 1, 5));
        assert_eq!(d(2026, 1, 31).mais_meses(1), d(2026, 2, 28));
        assert_eq!(d(2026, 1, 5).mais_meses(-1), d(2025, 12, 5));
        assert_eq!(d(2026, 12, 5).mais_meses(13), d(2028, 1, 5));
        assert_eq!(dias_do_mes(2000, 2), 29);
        assert_eq!(dias_do_mes(1900, 2), 28);
    }
    #[test]
    fn ha_quanto_tempo() {
        let h = d(2026, 1, 1);
        let m = |x| Momento { data: x, hora: 9, min: 5 };
        assert_eq!(relativo(m(h), h), "Hoje, 09:05");
        assert_eq!(relativo(m(d(2025, 12, 31)), h), "Ontem");
        assert_eq!(relativo(m(d(2025, 12, 20)), h), "20 dez. 2025");
        assert_eq!(relativo(m(d(2026, 1, 2)), d(2026, 3, 1)), "2 jan.");
    }
    #[test]
    fn data_de_arquivo() {
        let m = de_filetime(133_800_000_000_000_000).unwrap();
        assert_eq!(m.data.ano, 2024);
        assert!(de_filetime(u64::MAX).is_none());
    }
}
