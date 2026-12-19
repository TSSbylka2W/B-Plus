pub const BASE: u64 = 0x1_4000_0000;
pub const SECTION_RVA: u32 = 0x1000;

const FILE_ALIGN: usize = 0x200;
const SECTION_ALIGN: usize = 0x1000;
const HEADERS: usize = 0x200;
const OPTIONAL_SIZE: u16 = 240;
const EXPORT_DIR: usize = 0;
const IMPORT_DIR: usize = 1;
const IAT_DIR: usize = 12;
const SECTION_CHARACTERISTICS: u32 = 0xE000_0060;

#[derive(Clone, Copy)]
pub struct Import {
    pub rva: u32,
    pub size: u32,
}

pub fn image(code: &[u8], entry_offset: usize, import: Import, iat: Import) -> Option<Vec<u8>> {
    build(code, entry_offset, import, iat, None, false)
}

pub fn dll_image(
    code: &[u8],
    entry_offset: usize,
    import: Import,
    iat: Import,
    export: Import,
) -> Option<Vec<u8>> {
    build(code, entry_offset, import, iat, Some(export), true)
}

fn build(
    code: &[u8],
    entry_offset: usize,
    import: Import,
    iat: Import,
    export: Option<Import>,
    dll: bool,
) -> Option<Vec<u8>> {
    let raw = align(code.len(), FILE_ALIGN)?;
    let section_rva = usize::try_from(SECTION_RVA).ok()?;
    let entry = u32::try_from(section_rva.checked_add(entry_offset)?).ok()?;
    let virtual_size = u32::try_from(code.len()).ok()?;
    let raw_size = u32::try_from(raw).ok()?;
    let size_of_image =
        u32::try_from(align(section_rva.checked_add(code.len())?, SECTION_ALIGN)?).ok()?;
    let mut file = Vec::with_capacity(HEADERS.checked_add(raw)?);
    dos(&mut file);
    coff(&mut file, dll);
    optional(
        &mut file,
        entry,
        raw_size,
        size_of_image,
        import,
        iat,
        export,
    );
    section(&mut file, virtual_size, raw_size);
    file.resize(HEADERS, 0);
    file.extend_from_slice(code);
    file.resize(HEADERS.checked_add(raw)?, 0);
    Some(file)
}

fn align(value: usize, to: usize) -> Option<usize> {
    value
        .checked_add(to.checked_sub(1)?)
        .map(|value| value & !(to - 1))
}

fn dos(file: &mut Vec<u8>) {
    file.extend_from_slice(b"MZ");
    file.resize(0x3C, 0);
    file.extend_from_slice(&0x40_u32.to_le_bytes());
    file.resize(0x40, 0);
}

fn coff(file: &mut Vec<u8>, dll: bool) {
    file.extend_from_slice(b"PE\0\0");
    file.extend_from_slice(&0x8664_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&OPTIONAL_SIZE.to_le_bytes());
    let characteristics: u16 = if dll { 0x2022 } else { 0x0022 };
    file.extend_from_slice(&characteristics.to_le_bytes());
}

fn optional(
    file: &mut Vec<u8>,
    entry: u32,
    raw_size: u32,
    size_of_image: u32,
    import: Import,
    iat: Import,
    export: Option<Import>,
) {
    file.extend_from_slice(&0x20B_u16.to_le_bytes());
    file.extend_from_slice(&[0, 0]);
    file.extend_from_slice(&raw_size.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&entry.to_le_bytes());
    file.extend_from_slice(&SECTION_RVA.to_le_bytes());
    file.extend_from_slice(&BASE.to_le_bytes());
    file.extend_from_slice(&0x1000_u32.to_le_bytes());
    file.extend_from_slice(&0x200_u32.to_le_bytes());
    file.extend_from_slice(&6_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&6_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&size_of_image.to_le_bytes());
    file.extend_from_slice(&u32::try_from(HEADERS).unwrap_or(0).to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&3_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&0x10_0000_u64.to_le_bytes());
    file.extend_from_slice(&0x1000_u64.to_le_bytes());
    file.extend_from_slice(&0x10_0000_u64.to_le_bytes());
    file.extend_from_slice(&0x1000_u64.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&16_u32.to_le_bytes());
    for index in 0..16 {
        if index == EXPORT_DIR {
            if let Some(value) = export {
                file.extend_from_slice(&value.rva.to_le_bytes());
                file.extend_from_slice(&value.size.to_le_bytes());
            } else {
                file.extend_from_slice(&[0; 8]);
            }
        } else if index == IMPORT_DIR {
            file.extend_from_slice(&import.rva.to_le_bytes());
            file.extend_from_slice(&import.size.to_le_bytes());
        } else if index == IAT_DIR {
            file.extend_from_slice(&iat.rva.to_le_bytes());
            file.extend_from_slice(&iat.size.to_le_bytes());
        } else {
            file.extend_from_slice(&[0; 8]);
        }
    }
}

fn section(file: &mut Vec<u8>, virtual_size: u32, raw_size: u32) {
    file.extend_from_slice(b".text\0\0\0");
    file.extend_from_slice(&virtual_size.to_le_bytes());
    file.extend_from_slice(&SECTION_RVA.to_le_bytes());
    file.extend_from_slice(&raw_size.to_le_bytes());
    file.extend_from_slice(&u32::try_from(HEADERS).unwrap_or(0).to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&SECTION_CHARACTERISTICS.to_le_bytes());
}
