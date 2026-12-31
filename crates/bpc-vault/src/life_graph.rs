use crate::model::{Node, Vault};
use crate::note_gate::{MAX_NOTE_CHARS, validate_note};
use crate::sync::write_index_file;
use crate::workspace::{build_vault, default_index_path};
use std::path::Path;

pub const LIFE_LAYER: u8 = 7;
pub const LIFE_PREFIX: &str = "mem-life-";
pub const LIFE_TITLE: &str = "Life episode";

#[derive(Clone, Debug, PartialEq)]
pub struct LifeEpisode {
    pub timestamp_millis: u64,
    pub valence: f32,
    pub energy: f32,
    pub salience: f32,
    pub context: String,
    pub summary: String,
    pub tags: Vec<String>,
}

impl LifeEpisode {
    pub fn new(
        timestamp_millis: u64,
        valence: f32,
        energy: f32,
        context: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            timestamp_millis,
            valence: valence.clamp(-1.0, 1.0),
            energy: energy.clamp(0.0, 1.0),
            salience: 0.5,
            context: context.into(),
            summary: summary.into(),
            tags: vec!["life".to_owned(), "episodic".to_owned()],
        }
    }
}

fn hash_text(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn is_ecode(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.len() >= 5
        && matches!(bytes.first(), Some(b'e' | b'E'))
        && bytes.get(1) == Some(&b'0')
        && bytes.iter().skip(2).all(u8::is_ascii_digit)
}

fn sanitize(text: &str) -> String {
    let mut out = String::new();
    for raw in text.split_whitespace() {
        let token = raw.trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
        let lower = token.to_ascii_lowercase();
        if token.is_empty()
            || token.contains('/')
            || token.contains('\\')
            || token.contains('`')
            || lower == "fn"
            || lower == "agents"
        {
            continue;
        }
        if is_ecode(token) {
            out.push_str("ошибка ");
            continue;
        }
        out.push_str(token);
        out.push(' ');
    }
    out.trim().to_owned()
}

fn clip_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn episode_body(episode: &LifeEpisode) -> String {
    let context = clip_chars(&sanitize(&episode.context), 80);
    let summary = clip_chars(&sanitize(&episode.summary), 340);
    let body = format!(
        "time={} valence={:.2} energy={:.2} salience={:.2} context={} story={}",
        episode.timestamp_millis,
        episode.valence,
        episode.energy,
        episode.salience,
        context,
        summary
    );
    clip_chars(&body, MAX_NOTE_CHARS).trim().to_owned()
}

fn fallback_body(episode: &LifeEpisode) -> String {
    format!(
        "time={} valence={:.2} energy={:.2} salience={:.2} context=life story=personal event",
        episode.timestamp_millis, episode.valence, episode.energy, episode.salience
    )
}

pub fn build_episode_node(episode: &LifeEpisode) -> Node {
    let body = episode_body(episode);
    let suffix = hash_text(&body) % 1_000_000_000;
    let id = format!("{LIFE_PREFIX}{}-{suffix:09}", episode.timestamp_millis);
    let mut tag_names: Vec<String> = vec![
        "memory".to_owned(),
        "life".to_owned(),
        "episodic".to_owned(),
    ];
    for tag in &episode.tags {
        let replaced = tag.replace(' ', "_");
        let clean = clip_chars(&sanitize(&replaced), 24);
        if !clean.is_empty() && !tag_names.iter().any(|known| known == &clean) {
            tag_names.push(clean);
        }
    }
    let tag_refs: Vec<&str> = tag_names.iter().map(String::as_str).collect();
    let mut node = Node::new(&id, LIFE_LAYER, LIFE_TITLE, &tag_refs, &body);
    node.stamp = episode.timestamp_millis / 1000;
    node
}

pub fn append_episode(root: &Path, episode: &LifeEpisode) -> Result<Node, String> {
    let mut vault = load_or_build(root);
    let _ = vault.ensure_root();
    let mut node = build_episode_node(episode);
    if validate_note(root, &vault, &node.body).is_err() {
        node.body = fallback_body(episode);
    }
    if validate_note(root, &vault, &node.body).is_err() {
        return Err("rejected: episodic note failed vault validation".to_owned());
    }
    if !vault.insert(node.clone()) {
        return Err(format!("cannot insert life episode `{}`", node.id));
    }
    save_vault(root, &vault)?;
    Ok(node)
}

pub fn load_or_build(root: &Path) -> Vault {
    crate::index_cache::load_index_shared(root)
        .map_or_else(|_| build_vault(root), |vault| (*vault).clone())
}

pub fn load_shared(root: &Path) -> std::sync::Arc<Vault> {
    crate::index_cache::load_index_shared(root)
        .unwrap_or_else(|_| std::sync::Arc::new(build_vault(root)))
}

pub fn save_vault(root: &Path, vault: &Vault) -> Result<(), String> {
    write_index_file(&default_index_path(root), &vault.to_bytes())
}

pub fn parse_metric(body: &str, key: &str) -> Option<f32> {
    let start = body.find(key)?;
    let rest = &body[start.saturating_add(key.len())..];
    rest.split_whitespace().next()?.parse::<f32>().ok()
}

pub fn parse_valence(body: &str) -> f32 {
    parse_metric(body, "valence=")
        .unwrap_or(0.0)
        .clamp(-1.0, 1.0)
}

pub fn replace_metric(body: &str, key: &str, value: f32) -> String {
    let formatted = format!("{key}{value:.2}");
    let mut parts: Vec<String> = Vec::new();
    for token in body.split_whitespace() {
        if token.starts_with(key) {
            parts.push(formatted.clone());
        } else {
            parts.push(token.to_owned());
        }
    }
    parts.join(" ")
}
