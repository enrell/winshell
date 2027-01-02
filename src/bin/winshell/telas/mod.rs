//! O que aparece. Cada tela é uma função que recebe o quadro, o estado e o lugar dela: a mesma na barra de verdade e nos testes.
pub mod bandeja;
pub mod barra;
pub mod busca;
pub mod doca;
pub use winshell::ui::chapados;
pub mod iniciar;
pub mod listas;
pub mod previas;
pub mod rapido;
pub mod relogio;
pub mod uso;
pub mod visao;
use crate::{
    estado::{Estado, Icone, Painel},
    motor::{apps, correio::Novidade, sistema::Bateria, Entrada},
};
use std::collections::HashMap;
use winshell::ui::*;

pub use winshell::ui::painel::{CRESCE, VAO};

/// Tamanhos em que os ícones são pedidos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tam {
    Barra,
    /// Os do Dock, já no maior tamanho a que chegam.
    Doca,
    /// Os do lançador.
    Grade,
}
impl Tam {
    fn lado(self) -> f32 {
        match self {
            Tam::Barra => 38.0,
            Tam::Doca => 84.0,
            Tam::Grade => iniciar::ICONE,
        }
    }
}

/// O que dizer da bateria depois da porcentagem.
pub fn energia(b: Bateria) -> &'static str {
    match b {
        Bateria { carregando: true, .. } => t!(", charging"),
        Bateria { tomada: true, .. } => t!(", plugged in"),
        _ => "",
    }
}
/// A bateria em um quadrado `r`. Solta, ela mostra quanto tem; na tomada, um raio a atravessa, e a linha abre espaço para ele aparecer bem
/// em qualquer tema. O raio salta na hora em que o carregador é ligado.
pub fn pilha(q: &mut Quadro, r: Ret, b: Bateria, cor: Cor) {
    let v = q.liga(id("raio da bateria"), b.tomada, SALTO);
    let e = r.l / 24.0;
    if b.tomada {
        q.d.icone(ic::BATERIA_ABERTA, r, r.l, cor);
    } else {
        q.d.icone(ic::BATERIA, r, r.l, cor);
        // Vazia ou quase, ainda sobra um fio: uma bateria sem nada dentro parece um erro.
        q.d.ret(ret(r.x + 5.0 * e, r.y + 9.8 * e, (11.0 * b.carga as f32 / 100.0).max(1.2) * e, 4.4 * e), cor);
    }
    if v > 0.02 {
        q.d.forma(ic::RAIO, (24.0, 24.0), r.escalar(v), VERDE);
    }
}

/// O ícone de um programa. Os do Windows chegam de outra linha; até lá, fica o lugar dele.
pub fn icone_app(q: &mut Quadro, e: &mut Estado, a: &Entrada, r: Ret, tam: Tam) {
    if let Some(c) = chapados::do_programa(&a.chave) {
        chapados::desenhar(q.d, &q.t, &c, r);
        return;
    }
    let k = (a.abrir.clone(), tam as u8);
    match e.icones.get(&k) {
        Some(Icone::Pronto(i)) => {
            if q.d.imagem(i, r, Ajuste::Caber, 0.0, 1.0) {
                return;
            }
            e.icones.remove(&k);
            q.animar();
        }
        Some(Icone::Nenhum) => {
            q.d.caixa(r, q.t.raio(r.l * 0.25), Cor::hex(0x33333e));
            let l: String = a.nome.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
            q.d.texto(r, &l, &Estilo::novo(r.l * 0.5).negrito().centro(), BRANCO);
        }
        Some(Icone::Esperando) => {}
        None if e.amostra => {
            e.icones.insert(k, Icone::Nenhum);
            q.animar();
        }
        None => {
            e.icones.insert(k.clone(), Icone::Esperando);
            let escala = e.escala;
            let (c, lado) = (e.correio.clone(), (tam.lado() * escala).round() as i32);
            e.oficinas.leitura.fazer(move || {
                c.mandar(Novidade::Icone { px: apps::imagem(&k.0, lado), alvo: k.0, grande: k.1 });
            });
        }
    }
}
/// Um ícone da bandeja, 20 × 20 no meio de `r`.
pub fn icone_bandeja(q: &mut Quadro, e: &mut Estado, i: usize, r: Ret) {
    let Some((k, px)) = e.bandeja.icones.get(i).and_then(|i| Some(((i.dono, i.id), i.imagem.clone()?))) else { return };
    let r = r.centro(20.0, 20.0);
    if let Some((p, im)) = e.imagens_bandeja.get(&k) {
        if std::rc::Rc::ptr_eq(p, &px) && q.d.imagem(im, r, Ajuste::Caber, 0.0, 1.0) {
            return;
        }
    }
    if let Ok(im) = px.para_tela() {
        q.d.imagem(&im, r, Ajuste::Caber, 0.0, 1.0);
        // As de quem já saiu da bandeja vão embora quando chega outra.
        let icones = &e.bandeja.icones;
        e.imagens_bandeja.retain(|k, _| icones.iter().any(|i| (i.dono, i.id) == *k));
        e.imagens_bandeja.insert(k, (px, im));
    }
}

/// Contorno do foco. A base só o mostra depois de um Tab; aqui as setas também andam.
pub fn anel(q: &mut Quadro, r: Ret, raio: f32) {
    q.d.contorno(r, raio, q.t.texto, 2.0);
}
/// O Tab só chega ao que está à vista. Quem recebe o foco na rolagem `k` traz junto o que vem logo antes e logo depois. Chame com tudo já
/// desenhado; `y0` é o que `rolar` devolveu.
pub fn seguir_foco(q: &mut Quadro, e: &mut Estado, k: Id, r: Ret, y0: f32) {
    if e.foco_visto == q.foco() {
        return;
    }
    e.foco_visto = q.foco();
    if let Some(f) = q.lugar_do_foco().filter(|f| r.cruza(f).is_some()) {
        q.mostrar_na_rolagem(k, f.y - r.y + y0 - 80.0, f.a + 160.0);
    }
}
/// Linha de lista com realce suave.
pub fn realce(q: &mut Quadro, s: &Resposta, raio: f32) {
    let g = q.liga(id((s.id, "g")), s.sobre || s.segura, FIRME);
    let c = q.t.sobre;
    q.d.caixa(s.ret, raio, c.alfa(c.a * g));
    q.marca_foco(s, raio);
}

/// Seta que vira: 0 aponta para cima, 1 para baixo.
pub fn seta(d: &Desenho, r: Ret, tam: f32, c: Cor, vira: f32) {
    let e = tam / 24.0;
    let (x, y) = r.meio();
    let a = 3.5 * (1.0 - 2.0 * vira) * e;
    d.pontos(&[(x - 7.0 * e, y + a), (x, y - a), (x + 7.0 * e, y + a)], c, 2.2 * e);
}

// A roda -----------------------------------------------------------------------------------------------------------------
/// Quantos passos inteiros a roda completou. O touchpad manda frações, que se juntam em `resto`; virar o sentido recomeça a conta.
fn degraus(resto: &mut f32, v: f32) -> i32 {
    if *resto * v < 0.0 {
        *resto = 0.0;
    }
    *resto += v;
    // Doze vezes um décimo dão um fio menos que o esperado.
    let n = (*resto + 1e-3 * resto.signum()).trunc();
    *resto -= n;
    n as i32
}
/// Passos da roda sobre `r`, para o que anda de um em um. Positivo é para cima. `k` diz de quem é a fração que sobra.
pub fn passos(q: &mut Quadro, e: &mut Estado, k: Id, r: Ret) -> i32 {
    let Some(v) = q.roda(r) else { return 0 };
    if e.roda.0 != k {
        e.roda = (k, 0.0);
    }
    degraus(&mut e.roda.1, v)
}

// Lugares ----------------------------------------------------------------------------------------------------------------
/// Tamanho pedido por um painel, já cabendo no monitor.
pub fn tamanho(q: &mut Quadro, e: &mut Estado, p: &Painel) -> (f32, f32) {
    let (l, a) = match p {
        Painel::Iniciar => iniciar::tamanho(e),
        Painel::Rapido => (368.0, rapido::altura(e)),
        Painel::Relogio => relogio::tamanho(e),
        Painel::Uso => (uso::LARGURA, uso::ALTURA),
        Painel::Bandeja => bandeja::tamanho(q, e),
        Painel::Excesso => listas::tamanho_excesso(e),
        Painel::Programa(c) => listas::tamanho_programa(q, e, c),
        Painel::Barra => listas::tamanho_barra(e),
        Painel::Sistema => listas::tamanho_sistema(e),
    };
    // O que nasce do Dock acaba em cima dele, não no pé da tela.
    let pe = if matches!(p, Painel::Programa(_)) && e.de_baixo { doca::acima(e, false) } else { e.monitor.1 - VAO - 12.0 };
    (l.min(e.monitor.0 - 16.0), a.min(pe - e.dock.a - VAO))
}
/// A peça de onde o painel sai.
pub fn ancora(p: &Painel) -> &str {
    match p {
        Painel::Iniciar | Painel::Sistema => "#iniciar",
        Painel::Rapido => "#estado",
        Painel::Relogio => "#relogio",
        Painel::Uso => "#uso",
        Painel::Bandeja => "#bandeja",
        Painel::Excesso => "#mais",
        Painel::Programa(c) => c,
        Painel::Barra => "#direito",
    }
}
/// As âncoras deste quadro no lugar das de antes. As de `ficam` continuam mesmo sem a peça: um painel aberto não sai do lugar porque o
/// programa dele fechou ou porque outra janela foi para a frente.
pub fn trocar_ancoras(antes: &mut HashMap<String, Ret>, mut novas: HashMap<String, Ret>, ficam: &[&str]) {
    for k in ficam {
        if let (Some(r), false) = (antes.get(*k), novas.contains_key(*k)) {
            novas.insert(k.to_string(), *r);
        }
    }
    *antes = novas;
}
/// Onde o painel fica no monitor: logo abaixo da barra, na direção de quem o abriu. O lançador fica no meio da tela.
pub fn lugar(e: &Estado, p: &Painel, (l, a): (f32, f32)) -> Ret {
    let y = e.dock.a + VAO;
    let r = match p {
        Painel::Iniciar => ret((e.monitor.0 - l) / 2.0, (e.monitor.1 * 0.2).max(y).min(e.monitor.1 - iniciar::MAIOR - 12.0).max(y), l, a),
        Painel::Programa(c) if e.de_baixo => {
            let x = e.ancoras_doca.get(c).map_or(e.monitor.0 / 2.0, |r| r.meio().0);
            ret(x - l / 2.0, doca::acima(e, false) - a, l, a)
        }
        _ => ret(e.ancoras.get(ancora(p)).map_or(e.monitor.0 - l / 2.0, |r| r.meio().0) - l / 2.0, y, l, a),
    };
    r.prender(&ret(VAO, 0.0, e.monitor.0 - 2.0 * VAO, e.monitor.1))
}
/// A janela do painel no monitor. Ela já nasce com a altura que ele pode vir a ter: esticar a janela no meio do movimento piscaria.
pub fn janela(e: &Estado, p: &Painel, r: Ret) -> Ret {
    if e.de_baixo {
        let y = e.dock.a + VAO;
        return ret(r.x, y, r.l, r.base() - y);
    }
    let cabe = e.monitor.1 - r.y - 8.0;
    let a = match p {
        Painel::Iniciar => iniciar::MAIOR,
        Painel::Relogio => 450.0,
        _ => cabe,
    };
    ret(r.x, r.y, r.l, a.max(r.a).min(cabe))
}
/// Desenha o painel aberto em `r`, crescendo a partir da barra. Devolve a área que ele ocupa, ou `None` quando acabou de sumir.
pub fn painel_aberto(q: &mut Quadro, e: &mut Estado, r: Ret) -> Option<Ret> {
    let p = e.painel.clone()?;
    // Indo embora ele ainda está à vista, mas já não responde: o segundo clique de um clique duplo abriria o programa de novo.
    if e.fechando {
        q.consumir();
    }
    match q.evento() {
        Some(Evento::Tecla { .. }) => e.por_teclas = true,
        Some(Evento::Aperta { .. }) => e.por_teclas = false,
        _ => {}
    }
    let (chave, fechando, corta) = (id(("painel", std::mem::discriminant(&p))), e.fechando, e.iniciar.confirmar.is_some());
    let area = painel::crescer_de(q, chave, r, fechando, corta, e.de_baixo, |q, r| match &p {
        Painel::Iniciar => iniciar::desenhar(q, e, r),
        Painel::Rapido => rapido::desenhar(q, e, r),
        Painel::Relogio => relogio::desenhar(q, e, r),
        Painel::Uso => uso::desenhar(q, e, r),
        Painel::Bandeja => bandeja::desenhar(q, e, r),
        Painel::Excesso => listas::excesso(q, e, r),
        Painel::Programa(c) => listas::programa(q, e, r, c),
        Painel::Barra => listas::barra(q, e, r),
        Painel::Sistema => listas::sistema(q, e, r),
    });
    if area.is_none() {
        e.soltar_painel();
        q.animar();
        return None;
    }
    if !q.em_modal() && q.tecla_crua(Tecla::ESC, Mods::NADA) {
        e.fechar_painel();
        e.agir(crate::acao::Acao::Devolver);
    }
    area
}

#[cfg(test)]
mod testes {
    use super::*;
    fn anda(v: &[f32]) -> Vec<i32> {
        let mut resto = 0.0;
        v.iter().map(|v| degraus(&mut resto, *v)).collect()
    }
    #[test]
    fn a_roda_junta_as_fracoes() {
        assert_eq!(anda(&[0.1; 12]).iter().sum::<i32>(), 1);
        assert_eq!(anda(&[0.1; 40]).iter().sum::<i32>(), 4, "a conta não escorrega");
        // O mouse comum: um passo por aviso, e mais quando a roda voa.
        assert_eq!(anda(&[-1.0, -1.0, 1.0, 3.0, 2.5, 0.5]), [-1, -1, 1, 3, 2, 1]);
        // Virar o sentido não gasta o que sobrou do outro.
        assert_eq!(anda(&[0.9, -0.2, -0.7, -0.1]), [0, 0, 0, -1]);
        assert_eq!(anda(&[0.0, 0.4, 0.0, 0.6]), [0, 0, 0, 1]);
    }
}
