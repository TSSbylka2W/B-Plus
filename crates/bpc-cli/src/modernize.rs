use bpc_lexer::{Lexer, Token, TokenKind};
use std::collections::BTreeMap;

fn token_range(token: Token) -> (usize, usize) {
    let start = usize::try_from(token.start()).unwrap_or(0);
    let end = usize::try_from(token.end()).unwrap_or(start);
    (start, end)
}

fn syntax_tokens(source: &str) -> Vec<Token> {
    Lexer::new(source, 0)
        .lex()
        .into_iter()
        .filter(|token| !matches!(token.kind(), TokenKind::Eof | TokenKind::Newline))
        .collect()
}

fn strip_legacy_attribute(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        if !line.trim_start().starts_with("#![allow_legacy_style]") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn collect_signatures(source: &str) -> BTreeMap<String, Vec<String>> {
    let tokens = syntax_tokens(source);
    let mut signatures = BTreeMap::new();
    let mut index = 0_usize;
    while index < tokens.len() {
        if tokens[index].kind() != TokenKind::KwFn {
            index += 1;
            continue;
        }
        let Some(name_token) = tokens.get(index + 1).copied() else {
            break;
        };
        let name = name_token.text(source).to_owned();
        let Some(open) = (index + 2..tokens.len())
            .find(|position| tokens[*position].kind() == TokenKind::LParen)
        else {
            index += 1;
            continue;
        };
        let mut params = Vec::new();
        let mut current_name: Option<String> = None;
        let mut depth = 0_i32;
        let mut position = open + 1;
        while position < tokens.len() {
            let token = tokens[position];
            match token.kind() {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen if depth == 0 => break,
                TokenKind::RParen => depth -= 1,
                TokenKind::Identifier if depth == 0 && current_name.is_none() => {
                    current_name = Some(token.text(source).to_owned());
                }
                TokenKind::Colon if depth == 0 => {
                    if let Some(param) = current_name.take() {
                        params.push(param);
                    }
                }
                TokenKind::Comma if depth == 0 => current_name = None,
                _ => {}
            }
            position += 1;
        }
        if !params.is_empty() {
            signatures.insert(name, params);
        }
        index = position + 1;
    }
    signatures
}

fn split_args(tokens: &[Token], open: usize) -> Option<Vec<(usize, usize)>> {
    let mut args = Vec::new();
    let mut depth = 0_i32;
    let mut start: Option<usize> = None;
    let mut end = 0_usize;
    let mut position = open + 1;
    while position < tokens.len() {
        let token = tokens[position];
        let (token_start, token_end) = token_range(token);
        match token.kind() {
            TokenKind::RParen if depth == 0 => {
                if let Some(begin) = start.take() {
                    args.push((begin, end));
                }
                return Some(args);
            }
            TokenKind::Comma if depth == 0 => {
                let begin = start.take()?;
                args.push((begin, end));
            }
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                if depth == 0 && start.is_none() {
                    start = Some(token_start);
                }
                depth += 1;
                end = token_end;
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                end = token_end;
            }
            _ => {
                if depth == 0 && start.is_none() {
                    start = Some(token_start);
                }
                if depth >= 0 {
                    end = token_end;
                }
            }
        }
        position += 1;
    }
    None
}

fn rewrite_named_calls(source: &str, signatures: &BTreeMap<String, Vec<String>>) -> String {
    let tokens = syntax_tokens(source);
    let mut edits: Vec<(usize, String)> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.kind() != TokenKind::Identifier {
            continue;
        }
        let name = token.text(source);
        let Some(params) = signatures.get(name) else {
            continue;
        };
        if params.len() < 3 {
            continue;
        }
        if tokens.get(index + 1).map(|next| next.kind()) != Some(TokenKind::LParen) {
            continue;
        }
        if index > 0 && tokens[index - 1].kind() == TokenKind::KwFn {
            continue;
        }
        let piped = index > 0
            && (tokens[index - 1].kind() == TokenKind::TildeArrow
                || (tokens[index - 1].kind() == TokenKind::Identifier
                    && tokens[index - 1].text(source) == "then"));
        let expected = if piped {
            params.len() - 1
        } else {
            params.len()
        };
        let Some(args) = split_args(&tokens, index + 1) else {
            continue;
        };
        if args.len() != expected {
            continue;
        }
        let arg_params = if piped { &params[1..] } else { &params[..] };
        let first_start = args.first().map_or(0, |arg| arg.0);
        let first_param = arg_params.first().map_or("", String::as_str);
        let already_named = source
            .get(first_start..)
            .is_some_and(|tail| tail.trim_start().starts_with(&format!("{first_param}:")));
        if already_named {
            continue;
        }
        for ((arg_start, _), param) in args.iter().zip(arg_params) {
            edits.push((*arg_start, format!("{param}: ")));
        }
    }
    let mut out = source.to_owned();
    edits.sort_by_key(|item| std::cmp::Reverse(item.0));
    for (at, replacement) in edits {
        if at <= out.len() {
            out.insert_str(at, &replacement);
        }
    }
    out
}

fn strip_comments_and_legacy_mut(source: &str) -> String {
    let tokens: Vec<Token> = Lexer::new(source, 0)
        .lex()
        .into_iter()
        .filter(|token| token.kind() != TokenKind::Eof)
        .collect();
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0_usize;
    let mut index = 0_usize;
    while index < tokens.len() {
        let token = tokens[index];
        let (start, end) = token_range(token);
        let comment = matches!(
            token.kind(),
            TokenKind::LineComment
                | TokenKind::BlockComment
                | TokenKind::DocCommentSingle
                | TokenKind::DocCommentMulti
        );
        if comment {
            if start >= cursor {
                out.push_str(&source[cursor..start]);
            }
            if token.kind() == TokenKind::LineComment {
                cursor = source
                    .get(end..)
                    .and_then(|tail| tail.find('\n'))
                    .map_or(source.len(), |offset| end + offset);
                if cursor < source.len() {
                    cursor += 1;
                    out.push('\n');
                }
            } else {
                cursor = end;
            }
            index += 1;
            continue;
        }
        if token.kind() == TokenKind::KwLet
            && let (Some(next), Some(after)) = (tokens.get(index + 1), tokens.get(index + 2))
            && next.kind() == TokenKind::KwMut
            && after.kind() == TokenKind::Identifier
        {
            if start >= cursor {
                out.push_str(&source[cursor..start]);
            }
            out.push_str("var");
            cursor = token_range(*next).1;
            index += 2;
            continue;
        }
        index += 1;
    }
    if cursor <= source.len() {
        out.push_str(&source[cursor..]);
    }
    out
}

pub fn modernize_source(source: &str) -> String {
    let without_attribute = strip_legacy_attribute(source);
    let stripped = strip_comments_and_legacy_mut(&without_attribute);
    let canonical = crate::modernize_canonical::rewrite(&stripped);
    let signatures = collect_signatures(&canonical);
    let rewritten = rewrite_named_calls(&canonical, &signatures);
    let mut lines: Vec<&str> = rewritten.lines().map(str::trim_end).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let mut out = lines.join("\n");
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::modernize_source;

    #[test]
    fn modernizes_legacy_source() {
        let source = "#![allow_legacy_style]\n// old comment\nfn add(a: i64, b: i64, c: i64) -> i64 {\n    return a + b + c\n}\nfn main() {\n    let mut x: i64 = 1\n    print_i64(add(1, 2, 3))\n}\n";
        let out = modernize_source(source);
        assert!(!out.contains("allow_legacy_style"));
        assert!(!out.contains("//"));
        assert!(out.contains("var x: i64"));
        assert!(out.contains("add(a: 1, b: 2, c: 3)"));
    }

    #[test]
    fn canonicalizes_pipes_fallbacks_and_attributes() {
        let source = "#[aligned(64)]\n#[arena]\nstruct Block { value: i64 }\nfn add3(a: i64, b: i64, c: i64) -> i64 { return a + b + c }\nfn main() {\n    let x: i64 = 1 ~> add3(2, 3)\n    let y: i64 = when { x > 0 => 1, _ => 0 }\n}\n";
        let out = modernize_source(source);
        assert!(out.contains("#[align(64)]"), "{out}");
        assert!(out.contains("#[init_alloc]"), "{out}");
        assert!(out.contains("1 then add3(b: 2, c: 3)"), "{out}");
        assert!(out.contains("otherwise => 0"), "{out}");
        assert!(!out.contains(" _ =>"));
        assert!(!out.contains("~>"));
    }
}
