pub const QUERY_684: &str = "Проверь чётность числа";
pub const PLAN_684: &str = "intent=t4 branch=false loop=false";
pub fn pair_684(value: i64) -> bool {
    (value & 1) == 0
}
