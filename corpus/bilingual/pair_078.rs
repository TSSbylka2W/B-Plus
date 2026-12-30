pub const QUERY_78: &str = "Создай валидатор лимита";
pub const PLAN_78: &str = "intent=t6 branch=false loop=true";
pub fn pair_78(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
