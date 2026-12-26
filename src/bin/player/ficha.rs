//! O que o arquivo diz de si: título, artista, disco, capa e a cor dela. Lido em outra linha.
//! `unsafe` aqui: propriedades do shell; cada texto é copiado e devolvido.
use std::path::Path;
use windows::{
    core::*,
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{PKEY_Music_AlbumTitle, PKEY_Music_Artist, PKEY_Title},
        System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
        UI::Shell::PropertiesSystem::*,
    },
};
use winshell::ui::{imagem, Cor, Pixels};

#[derive(Default)]
pub struct Ficha {
    pub titulo: String,
    pub artista: String,
    pub disco: String,
    pub capa: Option<Pixels>,
    /// A cor mais viva da capa.
    pub cor: Option<u32>,
}
pub fn ler(c: &Path, com_capa: bool) -> Ficha {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let p: Option<IPropertyStore> = SHGetPropertyStoreFromParsingName(&HSTRING::from(c), None, GPS_DEFAULT).ok();
        let texto = |k: &PROPERTYKEY| {
            let v = p.as_ref()?.GetValue(k).ok()?;
            let t = PropVariantToStringAlloc(&v).ok()?;
            let s = t.to_string().ok();
            CoTaskMemFree(Some(t.0 as _));
            s.map(|s| s.trim().to_string())
        };
        let capa = com_capa.then(|| imagem::capa(c, 640).ok()).flatten().filter(|p| p.l >= 64 && p.a >= 64);
        Ficha {
            titulo: texto(&PKEY_Title).unwrap_or_default(),
            artista: texto(&PKEY_Music_Artist).unwrap_or_default(),
            disco: texto(&PKEY_Music_AlbumTitle).unwrap_or_default(),
            cor: capa.as_ref().and_then(cor_de),
            capa,
        }
    }
}
/// A cor forte que mais aparece. Uma média de tudo daria sempre um marrom: aqui os tons são separados em doze e vence o maior.
fn cor_de(p: &Pixels) -> Option<u32> {
    let mut tons = [([0f32; 3], 0f32); 13];
    for c in p.dados.chunks_exact(4).step_by(17) {
        let (b, g, r) = (c[0] as f32, c[1] as f32, c[2] as f32);
        let (maior, menor) = (r.max(g).max(b), r.min(g).min(b));
        let d = maior - menor;
        let tom = if d < 24.0 {
            12
        } else {
            let h = if maior == r { ((g - b) / d).rem_euclid(6.0) } else if maior == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
            (h * 2.0) as usize % 12
        };
        // Os cinzas só ganham quando não há quase mais nada.
        let k = if tom == 12 { 0.02 } else { d / 255.0 };
        for (s, v) in tons[tom].0.iter_mut().zip([r, g, b]) {
            *s += v * k;
        }
        tons[tom].1 += k;
    }
    let (s, peso) = tons.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let c = s.map(|v| (v / peso.max(1e-6)).min(255.0) as u32);
    (peso > 0.0).then(|| c[0] << 16 | c[1] << 8 | c[2])
}
/// O fundo da tela de música: a cor da capa, escura o bastante para o texto branco.
pub fn fundo(cor: u32) -> Cor {
    let mut c = Cor::hex(cor);
    let luz = 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
    let k = (0.18 / luz.max(0.01)).min(1.0);
    (c.r, c.g, c.b) = (c.r * k, c.g * k, c.b * k);
    c.fixa()
}

#[cfg(test)]
mod testes {
    use super::*;
    use winshell::ui::BRANCO;
    #[test]
    fn cor_da_capa() {
        // Quase tudo cinza com um canto laranja: ganha o laranja.
        let p = Pixels { l: 100, a: 10, dados: (0..1000).flat_map(|i| if i % 10 < 3 { [0, 120, 255, 255] } else { [90, 90, 90, 255] }).collect() };
        let c = cor_de(&p).unwrap();
        assert!(c >> 16 > 240 && c & 0xFF < 20, "{c:06x}");
        assert_eq!(cor_de(&Pixels { l: 0, a: 0, dados: vec![] }), None);
        for c in [0xffffff, 0xffee00, 0x00ff80, 0x101010, 0xff0000] {
            assert!(fundo(c).contraste(&BRANCO.fixa()) >= 7.0, "{c:06x}");
        }
    }
}
