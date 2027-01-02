fn transform(input_value: i64) -> i64 {
    let mut hash: i64 = ((input_value + 1) * 2_654_435_761) & 0xffff_ffff;
    hash = (hash ^ ((hash & 0xffff_ffff) >> 16)) & 65_535;
    hash = (hash * 40_503 + input_value * 97) & 1_048_575;
    hash + 1
}

fn main() {
    const TOTAL_ITEMS: i64 = 200_000;
    let mut result_sum: i64 = 0;
    let mut sequence: i64 = 0;
    while sequence < TOTAL_ITEMS {
        let first = transform(sequence);
        let second = transform(first);
        result_sum = (result_sum + second) & 0xffff_ffff;
        sequence += 1;
    }
    let consumed_total: i64 = TOTAL_ITEMS;
    let next_sequence: i64 = TOTAL_ITEMS + 4;
    let checksum =
        (result_sum + consumed_total * 131 + next_sequence * 17) & 0xffff_ffff;
    println!("{}", checksum);
}
