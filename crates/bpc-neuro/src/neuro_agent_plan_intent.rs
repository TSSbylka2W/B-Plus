use crate::neuro_agent_plan::TaskIntent;

pub fn has_token(text: &str, needle: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|token| token == needle)
}

pub fn has_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

fn detect_special(
    lower_name: &str,
    lower: &str,
    return_type: &str,
    has_params: bool,
) -> Option<TaskIntent> {
    if has_any(lower, &["noop", "no-op"]) || has_token(lower_name, "noop") {
        return Some(TaskIntent::Noop);
    }
    if has_any(lower_name, &["reset", "clear"]) || has_any(lower, &["reset", "сброс"]) {
        return Some(TaskIntent::Reset);
    }
    if !has_params && return_type.trim().is_empty() && !lower.trim().is_empty() {
        return Some(TaskIntent::Noop);
    }
    if has_any(
        lower,
        &[
            "clamp",
            "between",
            "restrict",
            "limit to",
            "огранич",
            "зажми",
            "диапазон",
        ],
    ) || has_any(lower_name, &["clamp", "bound", "limit"])
    {
        return Some(TaskIntent::Clamp);
    }
    if has_any(lower, &["absolute", "модуль", "abs "])
        || has_any(lower_name, &["abs", "absolute", "magnitude"])
        || has_token(lower, "abs")
    {
        return Some(TaskIntent::Absolute);
    }
    None
}

fn detect_classify(lower_name: &str, lower: &str, bool_return: bool) -> Option<TaskIntent> {
    if bool_return {
        return None;
    }
    let words = has_any(
        lower,
        &[
            "classify",
            "category",
            "bucket",
            "grade",
            "negative",
            "zero",
            "positive",
            "threshold",
            "less than",
            "greater than",
            "otherwise",
            "отрицат",
            "ноль",
            "положит",
            "порог",
            "классиф",
            "категор",
            "меньше",
            "больше",
            "равн",
        ],
    );
    if words
        || has_any(
            lower_name,
            &[
                "classify", "bucket", "grade", "label", "rank", "sign", "tier",
            ],
        )
    {
        Some(TaskIntent::Classify)
    } else {
        None
    }
}

fn is_progression(lower_name: &str, lower: &str) -> bool {
    has_any(
        lower_name,
        &[
            "sum_to",
            "sum_upto",
            "sum_range",
            "sum_progression",
            "triangular",
            "gauss",
        ],
    ) || has_any(
        lower,
        &[
            "from 1 to",
            "1 to n",
            "1..=n",
            "1..n",
            "first n",
            "sum_to",
            "sum upto",
            "progression",
            "triangular",
            "gauss",
            "n * (n + 1) / 2",
            "от 1 до",
            "1 до n",
            "первые n",
            "арифметическ",
            "треугольн",
            "гаусс",
        ],
    )
}

fn detect_loop(lower_name: &str, lower: &str) -> Option<TaskIntent> {
    let loop_words = is_progression(lower_name, lower)
        || has_any(
            lower,
            &[
                "loop",
                "for loop",
                "while",
                "iterate",
                "accumulate",
                "sum all",
                "array",
                "цикл",
                "массив",
                "итерац",
            ],
        )
        || has_any(lower_name, &["accumulate", "sum_array", "loop", "fold"]);
    if loop_words && !has_any(lower, &["three", "pair"]) {
        Some(TaskIntent::SumLoop)
    } else {
        None
    }
}

fn detect_binary(lower_name: &str, lower: &str, bool_return: bool) -> TaskIntent {
    if let Some(intent) = detect_loop(lower_name, lower) {
        return intent;
    }
    if has_any(
        lower,
        &[
            "maximum",
            " max ",
            "larger",
            "max of",
            "больше из",
            "максим",
        ],
    ) || has_any(lower_name, &["max", "largest", "bigger"])
    {
        return TaskIntent::Max;
    }
    if has_any(
        lower,
        &[
            "minimum",
            " min ",
            "smaller",
            "min of",
            "меньше из",
            "минимум",
        ],
    ) || has_any(lower_name, &["min", "smallest", "lower"])
    {
        return TaskIntent::Min;
    }
    if bool_return {
        if has_any(
            lower,
            &[
                "order",
                "greater",
                "larger",
                "bigger",
                "less",
                "smaller",
                "above",
                "below",
                " > ",
                " < ",
                "больше",
                "меньше",
            ],
        ) {
            return TaskIntent::CompareOrder;
        }
        return TaskIntent::CompareEqual;
    }
    if has_any(lower, &["equal", "same", "=="]) || has_any(lower_name, &["equal", "same"]) {
        return TaskIntent::CompareEqual;
    }
    let is_subtract = has_any(lower, &["subtract", "difference", "вычит", "разность"])
        || has_any(lower_name, &["subtract", "difference"]);
    if is_subtract {
        return TaskIntent::Subtract;
    }
    if has_any(
        lower,
        &["multiply", "product", "times", "умнож", "произвед"],
    ) || has_any(lower_name, &["multiply", "product", "scale"])
    {
        return TaskIntent::Multiply;
    }
    if has_any(
        lower,
        &[
            "add", "sum", "combine", "merge", "mix", "plus", "fold", "слож", "сумм",
        ],
    ) || has_any(
        lower_name,
        &[
            "add", "sum", "combine", "merge", "mix", "blend", "compose", "offset", "adjust",
            "balance", "weight", "shift", "fold",
        ],
    ) {
        return TaskIntent::Add;
    }
    TaskIntent::Generic
}

pub fn detect_intent(name: &str, text: &str, return_type: &str, has_params: bool) -> TaskIntent {
    let lower_name = name.to_lowercase();
    let lower = text.to_lowercase();
    if let Some(intent) = detect_special(&lower_name, &lower, return_type, has_params) {
        return intent;
    }
    if is_progression(&lower_name, &lower) {
        return TaskIntent::SumLoop;
    }
    let bool_return = return_type.trim() == "bool";
    if let Some(intent) = detect_classify(&lower_name, &lower, bool_return) {
        return intent;
    }
    detect_binary(&lower_name, &lower, bool_return)
}
