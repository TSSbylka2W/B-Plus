pub const QUERY_142: &str = "Умножь два числа";
pub const PLAN_142: &str = "intent=t6 branch=false loop=true";
pub fn pair_142(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
