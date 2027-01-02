use super::neuro_agent_snn_types::{integer_type, numeric_type, option_inner};
use super::{Beam, DecodeContext, Phase};
use crate::code_tokenizer::CodeTokenizer;
use crate::decoder_guard::{literal_candidates, operator_for, type_compatible};

pub(super) const KIND_OTHER: u8 = 0;
pub(super) const KIND_INT: u8 = 1;
pub(super) const KIND_FLOAT: u8 = 2;
pub(super) const KIND_BOOL: u8 = 3;

#[derive(Clone, Copy, Debug)]
pub(super) struct AllowedToken {
    pub id: u32,
    pub param: Option<usize>,
    pub kind: u8,
}

fn token_for_text(tokenizer: &CodeTokenizer, text: &str) -> Option<u32> {
    if let Some(id) = tokenizer.token_id(text)
        && tokenizer
            .token_str(id)
            .is_some_and(|piece| !piece.is_empty())
    {
        return Some(id);
    }
    let ids = tokenizer.encode(text);
    if ids.len() == 1 {
        ids.first().copied().filter(|id| {
            tokenizer
                .token_str(*id)
                .is_some_and(|piece| !piece.is_empty())
        })
    } else {
        None
    }
}

fn push_token(
    out: &mut Vec<AllowedToken>,
    seen: &mut Vec<u32>,
    id: Option<u32>,
    param: Option<usize>,
    kind: u8,
) {
    let Some(id) = id else {
        return;
    };
    if seen.contains(&id) {
        return;
    }
    seen.push(id);
    out.push(AllowedToken { id, param, kind });
}

fn type_kind(ty: &str) -> u8 {
    if integer_type(ty) {
        KIND_INT
    } else if numeric_type(ty) {
        KIND_FLOAT
    } else if ty.trim() == "bool" {
        KIND_BOOL
    } else {
        KIND_OTHER
    }
}

fn param_kind_for(param_ty: &str, ret_ty: &str) -> Option<u8> {
    let ret_kind = type_kind(ret_ty);
    let param_kind = type_kind(param_ty);
    match ret_kind {
        KIND_BOOL => {
            if matches!(param_kind, KIND_BOOL | KIND_INT | KIND_FLOAT) {
                Some(param_kind)
            } else {
                None
            }
        }
        KIND_INT => {
            if param_kind == KIND_INT
                || (type_compatible(param_ty.trim(), ret_ty.trim()) && numeric_type(param_ty))
            {
                Some(KIND_INT)
            } else {
                None
            }
        }
        KIND_FLOAT => {
            if numeric_type(param_ty) {
                Some(KIND_FLOAT)
            } else if type_compatible(param_ty.trim(), ret_ty.trim()) {
                Some(type_kind(param_ty))
            } else {
                None
            }
        }
        _ => {
            if option_inner(ret_ty).is_some() {
                None
            } else if param_ty.trim() == ret_ty.trim() {
                Some(KIND_OTHER)
            } else {
                None
            }
        }
    }
}

fn has_unused_operand(context: &DecodeContext<'_>, beam: &Beam, kinds: &[u8]) -> bool {
    let ret = context.contract.return_type.trim();
    context
        .contract
        .params
        .iter()
        .enumerate()
        .any(|(index, (name, ty))| {
            beam.used.get(index).copied() != Some(true)
                && param_kind_for(ty, ret).is_some_and(|kind| kinds.contains(&kind))
                && token_for_text(context.tokenizer, name).is_some()
        })
}

fn operand_tokens(context: &DecodeContext<'_>, beam: &Beam) -> Vec<AllowedToken> {
    let ret = context.contract.return_type.trim();
    let mut out = Vec::new();
    let mut seen = Vec::new();
    let mut missing = false;
    for (index, (name, ty)) in context.contract.params.iter().enumerate() {
        if beam.used.get(index).copied() == Some(true) {
            continue;
        }
        if let Some(kind) = param_kind_for(ty, ret) {
            let id = token_for_text(context.tokenizer, name);
            missing = missing || id.is_none();
            push_token(&mut out, &mut seen, id, Some(index), kind);
        }
    }
    let bplus = context.language == crate::verify_pool_types::CodeLanguage::BPlus;
    if !(out.is_empty() || (bplus && missing)) {
        return out;
    }
    if option_inner(ret).is_some() {
        let id = token_for_text(context.tokenizer, "None");
        push_token(&mut out, &mut seen, id, None, KIND_OTHER);
    } else {
        let kind = type_kind(ret);
        for literal in literal_candidates(ret) {
            let id = token_for_text(context.tokenizer, literal);
            push_token(&mut out, &mut seen, id, None, kind);
        }
    }
    out
}

fn operator_tokens(context: &DecodeContext<'_>, beam: &Beam) -> Vec<AllowedToken> {
    let ret_kind = type_kind(&context.contract.return_type);
    let symbols: &[&str] = match ret_kind {
        KIND_BOOL if beam.last_kind == KIND_BOOL => {
            if has_unused_operand(context, beam, &[KIND_BOOL]) {
                &["==", "!="]
            } else {
                &[]
            }
        }
        KIND_BOOL if matches!(beam.last_kind, KIND_INT | KIND_FLOAT) => {
            if has_unused_operand(context, beam, &[KIND_INT, KIND_FLOAT]) {
                &["==", "!=", "<", ">", "<=", ">="]
            } else {
                &[]
            }
        }
        KIND_INT => {
            if has_unused_operand(context, beam, &[KIND_INT]) {
                &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"]
            } else {
                &[]
            }
        }
        KIND_FLOAT => {
            if has_unused_operand(context, beam, &[KIND_FLOAT]) {
                &["+", "-", "*", "/"]
            } else {
                &[]
            }
        }
        _ => {
            if !operator_for(&context.contract.return_type).is_empty()
                && has_unused_operand(context, beam, &[KIND_OTHER])
            {
                &["+"]
            } else {
                &[]
            }
        }
    };
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for symbol in symbols {
        let id = token_for_text(context.tokenizer, symbol);
        push_token(&mut out, &mut seen, id, None, KIND_OTHER);
    }
    out
}

fn body_tokens(context: &DecodeContext<'_>) -> Vec<AllowedToken> {
    let ret = context.contract.return_type.trim();
    let empty_return = ret.is_empty() || ret == "()" || ret == "void";
    let mut out = Vec::new();
    let mut seen = Vec::new();
    if empty_return {
        let id = token_for_text(context.tokenizer, "}");
        push_token(&mut out, &mut seen, id, None, KIND_OTHER);
        return out;
    }
    let id = token_for_text(context.tokenizer, "return ")
        .or_else(|| token_for_text(context.tokenizer, "return"))
        .or_else(|| token_for_text(context.tokenizer, "}"));
    push_token(&mut out, &mut seen, id, None, KIND_OTHER);
    out
}

fn completion_tokens(context: &DecodeContext<'_>, beam: &Beam) -> Vec<AllowedToken> {
    let operators = operator_tokens(context, beam);
    if !operators.is_empty() {
        return operators;
    }
    let mut out = Vec::new();
    let mut seen = Vec::new();
    let id = token_for_text(context.tokenizer, "}");
    push_token(&mut out, &mut seen, id, None, KIND_OTHER);
    out
}

pub(super) fn allowed_tokens(context: &DecodeContext<'_>, beam: &Beam) -> Vec<AllowedToken> {
    match beam.phase {
        Phase::Header => {
            let mut out = Vec::new();
            let mut seen = Vec::new();
            let id = token_for_text(context.tokenizer, "{");
            push_token(&mut out, &mut seen, id, None, KIND_OTHER);
            out
        }
        Phase::Body => body_tokens(context),
        Phase::Expr => operand_tokens(context, beam),
        Phase::AfterOperand => completion_tokens(context, beam),
        Phase::Done => Vec::new(),
    }
}
