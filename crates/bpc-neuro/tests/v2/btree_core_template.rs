pub const REFERENCE_BTREE_CORE: &str = r"pub fn __FN__(buf: &mut [u8], ops: &[u64]) -> u64 {
    if buf.len() < 40 {
        return 0;
    }
    wu32(buf, 0, 0);
    wu32(buf, 4, 0);
    let mut hash = 0xcbf29ce484222325u64;
    let mut index = 0usize;
    while index < ops.len() {
        let op = match ops.get(index) {
            Some(value) => *value,
            None => break,
        };
        let tag = (op >> 62) as u32;
        let key = ((op >> 31) & 0x7fff_ffff) as u32;
        let val = (op & 0x7fff_ffff) as u32;
        if tag == 0 {
            insert(buf, key, val);
        } else if tag == 1 {
            delete(buf, key);
        } else if tag == 2 {
            let root_idx = root(buf);
            scan_rec(buf, root_idx, key, val, &mut hash);
        }
        index += 1;
    }
    hash
}

const NODE_SIZE: usize = 32;
const MAX_KEYS: usize = 3;

fn rb(buf: &[u8], off: usize) -> u8 {
    buf.get(off).copied().unwrap_or(0)
}

fn wb(buf: &mut [u8], off: usize, value: u8) {
    if let Some(cell) = buf.get_mut(off) {
        *cell = value;
    }
}

fn ru32(buf: &[u8], off: usize) -> u32 {
    let mut value = 0u32;
    let mut i = 0usize;
    while i < 4 {
        let byte = rb(buf, off.wrapping_add(i));
        value |= (u32::from(byte)) << (i * 8);
        i += 1;
    }
    value
}

fn wu32(buf: &mut [u8], off: usize, value: u32) {
    let mut i = 0usize;
    while i < 4 {
        wb(buf, off.wrapping_add(i), (value >> (i * 8)) as u8);
        i += 1;
    }
}

fn node_off(idx: usize) -> usize {
    let base = match idx.checked_sub(1) {
        Some(v) => v,
        None => return 0,
    };
    match base.checked_mul(NODE_SIZE) {
        Some(v) => v.saturating_add(8),
        None => 0,
    }
}

fn root(buf: &[u8]) -> usize {
    ru32(buf, 0) as usize
}

fn set_root(buf: &mut [u8], idx: usize) {
    wu32(buf, 0, idx as u32);
}

fn used_nodes(buf: &[u8]) -> usize {
    ru32(buf, 4) as usize
}

fn set_used(buf: &mut [u8], count: usize) {
    wu32(buf, 4, count as u32);
}

fn is_leaf(buf: &[u8], idx: usize) -> bool {
    rb(buf, node_off(idx)) == 1
}

fn node_count(buf: &[u8], idx: usize) -> usize {
    rb(buf, node_off(idx).wrapping_add(1)) as usize
}

fn set_node_count(buf: &mut [u8], idx: usize, count: usize) {
    wb(buf, node_off(idx).wrapping_add(1), count as u8);
}

fn key_at(buf: &[u8], idx: usize, slot: usize) -> u32 {
    ru32(buf, node_off(idx).wrapping_add(4).wrapping_add(slot * 4))
}

fn set_key_at(buf: &mut [u8], idx: usize, slot: usize, key: u32) {
    wu32(buf, node_off(idx).wrapping_add(4).wrapping_add(slot * 4), key);
}

fn val_at(buf: &[u8], idx: usize, slot: usize) -> u32 {
    ru32(buf, node_off(idx).wrapping_add(16).wrapping_add(slot * 4))
}

fn set_val_at(buf: &mut [u8], idx: usize, slot: usize, val: u32) {
    wu32(buf, node_off(idx).wrapping_add(16).wrapping_add(slot * 4), val);
}

fn child_at(buf: &[u8], idx: usize, slot: usize) -> usize {
    rb(buf, node_off(idx).wrapping_add(16).wrapping_add(slot)) as usize
}

fn set_child_at(buf: &mut [u8], idx: usize, slot: usize, child: usize) {
    wb(buf, node_off(idx).wrapping_add(16).wrapping_add(slot), child as u8);
}

fn alloc_node(buf: &mut [u8], leaf: bool) -> Option<usize> {
    let next = used_nodes(buf).checked_add(1)?;
    if next > 255 {
        return None;
    }
    let off = node_off(next);
    let end = off.checked_add(NODE_SIZE)?;
    if off < 8 || end > buf.len() {
        return None;
    }
    set_used(buf, next);
    wb(buf, off, if leaf { 1 } else { 0 });
    wb(buf, off.wrapping_add(1), 0);
    Some(next)
}

fn leaf_find(buf: &[u8], idx: usize, key: u32) -> (bool, usize) {
    let count = node_count(buf, idx);
    let mut pos = 0usize;
    while pos < count && key_at(buf, idx, pos) < key {
        pos += 1;
    }
    let found = pos < count && key_at(buf, idx, pos) == key;
    (found, pos)
}

fn mix(hash: &mut u64, value: u32) {
    *hash = (*hash ^ u64::from(value)).wrapping_mul(0x100000001b3);
}

fn scan_rec(buf: &[u8], idx: usize, lo: u32, hi: u32, hash: &mut u64) {
    if idx == 0 {
        return;
    }
    let count = node_count(buf, idx);
    if is_leaf(buf, idx) {
        let mut i = 0usize;
        while i < count {
            let key = key_at(buf, idx, i);
            if key >= lo && key <= hi {
                mix(hash, key);
                mix(hash, val_at(buf, idx, i));
            }
            i += 1;
        }
    } else {
        let mut i = 0usize;
        while i <= count {
            scan_rec(buf, child_at(buf, idx, i), lo, hi, hash);
            i += 1;
        }
    }
}

enum Ins {
    Done,
    Split(u32, usize),
    Full,
}

fn slot_get(values: &[u32], index: usize) -> u32 {
    values.get(index).copied().unwrap_or(0)
}

fn slot_set(values: &mut [u32], index: usize, value: u32) {
    if let Some(cell) = values.get_mut(index) {
        *cell = value;
    }
}
";
