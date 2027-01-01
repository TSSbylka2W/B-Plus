use std::fmt::Write as _;

pub(super) struct ArchBody {
    pub bplus_decls: String,
    pub bplus_work: String,
    pub rust_decls: String,
    pub rust_work: String,
    pub est_ops: i64,
}

const REDUCE_COUNTS: [i64; 4] = [16, 64, 256, 1024];
const CHECK_ITEMS: [usize; 4] = [16, 32, 48, 64];
const FIELD_ITEMS: [usize; 4] = [8, 16, 24, 32];
const MATRIX_SIDES: [usize; 4] = [4, 6, 8, 10];
const REDUCE_OPS: [&str; 2] = ["+", "^"];

fn pick<T: Copy + Default>(values: &[T], index: usize) -> T {
    values
        .get(index)
        .copied()
        .or_else(|| values.last().copied())
        .unwrap_or_default()
}

fn join_values(values: &[i64]) -> String {
    let mut out = String::new();
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{value}");
    }
    out
}

fn range_values(count: usize, stride: i64, base: i64) -> Vec<i64> {
    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        let offset = i64::try_from(index).unwrap_or(0);
        values.push(base.saturating_add(offset.saturating_mul(stride)));
    }
    values
}

pub(super) fn reduce(difficulty: usize, bits: u64) -> ArchBody {
    let count = pick(&REDUCE_COUNTS, difficulty);
    let op = pick(&REDUCE_OPS, usize::try_from(bits % 2).unwrap_or(0));
    let mut bplus_decls = String::new();
    let _ = writeln!(bplus_decls, "const SYNTH_COUNT: i64 = {count}");
    let bplus_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    var acc: i64 = left\n    for i in 0..SYNTH_COUNT {{\n        acc = acc {op} (i * right)\n    }}\n    return acc\n}}\n"
    );
    let mut rust_decls = String::new();
    let _ = writeln!(rust_decls, "const SYNTH_COUNT: i64 = {count};");
    let update = if op == "^" {
        "acc ^= i.wrapping_mul(right);".to_owned()
    } else {
        "acc = acc.wrapping_add(i.wrapping_mul(right));".to_owned()
    };
    let rust_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let mut acc: i64 = left;\n    let mut i: i64 = 0;\n    while i < SYNTH_COUNT {{\n        {update}\n        i += 1;\n    }}\n    acc\n}}\n"
    );
    ArchBody {
        bplus_decls,
        bplus_work,
        rust_decls,
        rust_work,
        est_ops: count.saturating_mul(2),
    }
}

pub(super) fn check(difficulty: usize, bits: u64) -> ArchBody {
    let items = pick(&CHECK_ITEMS, difficulty);
    let items_i64 = i64::try_from(items).unwrap_or(16);
    let low = (items_i64 / 3).max(1);
    let high = (items_i64 * 2 / 3).max(low + 1);
    let stride = 1_i64 + i64::try_from(bits % 2).unwrap_or(0);
    let payload = range_values(items, stride, 1);
    let joined = join_values(&payload);
    let mut bplus_decls = String::new();
    let _ = writeln!(bplus_decls, "const SYNTH_ITEMS: i64 = {items_i64}");
    let _ = writeln!(bplus_decls, "const SYNTH_LOW: i64 = {low}");
    let _ = writeln!(bplus_decls, "const SYNTH_HIGH: i64 = {high}");
    let bplus_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let payload: [{items}]u8 = [{joined}]\n    var acc: i64 = left\n    for i in 0..SYNTH_ITEMS {{\n        let symbol: i64 = payload[i] as i64\n        if symbol < SYNTH_LOW {{\n            acc = acc + symbol\n        }}\n        if symbol > SYNTH_HIGH {{\n            acc = acc ^ symbol\n        }}\n    }}\n    return acc + right\n}}\n"
    );
    let mut rust_decls = String::new();
    let _ = writeln!(rust_decls, "const SYNTH_ITEMS: i64 = {items_i64};");
    let _ = writeln!(rust_decls, "const SYNTH_LOW: i64 = {low};");
    let _ = writeln!(rust_decls, "const SYNTH_HIGH: i64 = {high};");
    let rust_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let payload: [u8; {items}] = [{joined}];\n    let mut acc: i64 = left;\n    let mut i: i64 = 0;\n    while i < SYNTH_ITEMS {{\n        let symbol: i64 = i64::from(payload[usize::try_from(i).unwrap_or(0)]);\n        if symbol < SYNTH_LOW {{\n            acc = acc.wrapping_add(symbol);\n        }}\n        if symbol > SYNTH_HIGH {{\n            acc ^= symbol;\n        }}\n        i += 1;\n    }}\n    acc.wrapping_add(right)\n}}\n"
    );
    ArchBody {
        bplus_decls,
        bplus_work,
        rust_decls,
        rust_work,
        est_ops: items_i64.saturating_mul(3),
    }
}

pub(super) fn field(difficulty: usize, bits: u64) -> ArchBody {
    let fields = pick(&FIELD_ITEMS, difficulty);
    let fields_i64 = i64::try_from(fields).unwrap_or(8);
    let stride = 1111_i64 + i64::try_from(bits % 3).unwrap_or(0) * 1000;
    let packed = range_values(fields, stride, 12_345);
    let joined = join_values(&packed);
    let mut bplus_decls = String::new();
    let _ = writeln!(bplus_decls, "const SYNTH_FIELDS: i64 = {fields_i64}");
    let _ = writeln!(bplus_decls, "const SYNTH_FIELD_SHIFT: i64 = 3");
    let _ = writeln!(bplus_decls, "const SYNTH_FLAG_SHIFT: i64 = 15");
    let _ = writeln!(bplus_decls, "const SYNTH_FIELD_MASK: i64 = 255");
    let _ = writeln!(bplus_decls, "const SYNTH_FLAG_BIT: i64 = 1");
    let bplus_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let packed_fields: [{fields}]i64 = [{joined}]\n    var acc: i64 = left\n    for i in 0..SYNTH_FIELDS {{\n        let field: i64 = (packed_fields[i] >> SYNTH_FIELD_SHIFT) & SYNTH_FIELD_MASK\n        let flag: i64 = (packed_fields[i] >> SYNTH_FLAG_SHIFT) & SYNTH_FLAG_BIT\n        if flag == SYNTH_FLAG_BIT {{\n            acc = acc + field\n        }}\n    }}\n    return acc + right\n}}\n"
    );
    let mut rust_decls = String::new();
    let _ = writeln!(rust_decls, "const SYNTH_FIELDS: i64 = {fields_i64};");
    let _ = writeln!(rust_decls, "const SYNTH_FIELD_SHIFT: i64 = 3;");
    let _ = writeln!(rust_decls, "const SYNTH_FLAG_SHIFT: i64 = 15;");
    let _ = writeln!(rust_decls, "const SYNTH_FIELD_MASK: i64 = 255;");
    let _ = writeln!(rust_decls, "const SYNTH_FLAG_BIT: i64 = 1;");
    let rust_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let packed_fields: [i64; {fields}] = [{joined}];\n    let mut acc: i64 = left;\n    let mut i: i64 = 0;\n    while i < SYNTH_FIELDS {{\n        let packed: i64 = packed_fields[usize::try_from(i).unwrap_or(0)];\n        let field: i64 = (packed >> SYNTH_FIELD_SHIFT) & SYNTH_FIELD_MASK;\n        let flag: i64 = (packed >> SYNTH_FLAG_SHIFT) & SYNTH_FLAG_BIT;\n        if flag == SYNTH_FLAG_BIT {{\n            acc = acc.wrapping_add(field);\n        }}\n        i += 1;\n    }}\n    acc.wrapping_add(right)\n}}\n"
    );
    ArchBody {
        bplus_decls,
        bplus_work,
        rust_decls,
        rust_work,
        est_ops: fields_i64.saturating_mul(4),
    }
}

pub(super) fn matrix(difficulty: usize, bits: u64) -> ArchBody {
    let side = pick(&MATRIX_SIDES, difficulty);
    let side_i64 = i64::try_from(side).unwrap_or(4);
    let cells = side.saturating_mul(side);
    let offset = i64::try_from(bits % 3).unwrap_or(0);
    let mut values = Vec::with_capacity(cells);
    for index in 0..cells {
        let row = index / side.max(1);
        let col = index % side.max(1);
        let value = i64::try_from(row + col).unwrap_or(0);
        values.push(value.saturating_add(1).saturating_add(offset));
    }
    let joined = join_values(&values);
    let mut bplus_decls = String::new();
    let _ = writeln!(bplus_decls, "const SYNTH_SIDE: i64 = {side_i64}");
    let bplus_work = format!(
        "#[matrix_kernel]\nfn synth_work(left: i64, right: i64) -> i64 {{\n    let cells: [{cells}]i64 = [{joined}]\n    var acc: i64 = left + right\n    for i in 0..SYNTH_SIDE {{\n        for j in 0..SYNTH_SIDE {{\n            acc = acc + cells[i * SYNTH_SIDE + j] * (j + 1)\n        }}\n    }}\n    return acc\n}}\n"
    );
    let mut rust_decls = String::new();
    let _ = writeln!(rust_decls, "const SYNTH_SIDE: i64 = {side_i64};");
    let rust_work = format!(
        "fn synth_work(left: i64, right: i64) -> i64 {{\n    let cells: [i64; {cells}] = [{joined}];\n    let mut acc: i64 = left.wrapping_add(right);\n    let mut i: i64 = 0;\n    while i < SYNTH_SIDE {{\n        let mut j: i64 = 0;\n        while j < SYNTH_SIDE {{\n            let index = usize::try_from(i.wrapping_mul(SYNTH_SIDE).wrapping_add(j)).unwrap_or(0);\n            acc = acc.wrapping_add(cells[index].wrapping_mul(j.wrapping_add(1)));\n            j += 1;\n        }}\n        i += 1;\n    }}\n    acc\n}}\n"
    );
    ArchBody {
        bplus_decls,
        bplus_work,
        rust_decls,
        rust_work,
        est_ops: side_i64.saturating_mul(side_i64).saturating_mul(4),
    }
}
