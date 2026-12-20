pub const BASE: u64 = 0x40_0000;
pub const CODE_OFFSET: usize = 0x100;
const PAGE: u64 = 0x1000;
const HEADER: usize = 64;
const PHDR: usize = 56;

const IDENT: [u8; 16] = [0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];

pub fn image(code: &[u8], entry_offset: usize) -> Option<Vec<u8>> {
    image_at(code, entry_offset, BASE)
}

pub fn image_at(code: &[u8], entry_offset: usize, base: u64) -> Option<Vec<u8>> {
    if !base.is_multiple_of(PAGE) {
        return None;
    }
    let entry = base
        .checked_add(u64::try_from(CODE_OFFSET).ok()?)?
        .checked_add(u64::try_from(entry_offset).ok()?)?;
    let total = CODE_OFFSET.checked_add(code.len())?;
    let size = u64::try_from(total).ok()?;
    let mut file = Vec::with_capacity(total);
    write_header(&mut file, entry, size, base);
    file.resize(CODE_OFFSET, 0);
    file.extend_from_slice(code);
    Some(file)
}

fn write_header(out: &mut Vec<u8>, entry: u64, size: u64, base: u64) {
    out.extend_from_slice(&IDENT);
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&62_u16.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&entry.to_le_bytes());
    out.extend_from_slice(&u64::try_from(HEADER).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&0_u64.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&u16::try_from(HEADER).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&u16::try_from(PHDR).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&7_u32.to_le_bytes());
    out.extend_from_slice(&0_u64.to_le_bytes());
    out.extend_from_slice(&base.to_le_bytes());
    out.extend_from_slice(&base.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&PAGE.to_le_bytes());
}
