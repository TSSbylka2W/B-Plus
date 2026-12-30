#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FunctionUnit {
    pub name: String,
    pub signature: String,
}

fn function_name(signature: &str) -> String {
    let Some(position) = signature.find("fn ") else {
        return String::new();
    };
    let rest = signature.get(position.saturating_add(3)..).unwrap_or("");
    rest.split(|ch: char| ch == '(' || ch == '<' || ch.is_whitespace())
        .next()
        .unwrap_or("")
        .to_owned()
}

fn brace_delta(line: &str) -> i64 {
    let opens = i64::try_from(line.matches('{').count()).unwrap_or(0);
    let closes = i64::try_from(line.matches('}').count()).unwrap_or(0);
    opens.saturating_sub(closes)
}

pub fn extract_functions(source: &str) -> Vec<FunctionUnit> {
    let mut units = Vec::new();
    let mut pending: Option<String> = None;
    let mut depth = 0_i64;
    for raw in source.lines() {
        let line = raw.trim();
        if depth == 0
            && pending.is_none()
            && line.contains("fn ")
            && !line.starts_with("//")
        {
            pending = Some(line.to_owned());
        } else if let Some(header) = pending.as_mut()
            && !line.is_empty()
        {
            header.push(' ');
            header.push_str(line);
        }
        if let Some(header) = pending.clone() {
            if let Some(open) = header.find('{') {
                let signature = header.get(..open).unwrap_or("").trim().to_owned();
                let name = function_name(&signature);
                if !name.is_empty() {
                    units.push(FunctionUnit { name, signature });
                }
                pending = None;
            }
        }
        if line.contains('{') || line.contains('}') {
            let next = depth.saturating_add(brace_delta(line));
            depth = next.max(0);
        }
    }
    units
}
