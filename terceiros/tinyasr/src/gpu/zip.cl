// Encoder Zipformer2 (passada completa) para as placas integradas da Intel (Gen12 / Xe-LP em diante).
//
// Ativações: half, linha a linha (t x canais). Cada grupo de trabalho cuida de M = 8 linhas; os subgrupos de 16 dividem
// os painéis de 16 saídas. O que passa de uma etapa para a outra fica na memória local. As linhas até o próximo múltiplo
// de 8 também são calculadas (sobra sem uso), e por isso todo buffer tem folga e começa zerado.
//
// Pesos int4 em grupos de 64 com as ativações quantizadas na hora em int8, uma escala por linha e grupo: a mesma conta
// dos kernels de CPU, aqui com DP4A.
#pragma OPENCL EXTENSION cl_khr_fp16 : enable
#pragma OPENCL EXTENSION cl_intel_subgroups : enable
#pragma OPENCL EXTENSION cl_intel_subgroups_short : enable

#define M 8
#define SG __attribute__((intel_reqd_sub_group_size(16))) __kernel void
#define UN _Pragma("unroll")
#define G_ __global const
typedef __global const half* gh;
typedef __local half* lh;

#define BR(p) as_half(intel_sub_group_block_read_us((__global const ushort*)(p)))
#define BR2(p) as_half2(intel_sub_group_block_read_us2((__global const ushort*)(p)))
#define BR4(p) as_half4(intel_sub_group_block_read_us4((__global const ushort*)(p)))
#define BR8(p) as_half8(intel_sub_group_block_read_us8((__global const ushort*)(p)))
#define BW(p, v) intel_sub_group_block_write_us((__global ushort*)(p), as_ushort((half)(v)))
#define LR(p) as_half(intel_sub_group_block_read_us((__local const ushort*)(p)))
#define LR4(p) as_half4(intel_sub_group_block_read_us4((__local const ushort*)(p)))
#define LW(p, v) intel_sub_group_block_write_us((__local ushort*)(p), as_ushort((half)(v)))
#define BC sub_group_broadcast
#define ESPERA barrier(CLK_LOCAL_MEM_FENCE)

inline float swoosh(float v, float d, float c) {
    float u = v - d;
    return fmax(u, 0.0f) + native_log(1.0f + native_exp(-fabs(u))) - 0.08f * v - c;
}
#define SWL(v) swoosh(v, 4.0f, 0.035f)
#define SWR(v) swoosh(v, 1.0f, 0.3132617f)
inline float8 max8(float8 v) {
    UN for (int l = 0; l < 8; l++) v[l] = sub_group_reduce_max(v[l]);
    return v;
}
inline float8 soma8(float8 v) {
    UN for (int l = 0; l < 8; l++) v[l] = sub_group_reduce_add(v[l]);
    return v;
}
inline float sigm(float v) { return native_recip(1.0f + native_exp(-v)); }

// ---------------------------------------------------------------- quantização das ativações

// 64 valores de uma linha -> 64 bytes em qa e a escala em sa[l]
inline void quant64(half4 v, __local uchar* qa, __local float* sa, int l) {
    half4 f = fabs(v);
    float mx = sub_group_reduce_max(convert_float(fmax(fmax(f.s0, f.s1), fmax(f.s2, f.s3))));
    float inv = mx > 0.0f ? 127.0f / mx : 0.0f;
    intel_sub_group_block_write_uc4(qa, as_uchar4(convert_char4_rte(convert_float4(v) * inv)));
    if (get_sub_group_local_id() == 0) sa[l] = mx * (1.0f / 127.0f);
}
// M linhas de k valores (k múltiplo de 64), grupos de 64, repartidas entre os subgrupos.
// qa: [grupo][linha][64], lido de uma vez só; sa: [grupo][16]
#define QUANT(nome, ptr, LER)                                                                                             \
    inline void nome(ptr x, int st, int k, __local uchar* qa, __local float* sa) {                                        \
        int ng = k / 64;                                                                                                  \
        for (int u = get_sub_group_id(); u < M * ng; u += get_num_sub_groups()) {                                         \
            int l = u / ng, g = u % ng;                                                                                   \
            quant64(LER(x + l * st + g * 64), qa + (g * M + l) * 64, sa + g * 16, l);                                       \
        }                                                                                                                 \
    }
QUANT(quant_g, gh, BR4)
QUANT(quant_l, __local const half*, LR4)

// uma escala para a linha inteira (pesos int8 com um grupo só)
inline void quant_linha(__local const half* x, int k, __local uchar* qa, __local float* sa) {
    for (int l = get_sub_group_id(); l < M; l += get_num_sub_groups()) {
        float mx = 0;
        for (int c = 0; c < k; c += 64) {
            half4 f = fabs(LR4(x + l * k + c));
            mx = fmax(mx, convert_float(fmax(fmax(f.s0, f.s1), fmax(f.s2, f.s3))));
        }
        mx = sub_group_reduce_max(mx);
        float inv = mx > 0.0f ? 127.0f / mx : 0.0f;
        for (int c = 0; c < k; c += 64)
            intel_sub_group_block_write_uc4(qa + (c / 64 * M + l) * 64, as_uchar4(convert_char4_rte(convert_float4(LR4(x + l * k + c)) * inv)));
        if (get_sub_group_local_id() == 0) sa[l] = mx * (1.0f / 127.0f);
    }
}

// ---------------------------------------------------------------- produtos: M linhas x um painel de 16 saídas

// pesos int4: por grupo de 64, 8 blocos de 16 x 4 bytes (nibble baixo: k 0..3 do bloco; alto: k 4..7)
inline float8 gemm4(__global const uint* w, gh s, __local const uchar* qa, __local const float* sa, int k) {
    float8 acc = 0;
    int ng = k / 64;
    for (int g = 0; g < ng; g++) {
        int8 ia = 0;
        uint8 q = intel_sub_group_block_read8((__local const uint*)(qa + g * M * 64));
        uint8 w8 = intel_sub_group_block_read8(w + g * 128);
        UN for (int j = 0; j < 8; j++) {
            uint lo = (w8[j] << 4) & 0xF0F0F0F0u, hi = w8[j] & 0xF0F0F0F0u;
            UN for (int l = 0; l < M; l++) ia[l] = dot_acc_sat_4x8packed_ss_int(lo, BC(q[l], 2 * j), ia[l]);
            UN for (int l = 0; l < M; l++) ia[l] = dot_acc_sat_4x8packed_ss_int(hi, BC(q[l], 2 * j + 1), ia[l]);
        }
        float sw = convert_float(BR(s + g * 16)) * 0.0625f;
        float a = as_float(intel_sub_group_block_read((__local const uint*)(sa + g * 16)));
        UN for (int l = 0; l < M; l++) acc[l] = mad(convert_float(ia[l]), sw * BC(a, l), acc[l]);
    }
    return acc;
}

// pesos int8, um grupo por saída
inline float8 gemm8(__global const uint* w, gh s, __local const uchar* qa, __local const float* sa, int k) {
    int8 ia = 0;
    for (int c = 0; c < k; c += 64) {
        uint8 q = intel_sub_group_block_read8((__local const uint*)(qa + c * M));
        UN for (int h = 0; h < 2; h++) {
            uint8 w8 = intel_sub_group_block_read8(w + c * 4 + h * 128);
            UN for (int j = 0; j < 8; j++) UN for (int l = 0; l < M; l++) ia[l] = dot_acc_sat_4x8packed_ss_int(w8[j], BC(q[l], h * 8 + j), ia[l]);
        }
    }
    float sw = convert_float(BR(s));
    float a = as_float(intel_sub_group_block_read((__local const uint*)sa));
    float8 acc;
    UN for (int l = 0; l < M; l++) acc[l] = convert_float(ia[l]) * sw * BC(a, l);
    return acc;
}

// pesos half (matrizes pequenas ou sensíveis): somas em half a cada 16 e o total em float
#define GEMMF(nome, ptr, LER)                                                                                             \
    inline float8 nome(gh w, ptr a, int st, int k) {                                                                      \
        float8 acc = 0;                                                                                                   \
        for (int c = 0; c < k; c += 16) {                                                                                 \
            half8 h = 0;                                                                                                  \
            half v[M];                                                                                                    \
            UN for (int l = 0; l < M; l++) v[l] = LER(a + l * st + c);                                                    \
            UN for (int b = 0; b < 2; b++) {                                                                              \
                half8 w8 = BR8(w + (c + b * 8) * 16);                                                                     \
                UN for (int j = 0; j < 8; j++) UN for (int l = 0; l < M; l++) h[l] = mad(w8[j], BC(v[l], b * 8 + j), h[l]); \
            }                                                                                                             \
            acc += convert_float8(h);                                                                                     \
        }                                                                                                                 \
        return acc;                                                                                                       \
    }
GEMMF(gemmf_l, __local const half*, LR)
GEMMF(gemmf_g, gh, BR)

// pesos de atenção (M linhas de wt, colunas j < t) x valores v (t x nv), 16 colunas a partir de v
inline float8 pondera(gh wt, int T, gh v, int nv, int t) {
    float8 acc = 0;
    for (int j = 0; j < t; j += 16) {
        half a[M];
        half8 h = 0;
        UN for (int l = 0; l < M; l++) a[l] = BR(wt + l * T + j);
        UN for (int i = 0; i < 16; i++) {
            half x = BR(v + (j + i) * nv);
            UN for (int l = 0; l < M; l++) h[l] = mad(x, BC(a[l], i), h[l]);
        }
        acc += convert_float8(h);
    }
    return acc;
}

#define SGS get_sub_group_id()
#define NSG get_num_sub_groups()
#define PAINEIS(p, np) for (int p = SGS; p < (np); p += NSG)
#define LINHA (get_global_id(1) * M)
#define W4(w, p, k) ((w) + (p) * 2 * (k))
#define S4(s, p, k) ((s) + (p) * ((k) / 64) * 16)

// ---------------------------------------------------------------- atenção

// projeção de entrada: q e posição em y (linha a linha), chaves transpostas em kt [cabeça][j / 16][c][j % 16]
SG att_entra(gh x, __global const uint* w, gh s, gh b, __global half* y, __global half* kt, int d, int n, int heads, int T16,
             __local uchar* qa, __local float* sa) {
    int r = LINHA;
    quant_g(x + r * d, d, d, qa, sa);
    ESPERA;
    PAINEIS(p, n / 16) {
        float8 a = gemm4(W4(w, p, d), S4(s, p, d), qa, sa, d) + convert_float(BR(b + p * 16));
        int k0 = p - 2 * heads;
        if (k0 >= 0 && k0 < 2 * heads) {
            int c = (k0 & 1) * 16 + get_sub_group_local_id();
            __global half* o = kt + ((k0 / 2) * T16 + r / 16) * 32 * 16 + c * 16 + (r & 15);
            half8 h = convert_half8(a);
            vstore8(h, 0, o);
        } else {
            UN for (int l = 0; l < M; l++) BW(y + (r + l) * n + p * 16, convert_half(a[l]));
        }
    }
}

// pesos de atenção: softmax(q k' + posição). Cada bloco de 16 colunas guarda exp(nota - máximo do bloco), que cabe em
// half sem perda; a segunda volta acerta os blocos entre si. pt: [cabeça][canal][posição relativa], o zero em pc (par)
SG att(gh y, gh kt, gh pt, __global half* w, int t, int n, int heads, int T16, int np, int pc, __local float* bm) {
    int hh = get_global_id(1), r = get_global_id(2) * M, T = T16 * 16;
    int sl = get_sub_group_local_id();
    half2 q[M];
    half pq[M];
    UN for (int l = 0; l < M; l++) q[l] = BR2(y + (r + l) * n + hh * 32);
    UN for (int l = 0; l < M; l++) pq[l] = BR(y + (r + l) * n + heads * 64 + (hh & ~3) * 4);
    __global half* o = w + (hh * T + r) * T;
    // as linhas r + l leem as posições j - r - l: uma janela de 16 que anda dentro de duas leituras alinhadas
    gh ph = pt + hh * 4 * np + pc - r - 8;
    half pa[4];
    UN for (int c = 0; c < 4; c++) pa[c] = BR(ph + c * np);
    float8 mx = -1e30f;
    for (int jb = 0; jb < T16; jb++) {
        float8 a = 0;
        gh kk = kt + (hh * T16 + jb) * 32 * 16;
        UN for (int c = 0; c < 32; c += 8) {
            half8 k8 = BR8(kk + c * 16), h = 0;
            UN for (int cc = 0; cc < 8; cc++) UN for (int l = 0; l < M; l++) h[l] = mad(k8[cc], BC(c < 16 ? q[l].s0 : q[l].s1, (c & 15) + cc), h[l]);
            a += convert_float8(h);
        }
        half8 hp = 0;
        UN for (int c = 0; c < 4; c++) {
            half pb = BR(ph + c * np + jb * 16 + 16);
            UN for (int l = 0; l < M; l++) hp[l] = mad(intel_sub_group_shuffle_down(pa[c], pb, 8 - l), BC(pq[l], (hh & 3) * 4 + c), hp[l]);
            pa[c] = pb;
        }
        a += convert_float8(hp);
        if (jb == T16 - 1) a = jb * 16 + sl < t ? a : -1e30f;
        float8 m = max8(a);
        float8 e = native_exp(a - m);
        if (jb == T16 - 1) e = jb * 16 + sl < t ? e : 0.0f;
        UN for (int l = 0; l < M; l++) BW(o + l * T + jb * 16, convert_half(e[l]));
        float8 sm = soma8(e);
        if (sl == 0) {
            vstore8(m, 0, bm + jb * 16);
            vstore8(sm, 0, bm + jb * 16 + 8);
        }
        mx = fmax(mx, m);
    }
    float8 soma = 0;
    for (int jb = 0; jb < T16; jb++) soma += native_exp(vload8(0, bm + jb * 16) - mx) * vload8(0, bm + jb * 16 + 8);
    float8 inv = 1.0f / soma;
    for (int jb = 0; jb < T16; jb++) {
        half8 f = convert_half8(native_exp(vload8(0, bm + jb * 16) - mx) * inv);
        UN for (int l = 0; l < M; l++) BW(o + l * T + jb * 16, BR(o + l * T + jb * 16) * f[l]);
    }
}

// ---------------------------------------------------------------- feed-forward: entra, swoosh, sai, soma

#define FF_ARGS gh x, __global half* xo, __global const uint* w1, gh s1, gh b1, __global const uint* w2, gh s2, gh b2, int d, int h, \
                __local uchar* qa, __local float* sa, lh H
#define FF_MIOLO                                                                                                          \
    int r = LINHA;                                                                                                        \
    quant_g(x + r * d, d, d, qa, sa);                                                                                     \
    ESPERA;                                                                                                               \
    PAINEIS(p, h / 16) {                                                                                                  \
        float8 a = gemm4(W4(w1, p, d), S4(s1, p, d), qa, sa, d) + convert_float(BR(b1 + p * 16));                         \
        UN for (int l = 0; l < M; l++) LW(H + l * h + p * 16, SWL(a[l]));                                                 \
    }                                                                                                                     \
    ESPERA;                                                                                                               \
    quant_l(H, h, h, qa, sa);                                                                                             \
    ESPERA;
#define FF_SAIDA(p) gemm4(W4(w2, p, h), S4(s2, p, h), qa, sa, h) + convert_float(BR(b2 + p * 16))

// xo = x + ff(x)
SG ff(FF_ARGS) {
    FF_MIOLO
    PAINEIS(p, d / 16) {
        float8 a = FF_SAIDA(p);
        UN for (int l = 0; l < M; l++) BW(xo + (r + l) * d + p * 16, convert_float(BR(x + (r + l) * d + p * 16)) + a[l]);
    }
}

// xo = orig + (x + ff(x) - orig) * e
SG ff_desvio(FF_ARGS, gh orig, gh e) {
    FF_MIOLO
    PAINEIS(p, d / 16) {
        float8 a = FF_SAIDA(p);
        float ee = convert_float(BR(e + p * 16));
        UN for (int l = 0; l < M; l++) {
            float o = convert_float(BR(orig + (r + l) * d + p * 16)), v = convert_float(BR(x + (r + l) * d + p * 16)) + a[l];
            BW(xo + (r + l) * d + p * 16, o + (v - o) * ee);
        }
    }
}

// v = x + ff(x); xo = orig + (norma(v) - orig) * e
SG ff_norma(FF_ARGS, gh orig, gh e, gh nb, float ns, __local float* parcial) {
    FF_MIOLO
    float8 sq = 0;
    PAINEIS(p, d / 16) {
        float8 a = FF_SAIDA(p);
        float bb = convert_float(BR(nb + p * 16));
        UN for (int l = 0; l < M; l++) {
            float v = convert_float(BR(x + (r + l) * d + p * 16)) + a[l];
            sq[l] = mad(v - bb, v - bb, sq[l]);
            LW(H + l * d + p * 16, v);
        }
    }
    sq = soma8(sq);
    if (get_sub_group_local_id() == 0) vstore8(sq, SGS, parcial);
    ESPERA;
    float8 tot = 0;
    for (int i = 0; i < NSG; i++) tot += vload8(i, parcial);
    float8 f = ns * native_rsqrt(tot / d);
    PAINEIS(p, d / 16) {
        float ee = convert_float(BR(e + p * 16));
        UN for (int l = 0; l < M; l++) {
            float o = convert_float(BR(orig + (r + l) * d + p * 16));
            BW(xo + (r + l) * d + p * 16, o + (convert_float(LR(H + l * d + p * 16)) * f[l] - o) * ee);
        }
    }
}

// ---------------------------------------------------------------- atenção não linear e as duas atenções próprias

// z = entra(x) (3 hid); xs = z1 * native_tanh(z0); z2
SG nl_entra(gh x, __global const uint* w, gh s, gh b, __global half* xs, __global half* z2, int d, int hid, __local uchar* qa,
            __local float* sa, lh Z) {
    int r = LINHA, n = 3 * hid;
    quant_g(x + r * d, d, d, qa, sa);
    ESPERA;
    PAINEIS(p, n / 16) {
        float8 a = gemm4(W4(w, p, d), S4(s, p, d), qa, sa, d) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) LW(Z + l * n + p * 16, convert_half(a[l]));
    }
    ESPERA;
    PAINEIS(p, hid / 16) UN for (int l = 0; l < M; l++) {
        lh z = Z + l * n + p * 16;
        BW(xs + (r + l) * hid + p * 16, convert_float(LR(z + hid)) * (2.0f * sigm(2.0f * convert_float(LR(z))) - 1.0f));
        BW(z2 + (r + l) * hid + p * 16, LR(z + 2 * hid));
    }
}

// x += sai((pesos da cabeça 0 @ xs) * z2)
SG nl_sai(__global half* x, gh wt, gh xs, gh z2, gh w, gh b, int d, int hid, int t, int T, lh O) {
    int r = LINHA;
    PAINEIS(p, hid / 16) {
        float8 a = pondera(wt + r * T, T, xs + p * 16, hid, t);
        UN for (int l = 0; l < M; l++) LW(O + l * hid + p * 16, a[l] * convert_float(BR(z2 + (r + l) * hid + p * 16)));
    }
    ESPERA;
    PAINEIS(p, d / 16) {
        float8 a = gemmf_l(w + p * 16 * hid, O, hid, hid) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) {
            __global half* o = x + (r + l) * d + p * 16;
            BW(o, convert_float(BR(o)) + a[l]);
        }
    }
}

// projeção simples: y = entra(x)
SG lin(gh x, __global const uint* w, gh s, gh b, __global half* y, int d, int n, __local uchar* qa, __local float* sa) {
    int r = LINHA;
    quant_g(x + r * d, d, d, qa, sa);
    ESPERA;
    PAINEIS(p, n / 16) {
        float8 a = gemm4(W4(w, p, d), S4(s, p, d), qa, sa, d) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) BW(y + (r + l) * n + p * 16, convert_half(a[l]));
    }
}

// x += sai(pesos @ v), 12 valores por cabeça
SG sa_sai(__global half* x, gh wt, gh v, gh w, gh b, int d, int heads, int t, int T, lh O) {
    int r = LINHA, n = heads * 12, sl = get_sub_group_local_id();
    PAINEIS(hh, heads) {
        float8 a = pondera(wt + (hh * T + r) * T, T, v + hh * 12, n, t);
        if (sl < 12) UN for (int l = 0; l < M; l++) O[l * n + hh * 12 + sl] = convert_half(a[l]);
    }
    ESPERA;
    PAINEIS(p, d / 16) {
        float8 a = gemmf_l(w + p * 16 * n, O, n, n) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) {
            __global half* o = x + (r + l) * d + p * 16;
            BW(o, convert_float(BR(o)) + a[l]);
        }
    }
}

// ---------------------------------------------------------------- convolução

// g = z0 * sigmoide(z1), z = entra(x) (2 d); linhas de t em diante: zero
SG cv_entra(gh x, __global const uint* w, gh s, gh b, __global half* g, int d, int t, __local uchar* qa, __local float* sa, lh Z) {
    int r = LINHA, n = 2 * d;
    quant_g(x + r * d, d, d, qa, sa);
    ESPERA;
    PAINEIS(p, n / 16) {
        float8 a = gemm4(W4(w, p, d), S4(s, p, d), qa, sa, d) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) LW(Z + l * n + p * 16, convert_half(a[l]));
    }
    ESPERA;
    PAINEIS(p, d / 16) UN for (int l = 0; l < M; l++) {
        lh z = Z + l * n + p * 16;
        float v = convert_float(LR(z)) * sigm(convert_float(LR(z + d)));
        BW(g + (r + l) * d + p * 16, r + l < t ? v : 0.0f);
    }
}

// convolução em profundidade centrada, M linhas a partir de r, um painel de 16 canais; w: k linhas de pesos, com zeros
// até fechar em múltiplo de 8. Fora de 0..t a entrada vale zero. 8 pesos por vez: o núcleo inteiro mais a janela não cabem
// nos registradores
inline half8 profundidade(gh g, gh w, int r, int d, int t, int k) {
    half8 h = 0;
    __attribute__((opencl_unroll_hint(1))) for (int c = 0; c < k; c += 8) {
        half8 kk;
        UN for (int u = 0; u < 8; u++) kk[u] = BR(w + (c + u) * d);
        UN for (int i = 0; i < 8 + M - 1; i++) {
            int j = r + i + c - k / 2;
            half v = j >= 0 && j < t ? BR(g + j * d) : 0.0h;
            UN for (int l = 0; l < M; l++) if (i - l >= 0 && i - l < 8) h[l] = mad(v, kk[i - l], h[l]);
        }
    }
    return h;
}

// Profundidade: a parte causal (metade esquerda do núcleo) e a centrada, com um ajuste perto das bordas.
// wc: núcleo centrado + causal somados (k x d); wk: só o centrado; bs: soma dos dois vieses; bk: só o do centrado;
// esc: 2 x k x d. x += sai(swoosh(profundidade(g)))
SG cv_sai(__global half* x, gh g, gh wc, gh wk, gh bs, gh bk, gh esc, __global const uint* w, gh s, gh b, int d, int t, int k,
          __local uchar* qa, __local float* sa, lh D) {
    int r = LINHA;
    PAINEIS(p, d / 16) {
        float8 a = convert_float8(profundidade(g + p * 16, wc + p * 16, r, d, t, k)) + convert_float(BR(bs + p * 16));
        if (r < k || r + M > t - k) {
            float8 c = convert_float8(profundidade(g + p * 16, wk + p * 16, r, d, t, k)) + convert_float(BR(bk + p * 16));
            UN for (int l = 0; l < M; l++) {
                int i = r + l;
                int e0 = t < k || i < k ? i : -1, e1 = t < k ? k - t + i : i - (t - k);
                float f = e0 >= 0 && e0 < k ? convert_float(BR(esc + e0 * d + p * 16)) : 0.0f;
                f += e1 >= 0 && e1 < k ? convert_float(BR(esc + (k + e1) * d + p * 16)) : 0.0f;
                a[l] = mad(c[l], f, a[l]);
            }
        }
        UN for (int l = 0; l < M; l++) LW(D + l * d + p * 16, SWR(a[l]));
    }
    ESPERA;
    quant_l(D, d, d, qa, sa);
    ESPERA;
    PAINEIS(p, d / 16) {
        float8 a = gemm4(W4(w, p, d), S4(s, p, d), qa, sa, d) + convert_float(BR(b + p * 16));
        UN for (int l = 0; l < M; l++) {
            __global half* o = x + (r + l) * d + p * 16;
            BW(o, convert_float(BR(o)) + a[l]);
        }
    }
}

// ---------------------------------------------------------------- entre as pilhas

// canal c da linha i de uma saída com dc canais, vista com d canais (corta ou completa com zero)
#define CANAL(src, dc, i, p) ((p) * 16 < (dc) ? convert_float(BR((src) + (i) * (dc) + (p) * 16)) : 0.0f)

// y[i] = soma de ds linhas vizinhas com pesos; a última se repete
SG desce(gh x, int dc, __global half* y, int d, int ds, int t, __global const float* f) {
    int p = get_global_id(0) / 16, i = get_global_id(1);
    float a = 0;
    for (int k = 0; k < ds; k++) a += f[k] * CANAL(x, dc, min(i * ds + k, t - 1), p);
    BW(y + i * d + p * 16, a);
}

SG sobe(gh x, int dc, gh y, __global half* o, int d, int ds, gh e) {
    int p = get_global_id(0) / 16, i = get_global_id(1);
    float a = CANAL(x, dc, i, p);
    BW(o + i * d + p * 16, a + (convert_float(BR(y + (i / ds) * d + p * 16)) - a) * convert_float(BR(e + p * 16)));
}

// canais c0.. da saída final (n canais), vindos da pilha x (dc canais)
__kernel void junta(gh x, int dc, __global float* o, int n, int c0, int t, __global const float* f, int ds) {
    int c = get_global_id(0), i = get_global_id(1);
    float a = 0;
    for (int k = 0; k < ds; k++) a += f[k] * vload_half(min(i * ds + k, t - 1) * dc + c, x);
    o[i * n + c0 + c] = a;
}

// ---------------------------------------------------------------- frente: três convoluções 3x3, ConvNeXt e projeção

// 1 -> 8 canais, sobre t x 80, borda de 1 na frequência
__kernel __attribute__((intel_reqd_sub_group_size(16))) void conv0(gh x, __global half* y, gh w, gh b) {
    int c = get_global_id(0) & 7, f = get_global_id(0) >> 3, i = get_global_id(1);
    float a = convert_float(b[c]);
    UN for (int u = 0; u < 3; u++) UN for (int v = 0; v < 3; v++) {
        int ff = f + v - 1;
        if (ff >= 0 && ff < 80) a += convert_float(w[(u * 3 + v) * 16 + c]) * convert_float(x[(i + u) * 80 + ff]);
    }
    vstore_half(SWR(a), (i * 80 + f) * 8 + c, y);
}

// CIN -> n canais, 3x3 sem borda, passo (st, 2): M linhas de tempo de uma mesma frequência
#define CONV3(nome, CIN)                                                                                                  \
    SG nome(gh x, __global half* y, gh w, gh b, int fi, int fo, int n, int st, int y0) {                                   \
        int p = get_global_id(0) / 16, f = get_global_id(1), r = get_global_id(2) * M;                                    \
        gh wp = w + p * 16 * 9 * CIN;                                                                                     \
        float8 acc = convert_float(BR(b + p * 16));                                                                       \
        UN for (int tap = 0; tap < 9; tap++) {                                                                            \
            int u = tap / 3, v = tap % 3;                                                                                 \
            UN for (int c = 0; c < CIN; c += 16) {                                                                        \
                half a[M];                                                                                                \
                half8 h = 0;                                                                                              \
                UN for (int l = 0; l < M; l++) a[l] = BR(x + (((r + l) * st + u) * fi + f * 2 + v) * CIN + c);            \
                UN for (int k = 0; k < min(16, CIN); k += 8) {                                                            \
                    half8 w8 = BR8(wp + (tap * CIN + c + k) * 16);                                                        \
                    UN for (int j = 0; j < 8; j++) UN for (int l = 0; l < M; l++) h[l] = mad(w8[j], BC(a[l], k + j), h[l]); \
                }                                                                                                         \
                acc += convert_float8(h);                                                                                 \
            }                                                                                                             \
        }                                                                                                                 \
        UN for (int l = 0; l < M; l++) BW(y + ((y0 + r + l) * fo + f) * n + p * 16, SWR(acc[l]));                         \
    }
CONV3(conv1, 8)
CONV3(conv2, 32)

#define FW 19
#define C3 128
// ConvNeXt: profundidade 7x7, 128 -> n -> 128 com swoosh, mais a entrada. x tem 3 linhas zeradas antes; tc linhas valem
SG convnext(gh x, __global half* z, gh dw, gh db, __global const uint* w1, gh s1, gh b1, __global const uint* w2, gh s2, gh b2, int n,
            int tc, __local uchar* qa, __local float* sa, lh D, lh H) {
    int f = get_global_id(1), r = get_global_id(2) * M;
    PAINEIS(p, C3 / 16) {
        float8 a = convert_float(BR(db + p * 16));
        for (int v = max(3 - f, 0); v < min(7, FW + 3 - f); v++) {
            half k[7];
            UN for (int u = 0; u < 7; u++) k[u] = BR(dw + (u * 7 + v) * C3 + p * 16);
            UN for (int i = 0; i < M + 6; i++) {
                float g = r + i - 3 < tc ? convert_float(BR(x + ((r + i) * FW + f + v - 3) * C3 + p * 16)) : 0.0f;
                UN for (int l = 0; l < M; l++) {
                    int u = i - l;
                    if (u >= 0 && u < 7) a[l] = mad(g, convert_float(k[u]), a[l]);
                }
            }
        }
        UN for (int l = 0; l < M; l++) LW(D + l * C3 + p * 16, a[l]);
    }
    ESPERA;
    quant_linha(D, C3, qa, sa);
    ESPERA;
    PAINEIS(p, n / 16) {
        float8 a = gemm8(w1 + p * 4 * C3, s1 + p * 16, qa, sa, C3) + convert_float(BR(b1 + p * 16));
        UN for (int l = 0; l < M; l++) LW(H + l * n + p * 16, SWL(a[l]));
    }
    ESPERA;
    quant_linha(H, n, qa, sa);
    ESPERA;
    PAINEIS(p, C3 / 16) {
        float8 a = gemm8(w2 + p * 4 * n, s2 + p * 16, qa, sa, n) + convert_float(BR(b2 + p * 16));
        UN for (int l = 0; l < M; l++) {
            int c = f * C3 + p * 16;
            BW(z + (r + l) * FW * C3 + c, convert_float(BR(x + (r + l + 3) * FW * C3 + c)) + a[l]);
        }
    }
}

// 19 x 128 -> d, norma e o vetor da língua
SG frente_sai(gh z, __global half* y, gh w, gh b, gh nb, float ns, gh lv, int d, __local float* parcial, lh V) {
    int r = LINHA, k = FW * C3;
    float8 sq = 0;
    PAINEIS(p, d / 16) {
        float8 a = gemmf_g(w + p * 16 * k, z + r * k, k, k) + convert_float(BR(b + p * 16));
        float bb = convert_float(BR(nb + p * 16));
        UN for (int l = 0; l < M; l++) {
            sq[l] = mad(a[l] - bb, a[l] - bb, sq[l]);
            LW(V + l * d + p * 16, a[l]);
        }
    }
    sq = soma8(sq);
    if (get_sub_group_local_id() == 0) vstore8(sq, SGS, parcial);
    ESPERA;
    float8 tot = 0;
    for (int i = 0; i < NSG; i++) tot += vload8(i, parcial);
    float8 f = ns * native_rsqrt(tot / d);
    PAINEIS(p, d / 16) {
        float v = convert_float(BR(lv + p * 16));
        UN for (int l = 0; l < M; l++) BW(y + (r + l) * d + p * 16, convert_float(LR(V + l * d + p * 16)) * f[l] + v);
    }
}
