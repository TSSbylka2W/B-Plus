fn bump(x: i64) -> i64 {
    return x.wrapping_mul(3).wrapping_add(1);
}

fn choose_bucket(pipe: i64) -> i64 {
    if pipe % 5 == 0 {
        7
    } else if pipe % 3 == 0 {
        3
    } else if pipe > 50_000 {
        2
    } else {
        1
    }
}

fn main() {
    let mut plane: [i64; 32] = [
        17, 0, 4, 0, 9, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
        13, 14, 15, 16,
    ];
    let mut acc: i64 = 0;
    let mut index: i64 = 0;
    while index < 3_000_000 {
        let mut j: usize = 0;
        while j < 32 {
            let low = plane[j];
            let shifted = (low + 255) & 255;
            plane[j] = ((low ^ shifted) + (low & shifted)) & 255;
            j += 1;
        }
        let lane = plane[(index & 31) as usize];
        let base = 42 + 17 + 4 + 9 + index;
        let pipe = bump(bump(base));
        let bucket = choose_bucket(pipe);
        acc += lane + bucket + (pipe & 255);
        index += 1;
    }
    println!("{}", acc);
}
