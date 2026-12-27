use super::rules::rule_diagnostics_cached;
use super::{Checker, StrictAnalysis};
use crate::error::StrictError;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, Program};
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StrictCacheEntry {
    pub manifest: String,
    pub proven: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StrictCache {
    pub entries: BTreeMap<String, StrictCacheEntry>,
}

#[derive(Clone, Debug)]
pub struct StrictCacheOutcome {
    pub analysis: StrictAnalysis,
    pub entries: BTreeMap<String, StrictCacheEntry>,
}

pub fn check_strict_with_cache(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
    cache: Option<&StrictCache>,
    manifests: &BTreeMap<usize, String>,
) -> Result<StrictCacheOutcome, StrictError> {
    let mut reused: BTreeMap<usize, &StrictCacheEntry> = BTreeMap::new();
    let mut label_map: BTreeMap<usize, String> = BTreeMap::new();
    let mut position = 0_usize;
    for (index, item) in program.items().iter().enumerate() {
        if let ItemKind::Function(function) = &item.kind {
            let tag = format!("{}#{position}", function.name);
            position += 1;
            let Some(manifest) = manifests.get(&index) else {
                continue;
            };
            if let Some(entry) = cache.and_then(|cache| cache.entries.get(&tag))
                && &entry.manifest == manifest
            {
                reused.insert(index, entry);
            }
            label_map.insert(index, tag);
        }
    }
    let skipped: BTreeSet<usize> = reused.keys().copied().collect();
    let mut strict_checker = Checker::new(program, resolution, checked, file);
    strict_checker.run(&skipped);
    let mut diagnostics = strict_checker.errors;
    let (rule_diagnostics, _proven, item_proven) =
        rule_diagnostics_cached(program, resolution, checked, file, &skipped);
    diagnostics.extend(rule_diagnostics);
    if !diagnostics.is_empty() {
        return Err(StrictError::new(diagnostics));
    }
    let mut proven_indices: HashSet<ByteSpan> = HashSet::new();
    let mut entries = BTreeMap::new();
    for (index, item) in program.items().iter().enumerate() {
        if let Some(entry) = reused.get(&index) {
            for &(relative_start, relative_end) in &entry.proven {
                let start = item.span.start().saturating_add(relative_start);
                let end = item.span.start().saturating_add(relative_end);
                proven_indices.insert(ByteSpan::saturating_new(start, end));
            }
            if let Some(label) = label_map.get(&index) {
                entries.insert(label.clone(), (*entry).clone());
            }
            continue;
        }
        let mut relative_spans = Vec::new();
        for span in item_proven.get(&index).into_iter().flatten() {
            proven_indices.insert(*span);
            relative_spans.push((
                span.start().saturating_sub(item.span.start()),
                span.end().saturating_sub(item.span.start()),
            ));
        }
        if let (Some(label), Some(manifest)) = (label_map.get(&index), manifests.get(&index)) {
            entries.insert(
                label.clone(),
                StrictCacheEntry {
                    manifest: manifest.clone(),
                    proven: relative_spans,
                },
            );
        }
    }
    Ok(StrictCacheOutcome {
        analysis: StrictAnalysis { proven_indices },
        entries,
    })
}
