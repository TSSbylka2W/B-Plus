pub const QUERY_36: &str = "Найди сумму элементов массива";
pub const PLAN_36: &str = "intent=t4 branch=false loop=false";
pub fn pair_36(value: i64) -> bool {
    (value & 1) == 0
}
