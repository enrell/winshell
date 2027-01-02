//! O que carregar agora, o que já dá para mostrar e a prévia das edições. Sem `unsafe`.
use super::*;
use crate::ler::reduzida;

impl Visor {
    /// Pede o que falta para a foto atual, as vizinhas e o que aparece na tira. O resto da fila é cancelado.
    pub(super) fn preparar(&mut self, q: &Quadro, escala: f32) {
        // Um pouco acima da janela, em degraus: redimensionar não decodifica tudo de novo a cada pixel.
        let lado = q.area.l.max(q.area.a) * escala;
        self.teto = ((lado / 256.0).ceil() as u32 * 256).clamp(1024, 4096);
        let n = self.fotos.len();
        if self.colada.is_some() || n == 0 { self.of_telas.manter(|_| false); return; }
        let mut quer = vec![];
        // A do sentido em que se está andando vem antes.
        let s = if self.direcao < 0.0 { -1 } else { 1 };
        for d in [0, s, -s, 2 * s, -2 * s] {
            // A apresentação sorteada tem a sua própria vizinhança.
            let i = if self.modo == Modo::Apresentar { self.na_ordem(d) } else { (self.atual as isize + d).rem_euclid(n as isize) as usize };
            if !quer.contains(&i) { quer.push(i); }
        }
        let mut chaves: Vec<u64> = quer.iter().map(|i| self.chave_de(&self.fotos[*i])).collect();
        // Numa janela 4K, cinco fotos não cabem na memória: ficam as primeiras.
        let pesos: Vec<usize> = chaves.iter().map(|k| match self.telas.peso(*k) {
            Some(n) => n,
            None if self.falhas.contains_key(k) => 0,
            None => peso(self.medidas.get(k).copied(), self.teto)
        }).collect();
        chaves.truncate(self.telas.cabem(&pesos));
        self.of_telas.manter(|k| chaves.contains(&k));
        for (ordem, (i, k)) in quer.iter().zip(&chaves).enumerate() {
            if self.falhas.contains_key(k) && !self.duvidas.contains(&(*k, false)) { continue; }
            if let Some(p) = self.telas.pegar(*k) {
                let cabe = p.px.l.max(p.px.a) >= p.medida.0.max(p.medida.1);
                if cabe || p.teto >= self.teto || ordem > 0 { continue; }
            }
            let (c, f, k, teto, pagina) = (self.correio(), self.fotos[*i].clone(), *k, self.teto, self.paginas.get(&self.fotos[*i].chave()).copied());
            self.of_telas.pedir(k, ordem as i32, move |parar| {
                let r = decodificar(&f.caminho, pagina, teto, parar);
                if !matches!(r, Err(Falha::Cancelada)) { c.mandar(Recado::Tela { chave: k, r }); }
            });
        }
    }
    /// A miniatura de um arquivo, se já chegou. Se não, pede.
    pub fn mini(&mut self, f: &Arc<Foto>, ordem: i32) -> Option<Imagem> {
        let k = f.chave();
        if let Some(i) = self.minis.pegar(k) { return Some(i.clone()); }
        if self.falhas.contains_key(&k) && !self.duvidas.contains(&(k, true)) { return None; }
        let (c, f) = (self.correio(), f.clone());
        self.of_minis.pedir(k, ordem, move |parar| {
            let r = abrir(&f.caminho, None).and_then(|a| {
                let px = a.mini(MINI, parar)?;
                let cores = cores::tirar(&px);
                Ok(Box::new(Mini { px, medida: a.medida, cores }))
            });
            if !matches!(r, Err(Falha::Cancelada)) { c.mandar(Recado::Mini { chave: k, r }); }
        });
        None
    }
    /// Desiste das miniaturas que saíram da tela.
    pub fn manter_minis(&self, chaves: &[u64]) { self.of_minis.manter(|k| chaves.contains(&k)); }
    pub fn pedir_info(&mut self) {
        let (Some(k), Some(f)) = (self.chave(), self.foto()) else { return };
        if self.infos.contains_key(&k) || self.colada.is_some() || self.falhas.contains_key(&k) { return; }
        let (c, pagina) = (self.correio(), self.paginas.get(&f.chave()).copied());
        self.of_info.manter(|x| x == k);
        self.of_info.pedir(k, 0, move |_| c.mandar(Recado::Info { chave: k, r: abrir(&f.caminho, pagina).map(|a| Box::new(info::ler(&a))) }));
    }
    pub fn tentar_de_novo(&mut self) { if let Some(k) = self.chave() { self.falhas.remove(&k); } self.falha_lista = None; self.relistar(); }

    /// A imagem pedida, na melhor versão que já está na placa de vídeo.
    pub(super) fn melhor(&mut self, k: u64) -> Option<Imagem> {
        if let Some(i) = self.imagens.pegar(k) { return Some(i.clone()); }
        let p = match &self.colada { Some(c) if c.chave == k => Some(c.tela.clone()), _ => self.telas.pegar(k).cloned() };
        if let Some(i) = p.and_then(|p| p.px.para_tela().ok()) { let n = (i.l * i.a * 4.0) as usize; self.imagens.por(k, i.clone(), n); return Some(i); }
        self.minis.pegar(k).cloned()
    }
    /// Troca a foto na tela assim que houver algo dela para mostrar.
    pub(super) fn trocar(&mut self) {
        let Some(k) = self.chave() else { self.mostra = None; return };
        if self.mostra.as_ref().is_some_and(|m| m.chave == k) {
            self.espera = None;
            if let (Some(m), Some(n)) = (&mut self.mostra, self.medidas.get(&k)) {
                if m.medida != *n { m.medida = *n; let v = self.medida_vista(); self.vista.nova(v); }
            }
            return;
        }
        let mesma = self.mostra.as_ref().is_some_and(|m| m.foto.is_some() && m.foto.as_ref().map(|f| &f.caminho) == self.foto().as_ref().map(|f| &f.caminho));
        let falhou = self.falhas.contains_key(&k);
        if self.melhor(k).is_none() && !falhou { self.espera.get_or_insert(self.agora); return; }
        self.espera = None;
        self.previa = None;
        self.cheia = None;
        self.tocador = None;
        self.pega = None;
        // A mesma foto regravada troca no lugar, sem deslizar.
        self.saindo = if mesma || (self.direcao == 0.0 && !self.suave) { None } else { self.ultimo.take() };
        self.vez_troca += 1;
        self.inicio_troca = self.agora;
        self.vista_desde = self.agora;
        let medida = self.medidas.get(&k).copied().unwrap_or((1, 1));
        self.mostra = Some(Mostra { chave: k, foto: self.foto(), medida });
        if falhou { self.ultimo = None; self.por_fundo(cores::NEUTRO); return; }
        let v = self.medida_vista();
        self.vista.nova(v);
    }
    pub(super) fn por_fundo(&mut self, c: Cor) { if c != self.fundo.1 { let agora = self.fundo.1; self.fundo = (agora, c); self.vez_fundo += 1; } }

    pub fn pronta_ou_falhou(&mut self, i: usize) -> bool {
        let Some(f) = self.fotos.get(i) else { return false };
        let k = self.chave_de(f);
        self.telas.tem(k) || self.falhas.contains_key(&k)
    }
    pub fn esconder_controles(&mut self) { self.mexeu = f64::NEG_INFINITY; self.sobre_controles = false; }

    // Prévia das edições -----------------------------------------------------------------------------------------------
    pub(super) fn previa_chave(&self) -> Option<u64> { let k = self.chave()?; Some(match &self.tocador { Some(t) if t.img.is_some() => id((k, t.em)), _ => k }) }
    pub(super) fn base(&mut self) -> Option<Arc<Pixels>> {
        if let Some(p) = self.tocador.as_ref().and_then(|t| t.px.clone()) { return Some(p); }
        self.pronta().map(|p| p.px.clone())
    }
    pub(super) fn chegou_previa(&mut self, chave: u64, edicao: Edicao, img: Imagem) {
        // Girou: a imagem nova já chega de pé e "volta" do ângulo antigo, para o olho acompanhar.
        let antes = self.previa.as_ref().filter(|p| p.chave == chave).map_or(Edicao::default(), |p| p.edicao).giro;
        let q = edicao.giro.quartos as i32 - antes.quartos as i32;
        if antes.espelho == edicao.giro.espelho && q != 0 {
            self.vez_giro += 1;
            let volta = ((q + 5).rem_euclid(4) - 1) as f32;
            self.giro_anim = (-volta / 4.0, self.giro_anim.1);
        }
        self.previa = Some(Previa { chave, edicao, img });
    }
    pub(super) fn pedir_previa(&mut self) {
        let e = self.desejada();
        let Some(k) = self.previa_chave() else { return };
        if e.nenhuma() {
            // Voltou ao original (desfazer um giro): a animação precisa saber de onde veio.
            if let Some(p) = self.previa.take() {
                if p.edicao.giro.quartos != 0 && !p.edicao.giro.espelho && p.chave == k {
                    self.vez_giro += 1;
                    let q = -(p.edicao.giro.quartos as i32);
                    self.giro_anim = (-(((q + 5).rem_euclid(4) - 1) as f32) / 4.0, 1.0);
                }
            }
            return;
        }
        if self.previa.as_ref().is_some_and(|p| p.chave == k && p.edicao == e) { return; }
        let Some(px) = self.base() else { return };
        let (c, orig) = (self.correio(), self.medida());
        let h = id((k, format!("{e:?}")));
        self.of_previa.manter(|x| x == h);
        self.of_previa.pedir(h, 0, move |_| c.mandar(Recado::Previa { chave: k, edicao: e, px: aplicar(&px, &e, orig, true) }));
    }
}

/// Bytes de uma foto decodificada na medida da tela. Sem saber quanto ela mede, o pior caso.
fn peso(medida: Option<(u32, u32)>, teto: u32) -> usize { let (l, a) = medida.map_or((teto, teto), |m| reduzida(m, teto)); l as usize * a as usize * 4 }

/// Decodifica uma foto na medida da tela e tira as cores dela.
pub(super) fn decodificar(p: &Path, pagina: Option<u32>, teto: u32, parar: &dyn Fn() -> bool) -> Result<(Arc<Pronta>, Box<Cores>), Falha> {
    let f = abrir(p, pagina)?;
    let r = f.para_tela(Some(teto), parar)?;
    let c = cores::tirar(&r.px);
    let formato = info::formato(&f.formato);
    // Só os bytes dizem se um JPEG ou PNG chega ao fim. Um arquivo enorme fica sem essa conferência aqui; ao salvar, ela é feita sempre.
    let confere = matches!(formato, "JPEG" | "PNG") && std::fs::metadata(p).is_ok_and(|m| m.len() < 256 << 20);
    let b = if confere { std::fs::read(p).unwrap_or_default() } else { vec![] };
    let parcial = r.parcial || !inteiro(&b);
    let so_copia = gravar::so_copia(&b, &f).or(parcial.then(gravar::incompleta));
    let alfa = (f.alfa || r.parcial) && transparente(&r.px);
    Ok((
        Arc::new(Pronta { px: Arc::new(r.px), medida: f.medida, alfa, quadros: f.quadros, pagina: f.pagina, formato, parcial, so_copia, teto }),
        Box::new(c)
    ))
}
