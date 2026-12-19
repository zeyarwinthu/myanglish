mod composition;
mod factory;
mod keysink;
mod register;
mod service;
mod sta;
mod window;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::IClassFactory;
use windows_core::{GUID, HRESULT, Interface};

use crate::guard::guard;
use crate::ids::CLSID;
use crate::log;
use factory::ClassFactory;

static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

struct Live;

impl Live {
    fn new() -> Live {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Live
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn failed<T>() -> windows_core::Result<T> {
    Err(E_FAIL.into())
}

// SAFETY: the name is unique in this DLL and the signature matches what COM expects.
#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    guard(
        "DllGetClassObject",
        || E_FAIL,
        || {
            if ppv.is_null() {
                return E_POINTER;
            }
            // SAFETY: ppv is not null, and COM passes a writable slot for one pointer.
            unsafe { *ppv = std::ptr::null_mut() };
            if rclsid.is_null() || riid.is_null() {
                return E_POINTER;
            }
            // SAFETY: rclsid is not null and points to a GUID the caller owns for this call.
            if unsafe { *rclsid } != CLSID {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = ClassFactory::new().into();
            // SAFETY: riid and ppv were checked for null; query writes one owned pointer to ppv.
            unsafe { factory.query(riid, ppv) }
        },
    )
}

// SAFETY: the name is unique in this DLL and the signature matches what COM expects.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    guard(
        "DllCanUnloadNow",
        || S_FALSE,
        || {
            if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
                S_OK
            } else {
                S_FALSE
            }
        },
    )
}

// SAFETY: the name is unique in this DLL and the signature matches what regsvr32 expects.
#[unsafe(no_mangle)]
extern "system" fn DllRegisterServer() -> HRESULT {
    guard(
        "DllRegisterServer",
        || E_FAIL,
        || match register::register() {
            Ok(path) => {
                log::info(&format!("registered {path}"));
                S_OK
            }
            Err(err) => {
                log::error("register", &err);
                if let Err(undo) = register::unregister() {
                    log::error("undo a failed register", &undo);
                }
                err.code()
            }
        },
    )
}

// SAFETY: the name is unique in this DLL and the signature matches what regsvr32 expects.
#[unsafe(no_mangle)]
extern "system" fn DllUnregisterServer() -> HRESULT {
    guard(
        "DllUnregisterServer",
        || E_FAIL,
        || match register::unregister() {
            Ok(()) => {
                log::info("unregistered");
                S_OK
            }
            Err(err) => {
                log::error("unregister", &err);
                err.code()
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{CONVERTED_ATTRIBUTE, INPUT_ATTRIBUTE, PROFILE};
    use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
    use windows::Win32::UI::TextServices::{
        ITfCompositionSink, ITfDisplayAttributeProvider, ITfKeyEventSink, ITfTextInputProcessor,
        ITfTextInputProcessorEx, ITfThreadFocusSink, ITfThreadMgrEventSink, TF_DISPLAYATTRIBUTE,
        TF_LS_DOT, TF_LS_SOLID,
    };
    use windows_core::IUnknown;

    fn the_underlines_are_listed(service: &ITfTextInputProcessorEx) {
        let provider: ITfDisplayAttributeProvider = service.cast().unwrap();
        // SAFETY: plain calls on live interfaces; the out-parameters are writable and the
        // GUIDs outlive the calls.
        unsafe {
            let list = provider.EnumDisplayAttributeInfo().unwrap();
            let mut infos = [None, None, None];
            let mut fetched = 0;
            assert!(list.Next(&mut infos, &mut fetched).is_ok());
            assert_eq!(fetched, 2);
            let guids: Vec<GUID> = infos
                .iter()
                .flatten()
                .map(|info| info.GetGUID().unwrap())
                .collect();
            assert_eq!(guids, [INPUT_ATTRIBUTE, CONVERTED_ATTRIBUTE]);
            let mut more = [None];
            assert!(list.Next(&mut more, &mut fetched).is_ok());
            assert_eq!(fetched, 0);
            list.Reset().unwrap();
            assert!(list.Skip(5).is_ok());

            for (guid, style) in [
                (INPUT_ATTRIBUTE, TF_LS_DOT),
                (CONVERTED_ATTRIBUTE, TF_LS_SOLID),
            ] {
                let info = provider.GetDisplayAttributeInfo(&guid).unwrap();
                let mut attribute = TF_DISPLAYATTRIBUTE::default();
                info.GetAttributeInfo(&mut attribute).unwrap();
                assert_eq!(attribute.lsStyle, style);
                assert!(!info.GetDescription().unwrap().is_empty());
            }
            assert!(provider.GetDisplayAttributeInfo(&CLSID).is_err());
        }
    }

    #[test]
    fn the_factory_makes_the_text_service_and_the_dll_unloads_after() {
        let mut raw = std::ptr::null_mut();
        assert_eq!(
            DllGetClassObject(&CLSID, &IClassFactory::IID, &mut raw),
            S_OK
        );
        // SAFETY: DllGetClassObject returned S_OK, so raw holds an owned IClassFactory.
        let factory = unsafe { IClassFactory::from_raw(raw) };
        assert_eq!(DllCanUnloadNow(), S_FALSE);

        // SAFETY: a plain call on a live factory; the result is an owned interface.
        let service: ITfTextInputProcessorEx = unsafe { factory.CreateInstance(None) }.unwrap();
        let _: ITfTextInputProcessor = service.cast().unwrap();
        let _: ITfKeyEventSink = service.cast().unwrap();
        let _: ITfCompositionSink = service.cast().unwrap();
        let _: ITfThreadMgrEventSink = service.cast().unwrap();
        let _: ITfThreadFocusSink = service.cast().unwrap();
        the_underlines_are_listed(&service);
        drop(factory);
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        drop(service);
        assert_eq!(DllCanUnloadNow(), S_OK);

        let mut raw = std::ptr::null_mut();
        assert_eq!(DllGetClassObject(&CLSID, &IUnknown::IID, &mut raw), S_OK);
        // SAFETY: DllGetClassObject returned S_OK, so raw holds an owned IUnknown.
        let unknown = unsafe { IUnknown::from_raw(raw) };
        let factory: IClassFactory = unknown.cast().unwrap();
        // SAFETY: plain calls on a live factory.
        unsafe { factory.LockServer(true) }.unwrap();
        drop((unknown, factory));
        assert_eq!(DllCanUnloadNow(), S_FALSE);

        let mut raw = std::ptr::null_mut();
        assert_eq!(
            DllGetClassObject(&CLSID, &IClassFactory::IID, &mut raw),
            S_OK
        );
        // SAFETY: DllGetClassObject returned S_OK, so raw holds an owned IClassFactory.
        let factory = unsafe { IClassFactory::from_raw(raw) };
        let outer: IUnknown = ClassFactory::new().into();
        // SAFETY: a plain call on a live factory; aggregation must be refused.
        let refused = unsafe { factory.CreateInstance::<_, IUnknown>(&outer) };
        assert_eq!(refused.unwrap_err().code(), CLASS_E_NOAGGREGATION);
        // SAFETY: plain call on a live factory.
        unsafe { factory.LockServer(false) }.unwrap();
        drop((outer, factory));
        assert_eq!(DllCanUnloadNow(), S_OK);
    }

    #[test]
    fn other_classes_and_null_pointers_are_refused() {
        let mut raw = std::ptr::dangling_mut::<c_void>();
        assert_eq!(
            DllGetClassObject(&PROFILE, &IClassFactory::IID, &mut raw),
            CLASS_E_CLASSNOTAVAILABLE
        );
        assert!(raw.is_null());
        assert_eq!(
            DllGetClassObject(&CLSID, &IClassFactory::IID, std::ptr::null_mut()),
            E_POINTER
        );
        assert_eq!(
            DllGetClassObject(std::ptr::null(), &IClassFactory::IID, &mut raw),
            E_POINTER
        );
    }
}
