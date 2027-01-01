pub fn label_for_hour(hour: u8) -> &'static str {
    match hour {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    }
}

pub fn current_hour() -> u8 {
    bpc_rt::local_hour()
}

pub fn grounding_line() -> String {
    let hour = current_hour();
    format!("time_of_day: daypart={} hour={hour}", label_for_hour(hour))
}
