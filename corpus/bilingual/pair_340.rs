pub const QUERY_340: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_340: &str = "intent=t4 branch=false loop=false";
pub fn pair_340(value: i64) -> bool {
    (value & 1) == 0
}
