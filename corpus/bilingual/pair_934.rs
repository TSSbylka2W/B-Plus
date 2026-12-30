pub const QUERY_934: &str = "Проверь чётность числа";
pub const PLAN_934: &str = "intent=t6 branch=false loop=true";
pub fn pair_934(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
