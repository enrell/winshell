//! Salvar: lê o original inteiro, refaz a edição na resolução cheia, grava em um arquivo temporário na mesma pasta, confere e só então troca.
//! Se algo falhar no caminho, o original continua como estava.
//! `unsafe` aqui: codificadores do WIC e a troca de arquivos do Windows. Os trechos passados têm o tamanho pedido.
use std::{path::{Path, PathBuf}, sync::Arc, time::Duration};
use windows::{core::*, Win32::{Foundation::*, Graphics::Imaging::*, Storage::FileSystem::*, System::Com::StructuredStorage::*, System::Variant::VARIANT}};
use winshell::{nomes::largo, ui::{imagem::wic, Pixels}};

use crate::{
    edicao::{aplicar_dono, por_faixas, Edicao, Giro}, ler::{abrir_lido, abrir_memoria, nunca, perfis, transparente, Aberta, Falha}, lista::{nome, Foto},
    miolo::{com_informacoes, com_posicao, inteiro, png_animado, resto_do_jpeg},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato { Jpeg, Png, Tiff, Bmp }
impl Formato {
    pub const TODOS: [Formato; 4] = [Formato::Jpeg, Formato::Png, Formato::Tiff, Formato::Bmp];
    pub fn de_numero(n: u32) -> Formato { Formato::TODOS.get(n as usize).copied().unwrap_or(Formato::Jpeg) }
    pub fn nome(self) -> &'static str { match self { Formato::Jpeg => "JPEG", Formato::Png => "PNG", Formato::Tiff => "TIFF", Formato::Bmp => "BMP" } }
    pub fn extensao(self) -> &'static str { match self { Formato::Jpeg => "jpg", Formato::Png => "png", Formato::Tiff => "tif", Formato::Bmp => "bmp" } }
    pub fn de_extensao(e: &str) -> Option<Formato> {
        match e {
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(Formato::Jpeg),
            "png" => Some(Formato::Png),
            "tif" | "tiff" => Some(Formato::Tiff),
            "bmp" | "dib" => Some(Formato::Bmp),
            _ => None
        }
    }
    fn guid(self) -> GUID {
        match self {
            Formato::Jpeg => GUID_ContainerFormatJpeg,
            Formato::Png => GUID_ContainerFormatPng,
            Formato::Tiff => GUID_ContainerFormatTiff,
            Formato::Bmp => GUID_ContainerFormatBmp
        }
    }
    fn de_guid(g: GUID) -> Option<Formato> { Formato::TODOS.into_iter().find(|f| f.guid() == g) }
}

/// De onde vêm os pixels: de um arquivo ou de uma imagem colada (com a transparência aplicada).
#[derive(Clone)]
pub enum Origem { Arquivo(PathBuf, Option<u32>), Memoria(Arc<Pixels>) }
pub struct Pedido { pub origem: Origem, pub edicao: Edicao, pub destino: PathBuf, pub formato: Formato, /// De 1 a 100, só no JPEG.
    pub qualidade: u32, /// Troca o arquivo original. Traz a chave que ele tinha ao ser aberto, para não apagar uma mudança feita por outro programa.
    pub por_cima: Option<u64> }

/// O que se pediu, ou uma frase dizendo por que não deu.
type Resposta<T> = std::result::Result<T, String>;

/// Grava e devolve o arquivo novo.
pub fn gravar(p: &Pedido) -> Resposta<Foto> { gravar_com(p, escrever, substituir) }
/// `escrever` e `substituir` vêm de fora para os testes falharem em cada ponto do caminho.
fn gravar_com(
    p: &Pedido, escrever: impl Fn(&Pedido, &Path) -> Resposta<((u32, u32), Giro)>, substituir: impl Fn(&Path, &Path, &Path) -> Result<()>
) -> Resposta<Foto> {
    match p.por_cima {
        Some(k) => pode_mudar(&p.destino, k)?,
        None if p.destino.exists() => return Err(t!("There's already a file with this name.").into()),
        None => {}
    }
    let pasta = p.destino.parent().filter(|d| d.is_dir()).ok_or(t!("The folder no longer exists."))?;
    let temp = Temporario(pasta.join(format!(".winshell-{:x}.tmp", winshell::ui::id((&p.destino, std::process::id(), std::time::SystemTime::now())))));
    limpar_sobras(pasta);
    let (medida, giro) = escrever(p, &temp.0)?;
    conferir(&temp.0, medida, giro)?;
    if let Some(k) = p.por_cima {
        // Refazer uma foto grande leva segundos: outro programa pode ter mexido nela nesse tempo.
        pode_mudar(&p.destino, k)?;
        trocar(temp, &p.destino, substituir)?;
    } else {
        mover(&temp.0, &p.destino, false).map_err(
            |e| if e.code() == ERROR_ALREADY_EXISTS.to_hresult() { t!("There's already a file with this name.").into() } else { erro(e) }
        )?;
    }
    Foto::de(&p.destino).map_err(|e| frase(&Falha::de_io(&e)))
}
/// Ninguém mexeu no original desde que ele foi aberto, e o Windows deixa mudá-lo.
fn pode_mudar(p: &Path, chave: u64) -> Resposta<()> {
    let agora = std::fs::metadata(p).map_err(|e| frase(&Falha::de_io(&e)))?;
    if Foto::com(p.into(), &agora).chave() != chave { return Err(t!("Another program changed this file. Open it again before saving over it.").into()); }
    if agora.permissions().readonly() { return Err(t!("This photo is marked as read-only. Save a copy instead.").into()); }
    Ok(())
}
/// Por que só dá para salvar uma cópia, se for o caso: o que se perderia trocando o original não volta mais.
pub fn so_copia(bytes: &[u8], f: &Aberta) -> Option<&'static str> {
    if f.quadros > 1 { return Some(t!("This file has more than one page, and only this one would be left. Save a copy instead.")); }
    if png_animado(bytes) { return Some(t!("This image is animated, and only the first frame would be left. Save a copy instead.")); }
    if f.tons_a_mais() { return Some(t!("Saving over this photo would lose some of its colors. Save a copy instead.")); }
    (!inteiro(bytes)).then(incompleta)
}
pub fn incompleta() -> &'static str { t!("Part of this photo is missing, so the original was left alone. Save a copy instead.") }
/// Espera o arquivo chegar ao disco, lê de volta e vê se é o que devia ser.
fn conferir(temp: &Path, medida: (u32, u32), giro: Giro) -> Resposta<()> {
    let no_disco = std::fs::OpenOptions::new().write(true).open(temp).and_then(|f| match f.sync_all() {
        // Alguns discos de rede e na nuvem não sabem esperar. A leitura logo abaixo ainda confere.
        Err(e) if matches!(e.raw_os_error(), Some(1 | 50)) => Ok(()),
        r => r
    });
    no_disco.map_err(|e| frase(&Falha::de_io(&e)))?;
    let ruim = |_| t!("The saved file couldn't be read back. Nothing was replaced.");
    let b = std::fs::read(temp).map_err(|e| ruim(Falha::de_io(&e)))?;
    let novo = abrir_memoria(&b, None).map_err(ruim)?;
    if !inteiro(&b) || (novo.medida, novo.giro) != (medida, giro) || novo.para_tela(Some(512), &nunca).map_or(true, |r| r.parcial) {
        return Err(t!("The saved file came out incomplete. Nothing was replaced.").into());
    }
    Ok(())
}
/// Um programa que morre no meio da gravação deixa o temporário para trás. Depois de um dia, ninguém mais está escrevendo nele. Se houver uma
/// reserva na pasta, foi uma troca que parou no meio, e ali pode estar o que resta da foto: nada é apagado.
fn limpar_sobras(pasta: &Path) {
    let (mut velhos, mut reserva) = (vec![], false);
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        reserva |= n.contains(RESERVA);
        let nosso = n.strip_prefix(".winshell-").and_then(|n| n.strip_suffix(".tmp")).is_some_and(|n| n.bytes().all(|b| b.is_ascii_hexdigit()));
        // O que ficou de propósito está marcado como somente leitura (`fica`).
        let sobrou = || e.metadata().is_ok_and(
            |m| !m.permissions().readonly() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(24 * 60 * 60)))
        );
        if nosso && sobrou() { velhos.push(e.path()); }
    }
    if !reserva { for p in velhos { let _ = std::fs::remove_file(p); } }
}
/// O arquivo temporário some se a gravação não chegar ao fim.
struct Temporario(PathBuf);
impl Temporario {
    /// É tudo o que sobrou: não pode sumir, nem agora nem na próxima limpeza.
    fn fica(self) -> String {
        if let Ok(m) = std::fs::metadata(&self.0) { let mut p = m.permissions(); p.set_readonly(true); let _ = std::fs::set_permissions(&self.0, p); }
        let n = nome(&self.0);
        std::mem::forget(self);
        n
    }
}
impl Drop for Temporario { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

pub fn frase(f: &Falha) -> String {
    match f {
        Falha::SemPermissao => t!("Windows doesn't allow saving in this folder. Choose another.").into(),
        Falha::Outra(t) => t.clone(),
        f => format!("{}.", f.titulo())
    }
}
fn erro(e: Error) -> String {
    match WIN32_ERROR((e.code().0 & 0xFFFF) as u32) {
        ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL => t!("The disk is full.").into(),
        ERROR_WRITE_PROTECT => t!("The disk is write-protected.").into(),
        ERROR_UNABLE_TO_REMOVE_REPLACED | ERROR_UNABLE_TO_MOVE_REPLACEMENT | ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 => frase(&Falha::EmUso),
        _ if e.code() == E_OUTOFMEMORY => frase(&Falha::Memoria),
        c if e.code().0 as u32 >> 16 == 0x8007 => frase(&Falha::de_io(&std::io::Error::from_raw_os_error(c.0 as i32))),
        _ => t!("Windows couldn't save in this format.").into(),
    }
}

// A troca --------------------------------------------------------------------------------------------------------------
/// O Windows troca um arquivo em dois passos: tira o original do nome dele e põe o novo no lugar. Se para entre um e outro, a foto some. Por
/// isso o original fica com um nome de reserva até o fim, e uma troca que parou no meio é desfeita.
fn trocar(temp: Temporario, destino: &Path, substituir: impl Fn(&Path, &Path, &Path) -> Result<()>) -> Resposta<()> {
    let reserva = nome_de_reserva(destino);
    let Err(e) = insistir(|| substituir(&temp.0, destino, &reserva)) else {
        let _ = insistir(|| Ok(std::fs::remove_file(&reserva)?));
        return Ok(());
    };
    match saida(e.code(), destino.exists(), reserva.exists()) {
        Saida::Desistir if e.code() == E_ACCESSDENIED => Err(t!("Windows doesn't allow changing this file. Save a copy instead.").into()),
        Saida::Desistir => Err(erro(e)),
        Saida::Direto => mover(&temp.0, destino, true).map_err(erro),
        Saida::Devolver => match insistir(|| mover(&reserva, destino, false)) {
            Ok(()) => Err(erro(e)),
            Err(_) => {
                temp.fica();
                Err(tf!("The save stopped halfway. The original photo is in the same folder, named “{}”."; nome(&reserva)))
            }
        },
        Saida::PorNova => match insistir(|| mover(&temp.0, destino, false)) {
            Ok(()) => Ok(()),
            Err(_) => Err(tf!("The save stopped halfway. The edited photo is in the same folder, named “{}”."; temp.fica()))
        },
        Saida::Separar => {
            let (base, ext) = (destino.file_stem().unwrap_or_default().to_string_lossy(), crate::ler::extensao(destino));
            let livre = destino.with_file_name(nome_livre(destino.parent().unwrap_or(destino), &base, &ext));
            let onde = if mover(&reserva, &livre, false).is_ok() { livre } else { reserva };
            Err(tf!("Another program created “{}” while it was being saved. The original photo is now “{}”."; nome(destino), nome(&onde)))
        }
    }
}
/// O que fazer com uma troca que falhou, pelo que ficou na pasta. O nome da foto nunca pode ficar vazio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saida { /// O original não saiu do lugar.
    Desistir, /// Este disco não sabe trocar guardando permissões e datas: troca só o conteúdo.
    Direto, /// O original ficou com o nome de reserva.
    Devolver, /// O original não está mais na pasta: resta a versão nova.
    PorNova, /// Nesse instante alguém criou outro arquivo com o nome da foto: ficam os dois.
    Separar }
fn saida(erro: HRESULT, original: bool, reserva: bool) -> Saida {
    let nao_sabe = [ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, ERROR_INVALID_PARAMETER].iter().any(|c| c.to_hresult() == erro);
    match (original, reserva) {
        (true, false) => if nao_sabe { Saida::Direto } else { Saida::Desistir },
        (false, true) => Saida::Devolver,
        (false, false) => Saida::PorNova,
        (true, true) => Saida::Separar,
    }
}
const RESERVA: &str = ".winshell-old";
/// O nome diz de quem é: se a luz acabar nesse instante, a pessoa ainda acha a foto.
fn nome_de_reserva(destino: &Path) -> PathBuf {
    let mut base = nome(destino);
    // Um nome de arquivo tem no máximo 255 letras.
    while base.encode_utf16().count() > 235 { base.pop(); }
    let n = |k: u32| destino.with_file_name(if k == 1 { format!("{base}{RESERVA}") } else { format!("{base}{RESERVA}{k}") });
    (1..1000).map(n).find(|p| !p.exists()).unwrap_or_else(|| n(1000))
}
/// Guarda permissões, atributos e a data de criação do original.
fn substituir(novo: &Path, destino: &Path, reserva: &Path) -> Result<()> {
    unsafe { ReplaceFileW(&largo(destino), &largo(novo), &largo(reserva), REPLACE_FILE_FLAGS(0), None, None) }
}
fn mover(de: &Path, para: &Path, por_cima: bool) -> Result<()> {
    unsafe { MoveFileExW(&largo(de), &largo(para), if por_cima { MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH } else { MOVEFILE_WRITE_THROUGH }) }
}
/// Repete por meio segundo enquanto outro programa segura o arquivo: o antivírus e as cópias de segurança abrem o que acabou de ser gravado.
fn insistir(mut f: impl FnMut() -> Result<()>) -> Result<()> {
    const PASSAM: [WIN32_ERROR; 6] = [
        ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_ACCESS_DENIED, ERROR_USER_MAPPED_FILE, ERROR_UNABLE_TO_REMOVE_REPLACED,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT
    ];
    for _ in 0..10 {
        match f() { Err(e) if PASSAM.iter().any(|c| c.to_hresult() == e.code()) => std::thread::sleep(Duration::from_millis(50)), r => return r }
    }
    f()
}

// O arquivo novo --------------------------------------------------------------------------------------------------------
/// Escreve em `temp` e devolve a medida e a posição que devem ter ficado.
fn escrever(p: &Pedido, temp: &Path) -> Resposta<((u32, u32), Giro)> {
    let mut bytes = vec![];
    let (mut px, fonte) = match &p.origem {
        Origem::Memoria(m) => (soltar_alfa(m), None),
        Origem::Arquivo(c, pagina) => {
            // Lê tudo antes: um trecho que o disco não entrega para aqui, em vez de virar um buraco na foto nova.
            bytes = std::fs::read(c).map_err(|e| frase(&Falha::de_io(&e)))?;
            let f = abrir_lido(c, &bytes, *pagina).map_err(|f| frase(&f))?;
            if p.por_cima.is_some() { if let Some(m) = so_copia(&bytes, &f) { return Err(m.into()); } }
            // Girar um JPEG não precisa refazer a imagem: basta mudar a marca de posição, e o resto fica byte por byte como estava.
            if p.formato == Formato::Jpeg && f.formato == GUID_ContainerFormatJpeg && p.edicao.so_giro() {
                let g = f.giro.depois(p.edicao.giro);
                let novo = if g == f.giro { Some(bytes.clone()) } else { com_posicao(&bytes, g.para_exif()) };
                if let Some(b) = novo.filter(|b| abrir_memoria(b, None).is_ok_and(|n| n.giro == g)) {
                    std::fs::write(temp, b).map_err(|e| erro(e.into()))?;
                    return Ok((p.edicao.medida(f.medida), g));
                }
            }
            let lida = f.para_gravar(!leva_cores(&f, p.formato), &nunca).map_err(|f| frase(&f))?;
            if lida.parcial && p.por_cima.is_some() { return Err(incompleta().into()); }
            (lida.px, Some(f))
        }
    };
    let orig = (px.l, px.a);
    px = aplicar_dono(px, &p.edicao, orig, false);
    let m = p.edicao.medida(orig);
    if m != (px.l, px.a) { px = redimensionar(px, m, false).map_err(erro)?; }
    let de_jpeg = p.formato == Formato::Jpeg && fonte.as_ref().is_some_and(|f| f.formato == GUID_ContainerFormatJpeg);
    codificar(px, p, fonte.as_ref(), temp).map_err(erro)?;
    if de_jpeg {
        let novo = std::fs::read(temp).map_err(|e| erro(e.into()))?;
        let mut b = com_informacoes(&novo, &bytes, m).ok_or_else(incompleta)?;
        // O que o celular guardou depois da imagem continua no original. Em uma cópia, não: quem corta uma foto para mandar a alguém não espera que
        // o vídeo dela vá junto.
        if p.por_cima.is_some() { b.extend_from_slice(resto_do_jpeg(&bytes)); }
        std::fs::write(temp, b).map_err(|e| erro(e.into()))?;
    }
    Ok((m, Giro::default()))
}
/// O arquivo novo vai dizer em que espaço de cor está, como o original. Senão, as cores precisam ser convertidas para o comum da tela.
fn leva_cores(f: &Aberta, para: Formato) -> bool {
    let Some(c) = &f.perfil else { return true };
    if unsafe { c.GetType() }.is_ok_and(|t| t == WICColorContextProfile) { return para != Formato::Bmp && rgb(c); }
    // É só uma marca no EXIF, que vai inteira apenas de um JPEG para outro.
    para == Formato::Jpeg && f.formato == GUID_ContainerFormatJpeg
}
/// Desfaz a transparência multiplicada nas cores.
fn soltar_alfa(p: &Pixels) -> Pixels { let mut r = p.clone(); desmultiplicar(&mut r); r }
fn desmultiplicar(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t > 0 && t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * 255 + t / 2) / t).min(255) as u8; } }
    });
}
fn multiplicar(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * t + 127) / 255) as u8; } }
    });
}

/// Muda o tamanho com boa qualidade nos dois sentidos. `aplicada`: a transparência já está multiplicada nas cores.
pub fn redimensionar(mut p: Pixels, (l, a): (u32, u32), aplicada: bool) -> Result<Pixels> { unsafe {
    let alfa = !aplicada && transparente(&p);
    if alfa { multiplicar(&mut p); }
    let w = wic()?;
    let b = w.CreateBitmapFromMemory(p.l, p.a, &GUID_WICPixelFormat32bppPBGRA, p.l * 4, &p.dados)?;
    drop(std::mem::take(&mut p.dados));
    let r = w.CreateBitmapScaler()?;
    r.Initialize(&b, l, a, if l < p.l || a < p.a { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeHighQualityCubic })?;
    let mut dados = vec![];
    let n = l as usize * a as usize * 4;
    dados.try_reserve_exact(n).map_err(|_| E_OUTOFMEMORY)?;
    dados.resize(n, 0u8);
    r.CopyPixels(std::ptr::null(), l * 4, &mut dados)?;
    let mut n = Pixels { l, a, dados };
    if alfa { desmultiplicar(&mut n); }
    Ok(n)
} }

/// Junta com o branco, para formatos sem transparência.
fn sobre_branco(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * t + 255 * (255 - t) + 127) / 255) as u8; } d[3] = 255; }
    });
}

fn opcao(b: &IPropertyBag2, nome: PCWSTR, v: VARIANT) -> Result<()> {
    let p = PROPBAG2 { pstrName: PWSTR(nome.0 as _), ..Default::default() };
    unsafe { b.Write(1, &p, &v) }
}

fn codificar(mut px: Pixels, p: &Pedido, fonte: Option<&Aberta>, temp: &Path) -> Result<()> { unsafe {
    let w = wic()?;
    let s = w.CreateStream()?;
    s.InitializeFromFilename(&largo(temp), GENERIC_WRITE.0)?;
    let e = w.CreateEncoder(&p.formato.guid(), std::ptr::null())?;
    e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let (mut q, mut b) = (None, None);
    e.CreateNewFrame(&mut q, &mut b)?;
    let q = q.ok_or(E_POINTER)?;
    if let Some(b) = &b {
        match p.formato {
            Formato::Jpeg => {
                opcao(b, w!("ImageQuality"), (p.qualidade.clamp(1, 100) as f32 / 100.0).into())?;
                if p.qualidade >= 90 { let _ = opcao(b, w!("JpegYCrCbSubsampling"), VARIANT::from(WICJpegYCrCbSubsampling444.0 as u8)); }
            }
            Formato::Tiff => { let _ = opcao(b, w!("TiffCompressionMethod"), VARIANT::from(WICTiffCompressionLZW.0 as u8)); }
            _ => {}
        }
    }
    q.Initialize(b.as_ref())?;
    q.SetSize(px.l, px.a)?;
    if let Some(f) = fonte {
        let (mut x, mut y) = (0.0, 0.0);
        if f.quadro.GetResolution(&mut x, &mut y).is_ok() && x > 0.0 {
            let g = f.giro.depois(p.edicao.giro);
            let _ = if g.deitado() { q.SetResolution(y, x) } else { q.SetResolution(x, y) };
        }
    }
    let alfa = transparente(&px);
    if alfa && matches!(p.formato, Formato::Jpeg | Formato::Bmp) { sobre_branco(&mut px); }
    let alfa = alfa && matches!(p.formato, Formato::Png | Formato::Tiff);
    let (pedido, bytes) = if alfa { (GUID_WICPixelFormat32bppBGRA, 4) } else { (GUID_WICPixelFormat24bppBGR, 3) };
    let mut aceito = pedido;
    q.SetPixelFormat(&mut aceito)?;
    if aceito != pedido { return Err(WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT.into()); }
    let de = fonte.and_then(|f| Formato::de_guid(f.formato));
    if let Some(f) = fonte {
        // Se as cores não foram convertidas, o perfil original continua valendo.
        let icc: Vec<_> = perfis(&f.quadro).into_iter().filter(|c| c.as_ref().is_some_and(
            |c| c.GetType().is_ok_and(|t| t == WICColorContextProfile) && rgb(c)
        )).take(1).collect();
        if !icc.is_empty() { let _ = q.SetColorContexts(&icc); }
    }
    // De um JPEG para outro, as informações são copiadas depois, byte por byte (`com_informacoes`): o Windows as reescreve, e falha quando não cabem
    // ou quando um programa antigo as deixou fora do padrão.
    if (de, p.formato) != (Some(Formato::Jpeg), Formato::Jpeg) {
        if let Some(f) = fonte { metadados(f, &q, p.formato, (px.l, px.a)); }
        if p.formato == Formato::Jpeg { if let Ok(m) = miniatura(&px) { let _ = q.SetThumbnail(&m); } }
    }
    escrever_linhas(&q, &px, bytes)?;
    q.Commit()?;
    e.Commit()
} }
/// O perfil descreve cores em vermelho, verde e azul, como os pixels que gravamos.
fn rgb(c: &IWICColorContext) -> bool {
    let mut n = 0;
    unsafe { let _ = c.GetProfileBytes(&mut [], &mut n); }
    if !(128..1 << 22).contains(&n) { return false; }
    let mut b = vec![0u8; n as usize];
    unsafe { c.GetProfileBytes(&mut b, &mut n) }.is_ok() && b[16..20] == *b"RGB "
}
fn escrever_linhas(q: &IWICBitmapFrameEncode, px: &Pixels, bytes: usize) -> Result<()> {
    let linha = px.l as usize * 4;
    // As linhas de 24 bits ocupam múltiplos de 4 bytes.
    let passo = (px.l as usize * bytes).div_ceil(4) * 4;
    let mut faixa = vec![];
    for t in px.dados.chunks(linha * 64) {
        let n = t.len() / linha;
        let b: &[u8] = if bytes == 4 { t } else {
            faixa.clear();
            faixa.resize(passo * n, 0);
            for (d, o) in faixa.chunks_exact_mut(passo).zip(t.chunks_exact(linha)) {
                for (d, o) in d.chunks_exact_mut(3).zip(o.chunks_exact(4)) { d.copy_from_slice(&o[..3]); }
            }
            &faixa
        };
        unsafe { q.WritePixels(n as u32, passo as u32, b)?; }
    }
    Ok(())
}
fn miniatura(px: &Pixels) -> Result<IWICBitmapSource> { unsafe {
    let (l, a) = crate::ler::reduzida((px.l, px.a), 160);
    let w = wic()?;
    // Só um recado para o Explorador: basta ler o que cabe em uma imagem pequena, sem copiar a grande.
    let k = (px.l.max(px.a) / 640).max(1);
    let (ml, ma) = ((px.l / k).max(1), (px.a / k).max(1));
    let mut m = Vec::with_capacity(ml as usize * ma as usize * 3 + 4);
    for y in 0..ma {
        for x in 0..ml { let i = (y as usize * k as usize * px.l as usize + x as usize * k as usize) * 4; m.extend_from_slice(&px.dados[i..i + 3]); }
    }
    let b = w.CreateBitmapFromMemory(ml, ma, &GUID_WICPixelFormat24bppBGR, ml * 3, &m)?;
    let r = w.CreateBitmapScaler()?;
    r.Initialize(&b, l, a, WICBitmapInterpolationModeFant)?;
    r.cast()
} }

/// Campos copiados um a um quando o formato muda: câmera, data, exposição e lugar.
const CAMPOS: [(&str, &[u16]); 3] = [
    ("", &[270, 271, 272, 305, 306, 315, 33432]),
    ("/exif", &[
        33434, 33437, 34850, 34855, 36867, 36868, 36880, 36881, 37377, 37378, 37379, 37380, 37381, 37383, 37384, 37385, 37386, 40961, 41985, 41986,
        41987, 41988, 41989, 41990, 42032, 42033, 42034, 42035, 42036
    ]),
    ("/gps", &[0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 29])
];
/// Leva os metadados para o arquivo novo. Uma falha aqui não impede de salvar: a foto importa mais.
fn metadados(f: &Aberta, q: &IWICBitmapFrameEncode, para: Formato, (l, a): (u32, u32)) { unsafe {
    let de = Formato::de_guid(f.formato);
    let raiz = |f: Option<Formato>| match f { Some(Formato::Jpeg) => "/app1/ifd", Some(Formato::Png | Formato::Bmp) => "", _ => "/ifd" };
    if de == Some(para) {
        if let (Ok(r), Ok(g)) = (f.quadro.cast::<IWICMetadataBlockReader>(), q.cast::<IWICMetadataBlockWriter>()) { let _ = g.InitializeFromBlockReader(&r); }
    }
    let Ok(g) = q.GetMetadataQueryWriter() else { return };
    // Um PNG guarda a posição no XMP. Os pixels já foram gravados nela.
    let _ = g.RemoveMetadataByName(w!("/xmp/tiff:Orientation"));
    let (rd, rp) = (raiz(de), raiz(Some(para)));
    if rp.is_empty() { return; }
    if de != Some(para) && !rd.is_empty() { if let Ok(r) = f.quadro.GetMetadataQueryReader() { for (sub, ns) in CAMPOS { for n in ns {
        let mut v = PROPVARIANT::default();
        let campo = format!("{sub}/{{ushort={n}}}");
        if r.GetMetadataByName(&HSTRING::from(format!("{rd}{campo}")), &mut v).is_ok() {
            let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}{campo}")), &v);
        }
    } } } }
    // Sem isto, a marca copiada do original diria que as cores ainda não foram convertidas.
    if !leva_cores(f, para) { let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}/exif/{{ushort=40961}}")), &PROPVARIANT::from(1u16)); }
    // Os pixels já foram gravados na posição certa e com a medida nova.
    let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}/{{ushort=274}}")), &PROPVARIANT::from(1u16));
    for (n, v) in [(40962, l), (40963, a)] { let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}/exif/{{ushort={n}}}")), &PROPVARIANT::from(v)); }
    if para == Formato::Jpeg { let _ = g.RemoveMetadataByName(w!("/app1/thumb")); }
} }

/// Um nome livre na pasta: "Foto.jpg", "Foto (2).jpg", "Foto (3).jpg"…
pub fn nome_livre(pasta: &Path, base: &str, ext: &str) -> String {
    (1..10_000).map(
        |n| if n == 1 { format!("{base}.{ext}") } else { format!("{base} ({n}).{ext}") }
    ).find(|n| !pasta.join(n).exists()).unwrap_or_else(|| format!("{base}.{ext}"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{
        edicao::{Corte, Tamanho}, info, ler::{abrir, testes::{cor, gravar as amostra, gravar_com_perfil, gravar_cru, prender, quadrantes, texto, Pasta}},
        miolo::testes::{com_pedacos, com_segmento, pedaco}
    };
    fn pedido(de: &Path, para: PathBuf, edicao: Edicao, formato: Formato) -> Pedido {
        Pedido { origem: Origem::Arquivo(de.into(), None), edicao, destino: para, formato, qualidade: 95, por_cima: None }
    }
    fn ler(p: &Path) -> Pixels { abrir(p, None).unwrap().para_tela(None, &nunca).unwrap().px }
    fn ruido(l: u32, a: u32) -> Pixels {
        let mut s = 7u32;
        Pixels {
            l, a,
            dados: (0..l * a).flat_map(|_| {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
                [(s >> 16) as u8, (s >> 20) as u8, (s >> 24) as u8, 255]
            }).collect()
        }
    }
    fn girada() -> Edicao { let mut e = Edicao::default(); e.girar(Giro { quartos: 1, espelho: false }); e }
    fn limpa(d: &Pasta) { assert!(!std::fs::read_dir(&d.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp"))); }

    #[test]
    fn copia_exata_nos_formatos_sem_perda() {
        let d = Pasta::nova("gravar1"); let o = d.0.join("o.png"); amostra(&o, &GUID_ContainerFormatPng, &[quadrantes(21, 13)], &[]);
        let e = Edicao { corte: Some(Corte::de_lados(-8.5, -4.5, 5.5, 3.5)), saturacao: -0.4, ..girada() };
        let esperado = crate::edicao::aplicar(&quadrantes(21, 13), &e, (21, 13), false);
        for f in [Formato::Png, Formato::Tiff, Formato::Bmp] {
            let p = d.0.join(format!("c.{}", f.extensao()));
            let r = gravar(&pedido(&o, p.clone(), e, f)).unwrap();
            assert_eq!((r.nome.as_str(), ler(&p)), (p.file_name().unwrap().to_str().unwrap(), esperado.clone()));
        }
        // Sem confirmação não passa por cima de ninguém.
        assert_eq!(gravar(&pedido(&o, d.0.join("c.png"), e, Formato::Png)).err().unwrap(), "Já existe um arquivo com este nome."); limpa(&d);
    }
    #[test]
    fn por_cima_guarda_metadados_e_recusa_se_mudou() {
        let d = Pasta::nova("gravar2"); let o = d.0.join("o.jpg");
        amostra(&o, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[
            ("/app1/ifd/{ushort=274}", PROPVARIANT::from(6u16)), ("/app1/ifd/{ushort=272}", texto("X-T5")),
            ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(400u16))
        ]);
        let antes = Foto::de(&o).unwrap(); let e = Edicao { corte: Some(Corte::de_lados(-20.0, -30.0, 20.0, 10.0)), ..Default::default() };
        assert!(gravar(&Pedido { por_cima: Some(antes.chave() ^ 1), ..pedido(&o, o.clone(), e, Formato::Jpeg) }).is_err());
        assert_eq!(Foto::de(&o).unwrap(), antes);
        let r = gravar(&Pedido { por_cima: Some(antes.chave()), ..pedido(&o, o.clone(), e, Formato::Jpeg) }).unwrap(); assert_eq!(r.criou, antes.criou);
        let f = abrir(&o, None).unwrap();
        let i = info::ler(&f);
        assert_eq!((f.medida, f.giro.nenhum(), i.camera.as_deref(), i.iso), ((40, 40), true, Some("X-T5"), Some(400)));
        let px = ler(&o);
        let esperado = crate::edicao::aplicar(&Giro::de_exif(6).aplicar(&quadrantes(64, 48)), &e, (48, 64), false);
        for (x, y) in [(4, 4), (35, 4), (4, 36), (35, 36)] {
            let (a, b) = (cor(&px, x, y), cor(&esperado, x, y));
            assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14), "{x},{y} {a:?} {b:?}");
        }
        limpa(&d);
    }
    #[test]
    fn girar_jpeg_nao_perde_qualidade() {
        let d = Pasta::nova("gravar3"); let px = ruido(80, 56);
        for (n, meta) in [("com.jpg", vec![("/app1/ifd/{ushort=274}", PROPVARIANT::from(1u16))]), ("sem.jpg", vec![])] {
            let o = d.0.join(n); amostra(&o, &GUID_ContainerFormatJpeg, &[px.clone()], &meta); let antes = ler(&o); let foto = Foto::de(&o).unwrap();
            gravar(&Pedido { por_cima: Some(foto.chave()), ..pedido(&o, o.clone(), girada(), Formato::Jpeg) }).unwrap();
            assert_eq!(ler(&o), girada().giro.aplicar(&antes), "{n}");
        }
        limpa(&d);
    }
    #[test]
    fn metadados_mudam_de_formato_junto() {
        let d = Pasta::nova("gravar4");
        let o = d.0.join("o.jpg");
        amostra(&o, &GUID_ContainerFormatJpeg, &[quadrantes(32, 32)], &[
            ("/app1/ifd/{ushort=272}", texto("X-T5")), ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(800u16)),
            ("/app1/ifd/{ushort=274}", PROPVARIANT::from(3u16))
        ]);
        let t = d.0.join("t.tif");
        gravar(&pedido(&o, t.clone(), Edicao::default(), Formato::Tiff)).unwrap();
        let f = abrir(&t, None).unwrap();
        let i = info::ler(&f);
        assert_eq!((i.camera.as_deref(), i.iso, f.giro.nenhum()), (Some("X-T5"), Some(800), true));
        let j = d.0.join("j.jpg");
        gravar(&pedido(&t, j.clone(), Edicao::default(), Formato::Jpeg)).unwrap();
        assert_eq!(info::ler(&abrir(&j, None).unwrap()).iso, Some(800));
    }
    #[test]
    fn transparencia_vira_branco_no_jpeg_e_fica_no_png() {
        let d = Pasta::nova("gravar5");
        let mut px = quadrantes(32, 32);
        for c in px.dados.chunks_exact_mut(4) { c[3] = 0; }
        px.dados[3] = 128;
        let o = d.0.join("o.png");
        amostra(&o, &GUID_ContainerFormatPng, &[px.clone()], &[]);
        let j = d.0.join("j.jpg");
        gravar(&pedido(&o, j.clone(), Edicao::default(), Formato::Jpeg)).unwrap();
        assert!(cor(&ler(&j), 20, 20).iter().all(|v| *v > 250));
        let p = d.0.join("p.png");
        gravar(&pedido(&o, p.clone(), Edicao::default(), Formato::Png)).unwrap();
        assert_eq!(cor(&ler(&p), 0, 0), [0, 0, 128, 128]);
        assert_eq!(ler(&p).dados[7], 0);
    }
    #[test]
    fn tamanho_novo_e_imagem_colada() {
        let d = Pasta::nova("gravar6"); let p = d.0.join("p.png"); let e = Edicao { tamanho: Some(Tamanho { de: (100, 50), para: (20, 10) }), ..Default::default() };
        gravar(&Pedido {
            origem: Origem::Memoria(Arc::new(quadrantes(100, 50))), edicao: e, destino: p.clone(), formato: Formato::Png, qualidade: 90,
            por_cima: None
        }).unwrap();
        let r = ler(&p); assert_eq!((r.l, r.a, cor(&r, 2, 2), cor(&r, 17, 8)), (20, 10, [0, 0, 255, 255], [0, 255, 255, 255]));
        let g = redimensionar(quadrantes(10, 10), (40, 40), false).unwrap(); assert_eq!((g.l, cor(&g, 3, 3)), (40, [0, 0, 255, 255]));
    }
    #[test]
    fn falha_nao_mexe_em_nada() {
        let d = Pasta::nova("gravar7"); let o = d.0.join("o.jpg"); std::fs::write(&o, b"\xFF\xD8\xFFlixo").unwrap(); let f = Foto::de(&o).unwrap();
        assert!(gravar(&Pedido { por_cima: Some(f.chave()), ..pedido(&o, o.clone(), girada(), Formato::Jpeg) }).is_err());
        assert_eq!(std::fs::read(&o).unwrap(), b"\xFF\xD8\xFFlixo");
        limpa(&d);
        assert!(gravar(&pedido(&o, d.0.join("nao existe").join("a.jpg"), Edicao::default(), Formato::Jpeg)).is_err());
    }
    /// Tira só a última linha: não mexe nas cores e não cai no giro sem perda.
    fn quase(l: u32, a: u32) -> Edicao {
        let (l, a) = (l as f64 / 2.0, a as f64 / 2.0);
        Edicao { corte: Some(Corte::de_lados(-l, -a, l, a - 1.0)), ..Default::default() }
    }
    fn por_cima(p: &Path, e: Edicao, f: Formato) -> Resposta<Foto> { gravar(&trocando(p, e, f)) }
    fn trocando(p: &Path, e: Edicao, f: Formato) -> Pedido { Pedido { por_cima: Some(Foto::de(p).unwrap().chave()), ..pedido(p, p.into(), e, f) } }
    /// Tudo o que há na pasta, com o conteúdo.
    fn na_pasta(d: &Pasta) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<_> = std::fs::read_dir(&d.0).unwrap().flatten().map(|e| (nome(&e.path()), std::fs::read(e.path()).unwrap())).collect(); v.sort(); v
    }
    #[test]
    fn trecho_que_nao_pode_ser_lido_nao_custa_a_foto() {
        let d = Pasta::nova("gravar9");
        for f in Formato::TODOS {
            let p = d.0.join(format!("a.{}", f.extensao())); amostra(&p, &f.guid(), &[ruido(300, 200)], &[]); let b = std::fs::read(&p).unwrap();
            for e in [quase(300, 200), girada()] {
                let preso = prender(&p, b.len() as u32 / 2, b.len() as u32 / 4); let r = por_cima(&p, e, f); drop(preso);
                assert!(std::fs::read(&p).unwrap() == b, "{f:?}: a foto mudou"); assert!(r.is_err(), "{f:?}"); limpa(&d);
                // Uma cópia pela metade também enganaria: a pessoa pode apagar o original confiando nela.
                let c = d.0.join("copia"); let preso = prender(&p, b.len() as u32 / 2, b.len() as u32 / 4);
                assert!(gravar(&pedido(&p, c.clone(), e, f)).is_err() && !c.exists(), "{f:?}: cópia"); drop(preso);
            }
        }
    }
    #[test]
    fn arquivo_cortado_nao_e_substituido() {
        let d = Pasta::nova("gravar10");
        for f in Formato::TODOS {
            let p = d.0.join(format!("a.{}", f.extensao())); amostra(&p, &f.guid(), &[ruido(300, 200)], &[]); let b = std::fs::read(&p).unwrap();
            for parte in [50, 90, 99] { for e in [quase(300, 200), girada()] {
                let c = &b[..b.len() * parte / 100]; std::fs::write(&p, c).unwrap();
                let r = por_cima(&p, e, f); assert!(std::fs::read(&p).unwrap() == c, "{f:?} {parte}%: o que restava mudou"); assert!(r.is_err(), "{f:?} {parte}%"); limpa(&d);
            } }
        }
    }
    #[test]
    fn o_que_vem_depois_do_fim_do_jpeg_continua() {
        let d = Pasta::nova("gravar11"); let p = d.0.join("a.jpg"); let video = b"VIDEO-DA-FOTO".repeat(50);
        for (n, meta) in [("com a marca", vec![("/app1/ifd/{ushort=274}", PROPVARIANT::from(1u16))]), ("sem", vec![]), ("sem lugar", vec![("/app1/ifd/{ushort=272}", texto("X-T5"))])] {
            for e in [girada(), quase(80, 56), Edicao { luz: 0.3, ..girada() }] {
                amostra(&p, &GUID_ContainerFormatJpeg, &[ruido(80, 56)], &meta); let mut b = std::fs::read(&p).unwrap(); b.extend(&video); std::fs::write(&p, &b).unwrap();
                por_cima(&p, e, Formato::Jpeg).unwrap(); assert!(std::fs::read(&p).unwrap().ends_with(&video), "{n}: {e:?}");
            }
        }
        limpa(&d);
    }
    #[test]
    fn troca_que_para_no_meio_nao_perde_a_foto() {
        let d = Pasta::nova("gravar15"); let (f, novo) = (d.0.join("foto.jpg"), d.0.join("novo.tmp")); let parou = |c: WIN32_ERROR| -> Result<()> { Err(c.to_hresult().into()) };
        let preso = std::cell::RefCell::new(None);
        let prender_reserva = |_: &Path, d: &Path, r: &Path| {
            use std::os::windows::fs::OpenOptionsExt;
            if d.exists() { std::fs::rename(d, r)?; *preso.borrow_mut() = Some(std::fs::OpenOptions::new().read(true).share_mode(1).open(r)?); }
            parou(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2)
        };
        type Troca<'a> = &'a dyn Fn(&Path, &Path, &Path) -> Result<()>;
        let casos: [(&str, Troca, std::result::Result<(), &str>, &[(&str, &str)]); 8] = [
            ("deu certo", &substituir, Ok(()), &[("foto.jpg", "nova")]),
            ("nada saiu do lugar", &|_, _, _| parou(ERROR_GEN_FAILURE), Err(""), &[("foto.jpg", "velha")]),
            ("sem permissão", &|_, d, _| { assert!(d.exists()); parou(ERROR_ACCESS_DENIED) }, Err("O Windows não deixa mudar"), &[("foto.jpg", "velha")]),
            ("o disco não sabe trocar", &|_, _, _| parou(ERROR_INVALID_FUNCTION), Ok(()), &[("foto.jpg", "nova")]),
            ("parou com o original na reserva", &|_, d, r| { std::fs::rename(d, r)?; parou(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) }, Err(""), &[("foto.jpg", "velha")]),
            ("o original sumiu", &|_, d, _| { std::fs::remove_file(d)?; parou(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) }, Ok(()), &[("foto.jpg", "nova")]),
            ("outro programa pôs um arquivo no lugar", &|_, d, r| { std::fs::rename(d, r)?; std::fs::write(d, "outra")?; parou(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) },
                Err("foto (2).jpg"), &[("foto (2).jpg", "velha"), ("foto.jpg", "outra")]),
            ("a reserva não volta", &prender_reserva, Err("foto.jpg.winshell-old"), &[("foto.jpg.winshell-old", "velha"), ("novo.tmp", "nova")]),
        ];
        for (n, troca, esperado, sobra) in casos {
            std::fs::write(&f, "velha").unwrap(); std::fs::write(&novo, "nova").unwrap(); let r = trocar(Temporario(novo.clone()), &f, troca); *preso.borrow_mut() = None;
            assert!(match (&r, esperado) { (Ok(()), Ok(())) => true, (Err(e), Err(t)) => e.contains(t), _ => false }, "{n}: {r:?}");
            assert_eq!(na_pasta(&d), sobra.iter().map(|(n, c)| (n.to_string(), c.as_bytes().to_vec())).collect::<Vec<_>>(), "{n}");
            #[allow(clippy::permissions_set_readonly_false)]
            for (n, _) in sobra { let p = d.0.join(n); let mut s = std::fs::metadata(&p).unwrap().permissions(); s.set_readonly(false); std::fs::set_permissions(&p, s).unwrap(); std::fs::remove_file(p).unwrap(); }
        }
    }
    #[test]
    fn sobras_antigas_somem_e_o_resto_fica() {
        let d = Pasta::nova("gravar22"); let nomes = [".winshell-ab12.tmp", ".winshell-cd34.tmp", ".winshell-meu.tmp", "foto.tmp", "a.png"];
        let criar = || for (i, n) in nomes.iter().enumerate() {
            let f = std::fs::File::create(d.0.join(n)).unwrap(); if i != 1 { f.set_modified(std::time::SystemTime::now() - Duration::from_secs(25 * 60 * 60)).unwrap(); }
        };
        let ha = || na_pasta(&d).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        criar(); limpar_sobras(&d.0); assert_eq!(ha(), [".winshell-cd34.tmp", ".winshell-meu.tmp", "a.png", "foto.tmp"]);
        criar(); std::fs::write(d.0.join("foto.jpg.winshell-old2"), "").unwrap(); limpar_sobras(&d.0); assert_eq!(ha().len(), 6);
        std::fs::remove_file(d.0.join("foto.jpg.winshell-old2")).unwrap(); assert_eq!(Temporario(d.0.join(nomes[0])).fica(), nomes[0]); limpar_sobras(&d.0); assert_eq!(ha().len(), 5);
        let p = d.0.join(nomes[0]); let mut s = std::fs::metadata(&p).unwrap().permissions(); #[allow(clippy::permissions_set_readonly_false)] s.set_readonly(false); std::fs::set_permissions(&p, s).unwrap();
    }
    #[test]
    fn nome_de_reserva_cabe_e_nao_passa_por_cima() {
        let d = Pasta::nova("gravar16"); let p = d.0.join("foto.jpg"); assert_eq!(nome(&nome_de_reserva(&p)), "foto.jpg.winshell-old");
        std::fs::write(d.0.join("foto.jpg.winshell-old"), "").unwrap(); assert_eq!(nome(&nome_de_reserva(&p)), "foto.jpg.winshell-old2");
        let n = nome(&nome_de_reserva(&d.0.join(format!("{}.jpg", "ç".repeat(250))))); assert!(n.encode_utf16().count() <= 255 && n.ends_with(".winshell-old"), "{n}");
    }
    #[test]
    fn gravacao_que_falha_deixa_tudo_como_estava() {
        let d = Pasta::nova("gravar17"); let p = d.0.join("a.jpg"); amostra(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[]); let antes = na_pasta(&d); let b = &antes[0].1;
        type Escrita<'a> = &'a dyn Fn(&Pedido, &Path) -> Resposta<((u32, u32), Giro)>; let medida = ((64, 47), Giro::default());
        let sem_fim = |q: &Pedido, t: &Path, n: usize| { let r = escrever(q, t); let b = std::fs::read(t).unwrap(); std::fs::write(t, &b[..b.len() - n]).unwrap(); r };
        let casos: [(&str, Escrita); 6] = [
            ("disco cheio no meio", &|_, t| { std::fs::write(t, &b[..b.len() / 2]).unwrap(); Err(erro(ERROR_DISK_FULL.to_hresult().into())) }),
            ("faltou o fim", &|q, t| sem_fim(q, t, 2)), ("faltou metade", &|q, t| sem_fim(q, t, b.len() / 2)), ("nada foi escrito", &|_, _| Ok(medida)),
            ("outra medida", &|q, t| escrever(q, t).map(|(_, g)| ((64, 48), g))), ("outra posição", &|q, t| escrever(q, t).map(|(m, _)| (m, girada().giro))),
        ];
        for (n, f) in casos {
            let r = gravar_com(&trocando(&p, quase(64, 48), Formato::Jpeg), f, |_, _, _| panic!("{n}: chegou a trocar")); assert!(r.is_err(), "{n}"); assert!(na_pasta(&d) == antes, "{n}");
        }
        assert_eq!(gravar_com(&trocando(&p, quase(64, 48), Formato::Jpeg), escrever, substituir).unwrap().nome, "a.jpg"); assert!(na_pasta(&d).len() == 1 && na_pasta(&d) != antes);
    }
    #[test]
    fn original_mudado_durante_a_gravacao_fica_com_a_mudanca() {
        let d = Pasta::nova("gravar18"); let p = d.0.join("a.jpg"); amostra(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[]);
        // Em um pen drive a data anda de dois em dois segundos, e pode continuar a mesma: o tamanho também conta.
        let data = std::fs::metadata(&p).unwrap().modified().unwrap();
        let r = gravar_com(&trocando(&p, quase(64, 48), Formato::Jpeg), |q, t| {
            let r = escrever(q, t); std::fs::write(&q.destino, "de outro programa").unwrap(); std::fs::File::options().write(true).open(&q.destino).unwrap().set_modified(data).unwrap(); r
        }, substituir);
        assert!(r.unwrap_err().contains("Outro programa")); assert_eq!(na_pasta(&d), [("a.jpg".into(), b"de outro programa".to_vec())]);
        // O mesmo com uma cópia: quem apareceu com o nome nesse meio tempo fica.
        let o = d.0.join("o.png"); amostra(&o, &GUID_ContainerFormatPng, &[quadrantes(8, 8)], &[]); let c = d.0.join("c.png");
        assert!(gravar_com(&pedido(&o, c.clone(), quase(8, 8), Formato::Png), |q, t| { let r = escrever(q, t); std::fs::write(&q.destino, "chegou antes").unwrap(); r }, substituir).is_err());
        assert_eq!(std::fs::read(&c).unwrap(), b"chegou antes"); limpa(&d);
    }
    #[test]
    fn original_em_uso_ou_so_de_leitura() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Pasta::nova("gravar19"); let p = d.0.join("a.jpg"); amostra(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[]); let antes = na_pasta(&d);
        // Outro programa deixa ler, mas não trocar.
        let preso = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap(); let r = por_cima(&p, quase(64, 48), Formato::Jpeg); drop(preso);
        let r = r.unwrap_err(); assert!(r.contains("utro programa") && na_pasta(&d) == antes, "{r}");
        let mut so_leitura = std::fs::metadata(&p).unwrap().permissions(); so_leitura.set_readonly(true); std::fs::set_permissions(&p, so_leitura.clone()).unwrap();
        let r = [quase(64, 48), girada()].map(|e| por_cima(&p, e, Formato::Jpeg)); let c = d.0.join("copia.jpg"); let copia = gravar(&pedido(&p, c.clone(), girada(), Formato::Jpeg));
        let livre = !std::fs::metadata(&c).unwrap().permissions().readonly(); #[allow(clippy::permissions_set_readonly_false)] so_leitura.set_readonly(false); std::fs::set_permissions(&p, so_leitura).unwrap();
        for r in r { assert_eq!(r.unwrap_err(), "Esta foto está marcada como somente leitura. Salve uma cópia."); } assert!(copia.is_ok() && livre);
        std::fs::remove_file(c).unwrap(); assert!(na_pasta(&d) == antes);
    }
    #[test]
    fn o_que_se_perderia_por_cima_so_aceita_copia() {
        let d = Pasta::nova("gravar20"); let b: Vec<u8> = (0..64u32 * 64 * 4).flat_map(|i| (i * 7 % 65536).to_le_bytes()).collect();
        let (png, tif, anima, paginas) = (d.0.join("16.png"), d.0.join("16.tif"), d.0.join("anima.png"), d.0.join("paginas.tif"));
        gravar_cru(&png, &GUID_ContainerFormatPng, GUID_WICPixelFormat48bppBGR, (64, 64), 384, &b); gravar_cru(&tif, &GUID_ContainerFormatTiff, GUID_WICPixelFormat16bppGray, (64, 64), 128, &b);
        amostra(&anima, &GUID_ContainerFormatPng, &[quadrantes(64, 64)], &[]);
        let um = com_pedacos(&std::fs::read(&anima).unwrap(), &[pedaco(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0])]); std::fs::write(&anima, um).unwrap();
        amostra(&paginas, &GUID_ContainerFormatTiff, &[quadrantes(64, 64), ruido(64, 64)], &[]);
        for (p, f, motivo) in [(png, Formato::Png, "cores"), (tif, Formato::Tiff, "cores"), (anima, Formato::Png, "animada"), (paginas, Formato::Tiff, "página")] {
            let antes = std::fs::read(&p).unwrap();
            for e in [quase(64, 64), girada()] { let r = por_cima(&p, e, f).unwrap_err(); assert!(r.contains(motivo) && std::fs::read(&p).unwrap() == antes, "{}: {r}", p.display()); }
            let c = d.0.join("copia"); gravar(&pedido(&p, c.clone(), quase(64, 64), f)).unwrap(); let c_lida = abrir(&c, None).unwrap(); assert_eq!((c_lida.medida, c_lida.quadros), ((64, 63), 1));
            drop(c_lida); std::fs::remove_file(c).unwrap();
        }
        // Oito bits por cor, com ou sem transparência, com paleta ou em cinza, continuam podendo ser trocados.
        for (n, f, pf) in [("a.png", Formato::Png, GUID_WICPixelFormat32bppBGRA), ("b.png", Formato::Png, GUID_WICPixelFormat24bppBGR), ("c.png", Formato::Png, GUID_WICPixelFormat8bppGray), ("d.jpg", Formato::Jpeg, GUID_WICPixelFormat32bppCMYK), ("e.bmp", Formato::Bmp, GUID_WICPixelFormat32bppBGR), ("f.bmp", Formato::Bmp, GUID_WICPixelFormat24bppBGR), ("g.tif", Formato::Tiff, GUID_WICPixelFormat32bppBGRA)] {
            let p = d.0.join(n); gravar_cru(&p, &f.guid(), pf, (64, 64), 256, &b); por_cima(&p, quase(64, 64), f).unwrap_or_else(|e| panic!("{n}: {e}"));
        }
    }
    #[test]
    fn foto_de_celular_guarda_o_que_ainda_vale() {
        let d = Pasta::nova("gravar21"); let p = d.0.join("a.jpg"); amostra(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[("/app1/ifd/{ushort=274}", PROPVARIANT::from(6u16)), ("/app1/ifd/{ushort=272}", texto("X-T5"))]);
        let x = xmp(r#"xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/" hdrgm:Version="1.0" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Orientation="6" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" GCamera:MotionPhoto="1""#);
        let mut b = std::fs::read(&p).unwrap();
        // A legenda fora do padrão impedia o Windows de gravar.
        for (m, s) in [(0xE2, &b"MPF\0MM\0*\0\0\0\x08\0\0\0\0\0\0"[..]), (0xE2, b"urn:iso:std:iso:ts:21496:-1\0\0\0\0\0"), (0xED, b"Photoshop 3.0\0legenda fora do padrao"), (0xE1, &[b"http://ns.adobe.com/xap/1.0/\0", x.as_bytes()].concat())] { b = com_segmento(&b, m, s); }
        b.extend(b"mapa de HDR e video"); std::fs::write(&p, &b).unwrap(); let c = d.0.join("copia.jpg");
        let e = quase(48, 64); gravar(&pedido(&p, c.clone(), e, Formato::Jpeg)).unwrap(); por_cima(&p, e, Formato::Jpeg).unwrap();
        for (p, com_resto) in [(p, true), (c, false)] {
            let b = std::fs::read(&p).unwrap(); let tem = |t: &str| b.windows(t.len()).any(|j| j == t.as_bytes());
            let sobrou: Vec<&str> = ["MPF\0", "21496", "hdrgm:Version", "tiff:Orientation", "legenda fora do padrao", "GCamera:MotionPhoto=\"1\"", "mapa de HDR e video"].into_iter().filter(|t| tem(t)).collect();
            assert_eq!(sobrou, ["legenda fora do padrao", "GCamera:MotionPhoto=\"1\"", "mapa de HDR e video"][..2 + com_resto as usize]);
            let f = abrir(&p, None).unwrap(); assert_eq!((f.medida, f.giro.nenhum(), info::ler(&f).camera.as_deref()), ((48, 63), true, Some("X-T5")));
        }
    }
    #[test]
    fn foto_com_perfil_guarda_as_cores_na_copia() {
        let d = Pasta::nova("gravar12"); let p3 = perfil_largo(); let cor_pura = Pixels { l: 32, a: 32, dados: [30u8, 60, 230, 255].repeat(32 * 32) };
        for de in [Formato::Jpeg, Formato::Png, Formato::Tiff] {
            let o = d.0.join(format!("o.{}", de.extensao())); let b = [30u8, 60, 230].repeat(32 * 32);
            gravar_com_perfil(&o, &de.guid(), GUID_WICPixelFormat24bppBGR, (32, 32), 96, &b, &p3); let na_tela = cor(&ler(&o), 9, 9);
            assert!(na_tela[2].abs_diff(230) > 5, "o perfil não fez diferença: {na_tela:?}");
            for para in Formato::TODOS {
                let c = d.0.join(format!("{}.{}", de.extensao(), para.extensao())); gravar(&pedido(&o, c.clone(), quase(32, 32), para)).unwrap();
                let agora = cor(&ler(&c), 9, 9); assert!(agora.iter().zip(na_tela).all(|(a, b)| a.abs_diff(b) < 4), "{de:?} para {para:?}: {na_tela:?} virou {agora:?}");
            }
        }
        // Uma foto para impressão: o que se grava é sempre em vermelho, verde e azul, e o perfil dela não serve mais.
        let (o, tinta) = (d.0.join("cmyk.jpg"), std::fs::read(r"C:\Windows\System32\spool\drivers\color\RSWOP.icm").unwrap());
        gravar_com_perfil(&o, &GUID_ContainerFormatJpeg, GUID_WICPixelFormat32bppCMYK, (32, 32), 128, &[200u8, 90, 20, 30].repeat(32 * 32), &tinta); let na_tela = cor(&ler(&o), 9, 9);
        for para in Formato::TODOS {
            let c = d.0.join(format!("cmyk2.{}", para.extensao())); gravar(&pedido(&o, c.clone(), quase(32, 32), para)).unwrap();
            let agora = cor(&ler(&c), 9, 9); assert!(agora.iter().zip(na_tela).all(|(a, b)| a.abs_diff(b) < 4), "CMYK para {para:?}: {na_tela:?} virou {agora:?}");
        }
        // Câmeras que marcam Adobe RGB só no EXIF, sem perfil dentro: o PNG e o BMP não têm onde repetir a marca.
        let o = d.0.join("adobe.jpg"); amostra(&o, &GUID_ContainerFormatJpeg, &[cor_pura], &[("/app1/ifd/exif/{ushort=40961}", PROPVARIANT::from(2u16))]); let na_tela = cor(&ler(&o), 9, 9);
        for para in Formato::TODOS {
            let c = d.0.join(format!("adobe2.{}", para.extensao())); gravar(&pedido(&o, c.clone(), quase(32, 32), para)).unwrap();
            let agora = cor(&ler(&c), 9, 9); assert!(agora.iter().zip(na_tela).all(|(a, b)| a.abs_diff(b) < 4), "Adobe RGB para {para:?}: {na_tela:?} virou {agora:?}");
        }
    }
    /// Um perfil de cor parecido com o dos celulares (Display P3), feito do sRGB que vem no Windows.
    fn perfil_largo() -> Vec<u8> {
        let mut b = std::fs::read(r"C:\Windows\System32\spool\drivers\color\sRGB Color Space Profile.icm").unwrap();
        let n32 = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        for i in 0..n32(&b, 128) {
            let e = 132 + i * 12; let o = n32(&b, e + 4);
            let v = match &b[e..e + 4] {
                b"rXYZ" => [0.5151, 0.2412, -0.0011], b"gXYZ" => [0.2919, 0.6922, 0.0419], b"bXYZ" => [0.1572, 0.0666, 0.7841],
                b"desc" => { let q = b[o + 12..].windows(4).position(|j| j == b"sRGB").unwrap() + o + 12; b[q..q + 4].copy_from_slice(b"Ap3 "); continue }
                _ => continue
            };
            for (k, v) in v.iter().enumerate() { let i = o + 8 + k * 4; b[i..i + 4].copy_from_slice(&((v * 65536.0f64).round() as i32).to_be_bytes()); }
        }
        b
    }
    #[test]
    fn posicao_guardada_no_xmp_ou_no_exif_do_png() {
        let d = Pasta::nova("gravar13"); let p = d.0.join("a.png"); amostra(&p, &GUID_ContainerFormatPng, &[quadrantes(64, 32)], &[]); let png = std::fs::read(&p).unwrap();
        let exif = pedaco(b"eXIf", &[&b"II*\0\x08\0\0\0\x01\0"[..], &[18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0], &[0; 4]].concat());
        let xmp = pedaco(b"iTXt", &[b"XML:com.adobe.xmp\0\0\0\0\0", xmp(r#"xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Orientation="6""#).as_bytes()].concat());
        for (n, novos) in [("XMP", xmp), ("eXIf", exif)] {
            std::fs::write(&p, com_pedacos(&png, &[novos])).unwrap(); let antes = ler(&p);
            let e = quase(antes.l, antes.a); por_cima(&p, e, Formato::Png).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert!(ler(&p) == crate::edicao::aplicar(&antes, &e, (antes.l, antes.a), false), "{n}: saiu em outra posição");
        }
    }
    fn xmp(campos: &str) -> String {
        format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" {campos}/></rdf:RDF></x:xmpmeta>"#)
    }
    /// Um EXIF com a câmera e uma nota do fabricante deste tamanho, como as câmeras fazem.
    fn com_nota(b: &[u8], n: usize) -> Vec<u8> {
        let mut t = b"Exif\0\0II*\0\x08\0\0\0\x02\0".to_vec();
        for (c, tipo, conta, v) in [(272u16, 2u16, 5u32, 38u32), (34665, 4, 1, 44)] { t.extend(c.to_le_bytes()); t.extend(tipo.to_le_bytes()); t.extend(conta.to_le_bytes()); t.extend(v.to_le_bytes()); }
        t.extend([0; 4]); t.extend(b"X-T5\0\0\x01\0"); t.extend(37500u16.to_le_bytes()); t.extend(7u16.to_le_bytes()); t.extend((n as u32).to_le_bytes()); t.extend(62u32.to_le_bytes());
        t.extend([0; 4]); t.extend(std::iter::repeat_n(0x41u8, n)); com_segmento(b, 0xE1, &t)
    }
    #[test]
    fn exif_quase_cheio_tambem_salva() {
        let d = Pasta::nova("gravar14"); let p = d.0.join("a.jpg"); amostra(&p, &GUID_ContainerFormatJpeg, &[ruido(1200, 900)], &[]); let b = std::fs::read(&p).unwrap();
        for n in [20_000, 55_000, 60_000, 63_000, 65_000, 65_460] {
            std::fs::write(&p, com_nota(&b, n)).unwrap(); let i = info::ler(&abrir(&p, None).unwrap()); assert_eq!(i.camera.as_deref(), Some("X-T5"), "{n}");
            por_cima(&p, quase(1200, 900), Formato::Jpeg).unwrap_or_else(|e| panic!("nota de {n}: {e}"));
            assert_eq!(info::ler(&abrir(&p, None).unwrap()).camera.as_deref(), Some("X-T5"), "{n}");
            assert!(std::fs::read(&p).unwrap().windows(n).any(|j| j.iter().all(|x| *x == 0x41)), "a nota de {n} se perdeu");
        }
    }
    #[test]
    fn nomes_livres() {
        let d = Pasta::nova("gravar8");
        for n in ["Foto.jpg", "Foto (2).jpg", "Foto (3).jpg"] { assert_eq!(nome_livre(&d.0, "Foto", "jpg"), n); std::fs::write(d.0.join(n), "").unwrap(); }
    }
}
