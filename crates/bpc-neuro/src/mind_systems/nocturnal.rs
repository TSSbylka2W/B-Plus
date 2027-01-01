use crate::Result;
use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;
use crate::senses::unix_millis;
use crate::truth_audit::{DeceptionConflict, audit_replay};
use crate::workspace_loop::GlobalWorkspace;
use bpc_vault::{LIFE_PREFIX, LifeEpisode, append_episode, timeline};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NightReplayReport {
    pub episodes: usize,
    pub replayed: usize,
    pub conflicts: usize,
    pub positive_updates: usize,
    pub negative_updates: usize,
    pub weight_updates: usize,
    pub vocabulary_tokens: usize,
    pub habit_boosts: usize,
    pub intuition_bias: i32,
    pub belief_revisions: usize,
    pub engineering_verified: usize,
    pub engineering_rejected: usize,
    pub dialogue_episodes: usize,
    pub cross_lobe_sync: bool,
}

fn story_of(body: &str) -> &str {
    body.split("story=").nth(1).map_or("", str::trim)
}

fn valence_of(body: &str) -> f32 {
    body.split_whitespace()
        .find_map(|part| part.strip_prefix("valence="))
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0)
        .clamp(-1.0, 1.0)
}

fn has_tag(node: &bpc_vault::Node, tag: &str) -> bool {
    node.tags.iter().any(|item| item == tag)
}

fn count_lobes(nodes: &[bpc_vault::Node], report: &mut NightReplayReport) {
    for node in nodes {
        if has_tag(node, "engineering_lobe") {
            if has_tag(node, "verified") {
                report.engineering_verified = report.engineering_verified.saturating_add(1);
            } else if has_tag(node, "rejected") {
                report.engineering_rejected = report.engineering_rejected.saturating_add(1);
            }
        } else if !has_tag(node, "anastasia_state") {
            report.dialogue_episodes = report.dialogue_episodes.saturating_add(1);
        }
    }
}

fn failed_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "error[",
        "panic",
        "failed",
        "ошиб",
        "сломан",
        "не работает",
        "corroded",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn replay_node(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    story: &str,
    valence: f32,
    error_evidence: &str,
    report: &mut NightReplayReport,
    seen: &mut BTreeMap<u32, u32>,
) -> Option<DeceptionConflict> {
    let tokens = tokenizer.encode(story);
    if tokens.len() < 2 {
        return None;
    }
    let conflict = audit_replay(story, error_evidence);
    let mut revision = None;
    let (reward, matched_conflict) = if let Some(record) = &conflict {
        report.conflicts = report.conflicts.saturating_add(1);
        report.belief_revisions = report.belief_revisions.saturating_add(1);
        revision = Some(record.clone());
        (-record.severity_milli.max(300), true)
    } else if failed_text(story) || valence < -0.25 {
        (-320, false)
    } else {
        let scaled_value = format!("{:.0}", valence.max(0.0) * 320.0)
            .parse::<i32>()
            .unwrap_or(0);
        ((220 + scaled_value).clamp(200, 620), false)
    };
    let split = tokens.len() / 2;
    let (context, chosen) = tokens.split_at(split);
    let repeated = chosen
        .iter()
        .filter(|token| seen.contains_key(token))
        .count();
    let habit_bonus = if repeated > 0 { 60 } else { 0 };
    let signed = reward + reward.signum() * habit_bonus;
    let updates = model.apply_context_reward(context, chosen, signed);
    let lr = signed / 2;
    let associative = model.associative_update(context, chosen.first().copied().unwrap_or(0), lr);
    report.weight_updates = report.weight_updates.saturating_add(updates + associative);
    report.habit_boosts = report
        .habit_boosts
        .saturating_add(usize::from(repeated > 0));
    report.intuition_bias = report.intuition_bias.saturating_add(signed / 10);
    report.vocabulary_tokens = report.vocabulary_tokens.saturating_add(tokens.len());
    if matched_conflict {
        report.negative_updates = report
            .negative_updates
            .saturating_add(usize::from(updates + associative > 0));
    } else if signed > 0 {
        report.positive_updates = report
            .positive_updates
            .saturating_add(usize::from(updates + associative > 0));
    } else {
        report.negative_updates = report
            .negative_updates
            .saturating_add(usize::from(updates + associative > 0));
    }
    for token in chosen {
        let entry = seen.entry(*token).or_insert(0);
        *entry = entry.saturating_add(1);
    }
    revision
}

fn record_belief_revision(root: &Path, conflict: &DeceptionConflict) {
    let summary = format!(
        "пересмотр прежнего вывода: было «{}», но новый опыт показывает «{}» (источник: {})",
        conflict.claim, conflict.reality, conflict.source
    );
    let mut episode = LifeEpisode::new(unix_millis(), -0.35, 0.45, "belief_revision", summary);
    episode.tags.push("belief_revision".to_owned());
    episode.tags.push("night_replay".to_owned());
    let _ = append_episode(root, &episode);
}

pub fn replay_night(
    root: &Path,
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
) -> NightReplayReport {
    let mut report = NightReplayReport::default();
    let nodes: Vec<_> = timeline(root, 48)
        .into_iter()
        .filter(|node| node.id.starts_with(LIFE_PREFIX))
        .filter(|node| !node.body.contains("context=anastasia_state"))
        .filter(|node| !node.body.contains("context=dmn_night_replay"))
        .collect();
    report.episodes = nodes.len();
    count_lobes(&nodes, &mut report);
    let error_evidence: String = nodes
        .iter()
        .map(|node| story_of(&node.body))
        .filter(|story| failed_text(story))
        .take(4)
        .collect::<Vec<&str>>()
        .join(" | ");
    let mut seen: BTreeMap<u32, u32> = BTreeMap::new();
    for node in &nodes {
        let story = story_of(&node.body);
        if story.is_empty() {
            continue;
        }
        report.replayed = report.replayed.saturating_add(1);
        let reality = if error_evidence.is_empty() {
            story
        } else {
            error_evidence.as_str()
        };
        if let Some(conflict) = replay_node(
            model,
            tokenizer,
            story,
            valence_of(&node.body),
            reality,
            &mut report,
            &mut seen,
        ) {
            record_belief_revision(root, &conflict);
        }
    }
    report.cross_lobe_sync = report.weight_updates > 0
        && (report.engineering_verified > 0 || report.dialogue_episodes > 0);
    report
}

fn record_report(root: &Path, report: &NightReplayReport, now_millis: u64) {
    let summary = format!(
        "episodes={} replayed={} conflicts={} positive={} negative={} updates={} vocab={} habits={} intuition={} revisions={} engineering_verified={} engineering_rejected={} dialogue={} synced={}",
        report.episodes,
        report.replayed,
        report.conflicts,
        report.positive_updates,
        report.negative_updates,
        report.weight_updates,
        report.vocabulary_tokens,
        report.habit_boosts,
        report.intuition_bias,
        report.belief_revisions,
        report.engineering_verified,
        report.engineering_rejected,
        report.dialogue_episodes,
        report.cross_lobe_sync
    );
    let valence = if report.conflicts > 0 { -0.25 } else { 0.35 };
    let mut episode = LifeEpisode::new(now_millis, valence, 0.35, "dmn_night_replay", summary);
    episode.tags.push("night_replay".to_owned());
    episode.tags.push("dmn".to_owned());
    episode.tags.push("self_modification".to_owned());
    let _ = append_episode(root, &episode);
}

pub fn nocturnal_cycle(
    root: &Path,
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    now_millis: u64,
) -> Result<NightReplayReport> {
    let report = replay_night(root, model, tokenizer);
    if report.weight_updates > 0 {
        model.save_for_root(root)?;
    }
    record_report(root, &report, now_millis);
    Ok(report)
}

impl GlobalWorkspace {
    pub fn night_replay(&mut self, root: &Path, now_millis: u64) -> Result<NightReplayReport> {
        let mut model = match BrainModel::load_for_root(root) {
            Ok(loaded) => loaded,
            Err(_) => BrainModel::new(BrainShape::new(256, 2)?)?,
        };
        let tokenizer = CodeTokenizer::seeded();
        nocturnal_cycle(root, &mut model, &tokenizer, now_millis)
    }
}
