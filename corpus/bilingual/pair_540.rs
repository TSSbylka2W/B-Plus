pub const QUERY_540: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_540: &str = "intent=t4 branch=false loop=false";
pub fn pair_540(value: i64) -> bool {
    (value & 1) == 0
}
