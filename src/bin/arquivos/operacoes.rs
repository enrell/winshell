//! Copiar, mover, renomear, excluir, restaurar e desfazer, pelo mesmo motor do Windows (`IFileOperation`), cada pedido
//! em sua linha de execução. Antes de copiar, um plano decide o que fazer com nomes repetidos; depois, cada passo que
//! deu certo guarda como voltar atrás.
//! `unsafe` aqui: chamadas COM. Os objetos nascem e morrem na mesma linha, e todo texto é copiado.
use super::{compactar, enderecos::*, fundo::*, itens::*, listar, nativo, vigia};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc, Mutex, MutexGuard,
    },
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::Com::*,
        UI::Shell::{PropertiesSystem::*, *},
    },
};
use windows_core::implement;
use winshell::registro::Chave;

/// Um arquivo ou pasta que vai passar por uma operação.
#[derive(Clone, Debug, PartialEq)]
pub struct Alvo {
    pub caminho: PathBuf,
    pub nome: String,
    pub pasta: bool,
    pub tam: u64,
    /// Para o que só o shell conhece: Lixeira e celulares.
    pub pidl: Option<Box<[u8]>>,
}
#[cfg(test)]
thread_local! {
    /// Quantos arquivos esta linha leu. Nos testes, a linha do teste é a da janela.
    pub static LIDOS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// O tamanho de quem ainda não foi lido.
const POR_LER: u64 = u64::MAX;
impl Alvo {
    /// Só o caminho, sem tocar no disco: a linha da janela não pode esperar por ele. Quem trabalha lê o resto.
    pub fn so(p: &Path) -> Alvo {
        Alvo { nome: nome_de(p), pasta: false, tam: POR_LER, caminho: p.into(), pidl: None }
    }
    fn ler(&mut self) {
        if self.tam == POR_LER {
            *self = Alvo::de(&self.caminho);
            // Copiado de dentro da Lixeira, ele tem um nome que só ela entende.
            if let Some(p) = de_onde_veio(&self.caminho) {
                self.nome = nome_de(&p);
            }
        }
    }
    pub fn de(p: &Path) -> Alvo {
        #[cfg(test)]
        LIDOS.set(LIDOS.get() + 1);
        let m = std::fs::metadata(longo(p));
        Alvo {
            nome: nome_de(p),
            pasta: m.as_ref().is_ok_and(|m| m.is_dir()),
            tam: m.map_or(0, |m| m.len()),
            caminho: p.into(),
            pidl: None,
        }
    }
}
fn nome_de(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflito {
    Substituir,
    /// Onde não há Lixeira, com você já sabendo que o antigo some de vez.
    SubstituirDeVez,
    Manter,
    Pular,
}
#[derive(Clone, Debug)]
pub enum Pedido {
    Levar {
        itens: Vec<Alvo>,
        para: PathBuf,
        mover: bool,
        conflito: Option<Conflito>,
    },
    Excluir {
        itens: Vec<Alvo>,
        de_vez: bool,
    },
    Renomear(Vec<(Alvo, String)>),
    Criar {
        em: PathBuf,
        nome: String,
        pasta: bool,
    },
    /// Da Lixeira para o lugar de origem.
    Restaurar(Vec<(Alvo, PathBuf)>),
    Esvaziar(Vec<Alvo>),
    Compactar {
        itens: Vec<Alvo>,
        zip: PathBuf,
    },
    Extrair {
        zip: PathBuf,
        para: PathBuf,
    },
    Atalhos {
        itens: Vec<Alvo>,
        em: PathBuf,
    },
    Desfazer(Vec<Volta>),
    /// Apagar de vez os antigos que a Lixeira não aceitou e dar o nome deles aos novos.
    Trocar(Vec<Troca>),
}
/// Um arquivo que chegou com um nome provisório, ao lado do que ele vai substituir.
#[derive(Clone, Debug, PartialEq)]
pub struct Troca {
    pub novo: PathBuf,
    pub antigo: PathBuf,
}
impl Pedido {
    fn alvos(&mut self) -> Vec<&mut Alvo> {
        match self {
            Pedido::Levar { itens, .. } | Pedido::Excluir { itens, .. } | Pedido::Compactar { itens, .. } | Pedido::Atalhos { itens, .. } => itens.iter_mut().collect(),
            _ => vec![],
        }
    }
    /// As pastas de que o pedido fala, do jeito que vieram.
    fn pastas(&self) -> Vec<PathBuf> {
        let mae = |p: &Path| p.parent().map(Path::to_path_buf);
        let maes = |v: &[Alvo]| v.iter().filter_map(|a| mae(&a.caminho)).collect::<Vec<_>>();
        match self {
            Pedido::Levar { itens, para: em, .. } | Pedido::Atalhos { itens, em } => maes(itens).into_iter().chain([em.clone()]).collect(),
            Pedido::Excluir { itens, .. } | Pedido::Esvaziar(itens) => maes(itens),
            Pedido::Renomear(v) => v.iter().filter_map(|x| mae(&x.0.caminho)).collect(),
            Pedido::Criar { em, .. } => vec![em.clone()],
            Pedido::Restaurar(v) => v.iter().filter_map(|x| mae(&x.1)).collect(),
            Pedido::Compactar { itens, zip } => maes(itens).into_iter().chain(mae(zip)).collect(),
            Pedido::Extrair { zip, para } => mae(zip).into_iter().chain([para.clone()]).collect(),
            Pedido::Desfazer(v) => v
                .iter()
                .flat_map(|v| match v {
                    Volta::Levar { de, para } => [mae(de), mae(para)],
                    Volta::Tirar(p) | Volta::Pasta(p) | Volta::Restaurar { para: p, .. } => [mae(p), None],
                })
                .flatten()
                .collect(),
            Pedido::Trocar(v) => v.iter().filter_map(|t| mae(&t.antigo)).collect(),
        }
    }
    /// O que este pedido tira do lugar. Uma aba aberta lá dentro impediria.
    fn saem(&self) -> Vec<PathBuf> {
        self.saem_de(|a| a.pasta)
    }
    pub fn saem_de(&self, conta: impl Fn(&Alvo) -> bool) -> Vec<PathBuf> {
        match self {
            Pedido::Levar { itens, mover: true, .. } | Pedido::Excluir { itens, .. } => itens.iter().filter(|a| conta(a)).map(|a| a.caminho.clone()).collect(),
            Pedido::Renomear(v) => v.iter().filter(|(a, _)| conta(a)).map(|(a, _)| a.caminho.clone()).collect(),
            Pedido::Desfazer(v) => v
                .iter()
                .filter_map(|v| match v {
                    Volta::Tirar(p) | Volta::Levar { de: p, .. } => Some(p.clone()),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        }
    }
}
/// Como desfazer um passo.
#[derive(Clone, Debug, PartialEq)]
pub enum Volta {
    /// Mandar para a Lixeira o que foi criado.
    Tirar(PathBuf),
    Levar {
        de: PathBuf,
        para: PathBuf,
    },
    Restaurar {
        pidl: Box<[u8]>,
        para: PathBuf,
    },
    /// Refazer uma pasta que ficou vazia e foi removida.
    Pasta(PathBuf),
}
pub struct Conflitos {
    pub pedido: Pedido,
    pub nomes: Vec<String>,
    pub quantos: usize,
    /// Ali, substituir é apagar de vez.
    pub sem_lixeira: bool,
}
#[derive(Default)]
pub struct Resultado {
    pub feitos: usize,
    /// O que nasceu, para selecionar na lista.
    pub criados: Vec<PathBuf>,
    pub voltas: Vec<Volta>,
    pub erros: Vec<(String, String)>,
    pub cancelado: bool,
    /// Não cabem na Lixeira, ou o disco não tem uma.
    pub sem_lixeira: Vec<Alvo>,
    /// Esperam você dizer se o antigo pode sumir de vez.
    pub trocas: Vec<Troca>,
}

/// O que a janela mostra enquanto a operação corre.
#[derive(Default)]
pub struct Andamento {
    pub feito: AtomicU64,
    pub total: AtomicU64,
    pub nome: Mutex<String>,
    pub parar: Parar,
    /// Num pedido que vai em levas: quanto já foi antes desta, quanto ela tem, e a soma de todas.
    leva: Mutex<(u64, u64, u64)>,
}
impl Andamento {
    /// De 0 a 1; -1 enquanto não dá para prever.
    pub fn valor(&self) -> f32 {
        let t = self.total.load(Relaxed);
        if t == 0 {
            -1.0
        } else {
            (self.feito.load(Relaxed) as f32 / t as f32).clamp(0.0, 1.0)
        }
    }
    pub fn por(&self, feito: u64, total: u64) {
        let (antes, dela, soma) = self.leva.lock().map_or((0, 0, 0), |l| *l);
        let (feito, total) = if soma == 0 { (feito, total) } else { (antes + (dela as f64 * (feito as f64 / total.max(1) as f64).min(1.0)) as u64, soma) };
        self.feito.store(feito, Relaxed);
        self.total.store(total, Relaxed);
    }
    pub fn nomear(&self, n: &str) {
        if let Ok(mut m) = self.nome.lock() {
            *m = n.into();
        }
    }
}
/// Começa um pedido. O resultado chega pelo canal, com o número dado. Com uma música sendo largada, espera o arquivo dela ficar livre.
pub fn comecar(id: u32, p: Pedido, canal: Canal, dono: isize, soltando: Option<crate::som::Soltando>) -> Arc<Andamento> {
    let a = Arc::new(Andamento::default());
    let b = a.clone();
    trabalhar("operacao", move || {
        if let Some(s) = soltando {
            s.esperar();
        }
        let o = Obra { a: b, canal: Some(canal.clone()), dono: HWND(dono as _), lixeira: Default::default() };
        // Antes da operação, que pode tirar do lugar as pastas de que o pedido fala.
        let curtas = nomes_curtos(p.pastas());
        match o.fazer(p) {
            Ok(mut r) => {
                como_pedido(&mut r, &curtas);
                canal.mandar(Novidade::Operacao(id, r))
            }
            Err(c) => canal.mandar(Novidade::Conflito(id, c)),
        };
    });
    a
}

pub struct Obra {
    pub a: Arc<Andamento>,
    pub canal: Option<Canal>,
    pub dono: HWND,
    lixeira: RefCell<Lixeira>,
}
impl Obra {
    /// `Err` quando há nomes repetidos e ninguém decidiu ainda: nada foi tocado.
    pub fn fazer(&self, mut p: Pedido) -> std::result::Result<Resultado, Conflitos> {
        let mut r = Resultado::default();
        for a in p.alvos() {
            if self.a.parar.parou() {
                r.cancelado = true;
                return Ok(r);
            }
            a.ler();
        }
        let _licenca = vigia::dar_licenca(p.saem());
        match p {
            Pedido::Levar { itens, para, mover, conflito } => {
                let plano = planejar(&itens, &para, mover, conflito, &self.a.parar);
                // Meio plano não serve para nada, nem para perguntar.
                if self.a.parar.parou() {
                    r.cancelado = true;
                    return Ok(r);
                }
                if conflito.is_none() && plano.repetidos > 0 {
                    let sem_lixeira = !tem_lixeira(&para);
                    return Err(Conflitos { nomes: plano.nomes, quantos: plano.repetidos, sem_lixeira, pedido: Pedido::Levar { itens, para, mover, conflito } });
                }
                self.levar(plano, mover, conflito == Some(Conflito::SubstituirDeVez), &mut r);
            }
            Pedido::Excluir { itens, de_vez } => self.excluir(itens, de_vez, &mut r),
            Pedido::Renomear(v) => {
                let v = v.into_iter().map(|(a, n)| (a.caminho.with_file_name(n.trim_end_matches(['.', ' '])), a)).collect();
                self.renomear(v, false, &mut r);
            }
            Pedido::Criar { em, nome, pasta } => self.criar(&em, &nome, pasta, &mut r),
            Pedido::Restaurar(v) => self.restaurar(v, &mut r),
            Pedido::Esvaziar(v) => {
                if amostra().is_some() {
                    self.excluir(v, true, &mut r);
                } else {
                    let n = v.len();
                    match unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) } {
                        Ok(()) => r.feitos = n,
                        // É assim que o Windows responde quando ela já está vazia.
                        Err(e) if e.code() == E_UNEXPECTED => {}
                        Err(e) => r.erros.push((t!("Recycle Bin").into(), texto_do_erro(&e))),
                    }
                }
            }
            Pedido::Compactar { itens, zip } => {
                let c: Vec<PathBuf> = itens.into_iter().map(|i| i.caminho).collect();
                let feito = compactar::compactar(&c, &zip, &self.a.parar, &mut |f, t, n| self.passo(f, t, n));
                self.do_zip(feito, &mut r);
            }
            Pedido::Extrair { zip, para } => {
                let feito = compactar::extrair(&zip, &para, &mut |f, t, n| self.passo(f, t, n));
                self.do_zip(feito.map(|n| (n, para)), &mut r);
            }
            Pedido::Atalhos { itens, em } => {
                let n = itens.len() as u64;
                for (k, a) in itens.into_iter().enumerate() {
                    if !self.passo(k as u64, n, &a.nome) {
                        break;
                    }
                    match nativo::atalho(&a, &em) {
                        Ok(p) => {
                            r.feitos += 1;
                            r.voltas.push(Volta::Tirar(p.clone()));
                            r.criados.push(p);
                        }
                        Err(e) => r.erros.push((a.nome, motivo(e.code()))),
                    }
                }
            }
            Pedido::Desfazer(v) => self.desfazer(v, &mut r),
            Pedido::Trocar(v) => {
                let onde = self.trocar(&v, true, &mut r);
                for (t, p) in v.into_iter().zip(onde).filter(|(t, p)| t.novo != *p) {
                    r.feitos += 1;
                    r.voltas.push(Volta::Levar { de: p.clone(), para: t.novo });
                    r.criados.push(p);
                }
            }
        }
        r.cancelado |= self.a.parar.parou();
        Ok(r)
    }
    fn continua_preso(&self, p: &Path) -> bool {
        while em_uso(p) {
            if !um_instante(&mut self.lixeira.borrow_mut().esperou, &self.a.parar) {
                return true;
            }
        }
        false
    }
    fn passo(&self, f: u64, t: u64, nome: &str) -> bool {
        self.a.por(f, t);
        self.a.nomear(nome);
        self.acordar();
        !self.a.parar.parou()
    }
    fn acordar(&self) {
        if let Some(c) = &self.canal {
            c.av.avisar();
        }
    }
    fn do_zip(&self, feito: std::result::Result<(usize, PathBuf), compactar::Erro>, r: &mut Resultado) {
        match feito {
            Ok((n, criado)) => {
                r.feitos = n;
                r.voltas.push(Volta::Tirar(criado.clone()));
                r.criados.push(criado);
            }
            Err(compactar::Erro::Cancelado) => r.cancelado = true,
            Err(compactar::Erro::Falha(nome, m)) => r.erros.push((nome, m)),
        }
    }

    fn levar(&self, p: Plano, mover: bool, de_vez: bool, r: &mut Resultado) {
        r.erros.extend(p.erros);
        let verbo = if mover { Verbo::Mover } else { Verbo::Copiar };
        let ordens = |v: Vec<Passo>| v.into_iter().enumerate().map(|(n, p)| Ordem { n, verbo, alvo: p.alvo, para: p.para, nome: p.nome }).collect::<Vec<_>>();
        let mut novos = vec![];
        let mut chegou = |a: Alvo, p: PathBuf, r: &mut Resultado| {
            r.feitos += 1;
            novos.extend(match a.pidl {
                // O que saiu da Lixeira volta para ela, e não para o nome que tinha lá: sem a anotação, ninguém mais o veria.
                _ if !mover || anotacao(&a.caminho).is_some() => Some(Volta::Tirar(p.clone())),
                None => Some(Volta::Levar { de: p.clone(), para: a.caminho }),
                Some(_) => None,
            });
            r.criados.push(p);
        };
        let (trocas, livres): (Vec<_>, Vec<_>) = p.passos.into_iter().partition(|p| p.troca.is_some());
        for f in self.executar(ordens(livres), r) {
            if let Some(p) = f.chegou() {
                chegou(f.ordem.alvo, p, r);
            }
        }
        // O novo chega com um nome provisório, ao lado do antigo, que só sai quando ele já está inteiro: o que falhar no meio deixa os dois.
        let (soma, mut antes) = (trocas.iter().map(|p| p.alvo.tam).sum(), 0);
        for leva in levas(trocas) {
            if r.cancelado || self.a.parar.parou() {
                break;
            }
            let dela = leva.iter().map(|p| p.alvo.tam).sum();
            if let Ok(mut l) = self.a.leva.lock() {
                *l = (antes, dela, soma);
            }
            antes += dela;
            // Aberto em outro programa, o antigo não vai sair: nem adianta trazer o novo.
            let (presos, leva): (Vec<_>, Vec<_>) = leva.into_iter().partition(|p| p.troca.as_deref().is_some_and(|t| self.continua_preso(t)));
            r.erros.extend(presos.into_iter().map(|p| (p.alvo.nome, motivo(EM_USO))));
            let antigos: Vec<_> = leva.iter().filter_map(|p| p.troca.clone()).collect();
            let (mut alvos, mut trocas) = (vec![], vec![]);
            for f in self.executar(ordens(leva), r) {
                if let Some(novo) = f.chegou() {
                    trocas.push(Troca { novo, antigo: antigos[f.ordem.n].clone() });
                    alvos.push(f.ordem.alvo);
                }
            }
            for (a, p) in alvos.into_iter().zip(self.trocar(&trocas, de_vez, r)) {
                chegou(a, p, r);
            }
        }
        if let Ok(mut l) = self.a.leva.lock() {
            *l = (0, 0, 0);
        }
        // Ao desfazer, primeiro sai quem chegou, depois voltam os antigos.
        r.voltas.extend(novos);
        // Pastas que se juntaram a outras ficam vazias depois de mover; de dentro para fora.
        for d in p.limpar.iter().rev() {
            if std::fs::remove_dir(longo(d)).is_ok() {
                r.voltas.push(Volta::Pasta(d.clone()));
            }
        }
    }
    /// Cada novo já está inteiro ao lado do antigo. O antigo vai para a Lixeira e o novo fica com o nome dele; se ela não o aceitar, ele só some
    /// com `de_vez`, e sem isso ficam os dois até você decidir. Devolve onde cada novo ficou.
    fn trocar(&self, v: &[Troca], de_vez: bool, r: &mut Resultado) -> Vec<PathBuf> {
        let mut onde: Vec<PathBuf> = v.iter().map(|t| t.novo.clone()).collect();
        let (mut lixeira, mut ordens) = (self.lixeira.borrow_mut(), vec![]);
        for (n, t) in v.iter().enumerate() {
            // A pergunta pode ter ficado na tela enquanto o novo sumia: sem ele, o antigo não sai.
            if !ha(&t.novo) {
                r.erros.push((Alvo::de(&t.novo).nome, motivo(SEM_ARQUIVO)));
                continue;
            }
            let mut sai = None;
            if ha(&t.antigo) {
                // O novo já chegou: cancelar agora não deixa a troca pela metade.
                let e = match lixeira.guardar(&t.antigo, &Parar::default()) {
                    Ok(pidl) => {
                        r.voltas.push(Volta::Restaurar { pidl, para: t.antigo.clone() });
                        S_OK
                    }
                    Err(e) => e.code(),
                };
                sai = match Recusa::de(e) {
                    _ if e.is_ok() => None,
                    Recusa::SemLixeira if de_vez => Some(Verbo::ExcluirDeVez),
                    Recusa::SemLixeira => {
                        r.trocas.push(t.clone());
                        continue;
                    }
                    Recusa::Permissao if !self.dono.is_invalid() => Some(if de_vez { Verbo::ExcluirDeVez } else { Verbo::Excluir }),
                    _ => {
                        r.erros.push((Alvo::de(&t.antigo).nome, motivo(e)));
                        continue;
                    }
                };
            }
            if sai.is_none() && renomear_sem_trocar(&t.novo, &t.antigo).is_ok() {
                onde[n] = t.antigo.clone();
                continue;
            }
            // Apagar de vez e pedir permissão são com o motor, os dois passos no mesmo pedido.
            let (pasta, nome) = (t.antigo.parent().unwrap_or(Path::new("")), t.antigo.file_name().map(|n| n.to_string_lossy().into_owned()));
            ordens.extend(sai.map(|verbo| Ordem { n: n + v.len(), verbo, alvo: Alvo::de(&t.antigo), para: PathBuf::new(), nome: None }));
            ordens.push(Ordem { n, verbo: Verbo::Renomear, alvo: Alvo::de(&t.novo), para: pasta.into(), nome });
        }
        drop(lixeira);
        let (mut fora, mut faltam) = (HashSet::new(), vec![]);
        for f in self.executar(ordens, r) {
            let (n, nome) = (f.ordem.n % v.len(), f.ordem.verbo == Verbo::Renomear);
            match f.h {
                None if nome && !fora.contains(&n) => faltam.push(n),
                Some(h) if h.is_err() => {
                    fora.insert(n);
                    r.trocas.extend((h == SEM_LIXEIRA).then(|| v[n].clone()));
                }
                _ if nome => onde[n] = f.chegou().unwrap_or_else(|| v[n].novo.clone()),
                _ => r.voltas.extend(f.pidl.map(|pidl| Volta::Restaurar { pidl, para: f.ordem.alvo.caminho })),
            }
        }
        // Um que não sai do lugar interrompe o pedido: os outros seguem sem ele.
        if !r.cancelado && !fora.is_empty() && !faltam.is_empty() {
            let resto: Vec<_> = faltam.iter().map(|n| v[*n].clone()).collect();
            for (n, p) in faltam.into_iter().zip(self.trocar(&resto, de_vez, r)) {
                onde[n] = p;
            }
        }
        onde
    }
    fn excluir(&self, itens: Vec<Alvo>, de_vez: bool, r: &mut Resultado) {
        let itens = sem_os_de_dentro(itens);
        if !de_vez {
            return self.reciclar(itens, r);
        }
        for f in self.executar(Ordem::excluir(itens, Verbo::ExcluirDeVez), r) {
            r.feitos += f.h.is_some_and(|h| h.is_ok()) as usize;
        }
    }
    /// Um por um, pela porta da Lixeira que recusa em vez de apagar. O que ela não aceita volta em `sem_lixeira`, intacto.
    fn reciclar(&self, itens: Vec<Alvo>, r: &mut Resultado) {
        let (mut lixeira, mut negados, n) = (self.lixeira.borrow_mut(), vec![], itens.len() as u64);
        for (k, a) in itens.into_iter().enumerate() {
            if !self.passo(k as u64, n, &a.nome) {
                break;
            }
            // Celulares só existem para o shell, e não têm Lixeira.
            if a.pidl.is_some() && !ha(&a.caminho) {
                r.sem_lixeira.push(a);
                continue;
            }
            match lixeira.guardar(&a.caminho, &self.a.parar) {
                Ok(pidl) => {
                    r.feitos += 1;
                    r.voltas.push(Volta::Restaurar { pidl, para: a.caminho });
                }
                Err(_) if self.a.parar.parou() => break,
                Err(e) => match Recusa::de(e.code()) {
                    Recusa::SemLixeira => r.sem_lixeira.push(a),
                    Recusa::Permissao if !self.dono.is_invalid() => negados.push(a),
                    _ => r.erros.push((a.nome, motivo(e.code()))),
                },
            }
        }
        // Só o motor sabe pedir a permissão de administrador; ali, se algo não couber na Lixeira, é o próprio Windows que pergunta.
        for f in self.executar(Ordem::excluir(negados, Verbo::Excluir), r) {
            if f.h == Some(SEM_LIXEIRA) {
                r.sem_lixeira.push(f.ordem.alvo);
            } else if let Some(pidl) = f.pidl {
                r.feitos += 1;
                r.voltas.push(Volta::Restaurar { pidl, para: f.ordem.alvo.caminho });
            }
        }
        avisar_da_lixeira();
    }
    fn criar(&self, em: &Path, nome: &str, pasta: bool, r: &mut Resultado) {
        let nome = nome_livre(em, nome, pasta);
        let p = em.join(&nome);
        let e = if pasta { std::fs::create_dir(longo(&p)) } else { std::fs::OpenOptions::new().write(true).create_new(true).open(longo(&p)).map(|_| ()) };
        match e {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && !self.dono.is_invalid() => {
                // Só aqui o Windows pergunta se pode usar a conta de administrador.
                let feito = unsafe {
                    self.motor(FOFX_SHOWELEVATIONPROMPT).and_then(|o| {
                        let a = if pasta { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
                        o.NewItem(&objeto(em, None)?, a.0, &HSTRING::from(&nome), None, None::<&IFileOperationProgressSink>)?;
                        o.PerformOperations()
                    })
                };
                if feito.is_err() || !p.exists() {
                    r.erros.push((nome, t!("No permission to create here").into()));
                    return;
                }
            }
            Err(e) => {
                r.erros.push((nome, texto_do_erro(&e.into())));
                return;
            }
        }
        r.feitos = 1;
        r.voltas.push(Volta::Tirar(p.clone()));
        r.criados.push(p);
    }
    fn restaurar(&self, mut v: Vec<(Alvo, PathBuf)>, r: &mut Resultado) {
        let mut ordens = vec![];
        // O nome que a lista mostra pode estar sem a extensão; o anotado na Lixeira é o inteiro.
        for (a, original) in &mut v {
            if let Some(p) = de_onde_veio(&a.caminho) {
                *original = p;
            }
        }
        let mut nomes = Nomes::default();
        for (_, original) in &v {
            nomes.trazidos.insert(igualado(original));
        }
        for (n, (a, original)) in v.into_iter().enumerate() {
            let (Some(pasta), Some(nome)) = (original.parent(), original.file_name()) else { continue };
            // A pasta de origem pode ter sido apagada também.
            if let Err(e) = std::fs::create_dir_all(longo(pasta)) {
                r.erros.push((a.nome, texto_do_erro(&e.into())));
                continue;
            }
            let nome = nomes.livre(pasta, &nome.to_string_lossy(), a.pasta);
            ordens.push(Ordem { n, verbo: Verbo::Restaurar, para: pasta.into(), nome: Some(nome), alvo: a });
        }
        for f in self.executar(ordens, r) {
            let Some(p) = f.chegou() else { continue };
            r.feitos += 1;
            r.voltas.push(Volta::Tirar(p.clone()));
            r.criados.push(p);
        }
    }
    /// Cada um só toma um nome que já está livre: quem quer o nome de outro que também vai mudar espera por ele, e um círculo se abre com um
    /// nome provisório. Quem quer o nome de alguém de fora não muda, ou leva um número quando `numerar`. Devolve onde cada um ficou.
    fn renomear(&self, v: Vec<(PathBuf, Alvo)>, numerar: bool, r: &mut Resultado) -> Vec<PathBuf> {
        let mut agora: Vec<PathBuf> = v.iter().map(|(_, a)| a.caminho.clone()).collect();
        let mut para: Vec<PathBuf> = v.iter().map(|(p, _)| p.clone()).collect();
        let mut faltam: Vec<usize> = (0..v.len()).filter(|i| agora[*i] != para[*i]).collect();
        let mut provisorios = HashSet::new();
        while !faltam.is_empty() && !self.a.parar.parou() {
            let pares: Vec<_> = faltam.iter().map(|i| (igualado(&agora[*i]), igualado(&para[*i]))).collect();
            let vez = quem_pode(&pares, |k| ha(&para[faltam[k]]));
            let mut nomes = Nomes::default();
            nomes.trazidos.extend(pares.iter().map(|p| p.1.clone()));
            let livre = |nomes: &mut Nomes, i: usize, p: &Path| {
                let nome = p.file_name().unwrap_or_default().to_string_lossy();
                p.with_file_name(nomes.livre(p.parent().unwrap_or(p), &nome, v[i].1.pasta))
            };
            let mut ordens: Vec<(usize, PathBuf)> = vez.vao.iter().map(|k| (faltam[*k], para[faltam[*k]].clone())).collect();
            // Só sobrou quem espera em círculo: o primeiro dá licença, com um nome provisório.
            let licenca = ordens.is_empty();
            if licenca {
                ordens.extend(vez.circulo.map(|k| faltam[k]).map(|i| (i, livre(&mut nomes, i, &agora[i]))));
            }
            let fora: Vec<usize> = vez.recusados.iter().map(|k| faltam[*k]).collect();
            for i in &fora {
                if numerar {
                    para[*i] = livre(&mut nomes, *i, &para[*i]);
                } else {
                    r.erros.push((v[*i].1.nome.clone(), t!("something there already has that name").into()));
                }
            }
            faltam.retain(|i| numerar || !fora.contains(i));
            let ordens = ordens.into_iter().map(|(n, p)| Ordem {
                n,
                verbo: Verbo::Renomear,
                nome: p.file_name().map(|n| n.to_string_lossy().into_owned()),
                para: p.parent().unwrap_or(Path::new("")).into(),
                alvo: Alvo { caminho: agora[n].clone(), ..v[n].1.clone() },
            });
            let fins = self.executar(ordens.collect(), r);
            let parado = fora.is_empty() && fins.iter().all(|f| f.h.is_none());
            for f in fins {
                let i = f.ordem.n;
                match f.chegou() {
                    Some(p) => {
                        agora[i] = p;
                        if licenca {
                            provisorios.insert(i);
                        } else {
                            provisorios.remove(&i);
                            faltam.retain(|x| *x != i);
                        }
                    }
                    // Este não sai do lugar; quem esperava o nome dele descobre na próxima volta.
                    None if f.h.is_some() => faltam.retain(|x| *x != i),
                    None => {}
                }
            }
            if r.cancelado || parado {
                break;
            }
        }
        // Quem parou no nome provisório volta ao de antes.
        for i in provisorios {
            if renomear_sem_trocar(&agora[i], &v[i].1.caminho).is_ok() {
                agora[i] = v[i].1.caminho.clone();
            }
        }
        for (i, (_, a)) in v.iter().enumerate().filter(|(i, (_, a))| agora[*i] != a.caminho) {
            if !faltam.contains(&i) {
                r.feitos += 1;
                r.criados.push(agora[i].clone());
            }
            if a.pidl.is_none() {
                r.voltas.push(Volta::Levar { de: agora[i].clone(), para: a.caminho.clone() });
            }
        }
        agora
    }
    /// De trás para a frente, juntando passos iguais em um só pedido. O que não deu para desfazer volta em `voltas`, para tentar de novo, e segura
    /// quem precisava do lugar dele.
    fn desfazer(&self, mut v: Vec<Volta>, r: &mut Resultado) {
        let (mut ficaram, mut ocupados) = (vec![], HashSet::new());
        while let Some(u) = v.pop() {
            let tipo = std::mem::discriminant(&u);
            let mut grupo = vec![u];
            while v.last().is_some_and(|u| std::mem::discriminant(u) == tipo) {
                grupo.extend(v.pop());
            }
            let espera = |u: &Volta| r.cancelado || self.a.parar.parou() || matches!(u, Volta::Levar { para, .. } | Volta::Restaurar { para, .. } if ocupados.contains(&igualado(para)));
            let (mut vao, esperam): (Vec<_>, Vec<_>) = grupo.into_iter().partition(|u| !espera(u));
            ficaram.extend(esperam);
            let mut t = Resultado::default();
            // O que alguém apagou no meio do caminho não volta, e não pode travar a fila para sempre.
            vao.retain(|u| {
                let sumiu = match u {
                    Volta::Levar { de, para } => (!ha(de)).then_some(para),
                    Volta::Restaurar { pidl, para } => (!ha(&onde_esta(pidl))).then_some(para),
                    Volta::Tirar(p) if !ha(p) => return false,
                    _ => None,
                };
                t.erros.extend(sumiu.map(|p| (nome_de(p), motivo(SEM_ARQUIVO))));
                sumiu.is_none()
            });
            self.voltar(&mut vao, &mut t);
            ocupados.extend(vao.iter().chain(&ficaram).filter_map(|u| match u {
                Volta::Tirar(p) | Volta::Levar { de: p, .. } => Some(igualado(p)),
                _ => None,
            }));
            ocupados.extend(t.sem_lixeira.iter().map(|a| igualado(&a.caminho)));
            ficaram.extend(vao);
            r.feitos += t.feitos;
            r.cancelado |= t.cancelado;
            r.criados.append(&mut t.criados);
            r.erros.append(&mut t.erros);
            r.sem_lixeira.append(&mut t.sem_lixeira);
        }
        ficaram.reverse();
        r.voltas = ficaram;
    }
    /// Desfaz passos de um mesmo tipo, e deixa em `v` só os que não deu.
    fn voltar(&self, v: &mut Vec<Volta>, t: &mut Resultado) {
        let (mut tirar, mut restaurar, mut renomear) = (vec![], vec![], vec![]);
        let mut mover = Planejador::novo(true, Some(Conflito::Manter), &self.a.parar);
        for u in v.iter() {
            match u {
                Volta::Tirar(p) => tirar.push(Alvo::de(p)),
                Volta::Restaurar { pidl, para } => restaurar.push((Alvo { nome: nome_de(para), pidl: Some(pidl.clone()), ..Alvo::de(&onde_esta(pidl)) }, para.clone())),
                Volta::Pasta(p) => t.erros.extend(std::fs::create_dir_all(longo(p)).err().map(|e| (nome_de(p), texto_do_erro(&e.into())))),
                Volta::Levar { de, para } => {
                    let (de, para) = (por_extenso(de), por_extenso(para));
                    let pasta = para.parent().unwrap_or(Path::new(""));
                    if de.parent().is_some_and(|d| mesmo(d, pasta)) {
                        renomear.push((para, Alvo::de(&de)));
                    } else if let Err(e) = std::fs::create_dir_all(longo(pasta)) {
                        t.erros.push((nome_de(&para), texto_do_erro(&e.into())));
                    } else {
                        mover.nomes.esperar(pasta, [&nome_de(&para)].into_iter());
                        mover.juntar(Alvo { nome: nome_de(&para), ..Alvo::de(&de) }, pasta, 0);
                    }
                }
            }
        }
        if !tirar.is_empty() {
            self.excluir(tirar, false, t);
        }
        if !restaurar.is_empty() {
            self.restaurar(restaurar, t);
        }
        let de: Vec<PathBuf> = renomear.iter().map(|(_, a)| a.caminho.clone()).collect();
        let onde = self.renomear(renomear, true, t);
        self.levar(mover.p, true, false, t);
        // Quem troca de nome pode ter deixado o antigo para outro; os demais só terminaram se não estão mais lá.
        let mudou: HashMap<String, bool> = de.iter().zip(onde).map(|(de, p)| (igualado(de), *de != p)).collect();
        v.retain(|u| match u {
            // O que a Lixeira não aceita vira pergunta, e é ela que decide.
            Volta::Tirar(p) => ha(p) && !t.sem_lixeira.iter().any(|a| a.caminho == *p),
            Volta::Restaurar { pidl, .. } => ha(&onde_esta(pidl)),
            Volta::Pasta(p) => !ha(p),
            Volta::Levar { de, .. } => !mudou.get(&igualado(&por_extenso(de))).copied().unwrap_or_else(|| !ha(de)),
        });
        t.voltas.clear();
    }

    unsafe fn motor(&self, extra: FILEOPERATION_FLAGS) -> Result<IFileOperation> {
        let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // Entre o plano e a vez de cada um o disco pode mudar: um nome ocupado vira outro nome, nunca um arquivo a menos. E só vai quem foi
        // escolhido: por conta própria o Windows leva (e apaga) junto a pasta de imagens de uma página salva.
        let sempre = FOF_RENAMEONCOLLISION | FOF_NO_CONNECTED_ELEMENTS;
        o.SetOperationFlags(FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_NOCONFIRMMKDIR | sempre | extra)?;
        if !self.dono.is_invalid() {
            o.SetOwnerWindow(self.dono)?;
        }
        Ok(o)
    }
    /// Faz as ordens todas em um só pedido ao Windows, na ordem dada, e devolve a resposta de cada uma. O que falhou já vai para os erros.
    fn executar(&self, ordens: Vec<Ordem>, r: &mut Resultado) -> Vec<Fim> {
        if ordens.is_empty() {
            return vec![];
        }
        let pede = |v: Verbo| ordens.iter().any(|o| o.verbo == v);
        let (recicla, de_vez) = (pede(Verbo::Excluir), pede(Verbo::ExcluirDeVez));
        let de: HashMap<String, usize> = ordens.iter().map(|o| (igualado(&o.alvo.caminho), o.n)).collect();
        // Quem toma o nome de outro precisa que ele saia primeiro: se não sair, nada mais anda.
        let para = ordens.iter().filter(|o| o.verbo == Verbo::Renomear).filter_map(|o| Some((o.n, igualado(&o.para.join(o.nome.as_ref()?)))));
        let esperados = para.filter_map(|(n, p)| de.get(&p).copied().filter(|d| *d != n)).collect();
        let sem_motor = |o: &Ordem| o.alvo.pidl.is_none() && (torto(&o.alvo.caminho) || (o.verbo == Verbo::Renomear && o.nome.as_ref().is_some_and(|n| torto(Path::new(n)))));
        let (tortos, ordens): (Vec<_>, Vec<_>) = ordens.into_iter().partition(sem_motor);
        let conta = Arc::new(Mutex::new(Conta {
            recicla,
            esperados,
            a: self.a.clone(),
            canal: self.canal.clone(),
            ultimo: Instant::now(),
            itens: HashMap::new(),
            fins: tortos.into_iter().map(Ordem::sem_motor).collect(),
            erros: vec![],
            abortei: false,
        }));
        let mut fila = ordens.into_iter();
        let feito = unsafe {
            (|| {
                let mut extra = if de_vez { FILEOPERATION_FLAGS(0) } else { FOF_ALLOWUNDO };
                if recicla {
                    extra |= FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING;
                }
                // Sem janela (nos testes) nunca aparece pergunta do sistema.
                extra |= if self.dono.is_invalid() { FOF_SILENT } else { FOFX_SHOWELEVATIONPROMPT };
                let o = self.motor(extra)?;
                let ouvinte: IFileOperationProgressSink = Ouvinte { c: conta.clone() }.into();
                let quadro: IOperationsProgressDialog = Mostrador { c: conta.clone() }.into();
                o.SetProgressDialog(&quadro)?;
                let aviso = o.Advise(&ouvinte)?;
                let mut destinos: HashMap<PathBuf, IShellItem> = HashMap::new();
                let mut tem = false;
                for x in fila.by_ref() {
                    let r = (|| {
                        let i = objeto(&x.alvo.caminho, x.alvo.pidl.as_deref())?;
                        let nome = x.nome.as_ref().map(HSTRING::from).unwrap_or_default();
                        let nome = if x.nome.is_some() { PCWSTR(nome.as_ptr()) } else { PCWSTR::null() };
                        let destino = match x.verbo {
                            Verbo::Copiar | Verbo::Mover | Verbo::Restaurar => Some(match destinos.get(&x.para) {
                                Some(d) => d.clone(),
                                None => {
                                    let d = objeto(&x.para, None)?;
                                    destinos.insert(x.para.clone(), d.clone());
                                    d
                                }
                            }),
                            _ => None,
                        };
                        match (x.verbo, &destino) {
                            (Verbo::Copiar, Some(d)) => o.CopyItem(&i, d, nome, None::<&IFileOperationProgressSink>)?,
                            (Verbo::Mover | Verbo::Restaurar, Some(d)) => o.MoveItem(&i, d, nome, None::<&IFileOperationProgressSink>)?,
                            (Verbo::Renomear, _) => o.RenameItem(&i, nome, None::<&IFileOperationProgressSink>)?,
                            _ => o.DeleteItem(&i, None::<&IFileOperationProgressSink>)?,
                        }
                        Ok::<_, Error>(nome_shell(&i, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default().to_lowercase())
                    })();
                    match r {
                        Ok(k) => {
                            tem = true;
                            trancar(&conta).itens.insert(k, x);
                        }
                        Err(e) => trancar(&conta).fins.push(Fim { ordem: x, h: Some(e.code()), novo: None, pidl: None }),
                    }
                }
                let r = if tem { o.PerformOperations() } else { Ok(()) };
                let _ = o.Unadvise(aviso);
                r
            })()
        };
        let mut c = trancar(&conta);
        let (mut fins, antes) = (std::mem::take(&mut c.fins), r.erros.len());
        let mut nao = feito.as_ref().is_err_and(|e| cancelou(e.code()));
        r.erros.append(&mut c.erros);
        for f in &mut fins {
            match f.h {
                // Cancelado é como se a vez não tivesse chegado.
                Some(h) if cancelou(h) => (nao, f.h) = (true, None),
                Some(h) if h.is_err() && h != SEM_LIXEIRA => r.erros.push((f.ordem.alvo.nome.clone(), motivo(h))),
                _ => {}
            }
        }
        // Dizer "não" quando o Windows pede a permissão de administrador também é cancelar.
        r.cancelado |= self.a.parar.parou() || (nao && !c.abortei);
        match feito {
            // Cancelar e desviar da Lixeira também chegam como erro; o motivo de verdade já foi anotado.
            Err(e) if !r.cancelado && !c.abortei && r.erros.len() == antes => r.erros.push((String::new(), motivo(e.code()))),
            _ => {}
        }
        fins.iter().filter(|f| f.h.is_some_and(|h| h.is_ok())).for_each(|f| tirar_sobra(&f.ordem.alvo.caminho));
        let mut restam: Vec<Ordem> = c.itens.drain().map(|(_, o)| o).chain(fila).collect();
        restam.sort_by_key(|o| o.n);
        fins.extend(restam.into_iter().map(|ordem| Fim { ordem, h: None, novo: None, pidl: None }));
        fins
    }
}
/// O que a Lixeira não aceita. O motor não tem um aviso para isso quando quem percebe é o ouvinte: fica combinado este.
const SEM_LIXEIRA: HRESULT = COPYENGINE_E_RECYCLE_BIN_NOT_FOUND;
fn cancelou(h: HRESULT) -> bool {
    h == COPYENGINE_E_USER_CANCELLED || h == COPYENGINE_E_CANCELLED || h == ERROR_CANCELLED.to_hresult() || h == E_ABORT
}

/// O item do shell, com os recursos possíveis para caminhos com mais de 260 letras.
pub fn objeto(p: &Path, pidl: Option<&[u8]>) -> Result<IShellItem> {
    // O shell acharia outro arquivo, o que tem o nome sem o ponto.
    if pidl.is_none() && torto(p) {
        return Err(NOME_TORTO.into());
    }
    let s = p.to_string_lossy().replace('/', "\\");
    item_shell(&s, pidl).or_else(|e| {
        if s.len() < 240 {
            return Err(e);
        }
        // O nome curto do mesmo arquivo cabe no limite antigo.
        let mut b = vec![0u16; 32768];
        let n = unsafe { GetShortPathNameW(&largo(p), Some(&mut b)) } as usize;
        if n == 0 || n >= b.len() {
            return Err(e);
        }
        let curto = String::from_utf16_lossy(&b[..n]);
        item_shell(curto.strip_prefix(r"\\?\").unwrap_or(&curto), None).or(Err(e))
    })
}
pub const EM_USO: HRESULT = ERROR_SHARING_VIOLATION.to_hresult();
const SEM_ARQUIVO: HRESULT = ERROR_FILE_NOT_FOUND.to_hresult();
const SEM_PASTA: HRESULT = ERROR_PATH_NOT_FOUND.to_hresult();
pub const JA_EXISTE: HRESULT = ERROR_ALREADY_EXISTS.to_hresult();
const NOME_TORTO: HRESULT = ERROR_BAD_PATHNAME.to_hresult();
/// Em palavras, por que um arquivo não pôde ser tratado.
pub fn motivo(h: HRESULT) -> String {
    let t = match h {
        COPYENGINE_E_SHARING_VIOLATION_SRC | COPYENGINE_E_SHARING_VIOLATION_DEST | EM_USO => t!("another program is using it"),
        COPYENGINE_E_ACCESS_DENIED_SRC | COPYENGINE_E_ACCESS_DENIED_DEST | COPYENGINE_E_REQUIRES_ELEVATION | COPYENGINE_E_ACCESSDENIED_READONLY | E_ACCESSDENIED => {
            t!("no permission")
        }
        COPYENGINE_E_DISK_FULL | COPYENGINE_E_DISK_FULL_CLEAN | COPYENGINE_E_REMOVABLE_FULL => t!("the destination disk is full"),
        COPYENGINE_E_PATH_NOT_FOUND_SRC | COPYENGINE_E_PATH_NOT_FOUND_DEST | SEM_ARQUIVO | SEM_PASTA => t!("it no longer exists"),
        COPYENGINE_E_PATH_TOO_DEEP_SRC | COPYENGINE_E_PATH_TOO_DEEP_DEST | COPYENGINE_E_NEWFILE_NAME_TOO_LONG | COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG => {
            t!("the path would be too long")
        }
        COPYENGINE_E_FILE_TOO_LARGE => t!("it's too big for that disk"),
        COPYENGINE_E_DEST_SUBTREE | COPYENGINE_E_DEST_SAME_TREE => t!("a folder doesn't fit inside itself"),
        COPYENGINE_E_NET_DISCONNECT_SRC | COPYENGINE_E_NET_DISCONNECT_DEST | COPYENGINE_E_CANT_REACH_SOURCE => t!("the connection dropped"),
        COPYENGINE_E_ALREADY_EXISTS_NORMAL | COPYENGINE_E_ALREADY_EXISTS_READONLY | COPYENGINE_E_ALREADY_EXISTS_FOLDER | JA_EXISTE => {
            t!("something there already has that name")
        }
        NOME_TORTO => t!("the name ends in a dot or a space: rename it first"),
        _ => return texto_do_erro(&Error::from_hresult(h)).to_lowercase(),
    };
    t.into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verbo {
    Copiar,
    Mover,
    Renomear,
    Excluir,
    ExcluirDeVez,
    Restaurar,
}
/// Das pastas pedidas por nome curto, o nome inteiro e o curto, a mais funda primeiro.
fn nomes_curtos(pastas: Vec<PathBuf>) -> Vec<(PathBuf, PathBuf)> {
    let mut v: Vec<_> = pastas.into_iter().filter(|p| p.to_string_lossy().contains('~')).map(|p| (por_extenso(&p), p)).filter(|(longa, curta)| longa != curta).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0.as_os_str().len()));
    v.dedup();
    v
}
/// O Windows responde com o nome inteiro das pastas. Quem pediu por um nome curto, como o de `%TEMP%` em muitas contas, recebe o mesmo de
/// volta: sem isso a janela não reconhece o que é dela, e o nome novo, a pasta criada e o que foi copiado ficam sem seleção.
fn como_pedido(r: &mut Resultado, curtas: &[(PathBuf, PathBuf)]) {
    let acertar = |p: &mut PathBuf| {
        let Some((longa, curta)) = curtas.iter().find(|x| dentro(&x.0, p)) else { return };
        let resto: PathBuf = p.components().skip(longa.components().count()).collect();
        *p = if resto.as_os_str().is_empty() { curta.clone() } else { curta.join(resto) };
    };
    r.criados.iter_mut().for_each(acertar);
    for v in &mut r.voltas {
        match v {
            Volta::Levar { de, para } => {
                acertar(de);
                acertar(para);
            }
            Volta::Tirar(p) | Volta::Pasta(p) | Volta::Restaurar { para: p, .. } => acertar(p),
        }
    }
}
/// A pasta sem nomes curtos (`PROGRA~1`): o Windows responde com o nome inteiro, e os dois lados precisam bater.
pub fn por_extenso(p: &Path) -> PathBuf {
    if !p.to_string_lossy().contains('~') {
        return p.into();
    }
    let todo = |q: &Path| {
        let mut b = vec![0u16; 32768];
        let n = unsafe { GetLongPathNameW(&largo(q), Some(&mut b)) } as usize;
        if n == 0 || n > b.len() {
            return None;
        }
        // O prefixo dos caminhos longos é só para falar com o Windows.
        let t = String::from_utf16_lossy(&b[..n]);
        Some(PathBuf::from(match t.strip_prefix(r"\\?\UNC\") {
            Some(rede) => format!(r"\\{rede}"),
            None => t.strip_prefix(r"\\?\").unwrap_or(&t).into(),
        }))
    };
    // Um nome que ainda não existe fica como veio, dentro da pasta por extenso.
    todo(p).or_else(|| Some(todo(p.parent()?)?.join(p.file_name()?))).unwrap_or_else(|| p.into())
}
struct Ordem {
    /// O lugar no pedido, para saber de quem é a resposta.
    n: usize,
    verbo: Verbo,
    alvo: Alvo,
    para: PathBuf,
    nome: Option<String>,
}
impl Ordem {
    /// Para os nomes que o motor não alcança. Mudar o nome e apagar de vez se fazem sem ele; o resto, só depois de mudar o nome.
    fn sem_motor(self) -> Fim {
        let de = &self.alvo.caminho;
        let feito = match (self.verbo, &self.nome) {
            (Verbo::Renomear, Some(n)) => renomear_sem_trocar(de, &self.para.join(n)),
            (Verbo::ExcluirDeVez, _) => apagar(de).map_err(Error::from),
            _ => Err(NOME_TORTO.into()),
        };
        Fim { h: Some(feito.map_or_else(|e| e.code(), |_| S_OK)), ordem: self, novo: None, pidl: None }
    }
    fn excluir(v: Vec<Alvo>, verbo: Verbo) -> Vec<Ordem> {
        v.into_iter().enumerate().map(|(n, alvo)| Ordem { n, verbo, alvo, para: PathBuf::new(), nome: None }).collect()
    }
}
/// A resposta do Windows a uma ordem.
struct Fim {
    ordem: Ordem,
    /// `None`: a vez dela não chegou.
    h: Option<HRESULT>,
    /// Onde ficou. Pode não ser o nome pedido.
    novo: Option<PathBuf>,
    /// Quem ele é na Lixeira.
    pidl: Option<Box<[u8]>>,
}
impl Fim {
    fn chegou(&self) -> Option<PathBuf> {
        let (h, o) = (self.h?, &self.ordem);
        (h.is_ok() && h != COPYENGINE_S_USER_IGNORED).then(|| self.novo.clone().unwrap_or_else(|| o.para.join(o.nome.as_deref().unwrap_or(&o.alvo.nome))))
    }
}
/// Aberto em outro programa de um jeito que não deixa tirar o arquivo do lugar.
fn em_uso(p: &Path) -> bool {
    abrir_para_apagar(p).is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32))
}
fn abrir_para_apagar(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let marcas = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
    std::fs::OpenOptions::new().access_mode(DELETE.0).custom_flags(marcas.0).open(longo(p))
}
/// O Windows recusou `p` porque alguém o segura? De uma pasta com um arquivo aberto dentro ele diz que falta permissão; se ela abre para ser
/// apagada, permissão há.
fn seguram(h: HRESULT, p: &Path) -> bool {
    match h {
        COPYENGINE_E_SHARING_VIOLATION_SRC | COPYENGINE_E_SHARING_VIOLATION_DEST | EM_USO => true,
        _ => matches!(Recusa::de(h), Recusa::Permissao) && p.is_dir() && abrir_para_apagar(p).is_ok(),
    }
}
/// Uma miniatura, o antivírus ou a nossa prévia seguram um arquivo só por um momento. Espera um pouco, e avisa quando a paciência do pedido
/// inteiro acabou: mil arquivos presos de verdade não podem custar mil esperas.
fn um_instante(esperou: &mut u32, parar: &Parar) -> bool {
    *esperou += 1;
    if *esperou > 20 || parar.parou() {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    true
}
/// Uma junção sai sozinha, sem levar o que mostra.
fn apagar(p: &Path) -> std::io::Result<()> {
    let p = longo(p);
    match std::fs::symlink_metadata(&p)? {
        m if m.is_dir() => std::fs::remove_dir_all(p),
        m if m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0 => std::fs::remove_dir(p),
        _ => std::fs::remove_file(p),
    }
}
/// Muda o nome, ou a pasta no mesmo disco. Se já há alguém com o nome novo, falha em vez de passar por cima.
pub fn renomear_sem_trocar(de: &Path, para: &Path) -> Result<()> {
    unsafe { MoveFileExW(&largo(de), &largo(para), MOVE_FILE_FLAGS(0)) }
}

/// O que dá para fazer agora com uma lista de "este nome vira aquele".
#[derive(Debug, Default, PartialEq)]
struct Vez {
    /// Na ordem em que um libera o nome para o outro.
    vao: Vec<usize>,
    /// Querem o nome de alguém que não vai sair.
    recusados: Vec<usize>,
    /// Um dos que esperam em círculo, se houver.
    circulo: Option<usize>,
}
/// `ocupado` diz se o nome que alguém quer já existe no disco.
fn quem_pode(pares: &[(String, String)], ocupado: impl Fn(usize) -> bool) -> Vez {
    let donos: HashMap<&str, usize> = pares.iter().enumerate().map(|(i, p)| (p.0.as_str(), i)).collect();
    let mut pedidos = HashSet::new();
    // Quem vem logo atrás de cada um: um nome só serve a um.
    let mut segue: HashMap<usize, usize> = HashMap::new();
    let (mut livres, mut vez) = (vec![], Vez::default());
    for (i, (de, para)) in pares.iter().enumerate() {
        match donos.get(para.as_str()) {
            _ if !pedidos.insert(para.as_str()) => vez.recusados.push(i),
            // Só mudou de maiúscula para minúscula: o nome "existe", mas é ele mesmo.
            _ if de == para => livres.push(i),
            Some(dono) => {
                segue.insert(*dono, i);
            }
            None if ocupado(i) => vez.recusados.push(i),
            None => livres.push(i),
        }
    }
    for i in livres {
        let mut i = Some(i);
        while let Some(x) = i {
            vez.vao.push(x);
            i = segue.remove(&x);
        }
    }
    let mut k = 0;
    while let Some(x) = vez.recusados.get(k) {
        vez.recusados.extend(segue.remove(x));
        k += 1;
    }
    vez.circulo = segue.into_values().min();
    vez
}
/// O que os dois ouvintes anotam enquanto o Windows trabalha.
struct Conta {
    recicla: bool,
    /// Se um destes não sair do lugar, quem vem depois não pode continuar.
    esperados: HashSet<usize>,
    a: Arc<Andamento>,
    canal: Option<Canal>,
    ultimo: Instant,
    /// As ordens que ainda não têm resposta, pelo caminho do item.
    itens: HashMap<String, Ordem>,
    fins: Vec<Fim>,
    /// O que falhou dentro das pastas.
    erros: Vec<(String, String)>,
    /// Fomos nós que paramos, e não você.
    abortei: bool,
}
/// O Windows chama os ouvintes na mesma linha que pediu a operação; a tranca só existe porque a interface exige.
fn trancar(c: &Mutex<Conta>) -> MutexGuard<'_, Conta> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}
impl Conta {
    fn seguir(&self) -> Result<()> {
        if self.a.parar.parou() {
            Err(Error::from_hresult(COPYENGINE_E_USER_CANCELLED))
        } else {
            Ok(())
        }
    }
    fn acordar(&mut self) {
        // No máximo uns 30 quadros por segundo de aviso.
        if self.ultimo.elapsed().as_millis() < 30 {
            return;
        }
        self.ultimo = Instant::now();
        if let Some(c) = &self.canal {
            c.av.avisar();
        }
    }
    fn abortar(&mut self) -> Result<()> {
        self.abortei = true;
        Err(E_ABORT.into())
    }
    fn acabou(&mut self, item: Ref<IShellItem>, h: HRESULT, novo: Ref<IShellItem>) -> Result<()> {
        let Some(i) = item.as_ref() else { return self.seguir() };
        let k = nome_shell(i, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default();
        if let Some(ordem) = self.itens.remove(&k.to_lowercase()) {
            let caminho = novo.as_ref().and_then(|n| nome_shell(n, SIGDN_FILESYSPATH)).map(PathBuf::from);
            let pidl = novo.as_ref().filter(|_| ordem.verbo == Verbo::Excluir).and_then(|n| Pidl::de_item(n).ok()).map(|p| p.bytes());
            #[cfg(test)]
            RECICLADOS.lock().unwrap_or_else(|e| e.into_inner()).extend(caminho.clone().filter(|_| pidl.is_some()));
            let trava = h.is_err() && self.esperados.contains(&ordem.n);
            self.fins.push(Fim { ordem, h: Some(h), novo: caminho, pidl });
            if trava {
                return self.abortar();
            }
        } else if h.is_err() && !cancelou(h) && self.erros.len() < 200 {
            // Também chegam avisos do que está dentro das pastas; deles só interessa o que falhou.
            let n = Path::new(&k).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.erros.push((n, motivo(h)));
        }
        self.seguir()
    }
}

#[implement(IFileOperationProgressSink)]
struct Ouvinte {
    c: Arc<Mutex<Conta>>,
}
impl IFileOperationProgressSink_Impl for Ouvinte_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        trancar(&self.c).seguir()
    }
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, h: HRESULT, n: Ref<IShellItem>) -> Result<()> {
        self.fim(i, h, n)
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        trancar(&self.c).seguir()
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, h: HRESULT, n: Ref<IShellItem>) -> Result<()> {
        self.fim(i, h, n)
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        trancar(&self.c).seguir()
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, h: HRESULT, n: Ref<IShellItem>) -> Result<()> {
        self.fim(i, h, n)
    }
    fn PreDeleteItem(&self, marcas: u32, i: Ref<IShellItem>) -> Result<()> {
        let mut c = trancar(&self.c);
        c.seguir()?;
        // Sem esta marca o Windows apagaria de vez, em silêncio. Quem decide isso é você.
        if c.recicla && marcas & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            let k = i.as_ref().and_then(|i| nome_shell(i, SIGDN_DESKTOPABSOLUTEPARSING)).unwrap_or_default().to_lowercase();
            if let Some(ordem) = c.itens.remove(&k) {
                c.fins.push(Fim { ordem, h: Some(SEM_LIXEIRA), novo: None, pidl: None });
            }
            return c.abortar();
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, h: HRESULT, n: Ref<IShellItem>) -> Result<()> {
        self.fim(i, h, n)
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, total: u32, feito: u32) -> Result<()> {
        let mut c = trancar(&self.c);
        c.a.por(feito as u64, total as u64);
        c.acordar();
        c.seguir()
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
impl Ouvinte {
    fn fim(&self, i: Ref<IShellItem>, h: HRESULT, n: Ref<IShellItem>) -> Result<()> {
        trancar(&self.c).acabou(i, h, n)
    }
}
/// No lugar da janela de progresso do Windows: os números vão para a nossa.
#[implement(IOperationsProgressDialog)]
struct Mostrador {
    c: Arc<Mutex<Conta>>,
}
impl IOperationsProgressDialog_Impl for Mostrador_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, pontos: u64, total: u64, bytes: u64, de_bytes: u64, _: u64, _: u64) -> Result<()> {
        let mut c = trancar(&self.c);
        if de_bytes > 0 {
            c.a.por(bytes, de_bytes);
        } else {
            c.a.por(pontos, total);
        }
        c.acordar();
        Ok(())
    }
    fn UpdateLocations(&self, _: Ref<IShellItem>, _: Ref<IShellItem>, i: Ref<IShellItem>) -> Result<()> {
        if let Some(n) = i.as_ref().and_then(|i| nome_shell(i, SIGDN_NORMALDISPLAY)) {
            trancar(&self.c).a.nomear(&n);
        }
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        Ok(if trancar(&self.c).a.parar.parou() { PDOPS_CANCELLED } else { PDOPS_RUNNING })
    }
}

// O plano ------------------------------------------------------------------------------------------------------------
#[derive(Debug, PartialEq)]
struct Passo {
    alvo: Alvo,
    para: PathBuf,
    nome: Option<String>,
    /// O arquivo que sai para dar lugar a este, que até lá fica com o nome acima.
    troca: Option<PathBuf>,
}
/// Quem vai substituir vai em levas pequenas: se algo interromper, são poucos os que ficam com o nome provisório; e, onde não há Lixeira, o
/// antigo que sai dá espaço para os próximos.
fn levas(v: Vec<Passo>) -> Vec<Vec<Passo>> {
    let (mut l, mut bytes): (Vec<Vec<Passo>>, u64) = (vec![], 0);
    for p in v {
        if bytes >= 256 << 20 || l.last().is_none_or(|u| u.len() == 32) {
            (bytes, _) = (0, l.push(vec![]));
        }
        bytes += p.alvo.tam;
        l.last_mut().unwrap().push(p);
    }
    l
}
#[derive(Default)]
struct Plano {
    passos: Vec<Passo>,
    limpar: Vec<PathBuf>,
    repetidos: usize,
    nomes: Vec<String>,
    erros: Vec<(String, String)>,
}
/// Nomes que este pedido já prometeu. O disco só sabe deles depois: sem isto, dois itens iguais acabam um por cima do outro.
#[derive(Default)]
struct Nomes {
    dados: HashSet<String>,
    /// Os nomes que os itens já trazem: um número não pode tomar o de nenhum deles.
    trazidos: HashSet<String>,
}
impl Nomes {
    fn esperar<'a>(&mut self, onde: &Path, nomes: impl Iterator<Item = &'a String>) {
        self.trazidos.extend(nomes.map(|n| igualado(&onde.join(n))));
    }
    /// O próprio nome, se ninguém o tem; senão, com um número. Fica prometido.
    fn livre(&mut self, onde: &Path, nome: &str, pasta: bool) -> String {
        let n = numerar(nome, pasta, |n| {
            let (p, c) = (onde.join(n), igualado(&onde.join(n)));
            self.dados.contains(&c) || (n != nome && self.trazidos.contains(&c)) || ha(&p)
        });
        self.dados.insert(igualado(&onde.join(&n)));
        n
    }
}
/// Decide item por item. Pastas com o mesmo nome se juntam; a escolha vale para os arquivos repetidos dentro delas.
fn planejar(itens: &[Alvo], para: &Path, mover: bool, conflito: Option<Conflito>, parar: &Parar) -> Plano {
    let mut x = Planejador::novo(mover, conflito, parar);
    x.nomes.esperar(para, itens.iter().map(|a| &a.nome));
    // O destino e as pastas acima dele, por quem são: uma junção ou uma letra emprestada levam ao mesmo lugar por outro caminho.
    let real = std::fs::canonicalize(longo(para)).unwrap_or_else(|_| para.into());
    let acima: Vec<_> = real.ancestors().map(identidade).collect();
    let mut mae = (Path::new(""), false);
    for a in itens {
        let de = a.caminho.parent().unwrap_or(Path::new(""));
        if mae.0 != de {
            mae = (de, mesmo(de, para) || identidade(de).is_some_and(|i| acima[0] == Some(i)));
        }
        if a.pidl.is_none() && !ha(&a.caminho) {
            x.p.erros.push((a.nome.clone(), motivo(SEM_ARQUIVO)));
            continue;
        }
        let pasta = a.pasta && a.pidl.is_none();
        let nela = || dentro(&a.caminho, para) || (x.leva_dentro(a) && identidade(&a.caminho).is_some_and(|i| acima.contains(&Some(i))));
        if pasta && nela() {
            x.p.erros.push((a.nome.clone(), t!("a folder doesn't fit inside itself").into()));
        } else if !mae.1 {
            x.juntar(a.clone(), para, 0);
        } else if !mover {
            // Colar no mesmo lugar: mover não muda nada; copiar faz outro com um número no nome.
            x.passo(a.clone(), para, None);
        }
    }
    // Por último, os nomes provisórios: assim eles não tomam o número de ninguém.
    for p in x.p.passos.iter_mut().filter(|p| p.troca.is_some()) {
        p.nome = Some(x.nomes.livre(&p.para, &p.alvo.nome, false));
    }
    x.p
}
struct Planejador {
    mover: bool,
    conflito: Option<Conflito>,
    parar: Parar,
    nomes: Nomes,
    p: Plano,
}
impl Planejador {
    fn novo(mover: bool, conflito: Option<Conflito>, parar: &Parar) -> Planejador {
        Planejador { mover, conflito, parar: parar.clone(), nomes: Nomes::default(), p: Plano::default() }
    }
    fn passo(&mut self, a: Alvo, para: &Path, troca: Option<PathBuf>) {
        let nome = if troca.is_some() { a.nome.clone() } else { self.nomes.livre(para, &a.nome, a.pasta) };
        // O nome que chega pode não ser o que ele tem agora: na Lixeira é outro, e ao desfazer ele volta com um número. Dos celulares só se
        // sabe o nome que aparece.
        let agora = if a.pidl.is_some() && anotacao(&a.caminho).is_none() { a.nome.clone() } else { nome_de(&a.caminho) };
        self.p.passos.push(Passo { nome: (nome != agora).then_some(nome), alvo: a, para: para.into(), troca });
    }
    /// Mover uma junção leva só ela; o que ela mostra continua onde está. Copiar leva o que ela mostra.
    fn leva_dentro(&self, a: &Alvo) -> bool {
        !self.mover || !std::fs::symlink_metadata(longo(&a.caminho)).is_ok_and(|m| m.file_type().is_symlink())
    }
    fn juntar(&mut self, a: Alvo, para: &Path, nivel: u32) {
        if self.parar.parou() {
            return;
        }
        let destino = para.join(&a.nome);
        let Ok(m) = std::fs::symlink_metadata(longo(&destino)) else { return self.passo(a, para, None) };
        if a.pasta && m.is_dir() && nivel < 64 && a.pidl.is_none() && self.leva_dentro(&a) {
            let mut filhos = vec![];
            let r = listar::pasta(&a.caminho, &self.parar, &mut |i| {
                filhos.push(Alvo { caminho: a.caminho.join(&i.nome), nome: i.nome, pasta: i.pasta, tam: i.tam, pidl: None });
                true
            });
            if let Err(e) = r {
                self.p.erros.push((a.nome, texto_do_erro(&e).to_lowercase()));
                return;
            }
            if self.mover {
                self.p.limpar.push(a.caminho.clone());
            }
            self.nomes.esperar(&destino, filhos.iter().map(|f| &f.nome));
            for f in filhos {
                self.juntar(f, &destino, nivel + 1);
            }
            return;
        }
        let la_e_pasta = m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        self.p.repetidos += 1;
        if self.p.nomes.len() < 5 {
            self.p.nomes.push(a.nome.clone());
        }
        match self.conflito {
            // Uma pasta nunca substitui um arquivo, nem o contrário: ficam os dois. E um lugar só recebe um: o segundo de mesmo nome leva um número.
            Some(Conflito::Substituir | Conflito::SubstituirDeVez) if !a.pasta && !la_e_pasta && self.nomes.dados.insert(igualado(&destino)) => {
                self.passo(a, para, Some(destino))
            }
            Some(Conflito::Pular) => {}
            _ => self.passo(a, para, None),
        }
    }
}

/// O disco, o número da pasta nele e quando ela nasceu: os mesmos por qualquer caminho até ela. Há redes que não dizem o número.
fn identidade(p: &Path) -> Option<(u32, u64, FILETIME)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    let f = std::fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(longo(p)).ok()?;
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) }.ok()?;
    let n = (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64;
    (n != 0).then_some((i.dwVolumeSerialNumber, n, i.ftCreationTime))
}
/// Cada um uma vez, e sem o que está dentro de uma pasta que também vai: ele já vai com ela.
fn sem_os_de_dentro(v: Vec<Alvo>) -> Vec<Alvo> {
    let todos: HashSet<String> = v.iter().filter(|a| a.pidl.is_none()).map(|a| igualado(&a.caminho)).collect();
    let mut ja = HashSet::new();
    let fica = |a: &Alvo| a.pidl.is_some() || (ja.insert(igualado(&a.caminho)) && !a.caminho.ancestors().skip(1).any(|p| todos.contains(&igualado(p))));
    v.into_iter().filter(fica).collect()
}

// A Lixeira ----------------------------------------------------------------------------------------------------------
/// O motor aceita o pedido de mandar para a Lixeira e, se o item não cabe nela, apaga de vez sem dizer. Por aqui o Windows recusa, e nada muda.
#[derive(Default)]
struct Lixeira {
    lixo: Option<IShellItem>,
    /// A pasta do último item e o disco dela: quase sempre são os do próximo também.
    pasta: Option<(PathBuf, String, ITransferSource)>,
    /// Em cada disco, quanto este pedido já pôs e quanto cabe. Para abrir espaço o Windows apaga de vez os mais antigos da Lixeira, e quando eles
    /// acabam os próximos são os deste mesmo pedido.
    discos: HashMap<String, (u64, u64)>,
    /// Quantas vezes este pedido já esperou alguém soltar um arquivo.
    esperou: u32,
}
impl Lixeira {
    /// Guarda o item inteiro e diz quem ele é lá dentro.
    fn guardar(&mut self, p: &Path, parar: &Parar) -> Result<Box<[u8]>> {
        unsafe {
            let i = objeto(p, None)?;
            if self.lixo.is_none() {
                self.lixo = Some(SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?);
            }
            let pasta = p.parent().unwrap_or(p);
            if self.pasta.as_ref().is_none_or(|(d, ..)| d != pasta) {
                self.pasta = Some((pasta.into(), raiz(p), i.GetParent()?.BindToHandler(None, &BHID_Transfer)?));
            }
            let (Some(lixo), Some((_, disco, origem))) = (&self.lixo, &self.pasta) else { return Err(E_UNEXPECTED.into()) };
            let (posto, cabe) = self.discos.entry(disco.clone()).or_insert_with(|| (0, limite(disco).unwrap_or(u64::MAX)));
            // O que sozinho já não cabe o próprio Windows recusa.
            if *posto > 0 && posto.saturating_add(tamanho(p, parar)) > *cabe {
                return Err(COPYENGINE_E_RECYCLE_SIZE_TOO_BIG.into());
            }
            if parar.parou() {
                return Err(E_ABORT.into());
            }
            let novo = loop {
                match origem.RecycleItem(&i, lixo, 0) {
                    Err(e) if seguram(e.code(), p) => {
                        if !um_instante(&mut self.esperou, parar) {
                            return Err(EM_USO.into());
                        }
                    }
                    r => break r?,
                }
            };
            let la = nome_shell(&novo, SIGDN_FILESYSPATH).map(PathBuf::from);
            *posto = posto.saturating_add(la.as_deref().and_then(tamanho_anotado).unwrap_or(0));
            #[cfg(test)]
            RECICLADOS.lock().unwrap_or_else(|e| e.into_inner()).extend(la);
            Pidl::de_item(&novo).map(|p| p.bytes())
        }
    }
}
/// Quantos bytes a Lixeira deste disco guarda.
fn limite(raiz: &str) -> Option<u64> {
    let mut v = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(raiz), &mut v) }.ok()?;
    let nome = ate_o_zero(&v);
    let id = nome.strip_prefix(r"\\?\Volume")?.trim_end_matches('\\');
    let c = Chave::usuario().abrir(&format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}")).ok()?;
    Some((c.numero("MaxCapacity")? as u64) << 20)
}
/// O tamanho como a Lixeira conta: tudo o que há dentro, sem seguir atalhos de pasta.
fn tamanho(p: &Path, parar: &Parar) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(longo(p)) else { return 0 };
    if !m.is_dir() {
        return m.len();
    }
    let (mut soma, mut faltam, mut espaco) = (0u64, vec![p.to_path_buf()], listar::espaco());
    while let Some(d) = faltam.pop() {
        let _ = listar::cru(&d, &mut espaco, &mut |i| {
            if !i.pasta() {
                soma = soma.saturating_add(i.tam);
            } else if !i.ponte {
                faltam.push(d.join(String::from_utf16_lossy(i.nome)));
            }
            !parar.parou()
        });
    }
    soma
}
/// A raiz do disco em que `p` está, como `C:\`.
fn raiz(p: &Path) -> String {
    let mut v = [0u16; 300];
    let _ = unsafe { GetVolumePathNameW(&largo(p), &mut v) };
    let s = ate_o_zero(&v);
    s.strip_prefix(r"\\?\").map(String::from).unwrap_or(s)
}
fn ate_o_zero(v: &[u16]) -> String {
    String::from_utf16_lossy(v.split(|c| *c == 0).next().unwrap_or_default())
}
/// Pendrives, discos de rede e CDs não têm Lixeira.
fn tem_lixeira(p: &Path) -> bool {
    unsafe { GetDriveTypeW(&HSTRING::from(raiz(p))) == windows::Win32::System::WindowsProgramming::DRIVE_FIXED }
}
/// O que fazer quando a Lixeira não fica com um item.
#[derive(Debug, PartialEq)]
enum Recusa {
    /// Não cabe, ela não aceita o caminho, ou o disco não tem uma.
    SemLixeira,
    Permissao,
    Outra,
}
impl Recusa {
    fn de(h: HRESULT) -> Recusa {
        match h {
            COPYENGINE_E_RECYCLE_UNKNOWN_ERROR
            | COPYENGINE_E_RECYCLE_FORCE_NUKE
            | COPYENGINE_E_RECYCLE_SIZE_TOO_BIG
            | COPYENGINE_E_RECYCLE_PATH_TOO_LONG
            | COPYENGINE_E_RECYCLE_BIN_NOT_FOUND
            | NOME_TORTO
            | E_NOTIMPL
            | E_NOINTERFACE => Recusa::SemLixeira,
            COPYENGINE_E_ACCESS_DENIED_SRC | COPYENGINE_E_ACCESS_DENIED_DEST | COPYENGINE_E_ACCESSDENIED_READONLY | COPYENGINE_E_REQUIRES_ELEVATION | E_ACCESSDENIED => {
                Recusa::Permissao
            }
            _ => Recusa::Outra,
        }
    }
}
/// O ícone e as janelas que mostram a Lixeira: por esta porta ninguém os avisa.
fn avisar_da_lixeira() {
    unsafe {
        let Ok(lixo) = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None) else { return };
        let lixo = Pidl(lixo);
        SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_IDLIST, Some(lixo.0 as _), None);
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_IDLIST, Some(lixo.0 as _), None);
    }
}
/// Na Lixeira cada arquivo vira `$Rabc.txt`, e ao lado fica `$Iabc.txt`, com o tamanho, a data e o caminho de antes.
pub fn anotacao(p: &Path) -> Option<PathBuf> {
    let na_lixeira = p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    let resto = p.file_name()?.to_str()?.strip_prefix("$R").filter(|_| na_lixeira)?;
    Some(p.with_file_name(format!("$I{resto}")))
}
/// Quem sai da Lixeira por aqui deixa a anotação para trás, e ela fica ocupando espaço onde ninguém a vê.
fn tirar_sobra(p: &Path) {
    if let Some(a) = anotacao(p).filter(|_| !ha(p)) {
        let _ = std::fs::remove_file(a);
    }
}
/// Onde está, no disco, um item da Lixeira.
fn onde_esta(pidl: &[u8]) -> PathBuf {
    let i = objeto(Path::new(""), Some(pidl)).ok();
    i.and_then(|i| nome_shell(&i, SIGDN_FILESYSPATH)).map(PathBuf::from).unwrap_or_default()
}
/// O caminho de antes, no que está escrito em um `$I`. A versão 1, até o Windows 8, reserva 260 letras; a 2 diz quantas são.
fn origem_anotada(b: &[u8]) -> Option<PathBuf> {
    let letras = match b.get(..8)? {
        [1, 0, 0, 0, 0, 0, 0, 0] => b.get(24..)?,
        [2, 0, 0, 0, 0, 0, 0, 0] => {
            let n = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize;
            b.get(28..n.checked_mul(2)?.checked_add(28)?)?
        }
        _ => return None,
    };
    let v: Vec<u16> = letras.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(PathBuf::from(String::from_utf16(&v).ok()?)).filter(|p| p.file_name().is_some())
}
/// Onde estava o que a Lixeira guarda em `p`.
fn de_onde_veio(p: &Path) -> Option<PathBuf> {
    origem_anotada(&std::fs::read(anotacao(p)?).ok()?)
}
/// E quanto ele ocupa nela.
fn tamanho_anotado(p: &Path) -> Option<u64> {
    Some(u64::from_le_bytes(std::fs::read(anotacao(p)?).ok()?.get(8..16)?.try_into().ok()?))
}

/// O que os testes mandaram para a Lixeira, pelo nome que tem lá: cada um tira o que é seu.
#[cfg(test)]
static RECICLADOS: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
#[cfg(test)]
mod janela;
#[cfg(test)]
pub mod provas;
