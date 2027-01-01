use crate::neuro_agent_ir::{CollectionLoop, IrExpr, IrLoop, IrStmt};
use crate::neuro_agent_ir_program_util::{ProgramParts, int, parse_expr_prose, return_stmt};

fn token_text(token: &str) -> &str {
    token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
}

fn find_word(tokens: &[&str], word: &str, from: usize) -> Option<usize> {
    tokens
        .iter()
        .enumerate()
        .skip(from)
        .find_map(|(index, token)| {
            if token_text(token).eq_ignore_ascii_case(word) {
                Some(index)
            } else {
                None
            }
        })
}

fn value_after<'a>(tokens: &[&'a str], keyword: &str, from: usize) -> Option<&'a str> {
    let index = find_word(tokens, keyword, from)?;
    tokens
        .get(index.saturating_add(1))
        .map(|token| token_text(token))
}

fn operator_after<'a>(tokens: &[&'a str], keyword: &str, from: usize) -> Option<&'a str> {
    let index = find_word(tokens, keyword, from)?;
    tokens
        .get(index.saturating_add(1))
        .map(|token| token.trim_matches(|ch: char| matches!(ch, ',' | ';' | '.')))
}

fn param_type<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(param, _)| param == name)
        .map(|(_, ty)| ty.as_str())
}

fn is_string_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.contains("str") || trimmed == "String"
}

fn parse_init(text: &str) -> Option<i64> {
    text.trim_matches(|ch: char| !ch.is_ascii_digit() && ch != '-')
        .parse::<i64>()
        .ok()
}

fn allowed_op(op: &str) -> bool {
    matches!(op, "+" | "-" | "*" | "|" | "&" | "^")
}

fn parse_return(tokens: &[&str], known: &[String]) -> Option<crate::neuro_agent_ir::IrExpr> {
    let index = find_word(tokens, "return", 0)?;
    let rest = tokens.get(index.saturating_add(1)..)?.join(" ");
    parse_expr_prose(&rest, known)
}

pub fn synth_collection(
    description: &str,
    params: &[(String, String)],
    return_type: &str,
) -> Option<ProgramParts> {
    let tokens: Vec<&str> = description.split_whitespace().collect();
    let scan = find_word(&tokens, "scan", 0);
    let fold = find_word(&tokens, "fold", 0);
    let start = scan.or(fold)?;
    let is_scan = scan.is_some();
    let source = tokens
        .get(start.saturating_add(1))
        .map(|token| token_text(token))?;
    let source_ty = param_type(params, source)?;
    let target = if is_scan {
        Some(value_after(&tokens, "into", start)?)
    } else {
        None
    };
    let op = operator_after(&tokens, "with", start)?;
    if !allowed_op(op) {
        return None;
    }
    let init_text = value_after(&tokens, "from", start)?;
    let init = parse_init(init_text)?;
    let acc_keyword = if is_scan { "total" } else { "into" };
    let acc = if is_scan {
        tokens
            .get(find_word(&tokens, "from", start)?.saturating_add(2)..)
            .and_then(|rest| {
                find_word(rest, "into", 0).and_then(|index| rest.get(index.saturating_add(1)))
            })
            .map(|token| token_text(token))?
    } else {
        value_after(&tokens, acc_keyword, start)?
    };
    let ty = if return_type.trim().is_empty() {
        "i64".to_owned()
    } else {
        return_type.trim().to_owned()
    };
    let string_source = is_string_type(source_ty);
    let spec = Box::new(CollectionLoop {
        source: source.to_owned(),
        index: "index".to_owned(),
        item: "item".to_owned(),
        acc: acc.to_owned(),
        ty,
        init: int(init),
        op: op.to_owned(),
        body: IrExpr::Var("item".to_owned()),
        filter: None,
        target: target.map(str::to_owned),
        string_source,
    });
    let step = if is_scan {
        IrStmt::Loop(IrLoop::Scan(spec))
    } else {
        IrStmt::Loop(IrLoop::Fold(spec))
    };
    let mut known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    known.push(acc.to_owned());
    let result = parse_return(&tokens, &known)
        .unwrap_or_else(|| crate::neuro_agent_ir_program_util::var(acc));
    Some(ProgramParts {
        globals: Vec::new(),
        stmts: vec![step, return_stmt(result)],
        looped: true,
    })
}
