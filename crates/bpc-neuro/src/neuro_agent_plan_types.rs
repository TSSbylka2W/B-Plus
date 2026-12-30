use crate::neuro_agent_ir::FlowIr;
use crate::neuro_agent_plan_text::array_fixed_length;
use crate::verify_pool_types::CodeLanguage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskIntent {
    Add,
    Subtract,
    Multiply,
    CompareEqual,
    CompareOrder,
    Classify,
    Clamp,
    Max,
    Min,
    Absolute,
    SumLoop,
    Reset,
    Noop,
    Generic,
}

impl TaskIntent {
    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::CompareEqual => "compare_equal",
            Self::CompareOrder => "compare_order",
            Self::Classify => "classify",
            Self::Clamp => "clamp",
            Self::Max => "max",
            Self::Min => "min",
            Self::Absolute => "absolute",
            Self::SumLoop => "sum_loop",
            Self::Reset => "reset",
            Self::Noop => "noop",
            Self::Generic => "generic",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlanRequirements {
    pub require_branch: bool,
    pub require_loop: bool,
    pub require_const: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskPlan {
    pub language: CodeLanguage,
    pub name: String,
    pub params: Vec<(String, String)>,
    pub return_type: String,
    pub intent: TaskIntent,
    pub vault_query: String,
    pub entities: Vec<String>,
    pub conditions: Vec<String>,
    pub constants: Vec<String>,
    pub edge_cases: Vec<String>,
    pub requires: PlanRequirements,
    pub threshold: i64,
    pub labels: Vec<i64>,
    pub low: i64,
    pub high: i64,
    pub low_expr: String,
    pub high_expr: String,
    pub loop_bound: String,
    pub optimize: bool,
    pub bottlenecks: Vec<String>,
    pub optimization_formulas: Vec<String>,
    pub ir: FlowIr,
}

impl TaskPlan {
    pub fn primary_param(&self) -> &str {
        self.params
            .first()
            .map_or("value_0", |(name, _)| name.as_str())
    }

    pub fn primary_type(&self) -> &str {
        self.params
            .first()
            .map_or("i64", |(_, ty)| ty.as_str())
    }

    pub fn second_param(&self) -> Option<&str> {
        self.params.get(1).map(|(name, _)| name.as_str())
    }

    pub fn array_param(&self) -> Option<(&str, &str)> {
        self.params
            .iter()
            .find(|(_, ty)| {
                let trimmed = ty.trim();
                trimmed.starts_with('[')
                    || trimmed.starts_with("&[")
                    || trimmed.starts_with("Vec<")
            })
            .map(|(name, ty)| (name.as_str(), ty.as_str()))
    }

    pub fn array_fixed_len(&self) -> Option<i64> {
        self.array_param()
            .and_then(|(_, ty)| array_fixed_length(ty))
    }

    pub fn has_return(&self) -> bool {
        let trimmed = self.return_type.trim();
        !trimmed.is_empty() && trimmed != "()" && trimmed != "void"
    }

    pub fn summary(&self) -> Vec<String> {
        vec![
            format!(
                "intent={} branch={} loop={} const={}",
                self.intent.label(),
                self.requires.require_branch,
                self.requires.require_loop,
                self.requires.require_const
            ),
            format!(
                "entities: return={} params={}",
                self.return_type,
                self.entities.join(", ")
            ),
            format!("conditions: {}", self.conditions.join("; ")),
            format!("constants: {}", self.constants.join("; ")),
            format!("edge_cases: {}", self.edge_cases.join("; ")),
            format!(
                "bottlenecks: {} optimization: {}",
                self.bottlenecks.join("; "),
                self.optimize
            ),
            format!("formulas: {}", self.optimization_formulas.join("; ")),
            format!("ir: {}", self.ir.summary()),
        ]
    }
}
