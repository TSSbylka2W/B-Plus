pub const QUERY_1030: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1030: &str = "intent=t6 branch=false loop=true";
pub fn pair_1030(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
