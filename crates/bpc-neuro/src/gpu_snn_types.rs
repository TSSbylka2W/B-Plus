use crate::{NeuroError, Result, usize_to_u32};

pub const AXES: usize = 7;
pub const WORDS_PER_AXIS: usize = 8;
pub const BRAID_WORDS: usize = AXES * WORDS_PER_AXIS;
pub const BRAID_BITS: usize = AXES * 256;
pub const REFRACTORY_TICKS: u32 = 12;
pub const STATE_STRIDE: usize = BRAID_WORDS + 3;
pub const POTENTIAL_OFFSET: usize = 56;
pub const REFRACTORY_OFFSET: usize = 57;
pub const SPIKE_OFFSET: usize = 58;
pub const INITIAL_THRESHOLD: i32 = 48;
pub const THRESHOLD_MIN: i32 = 4;
pub const THRESHOLD_MAX: i32 = 4096;
pub const TARGET_LOW_PERCENT: u32 = 2;
pub const TARGET_HIGH_PERCENT: u32 = 5;
pub const MIN_BATCH: usize = 128;
pub const MAX_BATCH: usize = 512;
pub const MAX_NEURONS: usize = 4096;
pub const MAX_TICKS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GpuSnnConfig {
    pub neurons: usize,
    pub batch: usize,
    pub ticks: usize,
    pub target_low_percent: u32,
    pub target_high_percent: u32,
}

impl GpuSnnConfig {
    pub fn new(neurons: usize, batch: usize, ticks: usize) -> Result<Self> {
        let config = Self {
            neurons,
            batch,
            ticks,
            target_low_percent: TARGET_LOW_PERCENT,
            target_high_percent: TARGET_HIGH_PERCENT,
        };
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.neurons == 0 || self.neurons > MAX_NEURONS {
            return Err(NeuroError::Model("gpu snn neurons out of range".to_owned()));
        }
        if self.batch == 0 || self.batch > MAX_BATCH {
            return Err(NeuroError::Model("gpu snn batch out of range".to_owned()));
        }
        if self.ticks == 0 || self.ticks > MAX_TICKS {
            return Err(NeuroError::Model("gpu snn ticks out of range".to_owned()));
        }
        if self.target_low_percent >= self.target_high_percent {
            return Err(NeuroError::Model(
                "gpu snn homeostasis band is invalid".to_owned(),
            ));
        }
        Ok(())
    }

    pub fn state_len(&self) -> Result<usize> {
        self.validate()?;
        self.batch
            .checked_mul(self.neurons)
            .and_then(|value| value.checked_mul(STATE_STRIDE))
            .and_then(|value| value.checked_mul(4))
            .ok_or_else(|| NeuroError::Model("gpu snn state size overflow".to_owned()))
    }

    pub fn spike_len(&self) -> Result<usize> {
        self.validate()?;
        self.batch
            .checked_mul(self.neurons)
            .ok_or_else(|| NeuroError::Model("gpu snn spike size overflow".to_owned()))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnnBackend {
    GpuWgpu,
    CpuReference,
}

impl SnnBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::GpuWgpu => "gpu-wgpu",
            Self::CpuReference => "cpu-reference",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GpuSnnOutput {
    pub backend: SnnBackend,
    pub spikes: Vec<u32>,
    pub potentials: Vec<i32>,
    pub thresholds: Vec<i32>,
    pub state: Vec<u32>,
    pub tick_spikes: Vec<u32>,
    pub active_ratios_ppm: Vec<u32>,
}

impl GpuSnnOutput {
    pub fn final_spike_count(&self) -> u32 {
        self.tick_spikes.last().copied().unwrap_or(0)
    }
}

pub(crate) fn pack_config(config: &GpuSnnConfig, tick: u32) -> [u8; 32] {
    let mut out = [0_u8; 32];
    let values = [
        usize_to_u32(config.neurons),
        usize_to_u32(config.batch),
        usize_to_u32(config.ticks),
        config.target_low_percent,
        config.target_high_percent,
        tick,
        0,
        0,
    ];
    for (index, value) in values.iter().enumerate() {
        let start = index.saturating_mul(4);
        if let Some(slot) = out.get_mut(start..start.saturating_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    out
}

pub(crate) fn active_ratio_ppm(spikes: u32, total: usize) -> u32 {
    let denominator = usize_to_u32(total).max(1);
    let scaled = u64::from(spikes).saturating_mul(1_000_000);
    u32::try_from(scaled / u64::from(denominator)).unwrap_or(u32::MAX)
}
