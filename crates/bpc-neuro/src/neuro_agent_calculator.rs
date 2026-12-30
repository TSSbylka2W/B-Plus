pub fn rust_calculator_source() -> String {
    [
        "pub fn calculator_add(left: i64, right: i64) -> i64 {",
        "    left + right",
        "}",
        "",
        "pub fn calculator_subtract(left: i64, right: i64) -> i64 {",
        "    left - right",
        "}",
        "",
        "pub fn calculator_multiply(left: i64, right: i64) -> i64 {",
        "    left * right",
        "}",
        "",
        "pub fn calculator_divide(left: i64, right: i64) -> Option<i64> {",
        "    if right == 0 {",
        "        return None;",
        "    }",
        "    Some(left / right)",
        "}",
        "",
        "pub fn calculate(operation: char, left: i64, right: i64) -> Option<i64> {",
        "    match operation {",
        "        '+' => Some(left + right),",
        "        '-' => Some(left - right),",
        "        '*' => Some(left * right),",
        "        '/' => {",
        "            if right == 0 {",
        "                return None;",
        "            }",
        "            Some(left / right)",
        "        }",
        "        _ => None,",
        "    }",
        "}",
        "",
    ]
    .join("\n")
}

pub fn bplus_calculator_source() -> String {
    [
        "fn calculator_add(left: i64, right: i64) -> i64 {",
        "    return left + right",
        "}",
        "",
        "fn calculator_subtract(left: i64, right: i64) -> i64 {",
        "    return left - right",
        "}",
        "",
        "fn calculator_multiply(left: i64, right: i64) -> i64 {",
        "    return left * right",
        "}",
        "",
        "fn calculator_divide(left: i64, right: i64) -> i64 {",
        "    if right == 0 {",
        "        return 0",
        "    }",
        "    return left / right",
        "}",
        "",
    ]
    .join("\n")
}

pub fn is_calculator_request(lower: &str) -> bool {
    lower.contains("калькулятор") || lower.contains("calculator")
}
