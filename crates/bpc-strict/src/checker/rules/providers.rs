use super::Rules;
use super::capabilities::Capability;
use super::providers_names::{
    Names, collect_global_names, direct_capabilities, is_test_marked, reachable,
};
use bpc_parser::ast::{FunctionItem, ItemKind};
use bpc_services::{ProviderCatalog, ProviderPlan};
use std::collections::{BTreeMap, BTreeSet};

impl Rules<'_> {
    pub(super) fn check_test_providers(&mut self) {
        let program = self.program;
        let mut functions: BTreeMap<String, &FunctionItem> = BTreeMap::new();
        for item in program.items() {
            if let ItemKind::Function(function) = &item.kind {
                functions.insert(function.name.clone(), function);
            }
        }
        let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (name, function) in &functions {
            let mut names = Names::default();
            names.collect_block(&function.body);
            graph.insert(name.clone(), names.called);
        }
        let global_names = collect_global_names(program);
        let mut test_roots = BTreeSet::new();
        for test in program.tests() {
            self.check_test_provider(test, &functions, &graph, &global_names, &mut test_roots);
        }
        let mut excluded = BTreeSet::new();
        for (name, function) in &functions {
            if is_test_marked(function) {
                excluded.insert(name.clone());
            }
        }
        let mut roots = BTreeSet::new();
        if functions.contains_key("main") {
            roots.insert("main".to_owned());
        }
        for item in program.items() {
            super::providers_names::collect_item_roots(&item.kind, &mut roots);
        }
        let mut test_entries = excluded.clone();
        for called in &test_roots {
            if functions.contains_key(called) {
                test_entries.insert(called.clone());
            }
        }
        let allowed = reachable(&test_entries, &graph, &BTreeSet::new());
        let outside = reachable(&roots, &graph, &excluded);
        for name in &outside {
            let Some(function) = functions.get(name) else {
                continue;
            };
            let mut calls = Names::default();
            calls.collect_block(&function.body);
            for call in &calls.called {
                if begin_test_builtin(call) && !allowed.contains(call) {
                    return;
                }
                if begin_test_builtin(call) {
                    let help =
                        "call test control builtins only from test blocks or test-only helpers";
                    self.report(
                        "E0470",
                        format!("test control builtin `{call}` is forbidden outside tests"),
                        function.body.span,
                        help,
                    );
                }
            }
        }
    }

    fn check_test_builtin_providers(
        &mut self,
        test_name: &str,
        span: bpc_diagnostics::ByteSpan,
        plan: &ProviderPlan,
        used: &BTreeSet<String>,
    ) {
        let needs_clock = used.iter().any(|name| {
            matches!(
                name.as_str(),
                "test_clock_set" | "test_clock_advance" | "test_clock_now"
            )
        });
        let needs_rng = used.iter().any(|name| name == "test_rng_seed");
        let needs_fs = used.iter().any(|name| name == "test_fs_reset");
        if needs_clock && plan.clock_fixed().is_none() {
            self.report(
                "E0470",
                format!("test `{test_name}` uses test clock control without a clock provider"),
                span,
                "add `Clock.Manual` or `Clock.Fixed(ms)` to the test `provide` block",
            );
        }
        if needs_rng && plan.rng_seed().is_none() {
            self.report(
                "E0470",
                format!("test `{test_name}` uses test random seeding without a random provider"),
                span,
                "add `Random.Fixed(seed)` to the test `provide` block",
            );
        }
        if needs_fs && !plan.fs_mem() {
            self.report(
                "E0470",
                format!("test `{test_name}` resets the test filesystem without `Fs.Mem`"),
                span,
                "add `Fs.Mem` to the test `provide` block",
            );
        }
    }

    fn check_test_provider(
        &mut self,
        test: &bpc_parser::ast::TestItem,
        functions: &BTreeMap<String, &FunctionItem>,
        graph: &BTreeMap<String, BTreeSet<String>>,
        global_names: &BTreeSet<String>,
        test_roots: &mut BTreeSet<String>,
    ) {
        let mut used_from_tests = BTreeSet::new();
        let mut names = Names::default();
        names.collect_block(&test.body);
        let mut local_roots = BTreeSet::new();
        for called in &names.called {
            local_roots.insert(called.clone());
            test_roots.insert(called.clone());
        }
        let plan = match ProviderPlan::from_names(&test.provided) {
            Ok(plan) => plan,
            Err(invalid) => {
                let help = ProviderCatalog::help();
                self.report(
                    "E0470",
                    format!("unknown provider `{invalid}` in test `{}`", test.name),
                    test.body.span,
                    &help,
                );
                return;
            }
        };
        let used = reachable(&local_roots, graph, &BTreeSet::new());
        let mut required = direct_capabilities(&names);
        if names
            .referenced
            .iter()
            .any(|name| global_names.contains(name))
        {
            required.insert(Capability::Global);
        }
        for function_name in &used {
            if let Some(id) = self.index.function_ids.get(function_name) {
                required.extend(self.capabilities.required_caps(*id));
            }
            if !functions.contains_key(function_name) {
                return;
            }
            if let Some(calls) = graph.get(function_name) {
                for call in calls {
                    if let Some(cap) = Capability::from_effect(call) {
                        required.insert(cap);
                    }
                    if matches!(
                        call.as_str(),
                        "net_tcp_connect" | "net_tcp_connect_timeout" | "net_udp_send_to"
                    ) {
                        required.insert(Capability::NetLocal);
                    }
                    if begin_test_builtin(call) {
                        used_from_tests.insert(call.clone());
                    }
                }
            }
        }
        for call in &names.called {
            if begin_test_builtin(call) {
                used_from_tests.insert(call.clone());
            }
        }
        for capability in required {
            if plan.covers_capability(capability.label()) {
                return;
            }
            let mapped = ProviderCatalog::provider_for_capability(capability.label());
            let suggestion = if mapped.is_empty() {
                capability.label().to_owned()
            } else {
                mapped.to_owned()
            };
            let help = format!("add `{suggestion}` to the test `provide` block");
            self.report(
                "E0470",
                format!(
                    "test `{}` requires capability `{}` but `provide` has no matching provider",
                    test.name,
                    capability.label()
                ),
                test.body.span,
                &help,
            );
        }
        self.check_test_builtin_providers(&test.name, test.body.span, &plan, &used_from_tests);
    }
}

fn begin_test_builtin(name: &str) -> bool {
    bpc_hir_builtin_test_name(name)
}

fn bpc_hir_builtin_test_name(name: &str) -> bool {
    matches!(
        name,
        "test_clock_set"
            | "test_clock_advance"
            | "test_clock_now"
            | "test_rng_seed"
            | "test_fs_reset"
    )
}
