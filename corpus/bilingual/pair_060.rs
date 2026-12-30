pub const QUERY_60: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_60: &str = "intent=t4 branch=false loop=false";
pub fn pair_60(value: i64) -> bool {
    (value & 1) == 0
}
