//! Um PC de mentira para conferir telas e ações sem tocar no de verdade. Só existe nas versões de teste.
//! `AJUSTES_EXEMPLO` escolhe o caso: vazio (nada ligado), nomes (textos enormes), erro (tudo recusado), monitores (três telas) ou lendo (nada chega).
use crate::{
    brilho::Brilho,
    monitor::{Hdr, Modo as Tamanho, Monitor},
    som::{Alvo, Aparelho, Faixa, Forma},
    *,
};

#[derive(Clone, Copy, PartialEq)]
enum Caso {
    Comum,
    Vazio,
    Nomes,
    Erro,
    Monitores,
    Lendo,
}
pub struct Falso {
    caso: Caso,
    som: som::Estado,
    telas: Vec<Monitor>,
    antes: Vec<Monitor>,
    rede: rede::Estado,
    wifi: wifi::Estado,
    radios: radios::Estado,
    partida: partida::Estado,
    pc: pc::Estado,
    visual: visual::Estado,
}
const LONGO: &str = "A program with a name far too long to fit anywhere in the window, version 2026 special collector's edition";

fn aparelho(id: &str, nome: &str, forma: Forma, padrao: bool) -> Aparelho {
    Aparelho { id: id.into(), nome: nome.into(), forma, padrao }
}
fn faixa(chave: &str, nome: &str, volume: f32, tocando: bool) -> Faixa {
    Faixa { chave: chave.into(), nome: nome.into(), volume, mudo: false, tocando }
}
fn tela(saida: &str, nome: &str, em: (i32, i32), t: (u32, u32, u32), principal: bool) -> Monitor {
    let modos = [(2560, 1440, 144), (2560, 1440, 120), (2560, 1440, 60), (1920, 1080, 144), (1920, 1080, 60), (1600, 900, 60), (1280, 720, 60), (640, 480, 60)]
        .map(|(l, a, hz)| Tamanho { l, a, hz })
        .to_vec();
    Monitor {
        saida: saida.into(),
        nome: nome.into(),
        x: em.0,
        y: em.1,
        atual: Tamanho { l: t.0, a: t.1, hz: t.2 },
        principal,
        escala: 100,
        modos,
        hdr: if principal { Hdr::Desligado } else { Hdr::NaoTem },
        ..Default::default()
    }
}
fn item(nome: &str, editor: &str, ativo: bool, inicio: f64, levou: f64, arquivo: &str) -> partida::Item {
    partida::Item {
        id: nome.into(),
        nome: nome.into(),
        grupo: partida::Grupo::Programa,
        ativo,
        como: partida::Como::Marca { raiz: escrita::Raiz::Conta, chave: "K".into(), nome: nome.into() },
        editor: editor.into(),
        comando: format!("\"{arquivo}\" /segundoplano"),
        arquivo: arquivo.into(),
        existe: true,
        origem: "Registry",
        local: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
        admin: false,
        atencao: vec![],
        tempo: Some(partida::Tempo { inicio, levou: Some(levou) }),
        memoria: ativo.then_some((levou * 90.0) as u64 * 1048576),
    }
}

#[cfg(test)]
thread_local!(static CASO: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) });
/// Cada teste automático escolhe o seu caso, sem mexer no dos outros.
#[cfg(test)]
pub fn no_caso(c: &'static str) {
    CASO.set(Some(c));
}
fn pedido() -> String {
    #[cfg(test)]
    if let Some(c) = CASO.get() {
        return c.into();
    }
    std::env::var("AJUSTES_EXEMPLO").unwrap_or_default()
}

impl Falso {
    pub fn novo() -> Falso {
        let caso = match &pedido()[..] {
            "vazio" => Caso::Vazio,
            "nomes" => Caso::Nomes,
            "erro" => Caso::Erro,
            "monitores" => Caso::Monitores,
            "lendo" => Caso::Lendo,
            _ => Caso::Comum,
        };
        let gb = 1u64 << 30;
        let w = r"C:\Windows\";
        let mut som = som::Estado {
            saidas: vec![
                aparelho("f", "Headset (Realtek(R) Audio)", Forma::Fones, true),
                aparelho("c", "Soundbar (Realtek(R) Audio)", Forma::Caixas, false),
                aparelho("m", "Monitor (Digital video)", Forma::Monitor, false),
            ],
            entradas: vec![aparelho("mic", "Microphone (USB headset)", Forma::Microfone, true)],
            geral: Some((0.38, false)),
            entrada: Some((0.8, false)),
            faixas: vec![
                faixa("musica", "Spotify", 0.7, true),
                faixa("navegador", "Browser", 0.45, true),
                faixa("jogo", "Game", 0.82, false),
                faixa(som::AVISOS, "Alerts", 0.2, false),
            ],
            ..Default::default()
        };
        let mut telas = vec![tela("1", "Dell S2721DGF", (0, 0), (2560, 1440, 144), true)];
        if caso == Caso::Monitores {
            telas.push(tela("2", "LG 24MP400", (2560, 200), (1920, 1080, 60), false));
            let mut t = tela("3", "Samsung F24", (-1080, -300), (1080, 1920, 60), false);
            t.giro = 1;
            telas.push(t);
        }
        let mut rede = rede::Estado {
            adaptadores: vec![
                rede::Adaptador {
                    nome: "Ethernet".into(),
                    modelo: "Realtek PCIe GbE".into(),
                    tipo: rede::Tipo::Cabo,
                    ligado: true,
                    velocidade: 1_000_000_000,
                    ipv4: vec!["192.168.0.10".into()],
                    ipv6: vec!["2001:db8::10".into()],
                    mac: "00-11-22-33-44-55".into(),
                    gateway: "192.168.0.1".into(),
                    dns: vec!["192.168.0.1".into()],
                    automatico: true,
                    luid: 1,
                    ..Default::default()
                },
                rede::Adaptador { nome: "Wi-Fi".into(), modelo: "Intel Wi-Fi 6".into(), tipo: rede::Tipo::SemFio, luid: 2, ..Default::default() },
            ],
            principal: Some(0),
            roteador: rede::Roteador::Responde,
            internet: rede::Internet::Sim,
            rede: "Home-5G".into(),
            categoria: Some(rede::Categoria::Particular),
            limitada: false,
        };
        let r = |n: &str, sinal, protegida, conhecida: bool| wifi::RedeSemFio {
            nome: n.into(),
            sinal,
            protegida,
            perfil: if conhecida { n.into() } else { String::new() },
            conectada: false,
        };
        let mut wifi = wifi::Estado {
            existe: true,
            ligado: true,
            redes: vec![r("Home 5G", 92, true, true), r("Neighbor", 61, true, false), r("Plaza", 38, false, false)],
            ..Default::default()
        };
        let mut radios = radios::Estado {
            bluetooth: radios::Situacao::Ligado,
            wifi: radios::Situacao::Ligado,
            aviao: Some(false),
            aparelhos: vec![
                radios::Aparelho { nome: "Controller".into(), conectado: true },
                radios::Aparelho { nome: "Earbuds".into(), conectado: false },
            ],
            faltam: false,
        };
        let mut itens = vec![
            item("winshell", "winshell", true, 0.0, 1.2, &format!("{w}explorer.exe")),
            item("Clip keeper", "guarda-clip", true, 1.2, 0.6, &format!("{w}notepad.exe")),
            item("Spotify", "Spotify AB", true, 1.8, 1.6, &format!(r"{w}System32\mspaint.exe")),
            item("Cloud", "Cloud Inc.", true, 3.4, 2.4, &format!(r"{w}System32\cmd.exe")),
            item("Chat", "Chat Inc.", false, 5.8, 2.1, &format!(r"{w}regedit.exe")),
            item("Game store", "Games Corp", true, 5.8, 3.1, &format!(r"{w}System32\calc.exe")),
        ];
        itens[4].tempo = None;
        itens[4].memoria = None;
        let mut t = item("Updater", "Cloud Inc.", true, 0.0, 0.0, "");
        t.grupo = partida::Grupo::Tarefa;
        t.tempo = None;
        t.como = partida::Como::Tarefa(r"\Updater".into());
        t.origem = "Scheduler";
        itens.push(t);
        let mut s = item("Printer", "Printers Inc.", true, 0.0, 0.0, "");
        s.grupo = partida::Grupo::Servico;
        s.tempo = None;
        s.como = partida::Como::Nao("Services are changed on the Windows screen");
        s.origem = "Service";
        itens.push(s);
        let mut partida = partida::Estado { itens, pronto: Some(8.9), lacunas: vec![] };
        let disco = |l: &str, n: &str, total: u64, livre: u64, sistema: bool, removivel: bool| pc::Disco {
            letra: l.into(),
            nome: n.into(),
            total: total * gb,
            livre: livre * gb,
            rapido: (!removivel).then_some(sistema),
            removivel,
            sistema,
        };
        let mut pc = pc::Estado {
            nome: "MY-PC".into(),
            modelo: "B760M".into(),
            processador: "Intel(R) Core(TM) i5-14600K".into(),
            nucleos: 14,
            fios: 20,
            mhz: 3500,
            memoria: 32 * gb,
            pentes: vec![16 * gb, 16 * gb],
            ritmo: 3200,
            placas: vec![
                pc::Placa { nome: "AMD Radeon RX 6600".into(), chave: "1002:73ff".into(), memoria: 8 * gb, com_tela: false },
                pc::Placa { nome: "Intel UHD Graphics 770".into(), chave: "8086:a780".into(), memoria: 0, com_tela: true },
            ],
            discos: vec![disco("C:", "", 464, 63, true, false), disco("D:", "Games", 1863, 92, false, false), disco("E:", "Flash drive", 29, 21, false, true)],
            edicao: "Windows 11 Pro".into(),
            versao: "25H2".into(),
            compilacao: "26200.7462".into(),
            instalado: Some(1_735_603_200),
            tomada: pc::Espera { tela: 10, suspender: 30 },
            plano: "Balanced".into(),
            arquitetura: "64 bits",
            ..Default::default()
        };
        let mut visual = visual::Estado {
            claro: false,
            papel: visual::Papel {
                caminho: std::env::var("AJUSTES_PAPEL").unwrap_or_else(|_| r"C:\Windows\Web\Wallpaper\ThemeA\img20.jpg".into()),
                ajuste: 4,
                cor: 0x1b2a66,
                ..Default::default()
            },
            lido: true,
        };
        match caso {
            Caso::Vazio => {
                som = som::Estado::default();
                telas.clear();
                rede = rede::Estado::default();
                wifi = Default::default();
                radios = Default::default();
                partida = Default::default();
                pc = pc::Estado { nome: "PC".into(), processador: "CPU".into(), ..Default::default() };
                visual.papel.caminho.clear();
            }
            Caso::Nomes => {
                for a in som.saidas.iter_mut().chain(&mut som.entradas) {
                    a.nome = format!("{LONGO} {}", a.id);
                }
                som.faixas = (0..14).map(|i| faixa(&i.to_string(), if i % 2 == 0 { LONGO } else { "Firefox" }, i as f32 / 14.0, false)).collect();
                som.usando = vec![LONGO.into(); 5];
                telas[0].nome = LONGO.into();
                rede.rede = LONGO.into();
                rede.adaptadores[0].nome = LONGO.into();
                rede.adaptadores[0].modelo = LONGO.into();
                rede.adaptadores[0].dns = vec!["2001:0db8:85a3:0000:0000:8a2e:0370:7334".into(); 4];
                wifi.redes = (0..20).map(|i| r(&format!("{LONGO} {i}"), i * 5, i % 2 == 0, i % 3 == 0)).collect();
                radios.aparelhos = vec![radios::Aparelho { nome: LONGO.into(), conectado: true }; 3];
                let base = partida.itens.clone();
                partida.itens = (0..24)
                    .map(|i| {
                        let mut x = base[i % 6].clone();
                        x.id = format!("{}{i}", x.id);
                        x.nome = if i % 2 == 0 { LONGO.into() } else { format!("{} {i}", x.nome) };
                        x.comando = format!("C:\\{}", LONGO.repeat(3));
                        x.tempo = Some(partida::Tempo { inicio: i as f64 * 0.8, levou: (i % 4 != 0).then_some(0.4 + i as f64 * 0.1) });
                        if i % 5 == 0 {
                            x.atencao = vec!["Unsigned and outside the program folders".into()];
                        }
                        x
                    })
                    .collect();
                partida.pronto = Some(132.4);
                pc.nome = LONGO.into();
                pc.processador = LONGO.into();
                pc.discos = (0..8).map(|i| disco(&format!("{}:", (b'C' + i) as char), LONGO, 900, i as u64 * 100, i == 0, false)).collect();
            }
            Caso::Erro => {
                rede.internet = rede::Internet::SoLocal;
                rede.roteador = rede::Roteador::NaoResponde;
                wifi.lista = wifi::Lista::SemPermissao;
                wifi.redes.clear();
                partida.pronto = None;
                for i in &mut partida.itens {
                    i.tempo = None;
                }
                partida.lacunas = vec!["services".into()];
                partida.itens[0].existe = false;
                partida.itens[1].atencao = vec!["Unsigned and outside the program folders".into()];
            }
            _ => {}
        }
        Falso { caso, som, antes: telas.clone(), telas, rede, wifi, radios, partida, pc, visual }
    }
    fn padroes(&self) -> Vec<padroes::Tipo> {
        let v = self.caso == Caso::Vazio;
        let w = r"C:\Windows\";
        [
            ("site", t!("Websites"), t!("Internet links and pages"), "Firefox", "explorer.exe"),
            ("email", t!("Email"), t!("Email links"), "", ""),
            ("foto", t!("Photos"), t!("JPG, PNG, WebP and GIF"), "Paint", r"System32\mspaint.exe"),
            ("video", t!("Videos"), t!("MP4, MKV and MOV"), "VLC media player", r"System32\mspaint.exe"),
            ("musica", t!("Music"), t!("MP3, FLAC and M4A"), "Spotify", ""),
            ("pdf", "PDF", t!("PDF documents"), "Firefox", "explorer.exe"),
            ("texto", t!("Text"), t!("TXT, MD, JSON and LOG"), "Notepad++", "notepad.exe"),
            ("codigo", t!("Code"), t!("RS, PY, TS, C and others"), "", ""),
            ("documento", t!("Documents"), "DOCX", "", ""),
            ("planilha", t!("Spreadsheets"), t!("XLSX and CSV"), "", ""),
            ("pacote", t!("Archives"), t!("ZIP, 7Z and RAR"), "7-Zip", "explorer.exe"),
        ]
        .map(|(chave, nome, abre, app, f)| padroes::Tipo {
            chave,
            nome,
            abre,
            app: if v {
                String::new()
            } else if self.caso == Caso::Nomes {
                LONGO.into()
            } else {
                app.into()
            },
            figura: if v || f.is_empty() { String::new() } else { format!("{w}{f}") },
            aqui: winshell::padroes::grupo(chave).map(|g| if g.de_fabrica { winshell::padroes::Escolha::Nosso } else { winshell::padroes::Escolha::Windows }),
            nosso: padroes::nosso(chave),
            programas: ["Firefox", "Paint"].map(|n| winshell::padroes::Programa { nome: n.into(), chave: n.into() }).to_vec(),
            outros: if chave == "foto" && !v { vec![("GIF".into(), "Firefox".into())] } else { vec![] },
        })
        .to_vec()
    }
    fn janelas(&self) -> janelas::Estado {
        if self.caso == Caso::Vazio {
            return janelas::Estado::default();
        }
        let ruim = self.caso == Caso::Erro;
        let u = |n: &str, q| janelas::Uso { permitido: Some(true), ultimo: n.into(), quando: q };
        let s = |b: bool| if b { janelas::Saude::Ruim } else { janelas::Saude::Boa };
        janelas::Estado {
            reiniciar: ruim,
            pausadas_ate: String::new(),
            horas_ativas: Some((9, 23)),
            conta: if self.caso == Caso::Nomes { LONGO.into() } else { "Alex".into() },
            conta_microsoft: false,
            administrador: true,
            antivirus: s(ruim),
            nome_antivirus: "Microsoft Defender".into(),
            firewall: s(false),
            cripto: Some(janelas::Cripto::Desligada),
            camera: u("Chat", Some(1_800_000_000 - 7300)),
            microfone: u("Chat", None),
            local: janelas::Uso { permitido: Some(false), ..Default::default() },
            idioma: "English (United States)".into(),
            regiao: "United States".into(),
            teclados: vec!["US".into()],
            fuso: "Eastern Time".into(),
            hora_automatica: true,
            fuso_automatico: false,
        }
    }
    fn niveis(&self) -> Vec<(Alvo, f32)> {
        let mut v = vec![(Alvo::Geral, 0.42), (Alvo::Entrada, if self.som.testando { 0.35 } else { 0.0 })];
        v.extend(self.som.faixas.iter().filter(|f| f.tocando).map(|f| (Alvo::Faixa(f.chave.clone()), 0.5)));
        v
    }
    pub fn tudo(&self) -> Vec<Novidade> {
        if self.caso == Caso::Lendo {
            return vec![];
        }
        let mut v = vec![
            Novidade::Som(self.som.clone()),
            Novidade::Telas(self.telas.clone()),
            Novidade::Rede(Box::new(self.rede.clone())),
            Novidade::Wifi(self.wifi.clone()),
            Novidade::Radios(self.radios.clone()),
            Novidade::Contagem(self.partida.ligados()),
            Novidade::Pc(Box::new(self.pc.clone())),
            Novidade::Visual(self.visual.clone()),
            Novidade::Padroes(self.padroes()),
            Novidade::Windows(Box::new(self.janelas())),
        ];
        for i in 0..60 {
            let x = i as f64;
            v.push(Novidade::Trafego(if self.caso == Caso::Vazio {
                Default::default()
            } else {
                rede::Amostra { baixa: ((x / 7.0).sin().abs() * 2.4e6) + (x / 2.3).cos().abs() * 4e5, sobe: (x / 5.0).cos().abs() * 2.2e5 }
            }));
        }
        v.push(Novidade::Niveis(self.niveis()));
        v
    }
    pub fn pedir(&mut self, a: &Acao) -> Vec<Novidade> {
        if self.caso == Caso::Lendo {
            return vec![];
        }
        let muda = matches!(
            a,
            Acao::Som(som::Pedido::Volume(..) | som::Pedido::Mudo(..) | som::Pedido::Padrao(_))
                | Acao::Brilho(..)
                | Acao::Radio(radios::Pedido::Ligar(..))
                | Acao::Partida(partida::Pedido::Ligar(..))
                | Acao::Visual(visual::Pedido::Claro(_) | visual::Pedido::Papel(_) | visual::Pedido::Encaixe(_))
                | Acao::Tela(monitor::Pedido::Modo(..) | monitor::Pedido::Girar(..) | monitor::Pedido::Hdr(..) | monitor::Pedido::Arranjo(_))
        );
        if muda && self.caso == Caso::Erro {
            let mut v = vec![Novidade::Falhou("Couldn't change it: Windows denied access.".into())];
            v.push(match a {
                Acao::Som(_) => Novidade::Som(self.som.clone()),
                Acao::Tela(_) => Novidade::Telas(self.telas.clone()),
                Acao::Radio(_) => Novidade::Radios(self.radios.clone()),
                Acao::Partida(_) => Novidade::Partida(self.partida.clone()),
                Acao::Visual(_) => Novidade::Visual(self.visual.clone()),
                _ => Novidade::Brilhos(vec![("1".into(), Brilho::Valor(80))], true),
            });
            return v;
        }
        let feito = |t: String, d: Acao| Novidade::Feito(t, Some(d));
        match a.clone() {
            Acao::Som(p) => {
                let mut m = som_tela::Mesa::default();
                let mut d = Dados { som: Some(self.som.clone()), ..Default::default() };
                let antes = self.som.saidas.iter().find(|a| a.padrao).cloned();
                m.adiantar(&mut d, &p, 0.0);
                self.som = d.som.unwrap_or_default();
                let mut v = vec![Novidade::Som(self.som.clone()), Novidade::Niveis(self.niveis())];
                if let (som::Pedido::Padrao(i), Some(b)) = (&p, antes) {
                    if let Some(n) = self.som.saidas.iter().find(|a| a.id == *i) {
                        v.push(feito(format!("Sound comes out of {}", n.nome), Acao::Som(som::Pedido::Padrao(b.id))));
                    }
                }
                v
            }
            Acao::LerBrilho(t) => {
                vec![Novidade::Brilhos(t.into_iter().map(|t| (t.saida.clone(), if t.saida == "1" { Brilho::Valor(80) } else { Brilho::NaoAceita })).collect(), false)]
            }
            Acao::Brilho(s, v) => vec![Novidade::Brilhos(vec![(s, Brilho::Valor(v))], false)],
            Acao::Tela(p) => {
                use monitor::Pedido as P;
                let antes = self.telas.clone();
                let mut pergunta = true;
                match &p {
                    P::Modo(s, m) => {
                        for t in self.telas.iter_mut().filter(|t| t.saida == *s) {
                            t.atual = *m;
                        }
                    }
                    P::Girar(s, g) => {
                        for t in self.telas.iter_mut().filter(|t| t.saida == *s) {
                            if (t.giro ^ g) & 1 == 1 {
                                std::mem::swap(&mut t.atual.l, &mut t.atual.a);
                            }
                            t.giro = *g;
                        }
                    }
                    P::Arranjo(v) => {
                        for (s, x, y) in v {
                            for t in self.telas.iter_mut().filter(|t| t.saida == *s) {
                                (t.x, t.y) = (*x, *y);
                                t.principal = (*x, *y) == (0, 0);
                            }
                        }
                    }
                    P::Hdr(s, l) => {
                        pergunta = false;
                        for t in self.telas.iter_mut().filter(|t| t.saida == *s) {
                            t.hdr = if *l { Hdr::Ligado } else { Hdr::Desligado };
                        }
                    }
                    P::Voltar => {
                        self.telas = self.antes.clone();
                        return vec![Novidade::Confirmar(None), Novidade::Telas(self.telas.clone())];
                    }
                    P::Manter => return vec![Novidade::Confirmar(None), Novidade::Telas(self.telas.clone())],
                    _ => pergunta = false,
                }
                let mut v = vec![Novidade::Telas(self.telas.clone())];
                if pergunta {
                    self.antes = antes;
                    v.push(Novidade::Confirmar(Some(monitor::PRAZO)));
                }
                v
            }
            Acao::Radio(radios::Pedido::Ligar(q, l)) => {
                let s = if l { radios::Situacao::Ligado } else { radios::Situacao::Desligado };
                match q {
                    radios::Qual::Bluetooth => self.radios.bluetooth = s,
                    radios::Qual::Wifi => self.radios.wifi = s,
                }
                vec![Novidade::Radios(self.radios.clone())]
            }
            Acao::Wifi(wifi::Pedido::Conectar(n)) => {
                for r in &mut self.wifi.redes {
                    r.conectada = r.nome == n;
                }
                let a = self.rede.adaptadores.len().min(2);
                self.rede.principal = a.checked_sub(1);
                if let Some(x) = self.rede.adaptadores.last_mut() {
                    let v = Falso::novo().rede.adaptadores.swap_remove(0);
                    *x = rede::Adaptador { nome: x.nome.clone(), modelo: x.modelo.clone(), tipo: x.tipo, luid: x.luid, velocidade: 866_700_000, ..v };
                }
                self.rede.rede = n;
                vec![Novidade::Wifi(self.wifi.clone()), Novidade::Rede(Box::new(self.rede.clone()))]
            }
            Acao::Wifi(wifi::Pedido::Desconectar) => {
                for r in &mut self.wifi.redes {
                    r.conectada = false;
                }
                self.rede = Falso::novo().rede;
                vec![Novidade::Wifi(self.wifi.clone()), Novidade::Rede(Box::new(self.rede.clone()))]
            }
            Acao::Partida(partida::Pedido::Ligar(i, l)) => {
                let mut v = vec![];
                for x in self.partida.itens.iter_mut().filter(|x| x.id == i) {
                    x.ativo = l;
                    v.push(feito(
                        format!("{} {}", x.nome, if l { "opens with the PC again" } else { "no longer opens with the PC" }),
                        Acao::Partida(partida::Pedido::Ligar(i.clone(), !l)),
                    ));
                }
                v.insert(0, Novidade::Partida(self.partida.clone()));
                v
            }
            Acao::Partida(_) => vec![Novidade::Partida(self.partida.clone())],
            Acao::Visual(visual::Pedido::Claro(c)) => {
                self.visual.claro = c;
                vec![Novidade::Visual(self.visual.clone())]
            }
            Acao::Visual(visual::Pedido::Encaixe(i)) => {
                self.visual.papel.ajuste = i;
                vec![Novidade::Visual(self.visual.clone())]
            }
            Acao::Medir(Some((letra, _))) => {
                let p = |n: &str, b: u64| ocupacao::Parte { nome: n.into(), caminho: format!("{letra}\\{n}"), bytes: b << 30 };
                vec![Novidade::Uso(ocupacao::Estado {
                    partes: vec![p(t!("Programs"), 142), p("Windows", 38), p(t!("Apps in your account"), 96), p(t!("Videos"), 61), p("Downloads", 27)],
                    letra,
                    lendo: false,
                    fechadas: 3,
                })]
            }
            _ => vec![],
        }
    }
}
