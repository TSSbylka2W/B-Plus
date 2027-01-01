pub const OPT_TWIST_SAMPLES: [(&str, &str); 10] = [
    (
        "const_fold",
        "fn seed() -> i64 {\n    return 6 * 7\n}\n\nfn main() {\n    print_i64(seed())\n}\n",
    ),
    (
        "arithmetic",
        "fn poly(x: i64) -> i64 {\n    return x * 3 + 7 - x * 2\n}\n\nfn main() {\n    print_i64(poly(10))\n}\n",
    ),
    (
        "branch_pick",
        "fn pick(left: i64, right: i64) -> i64 {\n    if left > right {\n        return left - right\n    }\n    return right - left\n}\n\nfn main() {\n    print_i64(pick(4, 9))\n}\n",
    ),
    (
        "loop_sum",
        "fn work(n: i64[0..8]) -> i64 {\n    var acc: i64 = 0\n    for i in 0..n {\n        acc = acc + i * i\n    }\n    return acc\n}\n\nfn main() {\n    print_i64(work(5))\n}\n",
    ),
    (
        "reduce_xor",
        r"const REDUCE_COUNT: i64 = 4096

fn reduce(left: i64, right: i64) -> i64 {
    var acc: i64 = left
    for i in 0..REDUCE_COUNT {
        acc = acc ^ (i * right)
    }
    return acc
}

fn main() {
    print_i64(reduce(5, 9))
}
",
    ),
    (
        "byte_validate",
        r"const TEXT_BYTES: i64 = 64

fn validate(left: i64, right: i64) -> i64 {
    let payload: [64]u8 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63,64]
    var acc: i64 = left + right
    for i in 0..TEXT_BYTES {
        acc = acc + payload[i] as i64
    }
    return acc
}

fn main() {
    print_i64(validate(5, 9))
}
",
    ),
    (
        "decode_fields",
        r"const FIELD_COUNT: i64 = 16
const FIELD_SHIFT: i64 = 3
const FLAG_SHIFT: i64 = 15
const FIELD_MASK: i64 = 255
const FLAG_BIT: i64 = 1

fn decode_fields(left: i64, right: i64) -> i64 {
    let packed_fields: [16]i64 = [12345,23456,34567,45678,56789,67890,78901,89012,11111,22222,33333,44444,55555,66666,77777,88888]
    var acc: i64 = left
    for i in 0..FIELD_COUNT {
        let field: i64 = (packed_fields[i] >> FIELD_SHIFT) & FIELD_MASK
        let flag: i64 = (packed_fields[i] >> FLAG_SHIFT) & FLAG_BIT
        if flag == FLAG_BIT {
            acc = acc + field
        }
    }
    return acc + right
}

fn main() {
    print_i64(decode_fields(5, 9))
}
",
    ),
    (
        "matrix_pass",
        r"const MATRIX_SIDE: i64 = 8

#[matrix_kernel]
fn matrix_work(left: i64, right: i64) -> i64 {
    let cells: [64]i64 = [1,2,3,4,5,6,7,8,2,3,4,5,6,7,8,9,3,4,5,6,7,8,9,10,4,5,6,7,8,9,10,11,5,6,7,8,9,10,11,12,6,7,8,9,10,11,12,13,7,8,9,10,11,12,13,14,8,9,10,11,12,13,14,15]
    var acc: i64 = left + right
    for i in 0..MATRIX_SIDE {
        for j in 0..MATRIX_SIDE {
            acc = acc + cells[i * MATRIX_SIDE + j] * (j + 1)
        }
    }
    return acc
}

fn main() {
    print_i64(matrix_work(5, 9))
}
",
    ),
    (
        "branch_classify",
        r"const RECORD_ITEMS: i64 = 64
const THRESHOLD_LOW: i64 = 32

fn classify_bytes(left: i64, right: i64) -> i64 {
    let payload: [64]u8 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63,64]
    var acc: i64 = left
    for i in 0..RECORD_ITEMS {
        let symbol: i64 = payload[i] as i64
        if symbol < THRESHOLD_LOW {
            acc = acc + symbol
        } else {
            acc = acc ^ symbol
        }
        if symbol > THRESHOLD_LOW {
            acc = acc + symbol
        }
    }
    return acc + right
}

fn main() {
    print_i64(classify_bytes(5, 9))
}
",
    ),
    (
        "pack_lanes",
        r"const LANE_ITEMS: i64 = 16
const NIBBLE_MASK: i64 = 15
const SHIFT_FOUR: i64 = 4

fn pack_lanes(left: i64, right: i64) -> i64 {
    let high_lanes: [16]i64 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,0]
    let low_lanes: [16]i64 = [15,14,13,12,11,10,9,8,7,6,5,4,3,2,1,0]
    var packed: [16]i64 = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]
    var acc: i64 = left
    for i in 0..LANE_ITEMS {
        packed[i] = ((high_lanes[i] & NIBBLE_MASK) << SHIFT_FOUR) | (low_lanes[i] & NIBBLE_MASK)
        acc = acc + packed[i]
    }
    return acc + right
}

fn main() {
    print_i64(pack_lanes(5, 9))
}
",
    ),
];
