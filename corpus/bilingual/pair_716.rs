pub const QUERY_716: &str = "Найди сумму элементов массива";
pub const PLAN_716: &str = "intent=t4 branch=false loop=false";
pub fn pair_716(value: i64) -> bool {
    (value & 1) == 0
}
