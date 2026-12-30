pub const QUERY_20: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_20: &str = "intent=t4 branch=false loop=false";
pub fn pair_20(value: i64) -> bool {
    (value & 1) == 0
}
