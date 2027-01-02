fn main() {
    let mut total_sum: i64 = 0;
    let mut task: i64 = 0;
    while task < 512 {
        let cost: i64 = (((task.wrapping_mul(2_654_435_761)) & 1023) + 1) * 400;
        let mut key: i64 = task * 131 + 7;
        let mut task_sum: i64 = 0;
        let mut count: i64 = 0;
        while count < cost {
            let value: i64 = (key
                .wrapping_mul(1_103_515_245)
                .wrapping_add(12_345))
                & 2_147_483_647;
            task_sum = (task_sum.wrapping_add((value % 97) * (key & 15))) & 0xffff_ffff;
            key += 1;
            count += 1;
        }
        total_sum = total_sum.wrapping_add(task_sum);
        task += 1;
    }
    println!("{}", total_sum);
}
