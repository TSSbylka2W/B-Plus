use crate::ask_bridge::{PreparedAsk, prepare};
use crate::ask_session::AskSession;
use crate::brain_ask::{AskResult, GeneratedToken};
use crate::brain_ask_ops::chatml_prompt_with_system;
use crate::dispatch::{backend_label, plan};
use crate::lobes::{LobeKind, lobe_control};
use crate::native_ask_generate::generate_reply;
use crate::native_model::NativeModel;
use crate::truth_audit::AnswerProvenance;
use crate::{NeuroError, Result};
use std::path::Path;

fn check_query(query: &str) -> Result<()> {
    if query.trim().is_empty() {
        return Err(NeuroError::Model("query must not be empty".to_owned()));
    }
    Ok(())
}

fn native_generate(
    model: &NativeModel,
    prepared: &PreparedAsk,
    query: &str,
    max_new: usize,
) -> Result<AskResult> {
    let policy = prepared.policy.clone().bind_vocabulary(&model.vocab);
    let templated = chatml_prompt_with_system(&prepared.system_prompt, query);
    let prompt_tokens = model.encode_text(&templated);
    if prompt_tokens.is_empty() {
        return Err(NeuroError::Model("query produced no tokens".to_owned()));
    }
    let control = lobe_control(&prepared.report.state_tensor, LobeKind::Speech);
    let feature_system = crate::sft_contract::runtime_contract(&prepared.report, &policy);
    let decoder_base = model.sft_decoder.as_ref().map(|_| {
        crate::sft_decoder::features(
            &feature_system,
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
        vault_nodes: prepared.vault_nodes,
        grounding: prepared.grounding.clone(),
        contract: prepared.report.contract.clone(),
        top,
        generated,
        answer,
    })
}

pub fn native_complete(
    model: &NativeModel,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<AskResult> {
    check_query(query)?;
    let prepared = prepare(root, query);
    let result = native_generate(model, &prepared, query, max_new)?;
    let _conflict = crate::ask_bridge::audit_and_persist(
        root,
        query,
        &prepared.report,
        &result.answer,
        AnswerProvenance::Decoder,
    );
    Ok(result)
}

pub fn native_complete_session(
    model: &NativeModel,
    root: &Path,
    session: &mut AskSession,
    query: &str,
    max_new: usize,
) -> Result<AskResult> {
    check_query(query)?;
    let prepared = session.prepare(root, query);
    let result = native_generate(model, &prepared, query, max_new)?;
    let _conflict = session.record_and_audit(
        root,
        query,
        &prepared.report,
        &result.answer,
        AnswerProvenance::Decoder,
    );
    Ok(result)
}
