pub const QUERY_1076: &str = "Найди сумму элементов массива";
pub const PLAN_1076: &str = "intent=t4 branch=false loop=false";
pub fn pair_1076(value: i64) -> bool {
    (value & 1) == 0
}
