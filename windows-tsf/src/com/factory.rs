use std::ffi::c_void;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::TextServices::ITfTextInputProcessorEx;
use windows_core::{BOOL, GUID, IUnknown, Interface, Ref, implement};

use super::service::TextService;
use super::{LOCKS, Live, failed};
use crate::guard::guard;

#[implement(IClassFactory, Agile = false)]
pub struct ClassFactory {
    _live: Live,
}

impl ClassFactory {
    pub fn new() -> ClassFactory {
        ClassFactory { _live: Live::new() }
    }
}

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> windows_core::Result<()> {
        guard("CreateInstance", failed, || {
            if ppvobject.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: ppvobject is not null, and COM passes a writable slot for one pointer.
            unsafe { *ppvobject = std::ptr::null_mut() };
            if riid.is_null() {
                return Err(E_POINTER.into());
            }
            if !punkouter.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let service: ITfTextInputProcessorEx = TextService::new().into();
            // SAFETY: riid and ppvobject were checked for null; query writes one owned
            // pointer to ppvobject.
            unsafe { service.query(riid, ppvobject) }.ok()
        })
    }

    fn LockServer(&self, flock: BOOL) -> windows_core::Result<()> {
        guard("LockServer", failed, || {
            if flock.as_bool() {
                LOCKS.fetch_add(1, Ordering::SeqCst);
            } else {
                let _ = LOCKS.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
            }
            Ok(())
        })
    }
}
