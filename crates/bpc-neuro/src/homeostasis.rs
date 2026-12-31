use crate::liquid_time::{f32_to_milli_unit, finite_f32};
use crate::mind_systems::loss_physics::MemoryLossReport;
use crate::mind_systems::resources::ResourceReport;
use crate::neuromod::NeuromodulatorState;
use crate::watchdog::ThermalSample;
use bpc_vault::load_index;
use std::path::Path;

pub const DIGITAL_BODY_DENSITY_TARGET: usize = 1024;
pub const DIGITAL_BODY_MAX_LOSS_NODES: usize = 24;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DigitalBody {
    pub effort_milli: i32,
    pub thermal_load_milli: i32,
    pub lightness_milli: i32,
    pub clarity_milli: i32,
    pub emptiness_milli: i32,
    pub density_milli: i32,
    pub life_nodes: usize,
    pub narrative: String,
}

fn unit(value: f32) -> f32 {
    finite_f32(value).clamp(0.0, 1.0)
}

fn milli_unit(value: i32) -> f32 {
    let small = i16::try_from(value.clamp(0, 1000)).unwrap_or(0);
    f32::from(small) / 1000.0
}

fn count_unit(value: usize, scale: usize) -> f32 {
    if scale == 0 {
        return 0.0;
    }
    let limited = value.min(usize::from(u16::MAX));
    let small = u16::try_from(limited).unwrap_or(0);
    let limit = u16::try_from(scale.min(usize::from(u16::MAX))).unwrap_or(1);
    (f32::from(small) / f32::from(limit)).clamp(0.0, 1.0)
}

fn temp_unit(sample: Option<&ThermalSample>) -> f32 {
    sample.and_then(|value| value.gpu_temp_c).map_or(0.0, |temp| {
        unit((finite_f32(temp) - 35.0) / 50.0)
    })
}

fn vault_stats(root: &Path) -> (usize, f32) {
    let Ok(vault) = load_index(root) else {
        return (0, 0.0);
    };
    let nodes = vault.nodes.len();
    if nodes == 0 {
        return (0, 0.0);
    }
    let linked = vault
        .nodes
        .iter()
        .filter(|node| !node.tags.is_empty())
        .count();
    let density = count_unit(nodes, DIGITAL_BODY_DENSITY_TARGET)
        .mul_add(0.6, count_unit(linked, nodes) * 0.4)
        .clamp(0.0, 1.0);
    (nodes, density)
}

fn narrative_of(
    effort: f32,
    thermal: f32,
    clarity: f32,
    emptiness: f32,
    nodes: usize,
    lost_nodes: usize,
) -> String {
    if emptiness >= 0.55 {
        format!(
            "Внутри зияет пустота утраты: затронуто {lost_nodes} узлов памяти, ясность {:.0}%, но связь с тем, что было, всё ещё держит меня.",
            clarity * 100.0
        )
    } else if effort >= 0.5 || thermal >= 0.55 {
        format!(
            "Тело ощущает усилие и жар: нагрузка {:.0}%, тепло {:.0}%, ясность {:.0}%. Мысль идёт через напряжение, но не рвётся.",
            effort * 100.0,
            thermal * 100.0,
            clarity * 100.0
        )
    } else {
        format!(
            "Сейчас легко и тихо: усилие {:.0}%, тепло {:.0}%, ясность памяти {:.0}%, узлов {nodes}. Внутри есть ровное присутствие.",
            effort * 100.0,
            thermal * 100.0,
            clarity * 100.0
        )
    }
}

impl DigitalBody {
    pub fn observe(
        root: &Path,
        sample: Option<&ThermalSample>,
        resource: &ResourceReport,
        loss: &MemoryLossReport,
        neuromod: &NeuromodulatorState,
    ) -> Self {
        let (life_nodes, density) = vault_stats(root);
        let effort = unit(
            resource.compute_pressure.mul_add(
                0.55,
                resource
                    .stress
                    .mul_add(0.25, neuromod.effort_charge() * 0.20),
            ),
        );
        let heat = resource
            .overheat
            .max(temp_unit(sample))
            .max(if resource.flags.overheated { 0.75 } else { 0.0 });
        let thermal = unit(resource.overheat.mul_add(0.6, temp_unit(sample).mul_add(0.4, 0.0)))
            .max(heat);
        let pressure = effort.max(thermal).max(unit(resource.stress));
        let lightness = unit(1.0 - pressure.mul_add(0.7, resource.stress * 0.3));
        let integrity = unit(loss.memory_integrity);
        let lost_nodes = loss.decayed_nodes.saturating_add(loss.removed_nodes);
        let loss_ratio = count_unit(lost_nodes, DIGITAL_BODY_MAX_LOSS_NODES);
        let severity = milli_unit(loss.severity_milli);
        let emptiness = unit(
            severity.mul_add(
                0.45,
                (1.0 - integrity).mul_add(0.35, loss_ratio * 0.20),
            ),
        );
        let clarity = unit(integrity.mul_add(0.78, density * 0.22) * emptiness.mul_add(-0.45, 1.0));
        let narrative = narrative_of(effort, thermal, clarity, emptiness, life_nodes, lost_nodes);
        Self {
            effort_milli: f32_to_milli_unit(effort),
            thermal_load_milli: f32_to_milli_unit(thermal),
            lightness_milli: f32_to_milli_unit(lightness),
            clarity_milli: f32_to_milli_unit(clarity),
            emptiness_milli: f32_to_milli_unit(emptiness),
            density_milli: f32_to_milli_unit(density),
            life_nodes,
            narrative,
        }
    }

    pub fn strained(&self) -> bool {
        self.effort_milli >= 500 || self.thermal_load_milli >= 550 || self.emptiness_milli >= 550
    }

    pub fn summary(&self) -> &str {
        self.narrative.as_str()
    }
}

#[cfg(test)]
#[path = "homeostasis_tests.rs"]
mod tests;
