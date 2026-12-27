use crate::ir::MirProgram;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Axis {
    Xray = 1,
    Taint = 2,
    Memory = 3,
    Dual = 4,
    Cfg = 5,
    Resources = 6,
    Differential = 7,
}

impl Axis {
    pub const ALL: [Self; 7] = [
        Self::Xray,
        Self::Taint,
        Self::Memory,
        Self::Dual,
        Self::Cfg,
        Self::Resources,
        Self::Differential,
    ];

    pub const fn number(self) -> u8 {
        self as u8
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Xray => "Interval x KnownBits bit X-ray",
            Self::Taint => "Taint and clobber guard",
            Self::Memory => "Polyhedral memory geometry",
            Self::Dual => "Dual numbers and e-graph rules",
            Self::Cfg => "Control-flow graph isomorphism",
            Self::Resources => "Roofline and zero allocation",
            Self::Differential => "VM / Native x64 / LLVM / GPU differential court",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AxisFinding {
    pub code: &'static str,
    pub function: String,
    pub block: Option<usize>,
    pub detail: String,
}

impl AxisFinding {
    pub fn new(
        code: &'static str,
        function: impl Into<String>,
        block: Option<usize>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            code,
            function: function.into(),
            block,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AxisReport {
    pub axis: Axis,
    pub findings: Vec<AxisFinding>,
    pub checked: usize,
    pub summary: String,
}

impl AxisReport {
    pub fn new(axis: Axis, checked: usize, summary: impl Into<String>) -> Self {
        Self {
            axis,
            findings: Vec::new(),
            checked,
            summary: summary.into(),
        }
    }

    pub fn push(&mut self, finding: AxisFinding) {
        self.findings.push(finding);
    }

    pub fn passed(&self) -> bool {
        self.findings.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemReport {
    pub axes: Vec<AxisReport>,
}

impl SystemReport {
    pub const fn new(axes: Vec<AxisReport>) -> Self {
        Self { axes }
    }

    pub fn passed(&self) -> bool {
        self.axes.iter().all(AxisReport::passed)
    }

    pub fn findings(&self) -> usize {
        self.axes.iter().map(|report| report.findings.len()).sum()
    }

    #[must_use]
    pub fn with_axis(mut self, report: AxisReport) -> Self {
        self.axes.push(report);
        self
    }
}

pub fn verify_program_axes(program: &MirProgram) -> SystemReport {
    SystemReport::new(vec![
        crate::verify_xray::verify_program(program),
        crate::verify_taint::verify_program(program),
        crate::verify_memory::verify_program(program),
        crate::verify_dual::verify_program(program),
        crate::verify_cfg::verify_program(program),
        crate::verify_resources::verify_program(program),
    ])
}
