pub const QUERY_1116: &str = "Найди сумму элементов массива";
pub const PLAN_1116: &str = "intent=t4 branch=false loop=false";
pub fn pair_1116(value: i64) -> bool {
    (value & 1) == 0
}
