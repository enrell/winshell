//! O que só se descobre abrindo cada arquivo: formato da foto, álbum, duração, de onde foi baixado. Tudo em segundo
//! plano, primeiro o que está na tela. Arquivos que só existem na nuvem nunca são lidos: isso os baixaria.
use super::{cabecalhos, enderecos::tomar, fundo::*, itens::*, listar};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::PROPERTYKEY, Storage::EnhancedStorage::*, System::Com::StructuredStorage::*, UI::Shell::PropertiesSystem::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub caminho: PathBuf,
    pub modif: i64,
    pub tipo: Tipo,
}
pub struct Leitor(pub Arc<Fila<Pedido>>);
impl Leitor {
    pub fn novo(canal: &Canal) -> Leitor {
        let f = Fila::<Pedido>::nova();
        for _ in 0..3 {
            let (f, c) = (f.clone(), canal.clone());
            trabalhar("detalhes", move || {
                let (mut v, mut feitos) = (vec![], vec![]);
                let mut desde = Instant::now();
                loop {
                    let cheio = !v.is_empty() && desde.elapsed() > Duration::from_millis(80);
                    let p = match if cheio { None } else { f.tirar_ja() } {
                        Some(p) => p,
                        // Só espera de mãos vazias: outro leitor pode ter levado o último da fila, e o que está pronto aqui não chegaria.
                        None => {
                            if !v.is_empty() && !c.mandar(Novidade::Extras(std::mem::take(&mut v))) {
                                return;
                            }
                            feitos.drain(..).for_each(|p| f.acabou(&p));
                            let Some(p) = f.tirar() else { return };
                            desde = Instant::now();
                            p
                        }
                    };
                    v.push((p.caminho.clone(), p.modif, ler(&p.caminho, p.tipo)));
                    feitos.push(p);
                }
            });
        }
        Leitor(f)
    }
}
impl Drop for Leitor {
    fn drop(&mut self) {
        self.0.fechar();
    }
}

pub fn ler(p: &Path, tipo: Tipo) -> Extra {
    let mut e = Extra::default();
    match tipo {
        Tipo::Pasta => {
            let mut n = 0u32;
            let ok = listar::pasta(p, &Parar::default(), &mut |i| {
                n += !i.oculto() as u32;
                n < 100_000
            });
            e.itens = ok.is_ok().then_some(n);
            return e;
        }
        Tipo::Imagem => match cabecalhos::ler(p) {
            Some(f) => {
                e.dim = Some((f.l, f.a));
                e.quando = f.tirada;
            }
            None => {
                if let Some(s) = propriedades(p) {
                    e.dim = par(&s, &PKEY_Image_HorizontalSize, &PKEY_Image_VerticalSize);
                }
            }
        },
        Tipo::Musica | Tipo::Video => {
            if let Some(s) = propriedades(p) {
                e.dur = numero(&s, &PKEY_Media_Duration).map(|d| (d / SEGUNDO as u64) as u32).filter(|d| *d > 0);
                e.titulo = texto(&s, &PKEY_Title);
                e.artista = texto(&s, &PKEY_Music_Artist);
                if tipo == Tipo::Musica {
                    e.album = texto(&s, &PKEY_Music_AlbumTitle);
                    e.ano = numero(&s, &PKEY_Media_Year).unwrap_or(0) as u32;
                    e.faixa = numero(&s, &PKEY_Music_TrackNumber).unwrap_or(0) as u32;
                } else {
                    e.dim = par(&s, &PKEY_Video_FrameWidth, &PKEY_Video_FrameHeight);
                }
            }
        }
        _ => {}
    }
    e.origem = origem(p).unwrap_or_default();
    e
}
fn propriedades(p: &Path) -> Option<IPropertyStore> {
    unsafe { SHGetPropertyStoreFromParsingName(&largo(p), None, GPS_BESTEFFORT).ok() }
}
fn numero(s: &IPropertyStore, k: &PROPERTYKEY) -> Option<u64> {
    let v = unsafe { s.GetValue(k).ok()? };
    if v.is_empty() {
        None
    } else {
        unsafe { PropVariantToUInt64(&v).ok() }
    }
}
fn texto(s: &IPropertyStore, k: &PROPERTYKEY) -> String {
    let Ok(v) = (unsafe { s.GetValue(k) }) else { return String::new() };
    if v.is_empty() {
        return String::new();
    }
    // Vários artistas vêm como lista; o próprio Windows junta com ponto e vírgula.
    unsafe { PropVariantToStringAlloc(&v) }.map(tomar).unwrap_or_default().trim().chars().take(300).collect()
}
fn par(s: &IPropertyStore, a: &PROPERTYKEY, b: &PROPERTYKEY) -> Option<(u32, u32)> {
    Some((numero(s, a)? as u32, numero(s, b)? as u32)).filter(|d| d.0 > 0 && d.1 > 0)
}

/// O site de onde veio, pela marca que o navegador deixa junto do arquivo.
pub fn origem(p: &Path) -> Option<String> {
    let mut c = longo(p).into_os_string();
    c.push(":Zone.Identifier");
    let b = std::fs::read(c).ok()?;
    de_zona(&String::from_utf8_lossy(&b[..b.len().min(16 * 1024)]))
}
fn de_zona(t: &str) -> Option<String> {
    let campo = |n: &str| t.lines().find_map(|l| l.trim().strip_prefix(n)).map(str::trim).filter(|u| u.starts_with("http"));
    // A página onde você clicou diz mais que o servidor de arquivos por trás dela.
    let u = campo("ReferrerUrl=").or_else(|| campo("HostUrl="))?;
    let casa = u.split("://").nth(1)?.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
    let casa = casa.strip_prefix("www.").unwrap_or(casa);
    (!casa.is_empty() && casa.len() < 200).then(|| casa.to_lowercase())
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Um leitor esperava o próximo pedido com detalhes prontos na mão. Se outro levava o último da fila, eles só chegavam quando a pessoa
    /// mexesse em mais alguma coisa.
    #[test]
    fn nenhum_detalhe_fica_na_mao_de_quem_leu() {
        let (tx, rx) = std::sync::mpsc::channel();
        let l = Leitor::novo(&Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() });
        for volta in 0..1500 {
            l.0.por((0..7).map(|k| Pedido { caminho: format!(r"Q:\nada\{k}.txt").into(), modif: volta, tipo: Tipo::Documento }).collect());
            let mut falta = 7;
            while falta > 0 {
                match rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(Novidade::Extras(v)) => falta -= v.iter().filter(|x| x.1 == volta).count(),
                    _ => panic!("volta {volta}: {falta} detalhes não chegaram"),
                }
            }
        }
    }
    #[test]
    fn de_onde_veio() {
        assert_eq!(
            de_zona("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.Exemplo.com.br/x?y=1\r\nHostUrl=https://cdn.net/a.zip\r\n").as_deref(),
            Some("exemplo.com.br")
        );
        assert_eq!(de_zona("ZoneId=3\nHostUrl=https://u:s@cdn.net:8080/a").as_deref(), Some("cdn.net"));
        assert_eq!(de_zona("ZoneId=3\nHostUrl=about:internet"), None);
        assert_eq!(de_zona(""), None);
    }
    #[test]
    fn conta_itens_e_le_origem() {
        let d = std::env::temp_dir().join(format!("winshell-det-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), "x").unwrap();
        std::fs::write(d.join("a.txt:Zone.Identifier"), "[ZoneTransfer]\nZoneId=3\nHostUrl=https://site.org/a.txt").unwrap();
        assert_eq!(ler(&d, Tipo::Pasta).itens, Some(2));
        assert_eq!(ler(&d.join("a.txt"), Tipo::Documento).origem, "site.org");
        assert_eq!(ler(&d.join("nada"), Tipo::Pasta).itens, None);
        std::fs::remove_dir_all(d).unwrap();
    }
}
