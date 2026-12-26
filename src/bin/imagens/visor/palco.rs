//! A foto na tela: onde ela fica, como entra e sai, o corte, a nitidez e os gestos do mouse. Sem `unsafe`.
use super::*;

impl Visor {
    /// Onde a imagem aparece, dentro da área livre.
    pub(super) fn palco(&self, livre: Ret) -> Ret {
        if matches!(self.modo, Modo::Ver | Modo::Apresentar) { return livre; }
        let baixo = self.mesa.altura(livre.l) + 2.0 * MARGEM;
        let cima = if livre.l < 1000.0 { 120.0 } else { 100.0 };
        ret(livre.x + 60.0, livre.y + cima, livre.l - 120.0, (livre.a - cima - baixo.max(100.0)).max(40.0))
    }
    pub fn imagem_na_tela(&self, palco: Ret) -> Ret {
        let (l, a) = self.vista.tamanho();
        let (mx, my) = palco.meio();
        ret(mx + (self.vista.x - l / 2.0) as f32, my + (self.vista.y - a / 2.0) as f32, l as f32, a as f32)
    }

    pub(super) fn pintar(&mut self, q: &mut Quadro, livre: Ret, palco: Ret, escala: f32) {
        let movimento = q.t.ap.movimento;
        self.vista.por_palco((palco.l as f64, palco.a as f64), escala as f64);
        if self.vista.passo(self.dt, movimento) { q.animar(); }
        let Some(k) = self.mostra.as_ref().map(|m| m.chave) else { return };
        // A entrada: deslize curto ao navegar; na apresentação, uma foto se dissolve na outra.
        let t = if self.suave {
            let t = ((self.agora - self.inicio_troca) / 0.9).clamp(0.0, 1.0) as f32;
            if t < 1.0 && movimento { q.animar(); }
            if movimento { t * t * (3.0 - 2.0 * t) } else { 1.0 }
        } else {
            q.mola_de(id(("troca", self.vez_troca)), 0.0, 1.0, FIRME)
        };
        let anda = if self.suave { 0.0 } else { 56.0 * self.direcao };
        if t > 0.995 || self.direcao == 0.0 && !self.suave { self.saindo = None; }
        // Na apresentação a antiga só começa a sumir na metade: sem isso o fundo piscaria entre as duas.
        if let Some((i, r)) = &self.saindo {
            q.d.imagem(i, r.mover(-anda * t, 0.0), Ajuste::Esticar, 0.0, if self.suave { (2.0 * (1.0 - t)).clamp(0.0, 1.0) } else { (1.0 - t).max(0.0) });
        }
        let (alfa, dx) = if self.saindo.is_some() { (t.clamp(0.0, 1.0), anda * (1.0 - t)) } else { (1.0, 0.0) };
        if self.falhas.contains_key(&k) { return; }

        let e = self.desejada();
        let pk = self.previa_chave();
        let editada = self.previa.as_ref().filter(|p| !e.nenhuma() && Some(p.chave) == pk).map(|p| p.img.clone());
        let do_gif = self.tocador.as_ref().and_then(|t| t.img.clone());
        let Some(img) = editada.or(do_gif).or_else(|| self.melhor(k)) else { return };
        let mut r = self.imagem_na_tela(palco).mover(dx, 0.0);
        // Encosta em pixels inteiros quando parada: a foto em 100% fica nítida, sem meio pixel de borrão.
        if self.vista.z == self.vista.cem() { r.x = (r.x * escala).round() / escala; r.y = (r.y * escala).round() / escala; }
        if self.pronta().is_some_and(|p| p.alfa) { xadrez(q, r, livre, alfa); }
        let g = q.mola_de(id(("giro", self.vez_giro)), if self.vez_giro > 0 { self.giro_anim.0 } else { 0.0 }, 0.0, FIRME);
        let nivel = if self.modo == Modo::Cortar { self.edicao().nivel / 360.0 } else { 0.0 };
        let girando = g.abs() > 0.0005;
        let cabe = if girando { let s = (g * std::f32::consts::TAU).sin().abs(); 1.0 - (1.0 - (r.a / r.l).min(r.l / r.a)) * s } else { 1.0 };
        if girando || nivel != 0.0 { q.d.transformar(r.meio(), cabe, g + nivel, (0.0, 0.0)); }
        // Uma imagem da placa anterior não serve mais; o próximo quadro cria outra.
        let suave = img.l < self.medida().0 as f32 && self.previa.is_none();
        if !esticar(q, &img, r, alfa, suave) { self.imagens.limpar(); self.minis.limpar(); self.previa = None; q.animar(); }
        // No corte, tudo escurece e só o pedaço que fica aparece de novo em cima, com as cores certas.
        if self.modo == Modo::Cortar { q.d.ret(r, TINTA.alfa(0.7)); }
        if girando || nivel != 0.0 { q.d.fim_transformar(); }
        if self.modo == Modo::Cortar {
            q.recortar(self.corte_na_tela(palco));
            if girando || nivel != 0.0 { q.d.transformar(r.meio(), cabe, g + nivel, (0.0, 0.0)); }
            esticar(q, &img, r, alfa, suave);
            if girando || nivel != 0.0 { q.d.fim_transformar(); }
            q.soltar();
        }
        self.nitidez(q, r, livre, k, e, img.l, escala, alfa >= 1.0 && !girando);
        if self.modo != Modo::Cortar && alfa >= 1.0 { self.ultimo = Some((img, r)); }
    }
    /// Acima da resolução da versão da tela, busca os pixels cheios em ladrilhos.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn nitidez(&mut self, q: &mut Quadro, r: Ret, livre: Ret, k: u64, e: Edicao, tem: f32, escala: f32, parada: bool) {
        let cheios = e.sem_tamanho(self.medida()).0 as f32;
        let precisa = matches!(self.modo, Modo::Ver) && self.colada.is_none() && self.tocador.is_none() && r.l * escala > tem * 1.02
            && cheios > tem * 1.02 && self.telas.tem(k);
        if !precisa {
            // Guarda um pouco: quem alterna entre ajustar e 100% não espera de novo.
            if self.cheia.is_some() { let falta = 2.5 - (self.agora - self.cheia_desde); if falta <= 0.0 { self.cheia = None; } else { q.acordar_em(falta); } }
            return;
        }
        self.cheia_desde = self.agora;
        let ck = id((k, format!("{e:?}")));
        if self.cheia.as_ref().is_none_or(|c| c.chave != ck) {
            let Some(f) = self.mostra.as_ref().and_then(|m| m.foto.clone()) else { return };
            let av = self.av;
            self.cheia_pronta = false;
            self.cheia = Some(Cheia::nova(
                ck, ladrilho::Pedido { caminho: f.caminho.clone(), pagina: self.paginas.get(&f.chave()).copied(), edicao: e, medida: self.medida() },
                self.tx_cheia.clone(), move || av.avisar()
            ));
        }
        if let Some(c) = self.cheia.as_mut().filter(|_| parada) { c.desenhar(q, r, livre, escala); }
    }
    /// Ainda buscando os pixels da resolução cheia.
    pub fn buscando_nitidez(&self) -> bool { self.cheia.is_some() && !self.cheia_pronta }

    /// Arrastar, roda, duplo clique e botões laterais sobre a foto.
    pub(super) fn gestos(&mut self, q: &mut Quadro, s: Resposta, palco: Ret) {
        if let Some(quadro::Evento::Aperta { botao: b @ (3 | 4), .. }) = q.evento() {
            if !q.em_modal() { q.consumir(); self.andar(if b == 3 { -1 } else { 1 }); }
        }
        if s.direito { if let Some(p) = q.rato() { self.menu = Some(self.menu_da_foto(p)); } }
        self.arrastando = false;
        if self.modo != Modo::Ver || !self.chegou() || self.falha().is_some() { return; }
        let ponto = q.rato().map(|p| { let m = palco.meio(); ((p.0 - m.0) as f64, (p.1 - m.1) as f64) });
        if let (Some(v), Some(p)) = (q.roda(palco), ponto) { self.vista.zoom(1.22f64.powf(v as f64), p); }
        if s.duplo { if let Some(p) = ponto { self.alternar_zoom(p); } return; }
        if s.apertou { self.pega = Some((self.vista.x, self.vista.y)); self.vista.lancar(0.0, 0.0); self.rastro.clear(); }
        if let (Some((dx, dy)), Some((x, y))) = (s.arrasta, self.pega) { if self.vista.arrastavel() {
            self.vista.por_posicao(x + dx as f64, y + dy as f64);
            self.rastro.push((self.agora, self.vista.x, self.vista.y));
            let agora = self.agora;
            self.rastro.retain(|p| agora - p.0 < 0.09);
            q.cursor(quadro::Cursor::Mover);
        } }
        if s.soltou && s.arrasta.is_some() {
            if let (Some(a), Some(b)) = (self.rastro.first(), self.rastro.last()) {
                let t = (self.agora - a.0).max(0.016);
                if b.0 > a.0 { self.vista.lancar((b.1 - a.1) / t, (b.2 - a.2) / t); }
            }
        }
        if s.soltou { self.pega = None; }
        self.arrastando = s.arrasta.is_some() && self.pega.is_some();
    }
    pub fn alternar_zoom(&mut self, p: (f64, f64)) {
        if self.vista.no_ajuste() {
            let z = if self.vista.ajuste() >= self.vista.cem() * 0.99 { self.vista.cem() * 2.0 } else { self.vista.cem() };
            self.vista.ir_para(z, p);
        } else {
            self.vista.ajustar();
        }
    }
}

/// Quadradinhos discretos atrás do que é transparente. Fixos na tela: não escorregam com o zoom.
pub(super) fn xadrez(q: &mut Quadro, r: Ret, livre: Ret, alfa: f32) {
    let Some(v) = r.cruza(&livre) else { return };
    q.d.ret(v, Cor::hex(0x3a3a42).alfa(alfa));
    const L: f32 = 12.0;
    let c = Cor::hex(0x46464f).alfa(alfa);
    q.recortar(v);
    let (i0, j0) = ((v.x / L).floor() as i32, (v.y / L).floor() as i32);
    for j in j0..=(v.base() / L) as i32 {
        for i in i0..=(v.direita() / L) as i32 { if (i + j) & 1 == 0 { q.d.ret(ret(i as f32 * L, j as f32 * L, L, L), c); } }
    }
    q.soltar();
}

/// Desenha a imagem em `r`. A base mostra os pixels a partir de 4 vezes; com `suave`, uma versão reduzida continua lisa
/// enquanto a nítida não chega, porque aqueles pixels são da miniatura, não da foto.
pub(super) fn esticar(q: &Quadro, img: &Imagem, r: Ret, alfa: f32, suave: bool) -> bool {
    let k = r.l / img.l.max(1.0);
    if !suave || k < 3.9 { return q.d.imagem(img, r, Ajuste::Esticar, 0.0, alfa); }
    q.d.transformar(r.meio(), k, 0.0, (0.0, 0.0));
    let ok = q.d.imagem(img, r.centro(r.l / k, r.a / k), Ajuste::Esticar, 0.0, alfa);
    q.d.fim_transformar();
    ok
}
