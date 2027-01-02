fn main() {
    const N: i64 = 512;
    const CELLS: i64 = N * N;
    let mut arena: Vec<i64> = vec![0; (CELLS * 3) as usize];
    let mut index = 0_i64;
    while index < CELLS {
        arena[index as usize] = index % 7;
        arena[(CELLS + index) as usize] = index % 5;
        arena[(CELLS * 2 + index) as usize] = 0;
        index += 1;
    }
    let mut row = 0_i64;
    while row < N {
        let mut column = 0_i64;
        while column < N {
            let mut cell_sum = 0_i64;
            let mut inner = 0_i64;
            while inner < N {
                let left = arena[(row * N + inner) as usize];
                let right = arena[(CELLS + inner * N + column) as usize];
                cell_sum += left * right;
                inner += 1;
            }
            arena[(CELLS * 2 + row * N + column) as usize] = cell_sum;
            column += 1;
        }
        row += 1;
    }
    let mut checksum = 0_i64;
    index = 0;
    while index < CELLS {
        checksum += arena[(CELLS * 2 + index) as usize];
        index += 1;
    }
    println!("{}", checksum);
}
