use std::path::PathBuf;

use windows::Win32::Foundation::{E_FAIL, ERROR_FILE_NOT_FOUND, HMODULE, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RRF_SUBKEY_WOW6464KEY, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW,
    RegSetValueExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr,
};
use windows_core::{Error, PCWSTR, Result};

use crate::ids::{CATEGORIES, CLSID, LANGID_MYANMAR, NAME, PROFILE, US_LAYOUT, braced};

const INSTALL_KEY: &str = "SOFTWARE\\Myanglish";

static ANCHOR: u8 = 0;

pub fn register() -> Result<String> {
    let _com = Com::init()?;
    let path = module_path()?;
    let key = clsid_key();
    let server = format!("{key}\\InprocServer32");
    set_string(&key, None, NAME)?;
    set_string(&server, None, &path)?;
    set_string(&server, Some("ThreadingModel"), "Apartment")?;

    // SAFETY: COM is initialized on this thread while _com lives.
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }?;
    let name: Vec<u16> = NAME.encode_utf16().collect();
    let icon: Vec<u16> = path.encode_utf16().collect();
    // SAFETY: the GUIDs and slices outlive the call; the HKL is a plain value, not a pointer.
    unsafe {
        profiles.RegisterProfile(
            &CLSID,
            LANGID_MYANMAR,
            &PROFILE,
            &name,
            &icon,
            0,
            substitute_layout(),
            0,
            true,
            0,
        )
    }?;

    // SAFETY: COM is initialized on this thread while _com lives.
    let categories: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }?;
    for category in &CATEGORIES {
        // SAFETY: the GUIDs outlive the call.
        unsafe { categories.RegisterCategory(&CLSID, category, &CLSID) }?;
    }
    Ok(path)
}

pub fn unregister() -> Result<()> {
    let _com = Com::init()?;
    let mut result = Ok(());

    // SAFETY: COM is initialized on this thread while _com lives.
    let categories: Result<ITfCategoryMgr> =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) };
    match categories {
        Ok(categories) => {
            for category in &CATEGORIES {
                // SAFETY: the GUIDs outlive the call.
                keep(&mut result, unsafe {
                    categories.UnregisterCategory(&CLSID, category, &CLSID)
                });
            }
        }
        Err(err) => keep(&mut result, Err(err)),
    }

    // SAFETY: COM is initialized on this thread while _com lives.
    let profiles: Result<ITfInputProcessorProfileMgr> =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) };
    match profiles {
        // SAFETY: the GUIDs outlive the call.
        Ok(profiles) => keep(&mut result, unsafe {
            profiles.UnregisterProfile(&CLSID, LANGID_MYANMAR, &PROFILE, 0)
        }),
        Err(err) => keep(&mut result, Err(err)),
    }

    let key = wide(&clsid_key());
    // SAFETY: key is NUL-terminated and outlives the call.
    let status = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr())) };
    if status != ERROR_FILE_NOT_FOUND {
        keep(&mut result, status.ok());
    }
    result
}

/// The dictionary folder the installer saved. The 32-bit DLL reads the same 64-bit key.
pub fn installed_dictionary() -> Option<PathBuf> {
    machine_string(INSTALL_KEY, "Dictionary").map(PathBuf::from)
}

fn machine_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut data = vec![0u16; 32_768];
    let mut size = (data.len() * size_of::<u16>()) as u32;
    // SAFETY: both names are NUL-terminated; data is writable for size bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if !status.is_ok() {
        return None;
    }
    let text: Vec<u16> = data.into_iter().take_while(|&unit| unit != 0).collect();
    String::from_utf16(&text).ok()
}

fn substitute_layout() -> HKL {
    HKL(std::ptr::without_provenance_mut(US_LAYOUT))
}

fn keep(result: &mut Result<()>, next: Result<()>) {
    if result.is_ok() {
        *result = next;
    }
}

fn clsid_key() -> String {
    format!("Software\\Classes\\CLSID\\{}", braced(&CLSID))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn module_path() -> Result<String> {
    let mut module = HMODULE(std::ptr::null_mut());
    // SAFETY: with FROM_ADDRESS the name is read as an address, and ANCHOR is a static inside
    // this DLL; UNCHANGED_REFCOUNT means the handle needs no FreeLibrary.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(std::ptr::addr_of!(ANCHOR).cast()),
            &mut module,
        )
    }?;
    let mut buffer = vec![0u16; 32_768];
    // SAFETY: module is this DLL's handle and the buffer is writable for its whole length.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(Error::from_thread());
    }
    buffer.truncate(len);
    String::from_utf16(&buffer).map_err(|_| Error::new(E_FAIL, "the DLL path is not valid UTF-16"))
}

fn set_string(path: &str, name: Option<&str>, value: &str) -> Result<()> {
    let key = Key::create(path)?;
    let name = name.map(wide);
    let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let data: Vec<u8> = wide(value).iter().flat_map(|u| u.to_le_bytes()).collect();
    // SAFETY: key is open for writing; name is null (the default value) or NUL-terminated,
    // and name and data outlive the call.
    unsafe { RegSetValueExW(key.0, name, None, REG_SZ, Some(&data)) }.ok()
}

struct Key(HKEY);

impl Key {
    fn create(path: &str) -> Result<Key> {
        let path = wide(path);
        let mut key = HKEY(std::ptr::null_mut());
        // SAFETY: path is NUL-terminated and outlives the call; key receives the new handle.
        unsafe {
            RegCreateKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(path.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
        }
        .ok()?;
        Ok(Key(key))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: self.0 was opened by RegCreateKeyExW and is closed only here.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

struct Com {
    initialized: bool,
}

impl Com {
    fn init() -> Result<Com> {
        // SAFETY: a plain call; a success is balanced by CoUninitialize in drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Com { initialized: false });
        }
        hr.ok()?;
        Ok(Com { initialized: true })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: balances the successful CoInitializeEx in init, on the same thread.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::{
        FindResourceW, GetModuleHandleW, LoadResource, LockResource, SizeofResource,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyExW};
    use windows::Win32::UI::TextServices::ITfInputProcessorProfileSubstituteLayout;
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
    };

    #[test]
    fn the_icon_is_built_in() {
        // SAFETY: a null name asks for this program, which stays loaded.
        let module = unsafe { GetModuleHandleW(None) }.unwrap();
        let id = PCWSTR(std::ptr::without_provenance(1));
        for size in [16, 32, 48, 256] {
            // SAFETY: a name below 0x10000 is read as a resource ID, not as a pointer.
            let icon = unsafe {
                LoadImageW(
                    Some(module.into()),
                    id,
                    IMAGE_ICON,
                    size,
                    size,
                    LR_DEFAULTCOLOR,
                )
            }
            .unwrap();
            // SAFETY: the icon was loaded above without LR_SHARED and is not used again.
            unsafe { DestroyIcon(HICON(icon.0)) }.unwrap();
        }
    }

    #[test]
    fn the_name_and_version_are_built_in() {
        const RT_VERSION: usize = 16;
        // SAFETY: a null name asks for this program, which stays loaded.
        let module = unsafe { GetModuleHandleW(None) }.unwrap();
        // SAFETY: names below 0x10000 are read as resource IDs, not as pointers.
        let found = unsafe {
            FindResourceW(
                Some(module),
                PCWSTR(std::ptr::without_provenance(1)),
                PCWSTR(std::ptr::without_provenance(RT_VERSION)),
            )
        };
        assert!(!found.is_invalid());
        // SAFETY: the resource was found in this module above.
        let size = unsafe { SizeofResource(Some(module), found) } as usize;
        // SAFETY: as above.
        let loaded = unsafe { LoadResource(Some(module), found) }.unwrap();
        // SAFETY: the resource was loaded above.
        let data = unsafe { LockResource(loaded) };
        assert!(!data.is_null());
        // SAFETY: the resource is `size` bytes long and stays mapped with the program.
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size) };
        let release = env!("CARGO_PKG_VERSION").split('-').next().unwrap();
        for (name, value) in [
            ("FileVersion", release),
            ("ProductName", NAME),
            ("ProductVersion", env!("CARGO_PKG_VERSION")),
        ] {
            for text in [name, value] {
                let text: Vec<u8> = format!("{text}\0")
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                assert!(bytes.windows(text.len()).any(|part| part == text));
            }
        }
    }

    #[test]
    fn the_substitute_layout_types_latin_letters() {
        for (key, letter) in [(0x41, 'A'), (0x48, 'H'), (0x51, 'Q'), (0x5A, 'Z')] {
            // SAFETY: a plain query of a layout; it changes no keyboard state.
            let mapped =
                unsafe { MapVirtualKeyExW(key, MAPVK_VK_TO_CHAR, Some(substitute_layout())) };
            assert_eq!(mapped, u32::from(letter));
        }
    }

    #[test]
    #[ignore = "reads the live registration: run with --ignored after register.ps1"]
    fn the_registered_profile_substitutes_the_us_layout() {
        let _com = Com::init().unwrap();
        // SAFETY: COM is initialized on this thread while _com lives.
        let profiles: ITfInputProcessorProfileSubstituteLayout = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
        }
        .unwrap();
        // SAFETY: the GUIDs outlive the call.
        let layout =
            unsafe { profiles.GetSubstituteKeyboardLayout(&CLSID, LANGID_MYANMAR, &PROFILE) }
                .unwrap();
        assert_eq!(layout, substitute_layout());
    }

    #[test]
    fn machine_strings_are_read_from_the_registry() {
        let key = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
        let root = machine_string(key, "SystemRoot").unwrap();
        assert!(root.eq_ignore_ascii_case(&std::env::var("SystemRoot").unwrap()));
        assert_eq!(machine_string(key, "Myanglish does not exist"), None);
        assert_eq!(machine_string("SOFTWARE\\Myanglish\\none", "x"), None);
    }

    #[test]
    fn registry_strings_are_nul_terminated_utf16() {
        assert_eq!(wide("Ab"), vec![0x41, 0x62, 0]);
        assert_eq!(
            clsid_key(),
            "Software\\Classes\\CLSID\\{DC8BBF17-9153-489E-BEB5-D41A24934781}"
        );
    }

    #[test]
    fn the_first_error_is_kept() {
        let mut result = Ok(());
        keep(&mut result, Ok(()));
        keep(&mut result, Err(Error::from_hresult(E_FAIL)));
        keep(&mut result, Err(Error::from_hresult(RPC_E_CHANGED_MODE)));
        keep(&mut result, Ok(()));
        assert_eq!(result.unwrap_err().code(), E_FAIL);
    }
}
