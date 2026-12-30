pub const QUERY_300: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_300: &str = "intent=t4 branch=false loop=false";
pub fn pair_300(value: i64) -> bool {
    (value & 1) == 0
}
