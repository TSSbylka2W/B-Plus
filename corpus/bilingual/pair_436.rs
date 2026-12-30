pub const QUERY_436: &str = "Найди сумму элементов массива";
pub const PLAN_436: &str = "intent=t4 branch=false loop=false";
pub fn pair_436(value: i64) -> bool {
    (value & 1) == 0
}
