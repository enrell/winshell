//! O que as outras linhas de execução mandam de volta para a janela: listas, imagens, gravações e avisos. Sem `unsafe`.
use super::*;

impl Visor {
    pub(super) fn receber(&mut self, q: &mut Quadro) {
        while let Ok(r) = self.rx.try_recv() {
            match r {
                Recado::Lista { vez, r, abrir, pasta, completa }
                if vez == self.vez => { if let Some(p) = pasta { self.fonte = Fonte::Pasta(p); } self.chegou_lista(r, abrir, completa); },
                Recado::PastaMudou(vez) if vez == self.vez => self.relistar(),
                Recado::Mini { chave, r } => match r {
                    Ok(m) => {
                        let m = *m;
                        self.medidas.insert(chave, m.medida);
                        self.cores.entry(chave).or_insert_with(|| Arc::new(m.cores));
                        if let Ok(i) = m.px.para_tela() { self.minis.por(chave, i, m.px.dados.len()); }
                    }
                    Err(f) => { self.falhas.entry(chave).or_insert(f); }
                },
                Recado::Tela { chave, r } => match r {
                    Ok((p, c)) => {
                        self.falhas.remove(&chave);
                        self.medidas.insert(chave, p.medida);
                        self.cores.insert(chave, Arc::new(*c));
                        self.imagens.tirar(chave);
                        let n = p.px.dados.len();
                        self.telas.por(chave, p, n);
                    }
                    Err(f) => { self.falhas.insert(chave, f); }
                },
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
                Recado::Salvou { chave, por_cima, r } => self.salvou(chave, por_cima, r),
                Recado::PastaParaSalvar(p) => if let Janela::Salvar(s) = &mut self.janela { s.pasta = p; s.erro = None; },
                Recado::Apagou { foto, r } => self.apagou(foto, r),
                Recado::Voltou { era, r } => match r {
                    Ok(()) => {
                        self.apagando.remove(&era);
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
                Recado::Inicial { recentes, favoritas } => self.chegou_inicial(recentes, favoritas),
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
            Ok(v) => {
                self.falha_lista = None;
                self.apagando.retain(|p| v.iter().any(|f| f.caminho == *p));
                let primeira = self.mostra.is_none();
                self.todas = v;
                // Um arquivo mudou no disco: o que se sabia dele não vale mais. Uma falha pode ter sido resolvida.
                let vivas: HashSet<u64> = self.todas.iter().map(|f| f.chave()).collect();
                self.paginas.retain(|k, _| vivas.contains(k));
                if completa { self.falhas.clear(); }
                let quer = abrir.clone().or_else(|| if completa { self.quer.take() } else { None });
                self.filtrar(quer.as_deref());
                if primeira && quer.is_none() { self.atual = 0; }
            }
            Err(f) => { (self.todas, self.fotos, self.atual) = (vec![], vec![], 0); self.falha_lista = Some(f); }
        }
        if completa && self.vigia.is_none() {
            if let Fonte::Pasta(p) = &self.fonte {
                let (c, vez) = (self.correio(), self.vez);
                self.vigia = Vigia::novo(p, move || c.mandar(Recado::PastaMudou(vez)));
            }
        }
    }
    pub(super) fn colou(&mut self, c: Colado) {
        match c {
            Colado::Arquivos(v) => self.abrir(v),
            Colado::Imagem(px) => {
                self.voltar_ao_inicio();
                self.fonte = Fonte::Colada;
                let k = id(("colada", self.vez));
                let (medida, alfa) = ((px.l, px.a), transparente(&px));
                self.cores.insert(k, Arc::new(cores::tirar(&px)));
                self.medidas.insert(k, medida);
                self.colada = Some((k, Arc::new(Pronta {
                    px: Arc::new(px), medida, alfa, quadros: 1, pagina: 0, formato: t!("Pasted"), parcial: false, teto: u32::MAX
                })));
            }
            Colado::Nada => self.dizer(t!("There's no image or file to paste")),
        }
    }
    pub(super) fn salvou(&mut self, chave: u64, por_cima: bool, r: Result<Foto, String>) {
        self.salvando = false;
        match r {
            Ok(f) => {
                self.historicos.remove(&chave);
                self.previa = None;
                self.janela = Janela::Nenhuma;
                self.sair_dos_modos();
                if por_cima {
                    self.dizer(t!("Saved over the original"));
                    self.direcao = 0.0;
                } else {
                    self.dizer_com(tf!("Copy saved: {}"; f.nome), t!("Open"), Acao::AbrirCaminho(f.caminho));
                }
                // A lista chega pelo vigia; em seleções soltas não há vigia, então lê de novo aqui.
                self.relistar();
            }
            Err(e) => { self.fechar_ao_salvar = false; if let Janela::Salvar(s) = &mut self.janela { s.erro = Some(e); } else { self.dizer(e); } }
        }
    }
    pub(super) fn apagou(&mut self, foto: Arc<Foto>, r: Result<Option<Apagada>, String>) {
        match r {
            Ok(Some(a)) => {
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
                // Mesmo conteúdo com outro nome: o que já estava carregado e as edições continuam valendo.
                let (a, b) = (de.chave(), nova.chave());
                if let Some(h) = self.historicos.remove(&a) { self.historicos.insert(b, h); }
                if let Some(t) = self.telas.tirar(a) { let n = t.px.dados.len(); self.telas.por(b, t, n); }
                if let Some(t) = self.imagens.tirar(a) { let n = (t.l * t.a * 4.0) as usize; self.imagens.por(b, t, n); }
                if let Some(t) = self.minis.tirar(a) { let n = (t.l * t.a * 4.0) as usize; self.minis.por(b, t, n); }
                if let Some(c) = self.cores.remove(&a) { self.cores.insert(b, c); }
                if let Some(m) = self.medidas.remove(&a) { self.medidas.insert(b, m); }
                if let Some(i) = self.infos.remove(&a) { self.infos.insert(b, i); }
                if let Some(m) = &mut self.mostra { if m.chave == a { m.chave = b; m.foto = Some(nova.clone()); } }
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
