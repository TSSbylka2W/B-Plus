use super::Lowerer;
use crate::module::{HirPipeline, HirPipelinePass, HirPipelineResource};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, PipelineItem};

impl Lowerer<'_> {
    pub fn lower_pipelines(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Pipeline(pipeline) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&pipeline.name) else {
                self.error(
                    "E0501",
                    format!("pipeline `{}` has no resolved declaration", pipeline.name),
                    item.span,
                    "declare the pipeline at module scope",
                );
                continue;
            };
            let lowered = self.lower_pipeline(pipeline, def, item.span);
            self.pipelines.push(lowered);
        }
        self.env.clear();
    }

    fn lower_pipeline(
        &mut self,
        pipeline: &PipelineItem,
        def: bpc_resolver::DefId,
        span: ByteSpan,
    ) -> HirPipeline {
        self.reset_locals();
        let mut resources = Vec::with_capacity(pipeline.resources.len());
        for resource in &pipeline.resources {
            let statements = self.lower_pipeline_statements(&resource.statements);
            resources.push(HirPipelineResource {
                name: resource.name.clone(),
                statements,
            });
        }
        let mut passes = Vec::with_capacity(pipeline.passes.len());
        for pass in &pipeline.passes {
            let statements = self.lower_pipeline_statements(&pass.statements);
            passes.push(HirPipelinePass {
                name: pass.name.clone(),
                statements,
            });
        }
        let locals = std::mem::take(&mut self.locals);
        HirPipeline {
            def,
            name: pipeline.name.clone(),
            resources,
            passes,
            locals,
            span,
        }
    }
}
