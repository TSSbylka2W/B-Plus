const GROUPS: i64 = 131_072;
const GROUP_SIZE: i64 = 16;
const GROUP_MASK: i64 = 131_071;
const CTRL_WORDS: i64 = (2_097_152 / 8) as i64;
const TABLE_WORDS: i64 = (8_388_608 / 8) as i64;
const ARENA_WORDS: i64 = CTRL_WORDS + TABLE_WORDS;
const SLOT_MASK: i64 = 2_097_151;
const WORD_INDEX_MASK: i64 = 1_048_575;
const PACK_SHIFT: i64 = 16;
const GROUP_MASK_BITS: i64 = 65_535;

fn read_ctrl(arena: &[i64], offset: i64) -> i64 {
    let index = (offset >> 3) as usize;
    let shift = (offset & 7) * 8;
    (arena[index] >> shift) & 255
}

fn write_ctrl(arena: &mut [i64], offset: i64, value: i64) {
    let index = (offset >> 3) as usize;
    let shift = (offset & 7) * 8;
    let mask = !(255_i64 << shift);
    arena[index] = (arena[index] & mask) | ((value & 255) << shift);
}

fn table_word(arena: &[i64], slot: i64) -> i64 {
    arena[(CTRL_WORDS + ((slot >> 1) & WORD_INDEX_MASK)) as usize]
}

fn set_table_word(arena: &mut [i64], slot: i64, value: i64) {
    arena[(CTRL_WORDS + ((slot >> 1) & WORD_INDEX_MASK)) as usize] = value;
}

fn hash_key(key: i64) -> i64 {
    let mut x = (key.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)) & 0xffff_ffff;
    x = ((x ^ ((x >> 16) & 0xffff_ffff)).wrapping_mul(1_103_515_245)) & 0xffff_ffff;
    x = ((x ^ ((x >> 15) & 0xffff_ffff)).wrapping_mul(12_345)) & 0xffff_ffff;
    (x ^ ((x >> 13) & 0xffff_ffff)) & 0xffff_ffff
}

fn value_for_key(key: i64) -> i64 {
    if key >= 1 && key <= 1_000_000 {
        return ((key - 1) * 37 + 11) & 65_535;
    }
    if key >= 1_000_001 {
        return ((key - 1_000_001) * 53 + 3) & 65_535;
    }
    0
}

fn first_bit(mask: i64) -> i64 {
    let mut bit = 0_i64;
    while bit < 16 {
        if ((mask >> bit) & 1) != 0 {
            return bit;
        }
        bit += 1;
    }
    0
}

fn scan_group(arena: &[i64], group_offset: i64, ctrl_byte: i64) -> i64 {
    let mut match_mask: i64 = 0;
    let mut empty_mask: i64 = 0;
    let mut k = 0_i64;
    while k < GROUP_SIZE {
        let ctrl_offset = (group_offset + k) & 2_097_151;
        let ctrl = read_ctrl(arena, ctrl_offset);
        if ctrl == ctrl_byte {
            match_mask |= 1 << k;
        }
        if ctrl == 0 {
            empty_mask |= 1 << k;
        }
        k += 1;
    }
    let packed = ((empty_mask & 0xffff_ffff) << PACK_SHIFT)
        & ((GROUP_MASK_BITS & 0xffff_ffff) << PACK_SHIFT);
    match_mask | packed
}

fn extract_key(word: i64, slot: i64) -> i64 {
    if (slot & 1) == 0 {
        word & 0xffff_ffff
    } else {
        (word >> 32) & 0xffff_ffff
    }
}

fn merge_key(word: i64, slot: i64, key: i64) -> i64 {
    if (slot & 1) == 0 {
        (word & -4_294_967_296_i64) | (key & 0xffff_ffff)
    } else {
        (word & 0xffff_ffff) | ((key & 0xffff_ffff) << 32)
    }
}

fn map_insert(arena: &mut [i64], key: i64) -> i64 {
    let h = hash_key(key);
    let ctrl_byte = ((h >> 20) & 127) | 128;
    let mut group = h & GROUP_MASK;
    let mut probes = 0_i64;
    while probes < GROUPS {
        let group_offset = (group & GROUP_MASK) * GROUP_SIZE;
        let masks = scan_group(arena, group_offset, ctrl_byte);
        let match_mask = masks & GROUP_MASK_BITS;
        let empty_mask = (masks >> PACK_SHIFT) & GROUP_MASK_BITS;
        let mut match_bits = match_mask;
        while match_bits != 0 {
            let slot = (group_offset + first_bit(match_bits)) & SLOT_MASK;
            let word = table_word(arena, slot);
            if extract_key(word, slot) == key {
                return 1;
            }
            match_bits &= match_bits - 1;
        }
        if empty_mask != 0 {
            let slot = (group_offset + first_bit(empty_mask)) & SLOT_MASK;
            write_ctrl(arena, slot, ctrl_byte);
            let old_word = table_word(arena, slot);
            let new_word = merge_key(old_word, slot, key);
            set_table_word(arena, slot, new_word);
            return 1;
        }
        group = (group + 1) & GROUP_MASK;
        probes += 1;
    }
    0
}

fn map_lookup(arena: &[i64], key: i64) -> i64 {
    let h = hash_key(key);
    let ctrl_byte = ((h >> 20) & 127) | 128;
    let mut group = h & GROUP_MASK;
    let mut probes = 0_i64;
    while probes < GROUPS {
        let group_offset = (group & GROUP_MASK) * GROUP_SIZE;
        let masks = scan_group(arena, group_offset, ctrl_byte);
        let match_mask = masks & GROUP_MASK_BITS;
        let empty_mask = (masks >> PACK_SHIFT) & GROUP_MASK_BITS;
        let mut match_bits = match_mask;
        while match_bits != 0 {
            let slot = (group_offset + first_bit(match_bits)) & SLOT_MASK;
            let word = table_word(arena, slot);
            if extract_key(word, slot) == key {
                return value_for_key(key);
            }
            match_bits &= match_bits - 1;
        }
        if empty_mask != 0 {
            return 0;
        }
        group = (group + 1) & GROUP_MASK;
        probes += 1;
    }
    0
}

fn map_remove(arena: &mut [i64], key: i64) -> i64 {
    let h = hash_key(key);
    let ctrl_byte = ((h >> 20) & 127) | 128;
    let mut group = h & GROUP_MASK;
    let mut probes = 0_i64;
    while probes < GROUPS {
        let group_offset = (group & GROUP_MASK) * GROUP_SIZE;
        let masks = scan_group(arena, group_offset, ctrl_byte);
        let match_mask = masks & GROUP_MASK_BITS;
        let empty_mask = (masks >> PACK_SHIFT) & GROUP_MASK_BITS;
        let mut match_bits = match_mask;
        while match_bits != 0 {
            let slot = (group_offset + first_bit(match_bits)) & SLOT_MASK;
            let word = table_word(arena, slot);
            if extract_key(word, slot) == key {
                write_ctrl(arena, slot, 1);
                return 1;
            }
            match_bits &= match_bits - 1;
        }
        if empty_mask != 0 {
            return 0;
        }
        group = (group + 1) & GROUP_MASK;
        probes += 1;
    }
    0
}

fn main() {
    let mut arena: Vec<i64> = vec![0; ARENA_WORDS as usize];
    let mut inserted: i64 = 0;
    let mut i: i64 = 0;
    while i < 1_000_000 {
        inserted += map_insert(&mut arena, i + 1);
        i += 1;
    }
    let mut sum1: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        let key = i + 1;
        let found = map_lookup(&arena, key);
        sum1 = (sum1 * 131 + found * (key & 255) + 7) & 0xffff_ffff;
        i += 1;
    }
    let mut removed: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        if i - (i / 3) * 3 == 0 {
            removed += map_remove(&mut arena, i + 1);
        }
        i += 1;
    }
    let mut sum2: i64 = 0;
    i = 0;
    while i < 1_000_000 {
        let key = i + 1;
        let found = map_lookup(&arena, key);
        sum2 = (sum2 * 131 + found + key) & 0xffff_ffff;
        i += 1;
    }
    let mut extra_inserted: i64 = 0;
    i = 0;
    while i < 200_000 {
        extra_inserted += map_insert(&mut arena, i + 1_000_001);
        i += 1;
    }
    let mut sum3: i64 = 0;
    i = 0;
    while i < 200_000 {
        let key = i + 1_000_001;
        let found = map_lookup(&arena, key);
        sum3 = (sum3 * 131 + found + (key & 255)) & 0xffff_ffff;
        i += 1;
    }
    let checksum =
        (inserted * 7 + removed * 13 + extra_inserted * 17 + sum1 + sum2 + sum3) & 0xffff_ffff;
    println!("{}", checksum);
}
