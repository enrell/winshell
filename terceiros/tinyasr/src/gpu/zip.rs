//! Encoder Zipformer2 na placa integrada da Intel (`zip.cl`): a passada completa de `Model::encode_full`, com os
//! mesmos pesos. Fica dentro de `model` para ler as camadas já carregadas.

use super::*;
use crate::gpu::cl::{Arg::*, Buf, Fila, Kernel, Placa, Programa};

type Rs<T> = Result<T, String>;

/// Linhas (50 por segundo) que cabem de uma vez: o maior trecho que uma transcrição manda, e a folga dos blocos. Passar disto deixaria a
/// placa de fora, como se tivesse travado.
const TMAX: usize = linhas(Fbank::num_frames(crate::file::LONGEST)).next_multiple_of(256);
/// As linhas que saem da frente para `t` quadros de características (100 por segundo): duas convoluções de 3, a segunda de dois em dois.
const fn linhas(t: usize) -> usize {
    (t - 5) / 2 - 1
}
/// Opções dos kernels: entram na chave da cópia compilada.
const OPCOES: &str = "-cl-std=CL3.0 -cl-mad-enable -cl-fast-relaxed-math";
const FONTE: &str = include_str!("zip.cl");

fn meia(v: f32) -> u16 {
    let b = v.to_bits();
    let (s, a) = ((b >> 16) as u16 & 0x8000, b & 0x7fff_ffff);
    if a >= 0x4780_0000 {
        return s | 0x7bff; // satura no maior half
    }
    if a < 0x3880_0000 {
        // subnormal: arredonda em passos de 2^-24
        return s | (f32::from_bits(a) * 16_777_216.0).round_ties_even() as u16;
    }
    let m = a - 0x3800_0000;
    let r = (m >> 13) as u16;
    let resto = m & 0x1fff;
    s | (r + (resto > 0x1000 || (resto == 0x1000 && r & 1 == 1)) as u16)
}

fn meias(v: &[f32]) -> Vec<u16> {
    v.iter().map(|&x| meia(x)).collect()
}

/// Lugar de um trecho dentro do buffer de pesos.
type Pos = (usize, usize);

/// Junta todos os pesos num buffer só, com cada parte alinhada.
#[derive(Default)]
struct Mala {
    b: Vec<u8>,
}
impl Mala {
    fn por<T: Copy>(&mut self, v: &[T]) -> Pos {
        self.b.resize(self.b.len().next_multiple_of(128), 0);
        let ini = self.b.len();
        // SAFETY: T é u8, u16, u32 ou f32: sem espaços vazios, qualquer leitura por bytes vale
        self.b.extend_from_slice(unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), size_of_val(v)) });
        (ini, size_of_val(v))
    }
    fn meias(&mut self, v: &[f32]) -> Pos {
        self.por(&meias(v))
    }
    fn vies(&mut self, l: &Linear) -> Pos {
        let mut b = l.b.clone().unwrap_or_else(|| vec![0.0; l.n()]);
        b.resize(b.len().next_multiple_of(16), 0.0);
        self.meias(&b)
    }

    /// Pesos int4 em grupos de 64: painel de 16 saídas, blocos de 8 k com 16 x 4 bytes.
    fn lin4(&mut self, l: &Linear) -> Rs<P4> {
        let Weight::Int(q) = &l.w else { return Err("pesos em formato inesperado (int4)".into()) };
        let (n, k) = (q.n, q.k);
        if !q.int4() || q.grupo() != 64 || k % 64 != 0 || n % 16 != 0 {
            return Err(format!("camada {n} x {k} em formato inesperado"));
        }
        let mut w = vec![0u8; n * k / 2];
        let mut s = vec![0u16; n * k / 64];
        for j in 0..n {
            let (p, c) = (j / 16, j % 16);
            let base = p * 8 * k;
            for i in 0..k {
                let v = q.bruto(j, i).0 as u8 >> 4; // o nibble
                let at = base + (i / 8) * 64 + c * 4 + i % 4;
                w[at] |= if i % 8 < 4 { v } else { v << 4 };
            }
            for g in 0..k / 64 {
                s[(p * (k / 64) + g) * 16 + c] = meia(q.bruto(j, g * 64).1 * 16.0);
            }
        }
        Ok(P4 { w: self.por(&w), s: self.por(&s), b: self.vies(l), n, k })
    }

    /// Pesos int8 com uma escala por saída: painel de 16 saídas, 16 x 4 bytes por 4 k.
    fn lin8(&mut self, l: &Linear) -> Rs<P4> {
        let Weight::Int(q) = &l.w else { return Err("pesos em formato inesperado (int8)".into()) };
        let (n, k) = (q.n, q.k);
        if q.int4() || q.grupo() != k || k % 64 != 0 || n % 16 != 0 {
            return Err(format!("camada int8 {n} x {k} em formato inesperado"));
        }
        let mut w = vec![0u8; n * k];
        let mut s = vec![0u16; n];
        for j in 0..n {
            for i in 0..k {
                w[(j / 16) * 16 * k + (i / 4) * 64 + (j % 16) * 4 + i % 4] = q.bruto(j, i).0 as u8;
            }
            s[j] = meia(q.bruto(j, 0).1);
        }
        Ok(P4 { w: self.por(&w), s: self.por(&s), b: self.vies(l), n, k })
    }

    /// Pesos half: painel de 16 saídas, k x 16.
    fn linf(&mut self, l: &Linear, k: usize) -> PF {
        let n = l.n();
        let mut w = vec![0u16; n.next_multiple_of(16) * k];
        for j in 0..n {
            for i in 0..k {
                w[((j / 16) * k + i) * 16 + j % 16] = meia(l.peso(j, i));
            }
        }
        PF { w: self.por(&w), b: self.vies(l), n, k }
    }
}

struct P4 {
    w: Pos,
    s: Pos,
    b: Pos,
    n: usize,
    k: usize,
}
struct PF {
    w: Pos,
    b: Pos,
    n: usize,
    k: usize,
}
struct L4 {
    w: Buf,
    s: Buf,
    b: Buf,
    n: usize,
}
struct LF {
    w: Buf,
    b: Buf,
}

struct PConv {
    entra: P4,
    sai: P4,
    p: [Pos; 5], // wc, wk, bs, bk, esc
    k: usize,
}
struct GConv {
    entra: L4,
    sai: L4,
    p: [Buf; 5],
    k: usize,
}

struct PCamada {
    att: P4,
    pos: Pos,
    ff: [(P4, P4); 3],
    nl: (P4, PF),
    sa: [(P4, PF); 2],
    cv: [PConv; 2],
    nb: Pos,
    ns: f32,
    fim: Pos,
    meio: Pos,
}
struct GCamada {
    att: L4,
    pos: Buf,
    ff: [(L4, L4); 3],
    nl: (L4, LF),
    sa: [(L4, LF); 2],
    cv: [GConv; 2],
    nb: Buf,
    ns: f32,
    fim: Buf,
    meio: Buf,
}

struct GPilha {
    d: usize,
    ds: usize,
    heads: usize,
    hid: usize,
    np: usize, // posições relativas na tabela; o zero fica em pc
    pc: usize,
    camadas: Vec<GCamada>,
    junta: Option<(Buf, Buf)>, // pesos da redução, mistura na volta
}

struct Kernels {
    att_entra: Kernel,
    att: Kernel,
    ff: Kernel,
    ff_desvio: Kernel,
    ff_norma: Kernel,
    nl_entra: Kernel,
    nl_sai: Kernel,
    lin: Kernel,
    sa_sai: Kernel,
    cv_entra: Kernel,
    cv_sai: Kernel,
    desce: Kernel,
    sobe: Kernel,
    junta: Kernel,
    conv0: Kernel,
    conv1: Kernel,
    conv2: Kernel,
    convnext: Kernel,
    frente_sai: Kernel,
}

/// Buffers de trabalho para até `t` linhas a 50 por segundo.
struct Obra {
    t: usize,
    feats: Buf,
    c0: Buf,
    c1: Buf,
    c2: Buf,
    z: Buf,
    y: Buf,
    kt: Buf,
    w: Buf,
    g: Buf,
    v: Buf,
    xs: Buf,
    z2: Buf,
    a: Vec<Buf>, // por pilha: a entrada das camadas
    b: Vec<Buf>, // e a cópia de trabalho
    o: Vec<Option<Buf>>, // saída da pilha a 50 por segundo (None: é a própria `a`)
    enc: Buf,
}

pub struct EncoderGpu {
    pub placa: String,
    k: Kernels,
    c0: LF,
    c1: LF,
    c2: LF,
    dw: Buf,
    db: Buf,
    pw1: L4,
    pw2: L4,
    out: LF,
    nb: Buf,
    ns: f32,
    linguas: Vec<Buf>,
    pilhas: Vec<GPilha>,
    out_down: (Buf, usize),
    fontes: Vec<(usize, usize, usize)>, // (pilha, canal inicial, canal final) da saída
    enc_dim: usize,
    obra: std::cell::RefCell<Option<Obra>>,
    _pesos: Buf,
    _programa: Programa,
    pub bytes: usize,
    pub f: Fila,
}

// SAFETY: os objetos do OpenCL podem trocar de linha de execução; o uso é de uma por vez (`Model::placa` é um Mutex).
unsafe impl Send for EncoderGpu {}

/// Quantos subgrupos por grupo de trabalho, para `grupos` grupos com `slm` bytes de memória local cada um: o que dá o menor tempo num modelo simples. `etapas`: (painéis, trabalho por painel), separadas por barreiras.
fn subgrupos(grupos: usize, slm: usize, etapas: &[(usize, usize)]) -> usize {
    const EUS: f64 = 32.0; // execução de uma placa típica; a escolha muda pouco com isso
    const SOZINHA: f64 = 0.25; // quanto uma linha de execução, sozinha, ocupa a sua unidade
    let tempo = |s: usize| {
        // por metade da placa: 112 linhas de execução e 128 KB de memória local
        let juntos = 2.0 * (112 / s).min((128 << 10) / slm.max(1)).max(1) as f64;
        let caminho = etapas.iter().map(|&(np, w)| np.div_ceil(s) * w).sum::<usize>() as f64;
        let ativos = (grupos as f64).min(juntos) * s as f64 / EUS;
        (grupos as f64 / juntos).max(1.0) * caminho * (ativos * SOZINHA).max(1.0)
    };
    (4..=32).rev().min_by(|&a, &b| tempo(a).total_cmp(&tempo(b))).unwrap()
}

impl EncoderGpu {
    /// Leva o encoder de `m` para a placa. `cache`: pasta onde guardar os kernels compilados.
    pub fn novo(m: &Model, placa: &Placa, cache: Option<&std::path::Path>, medir: bool) -> Rs<EncoderGpu> {
        for e in ["cl_khr_fp16", "cl_intel_subgroups_short", "cl_intel_subgroups_char", "cl_khr_integer_dot_product"] {
            if !placa.extensoes.split(' ').any(|x| x == e) {
                return Err(format!("{} não tem {e}", placa.nome));
            }
        }
        let emb = m.embed.as_ref().ok_or("este modelo não é Zipformer2")?;
        let f = Fila::nova(placa, medir)?;
        let programa = preparar(&f, placa, cache)?;

        let mut p = Mala::default();
        let d0 = m.stacks[0].dim;
        let (c0, c1, c2) = (p.linf(&emb.c0, 9), p.linf(&emb.c1, 72), p.linf(&emb.c2, 288));
        let (dw, db) = (p.meias(&emb.dw_w), p.meias(&emb.dw_b));
        let (pw1, pw2) = (p.lin8(&emb.pw1)?, p.lin8(&emb.pw2)?);
        let out = p.linf(&emb.out, FW * C3);
        let nb = p.meias(&emb.norm.bias);
        let linguas: Vec<Pos> = m.lang_vec.iter().map(|v| p.meias(v)).collect();
        let down: Pos = p.por(&m.out_down);
        let mut pilhas = Vec::new();
        for st in &m.stacks {
            let d = st.dim;
            let l0 = &st.layers[0];
            let (heads, qd, pd) = (l0.attn.heads, l0.attn.qd, l0.attn.pd);
            if qd != 32 || pd != 4 || l0.sa1.inp.n() != heads * 12 || l0.sa2.inp.n() != heads * 12 || d % 64 != 0 {
                return Err("camadas com medidas que este motor não conhece".into());
            }
            // codificação das posições relativas -pc ..= pc, igual para todas as camadas da pilha
            // (pc par e np múltiplo de 16: as leituras em bloco pedem 4 bytes de alinhamento)
            let pc = TMAX / st.ds + 32;
            let np = (2 * pc + 1).next_multiple_of(16);
            let mut pe = vec![0.0; np * m.pos_dim];
            for (i, r) in pe.chunks_exact_mut(m.pos_dim).enumerate() {
                rel_pe((i as f32 - pc as f32).min(pc as f32), m.pos_dim, r);
            }
            let mut cs = Vec::new();
            for l in &st.layers {
                let y = l.attn.pos.apply(&pe, np); // np x heads * 4
                let mut pos = vec![0.0; heads * np * 4];
                for i in 0..np {
                    for h in 0..heads {
                        for c in 0..4 {
                            pos[(h * 4 + c) * np + i] = y[(i * heads + h) * 4 + c];
                        }
                    }
                }
                let mut ff = |x: &FeedForward| -> Rs<(P4, P4)> { Ok((p.lin4(&x.inp)?, p.lin4(&x.out)?)) };
                let ff = [ff(&l.ff1)?, ff(&l.ff2)?, ff(&l.ff3)?];
                let mut sa = |x: &SelfAttn| -> Rs<(P4, PF)> { Ok((p.lin4(&x.inp)?, p.linf(&x.out, heads * 12))) };
                let sa = [sa(&l.sa1)?, sa(&l.sa2)?];
                let mut cv = |c: &Conv| -> Rs<PConv> {
                    let mut wc = c.chunk_w.clone();
                    wc.iter_mut().zip(&c.causal_w).for_each(|(a, b)| *a += b);
                    let mut wk = c.chunk_w.clone();
                    for w in [&mut wc, &mut wk] {
                        w.resize(c.kernel.next_multiple_of(8) * c.dim, 0.0);
                    }
                    let bs: Vec<f32> = c.chunk_b.iter().zip(&c.causal_b).map(|(a, b)| a + b).collect();
                    Ok(PConv {
                        entra: p.lin4(&c.inp)?,
                        sai: p.lin4(&c.out)?,
                        k: c.kernel,
                        p: [p.meias(&wc), p.meias(&wk), p.meias(&bs), p.meias(&c.chunk_b), p.meias(&c.scale)],
                    })
                };
                let cv = [cv(&l.conv1)?, cv(&l.conv2)?];
                cs.push(PCamada {
                    att: p.lin4(&l.attn.in_proj)?,
                    pos: p.meias(&pos),
                    ff,
                    nl: (p.lin4(&l.nonlin.inp)?, p.linf(&l.nonlin.out, l.nonlin.hid)),
                    sa,
                    cv,
                    nb: p.meias(&l.norm.bias),
                    ns: l.norm.scale,
                    fim: p.meias(&l.bypass),
                    meio: p.meias(&l.bypass_mid),
                });
            }
            let junta = (st.ds > 1).then(|| (p.por(&st.down), p.meias(&st.combine)));
            pilhas.push((d, st.ds, heads, l0.nonlin.hid, np, pc, cs, junta));
        }

        let pesos = f.buf_com(&p.b)?;
        let bytes = p.b.len();
        drop(p);
        let sb = |x: Pos| pesos.parte(x.0, x.1);
        let l4 = |x: P4| -> Rs<L4> { Ok(L4 { w: sb(x.w)?, s: sb(x.s)?, b: sb(x.b)?, n: x.n }) };
        let lf = |x: PF| -> Rs<LF> { Ok(LF { w: sb(x.w)?, b: sb(x.b)? }) };
        let par = |x: (P4, P4)| -> Rs<(L4, L4)> { Ok((l4(x.0)?, l4(x.1)?)) };
        let paf = |x: (P4, PF)| -> Rs<(L4, LF)> { Ok((l4(x.0)?, lf(x.1)?)) };
        let cvs = |x: PConv| -> Rs<GConv> {
            let [a, b, c, d, e] = x.p;
            Ok(GConv { k: x.k, entra: l4(x.entra)?, sai: l4(x.sai)?, p: [sb(a)?, sb(b)?, sb(c)?, sb(d)?, sb(e)?] })
        };
        let mut gp = Vec::new();
        for (d, ds, heads, hid, np, pc, cs, junta) in pilhas {
            let mut camadas = Vec::new();
            for c in cs {
                let ([f1, f2, f3], [s1, s2], [v1, v2]) = (c.ff, c.sa, c.cv);
                camadas.push(GCamada {
                    att: l4(c.att)?,
                    pos: sb(c.pos)?,
                    ff: [par(f1)?, par(f2)?, par(f3)?],
                    nl: paf(c.nl)?,
                    sa: [paf(s1)?, paf(s2)?],
                    cv: [cvs(v1)?, cvs(v2)?],
                    nb: sb(c.nb)?,
                    ns: c.ns,
                    fim: sb(c.fim)?,
                    meio: sb(c.meio)?,
                });
            }
            let junta = match junta {
                Some((a, b)) => Some((sb(a)?, sb(b)?)),
                None => None,
            };
            gp.push(GPilha { d, ds, heads, hid, np, pc, camadas, junta });
        }
        if gp[0].ds != 1 || gp[1..].iter().any(|p| p.ds == 1) || gp[0].d != d0 {
            return Err("pilhas numa ordem que este motor não conhece".into());
        }

        // a saída: a última pilha, depois os canais a mais das pilhas anteriores, mais largas (como em `Model::encode`)
        let u = gp.len() - 1;
        let (mut fontes, mut enc_dim) = (vec![(u, 0, gp[u].d)], gp[u].d);
        for i in (0..u).rev() {
            if gp[i].d > enc_dim {
                fontes.push((i, enc_dim, gp[i].d));
                enc_dim = gp[i].d;
            }
        }

        let kn = |n: &str| programa.kernel(n);
        let k = Kernels {
            att_entra: kn("att_entra")?,
            att: kn("att")?,
            ff: kn("ff")?,
            ff_desvio: kn("ff_desvio")?,
            ff_norma: kn("ff_norma")?,
            nl_entra: kn("nl_entra")?,
            nl_sai: kn("nl_sai")?,
            lin: kn("lin")?,
            sa_sai: kn("sa_sai")?,
            cv_entra: kn("cv_entra")?,
            cv_sai: kn("cv_sai")?,
            desce: kn("desce")?,
            sobe: kn("sobe")?,
            junta: kn("junta")?,
            conv0: kn("conv0")?,
            conv1: kn("conv1")?,
            conv2: kn("conv2")?,
            convnext: kn("convnext")?,
            frente_sai: kn("frente_sai")?,
        };
        Ok(EncoderGpu {
            placa: placa.nome.clone(),
            k,
            c0: lf(c0)?,
            c1: lf(c1)?,
            c2: lf(c2)?,
            dw: sb(dw)?,
            db: sb(db)?,
            pw1: l4(pw1)?,
            pw2: l4(pw2)?,
            out: lf(out)?,
            nb: sb(nb)?,
            ns: emb.norm.scale,
            linguas: linguas.into_iter().map(sb).collect::<Rs<_>>()?,
            pilhas: gp,
            out_down: (sb(down)?, m.out_down.len()),
            fontes,
            enc_dim,
            obra: Default::default(),
            _pesos: pesos,
            _programa: programa,
            bytes,
            f,
        })
    }

    fn obra(&self, t: usize) -> Rs<Obra> {
        // linhas com folga: as sobras de blocos de 16 e de 8
        let t = t.next_multiple_of(128);
        let l = t + 32;
        let f = &self.f;
        // tudo começa zerado: as sobras precisam ser números, e as 3 linhas antes do ConvNeXt são zero mesmo
        let h = |n: usize| -> Rs<Buf> {
            let b = f.buf(n * 2)?;
            f.zerar(&b)?;
            Ok(b)
        };
        let maior = |g: &dyn Fn(&GPilha) -> usize| self.pilhas.iter().map(g).max().unwrap();
        let (mut a, mut b, mut o) = (vec![], vec![], vec![]);
        for p in &self.pilhas {
            let n = (t.div_ceil(p.ds) + 32) * p.d;
            a.push(h(n)?);
            b.push(h(n)?);
            o.push(if p.junta.is_some() { Some(h(l * p.d)?) } else { None });
        }
        Ok(Obra {
            t,
            feats: h((2 * t + 64) * 80)?,
            c0: h((2 * t + 64) * 640)?,
            c1: h((l + 16) * 39 * 32)?,
            c2: h((l + 16) * FW * C3)?,
            z: h((l + 16) * FW * C3)?,
            y: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.heads * 68))?,
            kt: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.heads * 32))?,
            w: h(maior(&|p| p.heads * (t.div_ceil(p.ds) + 32).pow(2)))?,
            g: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.d))?,
            v: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.heads * 12))?,
            xs: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.hid))?,
            z2: h(maior(&|p| (t.div_ceil(p.ds) + 32) * p.hid))?,
            a,
            b,
            o,
            enc: f.buf(l * self.enc_dim * 4)?,
        })
    }

    /// Saída do encoder (te x 512 a 25 por segundo) para `t` linhas de características (t x 80).
    pub fn encode(&self, feats: &[f32], t: usize, lang: usize) -> Rs<(Vec<f32>, usize)> {
        let (t0, tc) = (t - 2, linhas(t));
        let t1 = tc + 2;
        if tc > TMAX {
            return Err(format!("trecho longo demais para a placa ({tc} linhas)"));
        }
        let mut guarda = self.obra.borrow_mut();
        if guarda.as_ref().is_none_or(|o| o.t < tc) {
            *guarda = None;
            *guarda = Some(self.obra(tc)?);
        }
        let o = guarda.as_ref().unwrap();
        let (f, k) = (&self.f, &self.k);
        let i = |v: usize| I(v as i32);

        let mut h = meias(&feats[..t * 80]);
        h.resize((t + 32) * 80, 0);
        f.escrever(&o.feats, &h)?;

        // frente
        f.rodar(&k.conv0, &[B(&o.feats), B(&o.c0), B(&self.c0.w), B(&self.c0.b)], &[640, t0.next_multiple_of(8) + 8], &[16, 1])?;
        f.rodar(&k.conv1, &[B(&o.c0), B(&o.c1), B(&self.c1.w), B(&self.c1.b), I(80), I(39), I(32), I(2), I(0)], &[32, 39, t1.div_ceil(8)], &[16, 1, 1])?;
        f.rodar(&k.conv2, &[B(&o.c1), B(&o.c2), B(&self.c2.w), B(&self.c2.b), I(39), I(19), I(128), I(1), I(3)], &[128, 19, tc.div_ceil(8)], &[16, 1, 1])?;
        let n = self.pw1.n;
        let r = tc.div_ceil(8);
        f.rodar(
            &k.convnext,
            &[
                B(&o.c2), B(&o.z), B(&self.dw), B(&self.db), B(&self.pw1.w), B(&self.pw1.s), B(&self.pw1.b), B(&self.pw2.w), B(&self.pw2.s),
                B(&self.pw2.b), i(n), i(tc), L(8 * n), L(64), L(16 * C3), L(16 * n),
            ],
            &[8 * 16, FW, r],
            &[8 * 16, 1, 1],
        )?;
        let d0 = self.pilhas[0].d;
        let s = d0 / 16;
        f.rodar(
            &k.frente_sai,
            &[B(&o.z), B(&o.a[0]), B(&self.out.w), B(&self.out.b), B(&self.nb), F(self.ns), B(&self.linguas[lang]), i(d0), L(32 * s), L(16 * d0)],
            &[s * 16, r],
            &[s * 16, 1],
        )?;

        let mut cur: (&Buf, usize) = (&o.a[0], d0);
        for (pi, p) in self.pilhas.iter().enumerate() {
            let td = tc.div_ceil(p.ds);
            f.rotulo.set(pi);
            let np = p.d / 16;
            if let Some((w, _)) = &p.junta {
                f.rodar(&k.desce, &[B(cur.0), i(cur.1), B(&o.a[pi]), i(p.d), i(p.ds), i(tc), B(w)], &[p.d, td], &[16, 1])?;
            }
            for c in &p.camadas {
                self.camada(o, p, c, &o.a[pi], &o.b[pi], td)?;
            }
            if let (Some((_, e)), Some(sai)) = (&p.junta, &o.o[pi]) {
                f.rodar(&k.sobe, &[B(cur.0), i(cur.1), B(&o.a[pi]), B(sai), i(p.d), i(p.ds), B(e)], &[np * 16, tc], &[16, 1])?;
                cur = (sai, p.d);
            } else {
                cur = (&o.a[pi], p.d);
            }
            if pi % 2 == 1 {
                f.enviar();
            }
        }
        let ds = self.out_down.1;
        let te = tc.div_ceil(ds);
        let mut c0 = 0;
        for &(pi, a, b) in &self.fontes {
            let src = o.o[pi].as_ref().unwrap_or(&o.a[pi]);
            // lê os canais a..b da pilha: o kernel começa no canal 0, então o deslocamento entra no índice global
            f.rodar_de(&k.junta, &[B(src), i(self.pilhas[pi].d), B(&o.enc), i(self.enc_dim), i(0), i(tc), B(&self.out_down.0), i(ds)], &[a, 0], &[b - a, te], &[(b - a).min(64), 1])?;
            c0 += b - a;
        }
        debug_assert_eq!(c0, self.enc_dim);
        let mut enc = vec![0f32; te * self.enc_dim];
        f.ler(&o.enc, &mut enc)?;
        Ok((enc, te))
    }

    fn camada(&self, o: &Obra, p: &GPilha, c: &GCamada, xa: &Buf, xb: &Buf, t: usize) -> Rs<()> {
        let (f, k) = (&self.f, &self.k);
        let i = |v: usize| I(v as i32);
        let (d, hid, heads, np) = (p.d, p.hid, p.heads, p.d / 16);
        let r = t.div_ceil(8);
        let t16 = t.div_ceil(16);
        let tt = t16 * 16;
        let sa_l = |k: usize| L(k.div_ceil(64) * 64); // escalas: 16 float por grupo de 64

        let n = c.att.n;
        let s = subgrupos(r, 9 * d, &[(n / 16, 1)]);
        f.rodar(
            &k.att_entra,
            &[B(xa), B(&c.att.w), B(&c.att.s), B(&c.att.b), B(&o.y), B(&o.kt), i(d), i(n), i(heads), i(t16), L(8 * d), sa_l(d)],
            &[s * 16, r],
            &[s * 16, 1],
        )?;
        f.rodar(
            &k.att,
            &[B(&o.y), B(&o.kt), B(&c.pos), B(&o.w), i(t), i(n), i(heads), i(t16), i(p.np), i(p.pc), L(t16 * 64)],
            &[16, heads, r],
            &[16, 1, 1],
        )?;

        let ff = |kn: &Kernel, l: &(L4, L4), x: &Buf, xo: &Buf, extra: &[crate::gpu::cl::Arg]| -> Rs<()> {
            let h = l.0.n;
            let s = subgrupos(r, 25 * h.max(d), &[(h / 16, d), (np, h)]);
            let mut a = vec![
                B(x), B(xo), B(&l.0.w), B(&l.0.s), B(&l.0.b), B(&l.1.w), B(&l.1.s), B(&l.1.b), i(d), i(h), L(8 * h.max(d)), sa_l(h.max(d)),
                L(16 * h.max(d)),
            ];
            a.extend_from_slice(extra);
            if matches!(kn.nome.as_str(), "ff_norma") {
                a.push(L(32 * s));
            }
            f.rodar(kn, &a, &[s * 16, r], &[s * 16, 1])
        };
        let sa = |l: &(L4, LF)| -> Rs<()> {
            let n = l.0.n;
            let s = n / 16;
            f.rodar(&k.lin, &[B(xb), B(&l.0.w), B(&l.0.s), B(&l.0.b), B(&o.v), i(d), i(n), L(8 * d), sa_l(d)], &[s * 16, r], &[s * 16, 1])?;
            f.rodar(&k.sa_sai, &[B(xb), B(&o.w), B(&o.v), B(&l.1.w), B(&l.1.b), i(d), i(heads), i(t), i(tt), L(16 * n)], &[heads * 16, r], &[heads * 16, 1])
        };
        let cv = |c: &GConv| -> Rs<()> {
            let s = subgrupos(r, 41 * d, &[(2 * np, d), (np, 16)]);
            f.rodar(
                &k.cv_entra,
                &[B(xb), B(&c.entra.w), B(&c.entra.s), B(&c.entra.b), B(&o.g), i(d), i(t), L(8 * d), sa_l(d), L(32 * d)],
                &[s * 16, r],
                &[s * 16, 1],
            )?;
            let s = subgrupos(r, 25 * d, &[(np, 48), (np, d)]);
            let [wc, wk, bs, bk, esc] = &c.p;
            f.rodar(
                &k.cv_sai,
                &[
                    B(xb), B(&o.g), B(wc), B(wk), B(bs), B(bk), B(esc), B(&c.sai.w), B(&c.sai.s), B(&c.sai.b), i(d), i(t), i(c.k), L(8 * d),
                    sa_l(d), L(16 * d),
                ],
                &[s * 16, r],
                &[s * 16, 1],
            )
        };

        ff(&k.ff, &c.ff[0], xa, xb, &[])?;
        let s = subgrupos(r, 9 * d + 48 * hid, &[(3 * hid / 16, d), (hid / 16, 16)]);
        f.rodar(
            &k.nl_entra,
            &[B(xb), B(&c.nl.0.w), B(&c.nl.0.s), B(&c.nl.0.b), B(&o.xs), B(&o.z2), i(d), i(hid), L(8 * d), sa_l(d), L(48 * hid)],
            &[s * 16, r],
            &[s * 16, 1],
        )?;
        let s = subgrupos(r, 16 * hid, &[(hid / 16, t), (np, hid)]);
        f.rodar(
            &k.nl_sai,
            &[B(xb), B(&o.w), B(&o.xs), B(&o.z2), B(&c.nl.1.w), B(&c.nl.1.b), i(d), i(hid), i(t), i(tt), L(16 * hid)],
            &[s * 16, r],
            &[s * 16, 1],
        )?;
        sa(&c.sa[0])?;
        cv(&c.cv[0])?;
        ff(&k.ff_desvio, &c.ff[1], xb, xb, &[B(xa), B(&c.meio)])?;
        sa(&c.sa[1])?;
        cv(&c.cv[1])?;
        ff(&k.ff_norma, &c.ff[2], xb, xa, &[B(xa), B(&c.fim), B(&c.nb), F(c.ns)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_maior_trecho_cabe() {
        let l = linhas(Fbank::num_frames(crate::file::LONGEST));
        assert!(l <= TMAX && TMAX < l + 256, "{l} linhas");
        // as tabelas de posição: `pc` par em todas as pilhas, até na que junta oito linhas em uma
        for ds in [1, 2, 4, 8] {
            assert_eq!((TMAX % ds, (TMAX / ds + 32) % 2), (0, 0));
        }
    }
    /// O maior trecho dá na placa o mesmo que no processador. `MODELO=arquivo.tzf cargo test -p tinyasr -- --ignored`.
    #[test]
    #[ignore = "usa a placa de vídeo e um modelo baixado"]
    fn o_maior_trecho_na_placa() {
        let m = Model::from_bytes(&std::fs::read(std::env::var("MODELO").unwrap()).unwrap()).unwrap();
        let placas = crate::gpu::cl::placas();
        let g = EncoderGpu::novo(&m, placas.iter().find(|p| p.fabricante == 0x8086).unwrap(), None, false).unwrap();
        m.conferir_placa(&g, Fbank::num_frames(crate::file::LONGEST)).unwrap();
    }
}

/// Os kernels desta placa e deste driver: da cópia guardada, ou compilados agora (e guardados).
fn preparar(f: &Fila, placa: &Placa, cache: Option<&std::path::Path>) -> Rs<Programa> {
    // FNV-1a do que muda o resultado da compilação
    let chave = [FONTE, OPCOES, &placa.nome, &placa.driver]
        .iter()
        .flat_map(|s| s.bytes().chain([0]))
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let arq = cache.map(|p| p.join(format!("kernels-{chave:016x}.bin")));
    if let Some(p) = arq.as_ref().and_then(|a| std::fs::read(a).ok()).and_then(|b| f.de_binario(&b).ok()) {
        return Ok(p);
    }
    let p = f.compilar(FONTE, OPCOES)?;
    if let (Some(a), Some(b)) = (arq, p.binario()) {
        let _ = std::fs::create_dir_all(a.parent().unwrap());
        let _ = std::fs::write(a, b);
    }
    Ok(p)
}
