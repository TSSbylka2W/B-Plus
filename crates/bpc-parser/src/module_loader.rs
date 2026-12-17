use crate::ast::{ImportItem, Item, ItemKind, Program, TestItem};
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
        next_base: 0,
    };
    let root = PathBuf::from(file);
    let root_key = fs::canonicalize(&root).unwrap_or(root);
    loader.loaded.insert(root_key);
    loader.next_base = u32::try_from(source.len())
        .unwrap_or(u32::MAX)
        .saturating_add(1);
    loader.load(source, file, 0);
    if !loader.errors.is_empty() {
        return Err(loader.errors);
    }
    match crate::mono::monomorphize(loader.items, loader.tests, file) {
        Ok((items, tests)) => {
            let program = Program::new(crate::defer::desugar(items));
            Ok(if with_tests {
                program.with_tests(crate::defer::desugar_tests(tests))
            } else {
                program
            })
        }
        Err(errors) => Err(errors),
    }
}

struct Loader {
    loaded: BTreeSet<PathBuf>,
    items: Vec<Item>,
    tests: Vec<TestItem>,
    errors: Vec<Diagnostic>,
    next_base: u32,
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
        self.next_base = base
            .saturating_add(u32::try_from(source.len()).unwrap_or(u32::MAX))
            .saturating_add(1);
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
