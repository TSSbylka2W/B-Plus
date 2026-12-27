use crate::check_cache::FingerprintSnapshot;
use crate::check_cache_sha256::{digest, hex};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const SCHEMA: &str = "bpc-check-cache/2";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StoredEntry {
    pub label: String,
    pub digest: String,
    pub proven: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StoredCache {
    pub schema: String,
    pub compiler: String,
    pub environment: String,
    pub entries: Vec<StoredEntry>,
}

impl StoredCache {
    pub fn matches(&self, snapshot: &FingerprintSnapshot) -> bool {
        if self.schema != SCHEMA
            || self.compiler != snapshot.compiler
            || self.environment != snapshot.environment
            || self.entries.len() != snapshot.functions.len()
        {
            return false;
        }
        self.entries
            .iter()
            .zip(&snapshot.functions)
            .all(|(entry, function)| {
                entry.label == function.label && entry.digest == function.digest
            })
    }
}

pub fn read(path: &Path) -> Option<StoredCache> {
    let text = fs::read_to_string(path).ok()?;
    let checksum_start = text.rfind("checksum ")?;
    let (payload, checksum_line) = text.split_at(checksum_start);
    let expected = checksum_line
        .strip_prefix("checksum ")
        .and_then(|line| line.strip_suffix('\n'))?;
    if expected != hex(&digest(payload.as_bytes())) {
        return None;
    }
    parse_payload(payload)
}

pub fn is_fresh(path: &Path, snapshot: &FingerprintSnapshot) -> bool {
    read(path).is_some_and(|cache| cache.matches(snapshot))
}

#[cfg(test)]
pub fn write(path: &Path, snapshot: &FingerprintSnapshot) -> bool {
    write_with_proven(path, snapshot, &BTreeMap::new())
}

pub fn write_with_proven(
    path: &Path,
    snapshot: &FingerprintSnapshot,
    proven: &BTreeMap<String, Vec<(u32, u32)>>,
) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    let text = serialize(snapshot, proven);
    let temp_path = path.with_extension(format!("tmp-{}", std::process::id()));
    if fs::write(&temp_path, text.as_bytes()).is_err() {
        return false;
    }
    if fs::rename(&temp_path, path).is_ok() {
        return true;
    }
    if path.exists() {
        if fs::remove_file(path).is_err() {
            let _ = fs::remove_file(&temp_path);
            return false;
        }
        if fs::rename(&temp_path, path).is_ok() {
            return true;
        }
    }
    let _ = fs::remove_file(&temp_path);
    false
}

fn serialize(snapshot: &FingerprintSnapshot, proven: &BTreeMap<String, Vec<(u32, u32)>>) -> String {
    let mut output = String::new();
    let _ = writeln!(output, "schema {SCHEMA}");
    let _ = writeln!(output, "compiler {}", snapshot.compiler);
    let _ = writeln!(output, "environment {}", snapshot.environment);
    let _ = writeln!(output, "count {}", snapshot.functions.len());
    for function in &snapshot.functions {
        let spans = proven.get(&function.label).map_or(&[][..], Vec::as_slice);
        let _ = write!(
            output,
            "entry {} {} {}",
            hex(function.label.as_bytes()),
            function.digest,
            spans.len()
        );
        for (start, end) in spans {
            let _ = write!(output, " {start}:{end}");
        }
        output.push('\n');
    }
    let checksum = hex(&digest(output.as_bytes()));
    let _ = writeln!(output, "checksum {checksum}");
    output
}

fn parse_payload(payload: &str) -> Option<StoredCache> {
    let mut lines = payload.lines();
    let schema = lines.next()?.strip_prefix("schema ")?.to_owned();
    let compiler = lines.next()?.strip_prefix("compiler ")?.to_owned();
    let environment = lines.next()?.strip_prefix("environment ")?.to_owned();
    let count: usize = lines.next()?.strip_prefix("count ")?.parse().ok()?;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let mut fields = lines.next()?.split(' ');
        if fields.next()? != "entry" {
            return None;
        }
        let label = String::from_utf8(decode_hex(fields.next()?)?).ok()?;
        let digest = fields.next()?.to_owned();
        let proven_count: usize = fields.next()?.parse().ok()?;
        let mut proven = Vec::with_capacity(proven_count);
        for _ in 0..proven_count {
            let (start, end) = fields.next()?.split_once(':')?;
            proven.push((start.parse().ok()?, end.parse().ok()?));
        }
        if fields.next().is_some() {
            return None;
        }
        entries.push(StoredEntry {
            label,
            digest,
            proven,
        });
    }
    if lines.next().is_some() {
        return None;
    }
    Some(StoredCache {
        schema,
        compiler,
        environment,
        entries,
    })
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        output.push((high << 4) | low);
    }
    Some(output)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}
