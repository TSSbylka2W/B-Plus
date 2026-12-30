pub const QUERY_820: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_820: &str = "intent=t4 branch=false loop=false";
pub fn pair_820(value: i64) -> bool {
    (value & 1) == 0
}
