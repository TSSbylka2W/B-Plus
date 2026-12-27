use bpc_lexer::{Lexer, Token, TokenKind};

#[derive(Clone, Copy, Eq, PartialEq)]
enum BraceKind {
    When,
    Match,
    Other,
}

fn token_range(token: Token) -> (usize, usize) {
    let start = usize::try_from(token.start()).unwrap_or(0);
    let end = usize::try_from(token.end()).unwrap_or(start);
    (start, end)
}

fn significant_tokens(source: &str) -> Vec<Token> {
    Lexer::new(source, 0)
        .lex()
        .into_iter()
        .filter(|token| !matches!(token.kind(), TokenKind::Eof | TokenKind::Newline))
        .collect()
}

fn attribute_name(tokens: &[Token], index: usize) -> Option<(Token, usize)> {
    let hash = tokens.get(index)?;
    if hash.kind() != TokenKind::Hash || tokens.get(index + 1)?.kind() != TokenKind::LBracket {
        return None;
    }
    let name = *tokens.get(index + 2)?;
    (name.kind() == TokenKind::Identifier).then_some((name, index + 3))
}

fn at_attribute_edit(
    source: &str,
    tokens: &[Token],
    index: usize,
) -> Option<(usize, usize, String)> {
    let token = tokens.get(index)?;
    if token.kind() != TokenKind::At {
        return None;
    }
    let name_token = *tokens.get(index + 1)?;
    if name_token.kind() != TokenKind::Identifier {
        return None;
    }
    let name = name_token.text(source);
    if !matches!(name, "align" | "aligned" | "init_alloc" | "arena") {
        return None;
    }
    let canonical = if matches!(name, "align" | "aligned") {
        "align"
    } else {
        "init_alloc"
    };
    let (start, mut end) = token_range(*token);
    if tokens.get(index + 2).map(|next| next.kind()) == Some(TokenKind::LParen) {
        let mut depth = 0_i32;
        let mut cursor = index + 2;
        while let Some(tokens_at) = tokens.get(cursor) {
            match tokens_at.kind() {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        end = token_range(*tokens_at).1;
                        break;
                    }
                }
                _ => {}
            }
            cursor += 1;
        }
    }
    Some((start, end, format!("#[{canonical}]")))
}

pub fn rewrite(source: &str) -> String {
    let tokens = significant_tokens(source);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut stack: Vec<BraceKind> = Vec::new();
    let mut pending: Option<BraceKind> = None;
    for (index, token) in tokens.iter().enumerate() {
        if let Some(edit) = at_attribute_edit(source, &tokens, index) {
            edits.push(edit);
        }
        if let Some((name, _)) = attribute_name(&tokens, index) {
            let (start, end) = token_range(name);
            match name.text(source) {
                "aligned" => edits.push((start, end, "align".to_owned())),
                "arena" | "alloc" | "arena_alloc" | "init" => {
                    edits.push((start, end, "init_alloc".to_owned()));
                }
                _ => {}
            }
        }
        match token.kind() {
            TokenKind::KwWhen => pending = Some(BraceKind::When),
            TokenKind::KwMatch => pending = Some(BraceKind::Match),
            TokenKind::LBrace => {
                stack.push(pending.take().unwrap_or(BraceKind::Other));
            }
            TokenKind::RBrace => {
                let _ = stack.pop();
            }
            TokenKind::TildeArrow => {
                let (start, end) = token_range(*token);
                edits.push((start, end, "then".to_owned()));
            }
            TokenKind::Underscore | TokenKind::UnderscoreTok => {
                if stack.last() == Some(&BraceKind::When)
                    && tokens.get(index + 1).map(|next| next.kind()) == Some(TokenKind::FatArrow)
                {
                    let (start, end) = token_range(*token);
                    edits.push((start, end, "otherwise".to_owned()));
                }
            }
            TokenKind::Identifier
                if token.text(source) == "_"
                    && stack.last() == Some(&BraceKind::When)
                    && tokens.get(index + 1).map(|next| next.kind())
                        == Some(TokenKind::FatArrow) =>
            {
                let (start, end) = token_range(*token);
                edits.push((start, end, "otherwise".to_owned()));
            }
            _ => {}
        }
    }
    edits.sort_by_key(|item| std::cmp::Reverse(item.0));
    let mut out = source.to_owned();
    for (start, end, replacement) in edits {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &replacement);
        }
    }
    out
}
