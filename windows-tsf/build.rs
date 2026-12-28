use std::error::Error;
use std::path::Path;

const ICON: &str = "myanglish.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const ICON_ID: u16 = 1;
const VERSION_ID: u16 = 1;
const PRODUCT: &str = "Myanglish";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
        let res = Path::new(&std::env::var("OUT_DIR")?).join("myanglish.res");
        let icon = std::fs::read(ICON)?;
        let mut data = icon_resource(&icon).ok_or("myanglish.ico is not valid")?;
        let version =
            version_info(&std::env::var("CARGO_PKG_VERSION")?).ok_or("the version is not valid")?;
        push(&mut data, RT_VERSION, VERSION_ID, &version).ok_or("the version is too long")?;
        std::fs::write(&res, data)?;
        // Not only for the DLL: tests look for the icon and the version in the test program.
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

/// A VS_VERSIONINFO block with the product name and version, the same as in the installer.
fn version_info(version: &str) -> Option<Vec<u8>> {
    let release = version.split('-').next()?;
    let mut numbers = release.split('.');
    let mut number = || numbers.next()?.parse::<u16>().ok().map(u32::from);
    let high = number()? << 16 | number()?;
    let low = number()? << 16;
    // VS_FIXEDFILEINFO: signature, structure version, file version, product version, flags mask,
    // flags, system (Windows NT), type (DLL), subtype and date.
    let fixed: Vec<u8> = [
        0xFEEF_04BD,
        0x1_0000,
        high,
        low,
        high,
        low,
        0x3F,
        0,
        0x4_0004,
        2,
        0,
        0,
        0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    // Without a FileVersion text, .NET shows the other texts as empty.
    let strings = [
        text_block("FileVersion", release)?,
        text_block("ProductName", PRODUCT)?,
        text_block("ProductVersion", version)?,
    ];
    // US English, Unicode: as text for the strings and as two numbers for the translation.
    let table = block("040904B0", 1, 0, &[], &strings)?;
    let translation = block("Translation", 0, 4, &[0x09, 0x04, 0xB0, 0x04], &[])?;
    let children = [
        block("StringFileInfo", 1, 0, &[], &[table])?,
        block("VarFileInfo", 1, 0, &[], &[translation])?,
    ];
    let size = u16::try_from(fixed.len()).ok()?;
    block("VS_VERSION_INFO", 0, size, &fixed, &children)
}

fn text_block(key: &str, text: &str) -> Option<Vec<u8>> {
    let value = wide(text);
    // The size of a text is in characters, not bytes.
    let size = u16::try_from(value.len() / 2).ok()?;
    block(key, 1, size, &value, &[])
}

fn block(key: &str, kind: u16, size: u16, value: &[u8], children: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut block = vec![0; 2];
    block.extend(size.to_le_bytes());
    block.extend(kind.to_le_bytes());
    block.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        if !part.is_empty() {
            block.resize(block.len().next_multiple_of(4), 0);
            block.extend(part);
        }
    }
    let length = u16::try_from(block.len()).ok()?;
    block[..2].copy_from_slice(&length.to_le_bytes());
    Some(block)
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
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
