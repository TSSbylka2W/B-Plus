use crate::senses::{SensoryEvent, SensoryKind};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

const MAX_SCAN_DEPTH: usize = 8;
const MAX_TRACKED_FILES: usize = 4096;
const MAX_COMPILER_EVENTS: usize = 32;
const MAX_MESSAGE_EVENTS: usize = 16;

fn clip(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

fn excluded_name(name: &str) -> bool {
    matches!(
        name,
        ".git" | ".bpc" | "target" | "node_modules" | "dist" | "vendor"
    )
}

fn tracked_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "rs" | "bplus" | "bp" | "toml" | "md"
            )
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileStamp {
    modified_millis: u64,
    bytes: u64,
}

fn file_stamp(metadata: &fs::Metadata) -> FileStamp {
    let modified_millis = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        });
    FileStamp {
        modified_millis,
        bytes: metadata.len(),
    }
}

fn scan_dir(root: &Path, dir: &Path, depth: usize, out: &mut BTreeMap<String, FileStamp>) {
    if depth > MAX_SCAN_DEPTH || out.len() >= MAX_TRACKED_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if excluded_name(&name) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            scan_dir(root, &path, depth.saturating_add(1), out);
            continue;
        }
        if !tracked_extension(&path) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let key = relative.to_string_lossy().replace('\\', "/");
        out.insert(key, file_stamp(&metadata));
    }
}

fn scan(root: &Path) -> BTreeMap<String, FileStamp> {
    let mut out = BTreeMap::new();
    scan_dir(root, root, 0, &mut out);
    out
}

fn diff_stamps(
    previous: &BTreeMap<String, FileStamp>,
    current: &BTreeMap<String, FileStamp>,
) -> Vec<SensoryEvent> {
    let mut events = Vec::new();
    for (path, stamp) in current {
        match previous.get(path) {
            None => events.push(SensoryEvent::new(
                SensoryKind::FileCreated,
                path.clone(),
                format!("bytes={}", stamp.bytes),
            )),
            Some(old) if old != stamp => events.push(SensoryEvent::new(
                SensoryKind::FileModified,
                path.clone(),
                format!("bytes={}", stamp.bytes),
            )),
            Some(_) => {}
        }
    }
    for path in previous.keys() {
        if !current.contains_key(path) {
            events.push(SensoryEvent::new(
                SensoryKind::FileRemoved,
                path.clone(),
                "removed",
            ));
        }
    }
    events
}

#[derive(Clone, Debug, Default)]
pub struct FileWatcher {
    tracked: BTreeMap<String, FileStamp>,
}

impl FileWatcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&mut self, root: &Path) -> Vec<SensoryEvent> {
        let current = scan(root);
        let events = diff_stamps(&self.tracked, &current);
        self.tracked = current;
        events
    }

    pub fn tracked_len(&self) -> usize {
        self.tracked.len()
    }
}

pub fn message_events(path: &str, text: &str) -> Vec<SensoryEvent> {
    let mut events = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if events.len() >= MAX_MESSAGE_EVENTS {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("anastasia") || lower.contains("// todo") {
            let detail = clip(line, 160);
            let location = format!("{path}:{}", index.saturating_add(1));
            events.push(SensoryEvent::new(
                SensoryKind::DirectMessage,
                location,
                detail,
            ));
        }
    }
    events
}

pub fn console_message(text: &str) -> SensoryEvent {
    SensoryEvent::new(SensoryKind::DirectMessage, "console", clip(text, 240))
}

pub fn build_event(detail: &str) -> SensoryEvent {
    SensoryEvent::new(SensoryKind::Build, "cargo", clip(detail, 160))
}

fn is_error_line(line: &str) -> bool {
    line.starts_with("error[") || line.starts_with("error:") || line.starts_with("bpc error")
}

pub fn compiler_events(output: &str) -> Vec<SensoryEvent> {
    let mut events: Vec<SensoryEvent> = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(location) = trimmed.strip_prefix("--> ") {
            if let Some(last) = events.last_mut()
                && last.path.is_empty()
            {
                last.path = clip(location, 120);
            }
            continue;
        }
        if events.len() < MAX_COMPILER_EVENTS && is_error_line(trimmed) {
            let mut event = SensoryEvent::new(
                SensoryKind::CompilerError,
                String::new(),
                clip(trimmed, 160),
            );
            event.priority = 90;
            events.push(event);
        }
    }
    events
}
