//! Página Windows: atualizações, conta, privacidade, segurança, idioma e hora. Aqui só se lê; quem muda é a tela do Windows.
//! `unsafe` aqui: só a leitura da hora local, sem ponteiros.
use crate::{
    janelas::{Cripto, Estado as Win, Saude, Uso},
    pecas::*,
    *,
};
use winshell::ui::*;

/// Hora, minuto e segundo locais, dia, mês (1 a 12) e dia da semana (0 é domingo).
fn relogio(exemplo: bool) -> (u16, u16, u16, u16, u16, u16) {
    if exemplo {
        return (10, 9, 0, 14, 3, 6);
    }
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wHour, t.wMinute, t.wSecond, t.wDay, t.wMonth, t.wDayOfWeek)
}
fn dia(d: u16, m: u16, s: u16) -> String {
    let n = [t!("Sunday|day"), t!("Monday|day"), t!("Tuesday|day"), t!("Wednesday|day"), t!("Thursday|day"), t!("Friday|day"), t!("Saturday|day")][(s % 7) as usize];
    let m = [t!("Jan"), t!("Feb"), t!("Mar"), t!("Apr"), t!("May|short"), t!("Jun"), t!("Jul"), t!("Aug"), t!("Sep"), t!("Oct"), t!("Nov"), t!("Dec")][(m.clamp(1, 12) - 1) as usize];
    tf!("{n}, {m} {d}", n, d, m)
}
fn uso(u: &Uso, agora: i64) -> String {
    let p = match u.permitido {
        Some(true) => t!("Allowed"),
        Some(false) => t!("Blocked for everyone"),
        None => "",
    };
    let f = match (u.ultimo.is_empty(), u.quando) {
        (true, _) => String::new(),
        (_, None) => tf!("In use now: {}"; u.ultimo),
        (_, Some(q)) => tf!("Last used: {}, {}"; u.ultimo, janelas::ha_quanto(q, agora)),
    };
    match (p.is_empty(), f.is_empty()) {
        (false, false) => format!("{p}. {f}"),
        (false, true) => p.into(),
        (true, false) => f,
        _ => t!("Windows didn't say").into(),
    }
}
fn protecao(e: &Win) -> (Saude, &'static str) {
    match (e.antivirus, e.firewall) {
        (Saude::Ruim, Saude::Ruim) => (Saude::Ruim, t!("Needs attention")),
        (Saude::Ruim, _) => (Saude::Ruim, t!("Antivirus needs attention")),
        (_, Saude::Ruim) => (Saude::Ruim, t!("Firewall needs attention")),
        (Saude::Boa, Saude::Boa) => (Saude::Boa, t!("Protected")),
        _ => (Saude::SemResposta, t!("No answer")),
    }
}

impl Ajustes {
    pub fn resumo_janelas(&self) -> String {
        let Some(e) = &self.d.janelas else { return String::new() };
        if e.reiniciar {
            return t!("Restart needed").into();
        }
        format!("{} · {}", if e.idioma.is_empty() { t!("Account and language") } else { &e.idioma }, protecao(e).1.to_lowercase())
    }

    pub fn palco_janelas(&mut self, q: &mut Quadro, r: Ret) {
        let Some(e) = self.d.janelas.clone() else {
            em_espera(q, r, t!("Checking on Windows…"), BRANCO);
            return;
        };
        let z = (r.l / 860.0).min(r.a / 318.0);
        let ex = self.modo == Modo::Exemplo;
        let (h, m, s, d, mes, sem) = relogio(ex);
        if !ex {
            q.acordar_em(60.2 - s as f64);
        }
        let xs = [150.0, 337.0, 523.0, 710.0].map(|x| r.meio().0 + (x - 430.0) * z);
        let y = r.y + 144.0 * z;
        let raio = 58.0 * z;
        let mut ir = None;
        let teclado = self.por_teclado;
        let mut peca = |q: &mut Quadro, i: usize, k: &'static str, nome: &str, sub: &str| {
            let c = (xs[i], y);
            let s = q.tocar(id(("windows", k)), ret(c.0 - 88.0 * z, c.1 - 74.0 * z, 176.0 * z, 190.0 * z), Papel::Botao, &format!("{nome}: {sub}"));
            if s.clicou {
                ir = Some(k);
            }
            let g = q.mola(
                id((s.id, "g")),
                if s.segura {
                    0.96
                } else if s.sobre {
                    1.06
                } else {
                    1.0
                },
                SALTO,
            );
            if s.foco && teclado {
                q.d.contorno(s.ret, 12.0, BRANCO, 3.0);
            }
            q.d.texto(ret(c.0 - 92.0 * z, c.1 + 74.0 * z, 184.0 * z, 24.0), nome, &Estilo::novo((17.0 * z).max(14.0)).forte().centro(), BRANCO);
            q.d.texto(ret(c.0 - 92.0 * z, c.1 + 74.0 * z + 23.0, 184.0 * z, 20.0), sub, &Estilo::novo((14.0 * z).max(12.5)).centro(), Cor::hex(0xdfe4ff));
            q.d.transformar(c, g, 0.0, (0.0, 0.0));
            c
        };
        // Relógio de ponteiros, na hora de verdade.
        let c = peca(q, 0, "hora", &format!("{h:02}:{m:02}"), &dia(d, mes, sem));
        q.d.circulo(c, raio, BRANCO);
        let ponta = |v: f32, l: f32| {
            let a = v * std::f32::consts::TAU;
            (c.0 + a.sin() * l, c.1 - a.cos() * l)
        };
        for i in 0..12 {
            let v = i as f32 / 12.0;
            q.d.linha(ponta(v, raio * if i % 3 == 0 { 0.76 } else { 0.84 }), ponta(v, raio * 0.92), TINTA, 3.5 * z);
        }
        let gira = q.mola_de(id(("ponteiros", self.visita_atual())), 0.0, 1.0, SALTO);
        q.d.linha(c, ponta((h as f32 % 12.0 + m as f32 / 60.0) / 12.0 * gira, raio * 0.46), TINTA, 7.0 * z);
        q.d.linha(c, ponta(m as f32 / 60.0 * gira, raio * 0.70), CORAL, 5.0 * z);
        q.d.circulo(c, 5.5 * z, TINTA);
        q.d.fim_transformar();
        // Escudo: verde com tudo em ordem, coral quando algo pede atenção.
        let (saude, t) = protecao(&e);
        let c = peca(q, 1, "antivirus", t!("Security"), t);
        let cor = match saude {
            Saude::Boa => VERDE,
            Saude::Ruim => CORAL,
            Saude::SemResposta => Cor::hex(0xcdcdd8),
        };
        let p = |x: f32, y: f32| (c.0 + x * z, c.1 + y * z);
        let mut f = vec![p(0.0, -60.0), p(50.0, -42.0)];
        for i in 0..=12 {
            let a = i as f32 / 12.0;
            f.push(p(50.0 - 50.0 * a * a, -4.0 + 64.0 * a));
        }
        for i in (0..12).rev() {
            let a = i as f32 / 12.0;
            f.push(p(-50.0 + 50.0 * a * a, -4.0 + 64.0 * a));
        }
        f.push(p(-50.0, -42.0));
        q.d.poligono(&f, cor);
        if saude == Saude::Ruim {
            q.d.linha(p(0.0, -26.0), p(0.0, 6.0), TINTA, 9.0 * z);
            q.d.circulo(p(0.0, 24.0), 6.0 * z, TINTA);
        } else if saude == Saude::Boa {
            q.d.pontos(&[p(-20.0, 0.0), p(-5.0, 15.0), p(22.0, -16.0)], TINTA, 9.0 * z);
        } else {
            q.d.linha(p(-16.0, 0.0), p(16.0, 0.0), TINTA, 9.0 * z);
        }
        q.d.fim_transformar();
        let c = peca(q, 2, "conta", if e.conta.is_empty() { t!("Your account") } else { &e.conta }, if e.administrador { t!("Administrator") } else { t!("Standard account") });
        q.d.circulo(c, raio, AMARELO);
        let l = e.conta.chars().next().map(|c| c.to_uppercase().collect::<String>());
        match l {
            Some(l) => q.d.texto(ret(c.0 - raio, c.1 - raio, 2.0 * raio, 2.0 * raio), &l, &Estilo::novo(56.0 * z).negrito().centro(), TINTA),
            None => q.d.icone_em(ic::PESSOA, ret(c.0 - raio, c.1 - raio, 2.0 * raio, 2.0 * raio), 56.0 * z, TINTA, 2.4, 1.0),
        }
        q.d.fim_transformar();
        let t = if e.reiniciar {
            t!("Restart needed")
        } else if !e.pausadas_ate.is_empty() {
            t!("Paused|updates")
        } else {
            t!("Handled by Windows")
        };
        let c = peca(q, 3, "atualizacoes", t!("Updates"), t);
        q.d.circulo(c, raio, if e.reiniciar { LARANJA } else { VIOLETA });
        q.d.icone_em(ic::ATUALIZAR, ret(c.0 - raio, c.1 - raio, 2.0 * raio, 2.0 * raio), 60.0 * z, TINTA, 2.6, 1.0);
        q.d.fim_transformar();
        if let Some(k) = ir {
            self.ir(Pagina::Windows, k);
        }
    }

    pub fn linhas_janelas(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(e) = self.d.janelas.clone() else {
            return;
        };
        let agora = if self.modo == Modo::Exemplo { 1_800_000_000 } else { janelas::agora() };
        let abrir = |s: &mut Self, q: &mut Quadro, l: &mut Linhas, k: &'static str, nome: &str, sub: &str, erro: bool, alvo: &'static str| {
            let c = q.largura_botao(t!("Open"));
            let li = l.por(q, k, Ficha { titulo: nome, sub, controle: c, erro, ..Default::default() });
            if l.botao(q, &li, t!("Open")) {
                s.pedir(Acao::Abrir(alvo.into()));
            }
        };
        let quieto = e.horas_ativas.map(|(a, b)| tf!(" It won't restart on its own from {a}:00 to {b}:00.", a, b)).unwrap_or_default();
        let t = if e.reiniciar {
            tf!("Restart the PC to finish an update.{quieto}", quieto)
        } else if !e.pausadas_ate.is_empty() {
            tf!("Paused until {}."; e.pausadas_ate)
        } else {
            tf!("Search and install from the Windows screen.{quieto}", quieto)
        };
        abrir(self, q, l, "atualizacoes", t!("Windows updates"), &t, e.reiniciar, "ms-settings:windowsupdate");
        abrir(
            self,
            q,
            l,
            "conta",
            if e.conta.is_empty() { t!("Your account") } else { &e.conta },
            &format!(
                "{}, {}",
                if e.conta_microsoft { t!("Microsoft account") } else { t!("Local account, on this PC only") },
                if e.administrador { t!("administrator") } else { t!("no administrator rights") }
            ),
            false,
            "ms-settings:yourinfo",
        );
        abrir(self, q, l, "entrada", t!("Sign in to Windows"), t!("PIN, fingerprint, face and password"), false, "ms-settings:signinoptions");
        l.grupo(q, t!("Security"), "");
        let nome = if e.nome_antivirus.is_empty() { t!("Antivirus") } else { &e.nome_antivirus };
        let s = |s: Saude, boa: &str, ruim: &str| match s {
            Saude::Boa => boa.to_string(),
            Saude::Ruim => ruim.into(),
            Saude::SemResposta => t!("Windows didn't say").into(),
        };
        abrir(
            self,
            q,
            l,
            "antivirus",
            t!("Antivirus"),
            &s(e.antivirus, &tf!("{nome}: on and up to date", nome), &tf!("{nome}: off or out of date", nome)),
            e.antivirus == Saude::Ruim,
            "windowsdefender://threat/",
        );
        abrir(
            self,
            q,
            l,
            "firewall",
            "Firewall",
            &s(e.firewall, t!("On"), t!("Off or having trouble")),
            e.firewall == Saude::Ruim,
            "windowsdefender://network/",
        );
        abrir(
            self,
            q,
            l,
            "cripto",
            t!("Disk encryption"),
            match e.cripto {
                Some(Cripto::Ligada) => t!("The Windows disk is encrypted"),
                Some(Cripto::Desligada) => t!("Off: anyone who takes the disk out of the PC can read it"),
                Some(Cripto::EmAndamento) => t!("Working on it"),
                Some(Cripto::Suspensa) => t!("Suspended until restart"),
                None => t!("Windows didn't say"),
            },
            false,
            "ms-settings:deviceencryption",
        );
        l.grupo(q, t!("Privacy"), "");
        abrir(self, q, l, "camera", t!("Camera"), &uso(&e.camera, agora), false, "ms-settings:privacy-webcam");
        abrir(
            self,
            q,
            l,
            "microfone",
            t!("Microphone"),
            &uso(&e.microfone, agora).replace(t!("Allowed"), t!("Allowed|m")).replace(t!("Blocked|f"), t!("Blocked|m")),
            false,
            "ms-settings:privacy-microphone",
        );
        abrir(self, q, l, "local", t!("Location"), &uso(&e.local, agora), false, "ms-settings:privacy-location");
        abrir(self, q, l, "privacidade", t!("More privacy"), t!("Diagnostics, ads and history"), false, "ms-settings:privacy");
        l.grupo(q, t!("Language and time"), "");
        let r = [e.idioma.as_str(), &e.regiao].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        abrir(self, q, l, "idioma", t!("Language and region"), &r, false, "ms-settings:regionlanguage");
        abrir(self, q, l, "teclado", t!("Keyboard"), &e.teclados.join(", "), false, "ms-settings:typing");
        abrir(
            self,
            q,
            l,
            "hora",
            t!("Date and time"),
            &format!("{}{}", e.fuso, if e.hora_automatica { t!(" · set by the internet") } else { t!(" · set by hand") }),
            false,
            "ms-settings:dateandtime",
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn frases_de_uso() {
        let u = |p, n: &str, q| uso(&Uso { permitido: p, ultimo: n.into(), quando: q }, 10_000);
        assert_eq!(u(Some(true), "Chat", None), "Permitida. Em uso agora: Chat");
        assert_eq!(u(Some(false), "", None), "Bloqueada para todos");
        assert_eq!(u(None, "", None), "O Windows não informou");
        assert_eq!(u(Some(true), "Chat", Some(10_000 - 7200)), "Permitida. Último uso: Chat, há 2 horas");
    }
    #[test]
    fn escudo() {
        let e = |a, f| Win { antivirus: a, firewall: f, ..Default::default() };
        assert_eq!(protecao(&e(Saude::Boa, Saude::Boa)).0, Saude::Boa);
        assert_eq!(protecao(&e(Saude::Boa, Saude::Ruim)).1, "Firewall pede atenção");
        assert_eq!(protecao(&Win::default()).0, Saude::SemResposta);
    }
    #[test]
    fn dias() {
        assert_eq!(dia(14, 3, 6), "sábado, 14 de mar.");
        assert_eq!(dia(1, 0, 9), "terça, 1 de jan.");
    }
}
