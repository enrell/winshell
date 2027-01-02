//! Põe dentro de cada programa o manifesto (controles atuais, nitidez por monitor, sem administrador), o ícone, o nome e a
//! versão. Usa só o linker: o arquivo de recursos é montado aqui, sem o compilador de recursos do Windows.
use std::{env, fs, path::Path};

/// Programa e o nome que o Windows mostra no Gerenciador de Tarefas e em "Abrir com".
const PROGRAMAS: [(&str, &str); 15] = [
    ("winshell-player", "winshell Player"),
    ("winshell", "winshell"),
    ("winshell-setup", "winshell Setup"),
    ("winshell-copias", "winshell Clipboard"),
    ("winshell-voz", "winshell Voice Typing"),
    ("winshell-arquivos", "winshell Files"),
    ("winshell-ajustes", "winshell Settings"),
    ("winshell-imagens", "winshell Images"),
    ("winshell-captura", "winshell Capture"),
    ("winshell-notas", "winshell Notes"),
    ("winshell-tarefas", "winshell Tasks"),
    ("winshell-inicio", "winshell Startup"),
    ("winshell-guarda", "winshell Taskbar Guard"),
    ("winshell-janelas", "winshell Window Helper"),
    ("winshell-sensores", "winshell Sensor Helper"),
];

/// Bibliotecas do Windows que só um canto de cada programa usa: são abertas na hora do uso, não junto com a janela. Além de abrir mais
/// rápido, o programa abre onde elas não existem: Windows N, sem os recursos de mídia, e Windows Server.
/// `dxva2`, do brilho dos monitores, fica de fora: aberta depois da placa de vídeo, o driver gasta até 40 MB a mais.
const TARDIAS: [(&str, &[&str]); 9] = [
    ("winshell-player", &["mfplat", "mfreadwrite"]),
    ("winshell-captura", &["mfplat", "mfreadwrite"]),
    ("winshell", &["version", "winhttp"]),
    ("winshell-copias", &["cabinet", "crypt32", "version"]),
    ("winshell-voz", &["version", "winhttp"]),
    ("winshell-arquivos", &["mfplay"]),
    ("winshell-imagens", &["shlwapi"]),
    ("winshell-ajustes", &["crypt32", "iphlpapi", "pdh", "powrprof", "secur32", "shlwapi", "version", "wevtapi", "winhttp", "wintrust", "wlanapi", "wscapi", "wtsapi32"]),
    ("winshell-tarefas", &["crypt32", "iphlpapi", "pdh", "version", "wintrust"]),
];

fn alinhar(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }
fn largo(t: &str) -> Vec<u8> { t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }

/// Um recurso no formato .res: cabeçalho com tipo e número, depois os dados.
fn recurso(saida: &mut Vec<u8>, tipo: u16, numero: u16, idioma: u16, dados: &[u8]) {
    alinhar(saida); saida.extend((dados.len() as u32).to_le_bytes()); saida.extend(32u32.to_le_bytes());
    for n in [0xFFFF, tipo, 0xFFFF, numero] { saida.extend(n.to_le_bytes()); }
    saida.extend(0u32.to_le_bytes()); saida.extend(0x1030u16.to_le_bytes()); saida.extend(idioma.to_le_bytes()); saida.extend([0; 8]); saida.extend(dados); alinhar(saida);
}
/// Bloco da informação de versão: tamanho, tamanho do valor, se é texto, nome, valor e filhos.
fn bloco(nome: &str, texto: bool, valor: &[u8], filhos: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0, 0]; let n = if texto { valor.len() / 2 } else { valor.len() }; v.extend((n as u16).to_le_bytes()); v.extend((texto as u16).to_le_bytes()); v.extend(largo(nome)); alinhar(&mut v); v.extend(valor);
    for f in filhos { alinhar(&mut v); v.extend(f); } let t = v.len() as u16; v[..2].copy_from_slice(&t.to_le_bytes()); v
}
fn versao(programa: &str, descricao: &str) -> Vec<u8> {
    let texto = env::var("CARGO_PKG_VERSION").unwrap(); let n: Vec<u16> = texto.split('.').map(|p| p.parse().unwrap_or(0)).chain([0]).collect(); let (alto, baixo) = ((n[0] as u32) << 16 | n[1] as u32, (n[2] as u32) << 16);
    let fixo: Vec<u8> = [0xFEEF04BD, 0x10000, alto, baixo, alto, baixo, 0x3F, 0, 0x40004, 1, 0, 0, 0u32].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let linhas: Vec<Vec<u8>> = [("FileDescription", descricao), ("ProductName", "winshell"), ("LegalCopyright", "MIT License"), ("FileVersion", &texto), ("ProductVersion", &texto), ("OriginalFilename", &format!("{programa}.exe")), ("InternalName", programa)].iter().map(|(k, v)| bloco(k, true, &largo(v), &[])).collect();
    let tabela = bloco("StringFileInfo", true, &[], &[bloco("040904B0", true, &[], &linhas)]); let idioma = bloco("VarFileInfo", true, &[], &[bloco("Translation", false, &[0x09, 0x04, 0xB0, 0x04], &[])]);
    bloco("VS_VERSION_INFO", false, &fixo, &[tabela, idioma])
}

fn main() {
    println!("cargo:rerun-if-changed=winshell.manifest"); println!("cargo:rerun-if-changed=recursos"); println!("cargo:rerun-if-changed=build.rs");
    let raiz = env::var("CARGO_MANIFEST_DIR").unwrap(); let raiz = Path::new(&raiz); let saida = env::var("OUT_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED"); println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO"); /* Sem a hora dentro do arquivo: o que não mudou sai igual, e a instalação não precisa fechá-lo. */ println!("cargo:rustc-link-arg-bins=/Brepro"); println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", raiz.join("winshell.manifest").display());
    // As do desenho abrem junto com a placa de vídeo, em outra linha de execução: veja `gpu::adiantar`.
    for programa in ["winshell", "winshell-copias", "winshell-voz", "winshell-arquivos", "winshell-ajustes", "winshell-imagens", "winshell-captura", "winshell-player", "winshell-tarefas"] {
        for d in ["d2d1", "d3d11", "dwrite", "uiautomationcore"] { println!("cargo:rustc-link-arg-bin={programa}=/DELAYLOAD:{d}.dll"); }
    }
    for (programa, dlls) in TARDIAS {
        println!("cargo:rustc-link-arg-bin={programa}=delayimp.lib");
        // Os testes não usam todas: o aviso de que uma sobrou não interessa.
        println!("cargo:rustc-link-arg-bin={programa}=/IGNORE:4199");
        for d in dlls { println!("cargo:rustc-link-arg-bin={programa}=/DELAYLOAD:{d}.dll"); }
    }
    for (programa, descricao) in PROGRAMAS {
        // O formato começa com um recurso vazio, que é a assinatura do arquivo.
        let mut v = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]; v.extend([0; 16]);
        let icone = if programa == "winshell-setup" { "winshell" } else { programa };
        if let Ok(ico) = fs::read(raiz.join("recursos").join(format!("{icone}.ico"))) {
            let quantos = u16::from_le_bytes([ico[4], ico[5]]) as usize; let mut grupo = ico[..6].to_vec();
            for i in 0..quantos { let e = &ico[6 + 16 * i..][..16]; let n = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap()) as usize; recurso(&mut v, 3, i as u16 + 1, 0, &ico[n(12)..n(12) + n(8)]); grupo.extend(&e[..12]); grupo.extend((i as u16 + 1).to_le_bytes()); }
            recurso(&mut v, 14, 1, 0, &grupo);
        }
        recurso(&mut v, 16, 1, 0x0409, &versao(programa, descricao)); let p = Path::new(&saida).join(format!("{programa}.res")); fs::write(&p, v).unwrap();
        println!("cargo:rustc-link-arg-bin={programa}={}", p.display());
    }
}
