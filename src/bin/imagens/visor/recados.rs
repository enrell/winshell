//! O que as outras linhas de execução mandam de volta para a janela: listas, imagens, gravações e avisos. Sem `unsafe`.
use super::*;

impl Visor {
    pub(super) fn receber(&mut self, q: &mut Quadro) {
        while let Ok(r) = self.rx.try_recv() {
            match r {
                Recado::Lista { vez, r, abrir, pasta, completa, vigia, pedido }
                if vez == self.vez => {
                    if let Some(p) = pasta { self.fonte = Fonte::Pasta(p); }
                    if vigia.is_some() { self.vigia = vigia; }
                    // Uma leitura pedida antes da que já vale traria de volta o que saiu e esconderia o que chegou.
                    if pedido >= self.lista_aplicada {
                        self.lista_aplicada = pedido;
                        self.chegou_lista(r, abrir, completa);
                    }
                },
                Recado::PastaMudou(vez) if vez == self.vez => self.relistar(),
                Recado::Mini { chave, r } => {
                    self.duvidas.remove(&(chave, true));
                    match r {
                        Ok(m) => {
                            let m = *m;
                            self.medidas.insert(chave, m.medida);
                            self.cores.entry(chave).or_insert_with(|| Arc::new(m.cores));
                            if let Ok(i) = m.px.para_tela() { self.minis.por(chave, i, m.px.dados.len()); }
                        }
                        Err(f) => { self.falhas.entry(chave).or_insert(f); }
                    }
                }
                Recado::Tela { chave, r } => {
                    self.duvidas.remove(&(chave, false));
                    match r {
                        Ok((p, c)) => {
                            self.falhas.remove(&chave);
                            self.medidas.insert(chave, p.medida);
                            self.cores.insert(chave, Arc::new(*c));
                            self.imagens.tirar(chave);
                            let n = p.px.dados.len();
                            self.telas.por(chave, p, n);
                        }
                        Err(f) => { self.falhas.insert(chave, f); }
                    }
                }
                Recado::Previa { chave, edicao, px } => if self.previa_chave() == Some(chave) {
                    if let Ok(img) = px.para_tela() { self.chegou_previa(chave, edicao, img); }
                },
                Recado::Info { chave, r } => { self.infos.insert(chave, r.map(|b| *b).unwrap_or_default()); }
                Recado::Abrir(v) => self.abrir(v),
                Recado::Colou(c) => self.colou(c),
                Recado::Copiar(p) => match p {
                    Some(p) => q.depois("copiar imagem", {
                        let c = self.correio();
                        move |h| c.mandar(Recado::Disse(
                            if troca::copiar_imagem(h.h, &p) { t!("Image copied") } else { t!("Another program is using the clipboard") }.into()
                        ))
                    }),
                    None => self.dizer(t!("Couldn't copy this image"))
                },
                Recado::Salvou { g, r } => self.salvou(g, r),
                Recado::PastaParaSalvar(p) => if let Janela::Salvar(s) = &mut self.janela { s.pasta = p; s.erro = None; },
                Recado::Apagou { foto, r } => self.apagou(foto, r),
                Recado::Voltou { era, r } => match r {
                    Ok(()) => {
                        self.apagando.remove(&era);
                        self.marcar_apagada(&era, false);
                        if !self.todas.iter().any(|f| mesmo(&f.caminho, &era)) {
                            self.todas.push(Arc::new(Foto::talvez(&era)));
                            lista::ordenar(&mut self.todas, self.prefs.ordem);
                        }
                        self.direcao = 0.0;
                        self.filtrar(Some(&era));
                        self.relistar();
                        self.dizer(t!("Back in place"));
                    }
                    Err(e) => self.dizer(e)
                },
                Recado::Renomeou { de, r } => self.renomeou(de, r),
                Recado::Disse(t) => self.dizer(t),
                Recado::Inicial { pedido, listas, recentes, favoritas, acabou } => self.chegou_inicial(pedido, listas, recentes, favoritas, acabou),
                _ => {}
            }
        }
        while let Ok((k, a)) = self.rx_cheia.try_recv() {
            if let Some(c) = self.cheia.as_mut().filter(|c| c.chave == k) {
                if matches!(a, ladrilho::Aviso::Pronta { .. }) { self.cheia_pronta = true; }
                let falha = if let ladrilho::Aviso::Falhou(f) = &a { Some(f.titulo()) } else { None };
                c.chegou(a);
                if let Some(t) = falha { self.cheia_pronta = true; self.dizer(tf!("Without full resolution: {}"; t.to_lowercase())); }
            }
        }
    }
    pub(super) fn chegou_lista(&mut self, r: Result<Vec<Arc<Foto>>, Falha>, abrir: Option<PathBuf>, completa: bool) {
        self.listando = !completa;
        match r {
            Ok(mut v) => {
                self.falha_lista = None;
                // Salvar por cima troca o arquivo em dois passos: uma leitura no meio não o vê, e não é por isso que a foto sai da tela.
                for g in self.gravando.iter().filter(|g| g.por_cima) {
                    let some = self.todas.iter().find(|f| self.chave_de(f) == g.chave).filter(|f| !v.iter().any(|x| mesmo(&x.caminho, &f.caminho)));
                    if let Some(f) = some {
                        v.push(f.clone());
                        lista::ordenar(&mut v, self.prefs.ordem);
                    }
                }
                self.apagando.retain(|p| v.iter().any(|f| f.caminho == *p));
                self.todas = v;
                if completa { self.podar(); }
                let quer = abrir.clone().or_else(|| if completa { self.quer.take() } else { None });
                self.filtrar(quer.as_deref());
                if self.nova && quer.is_none() { self.atual = 0; }
                self.conferir_alvo();
                self.largar_velhas();
            }
            Err(f) => { (self.todas, self.fotos, self.atual) = (vec![], vec![], 0); self.falha_lista = Some(f); }
        }
        if completa { self.nova = false; }
    }
    /// Outro programa regravou uma foto com edição por salvar. Ela era sobre a versão de antes: some, mas não calada.
    fn largar_velhas(&mut self) {
        let mut velhas = vec![];
        for (k, h) in &self.historicos {
            let Some(d) = h.dono.as_ref().filter(|_| !self.gravando.iter().any(|g| g.chave == *k)) else { continue };
            if self.todas.iter().any(|f| f.caminho == d.foto.caminho && f.chave() != d.foto.chave()) { velhas.push((*k, h.por_salvar().then(|| d.foto.nome.clone()))); }
        }
        for (k, perdeu) in velhas {
            self.historicos.remove(&k);
            if let Some(nome) = perdeu { self.dizer(tf!("Another program changed “{nome}”, and the edit you hadn't saved is gone", nome)); }
        }
    }
    /// Um arquivo que mudou no disco tem outra chave: o que se sabia dele como era antes sai da memória.
    fn podar(&mut self) {
        let mut vivas: HashSet<u64> = self.todas.iter().map(|f| f.chave()).collect();
        self.paginas.retain(|k, _| vivas.contains(k));
        vivas.extend(self.todas.iter().map(|f| self.chave_de(f)));
        self.falhas.retain(|k, _| vivas.contains(k));
        self.infos.retain(|k, _| vivas.contains(k));
        // Uma imagem ainda guardada, como as da tela inicial, continua precisando da medida e das cores dela.
        let fica = |k: &u64| vivas.contains(k) || self.telas.tem(*k) || self.minis.tem(*k);
        self.medidas.retain(|k, _| fica(k));
        self.cores.retain(|k, _| fica(k));
        self.duvidas = self.falhas.iter().filter(|(_, f)| f.passageira()).flat_map(|(k, _)| [(*k, false), (*k, true)]).collect();
    }
    pub(super) fn colou(&mut self, c: Colado) {
        match c {
            Colado::Arquivos(v) => self.abrir(v),
            Colado::Imagem(n) => {
                self.voltar_ao_inicio();
                self.fonte = Fonte::Colada;
                let (chave, medida) = (id(("colada", self.vez)), (n.cheia.l, n.cheia.a));
                self.cores.insert(chave, Arc::new(n.cores));
                self.medidas.insert(chave, medida);
                let tela = Arc::new(Pronta {
                    px: n.tela, medida, alfa: n.alfa, quadros: 1, pagina: 0, formato: t!("Pasted"), parcial: false, so_copia: None, teto: u32::MAX
                });
                self.colada = Some(Colada { chave, tela, cheia: n.cheia, pasta: n.pasta });
            }
            Colado::Nada => self.dizer(t!("There's no image or file to paste")),
        }
    }
    /// Enquanto gravava, a pessoa pode ter ido para outra foto ou mexido mais nesta: só termina o que é desta gravação.
    pub(super) fn salvou(&mut self, g: Gravacao, r: Result<Foto, String>) {
        self.gravando.retain(|x| *x != g);
        let na_tela = self.chave() == Some(g.chave);
        // Uma leitura pedida com a troca no meio pode ainda estar a caminho: não vale mais.
        if g.por_cima { self.lista_aplicada = self.lista_pedida + 1; }
        match r {
            Ok(f) => {
                if matches!(&self.janela, Janela::Salvar(s) if s.chave == g.chave) { self.janela = Janela::Nenhuma; }
                if g.por_cima || self.historicos.get(&g.chave).is_none_or(|h| h.atual() == g.edicao) {
                    self.historicos.remove(&g.chave);
                    if na_tela { self.previa = None; if self.modo != Modo::Apresentar { self.sair_dos_modos(); } }
                }
                if g.por_cima {
                    self.dizer(t!("Saved over the original"));
                    if na_tela { self.direcao = 0.0; }
                } else {
                    self.dizer_com(tf!("Copy saved: {}"; f.nome), t!("Open"), Acao::AbrirCaminho(f.caminho));
                }
                // A lista chega pelo vigia; em seleções soltas não há vigia, então lê de novo aqui.
                self.relistar();
            }
            Err(e) => {
                self.fechar_ao_salvar = false;
                match &mut self.janela { Janela::Salvar(s) if s.chave == g.chave && !g.por_cima => s.erro = Some(e), _ => self.dizer(e) }
                if g.por_cima { self.relistar(); }
            }
        }
    }
    fn marcar_apagada(&mut self, p: &Path, sim: bool) {
        for d in self.historicos.values_mut().filter_map(|h| h.dono.as_mut()).filter(|d| d.foto.caminho == p) { d.apagada = sim; }
    }
    pub(super) fn apagou(&mut self, foto: Arc<Foto>, r: Result<Option<Apagada>, String>) {
        match r {
            Ok(Some(a)) => {
                self.marcar_apagada(&foto.caminho, true);
                self.todas.retain(|f| f.caminho != foto.caminho);
                self.filtrar(None);
                if a.volta() {
                    self.dizer_com(tf!("“{}” went to the Recycle Bin"; foto.nome), t!("Undo"), Acao::Restaurar(a));
                } else {
                    self.dizer(tf!("“{}” was deleted"; foto.nome));
                }
            }
            Ok(None) => { self.apagando.remove(&foto.caminho); self.filtrar(Some(&foto.caminho)); }
            Err(e) => { self.apagando.remove(&foto.caminho); self.filtrar(Some(&foto.caminho)); self.dizer(e); }
        }
    }
    pub(super) fn renomeou(&mut self, de: Arc<Foto>, r: Result<PathBuf, String>) {
        match r {
            Ok(p) => {
                self.janela = Janela::Nenhuma;
                self.prefs.renomeou(&de.caminho, &p);
                let nova = Arc::new(Foto { nome: lista::nome(&p), caminho: p.clone(), ..(*de).clone() });
                // Mesmo conteúdo com outro nome: o que já estava carregado e as edições continuam valendo, em todas as páginas.
                let (a, b) = (de.chave(), nova.chave());
                let mut paginas: HashSet<u32> = HashSet::new();
                for d in self.historicos.values_mut().filter_map(|h| h.dono.as_mut()).filter(|d| d.foto.chave() == a) { paginas.extend(d.pagina); d.foto = nova.clone(); }
                if let Some(p) = self.paginas.remove(&a) { self.paginas.insert(b, p); paginas.insert(p); }
                for (a, b) in std::iter::once((a, b)).chain(paginas.into_iter().map(|p| (id((a, p)), id((b, p))))) {
                    if let Some(h) = self.historicos.remove(&a) { self.historicos.insert(b, h); }
                    if let Some(t) = self.telas.tirar(a) { let n = t.px.dados.len(); self.telas.por(b, t, n); }
                    if let Some(t) = self.imagens.tirar(a) { let n = (t.l * t.a * 4.0) as usize; self.imagens.por(b, t, n); }
                    if let Some(t) = self.minis.tirar(a) { let n = (t.l * t.a * 4.0) as usize; self.minis.por(b, t, n); }
                    if let Some(c) = self.cores.remove(&a) { self.cores.insert(b, c); }
                    if let Some(m) = self.medidas.remove(&a) { self.medidas.insert(b, m); }
                    if let Some(i) = self.infos.remove(&a) { self.infos.insert(b, i); }
                    if let Some(m) = &mut self.mostra { if m.chave == a { m.chave = b; m.foto = Some(nova.clone()); } }
                }
                if let Fonte::Soltas(v) = &mut self.fonte { for x in v { if mesmo(x, &de.caminho) { *x = p.clone(); } } }
                for f in &mut self.todas { if f.caminho == de.caminho { *f = nova.clone(); } }
                lista::ordenar(&mut self.todas, self.prefs.ordem);
                self.direcao = 0.0;
                self.filtrar(Some(&p));
            }
            Err(e) => if let Janela::Renomear { erro, .. } = &mut self.janela { *erro = Some(e); } else { self.dizer(e); },
        }
    }
}
