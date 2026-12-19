use windows::Win32::UI::TextServices::{
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
};
use windows_core::GUID;

pub const CLSID: GUID = GUID::from_u128(0xdc8bbf17_9153_489e_beb5_d41a24934781);
pub const PROFILE: GUID = GUID::from_u128(0x25e17d4e_c0f5_4ad7_b3b2_5c72fc434d8d);
pub const INPUT_ATTRIBUTE: GUID = GUID::from_u128(0x8ac5cf1a_3c96_474c_9d73_6c4fb09e4359);
pub const CONVERTED_ATTRIBUTE: GUID = GUID::from_u128(0xd4dd6f47_9a5d_4547_8ae6_1522131bf994);
pub const LANGID_MYANMAR: u16 = 0x0455;
pub const US_LAYOUT: usize = 0x0409_0409;
pub const NAME: &str = "Myanglish";

pub const CATEGORIES: [GUID; 5] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
];

pub fn braced(guid: &GUID) -> String {
    format!("{{{guid:?}}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids_are_written_in_registry_form() {
        assert_eq!(braced(&CLSID), "{DC8BBF17-9153-489E-BEB5-D41A24934781}");
        assert_eq!(braced(&PROFILE), "{25E17D4E-C0F5-4AD7-B3B2-5C72FC434D8D}");
    }

    #[test]
    fn the_scripts_and_docs_use_the_same_clsid() {
        let clsid = braced(&CLSID);
        for (name, text) in [
            ("register.ps1", include_str!("../../tools/win/register.ps1")),
            (
                "unregister.ps1",
                include_str!("../../tools/win/unregister.ps1"),
            ),
            ("windows-dev.md", include_str!("../../docs/windows-dev.md")),
        ] {
            assert!(text.contains(&clsid), "{name} does not name {clsid}");
        }
    }
}
