pub const QUERY_204: &str = "Проверь чётность числа";
pub const PLAN_204: &str = "intent=t4 branch=false loop=false";
pub fn pair_204(value: i64) -> bool {
    (value & 1) == 0
}
