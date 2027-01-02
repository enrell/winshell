//! Página Rede: o caminho deste PC até a internet, com o estado de verdade de cada trecho.
use crate::{
    pecas::*,
    radios::{Qual, Situacao},
    rede::{Amostra, Categoria, Internet, Roteador, Tipo},
    wifi::Lista,
    *,
};
use winshell::ui::*;

#[derive(Default)]
pub struct Mesa {
    fase: f32,
    todas: bool,
}
/// Encaixe do cabo de rede.
const TOMADA: &str = "M5 4h14v11h-3.500v5h-7v-5H5zM9 4v4M12 4v4M15 4v4";
/// Abaixo disso é só o ruído de fundo de todo PC ligado: o desenho fica quieto.
const MEXE: f64 = 16_000.0;
fn por_segundo(v: f64) -> String {
    format!("{}/s", tamanho(v))
}
/// A situação em uma frase curta, a mesma no desenho e na linha.
fn internet(i: Internet) -> &'static str {
    match i {
        Internet::Sim => t!("Connected|f"),
        Internet::SoLocal => t!("No internet"),
        Internet::Portal => t!("Sign-in to the network needed"),
        Internet::Nao => t!("No connection"),
    }
}

impl Ajustes {
    pub fn resumo_rede(&self) -> String {
        let Some(e) = &self.d.rede else { return String::new() };
        let Some(a) = e.em_uso() else { return t!("No connection").into() };
        let como = match a.tipo {
            Tipo::Cabo => t!("Wired").to_string(),
            Tipo::SemFio => {
                if e.rede.is_empty() {
                    "Wi-Fi".into()
                } else {
                    e.rede.clone()
                }
            }
            t => t.nome().into(),
        };
        format!("{como} · {}", internet(e.internet).to_lowercase())
    }

    pub fn palco_rede(&mut self, q: &mut Quadro, r: Ret) {
        let Some(e) = self.d.rede.clone() else {
            em_espera(q, r, t!("Checking the connections…"), TINTA);
            return;
        };
        let z = (r.l / 860.0).min(r.a / 318.0);
        let o = (r.x + (r.l - 860.0 * z) / 2.0, r.y + (r.a - 318.0 * z) / 2.0);
        let p = |x: f32, y: f32| (o.0 + x * z, o.1 + y * z);
        let c = |x: f32, y: f32, l: f32, a: f32| ret(o.0 + x * z, o.1 + y * z, l * z, a * z);
        let uso = e.em_uso().cloned();
        let ligado = uso.is_some();
        let sem_fio = uso.as_ref().is_some_and(|a| a.tipo == Tipo::SemFio);
        let ha = e.internet == Internet::Sim;
        let ultima = self.d.trafego.back().copied().unwrap_or_default();
        // Os pontos correm quando passa algo de verdade, mais depressa quanto mais passa.
        let v = ultima.baixa + ultima.sobe;
        if ligado && v > MEXE && q.t.ap.movimento && q.janela_ativa() {
            let ritmo = ((v / MEXE).log2() as f32 * 9.0 + 24.0).min(150.0);
            let s = if ultima.baixa >= ultima.sobe { -1.0 } else { 1.0 };
            self.rede.fase = (self.rede.fase + s * ritmo * q.dt()).rem_euclid(28.0);
            q.animar();
        }
        let fase = self.rede.fase;
        let trecho = |q: &Quadro, de: f32, ate: f32, y: f32, vivo: bool| {
            let cor = if vivo { TINTA } else { Cor::hex(0x1fb87b) };
            let mut x = de - 28.0 + fase;
            while x <= ate + 1.0 {
                if x >= de - 1.0 {
                    let b = ((x - de + 1.0) / 8.0).min((ate + 1.0 - x) / 8.0).clamp(0.0, 1.0);
                    q.d.circulo(p(x, y), 4.5 * z * b.max(0.4), cor.alfa(b.max(if x < de { 0.0 } else { 0.3 })));
                }
                x += 28.0;
            }
            if !vivo {
                let m = p((de + ate) / 2.0, y);
                q.d.circulo(m, 17.0 * z, TINTA);
                let k = 6.0 * z;
                q.d.linha((m.0 - k, m.1 - k), (m.0 + k, m.1 + k), BRANCO, 3.0 * z);
                q.d.linha((m.0 - k, m.1 + k), (m.0 + k, m.1 - k), BRANCO, 3.0 * z);
            }
        };
        let toque = |q: &mut Quadro, k: &'static str, r: Ret, nome: &str| -> (f32, bool, Resposta) {
            let s = q.tocar(id(k), r, Papel::Botao, nome);
            let g = q.mola(
                id((k, "g")),
                if s.segura {
                    0.96
                } else if s.sobre {
                    1.05
                } else {
                    1.0
                },
                SALTO,
            );
            (g, s.clicou, s)
        };
        // Este PC: a tela dele mostra o que está passando agora.
        let ip = uso.as_ref().and_then(|a| a.ipv4.first().cloned()).unwrap_or_default();
        let (g, clicou, s) = toque(q, "rede pc", c(84.0, 100.0, 152.0, 186.0), &tf!("This PC, {ip}", ip));
        if clicou {
            self.ir(Pagina::Rede, "endereco");
        }
        q.dica(&s, t!("See this PC's address"));
        q.d.transformar(p(160.0, 166.0), g, 0.0, (0.0, 0.0));
        q.d.caixa(c(90.0, 110.0, 140.0, 92.0), 10.0 * z, TINTA);
        let tela = c(102.0, 122.0, 116.0, 68.0);
        q.d.camada(tela, 4.0 * z, 1.0);
        q.d.ret(tela, BRANCO);
        grafico(q, tela.recuar(6.0 * z), &self.d.trafego, TINTA, Cor::hex(0x1fb87b));
        q.d.fim_camada();
        q.d.ret(c(140.0, 201.0, 40.0, 15.0), TINTA);
        q.d.caixa(c(120.0, 214.0, 80.0, 8.0), 4.0 * z, TINTA);
        q.d.fim_transformar();
        if s.foco && self.por_teclado {
            q.d.contorno(s.ret, 12.0, TINTA, 3.0);
        }
        trecho(q, 246.0, 352.0, 160.0, ligado);
        // Em cima dos pontos, o que cada trecho está fazendo: o combinado com o roteador e o que passa agora.
        let anota = |q: &Quadro, x: f32, y: f32, t: &str| {
            if z > 0.85 {
                q.d.texto(c(x - 60.0, y - 34.0, 120.0, 20.0), t, &Estilo::novo(13.5).forte().centro(), TINTA)
            }
        };
        if let Some(a) = uso.as_ref().filter(|a| a.velocidade > 0) {
            anota(q, 299.0, 160.0, &rede::velocidade(a.velocidade));
        }
        // Roteador: a luz é verde quando ele responde.
        let gate = uso.as_ref().map(|a| a.gateway.clone()).unwrap_or_default();
        let (g, clicou, s) = toque(q, "rede roteador", c(366.0, 70.0, 128.0, 216.0), t!("Router"));
        if clicou {
            self.ir(Pagina::Rede, "roteador");
        }
        q.dica(&s, t!("See the router and DNS"));
        q.d.transformar(p(430.0, 176.0), g, 0.0, (0.0, 0.0));
        q.d.caixa(c(372.0, 150.0, 116.0, 52.0), 10.0 * z, TINTA);
        let luz = match e.roteador {
            Roteador::Responde => VERDE,
            Roteador::NaoResponde => CORAL,
            Roteador::Nenhum => Cor::hex(0x55555f),
        };
        q.d.circulo(p(394.0, 176.0), 6.0 * z, luz);
        q.d.circulo(p(416.0, 176.0), 6.0 * z, if v > MEXE { AMARELO } else { Cor::hex(0x55555f) });
        // Sem licença para ver as redes, não se sabe a força: as ondas ficam todas iguais, a meio tom.
        let forca = self.d.wifi.as_ref().and_then(|w| w.atual()).map(|r| r.sinal);
        if sem_fio {
            for (i, (raio, min)) in [(24.0, 0), (47.0, 34), (70.0, 67)].into_iter().enumerate() {
                let a = q.liga(id(("onda", i)), forca.is_some_and(|f| f >= min), SALTO).max(if forca.is_none() { 0.4 } else { 0.0 });
                q.d.arco(p(430.0, 150.0), raio * z, -0.125, 0.125, TINTA.alfa(0.25 + 0.75 * a.min(1.0)), 9.0 * z);
            }
        }
        q.d.fim_transformar();
        if s.foco && self.por_teclado {
            q.d.contorno(s.ret, 12.0, TINTA, 3.0);
        }
        trecho(q, 508.0, 614.0, 176.0, ha);
        if ha && v > MEXE {
            anota(q, 561.0, 176.0, &por_segundo(v));
        }
        let (g, clicou, s) = toque(q, "rede internet", c(630.0, 96.0, 128.0, 190.0), &format!("Internet: {}", internet(e.internet)));
        if clicou {
            self.ir(Pagina::Rede, "conexao");
        }
        q.dica(&s, t!("See the connection"));
        let m = p(694.0, 162.0);
        q.d.transformar(m, g, 0.0, (0.0, 0.0));
        let raio = 58.0 * z;
        q.d.circulo(m, raio, if ha { BRANCO } else { Cor::hex(0x9df3cd) });
        q.d.arco(m, raio, 0.0, 1.0, TINTA, 6.0 * z);
        let gomo: Vec<(f32, f32)> = (0..=40)
            .map(|i| {
                let a = i as f32 / 40.0 * std::f32::consts::TAU;
                (m.0 + a.cos() * 24.0 * z, m.1 + a.sin() * raio)
            })
            .collect();
        q.d.pontos(&gomo, TINTA, 6.0 * z);
        q.d.linha((m.0 - raio, m.1), (m.0 + raio, m.1), TINTA, 6.0 * z);
        q.d.fim_transformar();
        if s.foco && self.por_teclado {
            q.d.contorno(s.ret, 12.0, TINTA, 3.0);
        }
        let nome = Estilo::novo((17.0 * z).max(14.0)).forte().centro();
        let sub = Estilo::novo((14.0 * z).max(12.5)).centro();
        let rot = match e.roteador {
            Roteador::NaoResponde => t!("Not responding").to_string(),
            _ => gate,
        };
        for (x, n, s) in [(160.0, t!("This PC|network"), ip.as_str()), (430.0, t!("Router"), rot.as_str()), (694.0, "Internet", internet(e.internet))] {
            let w = 200.0;
            q.d.texto(ret(p(x, 0.0).0 - w / 2.0, p(0.0, 238.0).1, w, 24.0), n, &nome, TINTA);
            q.d.texto(ret(p(x, 0.0).0 - w / 2.0, p(0.0, 238.0).1 + 23.0, w, 20.0), s, &sub, TINTA);
        }
    }

    pub fn linhas_rede(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(e) = self.d.rede.clone() else {
            return;
        };
        let uso = e.em_uso().cloned();
        let tela = match uso.as_ref().map(|a| a.tipo) {
            Some(Tipo::SemFio) => "ms-settings:network-wifi",
            Some(Tipo::Cabo) => "ms-settings:network-ethernet",
            _ => "ms-settings:network-status",
        };
        let nome = if uso.is_none() {
            t!("No connection")
        } else if e.rede.is_empty() {
            t!("Current connection")
        } else {
            &e.rede
        };
        let tipo = match e.categoria {
            Some(Categoria::Particular) => t!("Private network: devices at home can see this PC."),
            Some(Categoria::Publica) => t!("Public network: this PC is hidden from the others."),
            Some(Categoria::Dominio) => t!("Company network."),
            None => "",
        };
        let estado = match e.internet {
            Internet::Sim => "",
            Internet::SoLocal => t!("Windows sees no internet on this network. "),
            Internet::Portal => t!("This network asks for a sign-in page: open the browser. "),
            Internet::Nao => t!("Connect a cable or choose a Wi-Fi network. "),
        };
        let limite = if e.limitada { t!(" Metered connection: Windows holds back large downloads.") } else { "" };
        let c = q.largura_botao(t!("Change in Windows"));
        let li = l.por(
            q,
            "conexao",
            Ficha { titulo: nome, sub: &format!("{estado}{tipo}{limite}"), controle: c, erro: e.internet != Internet::Sim, ..Default::default() },
        );
        if l.botao(q, &li, t!("Change in Windows")) {
            self.pedir(Acao::Abrir(tela.into()));
        }
        if let Some(a) = &uso {
            let u = self.d.trafego.back().copied().unwrap_or_default();
            let sub = if self.d.trafego.is_empty() {
                t!("Measuring…").to_string()
            } else {
                tf!("Downloading {} · uploading {}"; por_segundo(u.baixa), por_segundo(u.sobe))
            };
            let li = l.linha(q, "trafego", t!("Traffic now"), &sub, 240.0);
            if let Some(v) = l.vista() {
                v.foca = 0;
            }
            if li.na_tela {
                grafico(q, li.ctl.centro(240.0, 46.0), &self.d.trafego, q.t.destaque, q.t.fraco);
            }
            if let Some(ip) = a.ipv4.first() {
                let c = q.largura_botao(t!("Copy"));
                let v6 = a.ipv6.iter().find(|i| !i.to_lowercase().starts_with("fe80")).map(|i| format!("\n{i}")).unwrap_or_default();
                let como = if a.automatico { t!("given by the router") } else { t!("fixed") };
                let li = l.linha(q, "endereco", t!("This PC's address"), &format!("{ip}, {como}{v6}"), c);
                if l.botao(q, &li, t!("Copy")) {
                    self.pedir(Acao::Copiar(ip.clone(), t!("Address copied")));
                }
            }
            if !a.gateway.is_empty() {
                let c = q.largura_botao(t!("Copy"));
                let r = match e.roteador {
                    Roteador::Responde => t!("responding"),
                    Roteador::NaoResponde => t!("no response"),
                    Roteador::Nenhum => "",
                };
                let dns = if a.dns.is_empty() { String::new() } else { format!("\nDNS: {}", a.dns.join(", ")) };
                let li = l.linha(q, "roteador", t!("Router and DNS"), &format!("{}{}{r}{dns}", a.gateway, if r.is_empty() { "" } else { ", " }), c);
                if l.botao(q, &li, t!("Copy")) {
                    self.pedir(Acao::Copiar(tf!("Router: {}\nDNS: {}"; a.gateway, a.dns.join(", ")), t!("Copied")));
                }
            }
        }
        self.linhas_wifi(q, l);
        self.linhas_bluetooth(q, l);
        let r = self.d.radios.clone().unwrap_or_default();
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(
            q,
            "aviao",
            t!("Airplane mode"),
            match r.aviao {
                Some(true) => t!("On: Wi-Fi and Bluetooth are off"),
                Some(false) => t!("Off"),
                None => t!("Turns off Wi-Fi and Bluetooth at once"),
            },
            c,
        );
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:network-airplanemode".into()));
        }
        // Placas de verdade primeiro; as criadas por programas vêm juntas no fim.
        l.grupo(q, t!("Adapters"), "");
        let (reais, virtuais): (Vec<_>, Vec<_>) = e.adaptadores.iter().partition(|a| a.tipo != Tipo::Virtual);
        if reais.is_empty() {
            l.recado(q, t!("Windows didn't show any network adapter."));
        }
        for (i, a) in reais.iter().chain(virtuais.iter()).take(12).enumerate() {
            let t = if !a.ligado {
                t!("Disconnected").to_string()
            } else if a.velocidade > 0 {
                rede::velocidade(a.velocidade)
            } else {
                t!("Connected").into()
            };
            let c = q.d.largura(&t, &Estilo::novo(14.0).forte()) + 6.0;
            let mac = if a.mac.is_empty() { String::new() } else { format!(" · {}", a.mac) };
            let ficha = Ficha {
                titulo: &a.nome,
                sub: &format!("{}{mac}", if a.modelo.is_empty() { a.tipo.nome() } else { &a.modelo }),
                controle: c,
                recuo: 44.0,
                erro: false,
            };
            let li = if i == 0 { l.por(q, "adaptador", ficha) } else { l.por(q, ("adaptador", a.luid), ficha) };
            if li.na_tela {
                q.d.icone(
                    match a.tipo {
                        Tipo::SemFio => ic::WIFI,
                        Tipo::Bluetooth => ic::BLUETOOTH,
                        Tipo::Cabo => TOMADA,
                        _ => ic::REDE,
                    },
                    li.figura.esq_de(28.0),
                    24.0,
                    if a.ligado { q.t.texto } else { q.t.apagado },
                );
            }
            l.valor(q, &li, &t);
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "avancado", t!("More about the network"), t!("VPN, proxy, data usage and turning adapters on or off"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:network-advancedsettings".into()));
        }
    }
    fn linhas_wifi(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let w = self.d.wifi.clone().unwrap_or_default();
        let r = self.d.radios.as_ref().map(|r| r.wifi).unwrap_or_default();
        if !w.existe && r == Situacao::NaoTem {
            l.linha(q, "wifi", "Wi-Fi", sem_wifi(self.d.wifi.is_some(), self.d.radios.is_some()), 0.0);
            return;
        }
        let on = if r == Situacao::NaoTem { w.ligado } else { r == Situacao::Ligado };
        let sub = frase_do_wifi(on, &w, self.d.rede.as_deref());
        let li = l.linha(q, "wifi", "Wi-Fi", &sub, 54.0);
        if l.chave(q, &li, "Wi-Fi", on) {
            if r == Situacao::NaoTem {
                self.pedir(Acao::Abrir("ms-settings:network-wifi".into()));
            } else {
                self.pedir(Acao::Radio(radios::Pedido::Ligar(Qual::Wifi, !on)));
            }
        }
        if !on {
            return;
        }
        if w.lista == Lista::SemPermissao {
            let c = q.largura_botao(t!("Allow in Windows"));
            let li = l.linha(q, "wifi local", t!("Nearby networks"), t!("Windows only shows networks to programs that can see your location"), c);
            if l.botao(q, &li, t!("Allow in Windows")) {
                self.pedir(Acao::Abrir("ms-settings:privacy-location".into()));
            }
            return;
        }
        let limite = if self.rede.todas { 60 } else { 6 };
        for n in w.redes.iter().take(limite) {
            // O que se espera é o perfil, que pode ter outro nome.
            let ocupada = !n.perfil.is_empty() && w.conectando.as_ref() == Some(&n.perfil);
            let b = if n.conectada { t!("Disconnect") } else { t!("Connect") };
            let sub = if n.conectada {
                t!("Connected|f")
            } else if ocupada {
                t!("Connecting…")
            } else if !n.perfil.is_empty() {
                t!("Known")
            } else if n.protegida {
                t!("Needs a password: Windows handles that on its own screen")
            } else {
                t!("Open: anyone nearby can see what goes through it")
            };
            let c = q.largura_botao(b);
            let li = l.por(q, ("rede sem fio", &n.nome, n.protegida), Ficha { titulo: &n.nome, sub, controle: c, recuo: 44.0, erro: false });
            if li.na_tela {
                sinal(q, li.figura.esq_de(28.0), n.sinal);
            }
            if l.botao(q, &li, b) && !ocupada {
                self.pedir(if n.conectada {
                    Acao::Wifi(wifi::Pedido::Desconectar)
                } else if !n.perfil.is_empty() {
                    Acao::Wifi(wifi::Pedido::Conectar(n.perfil.clone()))
                } else {
                    Acao::Abrir("ms-availablenetworks:".into())
                });
            }
        }
        if w.redes.len() > 6 {
            let t = if self.rede.todas { t!("Show less") } else { t!("Show all") };
            let c = q.largura_botao(t);
            let li = l.linha(q, "wifi todas", &plural(w.redes.len(), t!("nearby network"), t!("nearby networks")), "", c);
            if l.botao(q, &li, t) {
                self.rede.todas = !self.rede.todas;
            }
        }
        if w.redes.is_empty() && !w.procurando {
            l.recado(q, t!("No networks nearby."));
        }
    }
    fn linhas_bluetooth(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(r) = self.d.radios.clone() else { return };
        if r.bluetooth == Situacao::NaoTem {
            l.linha(q, "bluetooth", "Bluetooth", t!("This PC has no Bluetooth"), 0.0);
            return;
        }
        let on = r.bluetooth == Situacao::Ligado;
        let usando: Vec<&str> = r.aparelhos.iter().filter(|a| a.conectado).map(|a| a.nome.as_str()).collect();
        let sub = if !on {
            t!("Off").into()
        } else if usando.is_empty() {
            t!("On, nothing connected").into()
        } else {
            tf!("Connected: {}"; usando.join(", "))
        };
        let li = l.linha(q, "bluetooth", "Bluetooth", &sub, 54.0);
        if l.chave(q, &li, "Bluetooth", on) {
            let a = Acao::Radio(radios::Pedido::Ligar(Qual::Bluetooth, !on));
            if on && (r.faltam || !usando.is_empty()) {
                self.pedir(Acao::Confirmar(Box::new((
                    t!("Turn off Bluetooth?").into(),
                    if r.faltam {
                        t!("Windows didn't list every device. If your mouse or keyboard uses Bluetooth, have another one at hand.").into()
                    } else {
                        tf!("This will disconnect: {}. If your mouse or keyboard is among them, have another one at hand."; usando.join(", "))
                    },
                    t!("Turn off"),
                    a,
                ))));
            } else {
                self.pedir(a);
            }
        }
        if !on {
            return;
        }
        // Dois controles iguais têm o mesmo nome: a linha é do lugar na lista.
        for (i, a) in r.aparelhos.iter().take(20).enumerate() {
            let t = if a.conectado { t!("Connected") } else { t!("Paired") };
            let li = l.por(q, ("aparelho", i), Ficha { titulo: &a.nome, controle: 90.0, recuo: 44.0, ..Default::default() });
            if li.na_tela {
                q.d.icone(ic::BLUETOOTH, li.figura.esq_de(28.0), 22.0, if a.conectado { q.t.destaque } else { q.t.apagado });
            }
            l.valor(q, &li, t);
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "parear", t!("Pair a device"), t!("Headphones, controllers, keyboards and phones, on the Windows screen"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:bluetooth".into()));
        }
    }
}
/// Nem antena nem rádio à vista. Só dá para dizer que não há depois que o Windows respondeu às duas perguntas.
fn sem_wifi(leu_a_antena: bool, leu_os_radios: bool) -> &'static str {
    if leu_a_antena && leu_os_radios { t!("This PC has no Wi-Fi") } else { t!("Checking the connections…") }
}
/// A situação do Wi-Fi em uma frase. Sem licença de localização o Windows não mostra as redes, mas conta qual é a conexão em uso.
fn frase_do_wifi(ligado: bool, w: &wifi::Estado, e: Option<&rede::Estado>) -> String {
    let usa = e.filter(|e| e.em_uso().is_some_and(|a| a.tipo == Tipo::SemFio));
    match (ligado, w.atual(), &w.conectando, usa) {
        (false, ..) => t!("Off").into(),
        (_, _, Some(n), _) => tf!("Connecting to {n}…", n),
        (_, Some(r), ..) => tf!("Connected to {}, signal at {}%"; r.nome, r.sinal),
        (.., Some(e)) if e.rede.is_empty() => t!("Connected|f").into(),
        (.., Some(e)) => tf!("Connected to {}"; e.rede),
        _ if w.procurando => t!("Searching for networks…").into(),
        _ => t!("On, no network chosen").into(),
    }
}
#[cfg(test)]
mod testes {
    use super::*;
    use crate::wifi::RedeSemFio;
    #[test]
    fn lendo_nao_e_nao_tem() {
        assert_eq!(sem_wifi(true, true), "Este PC não tem Wi-Fi");
        for (a, r) in [(false, false), (true, false), (false, true)] {
            assert_eq!(sem_wifi(a, r), "Olhando as conexões…");
        }
    }
    #[test]
    fn a_frase_do_wifi() {
        let rede = |tipo, nome: &str| rede::Estado { adaptadores: vec![rede::Adaptador { ligado: true, tipo, ..Default::default() }], principal: Some(0), rede: nome.into(), ..Default::default() };
        let w = wifi::Estado { existe: true, ligado: true, ..Default::default() };
        let escondida = wifi::Estado { lista: Lista::SemPermissao, ..w.clone() };
        let casa = wifi::Estado { redes: vec![RedeSemFio { nome: "Casa".into(), sinal: 80, conectada: true, ..Default::default() }], ..w.clone() };
        for (on, w, e, diz) in [
            (false, &casa, None, "Desligado"),
            (true, &casa, None, "Conectado a Casa, sinal de 80%"),
            // A localização desligada esconde a lista, não a conexão.
            (true, &escondida, Some(rede(Tipo::SemFio, "Casa")), "Conectado a Casa"),
            (true, &escondida, Some(rede(Tipo::SemFio, "")), "Conectada"),
            // No cabo, o Wi-Fi está só ligado.
            (true, &escondida, Some(rede(Tipo::Cabo, "Casa")), "Ligado, sem rede escolhida"),
            (true, &wifi::Estado { conectando: Some("Bar".into()), ..casa.clone() }, Some(rede(Tipo::SemFio, "Casa")), "Conectando a Bar…"),
            (true, &wifi::Estado { procurando: true, ..w.clone() }, None, "Procurando redes…"),
        ] {
            assert_eq!(frase_do_wifi(on, w, e.as_ref()), diz);
        }
    }
}

/// Último minuto de tráfego. A altura se ajusta ao maior valor visto, para um pico não achatar o resto.
fn grafico(q: &Quadro, r: Ret, v: &std::collections::VecDeque<Amostra>, baixa: Cor, sobe: Cor) {
    let teto = v.iter().flat_map(|a| [a.baixa, a.sobe]).fold(64_000.0, f64::max);
    let passo = r.l / 59.0;
    let n = v.len();
    let y = |b: f64| r.base() - ((b / teto).clamp(0.0, 1.0).sqrt() as f32) * (r.a - 2.0) - 1.0;
    q.d.ret(ret(r.x, r.base() - 1.0, r.l, 1.0), sobe.alfa(0.5));
    if n < 2 {
        return;
    }
    let x = |i: usize| r.direita() - (n - 1 - i) as f32 * passo;
    let mut p: Vec<(f32, f32)> = v.iter().enumerate().map(|(i, a)| (x(i), y(a.baixa))).collect();
    p.push((r.direita(), r.base()));
    p.push((x(0), r.base()));
    q.d.poligono(&p, baixa);
    let s: Vec<(f32, f32)> = v.iter().enumerate().map(|(i, a)| (x(i), y(a.sobe))).collect();
    q.d.pontos(&s, sobe, 2.0);
}
/// Força do sinal em quatro barras.
fn sinal(q: &Quadro, r: Ret, v: u32) {
    let b = r.meio().1 + 11.0;
    for i in 0..4 {
        let a = 6.0 + 5.0 * i as f32;
        q.d.caixa(ret(r.x + i as f32 * 7.0, b - a, 5.0, a), 1.5, if v > i * 25 || i == 0 { q.t.texto } else { q.t.ativo });
    }
}
