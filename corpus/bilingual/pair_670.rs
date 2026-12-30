pub const QUERY_670: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_670: &str = "intent=t6 branch=false loop=true";
pub fn pair_670(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
