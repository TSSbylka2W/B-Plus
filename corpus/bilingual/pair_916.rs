pub const QUERY_916: &str = "Найди сумму элементов массива";
pub const PLAN_916: &str = "intent=t4 branch=false loop=false";
pub fn pair_916(value: i64) -> bool {
    (value & 1) == 0
}
