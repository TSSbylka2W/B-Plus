const GROUPS: i64 = 131_072;
const CAPACITY: i64 = 2_097_152;

fn scan_group(ctrl: &[u8], group: i64, byte: u8) -> u32 {
    let offset = (group * 16) as usize;
    let mut mask: u32 = 0;
    let mut k: usize = 0;
    while k < 16 {
        if ctrl[offset + k] == byte {
            mask |= 1_u32 << k;
        }
        k += 1;
    }
    mask
}

fn hash_key(key: i64) -> i64 {
    let mut x: i64 = (key.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)) & 0xffff_ffff;
    x = (x ^ (x >> 16)).wrapping_mul(1_103_515_245) & 0xffff_ffff;
    x = (x ^ (x >> 15)).wrapping_mul(12_345) & 0xffff_ffff;
    (x ^ (x >> 13)) & 0xffff_ffff
}

fn first_bit(mask: u32) -> i64 {
    let mut bit: i64 = 0;
    while bit < 16 {
        if ((mask >> bit) & 1) != 0 {
            return bit;
        }
        bit += 1;
    }
    0
}

fn map_insert(ctrl: &mut [u8], table: &mut [i64], key: i64, value: i64) -> bool {
    let h = hash_key(key);
    let ctrl_byte = (((h >> 20) & 127) | 128) as u8;
    let mut group = h & (GROUPS - 1);
    let mut probes: i64 = 0;
    while probes < GROUPS {
        let offset = group * 16;
        let mut m = scan_group(ctrl, group, ctrl_byte);
        while m != 0 {
            let slot = offset + first_bit(m);
            let packed = table[slot as usize];
            if (packed >> 20) == key {
                table[slot as usize] = (key << 20) | value;
                return true;
            }
            m &= m - 1;
        }
        let empty = scan_group(ctrl, group, 0);
        if empty != 0 {
            let slot = offset + first_bit(empty);
            ctrl[slot as usize] = ctrl_byte;
            table[slot as usize] = (key << 20) | value;
            return true;
        }
        group = (group + 1) & (GROUPS - 1);
        probes += 1;
    }
    false
}

fn map_lookup(ctrl: &[u8], table: &[i64], key: i64) -> i64 {
    let h = hash_key(key);
    let ctrl_byte = (((h >> 20) & 127) | 128) as u8;
    let mut group = h & (GROUPS - 1);
    let mut probes: i64 = 0;
    while probes < GROUPS {
        let offset = group * 16;
        let mut m = scan_group(ctrl, group, ctrl_byte);
        while m != 0 {
            let slot = offset + first_bit(m);
            let packed = table[slot as usize];
            if (packed >> 20) == key {
                return packed & 65_535;
            }
            m &= m - 1;
        }
        if scan_group(ctrl, group, 0) != 0 {
            return 0;
        }
        group = (group + 1) & (GROUPS - 1);
        probes += 1;
    }
    0
}

fn map_remove(ctrl: &mut [u8], table: &[i64], key: i64) -> bool {
    let h = hash_key(key);
    let ctrl_byte = (((h >> 20) & 127) | 128) as u8;
    let mut group = h & (GROUPS - 1);
    let mut probes: i64 = 0;
    while probes < GROUPS {
        let offset = group * 16;
        let mut m = scan_group(ctrl, group, ctrl_byte);
        while m != 0 {
            let slot = offset + first_bit(m);
            let packed = table[slot as usize];
            if (packed >> 20) == key {
                ctrl[slot as usize] = 1;
                return true;
            }
            m &= m - 1;
        }
        if scan_group(ctrl, group, 0) != 0 {
            return false;
        }
        group = (group + 1) & (GROUPS - 1);
        probes += 1;
    }
    false
}

fn main() {
    let mut ctrl = vec![0_u8; CAPACITY as usize];
    let mut table = vec![0_i64; CAPACITY as usize];
    let mut inserted: i64 = 0;
    let mut i: i64 = 0;
    while i < 1_000_000 {
        let key = i + 1;
        let value = (i * 37 + 11) & 65_535;
        if map_insert(&mut ctrl, &mut table, key, value) {
            inserted += 1;
        }
        i += 1;
    }
    let mut sum1: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        let key = i + 1;
        let found = map_lookup(&ctrl, &table, key);
        sum1 = sum1
            .wrapping_mul(131)
            .wrapping_add(found * (key & 255))
            .wrapping_add(7)
            & 0xffff_ffff;
        i += 1;
    }
    let mut removed: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        if i - (i / 3) * 3 == 0 && map_remove(&mut ctrl, &table, i + 1) {
            removed += 1;
        }
        i += 1;
    }
    let mut sum2: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        let key = i + 1;
        let found = map_lookup(&ctrl, &table, key);
        sum2 = sum2
            .wrapping_mul(131)
            .wrapping_add(found)
            .wrapping_add(key)
            & 0xffff_ffff;
        i += 1;
    }
    let mut extra_inserted: i64 = 0;
    i = 0;
    while i < 200_000 {
        let key = i + 1_000_001;
        let value = (i * 53 + 3) & 65_535;
        if map_insert(&mut ctrl, &mut table, key, value) {
            extra_inserted += 1;
        }
        i += 1;
    }
    let mut sum3: i64 = 0;
    i = 0;
    while i < 200_000 {
        let key = i + 1_000_001;
        let found = map_lookup(&ctrl, &table, key);
        sum3 = sum3
            .wrapping_mul(131)
            .wrapping_add(found)
            .wrapping_add(key & 255)
            & 0xffff_ffff;
        i += 1;
    }
    let checksum = (inserted * 7 + removed * 13 + extra_inserted * 17 + sum1 + sum2 + sum3) & 0xffff_ffff;
    println!("{}", checksum);
}
