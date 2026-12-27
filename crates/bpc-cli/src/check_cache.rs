use crate::check_cache_canonical::{body_digest, collect_item_references, interface_digest};
use crate::check_cache_sha256::{digest, hex};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{ItemKind, Program};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const FUNCTION_DOMAIN: &[u8] = b"bpc-check-function/1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionFingerprint {
    pub(crate) label: String,
    pub(crate) digest: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FingerprintSnapshot {
    pub(crate) compiler: String,
    pub(crate) environment: String,
    pub(crate) functions: Vec<FunctionFingerprint>,
}

impl FingerprintSnapshot {
    pub(crate) fn build(program: &Program, file: &str) -> Self {
        let items = program.items();
        let compiler = env!("CARGO_PKG_VERSION").to_owned();
        let environment = environment_digest(program, file, &compiler);
        let function_indices: Vec<usize> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match &item.kind {
                ItemKind::Function(_) => Some(index),
                _ => None,
            })
            .collect();
        let function_names: Vec<&str> = function_indices
            .iter()
            .filter_map(|index| items.get(*index))
            .filter_map(|item| match &item.kind {
                ItemKind::Function(function) => Some(function.name.as_str()),
                _ => None,
            })
            .collect();
        let mut name_positions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (position, name) in function_names.iter().enumerate() {
            name_positions.entry(*name).or_default().push(position);
        }
        let mut references: Vec<BTreeSet<usize>> = Vec::with_capacity(function_indices.len());
        for item_index in &function_indices {
            let mut dependencies = BTreeSet::new();
            if let Some(item) = items.get(*item_index) {
                for reference in collect_item_references(item) {
                    if let Some(positions) = name_positions.get(reference.as_str()) {
                        dependencies.extend(positions.iter().copied());
                    }
                }
            }
            references.push(dependencies);
        }
        let mut functions = Vec::with_capacity(function_indices.len());
        for position in 0..function_indices.len() {
            let Some(name) = function_names.get(position) else {
                continue;
            };
            let closure = dependency_closure(position, &references);
            let mut material = Vec::new();
            material.extend_from_slice(FUNCTION_DOMAIN);
            material.push(0);
            material.extend_from_slice(environment.as_bytes());
            for dependency in closure {
                let Some(dependency_name) = function_names.get(dependency) else {
                    continue;
                };
                let Some(item_index) = function_indices.get(dependency) else {
                    continue;
                };
                let Some(item) = items.get(*item_index) else {
                    continue;
                };
                material.push(0);
                material.extend_from_slice(dependency_name.as_bytes());
                material.push(0);
                material.extend_from_slice(body_digest(item).as_bytes());
            }
            functions.push(FunctionFingerprint {
                label: format!("{name}#{position}"),
                digest: hex(&digest(&material)),
            });
        }
        Self {
            compiler,
            environment,
            functions,
        }
    }

    pub(crate) fn manifests_by_item(&self, program: &Program) -> BTreeMap<usize, String> {
        let mut manifests = BTreeMap::new();
        let mut position = 0;
        for (index, item) in program.items().iter().enumerate() {
            if matches!(&item.kind, ItemKind::Function(_)) {
                if let Some(function) = self.functions.get(position) {
                    manifests.insert(index, function.digest.clone());
                }
                position += 1;
            }
        }
        manifests
    }
}

pub fn check_source(source: &str, file: &str) -> Result<(), Vec<Diagnostic>> {
    check_source_with_root(source, file, default_cache_root())
}

pub fn check_source_with_root(
    source: &str,
    file: &str,
    cache_root: Option<PathBuf>,
) -> Result<(), Vec<Diagnostic>> {
    let program = bpc_parser::load_program(source, file)?;
    let snapshot = FingerprintSnapshot::build(&program, file);
    let cache_path = cache_root.map(|root| cache_path_for(file, &root));
    if let Some(path) = &cache_path
        && crate::check_cache_store::is_fresh(path, &snapshot)
    {
        return Ok(());
    }
    let resolution = crate::pipeline::resolve_parsed(&program, file)?;
    let cached = cache_path
        .as_deref()
        .and_then(|path| reusable_strict_cache(&snapshot, path));
    let manifests = snapshot.manifests_by_item(&program);
    let outcome = crate::pipeline::check_resolved_with_cache(
        &program,
        &resolution,
        file,
        cached.as_ref(),
        &manifests,
    )?;
    crate::pipeline::lower_resolved(
        &program,
        &resolution,
        &outcome.checked,
        &outcome.analysis,
        file,
    )?;
    if let Some(path) = &cache_path {
        let proven = proven_by_label(&outcome.entries);
        let _ = crate::check_cache_store::write_with_proven(path, &snapshot, &proven);
    }
    Ok(())
}

fn reusable_strict_cache(
    snapshot: &FingerprintSnapshot,
    path: &Path,
) -> Option<bpc_strict::StrictCache> {
    let stored = crate::check_cache_store::read(path)?;
    if stored.schema != crate::check_cache_store::SCHEMA
        || stored.compiler != snapshot.compiler
        || stored.environment != snapshot.environment
    {
        return None;
    }
    let mut entries = BTreeMap::new();
    for function in &snapshot.functions {
        let Some(found) = stored
            .entries
            .iter()
            .find(|entry| entry.label == function.label && entry.digest == function.digest)
        else {
            continue;
        };
        entries.insert(
            function.label.clone(),
            bpc_strict::StrictCacheEntry {
                manifest: function.digest.clone(),
                proven: found.proven.clone(),
            },
        );
    }
    Some(bpc_strict::StrictCache { entries })
}

fn proven_by_label(
    entries: &BTreeMap<String, bpc_strict::StrictCacheEntry>,
) -> BTreeMap<String, Vec<(u32, u32)>> {
    entries
        .iter()
        .map(|(label, entry)| (label.clone(), entry.proven.clone()))
        .collect()
}

fn default_cache_root() -> Option<PathBuf> {
    if let Some(directory) = std::env::var_os("BPC_CACHE_DIR")
        && !directory.is_empty()
    {
        return Some(PathBuf::from(directory));
    }
    std::env::current_dir()
        .ok()
        .map(|directory| directory.join("target").join("bpc-cache"))
}

fn cache_path_for(file: &str, root: &Path) -> PathBuf {
    let resolved = fs::canonicalize(file).unwrap_or_else(|_| PathBuf::from(file));
    let key = hex(&digest(resolved.to_string_lossy().as_bytes()));
    root.join("check").join(format!("{key}.cache"))
}

fn environment_digest(program: &Program, file: &str, compiler: &str) -> String {
    let interface = interface_digest(program, file, compiler);
    let material = format!("{interface}\0{}", runtime_identity());
    hex(&digest(material.as_bytes()))
}

fn runtime_identity() -> String {
    let metadata = std::env::current_exe()
        .ok()
        .and_then(|path| fs::metadata(path).ok());
    let length = metadata.as_ref().map_or(0, fs::Metadata::len);
    let modified = metadata
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    format!("{length}:{modified}")
}

fn dependency_closure(start: usize, references: &[BTreeSet<usize>]) -> BTreeSet<usize> {
    let mut closure = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(position) = stack.pop() {
        if !closure.insert(position) {
            continue;
        }
        if let Some(next) = references.get(position) {
            stack.extend(next.iter().copied());
        }
    }
    closure
}
