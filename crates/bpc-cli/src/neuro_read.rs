use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::pretrain::collect_text_files;
use bpc_vault::{LifeEpisode, append_episode};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CHUNK_CHARS: usize = 300;
const MIN_CHUNK_CHARS: usize = 30;

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn char_count(text: &str) -> usize {
    text.chars().count()
}

fn split_chunks(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n");
    let mut out = Vec::new();
    for paragraph in normalized.split("\n\n") {
        let cleaned: String = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        if char_count(&cleaned) < MIN_CHUNK_CHARS {
            continue;
        }
        let mut current = String::new();
        for word in cleaned.split(' ') {
            let projected =
                char_count(&current) + char_count(word) + usize::from(!current.is_empty());
            if projected > MAX_CHUNK_CHARS && !current.is_empty() {
                if char_count(&current) >= MIN_CHUNK_CHARS {
                    out.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if char_count(&current) >= MIN_CHUNK_CHARS {
            out.push(current);
        }
    }
    out
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("book")
        .to_owned()
}

fn collect_episodes(files: &[std::path::PathBuf], limit: usize) -> Vec<(String, String)> {
    let mut episodes = Vec::new();
    for file in files {
        if episodes.len() >= limit {
            break;
        }
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let stem = file_stem(file);
        for chunk in split_chunks(&text) {
            if episodes.len() >= limit {
                break;
            }
            episodes.push((stem.clone(), chunk));
        }
    }
    episodes
}

fn render(
    files: usize,
    stored: usize,
    rejected: usize,
    night: Option<bpc_neuro::mind_systems::nocturnal::NightReplayReport>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro read: files={} episodes={} rejected={} replay={}",
        files,
        stored,
        rejected,
        night.is_some()
    );
    if let Some(report) = night {
        let _ = writeln!(
            out,
            "night: episodes={} replayed={} conflicts={} positive={} negative={} updates={} vocab={} revisions={}",
            report.episodes,
            report.replayed,
            report.conflicts,
            report.positive_updates,
            report.negative_updates,
            report.weight_updates,
            report.vocabulary_tokens,
            report.belief_revisions
        );
    }
    out
}

pub fn run(path: &str, limit: usize, replay: bool) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let target = Path::new(path);
    if !target.exists() {
        return Err(CliError::Runtime(format!(
            "neuro read: path does not exist: {path}"
        )));
    }
    let files = collect_text_files(target);
    let episodes = collect_episodes(&files, limit);
    let now = unix_millis();
    let mut stored = 0_usize;
    let mut rejected = 0_usize;
    for (index, (stem, chunk)) in episodes.iter().enumerate() {
        let offset = u64::try_from(index).unwrap_or(0);
        let stamp = now.saturating_add(offset);
        let mut episode = LifeEpisode::new(stamp, 0.2, 0.35, format!("read {stem}"), chunk.clone());
        episode.tags.push("read".to_owned());
        episode.tags.push("book".to_owned());
        match append_episode(&root, &episode) {
            Ok(_) => stored = stored.saturating_add(1),
            Err(_) => rejected = rejected.saturating_add(1),
        }
    }
    let night = if replay && stored > 0 {
        let mut workspace = bpc_neuro::workspace::GlobalWorkspace::new();
        workspace.night_replay(&root, now).ok()
    } else {
        None
    };
    let text = render(files.len(), stored, rejected, night);
    write_stdout(text.as_bytes()).map(|()| 0)
}
