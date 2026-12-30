pub const QUERY_1180: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1180: &str = "intent=t4 branch=false loop=false";
pub fn pair_1180(value: i64) -> bool {
    (value & 1) == 0
}
