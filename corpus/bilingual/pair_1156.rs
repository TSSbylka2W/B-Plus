pub const QUERY_1156: &str = "Найди сумму элементов массива";
pub const PLAN_1156: &str = "intent=t4 branch=false loop=false";
pub fn pair_1156(value: i64) -> bool {
    (value & 1) == 0
}
