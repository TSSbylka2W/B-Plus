pub const QUERY_350: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_350: &str = "intent=t6 branch=false loop=true";
pub fn pair_350(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
