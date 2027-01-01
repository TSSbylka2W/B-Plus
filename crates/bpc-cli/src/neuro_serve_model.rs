use crate::error::CliError;
use bpc_neuro::ask_session::AskSession;
use bpc_neuro::brain_ask::BrainModel as AskBrain;
use bpc_neuro::brain_model::BrainModel as SpikeBrain;
use bpc_neuro::lobe_engineering;
use bpc_neuro::lobes::activation_from_query;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub struct UnifiedMind {
    ask: AskBrain,
    session: Mutex<AskSession>,
    spike_path: PathBuf,
    spike: OnceLock<Result<SpikeBrain, String>>,
}

impl UnifiedMind {
    fn new(ask: AskBrain, spike_path: PathBuf, root_path: &Path) -> Self {
        Self {
            ask,
            session: Mutex::new(AskSession::load(root_path)),
            spike_path,
            spike: OnceLock::new(),
        }
    }

    fn idle_tick(&self, now_millis: u64) {
        if let Ok(mut session) = self.session.try_lock() {
            session.idle_tick(now_millis);
        }
    }

    fn spike(&self) -> Result<&SpikeBrain, String> {
        self.spike
            .get_or_init(|| {
                SpikeBrain::load_path(&self.spike_path).map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(|error| error.clone())
    }

    fn run_engineering(&self, root: &Path, query: &str) -> Result<(), String> {
        let brain = self.spike()?;
        let state = lobe_engineering::state_for_root(root);
        let _outcome = lobe_engineering::run(root, query, brain, &state);
        Ok(())
    }
}

pub enum ServeModel {
    Unified(Box<UnifiedMind>),
    Spike(SpikeBrain),
}

impl ServeModel {
    pub fn save_path(&self, path: &Path) -> Result<(), String> {
        match self {
            Self::Spike(brain) => brain.save_path(path).map_err(|error| error.to_string()),
            Self::Unified(_) => Ok(()),
        }
    }

    pub fn idle_tick(&self, now_millis: u64) {
        if let Self::Unified(mind) = self {
            mind.idle_tick(now_millis);
        }
    }
}

pub struct Completion {
    pub content: String,
    pub prompt_tokens: usize,
    pub generated_tokens: usize,
}

fn ask_completion(
    ask: &AskBrain,
    session: &mut AskSession,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<Completion, String> {
    let result = ask
        .complete_session(session, root, query, max_new)
        .map_err(|error| error.to_string())?;
    Ok(Completion {
        content: result.answer.trim().to_owned(),
        prompt_tokens: result.prompt_tokens.len(),
        generated_tokens: result.generated.len().max(1),
    })
}

pub fn complete_model(
    model: &ServeModel,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<Completion, String> {
    match model {
        ServeModel::Unified(mind) => {
            let intent = activation_from_query(query);
            if intent.engineering_requested() {
                mind.run_engineering(root, query)?;
            }
            let mut session = mind
                .session
                .lock()
                .map_err(|_| "mind session lock poisoned".to_owned())?;
            ask_completion(&mind.ask, &mut session, root, query, max_new)
        }
        ServeModel::Spike(brain) => crate::neuro_chat::run_prompt(root, query)
            .map_or_else(|_| Ok(free_completion(brain, query)), Ok),
    }
}

fn free_completion(brain: &SpikeBrain, query: &str) -> Completion {
    let language = lobe_engineering::detect_language(query);
    let signature = lobe_engineering::extract_signature(query, language);
    let tokenizer = bpc_neuro::code_tokenizer::CodeTokenizer::seeded();
    let request = bpc_neuro::neuro_agent_snn::DecodeRequest {
        language,
        signature: &signature,
        task: query,
        feedback: "",
        vault_context: "",
    };
    let attention = bpc_neuro::spiking_attention::SpikingAttention::new().ok();
    let (_, sources) = bpc_neuro::neuro_agent_snn::decode_batch(
        attention.as_ref(),
        brain,
        &tokenizer,
        &request,
        8,
        0,
    );
    let mut content = sources
        .into_iter()
        .filter(|source| !source.trim().is_empty())
        .max_by_key(String::len)
        .unwrap_or_else(|| format!("{signature}\n"));
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let prompt_tokens = tokenizer.encode(query).len();
    let generated_tokens = tokenizer.encode(&content).len();
    Completion {
        content,
        prompt_tokens,
        generated_tokens,
    }
}

fn spike_path_for(root_path: &Path, brain_path: &Path) -> PathBuf {
    let default = root_path.join(".bpc").join("neuro_gpu_snn.bin");
    if default.exists() {
        return default;
    }
    brain_path
        .parent()
        .map_or_else(|| default.clone(), |parent| parent.join("neuro_gpu_snn.bin"))
}

pub fn load_serve_model(
    root_path: &Path,
    brain_path: &Path,
) -> Result<(Option<ServeModel>, String), CliError> {
    let ask_error = match AskBrain::load(brain_path) {
        Ok(model) => {
            let spike_path = spike_path_for(root_path, brain_path);
            let backend = if spike_path.exists() {
                "7d+spike-lazy".to_owned()
            } else {
                "7d".to_owned()
            };
            return Ok((
                Some(ServeModel::Unified(Box::new(UnifiedMind::new(
                    model,
                    spike_path,
                    root_path,
                )))),
                backend,
            ));
        }
        Err(error) => error,
    };
    match SpikeBrain::load_path(brain_path) {
        Ok(model) => {
            let backend = format!(
                "snn02 layers={} neurons={} params={}",
                model.shape.layers,
                model.shape.neurons,
                model.shape.params()
            );
            Ok((Some(ServeModel::Spike(model)), backend))
        }
        Err(spike_error) => {
            let fallback = root_path.join(".bpc").join("neuro_7d_brain.bin");
            if brain_path != fallback.as_path()
                && let Ok(model) = AskBrain::load(&fallback)
            {
                let spike_path = spike_path_for(root_path, &fallback);
                return Ok((
                    Some(ServeModel::Unified(Box::new(UnifiedMind::new(
                        model,
                        spike_path,
                        root_path,
                    )))),
                    "7d-fallback".to_owned(),
                ));
            }
            Err(CliError::Runtime(format!(
                "cannot load brain {}: ask={ask_error} snn={spike_error}",
                brain_path.display()
            )))
        }
    }
}
