pub const QUERY_420: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_420: &str = "intent=t4 branch=false loop=false";
pub fn pair_420(value: i64) -> bool {
    (value & 1) == 0
}
