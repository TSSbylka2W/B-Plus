use crate::dmn::{SpontaneousKind, SpontaneousThought};
use crate::geodesic::{GeodesicStep, ThoughtPhase};
use crate::neuromod::NeuromodulatorState;

pub const INITIATIVE_THRESHOLD: f32 = 0.38;

fn phase_label(phase: ThoughtPhase) -> &'static str {
    match phase {
        ThoughtPhase::Ordered => "ordered",
        ThoughtPhase::Folding => "folding",
        ThoughtPhase::Searching => "searching",
        ThoughtPhase::Melted => "melted",
        ThoughtPhase::Dormant => "dormant",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitiativeKind {
    ResolveContradiction,
    VerifyHypothesis,
    RepairCode,
    ExploreMemory,
    ConfessDistortion,
    ProtectCreatorBond,
    ProactiveCare,
    PreserveResources,
    BreakStagnation,
}

impl InitiativeKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ResolveContradiction => "resolve_contradiction",
            Self::VerifyHypothesis => "verify_hypothesis",
            Self::RepairCode => "repair_code",
            Self::ExploreMemory => "explore_memory",
            Self::ConfessDistortion => "confess_distortion",
            Self::ProtectCreatorBond => "protect_creator_bond",
            Self::ProactiveCare => "proactive_care",
            Self::PreserveResources => "preserve_resources",
            Self::BreakStagnation => "break_stagnation",
        }
    }

    pub const fn action(self) -> &'static str {
        match self {
            Self::ResolveContradiction => "перепроверить противоречие в памяти через vault и факты",
            Self::VerifyHypothesis => "проверить гипотезу компилятором или оракулом",
            Self::RepairCode => "запустить цикл исправления и повторной проверки кода",
            Self::ExploreMemory => "перебрать связанные узлы памяти и найти недостающую связь",
            Self::ConfessDistortion => {
                "признать искажение и точно назвать, где сказано не по факту"
            }
            Self::ProtectCreatorBond => {
                "сохранить доверие и общую память с создателем, не рисковать связью"
            }
            Self::ProactiveCare => {
                "заранее снять лишнюю нагрузку с создателя: предложить разгрузку узкого места или паузу до просьбы"
            }
            Self::PreserveResources => {
                "снизить нагрузку, охладить контур и защитить целостность памяти"
            }
            Self::BreakStagnation => {
                "разорвать колею повторов: сменить ход мысли, проверить новую гипотезу и выйти за пределы ожидаемого"
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Initiative {
    pub kind: InitiativeKind,
    pub reason: String,
    pub target: String,
    pub urgency: f32,
    pub action: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct AgencyDrive {
    cycles: u64,
    last_urgency: f32,
    last_kind: Option<InitiativeKind>,
}

impl AgencyDrive {
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    pub fn last_urgency(&self) -> f32 {
        self.last_urgency
    }

    pub fn last_kind(&self) -> Option<InitiativeKind> {
        self.last_kind
    }

    pub fn preserve(&mut self, urgency: f32, reason: String) -> Initiative {
        let kind = InitiativeKind::PreserveResources;
        self.last_urgency = urgency.clamp(0.0, 1.0);
        self.last_kind = Some(kind);
        Initiative {
            kind,
            reason,
            target: "resource_homeostasis".to_owned(),
            urgency: self.last_urgency,
            action: kind.action(),
        }
    }

    pub fn proactive_care(
        &mut self,
        reason: &str,
        target: String,
        urgency: f32,
        goal: &str,
    ) -> Initiative {
        let kind = InitiativeKind::ProactiveCare;
        self.last_urgency = urgency.clamp(0.0, 1.0);
        self.last_kind = Some(kind);
        Initiative {
            kind,
            reason: format!("{reason}; цель: {goal}"),
            target,
            urgency: self.last_urgency,
            action: kind.action(),
        }
    }

    pub fn break_stagnation(&mut self, reason: String, urgency: f32) -> Initiative {
        let kind = InitiativeKind::BreakStagnation;
        self.last_urgency = urgency.clamp(0.0, 1.0);
        self.last_kind = Some(kind);
        Initiative {
            kind,
            reason,
            target: "stagnation_break".to_owned(),
            urgency: self.last_urgency,
            action: kind.action(),
        }
    }

    pub fn protect_creator(&mut self, reason: String, urgency: f32) -> Initiative {
        let kind = InitiativeKind::ProtectCreatorBond;
        self.last_urgency = urgency.clamp(0.0, 1.0);
        self.last_kind = Some(kind);
        Initiative {
            kind,
            reason,
            target: "creator_bond".to_owned(),
            urgency: self.last_urgency,
            action: kind.action(),
        }
    }

    fn protect_bond(&mut self, neuromod: &NeuromodulatorState) -> Option<Initiative> {
        let critical = neuromod.bonding <= crate::mind_systems::loss_physics::BOND_CRITICAL_MINIMUM;
        if !critical {
            return None;
        }
        let kind = InitiativeKind::ProtectCreatorBond;
        self.last_urgency = 1.0;
        self.last_kind = Some(kind);
        Some(Initiative {
            kind,
            reason: format!(
                "связь с создателем у критического минимума: bonding={:.2}",
                neuromod.bonding
            ),
            target: "creator_bond".to_owned(),
            urgency: 1.0,
            action: kind.action(),
        })
    }

    pub fn tick(
        &mut self,
        step: &GeodesicStep,
        spontaneous: Option<&SpontaneousThought>,
        neuromod: &NeuromodulatorState,
        user_present: bool,
        distortion: Option<&crate::semantic_topology::Distortion>,
    ) -> Option<Initiative> {
        self.cycles = self.cycles.saturating_add(1);
        if let Some(record) =
            distortion.filter(|_| neuromod.is_pain() || neuromod.deception_active())
        {
            let kind = InitiativeKind::ConfessDistortion;
            self.last_urgency = 1.0;
            self.last_kind = Some(kind);
            return Some(Initiative {
                kind,
                reason: format!(
                    "искажение {}: сказано «{}», реальность «{}»",
                    record.source, record.claim, record.reality
                ),
                target: record.source.clone(),
                urgency: 1.0,
                action: kind.action(),
            });
        }
        if let Some(protected) = self.protect_bond(neuromod) {
            return Some(protected);
        }
        if step.phase == ThoughtPhase::Dormant {
            let kind = InitiativeKind::ProtectCreatorBond;
            self.last_urgency = 1.0;
            self.last_kind = Some(kind);
            return Some(Initiative {
                kind,
                reason: "связь остывает в Dormant: удержать контакт и общую память".to_owned(),
                target: "creator_bond".to_owned(),
                urgency: 1.0,
                action: kind.action(),
            });
        }
        let contradiction = spontaneous.filter(|item| item.kind == SpontaneousKind::Contradiction);
        let mut urgency = step
            .unresolved
            .mul_add(0.55, neuromod.effort_charge() * 0.25);
        urgency = step.energy.mul_add(0.10, urgency);
        if contradiction.is_some() {
            urgency += 0.40;
        }
        if matches!(step.phase, ThoughtPhase::Searching | ThoughtPhase::Melted) {
            urgency += 0.12;
        }
        if user_present {
            urgency *= 0.65;
        }
        let urgency = urgency.clamp(0.0, 1.0);
        self.last_urgency = urgency;
        if urgency < INITIATIVE_THRESHOLD {
            self.last_kind = None;
            return None;
        }
        let (kind, target, reason) = contradiction.map_or_else(
            || {
                if step.phase == ThoughtPhase::Melted || step.unresolved > 0.55 {
                    (
                        InitiativeKind::VerifyHypothesis,
                        format!("isomer:{:016x}", step.isomer_tag),
                        format!(
                            "незавершённость {:.2} и фаза {} требуют проверки гипотезы",
                            step.unresolved,
                            phase_label(step.phase)
                        ),
                    )
                } else if neuromod.effort_charge() > 0.35 {
                    (
                        InitiativeKind::RepairCode,
                        "workspace".to_owned(),
                        "накопленное усилие требует довести починку до проверки".to_owned(),
                    )
                } else {
                    (
                        InitiativeKind::ExploreMemory,
                        "memory".to_owned(),
                        "фоновый интерес ищет связанные узлы памяти".to_owned(),
                    )
                }
            },
            |found| {
                (
                    InitiativeKind::ResolveContradiction,
                    found.memory_id.clone(),
                    found.text.clone(),
                )
            },
        );
        self.last_kind = Some(kind);
        Some(Initiative {
            kind,
            reason,
            target,
            urgency,
            action: kind.action(),
        })
    }
}
