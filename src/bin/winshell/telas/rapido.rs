//! O painel rápido: rede, Bluetooth, silêncio, luz noturna, vidro, som, brilho e música. O que o Windows não deixa mudar por aqui
//! abre a tela dele, com uma seta que avisa.
use super::{chapados, energia, pilha, realce};
use crate::{
    acao::Acao,
    estado::Estado,
    motor::{midia::Comando, som},
};
use winshell::ui::*;

#[derive(Clone, Copy, PartialEq)]
enum Bloco {
    Pecas(usize),
    Som,
    Aparelho,
    Saida(usize),
    Canal(usize),
    SemCanais,
    Brilho,
    Musica,
    Pe,
}
/// O que o painel mostra agora, de cima para baixo, com a altura e o vão antes de cada bloco.
fn blocos(e: &Estado) -> Vec<(Bloco, f32, f32)> {
    let mut v = vec![];
    let n = pecas(e).len();
    for i in 0..n.div_ceil(2) {
        v.push((Bloco::Pecas(i * 2), 60.0, if i == 0 { 0.0 } else { 8.0 }));
    }
    if e.som.is_some() {
        v.push((Bloco::Som, 52.0, 10.0));
        v.push((Bloco::Aparelho, 32.0, 4.0));
        if e.rapido.saidas {
            v.extend((0..e.saidas.len()).map(|i| (Bloco::Saida(i), 38.0, 2.0)));
        }
        if e.rapido.programas {
            if e.canais.is_empty() {
                v.push((Bloco::SemCanais, 34.0, 2.0));
            } else {
                v.extend((0..e.canais.len()).map(|i| (Bloco::Canal(i), 40.0, 6.0)));
            }
        }
    }
    if e.brilho.is_some() {
        v.push((Bloco::Brilho, 52.0, 8.0));
    }
    if e.musica.is_some() {
        v.push((Bloco::Musica, 56.0, 14.0));
    }
    v.push((Bloco::Pe, 40.0, 8.0));
    v
}
pub fn altura(e: &Estado) -> f32 {
    blocos(e).iter().map(|b| b.1 + b.2).sum::<f32>() + 14.0 + 8.0
}

struct Peca {
    nome: &'static str,
    estado: String,
    icone: &'static str,
    cor: Cor,
    ligada: bool,
    /// Só abre a tela do Windows.
    fora: bool,
    acao: Acao,
    outra: Option<Acao>,
}
fn tela(alvo: &str) -> Acao {
    Acao::Abrir { alvo: alvo.into(), admin: false }
}
fn pecas(e: &Estado) -> Vec<Peca> {
    let r = &e.rede;
    let com = !r.nome.is_empty();
    let mut v = vec![Peca {
        nome: t!("Network"),
        estado: if !com {
            t!("Disconnected|f").into()
        } else if !r.internet {
            t!("No internet").into()
        } else if r.barras.is_some() {
            r.nome.clone()
        } else {
            t!("Wired").into()
        },
        icone: if r.barras.is_some() { ic::WIFI } else { ic::CABO },
        cor: VERDE,
        ligada: com,
        fora: true,
        acao: if r.barras.is_some() || e.radios.iter().any(|r| !r.bluetooth) { tela("ms-availablenetworks:") } else { Acao::Ajustes("rede") },
        outra: Some(Acao::Ajustes("rede")),
    }];
    if let Some(b) = e.radios.iter().find(|r| r.bluetooth) {
        v.push(Peca {
            nome: "Bluetooth",
            estado: if b.ligado { t!("On") } else { t!("Off") }.into(),
            icone: ic::BLUETOOTH,
            cor: AZUL,
            ligada: b.ligado,
            fora: false,
            acao: Acao::Bluetooth(!b.ligado),
            outra: Some(tela("ms-settings:bluetooth")),
        });
    }
    v.push(Peca {
        nome: t!("Silence"),
        estado: t!("Choose").into(),
        icone: ic::SINO,
        cor: VIOLETA,
        ligada: false,
        fora: true,
        acao: tela("ms-settings:notifications"),
        outra: None,
    });
    let luz = e.luz;
    v.push(Peca {
        nome: t!("Night light"),
        estado: match luz {
            Some(true) => t!("On|f"),
            Some(false) => t!("Off|f"),
            None => t!("Choose"),
        }
        .into(),
        icone: ic::LUA,
        cor: LARANJA,
        ligada: luz == Some(true),
        fora: true,
        acao: tela("ms-settings:nightlight"),
        outra: None,
    });
    v.push(Peca {
        nome: t!("Glass"),
        estado: if e.ap.vidro { t!("On") } else { t!("Flat") }.into(),
        icone: ic::GOTA,
        cor: AZUL,
        ligada: e.ap.vidro,
        fora: false,
        acao: Acao::Vidro(!e.ap.vidro),
        outra: Some(Acao::Ajustes("aparencia")),
    });
    v
}

pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let k = id("rapido");
    let cheio = altura(e);
    let y0 = q.rolar(k, r, cheio);
    let mut y = r.y + 14.0 - y0;
    let x = r.x + 14.0;
    let l = r.l - 28.0;
    for (b, a, vao) in blocos(e) {
        y += vao;
        let c = ret(x, y, l, a);
        y += a;
        if c.base() < r.y || c.y > r.base() {
            continue;
        }
        match b {
            Bloco::Pecas(i) => {
                let p: Vec<Peca> = pecas(e).into_iter().skip(i).take(2).collect();
                let lp = if p.len() == 1 { l } else { (l - 8.0) / 2.0 };
                for (j, p) in p.into_iter().enumerate() {
                    peca(q, e, ret(x + j as f32 * (lp + 8.0), c.y, lp, a), p);
                }
            }
            Bloco::Som => volume(q, e, c),
            Bloco::Aparelho => aparelho(q, e, c),
            Bloco::Saida(i) => saida(q, e, c, i),
            Bloco::Canal(i) => canal(q, e, c, i),
            Bloco::SemCanais => q.d.texto(c.recuar_xy(8.0, 0.0), t!("No program is playing sound"), &Estilo::novo(13.0), q.t.fraco),
            Bloco::Brilho => {
                let real = e.brilho.unwrap_or(0.0);
                let v = recente(e.rapido.brilho.map(|b| (b.0, b.1)), e.agora, real);
                if let Some(n) = faixa(q, e.por_teclas, id("brilho"), c, t!("Brightness"), v, AMARELO) {
                    e.rapido.brilho = Some((n, e.agora));
                    e.brilho = Some(n);
                    e.agir(Acao::Brilho(n));
                }
            }
            Bloco::Musica => musica(q, e, c),
            Bloco::Pe => pe(q, e, c),
        }
    }
    super::seguir_foco(q, e, k, r, y0);
    if cheio > r.a + 1.0 {
        q.barra_rolagem(k, r);
    }
}
/// Por quanto tempo vale a mão antes do que o Windows conta.
pub const DA_MAO: f64 = 0.5;
/// Enquanto a faixa é arrastada, vale a mão; depois, o que o Windows conta.
fn recente(m: Option<(f32, f64)>, agora: f64, real: f32) -> f32 {
    match m {
        Some((v, t)) if agora - t < DA_MAO => v,
        _ => real,
    }
}
/// O volume à vista, na barra e no painel. Um passo da roda parte dele: o Windows ainda pode estar contando o passo de antes.
pub fn nivel(e: &Estado) -> f32 {
    recente(e.rapido.som, e.agora, e.som.as_ref().map_or(0.0, |s| s.nivel))
}

fn peca(q: &mut Quadro, e: &mut Estado, r: Ret, p: Peca) {
    let k = id(("peca", p.nome));
    let t = q.t;
    let s = q.tocar(
        k,
        r,
        if p.fora { Papel::Botao } else { Papel::Chave },
        &format!("{}, {}{}", p.nome, p.estado, if p.fora { t!(", opens settings") } else { "" }),
    );
    if !p.fora {
        q.estado(k, winshell::ui::Estado::Ligado(p.ligada));
    }
    let l = q.liga(id((k, "l")), p.ligada, FIRME);
    let g = q.liga(id((k, "g")), s.sobre, FIRME);
    let v = q.mola(id((k, "e")), if s.segura { 0.96 } else { 1.0 }, SALTO);
    let raio = t.raio(10.0 + 8.0 * l);
    let c = r.escalar(v);
    let fundo = t.campo.misturar(t.ativo, g);
    q.d.caixa(c, raio, fundo.misturar(p.cor.misturar(BRANCO, 0.12 * g), l));
    q.marca_foco(&s, raio);
    let tinta = t.texto.misturar(TINTA, l);
    q.d.icone(p.icone, ret(c.x + 15.0, c.y, 20.0, c.a), 20.0, tinta);
    let x = c.x + 48.0;
    let lt = c.direita() - x - 8.0;
    q.d.texto(ret(x, c.y + 12.0, lt - if p.fora { 16.0 } else { 0.0 }, 20.0), p.nome, &Estilo::novo(14.0).forte(), tinta);
    q.d.texto(ret(x, c.y + 31.0, lt, 17.0), &p.estado, &Estilo::novo(12.0), t.texto.misturar(TINTA, l).alfa(0.88));
    if p.fora {
        q.d.icone(ic::ABRIR_FORA, ret(c.direita() - 25.0, c.y + 9.0, 14.0, 14.0), 13.0, tinta.alfa(0.5 + 0.5 * g));
    }
    if s.clicou {
        let fecha = matches!(p.acao, Acao::Abrir { .. } | Acao::Ajustes(_));
        e.agir(p.acao);
        if fecha {
            e.fechar_painel();
        }
    } else if s.direito {
        if let Some(a) = p.outra {
            e.agir(a);
            e.fechar_painel();
        }
    }
}
/// Faixa cheia que se arrasta. O deslizador da base cuida do mouse, das setas, da roda e do leitor de tela; o desenho é este.
fn faixa(q: &mut Quadro, teclas: bool, k: Id, r: Ret, nome: &str, v: f32, cor: Cor) -> Option<f32> {
    let t = q.t;
    q.recortar(r);
    q.d.camada(r, 0.0, 0.0);
    let novo = q.deslizador(k, r.recuar_xy(-9.0, 0.0), nome, v);
    q.d.fim_camada();
    q.soltar();
    let v = novo.unwrap_or(v).clamp(0.0, 1.0);
    let raio = t.raio(12.0);
    q.d.caixa(r, raio, t.campo);
    let x = q.mola(id((k, "v")), v, FIRME).clamp(0.0, 1.0);
    let l = r.l * x;
    if l > 0.5 {
        let cheio = ret(r.x, r.y, l, r.a);
        if l < raio * 2.0 || x > 0.985 {
            q.recortar(cheio);
            q.d.caixa(r, raio, cor);
            q.soltar();
        } else {
            q.d.caixa(cheio, raio, cor);
            q.d.ret(ret(cheio.x + l / 2.0, r.y, l / 2.0, r.a), cor);
        }
    }
    let e = Estilo::novo(if r.a > 45.0 { 14.0 } else { 13.0 }).negrito().centro();
    let ap = if r.a > 45.0 { 22.0 } else { 20.0 };
    let pilula = |q: &Quadro, x: f32, t: &str, dir: bool, max: f32| {
        let l = (q.d.largura(t, &e) + 16.0).min(max);
        let c = ret(if dir { x - l } else { x }, r.meio().1 - ap / 2.0, l, ap);
        q.d.caixa(c, q.t.raio(6.0), TINTA);
        q.d.texto(c.recuar_xy(7.0, 0.0), t, &e, BRANCO);
    };
    pilula(q, r.x + 14.0, nome, false, r.l - 90.0);
    pilula(q, r.direita() - 14.0, &format!("{:.0}", v * 100.0), true, 60.0);
    if teclas && q.tem_foco(k) {
        super::anel(q, r.recuar(-3.0), raio + 3.0);
    }
    novo
}
fn volume(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let Some(s) = e.som.clone() else { return };
    let v = nivel(e);
    let nome = if s.mudo { t!("Sound off") } else { t!("Sound") };
    if let Some(n) = faixa(q, e.por_teclas, id("som"), r, nome, v, if s.mudo { q.t.apagado } else { CORAL }) {
        e.rapido.som = Some((n, e.agora));
        e.agir(Acao::Volume(n));
    }
}
/// Por onde o som sai, o som de cada programa e o silêncio.
fn aparelho(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let Some(s) = e.som.clone() else { return };
    let mut d = r;
    let bm = d.dir(34.0);
    let b = q.botao_icone(id("calar"), bm, if s.mudo { ic::MUDO } else { ic::SOM }, if s.mudo { t!("Turn sound on") } else { t!("Turn sound off") }, s.mudo);
    if b.clicou {
        e.agir(Acao::Mudo(!s.mudo));
    }
    d.dir(4.0);
    let e2 = Estilo::novo(12.5);
    let abre = |q: &mut Quadro, k: &str, c: Ret, nome: &str, aberto: bool, dica: &str| -> bool {
        let s = q.tocar(id(k), c, Papel::Botao, dica);
        q.estado(s.id, winshell::ui::Estado::Ligado(aberto));
        realce(q, &s, t.raio(8.0));
        let mut c = c.recuar_xy(8.0, 0.0);
        let g = q.liga(id((k, "giro")), aberto, SALTO);
        let i = c.dir(14.0);
        super::seta(q.d, i, 14.0, t.fraco, 1.0 - g);
        c.dir(6.0);
        q.d.texto(c, nome, &e2, t.fraco);
        s.clicou
    };
    let lp = q.d.largura(t!("Programs"), &e2) + 38.0;
    let bp = d.dir(lp);
    if abre(q, "som programas", bp, t!("Programs"), e.rapido.programas, t!("Volume per program")) {
        e.rapido.programas = !e.rapido.programas;
        e.rapido.saidas = false;
    }
    d.dir(4.0);
    let nome = if s.saida.is_empty() { t!("Sound output").to_string() } else { s.saida.clone() };
    if abre(q, "som saidas", d, &nome, e.rapido.saidas, &tf!("Playing through {nome}", nome)) {
        e.rapido.saidas = !e.rapido.saidas;
        e.rapido.programas = false;
    }
}
fn saida(q: &mut Quadro, e: &mut Estado, r: Ret, i: usize) {
    let Some(x) = e.saidas.get(i).cloned() else { return };
    let t = q.t;
    let v = q.entrada(id(("saida", &x.id)), i as f32 * 0.02);
    let s = q.tocar(id(("saida", &x.id)), r, Papel::Item, &x.nome);
    q.estado(s.id, winshell::ui::Estado::Escolhido(x.atual));
    realce(q, &s, t.raio(8.0));
    q.d.icone(
        if x.atual { ic::CERTO } else { ic::FONES },
        ret(r.x + 8.0, r.y, 20.0, r.a),
        18.0,
        (if x.atual { t.destaque } else { t.fraco }).alfa(v),
    );
    q.d.texto(
        ret(r.x + 38.0, r.y, r.l - 46.0, r.a),
        &x.nome,
        &if x.atual { Estilo::novo(13.5).forte() } else { Estilo::novo(13.5) },
        t.texto.alfa(v),
    );
    if s.clicou && !x.atual {
        e.agir(Acao::Saida(x.id));
    }
}
fn canal(q: &mut Quadro, e: &mut Estado, r: Ret, i: usize) {
    let Some(c) = e.canais.get(i).cloned() else { return };
    let mao = e.rapido.canal.as_ref().filter(|x| x.0 == c.chave).map(|x| (x.1, x.2));
    let v = recente(mao, e.agora, c.nivel);
    let mut d = r;
    let b = d.dir(34.0);
    d.dir(4.0);
    let nome = if c.chave == som::SONS_DO_SISTEMA { t!("Windows sounds") } else { &c.nome };
    if let Some(n) = faixa(q, e.por_teclas, id(("canal", &c.chave)), d, nome, v, if c.mudo { q.t.apagado } else { VIOLETA }) {
        e.rapido.canal = Some((c.chave.clone(), n, e.agora));
        if let Some(x) = e.canais.get_mut(i) {
            x.nivel = n;
        }
        e.agir(Acao::Canal(c.chave.clone(), Some(n), None));
    }
    if q.botao_icone(
        id(("calar canal", &c.chave)),
        b.centro(34.0, 34.0),
        if c.mudo { ic::MUDO } else { ic::SOM },
        &format!("{} {nome}", if c.mudo { t!("Unmute") } else { t!("Mute") }),
        c.mudo,
    )
    .clicou
    {
        e.agir(Acao::Canal(c.chave, None, Some(!c.mudo)));
    }
}
fn musica(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let Some(m) = e.musica.clone() else { return };
    let t = q.t;
    let mut d = r.recuar_xy(4.0, 0.0);
    let c = d.esq(56.0);
    let tem = e.capa.as_ref().is_some_and(|i| q.d.imagem(i, c, Ajuste::Cobrir, t.raio(10.0), 1.0));
    if !tem {
        chapados::desenhar(q.d, &t, &chapados::MUSICA, c);
    }
    d.esq(12.0);
    // As barras dançam só enquanto toca.
    let p = ret(c.direita() - 24.0, c.base() - 22.0, 20.0, 18.0);
    q.d.caixa(p.recuar(-2.0), 5.0, TINTA.alfa(0.82));
    let tempo = e.agora as f32;
    for i in 0..3 {
        let a = if m.tocando && t.ap.movimento { 0.35 + 0.65 * ((tempo * (5.0 + i as f32 * 1.7) + i as f32 * 2.0).sin() * 0.5 + 0.5) } else { 0.3 };
        let a = q.mola(id(("som barra", i)), a, SALTO) * 14.0;
        q.d.ret(ret(p.x + 3.0 + i as f32 * 5.0, p.base() - 2.0 - a, 3.5, a), CORAL);
    }
    if m.tocando && t.ap.movimento {
        q.acordar_em(0.05);
    }
    if m.avanca {
        let b = d.dir(34.0).centro(34.0, 34.0);
        if q.botao_icone(id("proxima"), b, ic::PROXIMA, t!("Next track"), false).clicou {
            e.agir(Acao::Midia(Comando::Proxima));
        }
        d.dir(4.0);
    }
    let b = d.dir(44.0).centro(44.0, 44.0);
    let nome = if m.tocando { t!("Pause") } else { t!("Play") };
    let s = q.tocar(id("tocar"), b, Papel::Botao, nome);
    let v = q.mola(
        id("tocar e"),
        if s.segura {
            0.9
        } else if s.sobre {
            1.07
        } else {
            1.0
        },
        SALTO,
    );
    let vivo = m.pausa;
    q.d.circulo(b.meio(), 22.0 * v, if vivo { BRANCO } else { t.apagado });
    q.d.forma(if m.tocando { "M7 5h4v14H7zM13 5h4v14h-4z" } else { "M8 5l11 7-11 7z" }, (24.0, 24.0), b.centro(20.0, 20.0), TINTA);
    q.marca_foco(&s, 22.0);
    if s.clicou && vivo {
        e.agir(Acao::Midia(Comando::Alternar));
    }
    if m.volta {
        d.dir(4.0);
        let b = d.dir(34.0).centro(34.0, 34.0);
        if q.botao_icone(id("anterior"), b, ic::ANTERIOR, t!("Previous track"), false).clicou {
            e.agir(Acao::Midia(Comando::Anterior));
        }
    }
    d.dir(8.0);
    let y = d.meio().1;
    q.d.texto(ret(d.x, y - 20.0, d.l, 20.0), if m.titulo.is_empty() { t!("Untitled") } else { &m.titulo }, &Estilo::novo(14.0).forte(), t.texto);
    q.d.texto(ret(d.x, y, d.l, 19.0), &m.artista, &Estilo::novo(13.0), t.fraco);
}
fn pe(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let mut d = r;
    let l = q.d.largura(t!("Settings"), &Estilo::novo(13.5).forte()) + 48.0;
    let b = d.dir(l).centro(l, 34.0);
    let s = q.tocar(id("ajustes"), b, Papel::Botao, t!("Settings"));
    realce(q, &s, t.raio(8.0));
    q.d.icone(ic::AJUSTES, ret(b.x + 10.0, b.y, 18.0, b.a), 18.0, t.texto);
    q.d.texto(ret(b.x + 36.0, b.y, b.l - 40.0, b.a), t!("Settings"), &Estilo::novo(13.5).forte(), t.texto);
    if s.clicou {
        e.agir(Acao::Ajustes("aparencia"));
        e.fechar_painel();
    }
    if let Some(b) = e.bateria {
        let cor = if b.baixa() { t.erro } else { t.texto };
        pilha(q, ret(d.x + 4.0, d.y, 20.0, d.a).centro(20.0, 20.0), b, cor);
        q.d.texto(ret(d.x + 32.0, d.y, d.l - 40.0, d.a), &format!("{}%{}", b.carga, energia(b)), &Estilo::novo(13.0), t.fraco);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{estado::Estado, motor::aparelhos::Radio};
    #[test]
    fn altura_segue_o_que_existe() {
        let mut e = Estado::novo(false, true);
        let vazio = altura(&e);
        crate::amostra::por(&mut e);
        let cheio = altura(&e);
        assert!(cheio > vazio);
        e.brilho = None;
        assert_eq!(altura(&e), cheio - 60.0);
        e.rapido.programas = true;
        e.canais.clear();
        assert_eq!(altura(&e), cheio - 60.0 + 36.0);
    }
    #[test]
    fn bluetooth_so_com_radio() {
        let mut e = Estado::novo(false, true);
        e.radios.clear();
        assert!(pecas(&e).iter().all(|p| p.nome != "Bluetooth"));
        e.radios = vec![Radio { bluetooth: true, ligado: true }];
        let p = pecas(&e);
        let b = p.iter().find(|p| p.nome == "Bluetooth").map(|p| p.acao.clone());
        assert_eq!(b, Some(Acao::Bluetooth(false)));
    }
    #[test]
    fn a_mao_vence_por_um_instante() {
        assert_eq!(recente(Some((0.8, 1.0)), 1.2, 0.3), 0.8);
        assert_eq!(recente(Some((0.8, 1.0)), 2.0, 0.3), 0.3);
        assert_eq!(recente(None, 2.0, 0.3), 0.3);
    }
    /// Cada saída e cada programa aparece uma vez, sem som não sobra lista aberta, e o pé é sempre o último.
    #[test]
    fn os_blocos_do_painel() {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        (e.rapido.saidas, e.rapido.programas) = (true, true);
        let conta = |e: &Estado| {
            let l = blocos(e);
            assert!(matches!(l.last(), Some((Bloco::Pe, ..))) && l.iter().all(|b| b.1 > 0.0 && b.2 >= 0.0));
            let s: Vec<usize> = l.iter().filter_map(|b| if let Bloco::Saida(i) = b.0 { Some(i) } else { None }).collect();
            let c: Vec<usize> = l.iter().filter_map(|b| if let Bloco::Canal(i) = b.0 { Some(i) } else { None }).collect();
            let p: Vec<usize> = l.iter().filter_map(|b| if let Bloco::Pecas(i) = b.0 { Some(i) } else { None }).collect();
            assert_eq!(p, (0..pecas(e).len()).step_by(2).collect::<Vec<_>>());
            (s, c)
        };
        assert_eq!(conta(&e), ((0..e.saidas.len()).collect(), (0..e.canais.len()).collect()));
        e.canais.clear();
        assert!(blocos(&e).iter().any(|b| matches!(b.0, Bloco::SemCanais)));
        e.som = None;
        assert_eq!(conta(&e), (vec![], vec![]));
        assert!(!blocos(&e).iter().any(|b| matches!(b.0, Bloco::SemCanais | Bloco::Som | Bloco::Aparelho)));
    }
}
