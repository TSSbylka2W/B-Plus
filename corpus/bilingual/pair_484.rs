pub const QUERY_484: &str = "Проверь чётность числа";
pub const PLAN_484: &str = "intent=t4 branch=false loop=false";
pub fn pair_484(value: i64) -> bool {
    (value & 1) == 0
}
