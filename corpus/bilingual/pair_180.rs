pub const QUERY_180: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_180: &str = "intent=t4 branch=false loop=false";
pub fn pair_180(value: i64) -> bool {
    (value & 1) == 0
}
