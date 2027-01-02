fn main() {
    const ITEMS_PER_WORKER: i64 = 2_000_000;
    let mut total_sum: i64 = 0;
    let mut worker: i64 = 0;
    while worker < 8 {
        let mut key: i64 = worker * ITEMS_PER_WORKER;
        let mut worker_sum: i64 = 0;
        let mut count: i64 = 0;
        while count < ITEMS_PER_WORKER {
            let value: i64 = (key
                .wrapping_mul(1_103_515_245)
                .wrapping_add(12_345))
                & 2_147_483_647;
            worker_sum += (value % 97) * (key & 15);
            key += 1;
            count += 1;
        }
        total_sum += worker_sum;
        worker += 1;
    }
    println!("{}", total_sum);
}
