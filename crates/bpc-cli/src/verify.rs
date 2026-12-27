use crate::error::CliError;
use crate::native::write_stdout;
use crate::pipeline;
use bpc_mir::{AxisReport, SystemReport};
use bpc_verify::DifferentialReport;
use std::fmt::Write as _;

struct Verification {
    system: SystemReport,
    differential: DifferentialReport,
}

pub fn run(path: &str) -> Result<u8, CliError> {
    let verification = pipeline::with_source(path, |source, file| {
        let program = bpc_verify::lower_source(source, file)?;
        let mut system = bpc_mir::verify_program_axes(&program);
        let clobber =
            bpc_backend::verify_program_clobbers(&program, bpc_backend::ClobberAbi::host());
        bpc_verify::apply_clobber_report(&mut system, &clobber);
        let differential = bpc_verify::verify_source(source, file)?;
        let system = system.with_axis(differential.axis_report());
        Ok(Verification {
            system,
            differential,
        })
    })?;
    let text = render(&verification);
    write_stdout(text.as_bytes())?;
    Ok(u8::from(!verification.system.passed()))
}

fn render(verification: &Verification) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "bpc verify: 7-axis compiler verification");
    for axis in &verification.system.axes {
        render_axis(&mut text, axis);
    }
    let verdict = if verification.system.passed() {
        "passed"
    } else {
        "failed"
    };
    let _ = writeln!(
        text,
        "result: {verdict} ({} finding(s))",
        verification.system.findings()
    );
    let _ = writeln!(
        text,
        "engines: {}",
        engine_summary(&verification.differential)
    );
    text
}

fn render_axis(text: &mut String, axis: &AxisReport) {
    let status = if axis.passed() { "ok" } else { "FAIL" };
    let _ = writeln!(
        text,
        "axis {} [{}]: {} (checked {}): {}",
        axis.axis.number(),
        axis.axis.title(),
        status,
        axis.checked,
        axis.summary
    );
    for finding in &axis.findings {
        let location = finding.block.map_or_else(
            || finding.function.clone(),
            |block| format!("{} block {block}", finding.function),
        );
        let _ = writeln!(text, "  {} {}: {}", finding.code, location, finding.detail);
    }
}

fn engine_summary(report: &DifferentialReport) -> String {
    let parts: Vec<String> = bpc_verify::engine_info()
        .iter()
        .map(|info| {
            let state = if info.available {
                "ready"
            } else {
                "unavailable"
            };
            format!("{}={state}", info.name)
        })
        .collect();
    let mut summary = parts.join(", ");
    if !report.skipped.is_empty() {
        summary.push_str("; skipped: ");
        summary.push_str(&report.skipped.join(" | "));
    }
    summary
}
