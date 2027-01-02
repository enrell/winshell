//! Ícones que não ficam na barra, e a escolha de quais ficam.
use super::{barra::clique_bandeja, icone_bandeja, realce};
use crate::estado::Estado;
use winshell::ui::*;

const CELA: f32 = 44.0;
const COLUNAS: usize = 6;
const LARGURA: f32 = CELA * COLUNAS as f32 + 24.0;
fn todos(e: &Estado) -> Vec<usize> {
    let (mut a, b) = e.icones_da_bandeja();
    a.extend(b);
    a.sort_unstable();
    a
}
pub fn tamanho(_: &Quadro, e: &Estado) -> (f32, f32) {
    let n = if e.escolhendo { todos(e).len() as f32 * 44.0 } else { (e.icones_da_bandeja().1.len().div_ceil(COLUNAS) as f32 * CELA).max(CELA) };
    (if e.escolhendo { 340.0 } else { LARGURA }, 52.0 + n + 12.0)
}
fn nome(e: &Estado, i: usize) -> String {
    let x = &e.bandeja.icones[i];
    let linha = x.dica.lines().next().unwrap_or("").trim();
    if !linha.is_empty() {
        return linha.into();
    }
    x.chave
        .split('|')
        .next()
        .and_then(|c| c.rsplit('\\').next())
        .map(|c| c.trim_end_matches(".exe").to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| t!("Unnamed icon").into())
}

pub fn desenhar(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let t = q.t;
    let mut d = r.recuar_xy(12.0, 0.0);
    let mut cab = d.topo(52.0);
    let l = cab.dir(36.0).centro(36.0, 36.0);
    if q.botao_icone(
        id("escolher"),
        l,
        if e.escolhendo { ic::CERTO } else { ic::EDITAR },
        if e.escolhendo { t!("Done") } else { t!("Choose which stay on the bar") },
        e.escolhendo,
    )
    .clicou
    {
        e.escolhendo = !e.escolhendo;
    }
    q.d.texto(cab.recuar_xy(4.0, 0.0), if e.escolhendo { t!("Shown on the bar") } else { t!("Hidden icons") }, &Estilo::novo(14.0).forte(), t.texto);
    d.baixo(12.0);
    if e.escolhendo {
        let l = todos(e);
        let k = id("bandeja lista");
        let y0 = q.rolar(k, d, l.len() as f32 * 44.0);
        q.recortar(d);
        for (n, i) in l.into_iter().enumerate() {
            let c = ret(d.x, d.y - y0 + n as f32 * 44.0, d.l, 44.0);
            if c.base() < d.y || c.y > d.base() {
                continue;
            }
            let nome = nome(e, i);
            icone_bandeja(q, e, i, ret(c.x + 4.0, c.y, 24.0, c.a));
            q.d.texto(ret(c.x + 38.0, c.y, c.l - 104.0, c.a), &nome, &Estilo::novo(13.5), t.texto);
            let (chave, sim) = {
                let x = &e.bandeja.icones[i];
                (x.chave.clone(), e.na_barra(x))
            };
            if q.chave(id(("na barra", &chave, i)), ret(c.x, c.y, c.l - 4.0, c.a), &nome, sim) {
                e.por_na_barra(&chave, !sim);
            }
        }
        q.soltar();
        super::seguir_foco(q, e, k, d, y0);
        q.barra_rolagem(k, d);
        return;
    }
    let l = e.icones_da_bandeja().1;
    if l.is_empty() {
        q.d.texto(d, t!("They're all on the bar"), &Estilo::novo(13.0).centro(), t.fraco);
        return;
    }
    for (n, i) in l.into_iter().enumerate() {
        let c = ret(d.x + (n % COLUNAS) as f32 * CELA, d.y + (n / COLUNAS) as f32 * CELA, CELA, CELA);
        let k = {
            let x = &e.bandeja.icones[i];
            (x.dono, x.id)
        };
        let dica = nome(e, i);
        let s = q.tocar(id(("oculto", k)), c, Papel::Botao, &dica);
        realce(q, &s, t.raio(10.0));
        let v = q.mola(
            id((s.id, "e")),
            if s.segura {
                0.86
            } else if s.sobre {
                1.15
            } else {
                1.0
            },
            SALTO,
        );
        q.d.transformar(c.meio(), v, 0.0, (0.0, 0.0));
        icone_bandeja(q, e, i, c);
        q.d.fim_transformar();
        clique_bandeja(e, k, &s);
        q.dica(&s, &dica);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    /// O que se lê em cada ícone: a dica dele; sem ela, o programa; sem nada, uma frase nossa.
    #[test]
    fn todo_icone_tem_nome() {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        for (dica, chave, diz) in [
            ("Volume: 38%\nSpeakers", r"c:\x\som.exe|1", "Volume: 38%"),
            ("  Espaços  ", "", "Espaços"),
            ("\n", r"c:\programas\meu programa\nuvem.exe|{guid}", "nuvem"),
            ("", "nuvem.exe|7", "nuvem"),
            ("", r"c:\pasta\|7", "Ícone sem nome"),
            ("", "|", "Ícone sem nome"),
            ("", "", "Ícone sem nome"),
        ] {
            (e.bandeja.icones[0].dica, e.bandeja.icones[0].chave) = (dica.into(), chave.into());
            assert_eq!(nome(&e, 0), diz, "{dica:?} {chave:?}");
        }
    }
}
