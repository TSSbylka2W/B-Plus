pub const QUERY_980: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_980: &str = "intent=t4 branch=false loop=false";
pub fn pair_980(value: i64) -> bool {
    (value & 1) == 0
}
