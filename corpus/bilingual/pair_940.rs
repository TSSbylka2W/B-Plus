pub const QUERY_940: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_940: &str = "intent=t4 branch=false loop=false";
pub fn pair_940(value: i64) -> bool {
    (value & 1) == 0
}
