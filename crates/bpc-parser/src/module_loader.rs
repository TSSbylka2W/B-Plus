use crate::ast::{ImportItem, Item, ItemKind, Program};
use crate::parse_program;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn load_program(source: &str, file: &str) -> Result<Program, Vec<Diagnostic>> {
    let mut loader = Loader {
        loaded: BTreeSet::new(),
        items: Vec::new(),
        errors: Vec::new(),
    };
    let root = PathBuf::from(file);
    let root_key = fs::canonicalize(&root).unwrap_or(root);
    loader.loaded.insert(root_key);
    loader.load(source, file);
    if loader.errors.is_empty() {
        Ok(Program::new(loader.items))
    } else {
        Err(loader.errors)
    }
}

struct Loader {
    loaded: BTreeSet<PathBuf>,
    items: Vec<Item>,
    errors: Vec<Diagnostic>,
}

impl Loader {
    fn load(&mut self, source: &str, file: &str) {
        let program = match parse_program(source, file) {
            Ok(program) => program,
            Err(error) => {
                self.errors.extend(error.into_diagnostics());
                return;
            }
        };
        for item in program.items().iter().cloned() {
            if let ItemKind::Import(import) = &item.kind {
                self.load_import(import, item.span, file);
            } else {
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
        self.load(&source, &display);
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
