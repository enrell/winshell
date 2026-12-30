//! A faixa que aparece no pé da tela enquanto você fala: o microfone, o que já se entendeu e a língua.
use crate::estado::{Estado, Fase};
use winshell::{
    ui::{painel, *},
    voz::nome_da_lingua,
};

pub const LARGURA: f32 = 680.0;
pub const ALTURA: f32 = 60.0;
/// O espaço da janela em volta da faixa, para ela nascer de baixo e o anel do microfone ter onde crescer.
pub const FOLGA: f32 = 16.0;
const TEXTO: Estilo = Estilo::novo(17.0).meio();
const LINGUA: Estilo = Estilo::novo(13.0).forte();

/// O fim do texto que cabe em `l`, sem cortar palavra: o que interessa é o que você acabou de dizer.
pub fn cauda(t: &str, l: f32, mede: impl Fn(&str) -> f32) -> String {
    if mede(t) <= l {
        return t.into();
    }
    let inicios: Vec<usize> = t.char_indices().filter(|(i, c)| c.is_whitespace() && *i > 0).map(|(i, c)| i + c.len_utf8()).collect();
    let com = |i: usize| format!("… {}", &t[i..]);
    // Do começo mais à esquerda para o fim, o primeiro que couber. A largura só diminui: dá para buscar pela metade.
    let i = inicios.partition_point(|i| mede(&com(*i)) > l);
    match inicios.get(i) {
        Some(i) => com(*i),
        // Uma palavra só, maior que a faixa, ou escrita sem espaços: vale o fim dela.
        None => {
            let v: Vec<usize> = t.char_indices().map(|x| x.0).collect();
            let i = v.partition_point(|i| mede(&format!("…{}", &t[*i..])) > l);
            v.get(i).map_or_else(String::new, |i| format!("…{}", &t[*i..]))
        }
    }
}

/// Desenha em `r`. Devolve a área ocupada, ou `None` quando acabou de sumir.
pub fn faixa(q: &mut Quadro, e: &Estado, r: Ret) -> Option<Ret> {
    let t = q.t;
    let recado = match &e.fase {
        Fase::Recado(t) => Some(t.as_str()),
        _ => None,
    };
    let lingua = e.lingua.as_deref().filter(|_| recado.is_none()).map(nome_da_lingua).unwrap_or_default();
    let fim = if lingua.is_empty() { 24.0 } else { q.d.largura(&lingua, &LINGUA) + 42.0 };
    let cabe = r.l - 72.0 - fim;
    // Quem não está segurando nada precisa saber como acaba.
    let ouvindo = match e.solto.as_ref().filter(|t| !t.is_empty()) {
        Some(t) => tf!("Listening. {t} again to write, Esc to throw away", t),
        None => t!("Listening…").into(),
    };
    let (dito, cor) = match (recado, e.texto.is_empty()) {
        (Some(t), _) => (t, q.t.texto),
        (None, true) if e.fase == Fase::Escrevendo => (t!("Writing…"), t.fraco),
        (None, true) => (ouvindo.as_str(), t.fraco),
        (None, false) => (e.texto.as_str(), t.texto),
    };
    let mostra = cauda(dito, cabe, |t| q.d.largura(t, &TEXTO));
    let largo = (72.0 + q.d.largura(&mostra, &TEXTO) + fim + 2.0).clamp(190.0, r.l);
    // Cresce junto com o texto e não encolhe no meio de uma frase, quando a prévia troca uma palavra por outra menor.
    let chave = id("largura da faixa");
    let l = q.mola_de(chave, 190.0, largo, FIRME).clamp(190.0, r.l);
    let f = ret(r.x + (r.l - l) / 2.0, r.y, l, r.a);
    painel::crescer_de(q, id("faixa"), f, e.fechando, false, true, |q, f| {
        // Leitores de tela leem o que aparece.
        q.tocar(id("dito"), f, Papel::Area, dito);
        let c = (f.x + 34.0, f.meio().1);
        let ouvindo = e.fase == Fase::Ouvindo;
        let n = q.mola(id("nivel"), if ouvindo { e.nivel } else { 0.0 }, SALTO).clamp(0.0, 1.2);
        let cheio = q.liga(id("ouvindo"), ouvindo, FIRME).clamp(0.0, 1.0);
        q.d.circulo(c, 18.0 + 9.0 * n, t.destaque.alfa(0.30 * cheio));
        q.d.circulo(c, 18.0, t.campo.misturar(t.destaque, cheio));
        let icone = match e.fase {
            Fase::Recado(_) => ic::INFO,
            Fase::Escrevendo => ic::EDITAR,
            _ => ic::MICROFONE,
        };
        q.d.icone(icone, ret(c.0 - 18.0, c.1 - 18.0, 36.0, 36.0), 20.0, t.texto.misturar(t.no_destaque, cheio));
        q.d.texto(ret(f.x + 66.0, f.y, f.l - 66.0 - fim + 6.0, f.a), &mostra, &TEXTO, cor);
        if !lingua.is_empty() {
            q.d.texto(ret(f.direita() - fim, f.y, fim - 22.0, f.a), &lingua, &LINGUA.direita(), t.fraco);
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn mede(t: &str) -> f32 {
        t.chars().count() as f32
    }
    #[test]
    fn mostra_o_fim() {
        assert_eq!(cauda("olá mundo", 20.0, mede), "olá mundo");
        assert_eq!(cauda("uma frase bem comprida mesmo", 16.0, mede), "… comprida mesmo");
        assert_eq!(cauda("inconstitucionalissimamente", 6.0, mede), "…mente");
        assert_eq!(cauda("", 6.0, mede), "");
        for l in 1..30 {
            assert!(mede(&cauda("ação e reação são coisas diferentes", l as f32, mede)) <= l as f32, "{l}");
        }
    }
}
