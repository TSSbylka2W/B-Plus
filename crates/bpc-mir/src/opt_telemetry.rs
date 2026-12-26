use crate::opt_roofline::RooflineReport;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PassStats {
    pub runs: u64,
    pub applied: u64,
    pub skipped: u64,
    pub failures: u64,
    pub skip_reasons: BTreeMap<String, u64>,
    pub failure_reasons: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OptReport {
    pub passes: BTreeMap<String, PassStats>,
    pub roofline: Vec<RooflineReport>,
}

thread_local! {
    static REPORT: RefCell<OptReport> = RefCell::new(OptReport::default());
}

fn update(pass: &str, apply: impl FnOnce(&mut PassStats)) {
    let _ = REPORT.try_with(|report| {
        if let Ok(mut report) = report.try_borrow_mut() {
            apply(report.passes.entry(pass.to_owned()).or_default());
        }
    });
}

pub fn reset_opt_report() {
    let _ = REPORT.try_with(|report| {
        if let Ok(mut report) = report.try_borrow_mut() {
            *report = OptReport::default();
        }
    });
}

pub fn take_opt_report() -> OptReport {
    let taken = REPORT.try_with(|report| {
        report
            .try_borrow_mut()
            .ok()
            .map(|mut report| std::mem::take(&mut *report))
    });
    match taken {
        Ok(Some(report)) => report,
        _ => OptReport::default(),
    }
}

pub fn record_run(pass: &str) {
    update(pass, |stats| stats.runs = stats.runs.saturating_add(1));
}

pub fn record_applied(pass: &str, count: u64) {
    update(pass, |stats| {
        stats.applied = stats.applied.saturating_add(count);
    });
}

pub fn record_skip(pass: &str, reason: &str) {
    update(pass, |stats| {
        stats.skipped = stats.skipped.saturating_add(1);
        let entry = stats.skip_reasons.entry(reason.to_owned()).or_insert(0);
        *entry = entry.saturating_add(1);
    });
}

pub fn record_failure(pass: &str, reason: &str) {
    update(pass, |stats| {
        stats.failures = stats.failures.saturating_add(1);
        let entry = stats.failure_reasons.entry(reason.to_owned()).or_insert(0);
        *entry = entry.saturating_add(1);
    });
}

pub fn record_roofline(report: RooflineReport) {
    let _ = REPORT.try_with(|report_state| {
        if let Ok(mut state) = report_state.try_borrow_mut() {
            state.roofline.push(report);
        }
    });
}

impl OptReport {
    pub fn render(&self) -> String {
        let mut out = String::from("opt-report\n");
        for (name, stats) in &self.passes {
            let _ = writeln!(
                out,
                "pass {name}: runs={} applied={} skipped={} failures={}",
                stats.runs, stats.applied, stats.skipped, stats.failures
            );
            render_reasons(&mut out, "skip", &stats.skip_reasons);
            render_reasons(&mut out, "failure", &stats.failure_reasons);
        }
        for entry in &self.roofline {
            let _ = writeln!(
                out,
                "roofline {} depth={} flops={} bytes={} working_set={} intensity_milli={} peak_milli={} verdict={}",
                entry.function,
                entry.depth,
                entry.flops,
                entry.bytes,
                entry.working_set_bytes,
                entry.intensity_milli,
                entry.peak_flops_per_cycle_milli,
                entry.verdict.label()
            );
        }
        out
    }
}

fn render_reasons(out: &mut String, label: &str, reasons: &BTreeMap<String, u64>) {
    let mut ranked: Vec<(&String, u64)> = reasons
        .iter()
        .map(|(reason, count)| (reason, *count))
        .collect();
    ranked.sort_unstable_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    for (index, (reason, count)) in ranked.into_iter().take(5).enumerate() {
        let _ = writeln!(out, "  {label} {}. {reason}: {count}", index + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OptReport, PassStats, record_applied, record_failure, record_run, record_skip,
        reset_opt_report, take_opt_report,
    };

    #[test]
    fn renders_top_five_skip_and_failure_reasons() {
        reset_opt_report();
        record_run("vectorize");
        record_applied("vectorize", 2);
        for index in 0..7 {
            record_skip("vectorize", &format!("reason_{index}"));
        }
        record_skip("vectorize", "Call");
        record_skip("vectorize", "Call");
        record_failure("vectorize", "emit");
        let report = take_opt_report();
        let rendered = report.render();
        assert!(rendered.contains("pass vectorize: runs=1 applied=2 skipped=9 failures=1"));
        assert!(rendered.contains("skip 1. Call: 2"));
        assert!(rendered.contains("failure 1. emit: 1"));
        assert_eq!(rendered.matches("  skip ").count(), 5);
        let stats = report.passes.get("vectorize").cloned();
        assert!(matches!(stats, Some(PassStats { skipped: 9, .. })));
        assert_eq!(OptReport::default().passes.len(), 0);
    }
}
