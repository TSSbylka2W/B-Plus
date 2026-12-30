use crate::calibration::{CalibrationDoc, CalibrationSource};

const WINDOWS_MARKERS: &[&str] = &[
    "Get-ChildItem",
    "Get-Content",
    "Remove-Item",
    "Select-String",
    "C:\\B-Plus",
    "powershell",
    "$env:PATH",
];
const LINUX_MARKERS: &[&str] = &[
    "bash",
    "ls -la",
    "grep",
    "rg -n",
    "find .",
    "chmod",
    "ldd",
    "/usr/",
    "$PATH",
    "LD_LIBRARY_PATH",
];
const MACOS_MARKERS: &[&str] = &[
    "zsh",
    "otool",
    "nm -gU",
    "objdump",
    "/opt/homebrew",
    "DYLD_LIBRARY_PATH",
    "~/Library",
    "/Applications",
];
const COMMON_MARKERS: &[&str] = &[
    "cargo build",
    "rustc --version",
    "bpc check",
    "git diff",
    "clang --version",
    "nvidia-smi",
    "vulkaninfo",
];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TerminalCoverage {
    pub windows: usize,
    pub linux: usize,
    pub macos: usize,
    pub common: usize,
}

impl TerminalCoverage {
    pub fn all_os_present(&self) -> bool {
        self.windows > 0 && self.linux > 0 && self.macos > 0 && self.common > 0
    }
}

fn matches_any(text: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| text.contains(marker))
}

pub fn coverage_for(docs: &[CalibrationDoc]) -> TerminalCoverage {
    let terminal: Vec<&CalibrationDoc> = docs
        .iter()
        .filter(|doc| doc.source == CalibrationSource::Terminal)
        .collect();
    TerminalCoverage {
        windows: terminal
            .iter()
            .filter(|doc| matches_any(&doc.text, WINDOWS_MARKERS))
            .count(),
        linux: terminal
            .iter()
            .filter(|doc| matches_any(&doc.text, LINUX_MARKERS))
            .count(),
        macos: terminal
            .iter()
            .filter(|doc| matches_any(&doc.text, MACOS_MARKERS))
            .count(),
        common: terminal
            .iter()
            .filter(|doc| matches_any(&doc.text, COMMON_MARKERS))
            .count(),
    }
}
