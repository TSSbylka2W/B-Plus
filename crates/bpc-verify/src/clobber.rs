use bpc_backend::ClobberReport;
use bpc_mir::{Axis, AxisFinding, AxisReport, SystemReport};

pub fn apply_clobber_report(system: &mut SystemReport, clobber: &ClobberReport) {
    if !system.axes.iter().any(|axis| axis.axis == Axis::Taint) {
        system
            .axes
            .push(AxisReport::new(Axis::Taint, 0, "taint and clobber guard"));
    }
    let Some(report) = system.axes.iter_mut().find(|axis| axis.axis == Axis::Taint) else {
        return;
    };
    report.checked = report.checked.saturating_add(clobber.checked);
    report.summary = format!(
        "{}; backend clobber guard ({})",
        report.summary,
        clobber.abi.name()
    );
    for finding in &clobber.findings {
        report.push(AxisFinding::new(
            finding.code,
            finding.function.clone(),
            Some(finding.block),
            format!(
                "{} at position {}: {}",
                finding.register, finding.position, finding.detail
            ),
        ));
    }
}
