use super::{Beam, DECODE_MAX_TOKENS, DecodeContext, Phase};
use crate::compiler_axes::{AXIS_CONTRACT, CompilerAxes};
use crate::decoder_guard::{
    Contract, literal_candidates, operator_for, prefix_accepts, type_compatible,
};
use crate::spiking_attention::{KV_QUANTUM, hash_word};
use crate::usize_to_u32;

fn numeric_type(text: &str) -> bool {
    matches!(
        text,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize"
    )
}

fn comparable(param_type: &str, return_type: &str) -> bool {
    type_compatible(param_type, return_type)
        || (return_type.trim() == "bool" && numeric_type(param_type.trim()))
}

fn candidate_pieces(beam: &Beam, contract: &Contract) -> Vec<(String, Option<usize>)> {
    let ret = contract.return_type.trim();
    let empty_return = ret.is_empty() || ret == "()" || ret == "void";
    match beam.phase {
        Phase::Header => vec![("{".to_owned(), None)],
        Phase::Body => {
            if empty_return {
                vec![("}".to_owned(), None)]
            } else {
                vec![("return ".to_owned(), None)]
            }
        }
        Phase::Expr => {
            let mut out = Vec::new();
            for (index, (name, ty)) in contract.params.iter().enumerate() {
                let unused = beam.used.get(index).copied() == Some(false);
                if unused && comparable(ty, ret) {
                    out.push((name.clone(), Some(index)));
                }
            }
            if out.is_empty() && beam.used.iter().all(|flag| !*flag) {
                for literal in literal_candidates(ret) {
                    out.push(((*literal).to_owned(), None));
                }
            }
            if out.is_empty() {
                out.push(("}".to_owned(), None));
            }
            out
        }
        Phase::AfterOperand => {
            let unused = contract.params.iter().enumerate().any(|(index, (_, ty))| {
                beam.used.get(index).copied() == Some(false) && comparable(ty, ret)
            });
            if unused {
                vec![(operator_for(ret).to_owned(), None)]
            } else {
                vec![("}".to_owned(), None)]
            }
        }
        Phase::Done => Vec::new(),
    }
}

fn score_piece(
    context: &DecodeContext<'_>,
    beam: &Beam,
    piece: &str,
    token: u32,
    step: usize,
) -> i64 {
    let base = i64::from(context.brain.transition_score(&beam.tokens, token)) * 4;
    let attention = i64::from(
        context
            .state
            .readout(context.batch_index, AXIS_CONTRACT, token),
    ) / i64::from(KV_QUANTUM.saturating_mul(2));
    let axes = i64::from(beam.axes.axis_readout(AXIS_CONTRACT, token) & 63) / 4;
    let param_bonus = i64::try_from(
        context
            .contract
            .params
            .iter()
            .filter(|(name, _)| name == piece)
            .count(),
    )
    .unwrap_or(0)
    .saturating_mul(40);
    let structural_bonus = match piece {
        "{" => 16_i64,
        "return " => 12_i64,
        "}" => 8_i64,
        _ if piece == operator_for(&context.contract.return_type) => 10_i64,
        _ => 0_i64,
    };
    let noise_seed =
        context.seed ^ hash_word(token ^ usize_to_u32(step).wrapping_mul(2_654_435_761));
    let noise = i64::from(hash_word(noise_seed) & 63);
    base.saturating_add(attention)
        .saturating_add(axes)
        .saturating_add(param_bonus)
        .saturating_add(structural_bonus)
        .saturating_add(noise)
}

fn choose_candidate(context: &DecodeContext<'_>, beam: &mut Beam, step: usize) -> bool {
    let candidates = candidate_pieces(beam, context.contract);
    let mut best: Option<(i64, String, Option<usize>, u32)> = None;
    for (piece, param_index) in candidates {
        let proposed = format!("{}{}", beam.text, piece);
        if !prefix_accepts(context.language, &proposed) {
            continue;
        }
        let ids = context.tokenizer.encode(&piece);
        let Some(&first) = ids.first() else {
            continue;
        };
        let score = score_piece(context, beam, &piece, first, step);
        let replace = best
            .as_ref()
            .is_none_or(|(best_score, _, _, _)| score > *best_score);
        if replace {
            best = Some((score, piece, param_index, first));
        }
    }
    let Some((_, piece, param_index, first)) = best else {
        beam.phase = Phase::Done;
        return false;
    };
    let ids = context.tokenizer.encode(&piece);
    beam.tokens.extend(ids);
    beam.text.push_str(&piece);
    beam.axes.observe_text(&piece, first);
    if let Some(index) = param_index
        && let Some(flag) = beam.used.get_mut(index)
    {
        *flag = true;
    }
    beam.phase = match (beam.phase, piece.as_str()) {
        (Phase::Header, "{") => Phase::Body,
        (Phase::Body | Phase::Expr | Phase::AfterOperand, "}") => Phase::Done,
        (Phase::Body, "return ") | (Phase::AfterOperand, _) => Phase::Expr,
        (Phase::Expr, _) => Phase::AfterOperand,
        (phase, _) => phase,
    };
    true
}

pub(super) fn decode_one(context: &DecodeContext<'_>) -> String {
    let mut beam = Beam::new(
        context.prompt_tokens.to_vec(),
        context.prompt_text.to_owned(),
        context.contract,
    );
    beam.axes = CompilerAxes::from_signature(context.prompt_text, context.task_text);
    for step in 0..DECODE_MAX_TOKENS {
        if beam.phase == Phase::Done || !choose_candidate(context, &mut beam, step) {
            break;
        }
    }
    let mut text = beam.text;
    if context.language == crate::verify_pool_types::CodeLanguage::Rust {
        text = text.replace("return ", "    ");
    }
    if beam.phase != Phase::Done && !text.ends_with('}') {
        text.push_str("\n}\n");
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}
