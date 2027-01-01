use crate::opt_twist::{OptTwistReport, OptTwistRun};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

fn log_line(entry: &OptTwistRun) -> String {
    format!(
        "cycle={} sample={} action={} status={} instr_before={} instr_after={} static_before={} static_after={} cycles_before={} cycles_after={} reward={} cached={} detail={}\n",
        entry.cycle,
        entry.sample,
        entry.action,
        entry.status,
        entry.before,
        entry.after,
        entry.before_cost,
        entry.after_cost,
        entry.before_cycles,
        entry.after_cycles,
        entry.reward,
        entry.cached,
        entry.detail
    )
}

pub fn log_path_for(_root: &Path) -> PathBuf {
    let base = match std::env::var("TEMP") {
        Ok(value) if !value.trim().is_empty() => PathBuf::from(value),
        _ => PathBuf::from("R:\\tmp"),
    };
    base.join("bpc_opt_twist").join("neuro_opt_twist_v4.log")
}

pub fn append_log(path: &Path, entry: &OptTwistRun) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(log_line(entry).as_bytes());
    }
}

pub fn account(report: &mut OptTwistReport, entry: OptTwistRun) {
    report.runs = report.runs.saturating_add(1);
    report.before_total = report.before_total.saturating_add(entry.before);
    report.after_total = report.after_total.saturating_add(entry.after);
    report.before_cost_total = report.before_cost_total.saturating_add(entry.before_cost);
    report.after_cost_total = report.after_cost_total.saturating_add(entry.after_cost);
    report.reward_total = report.reward_total.saturating_add(entry.reward);
    if entry.cached {
        report.cached_runs = report.cached_runs.saturating_add(1);
    }
    if entry.status == "ok" {
        report.ok_runs = report.ok_runs.saturating_add(1);
        if entry.reward > 0 {
            report.improved_runs = report.improved_runs.saturating_add(1);
        }
        if entry.reward < 0 {
            report.worse_runs = report.worse_runs.saturating_add(1);
        }
    } else if entry.status == "value_skip" {
        report.value_skips = report.value_skips.saturating_add(1);
    } else {
        report.fail_runs = report.fail_runs.saturating_add(1);
    }
    report.entries.push(entry);
}
