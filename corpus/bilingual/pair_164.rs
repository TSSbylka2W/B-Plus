pub const QUERY_164: &str = "Проверь чётность числа";
pub const PLAN_164: &str = "intent=t4 branch=false loop=false";
pub fn pair_164(value: i64) -> bool {
    (value & 1) == 0
}
