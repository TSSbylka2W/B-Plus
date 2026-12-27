use crate::spec::{ProviderSpec, Service};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProviderPlan {
    specs: Vec<ProviderSpec>,
}

impl ProviderPlan {
    pub fn from_names(names: &[String]) -> Result<Self, String> {
        let mut specs: Vec<ProviderSpec> = Vec::new();
        for name in names {
            let Some(spec) = ProviderSpec::parse(name) else {
                return Err(name.clone());
            };
            if !specs.contains(&spec) {
                specs.push(spec);
            }
        }
        specs.sort();
        Ok(Self { specs })
    }

    pub fn specs(&self) -> &[ProviderSpec] {
        &self.specs
    }

    pub fn spec_for(&self, service: Service) -> Option<&ProviderSpec> {
        self.specs
            .iter()
            .find(|spec| spec.service() == Some(service))
    }

    pub fn covers_capability(&self, capability: &str) -> bool {
        self.specs
            .iter()
            .any(|spec| spec.covers_capability(capability))
    }

    pub fn canonical_key(&self) -> String {
        self.specs
            .iter()
            .map(ProviderSpec::canonical)
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn fs_mem(&self) -> bool {
        self.spec_for(Service::Fs).is_some()
    }

    pub fn net_mock(&self) -> bool {
        self.spec_for(Service::Net).is_some()
    }

    pub fn stdio_capture(&self) -> bool {
        self.spec_for(Service::Stdio).is_some()
    }

    pub fn clock_manual(&self) -> bool {
        matches!(
            self.spec_for(Service::Clock),
            Some(ProviderSpec::ClockManual)
        )
    }

    pub fn clock_fixed(&self) -> Option<u64> {
        match self.spec_for(Service::Clock) {
            Some(ProviderSpec::ClockFixed(value)) => Some(*value),
            Some(ProviderSpec::ClockManual) => Some(0),
            _ => None,
        }
    }

    pub fn rng_seed(&self) -> Option<u64> {
        match self.spec_for(Service::Random) {
            Some(ProviderSpec::RandomFixed(seed)) => Some(*seed),
            _ => None,
        }
    }
}

pub struct ProviderCatalog;

impl ProviderCatalog {
    pub const NAMES: [&'static str; 6] = [
        "Clock.Manual",
        "Clock.Fixed(ms)",
        "Fs.Mem",
        "Random.Fixed(seed)",
        "Net.Mock",
        "Stdio.Capture",
    ];

    pub fn is_known(name: &str) -> bool {
        ProviderSpec::parse(name).is_some()
    }

    pub fn plan(names: &[String]) -> Result<ProviderPlan, String> {
        ProviderPlan::from_names(names)
    }

    pub fn missing_capabilities(provided: &ProviderPlan, required: &[&str]) -> Vec<String> {
        let mut missing = BTreeSet::new();
        for capability in required {
            if !provided.covers_capability(capability) {
                missing.insert((*capability).to_owned());
            }
        }
        missing.into_iter().collect()
    }

    pub fn help() -> String {
        format!("use a provider: {}", Self::NAMES.join(", "))
    }

    pub fn provider_for_capability(capability: &str) -> &'static str {
        match capability {
            "Fs" => "Fs.Mem",
            "Net" | "NetLocal" => "Net.Mock",
            _ => "",
        }
    }
}
