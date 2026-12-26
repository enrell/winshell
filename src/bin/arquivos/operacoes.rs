//! Copiar, mover, renomear, excluir, restaurar e desfazer, pelo mesmo motor do Windows (`IFileOperation`), cada pedido
//! em sua linha de execução. Antes de copiar, um plano decide o que fazer com nomes repetidos; depois, cada passo que
//! deu certo guarda como voltar atrás.
//! `unsafe` aqui: chamadas COM. Os objetos nascem e morrem na mesma linha, e todo texto é copiado.
use super::{compactar, enderecos::*, fundo::*, itens::*, listar};
use std::{
    collections::HashMap,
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
impl Alvo {
    pub fn de(p: &Path) -> Alvo {
        let m = std::fs::metadata(longo(p));
        Alvo {
            nome: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            pasta: m.as_ref().is_ok_and(|m| m.is_dir()),
            tam: m.map_or(0, |m| m.len()),
            caminho: p.into(),
            pidl: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflito {
    Substituir,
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
    Desfazer(Vec<Volta>),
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
}

/// O que a janela mostra enquanto a operação corre.
#[derive(Default)]
pub struct Andamento {
    pub feito: AtomicU64,
    pub total: AtomicU64,
    pub nome: Mutex<String>,
    pub parar: Parar,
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
        self.feito.store(feito, Relaxed);
        self.total.store(total, Relaxed);
    }
    pub fn nomear(&self, n: &str) {
        if let Ok(mut m) = self.nome.lock() {
            *m = n.into();
        }
    }
}
/// Começa um pedido. O resultado chega pelo canal, com o número dado.
pub fn comecar(id: u32, p: Pedido, canal: Canal, dono: isize) -> Arc<Andamento> {
    let a = Arc::new(Andamento::default());
    let b = a.clone();
    trabalhar("operacao", move || {
        let o = Obra { a: b, canal: Some(canal.clone()), dono: HWND(dono as _) };
        match o.fazer(p) {
            Ok(r) => canal.mandar(Novidade::Operacao(id, r)),
            Err(c) => canal.mandar(Novidade::Conflito(id, c)),
        };
    });
    a
}

pub struct Obra {
    pub a: Arc<Andamento>,
    pub canal: Option<Canal>,
    pub dono: HWND,
}
impl Obra {
    /// `Err` quando há nomes repetidos e ninguém decidiu ainda: nada foi tocado.
    pub fn fazer(&self, p: Pedido) -> std::result::Result<Resultado, Conflitos> {
        let mut r = Resultado::default();
        match p {
            Pedido::Levar { itens, para, mover, conflito } => {
                let plano = planejar(&itens, &para, mover, conflito);
                if conflito.is_none() && plano.repetidos > 0 {
                    return Err(Conflitos { nomes: plano.nomes, quantos: plano.repetidos, pedido: Pedido::Levar { itens, para, mover, conflito: None } });
                }
                self.levar(plano, mover, &mut r);
            }
            Pedido::Excluir { itens, de_vez } => self.excluir(itens, de_vez, &mut r),
            Pedido::Renomear(v) => {
                let v = v.into_iter().map(|(a, n)| Ordem { para: a.caminho.parent().unwrap_or(Path::new("")).into(), nome: Some(n), alvo: a }).collect();
                self.executar(v, Verbo::Renomear, &mut r);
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
                let feito = compactar::compactar(&c, &zip, &mut |f, t, n| self.passo(f, t, n));
                self.do_zip(feito.map(|n| (n, vec![zip])), &mut r);
            }
            Pedido::Extrair { zip, para } => {
                let feito = compactar::extrair(&zip, &para, &mut |f, t, n| self.passo(f, t, n));
                self.do_zip(feito.map(|n| (n, vec![para])), &mut r);
            }
            Pedido::Desfazer(v) => self.desfazer(v, &mut r),
        }
        r.cancelado |= self.a.parar.parou();
        Ok(r)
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
    fn do_zip(&self, feito: std::result::Result<(usize, Vec<PathBuf>), compactar::Erro>, r: &mut Resultado) {
        match feito {
            Ok((n, criados)) => {
                r.feitos = n;
                r.voltas = criados.iter().cloned().map(Volta::Tirar).collect();
                r.criados = criados;
            }
            Err(compactar::Erro::Cancelado) => r.cancelado = true,
            Err(compactar::Erro::Falha(nome, m)) => r.erros.push((nome, m)),
        }
    }

    fn levar(&self, p: Plano, mover: bool, r: &mut Resultado) {
        for (n, m) in p.erros {
            r.erros.push((n, m));
        }
        // O arquivo antigo vai para a Lixeira em vez de sumir: assim "substituir" também pode ser desfeito.
        let trocas: Vec<Alvo> = p.passos.iter().filter_map(|p| p.troca.as_deref().map(Alvo::de)).collect();
        if !trocas.is_empty() {
            let mut antes = Resultado::default();
            self.excluir(trocas, false, &mut antes);
            r.voltas.append(&mut antes.voltas);
            if antes.cancelado {
                r.cancelado = true;
                return;
            }
        }
        for d in &p.novas_pastas {
            if std::fs::create_dir(longo(d)).is_ok() {
                r.voltas.push(Volta::Tirar(d.clone()));
            }
        }
        let v = p.passos.into_iter().map(|p| Ordem { alvo: p.alvo, para: p.para, nome: p.nome }).collect();
        self.executar(v, if mover { Verbo::Mover } else { Verbo::Copiar }, r);
        // Pastas que se juntaram a outras ficam vazias depois de mover; de dentro para fora.
        for d in p.limpar.iter().rev() {
            if std::fs::remove_dir(longo(d)).is_ok() {
                r.voltas.push(Volta::Pasta(d.clone()));
            }
        }
    }
    fn excluir(&self, itens: Vec<Alvo>, de_vez: bool, r: &mut Resultado) {
        let ordens = |v: Vec<Alvo>| v.into_iter().map(|alvo| Ordem { para: PathBuf::new(), nome: None, alvo }).collect::<Vec<_>>();
        let mut resta = itens;
        // Um item que não cabe na Lixeira interrompe o Windows no meio: tira ele e continua com os outros.
        while !resta.is_empty() && !self.a.parar.parou() {
            let antes = r.sem_lixeira.len();
            let vistos = self.executar(ordens(resta.clone()), if de_vez { Verbo::ExcluirDeVez } else { Verbo::Excluir }, r);
            if r.sem_lixeira.len() == antes {
                break;
            }
            let fora = r.sem_lixeira[antes..].to_vec();
            resta.retain(|a| !fora.contains(a) && !vistos.contains(&a.caminho));
        }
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
    fn restaurar(&self, v: Vec<(Alvo, PathBuf)>, r: &mut Resultado) {
        let mut ordens = vec![];
        for (a, original) in v {
            let (Some(pasta), Some(nome)) = (original.parent(), original.file_name()) else { continue };
            // A pasta de origem pode ter sido apagada também.
            if let Err(e) = std::fs::create_dir_all(longo(pasta)) {
                r.erros.push((a.nome, texto_do_erro(&e.into())));
                continue;
            }
            let nome = nome_livre(pasta, &nome.to_string_lossy(), a.pasta);
            ordens.push(Ordem { para: pasta.into(), nome: Some(nome), alvo: a });
        }
        self.executar(ordens, Verbo::Restaurar, r);
    }
    fn desfazer(&self, mut v: Vec<Volta>, r: &mut Resultado) {
        // De trás para a frente, juntando passos iguais em um só pedido.
        while let Some(u) = v.pop() {
            if self.a.parar.parou() {
                break;
            }
            match u {
                Volta::Pasta(p) => {
                    let _ = std::fs::create_dir_all(longo(&p));
                }
                Volta::Tirar(p) => {
                    let mut l = vec![Alvo::de(&p)];
                    while let Some(Volta::Tirar(p)) = v.last() {
                        l.push(Alvo::de(p));
                        v.pop();
                    }
                    l.retain(|a| a.caminho.symlink_metadata().is_ok() || longo(&a.caminho).exists());
                    let mut t = Resultado::default();
                    self.excluir(l, false, &mut t);
                    r.feitos += t.feitos;
                    r.erros.append(&mut t.erros);
                    r.sem_lixeira.append(&mut t.sem_lixeira);
                }
                Volta::Levar { de, para } => {
                    let ordem = |de: &Path, para: &Path| {
                        let (de, para) = (&*por_extenso(de), &*por_extenso(para));
                        let pasta = para.parent().unwrap_or(Path::new(""));
                        let alvo = Alvo::de(de);
                        // Só mudou de maiúscula para minúscula: o nome "existe", mas é o próprio arquivo.
                        let nome = para.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let nome = if mesmo(de, para) { nome } else { nome_livre(pasta, &nome, alvo.pasta) };
                        Ordem { para: pasta.into(), nome: Some(nome), alvo }
                    };
                    let mut l = vec![ordem(&de, &para)];
                    while let Some(Volta::Levar { de, para }) = v.last() {
                        l.push(ordem(de, para));
                        v.pop();
                    }
                    let mut t = Resultado::default();
                    let (renomear, mover): (Vec<_>, Vec<_>) = l.into_iter().partition(|o| o.alvo.caminho.parent().is_some_and(|p| mesmo(p, &o.para)));
                    self.executar(renomear, Verbo::Renomear, &mut t);
                    self.executar(mover, Verbo::Mover, &mut t);
                    r.feitos += t.feitos;
                    r.criados.append(&mut t.criados);
                    r.erros.append(&mut t.erros);
                }
                Volta::Restaurar { pidl, para } => {
                    let alvo = |pidl: Box<[u8]>, p: &Path| {
                        (
                            Alvo {
                                caminho: p.into(),
                                nome: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                                pasta: false,
                                tam: 0,
                                pidl: Some(pidl),
                            },
                            p.to_path_buf(),
                        )
                    };
                    let mut l = vec![alvo(pidl, &para)];
                    while let Some(Volta::Restaurar { pidl, para }) = v.last() {
                        l.push(alvo(pidl.clone(), para));
                        v.pop();
                    }
                    let mut t = Resultado::default();
                    self.restaurar(l, &mut t);
                    r.feitos += t.feitos;
                    r.criados.append(&mut t.criados);
                    r.erros.append(&mut t.erros);
                }
            }
        }
    }

    unsafe fn motor(&self, extra: FILEOPERATION_FLAGS) -> Result<IFileOperation> {
        let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        o.SetOperationFlags(FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_NOCONFIRMMKDIR | extra)?;
        if !self.dono.is_invalid() {
            o.SetOwnerWindow(self.dono)?;
        }
        Ok(o)
    }
    /// Faz as ordens todas em um só pedido ao Windows. Devolve os caminhos de que ele deu notícia.
    fn executar(&self, ordens: Vec<Ordem>, verbo: Verbo, r: &mut Resultado) -> Vec<PathBuf> {
        if ordens.is_empty() {
            return vec![];
        }
        let conta = Arc::new(Mutex::new(Conta {
            verbo,
            a: self.a.clone(),
            canal: self.canal.clone(),
            ultimo: Instant::now(),
            itens: HashMap::new(),
            r: std::mem::take(r),
            vistos: vec![],
        }));
        let feito = unsafe {
            (|| {
                let mut extra = match verbo {
                    Verbo::Excluir => FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE,
                    Verbo::ExcluirDeVez => FILEOPERATION_FLAGS(0),
                    _ => FOF_ALLOWUNDO,
                };
                // Sem janela (nos testes) nunca aparece pergunta do sistema.
                if self.dono.is_invalid() {
                    extra |= FOF_SILENT;
                } else {
                    extra |= FOFX_SHOWELEVATIONPROMPT;
                }
                let o = self.motor(extra)?;
                let ouvinte: IFileOperationProgressSink = Ouvinte { c: conta.clone() }.into();
                let quadro: IOperationsProgressDialog = Mostrador { c: conta.clone() }.into();
                o.SetProgressDialog(&quadro)?;
                let aviso = o.Advise(&ouvinte)?;
                let mut destinos: HashMap<PathBuf, IShellItem> = HashMap::new();
                let mut tem = false;
                for x in ordens {
                    let r = (|| {
                        let i = objeto(&x.alvo.caminho, x.alvo.pidl.as_deref())?;
                        let nome = x.nome.as_ref().map(HSTRING::from).unwrap_or_default();
                        let nome = if x.nome.is_some() { PCWSTR(nome.as_ptr()) } else { PCWSTR::null() };
                        let destino = match verbo {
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
                        match (verbo, &destino) {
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
                        Err(e) => trancar(&conta).r.erros.push((x.alvo.nome, motivo(e.code()))),
                    }
                }
                if tem {
                    o.PerformOperations()?;
                }
                o.Unadvise(aviso)?;
                if o.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool()) && self.a.parar.parou() {
                    trancar(&conta).r.cancelado = true;
                }
                Ok::<_, Error>(())
            })()
        };
        let mut c = trancar(&conta);
        *r = std::mem::take(&mut c.r);
        if let Err(e) = feito {
            // Cancelar e desviar da Lixeira também chegam como erro; o motivo de verdade já foi anotado.
            if !self.a.parar.parou() && r.sem_lixeira.is_empty() && r.erros.is_empty() && !cancelou(e.code()) {
                r.erros.push((String::new(), motivo(e.code())));
            }
        }
        std::mem::take(&mut c.vistos)
    }
}
fn cancelou(h: HRESULT) -> bool {
    h == COPYENGINE_E_USER_CANCELLED || h == COPYENGINE_E_CANCELLED || h == ERROR_CANCELLED.to_hresult() || h == E_ABORT
}

/// O item do shell, com os recursos possíveis para caminhos com mais de 260 letras.
pub fn objeto(p: &Path, pidl: Option<&[u8]>) -> Result<IShellItem> {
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
/// Em palavras, por que um arquivo não pôde ser tratado.
pub fn motivo(h: HRESULT) -> String {
    let t = match h {
        COPYENGINE_E_SHARING_VIOLATION_SRC | COPYENGINE_E_SHARING_VIOLATION_DEST => t!("another program is using it"),
        COPYENGINE_E_ACCESS_DENIED_SRC | COPYENGINE_E_ACCESS_DENIED_DEST | COPYENGINE_E_REQUIRES_ELEVATION | COPYENGINE_E_ACCESSDENIED_READONLY => {
            t!("no permission")
        }
        COPYENGINE_E_DISK_FULL | COPYENGINE_E_DISK_FULL_CLEAN | COPYENGINE_E_REMOVABLE_FULL => t!("the destination disk is full"),
        COPYENGINE_E_PATH_NOT_FOUND_SRC | COPYENGINE_E_PATH_NOT_FOUND_DEST => t!("it no longer exists"),
        COPYENGINE_E_PATH_TOO_DEEP_SRC | COPYENGINE_E_PATH_TOO_DEEP_DEST | COPYENGINE_E_NEWFILE_NAME_TOO_LONG | COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG => {
            t!("the path would be too long")
        }
        COPYENGINE_E_FILE_TOO_LARGE => t!("it's too big for that disk"),
        COPYENGINE_E_DEST_SUBTREE | COPYENGINE_E_DEST_SAME_TREE => t!("a folder doesn't fit inside itself"),
        COPYENGINE_E_NET_DISCONNECT_SRC | COPYENGINE_E_NET_DISCONNECT_DEST | COPYENGINE_E_CANT_REACH_SOURCE => t!("the connection dropped"),
        COPYENGINE_E_ALREADY_EXISTS_NORMAL | COPYENGINE_E_ALREADY_EXISTS_READONLY | COPYENGINE_E_ALREADY_EXISTS_FOLDER => t!("something there already has that name"),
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
/// A pasta sem nomes curtos (`PROGRA~1`): o Windows responde com o nome inteiro, e os dois lados precisam bater.
fn por_extenso(p: &Path) -> PathBuf {
    let (Some(pasta), Some(nome)) = (p.parent().filter(|d| d.to_string_lossy().contains('~')), p.file_name()) else { return p.into() };
    let mut b = vec![0u16; 32768];
    let n = unsafe { GetLongPathNameW(&largo(pasta), Some(&mut b)) } as usize;
    if n == 0 || n > b.len() { p.into() } else { PathBuf::from(String::from_utf16_lossy(&b[..n])).join(nome) }
}
struct Ordem {
    alvo: Alvo,
    para: PathBuf,
    nome: Option<String>,
}
/// O que os dois ouvintes anotam enquanto o Windows trabalha.
struct Conta {
    verbo: Verbo,
    a: Arc<Andamento>,
    canal: Option<Canal>,
    ultimo: Instant,
    itens: HashMap<String, Ordem>,
    r: Resultado,
    vistos: Vec<PathBuf>,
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
    fn acabou(&mut self, item: Ref<IShellItem>, h: HRESULT, novo: Ref<IShellItem>) {
        let Some(i) = item.as_ref() else { return };
        let k = nome_shell(i, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default();
        if h.is_err() {
            if !cancelou(h) && self.r.erros.len() < 200 {
                let n = Path::new(&k).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let n = self.itens.get(&k.to_lowercase()).map_or(n, |o| o.alvo.nome.clone());
                self.r.erros.push((n, motivo(h)));
            }
            return;
        }
        // Também chegam avisos do que está dentro das pastas; só interessa o que foi pedido.
        let Some(o) = self.itens.remove(&k.to_lowercase()) else { return };
        self.vistos.push(o.alvo.caminho.clone());
        if h == COPYENGINE_S_USER_IGNORED {
            return;
        }
        self.r.feitos += 1;
        let novo = novo.as_ref();
        let caminho = novo.and_then(|n| nome_shell(n, SIGDN_FILESYSPATH)).map(PathBuf::from);
        match self.verbo {
            Verbo::Copiar | Verbo::Restaurar => {
                let p = caminho.unwrap_or_else(|| o.para.join(o.nome.as_deref().unwrap_or(&o.alvo.nome)));
                self.r.voltas.push(Volta::Tirar(p.clone()));
                self.r.criados.push(p);
            }
            Verbo::Mover | Verbo::Renomear => {
                let p = caminho.unwrap_or_else(|| o.para.join(o.nome.as_deref().unwrap_or(&o.alvo.nome)));
                if o.alvo.pidl.is_none() {
                    self.r.voltas.push(Volta::Levar { de: p.clone(), para: o.alvo.caminho });
                }
                self.r.criados.push(p);
            }
            Verbo::Excluir => {
                if let Some(p) = novo.and_then(|n| Pidl::de_item(n).ok()) {
                    self.r.voltas.push(Volta::Restaurar { pidl: p.bytes(), para: o.alvo.caminho });
                }
            }
            Verbo::ExcluirDeVez => {}
        }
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
        if c.verbo == Verbo::Excluir && marcas & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            let k = i.as_ref().and_then(|i| nome_shell(i, SIGDN_DESKTOPABSOLUTEPARSING)).unwrap_or_default().to_lowercase();
            if let Some(o) = c.itens.remove(&k) {
                c.r.sem_lixeira.push(o.alvo);
            }
            return Err(Error::from_hresult(E_ABORT));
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
        let mut c = trancar(&self.c);
        c.acabou(i, h, n);
        c.seguir()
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
    /// O arquivo que sai para dar lugar a este.
    troca: Option<PathBuf>,
}
#[derive(Default)]
struct Plano {
    passos: Vec<Passo>,
    novas_pastas: Vec<PathBuf>,
    limpar: Vec<PathBuf>,
    repetidos: usize,
    nomes: Vec<String>,
    erros: Vec<(String, String)>,
}
/// Decide item por item. Pastas com o mesmo nome se juntam; a escolha vale para os arquivos repetidos dentro delas.
fn planejar(itens: &[Alvo], para: &Path, mover: bool, conflito: Option<Conflito>) -> Plano {
    let mut p = Plano::default();
    for a in itens {
        juntar(a.clone(), para, mover, conflito, &mut p, 0);
    }
    p
}
fn juntar(a: Alvo, para: &Path, mover: bool, conflito: Option<Conflito>, p: &mut Plano, nivel: u32) {
    if a.pasta && a.pidl.is_none() && dentro(&a.caminho, para) {
        p.erros.push((a.nome, t!("a folder doesn't fit inside itself").into()));
        return;
    }
    let destino = para.join(&a.nome);
    if a.caminho.parent().is_some_and(|d| mesmo(d, para)) {
        // Colar no mesmo lugar: mover não muda nada; copiar faz outro com um número no nome.
        if !mover {
            let nome = nome_livre(para, &a.nome, a.pasta);
            p.passos.push(Passo { alvo: a, para: para.into(), nome: Some(nome), troca: None });
        }
        return;
    }
    let Ok(m) = std::fs::symlink_metadata(longo(&destino)) else {
        p.passos.push(Passo { alvo: a, para: para.into(), nome: None, troca: None });
        return;
    };
    if a.pasta && m.is_dir() && nivel < 64 && a.pidl.is_none() {
        let mut filhos = vec![];
        let r = listar::pasta(&a.caminho, &Parar::default(), &mut |i| {
            filhos.push(Alvo { caminho: a.caminho.join(&i.nome), nome: i.nome, pasta: i.pasta, tam: i.tam, pidl: None });
            true
        });
        if let Err(e) = r {
            p.erros.push((a.nome, texto_do_erro(&e).to_lowercase()));
            return;
        }
        if mover {
            p.limpar.push(a.caminho.clone());
        }
        for f in filhos {
            juntar(f, &destino, mover, conflito, p, nivel + 1);
        }
        return;
    }
    p.repetidos += 1;
    if p.nomes.len() < 5 {
        p.nomes.push(a.nome.clone());
    }
    match conflito {
        // Uma pasta nunca substitui um arquivo, nem o contrário: ficam os dois.
        Some(Conflito::Substituir) if !a.pasta && !m.is_dir() => p.passos.push(Passo { alvo: a, para: para.into(), nome: None, troca: Some(destino) }),
        Some(Conflito::Pular) => {}
        _ => {
            let nome = nome_livre(para, &a.nome, a.pasta);
            p.passos.push(Passo { alvo: a, para: para.into(), nome: Some(nome), troca: None });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;
    fn base(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winshell-op-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("de/pasta")).unwrap();
        fs::create_dir_all(d.join("para/pasta")).unwrap();
        for (f, t) in
            [("de/a.txt", "a"), ("de/b.txt", "b novo"), ("de/pasta/x.txt", "x novo"), ("de/pasta/y.txt", "y"), ("para/b.txt", "b"), ("para/pasta/x.txt", "x")]
        {
            fs::write(d.join(f), t).unwrap();
        }
        d
    }
    fn obra() -> Obra {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Obra { a: Default::default(), canal: None, dono: HWND::default() }
    }
    fn ler(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap_or_else(|_| "?".into())
    }
    fn todos(d: &Path) -> Vec<Alvo> {
        ["a.txt", "b.txt", "pasta"].iter().map(|n| Alvo::de(&d.join("de").join(n))).collect()
    }

    #[test]
    fn plano_junta_pastas_e_conta_repetidos() {
        let d = base("plano");
        let p = planejar(&todos(&d), &d.join("para"), true, None);
        assert_eq!(p.repetidos, 2);
        assert_eq!(p.nomes, ["b.txt", "x.txt"]);
        let p = planejar(&todos(&d), &d.join("para"), true, Some(Conflito::Pular));
        let n: Vec<_> = p.passos.iter().map(|p| p.alvo.nome.as_str()).collect();
        assert_eq!(n, ["a.txt", "y.txt"]);
        assert_eq!(p.limpar, [d.join("de").join("pasta")]);
        let p = planejar(&todos(&d), &d.join("para"), false, Some(Conflito::Manter));
        assert_eq!(p.passos[1].nome.as_deref(), Some("b (2).txt"));
        let p = planejar(&todos(&d), &d.join("de"), false, None);
        assert_eq!(p.passos[2].nome.as_deref(), Some("pasta (2)"));
        assert!(planejar(&todos(&d), &d.join("de"), true, None).passos.is_empty());
        let p = planejar(&[Alvo::de(&d.join("de"))], &d.join("de").join("pasta"), true, None);
        assert_eq!((p.passos.len(), p.erros.len()), (0, 1));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn copia_com_troca_e_desfaz() {
        let d = base("copia");
        let o = obra();
        let copiar = |c| Pedido::Levar { itens: todos(&d), para: d.join("para"), mover: false, conflito: c };
        assert_eq!(o.fazer(copiar(None)).err().unwrap().quantos, 2);
        let r = o.fazer(copiar(Some(Conflito::Substituir))).ok().unwrap();
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        assert_eq!(r.feitos, 4);
        assert_eq!(
            [ler(d.join("para/a.txt")), ler(d.join("para/b.txt")), ler(d.join("para/pasta/x.txt")), ler(d.join("para/pasta/y.txt"))],
            ["a", "b novo", "x novo", "y"]
        );
        let v = o.fazer(Pedido::Desfazer(r.voltas)).ok().unwrap();
        assert!(v.erros.is_empty(), "{:?}", v.erros);
        assert_eq!(
            [ler(d.join("para/a.txt")), ler(d.join("para/b.txt")), ler(d.join("para/pasta/x.txt")), ler(d.join("para/pasta/y.txt"))],
            ["?", "b", "x", "?"]
        );
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn move_renomeia_e_desfaz() {
        let d = base("move");
        let o = obra();
        let r = o.fazer(Pedido::Levar { itens: todos(&d), para: d.join("para"), mover: true, conflito: Some(Conflito::Manter) }).ok().unwrap();
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        assert_eq!([ler(d.join("para/b.txt")), ler(d.join("para/b (2).txt")), ler(d.join("para/pasta/x (2).txt"))], ["b", "b novo", "x novo"]);
        assert!(!d.join("de/pasta").exists() && !d.join("de/a.txt").exists());
        let v = o.fazer(Pedido::Desfazer(r.voltas)).ok().unwrap();
        assert!(v.erros.is_empty(), "{:?}", v.erros);
        assert_eq!(
            [ler(d.join("de/a.txt")), ler(d.join("de/b.txt")), ler(d.join("de/pasta/x.txt")), ler(d.join("para/b (2).txt"))],
            ["a", "b novo", "x novo", "?"]
        );
        let r =
            o.fazer(Pedido::Renomear(vec![(Alvo::de(&d.join("de/a.txt")), "Ação.txt".into()), (Alvo::de(&d.join("de/b.txt")), "B.txt".into())])).ok().unwrap();
        assert_eq!(r.feitos, 2, "{:?}", r.erros);
        assert_eq!(ler(d.join("de/Ação.txt")), "a");
        o.fazer(Pedido::Desfazer(r.voltas)).ok().unwrap();
        assert_eq!(ler(d.join("de/a.txt")), "a");
        assert!(fs::read_dir(d.join("de")).unwrap().any(|e| e.unwrap().file_name() == "b.txt"));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn exclui_e_volta_da_lixeira() {
        let d = base("lixo");
        let o = obra();
        let r = o.fazer(Pedido::Excluir { itens: vec![Alvo::de(&d.join("de/a.txt")), Alvo::de(&d.join("de/pasta"))], de_vez: false }).ok().unwrap();
        assert_eq!((r.feitos, r.erros.len(), r.voltas.len()), (2, 0, 2), "{:?}", r.erros);
        assert!(!d.join("de/a.txt").exists());
        let v = o.fazer(Pedido::Desfazer(r.voltas)).ok().unwrap();
        assert!(v.erros.is_empty(), "{:?}", v.erros);
        assert_eq!([ler(d.join("de/a.txt")), ler(d.join("de/pasta/y.txt"))], ["a", "y"]);
        let r = o.fazer(Pedido::Excluir { itens: vec![Alvo::de(&d.join("de/a.txt"))], de_vez: true }).ok().unwrap();
        assert_eq!((r.feitos, r.voltas.len()), (1, 0));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn arquivo_em_uso_e_criar() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = base("uso");
        let o = obra();
        let preso = fs::OpenOptions::new().read(true).share_mode(1).open(d.join("de/a.txt")).unwrap();
        let r = o.fazer(Pedido::Excluir { itens: vec![Alvo::de(&d.join("de/a.txt")), Alvo::de(&d.join("de/b.txt"))], de_vez: true }).ok().unwrap();
        assert_eq!(r.erros, [("a.txt".to_string(), "outro programa está usando".to_string())]);
        assert!(d.join("de/a.txt").exists() && !d.join("de/b.txt").exists());
        drop(preso);
        let r = o.fazer(Pedido::Criar { em: d.join("de"), nome: "pasta".into(), pasta: true }).ok().unwrap();
        assert_eq!(r.criados, [d.join("de/pasta (2)")]);
        o.a.parar.parar();
        let r = o.fazer(Pedido::Levar { itens: vec![Alvo::de(&d.join("de/a.txt"))], para: d.join("de/pasta"), mover: false, conflito: None }).ok().unwrap();
        assert!(r.cancelado && r.erros.is_empty() && !d.join("de/pasta/a.txt").exists());
        fs::remove_dir_all(d).unwrap();
    }
}
