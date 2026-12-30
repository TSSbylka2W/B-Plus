pub const QUERY_1164: &str = "Проверь чётность числа";
pub const PLAN_1164: &str = "intent=t4 branch=false loop=false";
pub fn pair_1164(value: i64) -> bool {
    (value & 1) == 0
}
