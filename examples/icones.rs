//! Desenha os ícones dos programas em `recursos/*.ico`, com os mesmos desenhos da interface. `cargo run --example icones`.
use winshell::ui::{imagem::marca_de, *};

/// Nome, fundo e as partes do desenho com a cor de cada uma.
type Programa = (&'static str, Cor, &'static [(&'static str, Cor)]);
const PROGRAMAS: [Programa; 11] = [
    // Cheio: um traço fecha o meio do triângulo e outro faz a volta.
    ("winshell-player", MARINHO, &[("M8 5l11 7-11 7z", AMARELO), ("M10 9l5 3-5 3z", AMARELO)]),
    ("winshell-captura", BRANCO, &[(ic::CAPTURA, CORAL)]),
    ("winshell", MARINHO, &[("M4 6 L10 12 L4 18", AMARELO), ("M13 18 H20", CORAL)]),
    ("winshell-copias", BRANCO, &[(ic::COPIAR, TINTA)]),
    ("winshell-voz", Cor::hex(0xb9ee5a), &[(ic::MICROFONE, TINTA)]),
    ("winshell-arquivos", AMARELO, &[(ic::PASTA, TINTA)]),
    ("winshell-ajustes", AZUL, &[(ic::AJUSTES, TINTA)]),
    ("winshell-imagens", CORAL, &[(ic::IMAGEM, TINTA)]),
    ("winshell-notas", VERDE, &[(ic::DOCUMENTO, TINTA)]),
    ("winshell-tarefas", LARANJA, &[(ic::LISTA, TINTA)]),
    ("winshell-inicio", VIOLETA, &[(ic::FOGUETE, TINTA)]),
];

fn main() -> windows::core::Result<()> {
    std::fs::create_dir_all("recursos")?; let tmp = std::env::temp_dir().join(format!("winshell-icone-{}.png", std::process::id()));
    for (nome, fundo, partes) in PROGRAMAS {
        // Um arquivo .ico é um índice seguido de imagens PNG, uma por tamanho.
        let mut imagens = vec![]; for lado in [16u32, 20, 24, 32, 40, 48, 64, 256] { marca_de(partes, fundo, lado)?.gravar_png(&tmp)?; imagens.push((lado, std::fs::read(&tmp)?)); }
        let mut v = vec![0, 0, 1, 0]; v.extend((imagens.len() as u16).to_le_bytes()); let mut onde = 6 + 16 * imagens.len() as u32;
        for (lado, p) in &imagens { v.extend([*lado as u8, *lado as u8, 0, 0, 1, 0, 32, 0]); v.extend((p.len() as u32).to_le_bytes()); v.extend(onde.to_le_bytes()); onde += p.len() as u32; } for (_, p) in imagens { v.extend(p); }
        std::fs::write(format!("recursos/{nome}.ico"), v)?; println!("recursos/{nome}.ico");
    }
    std::fs::remove_file(tmp)?; janela::encerrar(); Ok(())
}
