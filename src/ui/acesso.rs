//! Acessibilidade: conta aos leitores de tela, ao acesso por voz e a programas de automação o que há na janela.
//! A lista vem das mesmas zonas tocáveis que o mouse usa, então nenhum programa precisa fazer nada além de dar nomes.
//!
//! `unsafe` aqui: chamadas da UI Automation. Os objetos guardam só a janela e o número da peça; cada pergunta procura de
//! novo a peça viva, então um leitor que segure um objeto velho recebe "não existe mais", nunca memória solta.
#![allow(non_upper_case_globals)] // Os nomes da UI Automation no crate `windows` seguem os da Microsoft.
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::ClientToScreen, System::{Com::SAFEARRAY, Ole::{SafeArrayCreateVector, SafeArrayPutElement}, Threading::GetCurrentThreadId, Variant::{VARIANT, VT_I4}}, UI::{Accessibility::*, WindowsAndMessaging::GetWindowThreadProcessId}}};
use super::{base::*, janela, quadro::{Estado, Nucleo, Papel, Zona}};

/// Uma peça da janela, ou a janela inteira quando `id` é zero.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider, IRangeValueProvider, IValueProvider, ISelectionItemProvider)]
struct Peca { j: isize, id: Id }

fn sumiu() -> Error { Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)) }
/// Título, bordas e áreas sem nome não dizem nada a quem não vê a tela.
fn conta(z: &Zona) -> bool { !matches!(z.papel, Papel::Area | Papel::Titulo) && !z.nome.is_empty() }

impl Peca {
    fn h(&self) -> HWND { HWND(self.j as _) }
    fn ler<R>(&self, f: impl FnOnce(&Nucleo) -> R) -> Result<R> {
        // A UI Automation entrega as chamadas na linha da janela; se um dia não entregar, recusa em vez de arriscar.
        if unsafe { GetWindowThreadProcessId(self.h(), None) != GetCurrentThreadId() } { return Err(sumiu()); }
        janela::ler_nucleo(self.h(), f).ok_or_else(sumiu)
    }
    fn zona(&self) -> Result<Zona> { self.ler(|n| n.zonas.iter().find(|z| z.id == self.id).cloned())?.ok_or_else(sumiu) }
    fn pedir(&self, p: janela::PedidoAcesso) -> Result<()> { if janela::pedir(self.h(), p) { Ok(()) } else { Err(sumiu()) } }
    fn outra(&self, id: Id) -> Result<IRawElementProviderFragment> { Ok(Peca { j: self.j, id }.into()) }
    /// A primeira ou a última peça, ou a vizinha desta.
    fn vizinha(&self, frente: bool) -> Result<IRawElementProviderFragment> {
        let l: Vec<Id> = self.ler(|n| n.ao_alcance().iter().filter(|z| conta(z)).map(|z| z.id).collect())?;
        let i = l.iter().position(|i| *i == self.id); let alvo = match (i, frente) { (None, true) => l.first(), (None, false) => l.last(), (Some(i), true) => l.get(i + 1), (Some(i), false) => i.checked_sub(1).and_then(|i| l.get(i)) };
        // Vazio com sucesso é como a interface diz "não há".
        self.outra(*alvo.ok_or_else(Error::empty)?)
    }
}

impl IRawElementProviderSimple_Impl for Peca_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0)) }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        if self.id == 0 { return Err(Error::empty()); } let z = self.zona()?;
        let serve = match p { UIA_InvokePatternId => matches!(z.papel, Papel::Botao | Papel::Item | Papel::Aba | Papel::Fechar | Papel::Minimizar | Papel::Maximizar), UIA_TogglePatternId => matches!(z.estado, Estado::Ligado(_)), UIA_RangeValuePatternId => matches!(z.estado, Estado::Valor(_)), UIA_ValuePatternId => matches!(z.estado, Estado::Texto(_)), UIA_SelectionItemPatternId => matches!(z.estado, Estado::Escolhido(_)), _ => false };
        if serve { Ok(self.to_interface()) } else { Err(Error::empty()) }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if self.id == 0 { return Ok(match p { UIA_ControlTypePropertyId => UIA_WindowControlTypeId.0.into(), UIA_FrameworkIdPropertyId => BSTR::from("winshell").into(), _ => VARIANT::default() }); } let z = self.zona()?;
        Ok(match p {
            UIA_NamePropertyId => BSTR::from(&*z.nome).into(), UIA_FrameworkIdPropertyId => BSTR::from("winshell").into(), UIA_AutomationIdPropertyId => BSTR::from(format!("{:x}", z.id)).into(),
            UIA_ControlTypePropertyId => match z.papel { Papel::Item => UIA_ListItemControlTypeId, Papel::Campo => UIA_EditControlTypeId, Papel::Chave => UIA_CheckBoxControlTypeId, Papel::Deslizador => UIA_SliderControlTypeId, Papel::Aba => UIA_TabItemControlTypeId, _ => UIA_ButtonControlTypeId }.0.into(),
            UIA_IsKeyboardFocusablePropertyId => (!matches!(z.papel, Papel::Minimizar | Papel::Maximizar | Papel::Fechar)).into(), UIA_HasKeyboardFocusPropertyId => self.ler(|n| n.foco == self.id)?.into(),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(), _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { if self.id == 0 { unsafe { UiaHostProviderFromHwnd(self.h()) } } else { Err(Error::empty()) } }
}
impl IRawElementProviderFragment_Impl for Peca_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match (d, self.id) { (NavigateDirection_FirstChild, 0) => self.vizinha(true), (NavigateDirection_LastChild, 0) => self.vizinha(false), (NavigateDirection_Parent, i) if i != 0 => self.outra(0), (NavigateDirection_NextSibling, i) if i != 0 => self.vizinha(true), (NavigateDirection_PreviousSibling, i) if i != 0 => self.vizinha(false), _ => Err(Error::empty()) }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> { if self.id == 0 { return Err(Error::empty()); } unsafe {
        let a = SafeArrayCreateVector(VT_I4, 0, 3); if a.is_null() { return Err(Error::from_hresult(E_OUTOFMEMORY)); }
        for (i, v) in [UiaAppendRuntimeId as i32, self.id as u32 as i32, (self.id >> 32) as i32].iter().enumerate() { SafeArrayPutElement(a, &(i as i32), v as *const _ as _)?; } Ok(a)
    } }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        if self.id == 0 { return Ok(UiaRect::default()); } let r = self.zona()?.ret; let e = janela::Punho { h: self.h() }.escala(); let mut p = POINT::default(); unsafe { let _ = ClientToScreen(self.h(), &mut p); }
        Ok(UiaRect { left: p.x as f64 + (r.x * e) as f64, top: p.y as f64 + (r.y * e) as f64, width: (r.l * e) as f64, height: (r.a * e) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Err(Error::empty()) }
    fn SetFocus(&self) -> Result<()> { if self.id == 0 { return Ok(()); } self.pedir(janela::PedidoAcesso::Foco(self.id)) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Peca { j: self.j, id: 0 }.into()) }
}
impl IRawElementProviderFragmentRoot_Impl for Peca_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let e = janela::Punho { h: self.h() }.escala(); let mut p = POINT::default(); unsafe { let _ = ClientToScreen(self.h(), &mut p); } let q = ((x as f32 - p.x as f32) / e, (y as f32 - p.y as f32) / e);
        let i = self.ler(|n| n.zonas.iter().rev().find(|z| z.ret.contem(q)).filter(|z| conta(z)).map(|z| z.id))?; self.outra(i.unwrap_or(0))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> { match self.ler(|n| n.foco)? { 0 => Err(Error::empty()), i => self.outra(i) } }
}
// As ações só são anotadas aqui e acontecem depois: quem pediu não pode ficar preso esperando um diálogo fechar.
impl IInvokeProvider_Impl for Peca_Impl { fn Invoke(&self) -> Result<()> { self.zona()?; self.pedir(janela::PedidoAcesso::Acionar(self.id)) } }
impl IToggleProvider_Impl for Peca_Impl {
    fn Toggle(&self) -> Result<()> { self.Invoke() }
    fn ToggleState(&self) -> Result<ToggleState> { Ok(if self.zona()?.estado == Estado::Ligado(true) { ToggleState_On } else { ToggleState_Off }) }
}
impl IRangeValueProvider_Impl for Peca_Impl {
    fn SetValue(&self, v: f64) -> Result<()> { if !(0.0..=100.0).contains(&v) { return Err(E_INVALIDARG.into()); } self.pedir(janela::PedidoAcesso::Valor(self.id, v as f32 / 100.0)) }
    fn Value(&self) -> Result<f64> { match self.zona()?.estado { Estado::Valor(v) => Ok((v as f64 * 100.0).round()), _ => Err(sumiu()) } }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok(false.into()) } fn Maximum(&self) -> Result<f64> { Ok(100.0) } fn Minimum(&self) -> Result<f64> { Ok(0.0) } fn LargeChange(&self) -> Result<f64> { Ok(10.0) } fn SmallChange(&self) -> Result<f64> { Ok(5.0) }
}
impl IValueProvider_Impl for Peca_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> { let t = if v.is_null() { String::new() } else { unsafe { v.to_string()? } }; self.pedir(janela::PedidoAcesso::Texto(self.id, t.into())) }
    fn Value(&self) -> Result<BSTR> { match self.zona()?.estado { Estado::Texto(t) => Ok(BSTR::from(&*t)), _ => Err(sumiu()) } }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok(false.into()) }
}
impl ISelectionItemProvider_Impl for Peca_Impl {
    fn Select(&self) -> Result<()> { self.Invoke() } fn AddToSelection(&self) -> Result<()> { self.Invoke() } fn RemoveFromSelection(&self) -> Result<()> { Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32))) }
    fn IsSelected(&self) -> Result<BOOL> { Ok((self.zona()?.estado == Estado::Escolhido(true)).into()) }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> { Err(Error::empty()) }
}

/// Resposta à pergunta do Windows "o que há nesta janela?".
pub(super) fn responder(h: HWND, w: WPARAM, l: LPARAM) -> LRESULT { let p: IRawElementProviderSimple = Peca { j: h.0 as isize, id: 0 }.into(); unsafe { UiaReturnRawElementProvider(h, w, l, &p) } }
/// A janela vai fechar: solta o que os leitores ainda seguravam.
pub(super) fn soltar(h: HWND) { unsafe { UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None::<&IRawElementProviderSimple>); } }
/// Avisa que o foco andou ou que as peças da tela mudaram. Chame com a janela livre: o leitor pode perguntar na hora.
pub(super) fn avisar(h: HWND, foco: Option<Id>, mudou: bool) { unsafe {
    if !UiaClientsAreListening().as_bool() { return; }
    if mudou { let p: IRawElementProviderSimple = Peca { j: h.0 as isize, id: 0 }.into(); let _ = UiaRaiseStructureChangedEvent(&p, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0); }
    if let Some(id) = foco.filter(|i| *i != 0) { let p: IRawElementProviderSimple = Peca { j: h.0 as isize, id }.into(); let _ = UiaRaiseAutomationEvent(&p, UIA_AutomationFocusChangedEventId); }
} }
/// Resumo das peças visíveis, para saber se algo mudou sem comparar uma por uma.
pub(super) fn resumo(z: &[Zona]) -> u64 { id(z.iter().filter(|z| conta(z)).map(|z| (z.id, &*z.nome)).collect::<Vec<_>>()) }
