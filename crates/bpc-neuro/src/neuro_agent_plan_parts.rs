use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_opt::{bottlenecks, planned_formulas};
use crate::neuro_agent_plan_intent::has_any;
use crate::neuro_agent_plan_outputs;
use crate::neuro_agent_plan_text::{array_fixed_length, build_vault_query, find_rounds};
use crate::neuro_agent_plan_types::{PlanRequirements, TaskIntent, TaskPlan};

pub struct Analysis<'a> {
    pub task: &'a AgentTask,
    pub contract: &'a Contract,
    pub description: &'a str,
    pub combined_lower: &'a str,
    pub description_lower: &'a str,
    pub intent: TaskIntent,
    pub array: Option<(&'a str, &'a str)>,
    pub threshold: i64,
    pub threshold_explicit: bool,
    pub low: i64,
    pub high: i64,
    pub labels: Vec<i64>,
    pub vault_context: &'a str,
}

pub struct Flags {
    pub require_const: bool,
    pub require_loop: bool,
    pub require_branch: bool,
}

pub struct Bounds {
    pub bound_expr: String,
    pub low_expr: String,
    pub high_expr: String,
    pub loop_const_value: i64,
    pub loop_bound: String,
}

use crate::neuro_agent_plan_bounds::{branch_required, clamp_bounds, threshold_param};
impl Analysis<'_> {
    fn flags(&self, threshold_parameter: Option<&str>) -> Flags {
        let lower = self.combined_lower;
        let description_lower = self.description_lower;
        let array_fixed = self.array.and_then(|(_, ty)| array_fixed_length(ty));
        let loop_const = match self.intent {
            TaskIntent::SumLoop => {
                array_fixed.is_some()
                    || (self.array.is_none()
                        && (self.contract.params.is_empty()
                            || has_any(
                                description_lower,
                                &["const", "rounds", "round", "fixed", "repeat"],
                            )))
            }
            _ => false,
        };
        let clamp_params =
            self.intent == TaskIntent::Clamp && clamp_bounds(&self.contract.params).is_some();
        let require_const = ((matches!(self.intent, TaskIntent::Classify)
            && threshold_parameter.is_none())
            || (self.intent == TaskIntent::Clamp && !clamp_params)
            || has_any(lower, &["const", "constant", "РєРѕРЅСЃС‚Р°РЅС‚"])
            || loop_const)
            && !clamp_params;
        let require_loop = self.intent == TaskIntent::SumLoop
            || self.array.is_some()
            || has_any(
                lower,
                &[
                    "loop",
                    "for ",
                    "while",
                    "iterate",
                    "array",
                    "slice",
                    "С†РёРєР»",
                    "РјР°СЃСЃРёРІ",
                ],
            );
        let progression = self.intent == TaskIntent::SumLoop && self.array.is_none() && !loop_const;
        let require_branch = branch_required(self.intent)
            || progression
            || (has_any(
                lower,
                &[
                    "if ",
                    "when",
                    "branch",
                    "condition",
                    "negative",
                    "positive",
                    "threshold",
                    "clamp",
                    "РµСЃР»Рё",
                    "РІРµС‚РІ",
                    "СѓСЃР»РѕРІ",
                    "РѕС‚СЂРёС†Р°С‚",
                    "РЅРѕР»СЊ",
                    "РїРѕСЂРѕРі",
                    "РґРёР°РїР°Р·РѕРЅ",
                ],
            ) && !matches!(
                self.intent,
                TaskIntent::CompareEqual
                    | TaskIntent::CompareOrder
                    | TaskIntent::SumLoop
                    | TaskIntent::Reset
                    | TaskIntent::Noop
            ));
        Flags {
            require_const,
            require_loop,
            require_branch,
        }
    }

    fn bounds(&self, flags: &Flags, threshold_parameter: Option<&str>) -> Bounds {
        let second = self
            .contract
            .params
            .get(1)
            .map_or("right_value", |(name, _)| name.as_str());
        let first = self
            .contract
            .params
            .first()
            .map_or("value_0", |(name, _)| name.as_str());
        let bound_fallback =
            if self.intent == TaskIntent::CompareOrder && self.contract.params.len() >= 2 {
                second.to_owned()
            } else if flags.require_const
                && matches!(self.intent, TaskIntent::Classify | TaskIntent::Clamp)
            {
                "THRESHOLD_0".to_owned()
            } else {
                self.threshold.to_string()
            };
        let bound_expr =
            threshold_parameter.map_or_else(|| bound_fallback, |parameter| parameter.to_owned());
        let clamp_pair = if self.intent == TaskIntent::Clamp {
            clamp_bounds(&self.contract.params)
        } else {
            None
        };
        let (low_expr, high_expr) = match clamp_pair {
            Some((low, high)) => (low, high),
            None if flags.require_const && self.intent == TaskIntent::Clamp => {
                ("MIN_VALUE".to_owned(), "MAX_VALUE".to_owned())
            }
            None => (self.low.to_string(), self.high.to_string()),
        };
        let array_fixed = self.array.and_then(|(_, ty)| array_fixed_length(ty));
        let loop_const_value =
            array_fixed.unwrap_or_else(|| find_rounds(self.description).unwrap_or(4).max(1));
        let loop_const = flags.require_const && self.intent == TaskIntent::SumLoop;
        let loop_bound = if !flags.require_loop {
            String::new()
        } else if let Some((name, ty)) = self.array {
            if loop_const {
                "LENGTH_0".to_owned()
            } else if array_fixed_length(ty).is_none() {
                format!("len({name})")
            } else {
                array_fixed_length(ty).unwrap_or(4).to_string()
            }
        } else if loop_const {
            "ROUNDS_0".to_owned()
        } else if !self.contract.params.is_empty() {
            first.to_owned()
        } else {
            "4".to_owned()
        };
        Bounds {
            bound_expr,
            low_expr,
            high_expr,
            loop_const_value,
            loop_bound,
        }
    }

    fn optimization_parts(&self) -> (bool, Vec<String>, Vec<String>) {
        let opt_source = self
            .task
            .seed_source
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or(self.task.signature.as_str());
        let source_bottlenecks = if self.task.optimize || self.task.seed_source.is_some() {
            bottlenecks(opt_source)
        } else {
            Vec::new()
        };
        let optimize_hint = self.task.optimize
            || has_any(
                self.combined_lower,
                &[
                    "optimize",
                    "optimiz",
                    "swar",
                    "bit mask",
                    "tiling",
                    "РѕРїС‚РёРјРёР·",
                ],
            );
        let optimization_formulas = if optimize_hint || self.task.seed_source.is_some() {
            planned_formulas(opt_source, self.vault_context)
        } else {
            Vec::new()
        };
        (optimize_hint, source_bottlenecks, optimization_formulas)
    }

    pub fn build(&self) -> TaskPlan {
        let threshold_parameter = threshold_param(&self.contract.params);
        let flags = self.flags(threshold_parameter.as_deref());
        let bounds = self.bounds(&flags, threshold_parameter.as_deref());
        let mut conditions = neuro_agent_plan_outputs::conditions(self, &flags, &bounds);
        let mut constants = neuro_agent_plan_outputs::constants(
            self,
            &flags,
            &bounds,
            threshold_parameter.as_deref(),
        );
        let ir = crate::neuro_agent_ir_plan::build_ir(
            &self.contract.name,
            &self.contract.params,
            &self.contract.return_type,
            self.description,
            self.vault_context,
            self.intent,
            &bounds.loop_bound,
        );
        let (require_branch, require_loop, require_const) = if ir.explicit_rules > 0 {
            conditions =
                crate::neuro_agent_ir_plan::conditions_for_language(&ir, self.task.language);
            constants.retain(|item| {
                item.split_once('=').is_some_and(|(name, _)| {
                    crate::neuro_agent_ir_plan::constant_used(&ir, name.trim())
                })
            });
            (
                conditions.iter().any(|item| item.starts_with("if ")),
                ir.looped,
                !constants.is_empty(),
            )
        } else {
            (
                flags.require_branch,
                flags.require_loop,
                flags.require_const,
            )
        };
        let entities = neuro_agent_plan_outputs::entities(self);
        let edge_cases = neuro_agent_plan_outputs::edge_cases(self, &flags);
        let (optimize_hint, source_bottlenecks, optimization_formulas) = self.optimization_parts();
        let effective_intent = if ir.explicit_rules > 0 {
            TaskIntent::Generic
        } else {
            self.intent
        };
        TaskPlan {
            language: self.task.language,
            name: self.contract.name.clone(),
            params: self.contract.params.clone(),
            return_type: self.contract.return_type.clone(),
            intent: effective_intent,
            vault_query: build_vault_query(self.task),
            entities,
            conditions,
            constants,
            edge_cases,
            requires: PlanRequirements {
                require_branch,
                require_loop,
                require_const,
            },
            threshold: self.threshold,
            labels: self.labels.clone(),
            low: self.low,
            high: self.high,
            low_expr: bounds.low_expr.clone(),
            high_expr: bounds.high_expr.clone(),
            loop_bound: bounds.loop_bound,
            optimize: optimize_hint,
            bottlenecks: source_bottlenecks,
            optimization_formulas,
            ir,
        }
    }
}
