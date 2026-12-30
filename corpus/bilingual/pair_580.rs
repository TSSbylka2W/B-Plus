pub const QUERY_580: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_580: &str = "intent=t4 branch=false loop=false";
pub fn pair_580(value: i64) -> bool {
    (value & 1) == 0
}
