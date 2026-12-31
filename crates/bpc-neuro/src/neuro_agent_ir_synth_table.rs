use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_rules::ParsedRules;
use crate::neuro_agent_ir_synth::{condition, find_ci, parse_right};

fn substitute(expr: &IrExpr, names: &[String], values: &[IrExpr]) -> IrExpr {
    match expr {
        IrExpr::Var(name) => names
            .iter()
            .position(|item| item == name)
            .and_then(|index| values.get(index).cloned())
            .unwrap_or_else(|| expr.clone()),
        IrExpr::Unary(op, inner) => IrExpr::Unary(
            op.clone(),
            Box::new(substitute(inner, names, values)),
        ),
        IrExpr::Binary(op, left, right) => IrExpr::Binary(
            op.clone(),
            Box::new(substitute(left, names, values)),
            Box::new(substitute(right, names, values)),
        ),
        IrExpr::Call(name, args) => IrExpr::Call(
            name.clone(),
            args.iter()
                .map(|arg| substitute(arg, names, values))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn parse_names(text: &str) -> Option<Vec<String>> {
    let names: Vec<String> = text
        .split(',')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect();
    (!names.is_empty()).then_some(names)
}

fn parse_tuple(text: &str) -> Option<Vec<IrExpr>> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    inner
        .split(',')
        .map(|part| parse_expr_text(part.trim()))
        .collect()
}

fn table_formula(text: &str) -> Option<IrExpr> {
    let pos = find_ci(text, "result is")?;
    let tail = text.get(pos.saturating_add("result is".len())..)?;
    let head = tail.split_once(", or").map_or(tail, |(left, _)| left);
    parse_right(head)
}

fn table_header(rest: &str) -> Option<(Vec<String>, Vec<String>, &str)> {
    let open = rest.find('(')?;
    let close_rel = rest.get(open..)?.find(')')?;
    let close = open.saturating_add(close_rel);
    let inputs = rest.get(open.saturating_add(1)..close).and_then(parse_names)?;
    let after_inputs = rest.get(close.saturating_add(1)..)?;
    let arrow = after_inputs.find("->")?;
    let out_part = after_inputs.get(arrow.saturating_add(2)..)?.trim_start();
    let out_open = out_part.find('(')?;
    let out_close_rel = out_part.get(out_open..)?.find(')')?;
    let out_close = out_open.saturating_add(out_close_rel);
    let outputs = out_part
        .get(out_open.saturating_add(1)..out_close)
        .and_then(parse_names)?;
    let body = out_part.get(out_close.saturating_add(1)..)?;
    Some((inputs, outputs, body))
}

fn parse_entry(body: &str, start: usize) -> Option<(usize, Vec<IrExpr>, Vec<IrExpr>)> {
    let open = start + body.get(start..)?.find('(')?;
    let close = open + body.get(open..)?.find(')')?;
    let lhs = body.get(open..=close)?;
    let arrow = close + 1 + body.get(close + 1..)?.find("->")?;
    let out_open = arrow + 2 + body.get(arrow + 2..)?.find('(')?;
    let out_close = out_open + body.get(out_open..)?.find(')')?;
    let rhs = body.get(out_open..=out_close)?;
    Some((
        out_close.saturating_add(1),
        parse_tuple(lhs)?,
        parse_tuple(rhs)?,
    ))
}

fn entry_guard(names: &[String], values: &[IrExpr]) -> Option<IrExpr> {
    if names.len() != values.len() || names.is_empty() {
        return None;
    }
    let parts: Vec<IrExpr> = names
        .iter()
        .zip(values.iter())
        .map(|(name, value)| condition("==", IrExpr::Var(name.clone()), value.clone()))
        .collect();
    parts.into_iter().reduce(|left, right| {
        IrExpr::Binary("&&".to_owned(), Box::new(left), Box::new(right))
    })
}

pub fn synth_tables(text: &str, params: &[(String, String)], rules: &mut ParsedRules) {
    let Some(keyword) = find_ci(text, "transitions") else {
        return;
    };
    let rest = text
        .get(keyword.saturating_add("transitions".len())..)
        .unwrap_or("");
    let Some((inputs, outputs, body)) = table_header(rest) else {
        return;
    };
    let default_inputs: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let names = if inputs.len() == params.len() {
        inputs
    } else {
        default_inputs
    };
    let formula = table_formula(text);
    let mut cursor = 0_usize;
    while cursor < body.len() {
        let Some((next, input_values, output_values)) = parse_entry(body, cursor) else {
            break;
        };
        cursor = next;
        if output_values.is_empty() {
            continue;
        }
        let Some(guard) = entry_guard(&names, &input_values) else {
            continue;
        };
        let value = formula.as_ref().map_or_else(
            || output_values[0].clone(),
            |expr| substitute(expr, &outputs, &output_values),
        );
        if !rules.guards.iter().any(|(existing, _)| existing == &guard) {
            rules.guards.push((guard, value));
        }
    }
}
