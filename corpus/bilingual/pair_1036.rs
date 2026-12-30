pub const QUERY_1036: &str = "Найди сумму элементов массива";
pub const PLAN_1036: &str = "intent=t4 branch=false loop=false";
pub fn pair_1036(value: i64) -> bool {
    (value & 1) == 0
}
