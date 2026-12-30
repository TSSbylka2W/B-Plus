pub const QUERY_284: &str = "Проверь чётность числа";
pub const PLAN_284: &str = "intent=t4 branch=false loop=false";
pub fn pair_284(value: i64) -> bool {
    (value & 1) == 0
}
