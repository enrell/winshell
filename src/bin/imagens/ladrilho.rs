//! A resolução cheia da foto em ladrilhos: só o pedaço que aparece vai para a placa de vídeo, então uma imagem de
//! 100 milhões de pixels se comporta como uma pequena. Um trabalhador por foto ampliada; ao ser solto, termina.
//! `unsafe` aqui: só a pergunta ao Windows sobre a memória livre.
use std::{collections::HashMap, path::PathBuf, sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{channel, Receiver, Sender}, Arc}};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use winshell::ui::{ret, Ajuste, Imagem, Pixels, Quadro, Ret};

use crate::{edicao::{aplicar_dono, Edicao}, ler::{abrir, Falha}};

/// Lado de um ladrilho, sem a borda.
const LADO: u32 = 1024;
/// Pixels a mais em cada lado, para a emenda não aparecer ao ampliar.
const BORDA: u32 = 2;
/// Ladrilhos na placa de vídeo: 40 × 4 MB.
const MAXIMO: usize = 40;

/// Nível (0 é a resolução cheia, cada um a mais divide por dois), coluna e linha.
pub type Onde = (u8, u32, u32);
pub enum Aviso { Pronta { l: u32, a: u32 }, Pedaco(Onde, Pixels), Falhou(Falha) }

pub struct Pedido { pub caminho: PathBuf, pub pagina: Option<u32>, pub edicao: Edicao, pub medida: (u32, u32) }

/// Quantos pixels cabem decodificados sem apertar o computador: um terço da memória livre, no máximo 300 milhões.
fn pixels_na_memoria() -> u64 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a estrutura tem o tamanho informado e vive durante a chamada.
    let livre = if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullAvailPhys } else { 2 << 30 };
    (livre / 3 / 4).clamp(24_000_000, 300_000_000)
}
/// Maior lado para que a imagem não passe de `max` pixels. `None` se ela já cabe.
fn teto((l, a): (u32, u32), max: u64) -> Option<u32> {
    let n = l as u64 * a as u64;
    (n > max).then(|| (l.max(a) as f64 * (max as f64 / n as f64).sqrt()) as u32)
}

/// Reduz por `2^nivel` tirando a média, e recorta o ladrilho com a borda.
pub fn recortar(p: &Pixels, (nivel, i, j): Onde) -> Pixels {
    let (r, _) = area((p.l, p.a), (nivel, i, j));
    let f = 1usize << nivel;
    let (l, a) = (r.2 as usize, r.3 as usize);
    let (pl, pa) = (p.l as usize, p.a as usize);
    let mut dados = vec![0u8; l * a * 4];
    for y in 0..a {
        let y0 = (r.1 as usize + y) * f;
        if f == 1 { let de = (y0 * pl + r.0 as usize) * 4; dados[y * l * 4..(y + 1) * l * 4].copy_from_slice(&p.dados[de..de + l * 4]); continue; }
        for x in 0..l {
            let x0 = (r.0 as usize + x) * f;
            let (x1, y1) = ((x0 + f).min(pl), (y0 + f).min(pa));
            let mut s = [0u32; 4];
            for yy in y0..y1 {
                for v in p.dados[(yy * pl + x0) * 4..(yy * pl + x1) * 4].chunks_exact(4) { for (s, v) in s.iter_mut().zip(v) { *s += *v as u32; } }
            }
            let n = ((x1 - x0) * (y1 - y0)) as u32;
            let d = (y * l + x) * 4;
            for (d, s) in dados[d..d + 4].iter_mut().zip(s) { *d = ((s + n / 2) / n) as u8; }
        }
    }
    Pixels { l: r.2, a: r.3, dados }
}
/// Área de um ladrilho no nível dele: com a borda (o que é guardado) e sem ela (o que é mostrado). x, y, largura, altura.
fn area((l, a): (u32, u32), (nivel, i, j): Onde) -> ((u32, u32, u32, u32), (u32, u32, u32, u32)) {
    let (nl, na) = (l.div_ceil(1 << nivel), a.div_ceil(1 << nivel));
    let (x, y) = ((i * LADO).min(nl), (j * LADO).min(na));
    let (x1, y1) = ((x + LADO).min(nl), (y + LADO).min(na));
    let (bx, by) = (x.saturating_sub(BORDA), y.saturating_sub(BORDA));
    ((bx, by, (x1 + BORDA).min(nl) - bx, (y1 + BORDA).min(na) - by), (x, y, x1 - x, y1 - y))
}
/// O nível que tem pelo menos um pixel para cada pixel da tela.
pub fn nivel(fisicos_por_pixel: f64) -> u8 {
    if fisicos_por_pixel >= 1.0 { 0 } else { ((1.0 / fisicos_por_pixel).log2() + 1e-6).floor().clamp(0.0, 6.0) as u8 }
}

fn trabalhar(q: Pedido, recebe: Receiver<Vec<Onde>>, vivo: Arc<AtomicBool>, diz: impl Fn(Aviso)) {
    let parar = || !vivo.load(Relaxed);
    let feito = (|| {
        let f = abrir(&q.caminho, q.pagina)?;
        let px = f.para_tela(teto(f.medida, pixels_na_memoria()), &parar)?.px;
        Ok::<_, Falha>(aplicar_dono(px, &q.edicao, q.medida, true))
    })();
    let px = match feito { Ok(p) => p, Err(Falha::Cancelada) => return, Err(e) => return diz(Aviso::Falhou(e)) };
    diz(Aviso::Pronta { l: px.l, a: px.a });
    while let Ok(mut lista) = recebe.recv() {
        let mut i = 0;
        while i < lista.len() {
            if parar() { return; }
            // Um pedido mais novo substitui o que ainda faltava: a vista já andou.
            if let Some(nova) = recebe.try_iter().last() { lista = nova; i = 0; continue; }
            diz(Aviso::Pedaco(lista[i], recortar(&px, lista[i])));
            i += 1;
        }
    }
}

/// O lado da janela: pede, guarda e desenha os ladrilhos.
pub struct Cheia {
    pub chave: u64, pede: Sender<Vec<Onde>>, vivo: Arc<AtomicBool>, tam: Option<(u32, u32)>, prontos: HashMap<Onde, (Imagem, u32)>,
    chegaram: Vec<(Onde, Pixels)>, pedidos: Vec<Onde>, quadro: u32
}
impl Drop for Cheia { fn drop(&mut self) { self.vivo.store(false, Relaxed); } }

impl Cheia {
    pub fn nova(chave: u64, q: Pedido, sai: Sender<(u64, Aviso)>, avisa: impl Fn() + Send + 'static) -> Cheia {
        let (pede, recebe) = channel();
        let vivo = Arc::new(AtomicBool::new(true));
        let v = vivo.clone();
        std::thread::spawn(move || trabalhar(q, recebe, v, |a| { let _ = sai.send((chave, a)); avisa(); }));
        Cheia { chave, pede, vivo, tam: None, prontos: HashMap::new(), chegaram: vec![], pedidos: vec![], quadro: 0 }
    }
    pub fn chegou(&mut self, a: Aviso) {
        match a { Aviso::Pronta { l, a } => self.tam = Some((l, a)), Aviso::Pedaco(o, p) => self.chegaram.push((o, p)), Aviso::Falhou(_) => {} }
    }
    /// A placa de vídeo reiniciou: pede tudo de novo.
    pub fn esquecer_tela(&mut self) { self.prontos.clear(); self.pedidos.clear(); }

    /// Desenha o que já chegou sobre a imagem que ocupa `r`, mostrando só o que cruza `visivel`.
    pub fn desenhar(&mut self, q: &mut Quadro, r: Ret, visivel: Ret, escala: f32) {
        let Some(tam) = self.tam else { return };
        let Some(v) = r.cruza(&visivel) else { return };
        self.quadro = self.quadro.wrapping_add(1);
        // Mandar para a placa custa tempo: poucos por quadro, para o arraste não engasgar.
        for (o, p) in self.chegaram.drain(..self.chegaram.len().min(3)) {
            if let Ok(i) = p.para_tela() { self.prontos.insert(o, (i, self.quadro)); }
            self.pedidos.retain(|x| *x != o);
        }
        if !self.chegaram.is_empty() { q.animar(); }
        // Pixels lógicos por pixel da fonte.
        let k = r.l as f64 / tam.0 as f64;
        let n = nivel(k * escala as f64);
        let passo = (LADO << n) as f64 * k;
        let faixa = |de: f32, ate: f32, ini: f32, lado: u32| {
            let ult = lado.div_ceil(LADO << n) - 1;
            ((((de - ini) as f64 / passo).floor().max(0.0) as u32).min(ult), (((ate - ini) as f64 / passo).ceil().max(1.0) as u32 - 1).min(ult))
        };
        let ((i0, i1), (j0, j1)) = (faixa(v.x, v.direita(), r.x, tam.0), faixa(v.y, v.base(), r.y, tam.1));
        let mut faltam = vec![];
        for j in j0..=j1 { for i in i0..=i1 {
            let o = (n, i, j);
            let Some((img, visto)) = self.prontos.get_mut(&o) else { faltam.push(o); continue };
            *visto = self.quadro;
            let (com, sem) = area(tam, o);
            let e = (1u64 << n) as f64 * k;
            let lugar = |(x, y, l, a): (u32, u32, u32, u32)| ret(
                r.x + (x as f64 * e) as f32, r.y + (y as f64 * e) as f32, (l as f64 * e) as f32, (a as f64 * e) as f32
            );
            // O recorte cai em pixels inteiros da tela, iguais para os dois vizinhos: sem fresta entre eles.
            q.recortar(lugar(sem));
            q.d.imagem(img, lugar(com), Ajuste::Esticar, 0.0, 1.0);
            q.soltar();
        } }
        // Primeiro o que está mais perto do meio da tela.
        let (mi, mj) = ((i0 + i1) as f32 / 2.0, (j0 + j1) as f32 / 2.0);
        faltam.sort_by(|a, b| { let d = |o: &Onde| (o.1 as f32 - mi).hypot(o.2 as f32 - mj); d(a).total_cmp(&d(b)) });
        faltam.retain(|o| !self.chegaram.iter().any(|c| c.0 == *o));
        if faltam != self.pedidos { self.pedidos = faltam.clone(); let _ = self.pede.send(faltam); }
        while self.prontos.len() > MAXIMO {
            let Some(k) = self.prontos.iter().filter(|(_, v)| v.1 != self.quadro).min_by_key(|(_, v)| v.1).map(|(k, _)| *k) else { break };
            self.prontos.remove(&k);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ler::reduzida;
    fn marcada(l: u32, a: u32) -> Pixels {
        Pixels { l, a, dados: (0..a).flat_map(|y| (0..l).flat_map(move |x| [(x % 251) as u8, (y % 241) as u8, 9, 255])).collect() }
    }
    #[test]
    fn ladrilhos_cobrem_tudo_sem_sobra() {
        for tam in [(2500u32, 1500u32), (1024, 1024), (1, 5000), (1025, 3)] { for n in 0..4u8 {
            let (nl, na) = (tam.0.div_ceil(1 << n), tam.1.div_ceil(1 << n)); let mut soma = 0;
            for j in 0..na.div_ceil(LADO) {
                for i in 0..nl.div_ceil(LADO) {
                    let (com, sem) = area(tam, (n, i, j));
                    soma += sem.2 as u64 * sem.3 as u64;
                    assert!(com.0 <= sem.0 && com.0 + com.2 >= sem.0 + sem.2 && com.0 + com.2 <= nl && com.1 + com.3 <= na);
                }
            }
            assert_eq!(soma, nl as u64 * na as u64);
        } }
    }
    #[test]
    fn recorte_cheio_e_media() {
        let p = marcada(2500, 1500); let r = recortar(&p, (0, 1, 1)); assert_eq!((r.l, r.a), (1028, 1500 - 1022));
        let em = |p: &Pixels, x: u32, y: u32| { let i = ((y * p.l + x) * 4) as usize; [p.dados[i], p.dados[i + 1]] };
        assert_eq!(em(&r, 0, 0), em(&p, 1022, 1022));
        assert_eq!(em(&r, 1027, 477), em(&p, 2049, 1499));
        let m = recortar(
            &Pixels { l: 3, a: 2, dados: vec![0, 0, 0, 255, 100, 0, 0, 255, 50, 0, 0, 255, 0, 0, 0, 255, 100, 0, 0, 255, 70, 0, 0, 255] }, (1, 0, 0)
        );
        assert_eq!((m.l, m.a), (2, 1));
        assert_eq!((em(&m, 0, 0)[0], em(&m, 1, 0)[0]), (50, 60));
    }
    /// O trabalhador entrega os pedaços pedidos, já com a edição; um pedido novo passa na frente do que faltava, e solto ele termina.
    #[test]
    fn pedidos_de_ladrilhos() {
        use crate::ler::testes::{cor, gravar, quadrantes, Pasta};
        use windows::Win32::Graphics::Imaging::GUID_ContainerFormatPng;
        let d = Pasta::nova("ladrilhos"); let p = d.0.join("a.png");
        gravar(&p, &GUID_ContainerFormatPng, &[quadrantes(3000, 1200)], &[]);
        let edicao = Edicao { giro: crate::comandos::DIREITA, ..Default::default() };
        let pedido = |p: &std::path::Path| Pedido { caminho: p.into(), pagina: None, edicao, medida: (3000, 1200) };
        // Os dois pedidos já estão na fila antes de ele começar: do primeiro, nada sai.
        let (pede, recebe) = channel(); let vivo = Arc::new(AtomicBool::new(true)); let veio = std::cell::RefCell::new(vec![]);
        pede.send(vec![(0, 1, 0), (0, 1, 1)]).unwrap(); pede.send(vec![(0, 0, 0), (1, 0, 0), (0, 1, 2)]).unwrap(); drop(pede);
        trabalhar(pedido(&p), recebe, vivo.clone(), |a| veio.borrow_mut().push(a));
        let veio = veio.into_inner();
        let Aviso::Pronta { l: 1200, a: 3000 } = veio[0] else { panic!("a medida é a da foto girada") };
        let pedacos: Vec<_> = veio[1..].iter().map(|a| match a { Aviso::Pedaco(o, p) => (*o, (p.l, p.a)), _ => panic!("só pedaços") }).collect();
        assert_eq!(pedacos, [((0, 0, 0), (1026, 1026)), ((1, 0, 0), (600, 1026)), ((0, 1, 2), (178, 954))]);
        // À direita, o canto azul de baixo à esquerda sobe para o alto à esquerda.
        let Aviso::Pedaco(_, px) = &veio[1] else { unreachable!() };
        assert_eq!((cor(px, 0, 0), cor(px, 700, 0)), ([255, 0, 0, 255], [0, 0, 255, 255]));
        // Solto antes de abrir, não diz nada; sem o arquivo, diz o motivo.
        for (p, solto) in [(p.clone(), true), (d.0.join("sumiu.png"), false)] {
            let (pede, recebe) = channel(); pede.send(vec![(0, 0, 0)]).unwrap(); drop(pede);
            vivo.store(!solto, Relaxed);
            let veio = std::cell::RefCell::new(vec![]);
            trabalhar(pedido(&p), recebe, vivo.clone(), |a| veio.borrow_mut().push(a));
            let veio = veio.into_inner();
            assert!(if solto { veio.is_empty() } else { matches!(veio[..], [Aviso::Falhou(Falha::Sumiu)]) }, "{solto}: {}", veio.len());
        }
    }
    #[test]
    fn nivel_conforme_o_zoom() { assert_eq!([nivel(3.0), nivel(1.0), nivel(0.9), nivel(0.5), nivel(0.3), nivel(0.25), nivel(0.0001)], [0, 0, 0, 1, 1, 2, 6]); }
    #[test]
    fn memoria_curta_reduz() {
        assert_eq!(teto((6000, 4000), 24_000_000), None);
        let t = teto((40_000, 30_000), 300_000_000).unwrap();
        let (l, a) = reduzida((40_000, 30_000), t);
        assert!((l as u64 * a as u64) <= 300_100_000 && l > 19_900);
        assert!(pixels_na_memoria() >= 24_000_000);
    }
}
