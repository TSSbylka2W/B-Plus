use std::process::Command;

#[derive(Clone, Copy, Debug)]
pub struct ThermalConfig {
    pub gpu_pause_c: f32,
    pub cpu_pause_percent: f32,
    pub detect_fullscreen_games: bool,
}

impl Default for ThermalConfig {
    fn default() -> Self {
        Self {
            gpu_pause_c: 79.0,
            cpu_pause_percent: 95.0,
            detect_fullscreen_games: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ThermalSample {
    pub gpu_temp_c: Option<f32>,
    pub cpu_load_percent: f32,
    pub fullscreen_3d: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WatchdogDecision {
    pub pause_training: bool,
    pub release_vram: bool,
    pub reason: String,
}

fn run_text(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn parse_first_number(text: &str) -> Option<f32> {
    for token in text.split_whitespace() {
        let cleaned = token
            .trim_matches(|value: char| !value.is_ascii_digit() && value != '.' && value != '-');
        if let Ok(value) = cleaned.parse::<f32>() {
            return Some(value);
        }
    }
    None
}

pub fn gpu_temperature_c() -> Option<f32> {
    let text = run_text(
        "nvidia-smi",
        &[
            "--query-gpu=temperature.gpu",
            "--format=csv,noheader,nounits",
        ],
    )?;
    parse_first_number(text.lines().next().unwrap_or(&text))
}

pub fn cpu_load_percent() -> Option<f32> {
    let text = run_text(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average",
        ],
    )?;
    parse_first_number(&text).map(|value| value.clamp(0.0, 100.0))
}

pub fn rect_is_fullscreen(
    window_width: u32,
    window_height: u32,
    screen_width: u32,
    screen_height: u32,
) -> bool {
    if screen_width == 0 || screen_height == 0 {
        return false;
    }
    window_width >= screen_width.saturating_sub(2)
        && window_height >= screen_height.saturating_sub(2)
}

pub fn fullscreen_3d_active() -> bool {
    let script = concat!(
        "Add-Type -AssemblyName System.Windows.Forms;",
        "Add-Type @'\nusing System.Runtime.InteropServices;\n",
        "public class BpcFg { [DllImport(\"user32.dll\")] public static extern System.IntPtr GetForegroundWindow();",
        " [DllImport(\"user32.dll\")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);",
        " [DllImport(\"user32.dll\")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);",
        " public struct RECT { public int L; public int T; public int R; public int B; } }\n'@;",
        "$h=[BpcFg]::GetForegroundWindow();",
        "$r=New-Object BpcFg+RECT;",
        "[void][BpcFg]::GetWindowRect($h,[ref]$r);",
        "$p=0;[void][BpcFg]::GetWindowThreadProcessId($h,[ref]$p);",
        "$n=(Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName;",
        "$s=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;",
        "if($n -ne 'explorer' -and ($r.R-$r.L) -ge ($s.Width-2) -and ($r.B-$r.T) -ge ($s.Height-2)){Write-Output '1'}else{Write-Output '0'}"
    );
    run_text("powershell", &["-NoProfile", "-Command", script])
        .is_some_and(|text| text.trim() == "1")
}

pub fn sample_now() -> ThermalSample {
    ThermalSample {
        gpu_temp_c: gpu_temperature_c(),
        cpu_load_percent: cpu_load_percent().unwrap_or(0.0),
        fullscreen_3d: fullscreen_3d_active(),
    }
}

pub fn evaluate(sample: &ThermalSample, config: &ThermalConfig) -> WatchdogDecision {
    let mut decision = WatchdogDecision::default();
    if sample.fullscreen_3d && config.detect_fullscreen_games {
        decision.pause_training = true;
        decision.release_vram = true;
        decision.reason.push_str("fullscreen-3d-detected");
    }
    if sample
        .gpu_temp_c
        .is_some_and(|temp| temp >= config.gpu_pause_c)
    {
        decision.pause_training = true;
        decision.release_vram = true;
        decision.reason.clear();
        decision.reason.push_str("gpu-thermal-limit");
    }
    if sample.cpu_load_percent >= config.cpu_pause_percent {
        decision.pause_training = true;
        if decision.reason.is_empty() {
            decision.reason.push_str("cpu-resource-limit");
        }
    }
    decision
}

pub fn check(config: &ThermalConfig) -> WatchdogDecision {
    evaluate(&sample_now(), config)
}
