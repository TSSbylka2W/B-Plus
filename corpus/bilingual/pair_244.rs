pub const QUERY_244: &str = "Проверь чётность числа";
pub const PLAN_244: &str = "intent=t4 branch=false loop=false";
pub fn pair_244(value: i64) -> bool {
    (value & 1) == 0
}
