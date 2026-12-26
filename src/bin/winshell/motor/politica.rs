//! Trocar por onde o som sai. O Windows não publica essa função: `IPolicyConfig` é o objeto que a própria tela de som usa desde
//! o Windows 7. Fica isolado aqui; se falhar, quem chama abre a tela de som.
//! `unsafe` aqui: a ordem dos métodos precisa ser a do objeto do Windows; só o último declarado é chamado.
use windows::{
    core::*,
    Win32::{
        Media::Audio::{eCommunications, eConsole, eMultimedia, ERole},
        System::Com::*,
    },
};

const CLSID: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn get_mix_format(&self) -> HRESULT;
    unsafe fn get_device_format(&self) -> HRESULT;
    unsafe fn reset_device_format(&self) -> HRESULT;
    unsafe fn set_device_format(&self) -> HRESULT;
    unsafe fn get_processing_period(&self) -> HRESULT;
    unsafe fn set_processing_period(&self) -> HRESULT;
    unsafe fn get_share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn get_property_value(&self) -> HRESULT;
    unsafe fn set_property_value(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, id: PCWSTR, papel: ERole) -> HRESULT;
}
pub fn tornar_padrao(id: &str) -> Result<()> {
    let id = HSTRING::from(id);
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&CLSID, None, CLSCTX_ALL)?;
        for papel in [eConsole, eMultimedia, eCommunications] {
            p.set_default_endpoint(PCWSTR(id.as_ptr()), papel).ok()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn aparelho_que_nao_existe_e_recusado() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        assert!(tornar_padrao("{0.0.0.00000000}.{nao-existe}").is_err());
    }
}
