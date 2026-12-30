pub const QUERY_4: &str = "Проверь чётность числа";
pub const PLAN_4: &str = "intent=t4 branch=false loop=false";
pub fn pair_4(value: i64) -> bool {
    (value & 1) == 0
}
