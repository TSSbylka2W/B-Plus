use crate::ast::{ImportItem, Item, ItemKind, Program, SourceFile, TestItem};
use crate::parse_program;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn load_program(source: &str, file: &str) -> Result<Program, Vec<Diagnostic>> {
    load(source, file, false)
}

pub fn load_program_with_tests(source: &str, file: &str) -> Result<Program, Vec<Diagnostic>> {
    load(source, file, true)
}

fn load(source: &str, file: &str, with_tests: bool) -> Result<Program, Vec<Diagnostic>> {
    let mut loader = Loader {
        loaded: BTreeSet::new(),
        items: Vec::new(),
        tests: Vec::new(),
        errors: Vec::new(),
        source_files: Vec::new(),
        next_base: 0,
        forbid_unsafe: false,
    };
    let root = PathBuf::from(file);
    let root_key = fs::canonicalize(&root).unwrap_or(root);
    loader.loaded.insert(root_key);
    let root_end = u32::try_from(source.len()).unwrap_or(u32::MAX);
    loader.source_files.push(SourceFile {
        path: file.to_owned(),
        start: 0,
        end: root_end,
    });
    loader.next_base = root_end.saturating_add(1);
    loader.load(source, file, 0);
    if !loader.errors.is_empty() {
        return Err(loader.errors);
    }
    let span_base = loader.next_base;
    let (items, tests) = crate::closures::expand(loader.items, loader.tests, file)?;
    let (items, tests) = crate::mono::monomorphize(items, tests, file, span_base)?;
    let items = crate::derive::expand(items, &tests, file)?;
    let items = crate::comptime::fold_items(items);
    crate::traits::validate(&items, file)?;
    let items = crate::try_desugar::desugar(items);
    let items = crate::traits::desugar(items, file)?;
    let items = crate::raii::insert(crate::defer::desugar(items));
    let program = Program::new(items)
        .with_source_files(loader.source_files)
        .with_forbid_unsafe(loader.forbid_unsafe);
    Ok(if with_tests {
        let tests = crate::raii::insert_tests(crate::defer::desugar_tests(tests));
        program.with_tests(tests)
    } else {
        program
    })
}

struct Loader {
    loaded: BTreeSet<PathBuf>,
    items: Vec<Item>,
    tests: Vec<TestItem>,
    errors: Vec<Diagnostic>,
    source_files: Vec<SourceFile>,
    next_base: u32,
    forbid_unsafe: bool,
}

impl Loader {
    fn load(&mut self, source: &str, file: &str, base: u32) {
        let program = match parse_program(source, file) {
            Ok(program) => program,
            Err(error) => {
                self.errors.extend(error.into_diagnostics());
                return;
            }
        };
        if program.forbid_unsafe() {
            self.forbid_unsafe = true;
        }
        for test in program.tests() {
            let mut test = test.clone();
            crate::span_shift::shift_test(&mut test, base);
            self.tests.push(test);
        }
        for item in program.items() {
            let mut item = item.clone();
            if let ItemKind::Import(import) = &item.kind {
                self.load_import(import, item.span, file);
            } else {
                crate::span_shift::shift_item(&mut item, base);
                self.items.push(item);
            }
        }
    }

    fn load_import(&mut self, import: &ImportItem, span: ByteSpan, file: &str) {
        let parent = Path::new(file).parent().unwrap_or_else(|| Path::new("."));
        let candidate = parent.join(&import.path);
        let key = fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if !self.loaded.insert(key) {
            return;
        }
        let Ok(source) = fs::read_to_string(&candidate) else {
            self.import_error(file, span, &import.path);
            return;
        };
        let display = candidate.to_string_lossy().into_owned();
        let base = self.next_base;
        let source_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
        self.source_files.push(SourceFile {
            path: display.clone(),
            start: base,
            end: base.saturating_add(source_len),
        });
        self.next_base = base.saturating_add(source_len).saturating_add(1);
        self.load(&source, &display, base);
    }

    fn import_error(&mut self, file: &str, span: ByteSpan, path: &str) {
        let created = Diagnostic::try_new(
            "E0104",
            Severity::Error,
            Stage::Frontend,
            format!("cannot resolve import '{path}'"),
        );
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(file.to_owned())
                    .with_span(span)
                    .with_help("check that the imported file exists relative to this file"),
            );
        }
    }
}
