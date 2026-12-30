pub const QUERY_620: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_620: &str = "intent=t4 branch=false loop=false";
pub fn pair_620(value: i64) -> bool {
    (value & 1) == 0
}
