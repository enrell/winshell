//! As provas do porteiro, com a área de transferência, os programas e o relógio de mentira.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

// As janelas: o número de cada uma é o lugar do programa dela em `EXES`.
const NINGUEM: isize = 0;
const PORTEIRO: isize = 1;
const EDITOR: isize = 2;
const WORD: isize = 3;
const INTRUSO: isize = 4;
const SHELL: isize = 5;
const SINCRONIA: isize = 6;
const PERMITIDO: isize = 7;
const EXES: [&str; 8] = [
    "",
    r"C:\winshell\winshell-copias.exe",
    r"C:\Editor\editor.exe",
    r"C:\Office\WINWORD.EXE",
    r"C:\x\intruso.exe",
    r"C:\Windows\PowerShell.exe",
    r"C:\x\sincronia.exe",
    r"C:\x\permitido.exe",
];
const HTML: u32 = 0xC001;
const OBJETO: u32 = 0xC002;
const FORA: u32 = 0xC003;
const SENHA: u32 = 0xC004;
const PNG: u32 = 0xC005;
const OLE_SO: u32 = 0xC006;
const NOMES: [&str; 6] =
    ["HTML Format", "Embed Source", "CanIncludeInClipboardHistory", "ExcludeClipboardContentFromMonitorProcessing", "PNG", "DataObject"];
fn nome_de(f: u32) -> String {
    f.checked_sub(HTML).map_or_else(|| format!("#{f}"), |i| NOMES[i as usize].into())
}
fn txt(t: &str) -> Vec<u8> {
    Copia::de_texto(t).0.remove(0).1
}

#[derive(Default)]
struct Mundo {
    agora: Cell<u64>,
    gesto: Cell<u64>,
    frente: Cell<isize>,
    /// Quando toca cada relógio, e de quanto em quanto.
    relogios: RefCell<BTreeMap<usize, (u64, u32)>>,
    /// A janela com que a área de transferência está aberta.
    aberta: Cell<Option<isize>>,
    /// Até quando outro programa não a larga.
    presa: Cell<u64>,
    dono: Cell<isize>,
    numero: Cell<u32>,
    /// Quando foi esvaziada pela última vez.
    vazia: Cell<u64>,
    /// Sem os dados, é só uma promessa.
    conteudo: RefCell<Vec<(u32, Option<Vec<u8>>)>>,
    /// O programa que não responde.
    mudo: Cell<isize>,
    /// A janela da frente é a de um console.
    console: Cell<bool>,
    so_texto: Cell<bool>,
    teclas: RefCell<Vec<&'static str>>,
    /// Os formatos lidos de quem copiou.
    lidos: RefCell<Vec<u32>>,
}
impl Mundo {
    fn mexer(&self) {
        assert_eq!(self.aberta.get(), Some(PORTEIRO), "mexeu sem abrir");
        self.numero.set(self.numero.get() + 1);
    }
}
impl Area for Rc<Mundo> {
    fn agora(&self) -> u64 {
        self.agora.get()
    }
    fn gesto(&self) -> u64 {
        self.gesto.get()
    }
    fn frente(&self) -> isize {
        self.frente.get()
    }
    fn relogio(&self, qual: usize, ms: u32) {
        self.relogios.borrow_mut().insert(qual, (self.agora.get() + ms as u64, ms));
    }
    fn parar(&self, qual: usize) {
        self.relogios.borrow_mut().remove(&qual);
    }
    fn esperar(&self) {
        self.agora.set(self.agora.get() + 5);
    }
    fn abrir(&self) -> bool {
        assert_ne!(self.aberta.get(), Some(PORTEIRO), "abriu duas vezes");
        let pode = self.aberta.get().is_none() && self.agora.get() >= self.presa.get();
        if pode {
            self.aberta.set(Some(PORTEIRO));
        }
        pode
    }
    fn fechar(&self) {
        assert_eq!(self.aberta.take(), Some(PORTEIRO), "fechou sem abrir");
    }
    fn minha(&self) -> bool {
        self.dono.get() == PORTEIRO
    }
    fn dono(&self) -> isize {
        self.dono.get()
    }
    fn numero(&self) -> u32 {
        self.numero.get()
    }
    fn programa(&self, janela: isize) -> Option<String> {
        (janela != NINGUEM).then(|| EXES[janela as usize].into())
    }
    fn responde(&self, janela: isize) -> bool {
        janela != self.mudo.get()
    }
    fn travado(&self, janela: isize) -> bool {
        janela == self.mudo.get()
    }
    fn formatos(&self) -> Vec<Formato> {
        assert_eq!(self.aberta.get(), Some(PORTEIRO));
        self.conteudo.borrow().iter().map(|c| (c.0, nome_de(c.0))).collect()
    }
    fn ler(&self, formato: u32, teto: usize) -> Lido {
        assert_eq!(self.aberta.get(), Some(PORTEIRO));
        self.lidos.borrow_mut().push(formato);
        match self.conteudo.borrow().iter().find(|c| c.0 == formato).and_then(|c| c.1.clone()) {
            Some(d) if d.len() > teto => Lido::Grande,
            Some(d) => Lido::Tudo(d),
            None => Lido::Nada,
        }
    }
    fn esvaziar(&self) {
        self.mexer();
        assert!(self.dono.get() != self.mudo.get(), "esvaziar espera por quem não responde");
        self.dono.set(PORTEIRO);
        self.vazia.set(self.agora.get());
        self.conteudo.borrow_mut().clear();
    }
    fn prometer(&self, formato: u32) {
        self.mexer();
        self.conteudo.borrow_mut().push((formato, None));
    }
    fn entregar(&self, formato: u32, d: &[u8]) -> bool {
        self.conteudo.borrow_mut().iter_mut().filter(|c| c.0 == formato).for_each(|c| c.1 = Some(d.to_vec()));
        true
    }
    fn leitor(&self) -> Leitor {
        let j = self.aberta.get().expect("ninguém pediu");
        Leitor { pid: j as u32, exe: self.programa(j), eu: j == PORTEIRO, console: self.console.get() && j == self.frente.get() }
    }
    fn em_uso(&self, l: &Leitor) -> bool {
        l.pid as isize == self.frente.get()
    }
    fn formato(&self, nome: &str) -> u32 {
        let n = NOMES.iter().position(|n| *n == nome).map(|i| HTML + i as u32);
        n.or_else(|| nome.strip_prefix('#')?.parse().ok()).unwrap_or(0)
    }
    fn so_texto(&self, sim: bool) {
        self.so_texto.set(sim);
    }
    fn repetir(&self) {
        self.teclas.borrow_mut().push("as suas");
        self.gesto.set(self.agora.get());
    }
    fn colar(&self) {
        self.teclas.borrow_mut().push("colar");
        self.gesto.set(self.agora.get());
    }
}

struct Banca {
    m: Rc<Mundo>,
    p: Porteiro<Rc<Mundo>>,
    regras: Arc<Mutex<Permissoes>>,
    ev: Rc<RefCell<Vec<Evento>>>,
    visto: u32,
}
impl Banca {
    fn nova() -> Self {
        let m = Rc::new(Mundo { agora: Cell::new(1_000_000), frente: Cell::new(EDITOR), mudo: Cell::new(-1), ..Default::default() });
        let mut r = Permissoes::default();
        r.definir(EXES[SINCRONIA as usize], Regra::Monitor);
        r.definir(EXES[PERMITIDO as usize], Regra::Permitido);
        let (regras, ev) = (Arc::new(Mutex::new(r)), Rc::new(RefCell::new(vec![])));
        let e = ev.clone();
        let p = Porteiro::novo(m.clone(), regras.clone(), Box::new(move |x| e.borrow_mut().push(x)));
        Banca { m, p, regras, ev, visto: 0 }
    }
    /// Depois de cada passo do porteiro. `true`: o conteúdo mudou, e o Windows avisa todo mundo.
    fn depois(&mut self) -> bool {
        assert_eq!(self.m.aberta.get(), None, "ficou aberta");
        assert_eq!(self.m.so_texto.get(), self.p.so_texto, "o teclado acredita em outra coisa");
        let mudou = self.m.numero.get() != self.visto;
        self.visto = self.m.numero.get();
        if mudou {
            self.p.mudou();
        }
        mudou
    }
    fn copia(&mut self, quem: isize, formatos: &[(u32, Vec<u8>)]) {
        self.m.dono.set(quem);
        self.m.numero.set(self.m.numero.get() + 1);
        *self.m.conteudo.borrow_mut() = formatos.iter().map(|(f, d)| (*f, Some(d.clone()))).collect();
        assert!(self.depois());
    }
    /// Passa o tempo, com os relógios tocando na hora. Devolve quantas vezes o conteúdo mudou.
    fn passa(&mut self, ms: u64) -> u32 {
        let (fim, mut mudou) = (self.m.agora.get() + ms, 0);
        loop {
            let proximo = self.m.relogios.borrow().iter().map(|(q, r)| (r.0, *q)).min().filter(|x| x.0 <= fim);
            let Some((quando, qual)) = proximo else { break };
            self.m.agora.set(self.m.agora.get().max(quando));
            if let Some(r) = self.m.relogios.borrow_mut().get_mut(&qual) {
                r.0 = self.m.agora.get() + r.1 as u64;
            }
            self.p.tocou(qual);
            mudou += self.depois() as u32;
        }
        self.m.agora.set(self.m.agora.get().max(fim));
        mudou
    }
    /// Um programa abre a área de transferência e lê um formato.
    fn le(&mut self, quem: isize, f: u32) -> Option<Vec<u8>> {
        let tem = |m: &Mundo| m.conteudo.borrow().iter().find(|c| c.0 == f).map(|c| c.1.clone());
        if self.m.agora.get() < self.m.presa.get() {
            return None;
        }
        if tem(&self.m)?.is_none() {
            self.m.aberta.set(Some(quem));
            self.p.pedido(f);
            self.m.aberta.set(None);
            assert!(!self.depois(), "entregar não conta como mudança");
        }
        tem(&self.m)?
    }
    /// A pessoa aperta Ctrl+Shift+V (ou Ctrl+V), e a janela em que ela está lê os formatos.
    fn cola(&mut self, sem_formato: bool) -> [Option<Vec<u8>>; 2] {
        self.p.colar(sem_formato, self.m.agora.get(), self.m.frente.get());
        self.depois();
        [CF_TEXTO, HTML].map(|f| self.le(self.m.frente.get(), f))
    }
    fn clica(&mut self) {
        self.m.gesto.set(self.m.agora.get());
    }
    /// O texto de cada cópia contada ao histórico.
    fn guardadas(&self) -> Vec<String> {
        let t = |e: &Evento| match e {
            Evento::Copiado { copia, .. } => Some(copia.texto().unwrap_or("imagem".into())),
            _ => None,
        };
        self.ev.borrow().iter().filter_map(t).collect()
    }
    fn conta(&self, f: impl Fn(&Evento) -> bool) -> usize {
        self.ev.borrow().iter().filter(|e| f(e)).count()
    }
}
fn simples(t: &str) -> Vec<(u32, Vec<u8>)> {
    vec![(CF_TEXTO, txt(t)), (HTML, format!("<b>{t}").into_bytes())]
}
fn do_word(t: &str) -> Vec<(u32, Vec<u8>)> {
    [vec![(OBJETO, vec![1])], simples(t), vec![(CF_IMAGEM, vec![2; 50])]].concat()
}
const IMG: [u8; 60] = [3; 60];

#[test]
fn o_que_se_le_de_cada_copia() {
    let p = |f: &[u32], travado| {
        let fmts: Vec<Formato> = f.iter().map(|f| (*f, nome_de(*f))).collect();
        plano(&fmts, travado).map(|p| (p.ler.iter().map(|f| f.0).collect::<Vec<_>>(), p.fica))
    };
    for (formatos, travado, certo) in [
        // O Windows inventa os outros textos a partir deste.
        (&[13, 16, 1, 7][..], false, Some((vec![13], false))),
        (&[HTML, 13, PNG, 8, 17], false, Some((vec![HTML, 13, PNG, 8], false))),
        // Dos dois jeitos de guardar uma imagem, o que vem antes é o de verdade.
        (&[8, 17], false, Some((vec![8], false))),
        (&[17, 8, 2], false, Some((vec![17, 8], false))),
        (&[13, OLE_SO, FORA], false, Some((vec![13, FORA], false))),
        // Ficam com quem copiou: com texto, o retrato nem é lido.
        (&[OBJETO, 13, HTML, 8, PNG], false, Some((vec![13, HTML], true))),
        (&[OBJETO, 8, PNG], false, Some((vec![8, PNG], true))),
        (&[14, 3, 8], false, Some((vec![8], true))),
        (&[13, 14], false, Some((vec![13], true))),
        (&[3, 13, 8], false, Some((vec![13], true))),
        (&[13, 8], true, Some((vec![13], true))),
        // Arquivos, e o que não é texto nem imagem.
        (&[15, 13], false, None),
        (&[HTML], false, None),
        (&[], false, None),
    ] {
        assert_eq!(p(formatos, travado), certo, "{formatos:x?} {travado}");
    }
}
#[test]
fn quem_pode_ler() {
    use Regra::*;
    let l = |j: isize| Leitor { pid: 9, exe: (j != NINGUEM).then(|| EXES[j as usize].to_string()), ..Default::default() };
    let origem = EXES[WORD as usize].to_uppercase();
    // Quem, com que regra, com gesto seu, pela quantas vez, com você nele: pode?
    for (quem, regra, gesto, vezes, nele, pode) in [
        (EDITOR, None, false, 1, true, true),
        (EDITOR, None, true, 1, false, true),
        (EDITOR, None, false, 1, false, false),
        // Um comando roda sem você pedir, mesmo na janela em que você está.
        (SHELL, None, false, 1, true, false),
        (SHELL, None, true, 1, true, true),
        (SHELL, Some(Permitido), false, 1, false, true),
        (INTRUSO, Some(Permitido), false, 99, false, true),
        // Barrado é não ler sozinho. Colar nele vale; aproveitar a cola em outro, não.
        (INTRUSO, Some(Barrado), true, 1, true, true),
        (INTRUSO, Some(Barrado), true, 1, false, false),
        (INTRUSO, Some(Barrado), false, 1, true, false),
        (SINCRONIA, Some(Monitor), false, 2, false, true),
        (SINCRONIA, Some(Monitor), false, 3, false, false),
        (WORD, Some(Monitor), false, 1, false, false),
        // Quem não diz quem é.
        (NINGUEM, None, false, 1, false, false),
        (NINGUEM, None, true, 1, false, true),
        (NINGUEM, Some(Permitido), false, 1, false, true),
        (NINGUEM, Some(Barrado), false, 1, false, false),
        (NINGUEM, Some(Barrado), true, 1, false, true),
    ] {
        assert_eq!(pode_ler(&l(quem), regra, gesto, vezes, &origem, || nele), pode, "{} {regra:?} {gesto} {vezes} {nele}", EXES[quem as usize]);
    }
    assert!(pode_ler(&Leitor { eu: true, ..l(INTRUSO) }, None, false, 1, "", || false), "este programa");
    assert!(pode_ler(&Leitor { console: true, ..l(SHELL) }, None, false, 1, "", || true), "a janela do console");
}
#[test]
fn o_que_cada_marca_quer_dizer() {
    let (tudo, so_fora, segredo) = ((true, false), (false, false), (false, true));
    let (sim, nao) = (&[1u8, 0, 0, 0][..], &[0u8, 0, 0, 0][..]);
    for (l, certo) in [
        (&[("#13", sim)][..], tudo),
        (&[("CanIncludeInClipboardHistory", nao)], so_fora),
        (&[("CanIncludeInClipboardHistory", sim)], tudo),
        (&[("CanIncludeInClipboardHistory", &[])], tudo),
        (&[("CanUploadToCloudClipboard", nao)], tudo),
        (&[("ExcludeClipboardContentFromMonitorProcessing", &[])], segredo),
        (&[("Clipboard Viewer Ignore", sim)], segredo),
        (&[("ExcludeClipboardContentFromMonitorProcessing", nao), ("CanIncludeInClipboardHistory", sim)], segredo),
        (&[("CanIncludeInClipboardHistory", nao), ("Clipboard Viewer Ignore", nao)], segredo),
        (&[], tudo),
    ] {
        let m = marcas(l.iter().copied());
        assert_eq!((m.guarda, m.some), certo, "{l:?}");
    }
}
#[test]
fn as_esperas() {
    assert_eq!([0, 1, 2, 5, 6, 999].map(recolher_em), [1500, 3000, 6000, 48_000, 48_000, 48_000]);
    // Primeiro depressa, depois sem gastar o processador, e uma hora desiste.
    let l: Vec<u32> = (1..).map_while(de_novo).collect();
    let soma: u32 = l.iter().sum();
    assert!(l[0] <= 20 && l.len() < 500 && (45_000..120_000).contains(&soma), "{} vezes, {soma} ms", l.len());
    assert!(l.windows(2).all(|p| p[0] <= p[1]));
}
#[test]
fn pedido_de_colar_atrasado() {
    for (quando, janela, agora, frente, certo) in [
        (5000, 7, 5010, 7, true),
        (5000, 7, 6900, 7, true),
        (5000, 7, 7000, 7, false),
        (5000, 7, 5010, 8, false),
        (5000, 7, 5010, 0, false),
        (5000, 0, 5010, 8, true),
        (0, 0, 9_000_000, 8, true),
        // O relógio do Windows anda em passos: a hora do pedido pode parecer depois da de agora.
        (5016, 7, 5000, 7, true),
    ] {
        assert_eq!(ainda_vale(quando, janela, agora, frente), certo, "{quando} {janela} {agora} {frente}");
    }
}

#[test]
fn uma_copia_comum() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("um"));
    b.passa(200);
    assert!(b.guardadas().is_empty(), "espera o programa terminar de copiar");
    b.passa(60);
    assert_eq!(b.guardadas(), ["um"]);
    assert!(b.ev.borrow().iter().all(|e| matches!(e, Evento::Copiado { origem, .. } if origem == EXES[EDITOR as usize])));
    assert!(b.m.conteudo.borrow().iter().all(|c| c.1.is_none()), "só a promessa");
    assert_eq!(b.le(INTRUSO, CF_TEXTO), None);
    assert!(matches!(b.ev.borrow().last(), Some(Evento::Barrado(Some(q))) if q == EXES[INTRUSO as usize]));
    assert_eq!(b.le(EDITOR, CF_TEXTO), Some(txt("um")));
    // Entregue, está à mão de todos por um instante; depois é recolhido.
    b.passa(1600);
    assert_eq!(b.le(INTRUSO, CF_TEXTO), None);
    assert_eq!(b.le(PERMITIDO, HTML), Some(b"<b>um".to_vec()));
    // Nada mais acontece sozinho.
    b.passa(60_000);
    assert_eq!(b.passa(600_000), 0);
    assert_eq!(b.guardadas(), ["um"]);
}
#[test]
fn copiar_em_etapas() {
    let mut b = Banca::nova();
    for t in ["a", "ab", "abc"] {
        b.copia(EDITOR, &simples(t));
        b.passa(200);
    }
    b.passa(100);
    assert_eq!(b.guardadas(), ["abc"]);
    // O que já estava lá quando o porteiro chega, sem aviso nenhum.
    let mut b = Banca::nova();
    *b.m.conteudo.borrow_mut() = vec![(CF_TEXTO, Some(txt("antes")))];
    b.m.relogio(CAPTURAR, 1);
    b.passa(5);
    assert_eq!(b.guardadas(), ["antes"]);
}
#[test]
fn logo_depois_do_gesto_espera() {
    let mut b = Banca::nova();
    b.clica();
    b.copia(EDITOR, &simples("um"));
    b.passa(600);
    assert!(b.guardadas().is_empty());
    b.passa(300);
    assert_eq!(b.guardadas(), ["um"]);
    // O clique que copiou não serve para outro ler, nem depois de a janela em que você está ter lido.
    assert_eq!(b.le(INTRUSO, CF_TEXTO), None);
    assert!(b.le(EDITOR, CF_TEXTO).is_some());
    assert_eq!(b.le(INTRUSO, HTML), None);
    // Clicando sem parar, uma hora a cópia entra assim mesmo.
    b.copia(EDITOR, &simples("dois"));
    for _ in 0..30 {
        b.clica();
        b.passa(250);
    }
    assert_eq!(b.guardadas(), ["um", "dois"]);
}

#[test]
fn sem_formatacao_do_word() {
    let mut b = Banca::nova();
    b.copia(WORD, &do_word("tabela"));
    b.passa(300);
    assert_eq!((b.guardadas(), b.m.dono.get()), (vec!["tabela".to_string()], WORD), "no nosso lugar ela não colaria igual");
    b.passa(5000);
    for _ in 0..2 {
        assert_eq!(b.cola(true), [Some(txt("tabela")), None], "só o texto");
        b.passa(400);
    }
    assert_eq!(*b.m.teclas.borrow(), ["colar", "colar"]);
    // A formatação volta sozinha.
    b.passa(3000);
    assert_eq!(b.cola(false), [Some(txt("tabela")), Some(b"<b>tabela".to_vec())]);
    assert_eq!(b.guardadas(), ["tabela"], "a mesma cópia não se conta duas vezes");
}
#[test]
fn sem_formatacao_logo_depois_de_copiar() {
    for (quem, c) in [(EDITOR, simples("já")), (WORD, do_word("já"))] {
        let mut b = Banca::nova();
        b.copia(quem, &c);
        b.passa(50);
        assert_eq!(b.cola(true), [Some(txt("já")), None]);
        b.passa(3000);
        assert_eq!(b.guardadas(), ["já"]);
        assert_eq!(b.le(PERMITIDO, HTML), Some("<b>já".as_bytes().to_vec()));
    }
    // A cópia de antes não aparece no lugar da nova.
    let mut b = Banca::nova();
    b.copia(WORD, &do_word("velha"));
    b.passa(1000);
    b.copia(EDITOR, &simples("nova"));
    assert_eq!(b.cola(true), [Some(txt("nova")), None]);
    // Ctrl+V logo em seguida: a formatação volta antes.
    assert_eq!(b.cola(false), [Some(txt("nova")), Some(b"<b>nova".to_vec())]);
    assert_eq!(*b.m.teclas.borrow(), ["colar", "as suas"]);
    assert_eq!(b.guardadas(), ["velha", "nova"]);
}
#[test]
fn sem_texto_valem_as_suas_teclas() {
    let arquivo = vec![(15, vec![1]), (CF_TEXTO, txt(r"C:\a.txt"))];
    for c in [vec![(CF_IMAGEM, IMG.to_vec())], vec![(14, vec![1]), (CF_IMAGEM, IMG.to_vec())], arquivo] {
        for espera in [0, 1000] {
            let mut b = Banca::nova();
            b.copia(EDITOR, &c);
            b.passa(espera);
            for _ in 0..3 {
                b.cola(true);
                b.passa(500);
            }
            assert_eq!(*b.m.teclas.borrow(), ["as suas"; 3], "{c:?}");
            assert!(b.guardadas().len() <= 1, "contada mais de uma vez: {c:?}");
        }
    }
    // Com a área presa, ou quem copiou travado, cola como der.
    for presa in [true, false] {
        let mut b = Banca::nova();
        b.copia(WORD, &do_word("x"));
        b.passa(1000);
        if presa {
            b.m.presa.set(b.m.agora.get() + 900);
        } else {
            b.m.mudo.set(WORD);
        }
        b.cola(true);
        assert_eq!((b.m.teclas.borrow().len(), b.m.dono.get()), (1, WORD));
    }
}
#[test]
fn o_pedido_atrasado_nao_cola() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("um"));
    b.passa(1000);
    let (t, j) = (b.m.agora.get(), EDITOR);
    b.passa(300);
    b.m.frente.set(WORD);
    b.p.colar(true, t, j);
    b.m.frente.set(EDITOR);
    b.passa(3000);
    b.p.colar(true, t, j);
    assert!(b.m.teclas.borrow().is_empty() && !b.m.so_texto.get(), "{:?}", b.m.teclas.borrow());
}
#[test]
fn o_desenho_fica_com_quem_fez() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &[(14, vec![7]), (CF_IMAGEM, IMG.to_vec())]);
    b.passa(5000);
    assert_eq!((b.m.dono.get(), b.guardadas()), (EDITOR, vec!["imagem".to_string()]));
    assert_eq!(b.le(INTRUSO, 14), Some(vec![7]), "aberto, como está na documentação");
}

#[test]
fn segredo_some_e_janela_anonima_nao() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &[simples("anônima"), vec![(FORA, vec![0; 4])]].concat());
    b.passa(120_000);
    assert_eq!(b.le(PERMITIDO, CF_TEXTO), Some(txt("anônima")));
    for quem in [EDITOR, WORD] {
        b.copia(quem, &[simples("senha"), vec![(SENHA, vec![0; 4])]].concat());
        b.passa(20_000);
        assert_eq!(b.le(PERMITIDO, CF_TEXTO), Some(txt("senha")));
        b.passa(15_000);
        assert_eq!(b.le(PERMITIDO, CF_TEXTO), None);
    }
    // Colar só o texto não a faz ficar.
    b.copia(EDITOR, &[simples("outra"), vec![(SENHA, vec![0; 4])]].concat());
    b.passa(25_000);
    assert_eq!(b.cola(true), [Some(txt("outra")), None]);
    b.passa(10_000);
    assert!(b.m.conteudo.borrow().is_empty());
    // E o que se copia por cima não some com ela.
    b.copia(EDITOR, &[simples("mais uma"), vec![(SENHA, vec![0; 4])]].concat());
    b.passa(20_000);
    b.copia(EDITOR, &simples("comum"));
    b.passa(60_000);
    assert_eq!(b.le(PERMITIDO, CF_TEXTO), Some(txt("comum")));
    assert_eq!(b.guardadas(), ["comum"], "as outras ficam fora do histórico");
}
#[test]
fn imagem_junto_de_texto_nao_vai_para_o_disco() {
    let mut b = Banca::nova();
    let c = [simples("com retrato"), vec![(CF_IMAGEM, IMG.to_vec()), (PNG, vec![9; 9])]].concat();
    b.copia(EDITOR, &c);
    b.passa(300);
    for (f, d) in &c {
        assert_eq!(b.le(EDITOR, *f).as_ref(), Some(d), "colar continua igual");
    }
    let nomes = |b: &Banca| match &b.ev.borrow()[0] {
        Evento::Copiado { copia, .. } => copia.0.iter().map(|f| f.0.clone()).collect::<Vec<_>>(),
        _ => vec![],
    };
    assert_eq!(nomes(&b), [TEXTO, "HTML Format"]);
    // Um texto vazio não é texto: o que se copiou foi a imagem.
    let mut b = Banca::nova();
    b.copia(EDITOR, &[(CF_TEXTO, txt("")), (CF_IMAGEM, IMG.to_vec()), (PNG, vec![9; 9])]);
    b.passa(300);
    assert_eq!(nomes(&b), [TEXTO, IMAGEM, "PNG"]);
}
#[test]
fn grande_demais() {
    let muito = vec![1u8; TETO_FORMATO + 1];
    // O principal não cabe: avisa, e a cópia continua com quem a fez.
    for c in [vec![(CF_IMAGEM, muito.clone()), (PNG, vec![1])], vec![(CF_TEXTO, muito.clone())]] {
        let mut b = Banca::nova();
        b.copia(EDITOR, &c);
        b.passa(300);
        assert_eq!((b.guardadas().len(), b.conta(|e| matches!(e, Evento::Perdida(Perda::Grande))), b.m.dono.get()), (0, 1, EDITOR));
        assert_eq!(b.le(EDITOR, c[0].0).as_ref(), Some(&c[0].1));
        // A seguinte, de tamanho comum, entra.
        b.copia(EDITOR, &simples("um"));
        b.passa(300);
        assert_eq!(b.guardadas(), ["um"]);
    }
    // Só a formatação não cabe, sozinha ou na soma: o texto é guardado, e colar sem formatação funciona.
    let meio = vec![1u8; TETO_FORMATO];
    for c in [vec![(CF_TEXTO, txt("a")), (HTML, muito.clone())], vec![(CF_TEXTO, txt("a")), (CF_IMAGEM, meio.clone()), (PNG, meio.clone()), (HTML, vec![1; 90])]] {
        let mut b = Banca::nova();
        b.copia(EDITOR, &c);
        b.passa(300);
        assert_eq!((b.guardadas(), b.m.dono.get()), (vec!["a".to_string()], EDITOR));
        assert_eq!(b.cola(true)[0], Some(txt("a")));
    }
    // A que pede para não ser guardada não vira aviso.
    let mut b = Banca::nova();
    b.copia(EDITOR, &[(CF_IMAGEM, muito), (FORA, vec![0; 4])]);
    b.passa(300);
    assert!(b.ev.borrow().is_empty());
}

#[test]
fn quem_nao_diz_quem_e_pode_ser_liberado() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("um"));
    b.passa(1000);
    assert_eq!(b.le(NINGUEM, CF_TEXTO), None);
    assert!(matches!(b.ev.borrow().last(), Some(Evento::Barrado(None))));
    b.clica();
    assert!(b.le(NINGUEM, CF_TEXTO).is_some(), "colar sempre vale");
    b.passa(5000);
    assert_eq!(b.le(NINGUEM, CF_TEXTO), None);
    b.regras.lock().unwrap().definir("", Regra::Permitido);
    assert!(b.le(NINGUEM, CF_TEXTO).is_some());
}
#[test]
fn colar_em_quem_foi_barrado() {
    let mut b = Banca::nova();
    b.regras.lock().unwrap().definir(EXES[EDITOR as usize], Regra::Barrado);
    b.copia(WORD, &simples("um"));
    b.passa(1000);
    assert_eq!(b.le(EDITOR, CF_TEXTO), None, "sozinho, não lê");
    b.clica();
    assert_eq!(b.le(EDITOR, CF_TEXTO), Some(txt("um")));
}
/// O gancho do teclado não vê o que se digita na janela de um administrador: sem isto, colar ali não faria nada.
#[test]
fn colar_no_console_de_administrador() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("dir"));
    b.passa(1000);
    b.m.frente.set(SHELL);
    assert_eq!(b.le(SHELL, CF_TEXTO), None, "um comando que lê");
    b.m.console.set(true);
    assert_eq!(b.le(SHELL, CF_TEXTO), Some(txt("dir")), "a própria janela, colando");
    b.passa(5000);
    b.m.frente.set(EDITOR);
    assert_eq!(b.le(SHELL, CF_TEXTO), None, "e só com você nela");
}
#[test]
fn a_sincronizacao_le_cada_copia_duas_vezes() {
    let mut b = Banca::nova();
    for t in ["um", "dois"] {
        b.copia(EDITOR, &simples(t));
        b.passa(1000);
        for certo in [true, true, false, false] {
            assert_eq!(b.le(SINCRONIA, CF_TEXTO).is_some(), certo, "{t}");
            b.passa(3000);
        }
    }
    b.copia(SINCRONIA, &simples("de outro PC"));
    b.passa(1000);
    assert_eq!(b.le(SINCRONIA, CF_TEXTO), None, "nunca a que ela mesma trouxe");
}
/// Recolher o que se entregou é uma mudança. Um programa que lê a cada mudança faria os dois girarem para sempre.
#[test]
fn ler_a_cada_aviso_nao_gira() {
    let mut b = Banca::nova();
    b.copia(WORD, &simples("um"));
    let mut lidas = 0;
    for _ in 0..3600 {
        if b.passa(1000) > 0 {
            lidas += b.le(EDITOR, CF_TEXTO).is_some() as u32;
        }
    }
    assert!((2..90).contains(&lidas), "{lidas} leituras em uma hora");
}

#[test]
fn escolher_com_a_area_presa() {
    let item = || Copia(simples("item").into_iter().map(|(f, d)| (nome_de(f), d)).collect());
    let pronto = |b: &Banca| (b.conta(|e| matches!(e, Evento::Pronto)), b.conta(|e| matches!(e, Evento::NaoEntrou)));
    for (presa, certo) in [(0, (1, 0)), (300, (1, 0)), (2000, (1, 0)), (8000, (0, 1))] {
        let mut b = Banca::nova();
        b.copia(EDITOR, &simples("antes"));
        b.passa(1000);
        b.m.presa.set(b.m.agora.get() + presa);
        b.p.por(item());
        b.depois();
        b.passa(presa.min(4000) + 200);
        assert_eq!(pronto(&b), certo, "presa por {presa} ms");
        b.passa(20_000);
        assert_eq!(pronto(&b), certo, "uma resposta só");
        let texto = if certo.0 == 1 { "item" } else { "antes" };
        assert_eq!(b.le(PERMITIDO, CF_TEXTO), Some(txt(texto)));
    }
    // Quem copiou travou: esvaziar esperaria por ele.
    let mut b = Banca::nova();
    b.copia(WORD, &do_word("antes"));
    b.passa(1000);
    b.m.mudo.set(WORD);
    b.p.por(item());
    b.passa(10_000);
    assert_eq!(pronto(&b), (0, 1));
    // Mudou de ideia enquanto esperava: entra a última.
    b.m.mudo.set(-1);
    b.m.presa.set(b.m.agora.get() + 1000);
    b.p.por(item());
    b.p.por(Copia::de_texto("outro"));
    b.passa(2000);
    assert_eq!((pronto(&b), b.le(PERMITIDO, CF_TEXTO)), ((1, 1), Some(txt("outro"))));
}
#[test]
fn escolher_logo_depois_de_copiar() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("nova"));
    b.p.por(Copia::de_texto("item"));
    b.depois();
    b.passa(1000);
    assert_eq!(b.guardadas(), ["nova"], "a cópia entra no histórico antes de dar lugar");
    assert!(matches!(b.ev.borrow().last(), Some(Evento::Pronto)));
    assert_eq!(b.le(PERMITIDO, CF_TEXTO), Some(txt("item")));
}
#[test]
fn copiar_com_a_area_presa() {
    for (presa, guarda) in [(3000, true), (20_000, true), (600_000, false)] {
        let mut b = Banca::nova();
        b.copia(EDITOR, &simples("um"));
        b.m.presa.set(b.m.agora.get() + presa);
        b.passa(presa + 2000);
        let perdidas = b.conta(|e| matches!(e, Evento::Perdida(Perda::Ocupada)));
        assert_eq!((b.guardadas().len(), perdidas), if guarda { (1, 0) } else { (0, 1) }, "presa por {presa} ms");
    }
}
#[test]
fn quem_copiou_travou() {
    let mut b = Banca::nova();
    b.copia(EDITOR, &simples("um"));
    b.m.mudo.set(EDITOR);
    b.passa(5000);
    assert!(b.m.lidos.borrow().is_empty(), "espera que ele volte");
    b.passa(10_000);
    assert_eq!((b.guardadas(), b.m.dono.get()), (vec!["um".to_string()], EDITOR), "guarda o que der, sem esvaziar");
}

/// Ninguém em segundo plano lê sem gesto seu, toda cópia entra no histórico uma vez só, o que é privado nunca entra, a área de transferência
/// nunca fica aberta, e no fim o que se cola é a última cópia ou o último item escolhido, com a formatação.
#[test]
fn gestos_ao_acaso() {
    for semente in 0..400u64 {
        let mut s = semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut sorte = move |n: u64| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s % n
        };
        let mut b = Banca::nova();
        // A última cópia de um programa: o nome, se vai para o histórico e se some.
        let mut ultima: Option<(String, bool, bool)> = None;
        let (mut escolhida, mut vistos, mut feito) = (None, 0, vec![]);
        // O que se espera colar: texto, e se há formatação.
        let mut certo: Option<(String, bool)> = None;
        for passo in 0..60 {
            let nome = format!("{semente}.{passo}");
            let g = sorte(13);
            feito.push(g);
            match g {
                0..=2 => {
                    let quem = [EDITOR, WORD, INTRUSO][sorte(3) as usize];
                    let marca = [None, None, None, Some(FORA), Some(SENHA)][sorte(5) as usize];
                    let mut c = match sorte(4) {
                        0 => do_word(&nome),
                        1 => vec![(15, vec![1]), (CF_TEXTO, txt(&nome))],
                        _ => simples(&nome),
                    };
                    let arquivo = c[0].0 == 15;
                    c.extend(marca.map(|m| (m, vec![0; 4])));
                    b.copia(quem, &c);
                    // O que fica com quem copiou, ninguém tira de lá.
                    let some = marca == Some(SENHA) && c[0].0 == CF_TEXTO;
                    ultima = Some((nome.clone(), marca.is_none() && !arquivo, some));
                    certo = (!some).then_some((nome, !arquivo));
                }
                3 => b.clica(),
                4 => b.m.frente.set([EDITOR, WORD, SHELL, NINGUEM][sorte(4) as usize]),
                5 | 6 => {
                    let (quem, f) = ([EDITOR, INTRUSO, SHELL, NINGUEM, SINCRONIA, PERMITIDO][sorte(6) as usize], [CF_TEXTO, HTML][sorte(2) as usize]);
                    let prometido = b.m.conteudo.borrow().iter().any(|c| c.0 == f && c.1.is_none());
                    let (t, gesto) = (b.m.agora.get(), b.m.gesto.get());
                    let leu = b.le(quem, f).is_some();
                    if prometido && leu && quem == INTRUSO {
                        assert!(t - gesto < GESTO_MS && gesto >= b.m.vazia.get(), "semente {semente}: o intruso leu sozinho, {feito:?}");
                    }
                }
                7 => b.p.colar(true, b.m.agora.get(), b.m.frente.get()),
                8 => b.p.colar(false, b.m.agora.get(), b.m.frente.get()),
                9 => {
                    escolhida = Some(nome.clone());
                    b.p.por(Copia(simples(&nome).into_iter().map(|(f, d)| (nome_de(f), d)).collect()));
                }
                10 => b.m.presa.set(b.m.agora.get() + sorte(5000)),
                11 => b.m.mudo.set([-1, EDITOR, WORD][sorte(3) as usize]),
                _ => {
                    b.passa(sorte(3000));
                }
            }
            b.depois();
            b.passa(sorte(400));
            for e in b.ev.borrow().iter().skip(vistos) {
                if matches!(e, Evento::Pronto) {
                    certo = Some((escolhida.take().expect("um Pronto sem pedido"), true));
                }
            }
            vistos = b.ev.borrow().len();
            if let Some((nome, guarda, _)) = &ultima {
                let n = b.guardadas().iter().filter(|g| *g == nome).count();
                let tomada = b.m.dono.get() == PORTEIRO;
                assert!(n <= *guarda as usize && (n == 1 || !tomada || !guarda), "semente {semente}: {nome} contada {n} vezes, {feito:?}");
            }
        }
        // Tudo volta ao normal e o tempo passa.
        b.m.mudo.set(-1);
        b.passa(40_000);
        if b.ev.borrow().iter().skip(vistos).any(|e| matches!(e, Evento::Pronto)) {
            certo = Some((escolhida.take().expect("um Pronto sem pedido"), true));
        }
        assert!(ultima.is_none_or(|u| !u.1 || b.guardadas().contains(&u.0)), "semente {semente}: a última se perdeu, {feito:?}");
        let colado = [CF_TEXTO, HTML].map(|f| b.le(PERMITIDO, f));
        let esperado = certo.map_or([None, None], |(t, html)| [Some(txt(&t)), html.then(|| format!("<b>{t}").into_bytes())]);
        assert_eq!(colado, esperado, "semente {semente}: {feito:?}");
        assert!(!b.m.so_texto.get() && b.passa(600_000) <= 1, "semente {semente}: não sossega");
    }
}
