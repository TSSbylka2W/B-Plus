pub const QUERY_1004: &str = "Проверь чётность числа";
pub const PLAN_1004: &str = "intent=t4 branch=false loop=false";
pub fn pair_1004(value: i64) -> bool {
    (value & 1) == 0
}
