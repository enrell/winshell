//! Os programas da barra: fixados, abertos, a ordem deles e o que cada clique faz.
use super::*;

impl Estado {
    pub fn por_janelas(&mut self, l: Vec<Janela>, frente: isize) -> bool {
        self.piscando.retain(|p| p.0 != frente && l.iter().any(|j| j.h == p.0));
        let frente_mudou = self.frente != frente;
        self.frente = frente;
        if l == self.janelas {
            return frente_mudou;
        }
        self.janelas = l;
        self.montar();
        // Era a última janela dele, fechada pela própria prévia: não sobrou o que mostrar, e uma prévia esquecida segura a barra à mostra.
        if self.previa.aberta && self.previa.rotulo.is_none() && self.vaga(&self.previa.chave).is_none() {
            self.previa = Previa::default();
            self.mudou = true;
        }
        if self.painel == Some(Painel::Iniciar) {
            self.juntar_busca();
        }
        true
    }
    /// Junta fixados e janelas abertas. Cada programa guarda o lugar em que apareceu.
    pub fn montar(&mut self) {
        let mut v: Vec<Vaga> = vec![];
        for f in &self.fixos {
            if v.iter().all(|x| x.app.chave != f.chave) {
                v.push(Vaga { app: f.clone(), fixo: true, janelas: vec![] });
            }
        }
        let mut pedir = vec![];
        for j in &self.janelas {
            if let Some(x) = v.iter_mut().find(|x| x.app.chave == j.chave) {
                x.janelas.push(j.clone());
                continue;
            }
            let app = self.entrada_de(&j.chave, &j.titulo, &mut pedir);
            v.push(Vaga { app, fixo: false, janelas: vec![j.clone()] });
        }
        self.ordem.retain(|c| v.iter().any(|x| x.app.chave == *c));
        for x in &v {
            if !self.ordem.contains(&x.app.chave) {
                self.ordem.push(x.app.chave.clone());
            }
        }
        v.sort_by_key(|x| self.ordem.iter().position(|c| *c == x.app.chave));
        self.vagas = v;
        for c in pedir {
            self.nomes.insert(c.clone(), String::new());
            if self.amostra {
                continue;
            }
            let k = self.correio.clone();
            self.oficinas.leitura.fazer(move || {
                if let Some(nome) = apps::descricao(&c) {
                    k.mandar(Novidade::Nome { chave: c, nome });
                }
            });
        }
    }
    /// Programa que não está no menu Iniciar: o nome vem do próprio executável.
    pub(super) fn entrada_de(&self, chave: &str, titulo: &str, pedir: &mut Vec<String>) -> Entrada {
        if let Some(e) = self.catalogo.iter().find(|e| e.chave == chave) {
            return e.clone();
        }
        let arquivo = || std::path::Path::new(chave).file_stem().map_or(titulo.to_string(), |s| s.to_string_lossy().into_owned());
        let nome = match self.nomes.get(chave) {
            Some(n) if !n.is_empty() => n.clone(),
            Some(_) => arquivo(),
            None => {
                if chave.ends_with(".exe") {
                    pedir.push(chave.into());
                    arquivo()
                } else {
                    titulo.to_string()
                }
            }
        };
        Entrada { chave: chave.into(), nome, abrir: apps::alvo_da_chave(chave) }
    }
    pub fn vaga(&self, chave: &str) -> Option<&Vaga> {
        self.vagas.iter().find(|v| v.app.chave == chave)
    }
    /// Durante o arraste: põe o programa na posição `para`.
    pub fn mover_vaga(&mut self, chave: &str, para: usize) {
        let Some(de) = self.ordem.iter().position(|c| c == chave) else { return };
        let c = self.ordem.remove(de);
        self.ordem.insert(para.min(self.ordem.len()), c);
        let ordem = &self.ordem;
        self.vagas.sort_by_key(|x| ordem.iter().position(|c| *c == x.app.chave));
    }
    /// Fim do arraste: a ordem dos fixados é a que está na tela.
    pub fn guardar_ordem(&mut self) {
        let ordem = self.ordem.clone();
        let mut f = self.fixos.clone();
        f.sort_by_key(|f| ordem.iter().position(|c| *c == f.chave));
        if f != self.fixos {
            self.fixos = f;
            self.guardar_fixos();
        }
    }
    pub(super) fn guardar_fixos(&mut self) {
        self.fixos_guardados = true;
        let t = apps::para_texto(&self.fixos);
        self.guardar("Fixados", t);
    }
    pub fn e_fixo(&self, chave: &str) -> bool {
        self.fixos.iter().any(|f| f.chave == chave)
    }
    pub fn fixar(&mut self, e: &Entrada, sim: bool) {
        self.fixos.retain(|f| f.chave != e.chave);
        if sim {
            self.fixos.push(e.clone());
        }
        self.guardar_fixos();
        self.montar();
        self.mudou = true;
    }
    /// Conta a abertura de um programa da lista. `alvo` é o que se abriu ou o executável: um preso na barra pode apontar para o atalho.
    pub fn contar_uso(&mut self, alvo: &str) {
        let chave = alvo.to_lowercase();
        let Some(e) = self.catalogo.iter().find(|e| e.abrir == alvo).or_else(|| self.catalogo.iter().find(|e| e.chave == chave)) else { return };
        let abrir = e.abrir.clone();
        self.habito.abriu(&abrir, tempo::agora().data.dias());
        self.guardar_habito();
    }
    pub(crate) fn guardar_habito(&mut self) {
        let t = self.habito.para_texto(tempo::agora().data.dias());
        self.guardar("Habito", t);
    }
    /// Todos os programas, dos mais abertos para os menos. Entre os que empatam vale a ordem alfabética, com manuais e desinstaladores no fim.
    pub fn mais_usados(&self) -> Vec<(f32, &Entrada)> {
        let hoje = tempo::agora().data.dias();
        let mut v: Vec<_> = self.catalogo.iter().map(|e| (self.habito.uso(&e.abrir, hoje), e)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| apps::acessorio(a.1).cmp(&apps::acessorio(b.1))));
        v
    }
    pub fn contar_entrada(&mut self, e: &Entrada) {
        let na_lista = self.catalogo.iter().any(|x| x.abrir == e.abrir);
        self.contar_uso(if na_lista { &e.abrir } else { &e.chave });
    }
    pub fn abrir_app(&mut self, e: &Entrada, admin: bool) {
        self.contar_entrada(e);
        self.agir(Acao::Abrir { alvo: e.abrir.clone(), admin });
    }
    /// Próxima janela do grupo, a partir da que está na frente.
    pub fn alternar(&mut self, chave: &str, passo: i32) {
        let Some(v) = self.vaga(chave) else { return };
        let n = v.janelas.len() as i32;
        if n == 0 {
            return;
        }
        let i = match v.janelas.iter().position(|j| j.h == self.frente) {
            Some(i) => (i as i32 + passo).rem_euclid(n),
            None => v.janelas.iter().enumerate().min_by_key(|(_, j)| j.z).map_or(0, |x| x.0 as i32),
        };
        let h = v.janelas[i as usize].h;
        self.agir(Acao::Trazer(h));
    }
    /// O clique comum: abre, traz, minimiza ou passa para a próxima janela.
    pub fn acionar(&mut self, chave: &str) {
        let Some(v) = self.vaga(chave).cloned() else { return };
        match &v.janelas[..] {
            [] => self.abrir_app(&v.app, false),
            [j] if j.h == self.frente => self.agir(Acao::Minimizar(j.h)),
            _ => self.alternar(chave, 1),
        }
    }
}
