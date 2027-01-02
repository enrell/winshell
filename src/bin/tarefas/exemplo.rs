//! Um computador inventado, para as fotos e os testes de tela: tem programa travado, pausado, nome enorme e serviços.
use winshell::processos::{servicos::*, *};

pub fn servicos() -> Vec<Servico> {
    let s = |nome: &str, titulo: &str, pid, situacao, inicio| Servico { nome: nome.into(), titulo: titulo.into(), pid, situacao, inicio };
    vec![
        s("Audiosrv", "Windows Audio", 1200, Situacao::Rodando, Inicio::Automatico),
        s("EventLog", "Windows Event Log", 1300, Situacao::Rodando, Inicio::Automatico),
        s("BFE", "Base Filtering Engine", 1300, Situacao::Rodando, Inicio::Automatico),
        s("Spooler", "Print Spooler", 0, Situacao::Parado, Inicio::Manual),
        s("Fax", "Fax", 0, Situacao::Parado, Inicio::Desativado),
        s("backupsvc", "Backup copies", 4400, Situacao::Pausado, Inicio::Automatico),
        s("wuauserv", "Windows Update", 0, Situacao::Mudando, Inicio::Manual),
    ]
}
pub fn amostra(n: u32) -> Amostra {
    let x = n as f64;
    let onda = |f: f64, d: f64| ((x * f + d).sin() + 1.0) / 2.0;
    let mut v = vec![];
    let mut p = |pid: u32, pai: u32, nome: &str, titulo: &str, pasta: &str, cpu: f64, mb: f64, gpu: f64, disco: f64, janela: bool| {
        v.push(Processo {
            id: Id { pid, criacao: 134_000_000_000_000_000 + pid as i64 },
            pai,
            nome: nome.into(),
            descricao: titulo.into(),
            caminho: if pasta.is_empty() { String::new() } else { format!(r"C:\{pasta}\{nome}") },
            cpu,
            memoria: (mb * 1048576.0) as u64,
            gpu,
            disco,
            conexoes: if gpu > 5.0 { 14 } else { 0 },
            threads: 12 + pid % 40,
            identificadores: 300 + pid % 900,
            sessao: if pasta.contains("System32") { 0 } else { 1 },
            janela,
            janelas: if janela { vec![pid as isize] } else { vec![] },
            ..Default::default()
        });
    };
    p(4, 0, "System", "", "", 0.4, 1.0, 0.0, 9e5, false);
    p(900, 4, "winlogon.exe", "Windows Logon", r"Windows\System32", 0.0, 2.0, 0.0, 0.0, false);
    p(1200, 900, "svchost.exe", "Host Process for Windows Services", r"Windows\System32", 0.2, 14.0, 0.0, 0.0, false);
    p(1300, 900, "svchost.exe", "Host Process for Windows Services", r"Windows\System32", 0.1, 30.0, 0.0, 2e4, false);
    p(2000, 900, "explorer.exe", "Windows Explorer", "Windows", 0.6, 120.0, 0.4, 0.0, false);
    p(3000, 2000, "firefox.exe", "Firefox", r"Programs\Firefox", 4.0 + 5.0 * onda(0.4, 0.0), 620.0, 9.0 + 12.0 * onda(0.3, 1.0), 3e5, true);
    for i in 1..14 {
        p(3000 + i, 3000, "firefox.exe", "Firefox", r"Programs\Firefox", 0.3 * i as f64 * onda(0.2, i as f64), 60.0 + 31.0 * i as f64, 0.0, 0.0, false);
    }
    p(4000, 2000, "blender.exe", "Blender", r"Programs\Blender", 18.0 + 30.0 * onda(0.13, 2.0), 3400.0, 62.0 + 20.0 * onda(0.2, 0.0), 4e6, true);
    p(4100, 2000, "code.exe", "Code editor", r"Programs\Code", 1.4, 480.0, 1.0, 0.0, true);
    p(4101, 4100, "rust-analyzer.exe", "", r"Programs\Code", 2.0 + 9.0 * onda(0.5, 0.0), 1900.0, 0.0, 6e5, false);
    p(4200, 2000, "musica.exe", "Music", r"Programs\Music", 0.5, 160.0, 0.2, 0.0, true);
    p(4300, 2000, "travado.exe", "Old spreadsheet", r"Programs\Spreadsheet", 0.0, 90.0, 0.0, 0.0, true);
    p(4400, 2000, "backup.exe", "Backup", r"Programs\Backup", 0.0, 210.0, 0.0, 0.0, false);
    p(4500, 2000, "um-nome-de-programa-muito-comprido-que-nao-cabe.exe", "A program with a name far too long to fit in any column of this window", r"Programs\Long", 0.0, 44.0, 0.0, 0.0, false);
    p(4600, 2000, "editor3d.exe", "3D editor", r"Programs\Editor3D", 0.0, 740.0, 0.0, 0.0, false);
    for i in 0..30 {
        p(5000 + i, 2000, &format!("helper{i}.exe"), "", r"Programs\Helpers", 0.0, 6.0 + i as f64, 0.0, 0.0, false);
    }
    for p in &mut v {
        p.travado = p.nome == "travado.exe";
        p.pausado = p.nome == "backup.exe";
        p.preso = p.nome == "editor3d.exe";
        p.gpu_memoria = if p.preso { 500 << 20 } else { 0 };
    }
    let gb = 1073741824.0;
    let geral = Geral {
        cpu: 30.0 + 45.0 * onda(0.13, 2.0) + 8.0 * onda(1.1, 0.0),
        nucleos: (0..16).map(|i| (100.0 * onda(0.3, i as f64 * 1.7)) as f32).collect(),
        ghz: Some(4.62),
        memoria_usada: ((17.5 + 2.0 * onda(0.05, 0.0)) * gb) as u64,
        memoria_total: (31.9 * gb) as u64,
        cache: (9.1 * gb) as u64,
        reservada: (27.4 * gb) as u64,
        reservavel: (41.0 * gb) as u64,
        disco: Some(12.0 * onda(0.7, 0.0)),
        discos: vec![("C:".into(), 12.0 * onda(0.7, 0.0)), ("D:".into(), 0.0)],
        lendo: 4.1e6 * onda(0.7, 0.0),
        gravando: 1.2e6 * onda(0.6, 1.0),
        baixando: 2.4e6 * onda(0.21, 1.0) * onda(0.7, 0.0),
        enviando: 3.0e5 * onda(0.4, 0.0),
        gpu: Some(64.0 + 20.0 * onda(0.2, 0.0)),
        gpu_memoria: Some((5.8 * gb) as u64),
        ligado_ha: 183_000 + n as u64,
        calores: {
            let c = |peca, nome: &str, graus: f64, limite, giros| calor::Calor { peca, nome: nome.into(), graus, limite, giros };
            use calor::Peca::*;
            vec![
                c(Processador, "Processor", 62.0 + 30.0 * onda(0.13, 2.0), Some(100.0), None),
                c(Video, "AMD Radeon RX 6600 LE", 71.0 + 4.0 * onda(0.2, 0.0), None, Some(1840)),
                c(Disco, "PUSKILL SSD 512GB", 44.0 + onda(0.1, 0.0), Some(90.0), None),
                c(Disco, "ST500LM030-1RK17D", 36.0, Some(60.0), None),
            ]
        },
    };
    Amostra { processos: v, geral }
}
