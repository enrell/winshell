//! Painel de informações: o que o arquivo diz, as cores e o histograma. Sem `unsafe`.
use std::path::Path;
use winshell::ui::{quadro::Papel, *};

use crate::{acoes::nome_da_pasta, info::*, pecinhas::*, visor::{Visor, PAINEL}};

pub fn em_pixels((l, a): (u32, u32)) -> String { format!("{l} × {a}") }
pub fn hex(c: Cor) -> String { format!("#{:06X}", c.para_hex() & 0xFF_FFFF) }

impl Visor {
    /// Desenha o painel em `r`, que pode estar entrando pela direita.
    pub fn painel(&mut self, q: &mut Quadro, r: Ret) {
        self.pedir_info();
        let r = ret(r.x, r.y, PAINEL, r.a);
        q.tocar(id("painel fundo"), r, Papel::Area, t!("Information"));
        q.d.ret(r, TINTA);
        let Some(k) = self.chave() else { return };
        let foto = self.foto();
        let info = self.infos.get(&k).cloned();
        let cores = self.cores.get(&k).cloned();
        let medida = self.medida();
        let corpo = ret(r.x, r.y + 70.0, r.l, r.a - 70.0);
        let dentro = corpo.recuar_xy(24.0, 0.0);
        let rk = id("painel");
        let alto = self.altura_do_painel;
        let rola = q.rolar(rk, corpo, alto);
        q.recortar(corpo);
        let mut y = corpo.y + 14.0 - rola;
        let (e, et) = (Estilo::novo(14.0), Estilo::novo(22.0).negrito().linhas());

        let nome = foto.as_ref().map_or(t!("Pasted image").to_string(), |f| f.nome.clone());
        let a = q.d.altura(&nome, &et, dentro.l).min(26.4 * 4.0 + 4.0);
        q.d.texto(ret(dentro.x, y, dentro.l, a), &nome, &et, BRANCO);
        y += a + 2.0;
        // Sem a data da câmera, vale a do arquivo, e o texto diz isso.
        let data = info.as_ref().and_then(|i| i.tirada).map(|d| d.to_string()).or_else(
            || foto.as_ref().and_then(|f| data_do_arquivo(f.mudou)).map(|d| tf!("Saved in {d}", d))
        );
        if let Some(d) = data {
            let el = e.linhas();
            let a = q.d.altura(&d, &el, dentro.l);
            q.d.texto(ret(dentro.x, y, dentro.l, a), &d, &el, TINTA_FRACA);
            y += a;
        }

        if let Some(c) = &cores {
            y += 24.0;
            q.d.texto(ret(dentro.x, y, dentro.l, 22.0), t!("Colors in the image"), &e.forte(), BRANCO);
            y += 30.0;
            let faixa = ret(dentro.x, y, dentro.l, 64.0);
            let agora = self.agora;
            let copiada = self.copiada.filter(|c| agora - c.1 < 4.0);
            // Nenhuma fica estreita demais para clicar; a copiada cresce.
            let pesos: Vec<f32> = c.paleta.iter().map(
                |(cor, p)| q.mola(
                    id(("peso", k, cor.para_hex())), p.max(0.09) + if copiada.is_some_and(|c| c.0 == cor.para_hex()) { 0.35 } else { 0.0 }, SALTO
                ).max(0.02)
            ).collect();
            let soma: f32 = pesos.iter().sum();
            q.d.camada(faixa, q.t.raio(10.0), 1.0);
            let mut x = faixa.x;
            let mut focada = None;
            for ((cor, _), p) in c.paleta.iter().zip(&pesos) {
                let l = faixa.l * p / soma;
                let b = ret(x, faixa.y, l, faixa.a);
                x += l;
                let h = hex(*cor);
                let s = q.tocar(id(("cor", k, cor.para_hex())), b, Papel::Botao, &tf!("Copy color {h}", h));
                q.d.ret(b.recuar_xy(-0.5, 0.0), cor.fixa());
                if copiada.is_some_and(|c| c.0 == cor.para_hex()) { q.d.icone_em(ic::CERTO, b, 20.0, cor.tinta(), 2.6, 1.0); }
                q.dica(&s, &h);
                if s.foco { focada = Some(s); }
                if s.clicou { if janela::copiar(&h) { self.copiada = Some((cor.para_hex(), agora)); } else { self.dizer(t!("Couldn't copy")); } q.animar(); }
            }
            q.d.fim_camada();
            if let Some(s) = focada { q.marca_foco(&s, 0.0); }
            y += 72.0;
            let t = copiada.map_or(t!("Click a color to copy it").to_string(), |c| {
                q.acordar_em(4.0 - (agora - c.1));
                tf!("{} copied|color"; hex(Cor::hex(c.0)))
            });
            q.d.texto(ret(dentro.x, y, dentro.l, 20.0), &t, &e, TINTA_FRACA);
            y += 20.0;
        }

        y += 20.0;
        let mut linhas: Vec<(&str, String)> = vec![];
        if let Some(f) = foto.as_ref().filter(|f| f.tam > 0) { linhas.push((t!("Size"), tamanho(f.tam))); }
        if self.mostra.is_some() { linhas.push((t!("Dimensions"), em_pixels(medida))); }
        if !self.edicao().nenhuma() { linhas.push((t!("Edited"), em_pixels(self.edicao().medida(medida)))); }
        if let Some(i) = &info {
            if !i.formato.is_empty() { linhas.push((t!("Format"), if i.bits > 0 { format!("{}, {} bits", i.formato, i.bits) } else { i.formato.into() })); }
            if i.quadros > 1 { linhas.push((if i.formato == "GIF" { t!("Frames") } else { t!("Pages") }, i.quadros.to_string())); }
            let mut lente = vec![];
            if let Some(v) = i.focal { lente.push(format!("{} mm", decimal(v, 0))); }
            if let Some(v) = i.abertura { lente.push(format!("f/{}", decimal(v, 1))); }
            if let Some(c) = &i.camera { linhas.push((t!("Camera"), c.clone())); }
            if let Some(l) = &i.lente { linhas.push((t!("Lens"), l.clone())); }
            if !lente.is_empty() { linhas.push((t!("Focus"), lente.join(", "))); }
            let mut ex = vec![];
            if let Some(v) = i.tempo { ex.push(exposicao(v)); }
            if let Some(v) = i.iso { ex.push(format!("ISO {v}")); }
            if !ex.is_empty() { linhas.push((t!("Exposure"), ex.join(", "))); }
            if let Some(c) = &i.espaco { linhas.push((t!("Color space"), c.clone())); }
            if let Some(l) = i.local { linhas.push((t!("Location|photo"), coordenadas(l))); }
        }
        if let Some(p) = foto.as_ref().and_then(|f| f.caminho.parent()) { linhas.push((t!("Folder"), nome_da_pasta(p))); }
        for (n, v) in linhas {
            let lr = q.d.largura(n, &e) + 14.0;
            let ev = e.direita().linhas();
            let lv = dentro.l - lr;
            let a = q.d.altura(&v, &ev, lv).clamp(20.0, 80.0);
            q.d.texto(ret(dentro.x, y, lr, 20.0), n, &e.no_topo(), TINTA_FRACA);
            q.d.texto(ret(dentro.x + lr, y, lv, a), &v, &ev, BRANCO);
            // Local e pasta se copiam com um clique; o programa não abre mapa sozinho.
            if n == t!("Location|photo") || n == t!("Folder") {
                let inteiro = if n == t!("Folder") {
                    foto.as_ref().and_then(|f| f.caminho.parent()).map(|p: &Path| p.display().to_string()).unwrap_or_default()
                } else {
                    v.clone()
                };
                let c = ret(dentro.x - 8.0, y - 5.0, dentro.l + 16.0, a + 10.0);
                let s = q.tocar(id(("copiar", n)), c, Papel::Botao, &tf!("{n}: {v}. Copy", n, v));
                let g = q.liga(id(("copiar g", n)), s.sobre, FIRME);
                q.d.contorno(c, q.t.raio(8.0), BRANCO.alfa(0.35 * g), 1.5);
                q.marca_foco(&s, 8.0);
                q.dica(&s, if n == t!("Folder") { &inteiro } else { t!("Copy") });
                if s.clicou {
                    let ok = janela::copiar(&inteiro);
                    self.dizer(if !ok { t!("Couldn't copy") } else if n == t!("Folder") { t!("Folder path copied") } else { t!("Coordinates copied") });
                }
            }
            y += a + 10.0;
        }

        if let Some(c) = &cores {
            y += 14.0;
            q.d.texto(ret(dentro.x, y, dentro.l, 22.0), t!("Light and colors"), &e.forte(), BRANCO);
            y += 30.0;
            let g = ret(dentro.x, y, dentro.l, 84.0);
            q.d.caixa(g, q.t.raio(10.0), Cor::hex(0x1c1c22));
            q.d.camada(g, q.t.raio(10.0), 1.0);
            // A luz atrás, em cinza cheio; os três canais por cima, só o traço.
            let topo = |v: f32| g.base() - 4.0 - (g.a - 12.0) * v.clamp(0.0, 1.0);
            let ponto = |i: usize, v: f32| (g.x + g.l * i as f32 / 63.0, topo(v));
            let mut p: Vec<(f32, f32)> = c.histograma[3].iter().enumerate().map(|(i, v)| ponto(i, *v)).collect();
            p.push((g.direita(), g.base()));
            p.push((g.x, g.base()));
            q.d.poligono(&p, Cor::hex(0x55555f));
            for (h, cor) in c.histograma.iter().zip([CORAL, VERDE, AZUL]) {
                let p: Vec<(f32, f32)> = h.iter().enumerate().map(|(i, v)| ponto(i, *v)).collect();
                q.d.pontos(&p, cor, 1.8);
            }
            q.d.fim_camada();
            y += 90.0;
            q.d.texto(ret(dentro.x, y, dentro.l, 18.0), t!("Dark"), &Estilo::novo(12.0), TINTA_FRACA);
            q.d.texto(ret(dentro.x, y, dentro.l, 18.0), t!("Light"), &Estilo::novo(12.0).direita(), TINTA_FRACA);
            y += 18.0;
        }
        q.soltar();
        self.altura_do_painel = y + rola - corpo.y + 24.0;
        q.barra_rolagem(rk, corpo);
    }
}
