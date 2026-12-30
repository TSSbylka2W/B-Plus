use crate::neuro_json::Json;
use bpc_neuro::neuro_agent::AgentTask;

pub fn parse_patch_span(value: &Json, task: &mut AgentTask) -> Result<(), String> {
    if let Some(text) = value.as_str() {
        let Some((start, end)) = text.split_once("..") else {
            return Err("task field `patch_span` must be `start..end`".to_owned());
        };
        let start = start
            .trim()
            .parse::<u32>()
            .map_err(|_| "task field `patch_span` start must be an integer".to_owned())?;
        let end = end
            .trim()
            .parse::<u32>()
            .map_err(|_| "task field `patch_span` end must be an integer".to_owned())?;
        task.patch_start = Some(start);
        task.patch_end = Some(end);
        return Ok(());
    }
    if let Some(items) = value.as_array()
        && items.len() == 2
    {
        let mut numbers = [0_u32; 2];
        for (slot, item) in numbers.iter_mut().zip(items) {
            let Json::Num(number) = item else {
                return Err("task field `patch_span` items must be numbers".to_owned());
            };
            if !number.is_finite() || *number < 0.0 {
                return Err("task field `patch_span` items must be non-negative".to_owned());
            }
            let parsed = number
                .to_string()
                .parse::<u32>()
                .map_err(|_| "task field `patch_span` items must be integers".to_owned())?;
            *slot = parsed;
        }
        task.patch_start = Some(numbers[0]);
        task.patch_end = Some(numbers[1]);
        return Ok(());
    }
    Err("task field `patch_span` must be `start..end` or [start, end]".to_owned())
}
