pub const QUERY_1100: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1100: &str = "intent=t4 branch=false loop=false";
pub fn pair_1100(value: i64) -> bool {
    (value & 1) == 0
}
