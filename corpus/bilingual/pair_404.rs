pub const QUERY_404: &str = "Проверь чётность числа";
pub const PLAN_404: &str = "intent=t4 branch=false loop=false";
pub fn pair_404(value: i64) -> bool {
    (value & 1) == 0
}
