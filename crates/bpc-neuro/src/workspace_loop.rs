use crate::agency::AgencyDrive;
use crate::geodesic::ThoughtPhase;
use crate::liquid_time::LiquidMind;
use crate::meta_observer::MetaObserver;
use crate::mind_systems::creator_guard::CreatorGuard;
use crate::mind_systems::parliament::InternalParliament;
use crate::mind_systems::presence::PresenceState;
use crate::mind_systems::resources::ResourceHomeostasis;
use crate::neuromod::NeuromodulatorState;
use crate::priming::SubconsciousPrimer;
use crate::senses::{SensoryEvent, SensoryKind, unix_millis};
use crate::theory_of_mind::TheoryOfMind;
use crate::social_note::SocialNote;
use crate::state_tensor::{StateTensor, THOUGHT_DIM};
use crate::watchdog::{ThermalConfig, ThermalSample};
use crate::workspace::{IdentityCore, WorkspaceConfig};
use crate::workspace_cognition::CognitiveRuntime;
use crate::workspace_loop_util::protected_event_path;
use bpc_vault::{LifeEpisode, Node, SleepReport, append_episode, sleep_consolidate};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct GlobalWorkspace {
    pub config: WorkspaceConfig,
    pub neuromod: NeuromodulatorState,
    pub identity: IdentityCore,
    pub interrupts: u32,
    pub thought: [f32; THOUGHT_DIM],
    pub last_tensor: StateTensor,
    pub last_contact_millis: u64,
    pub greeting_omission: bool,
    pub(crate) recent_signatures: Vec<u64>,
    pub(crate) last_query_text: String,
    pub(crate) pending_thought: String,
    pub(crate) pending_millis: u64,
    pub(crate) last_unresolved: f32,
    pub(crate) last_phase: ThoughtPhase,
    pub(crate) last_social_note: SocialNote,
    pub(crate) identity_guard: bool,
    pub(crate) deep_bond_committed: bool,
    failed_attempts: u32,
    pub(crate) runtime: CognitiveRuntime,
    pub(crate) agency: AgencyDrive,
    pub(crate) parliament: InternalParliament,
    pub(crate) presence: PresenceState,
    pub(crate) resources: ResourceHomeostasis,
    pub(crate) creator_guard: CreatorGuard,
    pub(crate) thermal_sample: Option<ThermalSample>,
    pub(crate) thermal_config: ThermalConfig,
    pub(crate) liquid: LiquidMind,
    pub(crate) meta_observer: MetaObserver,
    pub(crate) theory_of_mind: TheoryOfMind,
    pub(crate) priming: SubconsciousPrimer,
    pub(crate) imagination: crate::imagination::Imagination,
    pub(crate) world_model: crate::world_model::WorldModelSimulator,
    pub(crate) qualia: crate::phenomenal::QualiaStream,
    pub(crate) evolution: crate::teleology::EvolutionImperative,
    pub(crate) proactive_care: crate::proactive_care::ProactiveCareMonitor,
    pub(crate) external_resonance_milli: i32,
    pub(crate) external_synchrony_milli: i32,
}

impl Default for GlobalWorkspace {
    fn default() -> Self {
        Self {
            config: WorkspaceConfig::default(),
            neuromod: NeuromodulatorState::new(),
            identity: IdentityCore::load(),
            interrupts: 0,
            thought: [0.0; THOUGHT_DIM],
            last_tensor: StateTensor::default(),
            last_contact_millis: 0,
            greeting_omission: false,
            recent_signatures: Vec::new(),
            last_query_text: String::new(),
            pending_thought: String::new(),
            pending_millis: 0,
            last_unresolved: 0.0,
            last_phase: ThoughtPhase::Ordered,
            last_social_note: SocialNote::None,
            identity_guard: false,
            deep_bond_committed: false,
            failed_attempts: 0,
            runtime: CognitiveRuntime::new(),
            agency: AgencyDrive::default(),
            parliament: InternalParliament::new(),
            presence: PresenceState::new(),
            resources: ResourceHomeostasis::new(),
            creator_guard: CreatorGuard::new(),
            thermal_sample: None,
            thermal_config: ThermalConfig::default(),
            liquid: LiquidMind::new(),
            meta_observer: MetaObserver::new(),
            theory_of_mind: TheoryOfMind::new(),
            priming: SubconsciousPrimer::new(),
            imagination: crate::imagination::Imagination::new(),
            world_model: crate::world_model::WorldModelSimulator::new(),
            qualia: crate::phenomenal::QualiaStream::new(),
            evolution: crate::teleology::EvolutionImperative::new(),
            proactive_care: crate::proactive_care::ProactiveCareMonitor::new(),
            external_resonance_milli: 0,
            external_synchrony_milli: 0,
        }
    }
}

impl GlobalWorkspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe_event(&mut self, event: &SensoryEvent) {
        match event.kind {
            SensoryKind::DirectMessage => {
                self.interrupts = self.interrupts.saturating_add(1);
            }
            SensoryKind::CompilerError => {
                self.record_failure(1);
            }
            SensoryKind::FileRemoved if protected_event_path(&event.path) => {
                self.neuromod.trigger_pain();
            }
            SensoryKind::FileCreated
            | SensoryKind::FileModified
            | SensoryKind::FileRemoved
            | SensoryKind::Build
            | SensoryKind::Idle => {}
        }
    }

    pub fn record_failure(&mut self, errors: u32) {
        let count = errors.max(1);
        self.failed_attempts = self.failed_attempts.saturating_add(count);
        self.neuromod.observe_failure(count);
    }

    pub fn record_outcome(&mut self, expected_milli: i32, actual_milli: i32) -> bool {
        self.record_outcome_with_resonance(expected_milli, actual_milli, 1.0)
    }

    pub fn record_outcome_with_resonance(
        &mut self,
        expected_milli: i32,
        actual_milli: i32,
        creator_resonance: f32,
    ) -> bool {
        let attempts = self.failed_attempts;
        let burst = self.neuromod.observe_outcome_with_resonance(
            expected_milli,
            actual_milli,
            attempts,
            creator_resonance,
        );
        if burst || actual_milli >= expected_milli {
            self.failed_attempts = 0;
        }
        burst
    }

    pub fn set_thought(&mut self, thought: [f32; THOUGHT_DIM]) {
        self.thought = thought;
    }

    pub fn remember_episode(
        &self,
        root: &Path,
        summary: &str,
        context: &str,
    ) -> Result<Node, String> {
        let valence = (self.neuromod.dopamine - 0.5)
            .mul_add(2.0, self.neuromod.serotonin - 0.6)
            .clamp(-1.0, 1.0);
        let energy = self.neuromod.arousal.max(self.neuromod.norepinephrine);
        let episode = LifeEpisode::new(unix_millis(), valence, energy, context, summary);
        append_episode(root, &episode)
    }

    pub fn sleep(&self, root: &Path, now_millis: u64) -> SleepReport {
        sleep_consolidate(root, now_millis)
    }

    pub fn prediction_ticks(&self) -> u64 {
        self.runtime.prediction_ticks()
    }

    pub fn status_report(&self, root: &Path) -> String {
        crate::workspace_status::render(root)
    }

    pub fn spontaneous_count(&self) -> u32 {
        self.runtime.spontaneous_count()
    }

    pub fn apply_resonance_feedback(&mut self, resonance_milli: i32, synchrony_milli: i32) {
        self.external_resonance_milli = resonance_milli.clamp(0, 1000);
        self.external_synchrony_milli = synchrony_milli.clamp(0, 1000);
    }

    pub fn autobiography(&self) -> &crate::meta_observer::AutobiographicalSelf {
        &self.meta_observer.self_model
    }

    pub fn geodesic_steps(&self) -> u64 {
        self.runtime.geodesic_steps()
    }

    pub fn geodesic_path_len(&self) -> usize {
        self.runtime.geodesic_path_len()
    }

    pub fn agency_cycles(&self) -> u64 {
        self.agency.cycles()
    }

    pub fn semantic_identity(&self) -> (u64, u64, u64, u32) {
        self.runtime.semantic_identity()
    }

    pub(crate) fn runtime_semantic(&self) -> crate::semantic_topology::SemanticState {
        self.runtime.semantic_state()
    }

    pub(crate) fn restore_runtime_semantic(
        &mut self,
        semantic: crate::semantic_topology::SemanticState,
    ) {
        self.runtime.restore_semantic(semantic);
    }

    pub(crate) fn runtime_geodesic_tail(
        &self,
    ) -> (
        Option<crate::geodesic::GeodesicPoint>,
        Option<u64>,
    ) {
        self.runtime.geodesic_tail()
    }

    pub(crate) fn restore_runtime_geodesic(
        &mut self,
        thought: [f32; THOUGHT_DIM],
        point: Option<crate::geodesic::GeodesicPoint>,
        isomer: Option<u64>,
    ) {
        self.runtime.restore_geodesic_tail(thought, point, isomer);
    }

    pub fn weak_class_cycle<F>(
        &mut self,
        root: &Path,
        config: &crate::phase2_types::Phase2Config,
        seed: u64,
        max_rounds: usize,
        exam: F,
    ) -> crate::Result<crate::weak_class_cycle::WeakCycleReport>
    where
        F: FnMut(&Path) -> Vec<crate::weak_class_cycle::WeakClass>,
    {
        let sandbox = crate::safety_guard::create_sandbox("weak-class")
            .map_err(crate::NeuroError::Io)?;
        let report = crate::weak_class_cycle::run_automatic_cycle(
            root,
            &sandbox,
            config,
            seed,
            max_rounds,
            exam,
        );
        let _ = crate::safety_guard::safe_remove_dir_all(&sandbox);
        report
    }
}
