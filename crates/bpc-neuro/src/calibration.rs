use crate::terminal_corpus::terminal_documents;
pub use crate::terminal_coverage::TerminalCoverage;
use crate::terminal_coverage::coverage_for;
use crate::{NeuroError, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 65_536;
pub const MAX_DOCS_PER_SOURCE: usize = 256;
const MAX_DEPTH: usize = 8;
const SKIP_DIRS: &[&str] = &[
    "target",
    ".git",
    ".bpc",
    "node_modules",
    "archive",
    "fuzz",
    "dist",
    "build",
];
const TERMINAL_LABELS: [&str; 8] = [
    "terminal/common",
    "terminal/linux-macos-commands",
    "terminal/windows-commands",
    "terminal/linux-paths",
    "terminal/macos-paths",
    "terminal/windows-paths",
    "terminal/shell-syntax",
    "terminal/diagnostics",
];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CalibrationSource {
    RustCompiler,
    StdBplus,
    RustSrc,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalibrationDoc {
    pub source: CalibrationSource,
    pub path: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SourceCounts {
    pub rust_compiler: usize,
    pub std_bplus: usize,
    pub rust_src: usize,
    pub terminal: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CalibrationSet {
    pub docs: Vec<CalibrationDoc>,
}

impl CalibrationSet {
    pub fn source_counts(&self) -> SourceCounts {
        let mut counts = SourceCounts::default();
        for doc in &self.docs {
            match doc.source {
                CalibrationSource::RustCompiler => counts.rust_compiler += 1,
                CalibrationSource::StdBplus => counts.std_bplus += 1,
                CalibrationSource::RustSrc => counts.rust_src += 1,
                CalibrationSource::Terminal => counts.terminal += 1,
            }
        }
        counts
    }

    pub fn terminal_coverage(&self) -> TerminalCoverage {
        coverage_for(&self.docs)
    }

    pub fn validate(&self) -> Result<TerminalCoverage> {
        let coverage = self.terminal_coverage();
        if !coverage.all_os_present() {
            return Err(NeuroError::Format(
                "terminal calibration must cover Windows, Linux and macOS".to_owned(),
            ));
        }
        Ok(coverage)
    }
}

pub fn terminal_calibration_docs() -> Vec<CalibrationDoc> {
    terminal_documents()
        .into_iter()
        .zip(TERMINAL_LABELS)
        .map(|(text, path)| CalibrationDoc {
            source: CalibrationSource::Terminal,
            path: path.to_owned(),
            text,
        })
        .collect()
}

fn skip_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

fn read_doc(path: &Path, source: CalibrationSource) -> Option<CalibrationDoc> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    Some(CalibrationDoc {
        source,
        path: path.display().to_string(),
        text,
    })
}

fn collect_dir(
    dir: &Path,
    extension: &str,
    source: CalibrationSource,
    out: &mut Vec<CalibrationDoc>,
    depth: usize,
) {
    let already = out.iter().filter(|doc| doc.source == source).count();
    if depth > MAX_DEPTH || already >= MAX_DOCS_PER_SOURCE {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        let already = out.iter().filter(|doc| doc.source == source).count();
        if already >= MAX_DOCS_PER_SOURCE {
            break;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if !skip_dir(name) {
                collect_dir(&path, extension, source, out, depth + 1);
            }
        } else if path.extension().and_then(|value| value.to_str()) == Some(extension)
            && let Some(doc) = read_doc(&path, source)
        {
            out.push(doc);
        }
    }
}

fn rust_src_candidates(root: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![root.join("rust-src")];
    if let Ok(path) = std::env::var("RUST_SRC_PATH") {
        candidates.push(PathBuf::from(path));
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let toolchains = Path::new(&home).join(".rustup").join("toolchains");
        if let Ok(entries) = fs::read_dir(toolchains) {
            let mut dirs: Vec<PathBuf> = entries
                .filter_map(std::result::Result::ok)
                .map(|entry| {
                    entry
                        .path()
                        .join("lib")
                        .join("rustlib")
                        .join("src")
                        .join("rust")
                        .join("library")
                })
                .collect();
            dirs.sort();
            candidates.extend(dirs);
        }
    }
    candidates
}

fn collect_terminal(root: &Path, docs: &mut Vec<CalibrationDoc>) {
    docs.extend(terminal_calibration_docs());
    for relative in [
        "terminal_calibration.log",
        ".bpc/terminal_calibration.log",
        "terminal_calibration/extra.log",
    ] {
        let path = root.join(relative);
        if path.is_file()
            && let Ok(text) = fs::read_to_string(&path)
            && crate::usize_to_u64(text.len()) <= MAX_FILE_BYTES
        {
            docs.push(CalibrationDoc {
                source: CalibrationSource::Terminal,
                path: path.display().to_string(),
                text,
            });
        }
    }
}

pub fn collect_workspace(root: &Path) -> CalibrationSet {
    let mut docs = Vec::new();
    collect_dir(
        &root.join("crates"),
        "rs",
        CalibrationSource::RustCompiler,
        &mut docs,
        0,
    );
    collect_dir(
        &root.join("std"),
        "bplus",
        CalibrationSource::StdBplus,
        &mut docs,
        0,
    );
    for candidate in rust_src_candidates(root) {
        collect_dir(&candidate, "rs", CalibrationSource::RustSrc, &mut docs, 0);
        if docs
            .iter()
            .any(|doc| doc.source == CalibrationSource::RustSrc)
        {
            break;
        }
    }
    collect_terminal(root, &mut docs);
    CalibrationSet { docs }
}
