use crate::ask_bridge::prepare;
use crate::brain_ask::{AskResult, GeneratedToken};
use crate::brain_ask_ops::chatml_prompt_with_system;
use crate::dispatch::{backend_label, plan};
use crate::native_ask_generate::generate_reply;
use crate::lobes::{LobeKind, lobe_control};
use crate::native_model::NativeModel;
use crate::truth_audit::AnswerProvenance;
use crate::{NeuroError, Result};
use std::path::Path;

pub fn native_complete(
    model: &NativeModel,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<AskResult> {
    if query.trim().is_empty() {
        return Err(NeuroError::Model("query must not be empty".to_owned()));
    }
    let prepared = prepare(root, query);
    let policy = prepared.policy.bind_vocabulary(&model.vocab);
    let templated = chatml_prompt_with_system(&prepared.system_prompt, query);
    let prompt_tokens = model.encode_text(&templated);
    if prompt_tokens.is_empty() {
        return Err(NeuroError::Model("query produced no tokens".to_owned()));
    }
    let control = lobe_control(&prepared.report.state_tensor, LobeKind::Speech);
    let decoder_base = model.sft_decoder.as_ref().map(|_| {
        crate::sft_decoder::features(
            &prepared.system_prompt,
            query,
            &prepared.report.state_tensor,
            policy.tempo,
            prepared.report.social.greeting_omission,
        )
    });
    let (generated, answer) = generate_reply(
        model,
        &prompt_tokens,
        &control,
        decoder_base.as_deref(),
        max_new,
        &policy,
    );
    let _conflict = crate::ask_bridge::audit_and_persist(
        root,
        query,
        &prepared.report,
        &answer,
        AnswerProvenance::Decoder,
    );
    let vault_nodes = prepared.vault_nodes;
    let grounding = prepared.grounding;
    let contract = prepared.report.contract;
    let dispatch = plan(1);
    let top: Vec<GeneratedToken> = generated
        .iter()
        .take(8)
        .map(|item| GeneratedToken {
            id: item.id,
            text: item.text.clone(),
            score: item.score,
        })
        .collect();
    Ok(AskResult {
        backend: backend_label(dispatch.backend),
        lanes: dispatch.lanes,
        context_tokens: prompt_tokens.len(),
        prompt_tokens,
        vault_nodes,
        grounding,
        contract,
        top,
        generated,
        answer,
    })
}
