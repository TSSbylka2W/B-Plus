pub const QUERY_550: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_550: &str = "intent=t6 branch=false loop=true";
pub fn pair_550(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
