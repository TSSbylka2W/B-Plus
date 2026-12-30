pub const QUERY_44: &str = "Проверь чётность числа";
pub const PLAN_44: &str = "intent=t4 branch=false loop=false";
pub fn pair_44(value: i64) -> bool {
    (value & 1) == 0
}
