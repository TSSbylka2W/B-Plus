use crate::engines::{self, EngineResult};
use crate::generator::{generate, mutate};
use crate::lower::{lower_source, summarize_diagnostics};
use crate::shrinker;
use bpc_diagnostics::Diagnostic;
use bpc_mir::{Axis, AxisFinding, AxisReport, MirProgram};

pub const DEFAULT_PROGRAMS: usize = 32;
pub const DEFAULT_MAX_SHRINK_LINES: usize = 5;
const OUTPUT_PREVIEW: usize = 160;

#[derive(Clone, Debug)]
pub struct CampaignConfig {
    pub seed: u64,
    pub programs: usize,
    pub max_shrink_lines: usize,
    pub use_native: bool,
    pub use_llvm: bool,
    pub use_gpu: bool,
}

impl Default for CampaignConfig {
    fn default() -> Self {
        Self {
            seed: 1,
            programs: DEFAULT_PROGRAMS,
            max_shrink_lines: DEFAULT_MAX_SHRINK_LINES,
            use_native: true,
            use_llvm: true,
            use_gpu: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mismatch {
    pub code: &'static str,
    pub engine: String,
    pub detail: String,
    pub source: String,
    pub shrunk: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DifferentialReport {
    pub checked: usize,
    pub engines_compared: usize,
    pub skipped: Vec<String>,
    pub mismatches: Vec<Mismatch>,
}

impl DifferentialReport {
    fn empty() -> Self {
        Self {
            checked: 0,
            engines_compared: 0,
            skipped: Vec::new(),
            mismatches: Vec::new(),
        }
    }

    pub fn passed(&self) -> bool {
        self.mismatches.is_empty()
    }

    pub fn axis_report(&self) -> AxisReport {
        let mut summary = format!(
            "{} program(s) checked across {} engine(s)",
            self.checked, self.engines_compared
        );
        if !self.skipped.is_empty() {
            summary.push_str("; skipped: ");
            summary.push_str(&self.skipped.join(" | "));
        }
        let mut report = AxisReport::new(Axis::Differential, self.checked, summary);
        for mismatch in &self.mismatches {
            let lines = shrinker::line_count(&mismatch.shrunk);
            let detail = format!(
                "{} (shrunk to {lines} line(s)):\n{}",
                mismatch.detail, mismatch.shrunk
            );
            report.push(AxisFinding::new(
                mismatch.code,
                mismatch.engine.clone(),
                None,
                detail,
            ));
        }
        report
    }
}

#[derive(Clone)]
struct RawMismatch {
    code: &'static str,
    engine: &'static str,
    detail: String,
}

#[derive(Default)]
struct Evaluation {
    raw: Vec<RawMismatch>,
    compared: Vec<&'static str>,
    skipped: Vec<String>,
}

fn truncate(text: &str) -> String {
    if text.chars().count() <= OUTPUT_PREVIEW {
        return text.to_owned();
    }
    let prefix: String = text.chars().take(OUTPUT_PREVIEW).collect();
    format!("{prefix}...")
}

fn mark_compared(compared: &mut Vec<&'static str>, name: &'static str) {
    if !compared.contains(&name) {
        compared.push(name);
    }
}

fn check_engine(
    name: &'static str,
    result: EngineResult,
    expected: Option<&str>,
    evaluation: &mut Evaluation,
) {
    match result {
        EngineResult::Output(bytes) => {
            mark_compared(&mut evaluation.compared, name);
            if let Some(expected) = expected {
                let actual = engines::normalize_output(&String::from_utf8_lossy(&bytes));
                if actual != expected {
                    evaluation.raw.push(RawMismatch {
                        code: "V7-DIFF-MISMATCH",
                        engine: name,
                        detail: format!(
                            "output mismatch: {} produced `{}`, vm produced `{}`",
                            name,
                            truncate(&actual),
                            truncate(expected)
                        ),
                    });
                }
            }
        }
        EngineResult::Verified(detail) => {
            mark_compared(&mut evaluation.compared, name);
            let _ = detail;
        }
        EngineResult::Failed(reason) => {
            mark_compared(&mut evaluation.compared, name);
            evaluation.raw.push(RawMismatch {
                code: "V7-ENGINE-FAILURE",
                engine: name,
                detail: reason,
            });
        }
        EngineResult::Unavailable(reason) => {
            let note = format!("{name}: {reason}");
            if !evaluation.skipped.contains(&note) {
                evaluation.skipped.push(note);
            }
        }
    }
}

fn evaluate(program: &MirProgram, source: &str, config: &CampaignConfig) -> Evaluation {
    let mut evaluation = Evaluation::default();
    mark_compared(&mut evaluation.compared, "vm");
    let expected = match engines::run_vm(program) {
        EngineResult::Output(bytes) => {
            Some(engines::normalize_output(&String::from_utf8_lossy(&bytes)))
        }
        EngineResult::Failed(reason) => {
            evaluation.raw.push(RawMismatch {
                code: "V7-ENGINE-FAILURE",
                engine: "vm",
                detail: reason,
            });
            None
        }
        EngineResult::Verified(detail) => {
            evaluation.skipped.push(format!("vm: {detail}"));
            None
        }
        EngineResult::Unavailable(reason) => {
            evaluation.skipped.push(format!("vm: {reason}"));
            None
        }
    };
    if config.use_native {
        check_engine(
            "native-x64",
            engines::run_native(program),
            expected.as_deref(),
            &mut evaluation,
        );
    }
    if config.use_llvm {
        check_engine(
            "llvm",
            engines::run_llvm(program),
            expected.as_deref(),
            &mut evaluation,
        );
    }
    if config.use_gpu {
        check_engine(
            "gpu",
            engines::run_gpu(source),
            expected.as_deref(),
            &mut evaluation,
        );
    }
    evaluation
}

fn still_mismatches(source: &str, file: &str, config: &CampaignConfig) -> bool {
    let Ok(program) = lower_source(source, file) else {
        return false;
    };
    !evaluate(&program, source, config).raw.is_empty()
}

fn shrink_failing(source: &str, file: &str, config: &CampaignConfig) -> String {
    shrinker::shrink(source, config.max_shrink_lines, |candidate| {
        still_mismatches(candidate, file, config)
    })
}

fn append_mismatches(
    report: &mut DifferentialReport,
    source: &str,
    shrunk: &str,
    raw: &[RawMismatch],
) {
    for item in raw {
        report.mismatches.push(Mismatch {
            code: item.code,
            engine: item.engine.to_owned(),
            detail: item.detail.clone(),
            source: source.to_owned(),
            shrunk: shrunk.to_owned(),
        });
    }
}

pub fn verify_source(source: &str, file: &str) -> Result<DifferentialReport, Vec<Diagnostic>> {
    let program = lower_source(source, file)?;
    let config = CampaignConfig::default();
    let evaluation = evaluate(&program, source, &config);
    let mut report = DifferentialReport {
        checked: 1,
        engines_compared: evaluation.compared.len(),
        skipped: evaluation.skipped,
        mismatches: Vec::new(),
    };
    if !evaluation.raw.is_empty() {
        let shrunk = shrink_failing(source, file, &config);
        append_mismatches(&mut report, source, &shrunk, &evaluation.raw);
    }
    Ok(report)
}

fn remember(
    report: &mut DifferentialReport,
    compared: &mut Vec<&'static str>,
    evaluation: Evaluation,
) {
    for name in &evaluation.compared {
        if !compared.contains(name) {
            compared.push(*name);
        }
    }
    for note in evaluation.skipped {
        if !report.skipped.contains(&note) {
            report.skipped.push(note);
        }
    }
    report.engines_compared = compared.len();
}

pub fn run_campaign(config: &CampaignConfig) -> DifferentialReport {
    let mut report = DifferentialReport::empty();
    let mut compared: Vec<&'static str> = Vec::new();
    let mut previous_seed = config.seed;
    for index in 0..config.programs {
        let offset = u64::try_from(index)
            .unwrap_or(0)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let seed = config.seed.wrapping_add(offset);
        let generated = if index % 4 == 3 {
            mutate(previous_seed, seed)
        } else {
            generate(seed)
        };
        previous_seed = generated.seed;
        report.checked = report.checked.saturating_add(1);
        let file = format!("generated_{seed}.bplus");
        match lower_source(&generated.source, &file) {
            Ok(program) => {
                let source = &generated.source;
                let evaluation = evaluate(&program, source, config);
                if !evaluation.raw.is_empty() {
                    let shrunk = if report.mismatches.is_empty() {
                        shrink_failing(source, &file, config)
                    } else {
                        source.clone()
                    };
                    append_mismatches(&mut report, source, &shrunk, &evaluation.raw);
                }
                remember(&mut report, &mut compared, evaluation);
            }
            Err(diagnostics) => {
                report.mismatches.push(Mismatch {
                    code: "V7-GEN-INVALID",
                    engine: "generator".to_owned(),
                    detail: summarize_diagnostics(&diagnostics),
                    source: generated.source.clone(),
                    shrunk: generated.source,
                });
            }
        }
    }
    report.engines_compared = compared.len();
    report
}
