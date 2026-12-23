use std::error::Error;
use std::path::Path;

const ICON: &str = "myanglish.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const ICON_ID: u16 = 1;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
        let res = Path::new(&std::env::var("OUT_DIR")?).join("icon.res");
        let icon = std::fs::read(ICON)?;
        std::fs::write(
            &res,
            icon_resource(&icon).ok_or("myanglish.ico is not valid")?,
        )?;
        // Not only for the DLL: a test looks for the icon in the test program.
        println!("cargo:rustc-link-arg={}", res.display());
    }
    Ok(())
}

/// The .ico file as a compiled resource file (.res), which the MSVC linker reads directly. The
/// pictures become RT_ICON 1, 2, ... and their list RT_GROUP_ICON 1, the first icon of the DLL.
fn icon_resource(ico: &[u8]) -> Option<Vec<u8>> {
    let (header, entries) = ico.split_at_checked(6)?;
    let count = u16::from_le_bytes([header[4], header[5]]);
    if header[..4] != [0, 0, 1, 0] || count == 0 {
        return None;
    }
    let mut res = Vec::new();
    push(&mut res, 0, 0, &[])?;
    let mut group = header.to_vec();
    for id in 1..=count {
        let entry = entries.get(usize::from(id - 1) * 16..)?.get(..16)?;
        let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let start = u32::from_le_bytes(entry[12..].try_into().ok()?) as usize;
        push(&mut res, RT_ICON, id, ico.get(start..)?.get(..size)?)?;
        // The same entry, but with the picture's ID in place of its position in the file.
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    push(&mut res, RT_GROUP_ICON, ICON_ID, &group)?;
    Some(res)
}

fn push(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) -> Option<()> {
    res.extend(u32::try_from(data.len()).ok()?.to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for number in [kind, id] {
        res.extend([0xFF, 0xFF]);
        res.extend(number.to_le_bytes());
    }
    // Data version, memory flags, language (neutral), version and characteristics: all 0.
    res.extend([0; 16]);
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
    Some(())
}
