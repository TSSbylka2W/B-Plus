use crate::meta_observer::{AUTO_CONTEXT, AUTO_PREFIX, MetaObserver, SelfChapter};
use bpc_vault::{LifeEpisode, append_episode, timeline};
use std::path::Path;

fn narrative(chapter: &SelfChapter) -> String {
    let valence =
        f32::from(i16::try_from(chapter.valence_milli.clamp(-1000, 1000)).unwrap_or(0)) / 1000.0;
    let energy =
        f32::from(u16::try_from(chapter.energy_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    format!(
        "Автобиография: {} {} (валентность {:.2}, энергия {:.2})",
        chapter.title, chapter.summary, valence, energy
    )
}

impl MetaObserver {
    pub fn persist_chapter(&self, root: &Path, chapter: &SelfChapter) -> Result<(), String> {
        let valence =
            f32::from(i16::try_from(chapter.valence_milli.clamp(-1000, 1000)).unwrap_or(0))
                / 1000.0;
        let energy =
            f32::from(u16::try_from(chapter.energy_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
        let mut episode = LifeEpisode::new(
            chapter.at_millis,
            valence,
            energy,
            AUTO_CONTEXT,
            narrative(chapter),
        );
        episode.tags.push("autobiography".to_owned());
        append_episode(root, &episode).map(|_| ())
    }
}

pub fn recall_autobiography(root: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    if limit == 0 {
        return out;
    }
    for node in timeline(root, 256) {
        if !node.id.starts_with(AUTO_PREFIX) {
            continue;
        }
        if !node.body.contains(AUTO_CONTEXT) {
            continue;
        }
        if let Some(story) = node.body.split("story=").nth(1) {
            let text = story.trim();
            if !text.is_empty() {
                out.push(text.to_owned());
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out
}

pub fn autobiography_grounding(root: &Path) -> String {
    let chapters = recall_autobiography(root, 3);
    if chapters.is_empty() {
        return String::new();
    }
    format!("autobiography: {}", chapters.join(" | "))
}
