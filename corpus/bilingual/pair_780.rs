pub const QUERY_780: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_780: &str = "intent=t4 branch=false loop=false";
pub fn pair_780(value: i64) -> bool {
    (value & 1) == 0
}
