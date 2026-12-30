pub const QUERY_380: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_380: &str = "intent=t4 branch=false loop=false";
pub fn pair_380(value: i64) -> bool {
    (value & 1) == 0
}
