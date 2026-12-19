use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, HWND, POINT, RECT, S_FALSE};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, GUID_PROP_ATTRIBUTE, IEnumTfDisplayAttributeInfo,
    IEnumTfDisplayAttributeInfo_Impl, INSERT_TEXT_AT_SELECTION_FLAGS, ITfCategoryMgr,
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfContextComposition,
    ITfDisplayAttributeInfo, ITfDisplayAttributeInfo_Impl, ITfDisplayAttributeProvider_Impl,
    ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END,
    TF_ANCHOR_START, TF_ATTR_INPUT, TF_ATTR_TARGET_CONVERTED, TF_CT_NONE, TF_DA_COLOR,
    TF_DISPLAYATTRIBUTE, TF_E_SYNCHRONOUS, TF_ES_ASYNCDONTCARE, TF_ES_READWRITE, TF_ES_SYNC,
    TF_IAS_QUERYONLY, TF_LS_DOT, TF_LS_SOLID, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};
use windows_core::{BOOL, BSTR, ComObject, Error, GUID, IUnknownImpl, Interface, Ref, implement};

use super::service::{TextService, TextService_Impl};
use super::sta::Sta;
use super::window::{CandidateWindow, List};
use super::{Live, failed};
use crate::guard::guard;
use crate::ids::{CONVERTED_ATTRIBUTE, INPUT_ATTRIBUTE};
use crate::keys::Step;
use crate::log;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub commit: String,
    pub shown: String,
    pub converted: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atoms {
    input: u32,
    converted: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Underline {
    Input,
    Converted,
}

const UNDERLINES: [Underline; 2] = [Underline::Input, Underline::Converted];

impl Underline {
    fn guid(self) -> GUID {
        match self {
            Underline::Input => INPUT_ATTRIBUTE,
            Underline::Converted => CONVERTED_ATTRIBUTE,
        }
    }

    fn from_guid(guid: &GUID) -> Option<Underline> {
        UNDERLINES.into_iter().find(|u| u.guid() == *guid)
    }

    fn description(self) -> &'static str {
        match self {
            Underline::Input => "Myanglish: Latin being typed",
            Underline::Converted => "Myanglish: word shown",
        }
    }

    fn attribute(self) -> TF_DISPLAYATTRIBUTE {
        let none = TF_DA_COLOR {
            r#type: TF_CT_NONE,
            ..TF_DA_COLOR::default()
        };
        let (style, bold, info) = match self {
            Underline::Input => (TF_LS_DOT, false, TF_ATTR_INPUT),
            Underline::Converted => (TF_LS_SOLID, true, TF_ATTR_TARGET_CONVERTED),
        };
        TF_DISPLAYATTRIBUTE {
            crText: none,
            crBk: none,
            lsStyle: style,
            fBoldLine: bold.into(),
            crLine: none,
            bAttr: info,
        }
    }
}

pub fn register_atoms() -> Option<Atoms> {
    let atoms = || -> windows_core::Result<Atoms> {
        // SAFETY: plain COM calls; the GUIDs outlive them and the results are owned.
        unsafe {
            let categories: ITfCategoryMgr =
                CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
            Ok(Atoms {
                input: categories.RegisterGUID(&INPUT_ATTRIBUTE)?,
                converted: categories.RegisterGUID(&CONVERTED_ATTRIBUTE)?,
            })
        }
    };
    match atoms() {
        Ok(atoms) => Some(atoms),
        Err(err) => {
            log::error("register the underline", &err);
            None
        }
    }
}

#[implement(ITfDisplayAttributeInfo)]
struct AttributeInfo {
    underline: Underline,
    _live: Live,
}

impl AttributeInfo {
    fn new(underline: Underline) -> AttributeInfo {
        AttributeInfo {
            underline,
            _live: Live::new(),
        }
    }
}

impl ITfDisplayAttributeInfo_Impl for AttributeInfo_Impl {
    fn GetGUID(&self) -> windows_core::Result<GUID> {
        Ok(self.underline.guid())
    }

    fn GetDescription(&self) -> windows_core::Result<BSTR> {
        Ok(BSTR::from(self.underline.description()))
    }

    fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> windows_core::Result<()> {
        guard("GetAttributeInfo", failed, || {
            if pda.is_null() {
                return Err(E_INVALIDARG.into());
            }
            // SAFETY: pda is not null, and the caller passes a writable TF_DISPLAYATTRIBUTE.
            unsafe { pda.write(self.underline.attribute()) };
            Ok(())
        })
    }

    fn SetAttributeInfo(&self, _pda: *const TF_DISPLAYATTRIBUTE) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Reset(&self) -> windows_core::Result<()> {
        Ok(())
    }
}

#[implement(IEnumTfDisplayAttributeInfo)]
struct AttributeEnum {
    next: AtomicUsize,
    _live: Live,
}

impl AttributeEnum {
    fn new(next: usize) -> AttributeEnum {
        AttributeEnum {
            next: AtomicUsize::new(next),
            _live: Live::new(),
        }
    }
}

impl IEnumTfDisplayAttributeInfo_Impl for AttributeEnum_Impl {
    fn Clone(&self) -> windows_core::Result<IEnumTfDisplayAttributeInfo> {
        Ok(AttributeEnum::new(self.next.load(Ordering::SeqCst)).into())
    }

    fn Next(
        &self,
        ulcount: u32,
        rginfo: *mut Option<ITfDisplayAttributeInfo>,
        pcfetched: *mut u32,
    ) -> windows_core::Result<()> {
        guard("Next", failed, || {
            if rginfo.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let mut fetched = 0u32;
            while fetched < ulcount {
                let index = self.next.load(Ordering::SeqCst);
                let Some(&underline) = UNDERLINES.get(index) else {
                    break;
                };
                let info: ITfDisplayAttributeInfo = AttributeInfo::new(underline).into();
                // SAFETY: the caller passes room for ulcount entries and fetched < ulcount;
                // the slots are out-parameters, so nothing is dropped when writing them.
                unsafe { rginfo.add(fetched as usize).write(Some(info)) };
                self.next.store(index + 1, Ordering::SeqCst);
                fetched += 1;
            }
            if !pcfetched.is_null() {
                // SAFETY: pcfetched is not null, and the caller passes a writable u32.
                unsafe { pcfetched.write(fetched) };
            }
            if fetched == ulcount {
                Ok(())
            } else {
                Err(Error::from_hresult(S_FALSE))
            }
        })
    }

    fn Reset(&self) -> windows_core::Result<()> {
        self.next.store(0, Ordering::SeqCst);
        Ok(())
    }

    fn Skip(&self, ulcount: u32) -> windows_core::Result<()> {
        let next = self.next.load(Ordering::SeqCst) + ulcount as usize;
        self.next
            .store(next.min(UNDERLINES.len()), Ordering::SeqCst);
        if next <= UNDERLINES.len() {
            Ok(())
        } else {
            Err(Error::from_hresult(S_FALSE))
        }
    }
}

impl ITfDisplayAttributeProvider_Impl for TextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> windows_core::Result<IEnumTfDisplayAttributeInfo> {
        guard("EnumDisplayAttributeInfo", failed, || {
            Ok(AttributeEnum::new(0).into())
        })
    }

    fn GetDisplayAttributeInfo(
        &self,
        guid: *const GUID,
    ) -> windows_core::Result<ITfDisplayAttributeInfo> {
        guard("GetDisplayAttributeInfo", failed, || {
            // SAFETY: as_ref checks for null; otherwise the caller passes a readable GUID.
            let underline = unsafe { guid.as_ref() }.and_then(Underline::from_guid);
            match underline {
                Some(underline) => Ok(AttributeInfo::new(underline).into()),
                None => Err(E_INVALIDARG.into()),
            }
        })
    }
}

#[implement(ITfEditSession, Agile = false)]
struct EditSession {
    service: ComObject<TextService>,
    context: Sta<ITfContext>,
    work: Work,
    list: List,
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> windows_core::Result<()> {
        guard("DoEditSession", failed, || {
            let sink: ITfCompositionSink = self.service.to_interface();
            self.service
                .apply(ec, &self.context, &self.work, &self.list, &sink);
            Ok(())
        })
    }
}

impl TextService_Impl {
    pub fn request(&self, context: &ITfContext, work: Work, list: List, sync: bool) {
        let Ok(client) = self.state.try_borrow().map(|s| s.client) else {
            log::info("edit session skipped: busy");
            return;
        };
        let session: ITfEditSession = EditSession {
            service: self.to_object(),
            context: Sta::new(context.clone()),
            work,
            list,
        }
        .into();
        let flags = if sync {
            TF_ES_SYNC | TF_ES_READWRITE
        } else {
            TF_ES_ASYNCDONTCARE | TF_ES_READWRITE
        };
        // SAFETY: client is this activation's id, and session is a live interface.
        let mut result = unsafe { context.RequestEditSession(client, &session, flags) };
        if sync && result.as_ref().is_ok_and(|hr| *hr == TF_E_SYNCHRONOUS) {
            // SAFETY: as above.
            result = unsafe {
                context.RequestEditSession(client, &session, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE)
            };
        }
        match result {
            Ok(hr) if hr.is_err() => {
                log::error("edit session", &windows_core::Error::from_hresult(hr))
            }
            Ok(_) => {}
            Err(err) => log::error("request an edit session", &err),
        }
    }
}

impl TextService {
    fn apply(
        &self,
        ec: u32,
        context: &ITfContext,
        work: &Work,
        list: &List,
        sink: &ITfCompositionSink,
    ) {
        let Ok((composition, atoms)) = self
            .state
            .try_borrow()
            .map(|s| (s.composition.clone(), s.atoms))
        else {
            log::info("edit session skipped: busy");
            return;
        };
        let before = composition.clone();
        let composition = match write(ec, context, composition, work, sink, atoms) {
            Ok(composition) => composition,
            Err(err) => {
                log::error("write the text", &err);
                if let Some(composition) = before {
                    // SAFETY: ec is this edit session's write cookie.
                    let _ = unsafe { composition.EndComposition(ec) };
                }
                if let Ok(mut state) = self.state.try_borrow_mut() {
                    state.step = Step::Typing;
                    if let Some(engine) = state.engine.as_mut() {
                        engine.reset();
                    }
                }
                None
            }
        };
        let anchor = match &composition {
            Some(current) if !list.candidates.is_empty() => text_extent(ec, context, current),
            _ => None,
        };
        let (window, rect, app) = {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return;
            };
            let showing = composition.is_some() && !list.candidates.is_empty();
            state.composition = composition;
            if !showing {
                if let Some(window) = &state.window {
                    window.hide();
                }
                return;
            }
            let Some((rect, app)) = anchor.or(state.anchor).or_else(caret) else {
                return;
            };
            state.anchor = Some((rect, app));
            if state.window.is_none() && state.window_failed {
                return;
            }
            (state.window.take(), rect, app)
        };
        let window = match window {
            Some(window) => window,
            None => match CandidateWindow::new() {
                Ok(window) => window,
                Err(err) => {
                    log::error("create the candidate window", &err);
                    if let Ok(mut state) = self.state.try_borrow_mut() {
                        state.window_failed = true;
                    }
                    return;
                }
            },
        };
        if let Err(err) = window.show(list, rect, app) {
            log::error("show the candidates", &err);
        }
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.window = Some(window);
        }
    }
}

fn text_extent(
    ec: u32,
    context: &ITfContext,
    composition: &ITfComposition,
) -> Option<(RECT, HWND)> {
    let mut rect = RECT::default();
    let mut clipped = BOOL::default();
    // SAFETY: ec is this edit session's cookie; rect and clipped are writable, and the view
    // and range are owned interfaces.
    let app = unsafe {
        let view = context.GetActiveView().ok()?;
        let range = composition.GetRange().ok()?;
        view.GetTextExt(ec, &range, &mut rect, &mut clipped).ok()?;
        view.GetWnd().unwrap_or_default()
    };
    Some((rect, app))
}

fn caret() -> Option<(RECT, HWND)> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    // SAFETY: info is writable and its cbSize is set; thread 0 is the foreground thread.
    unsafe { GetGUIThreadInfo(0, &mut info) }.ok()?;
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut start = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut end = POINT {
        x: info.rcCaret.right,
        y: info.rcCaret.bottom,
    };
    // SAFETY: hwndCaret is the caret's window, and both points are writable.
    unsafe {
        let _ = ClientToScreen(info.hwndCaret, &mut start);
        let _ = ClientToScreen(info.hwndCaret, &mut end);
    }
    let rect = RECT {
        left: start.x,
        top: start.y,
        right: end.x,
        bottom: end.y,
    };
    Some((rect, info.hwndCaret))
}

fn write(
    ec: u32,
    context: &ITfContext,
    mut composition: Option<ITfComposition>,
    work: &Work,
    sink: &ITfCompositionSink,
    atoms: Option<Atoms>,
) -> windows_core::Result<Option<ITfComposition>> {
    if !work.commit.is_empty() {
        let text = utf16(&work.commit);
        match &composition {
            Some(current) => {
                // SAFETY: ec is this edit session's write cookie, and text outlives the calls.
                let range = unsafe {
                    let range = current.GetRange()?;
                    range.SetText(ec, 0, &text)?;
                    range
                };
                if atoms.is_some()
                    && let Err(err) = clear_underline(ec, context, &range)
                {
                    log::error("clear the underline", &err);
                }
                // SAFETY: ec is this edit session's write cookie.
                unsafe { range.Collapse(ec, TF_ANCHOR_END) }?;
                if work.shown.is_empty() {
                    set_caret(ec, context, &range)?;
                    // SAFETY: ec is this edit session's write cookie.
                    unsafe { current.EndComposition(ec) }?;
                    composition = None;
                } else {
                    // SAFETY: ec is this edit session's write cookie, and range is an empty
                    // range in this context, where the rest of the input goes.
                    unsafe { current.ShiftStart(ec, &range) }?;
                }
            }
            None => {
                let insert: ITfInsertAtSelection = context.cast()?;
                // SAFETY: ec is this edit session's write cookie, and text outlives the call.
                let range = unsafe {
                    insert.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &text)
                }?;
                set_caret(ec, context, &range)?;
            }
        }
    }

    if work.shown.is_empty() {
        if let Some(current) = composition {
            // SAFETY: ec is this edit session's write cookie.
            let range = unsafe {
                let range = current.GetRange()?;
                range.SetText(ec, 0, &[])?;
                range
            };
            set_caret(ec, context, &range)?;
            // SAFETY: ec is this edit session's write cookie.
            unsafe { current.EndComposition(ec) }?;
        }
        return Ok(None);
    }

    let current = match composition {
        Some(current) => current,
        None => {
            let insert: ITfInsertAtSelection = context.cast()?;
            let start: ITfContextComposition = context.cast()?;
            // SAFETY: ec is this edit session's write cookie; QUERYONLY inserts nothing and
            // returns the selection, where the composition starts; sink is this text service.
            unsafe {
                let range = insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])?;
                start.StartComposition(ec, &range, sink)?
            }
        }
    };
    let text = utf16(&work.shown);
    // SAFETY: ec is this edit session's write cookie, and text outlives the call.
    let range = unsafe {
        let range = current.GetRange()?;
        range.SetText(ec, 0, &text)?;
        range
    };
    if let Some(atoms) = atoms
        && let Err(err) = underline(ec, context, &range, work.converted, atoms)
    {
        log::error("underline the word", &err);
    }
    set_caret(ec, context, &range)?;
    Ok(Some(current))
}

fn underline(
    ec: u32,
    context: &ITfContext,
    range: &ITfRange,
    converted: usize,
    atoms: Atoms,
) -> windows_core::Result<()> {
    // SAFETY: ec is this edit session's write cookie; the GUID, ranges and VARIANTs outlive
    // the calls, and the clone is an owned range.
    unsafe {
        let property = context.GetProperty(&GUID_PROP_ATTRIBUTE)?;
        property.SetValue(ec, range, &atom_value(atoms.input))?;
        if converted > 0 {
            let word = range.Clone()?;
            word.Collapse(ec, TF_ANCHOR_START)?;
            let mut moved = 0;
            let wanted = i32::try_from(converted).unwrap_or(i32::MAX);
            word.ShiftEnd(ec, wanted, &mut moved, std::ptr::null())?;
            property.SetValue(ec, &word, &atom_value(atoms.converted))?;
        }
    }
    Ok(())
}

fn clear_underline(ec: u32, context: &ITfContext, range: &ITfRange) -> windows_core::Result<()> {
    // SAFETY: ec is this edit session's write cookie, and the GUID and range outlive the calls.
    unsafe { context.GetProperty(&GUID_PROP_ATTRIBUTE)?.Clear(ec, range) }
}

fn clear_ended(ec: u32, composition: &ITfComposition) -> windows_core::Result<()> {
    // SAFETY: plain calls on the composition being ended, which is valid during the call;
    // the range and context are owned.
    let (range, context) = unsafe {
        let range = composition.GetRange()?;
        let context = range.GetContext()?;
        (range, context)
    };
    clear_underline(ec, &context, &range)
}

fn atom_value(atom: u32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    lVal: i32::from_ne_bytes(atom.to_ne_bytes()),
                },
            }),
        },
    }
}

fn set_caret(ec: u32, context: &ITfContext, range: &ITfRange) -> windows_core::Result<()> {
    // SAFETY: ec is this edit session's write cookie; the clone is an owned range.
    let caret = unsafe {
        let caret = range.Clone()?;
        caret.Collapse(ec, TF_ANCHOR_END)?;
        caret
    };
    let selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(caret)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: false.into(),
        },
    };
    // SAFETY: ec is this edit session's write cookie, and the selection outlives the call.
    let result = unsafe { context.SetSelection(ec, std::slice::from_ref(&selection)) };
    drop(ManuallyDrop::into_inner(selection.range));
    result
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl ITfCompositionSink_Impl for TextService_Impl {
    fn OnCompositionTerminated(
        &self,
        ecwrite: u32,
        pcomposition: Ref<ITfComposition>,
    ) -> windows_core::Result<()> {
        guard("OnCompositionTerminated", failed, || {
            let underlined = self.state.try_borrow().is_ok_and(|s| s.atoms.is_some());
            if underlined
                && let Some(composition) = pcomposition.as_ref()
                && let Err(err) = clear_ended(ecwrite, composition)
            {
                log::error("clear the underline", &err);
            }
            if let Ok(mut state) = self.state.try_borrow_mut() {
                state.composition = None;
                state.step = Step::Typing;
                if let Some(window) = &state.window {
                    window.hide();
                }
                if let Some(engine) = state.engine.as_mut() {
                    let _ = engine.commit_raw();
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn myanmar_text_is_written_as_utf16() {
        assert_eq!(utf16("ab"), vec![0x61, 0x62]);
        assert_eq!(utf16("မင်"), vec![0x1019, 0x1004, 0x103A]);
    }

    #[test]
    fn the_latin_is_dotted_and_the_word_is_solid() {
        let input = Underline::Input.attribute();
        assert_eq!(input.lsStyle, TF_LS_DOT);
        assert!(!input.fBoldLine.as_bool());
        assert_eq!(input.bAttr, TF_ATTR_INPUT);
        let converted = Underline::Converted.attribute();
        assert_eq!(converted.lsStyle, TF_LS_SOLID);
        assert!(converted.fBoldLine.as_bool());
        assert_eq!(converted.bAttr, TF_ATTR_TARGET_CONVERTED);
        for attribute in [input, converted] {
            for color in [attribute.crText, attribute.crBk, attribute.crLine] {
                assert_eq!(color.r#type, TF_CT_NONE);
            }
        }
    }

    #[test]
    fn underlines_are_found_by_guid() {
        for underline in UNDERLINES {
            assert_eq!(Underline::from_guid(&underline.guid()), Some(underline));
        }
        assert_ne!(INPUT_ATTRIBUTE, CONVERTED_ATTRIBUTE);
        assert_eq!(Underline::from_guid(&GUID::zeroed()), None);
    }

    #[test]
    fn an_atom_is_stored_as_a_four_byte_integer() {
        let value = atom_value(0xFFFF_FFFE);
        // SAFETY: atom_value always fills the VT_I4 member.
        let (vt, number) = unsafe {
            (
                value.Anonymous.Anonymous.vt,
                value.Anonymous.Anonymous.Anonymous.lVal,
            )
        };
        assert_eq!(vt, VT_I4);
        assert_eq!(number, -2);
    }
}
