pub const QUERY_870: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_870: &str = "intent=t6 branch=false loop=true";
pub fn pair_870(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
