use crate::graph_pipeline::PipelineInfo;
use crate::graph_svg::{arrow_marker, escape};
use std::fmt::Write;

const PAD: f64 = 26.0;
const RESOURCE_W: f64 = 200.0;
const PASS_W: f64 = 220.0;
const NODE_H: f64 = 44.0;
const ROW_GAP: f64 = 64.0;
const COLUMN_GAP: f64 = 70.0;

struct PipeLayout {
    width: f64,
    height: f64,
    resources: Vec<(f64, f64)>,
    passes: Vec<(f64, f64)>,
}

fn resource_is_left(pipeline: &PipelineInfo, index: usize) -> bool {
    let Some(resource) = pipeline.resources.get(index) else {
        return true;
    };
    let output = resource.kind.as_deref() == Some("output");
    let read_by_pass = pipeline
        .passes
        .iter()
        .any(|pass| pass.reads.contains(&resource.name));
    output && !read_by_pass
}

fn pixels(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

fn layout(pipeline: &PipelineInfo) -> PipeLayout {
    let left_x = PAD;
    let pass_x = left_x + RESOURCE_W + COLUMN_GAP;
    let right_x = pass_x + PASS_W + COLUMN_GAP;
    let resource_count = pipeline.resources.len();
    let rows = resource_count.max(pipeline.passes.len()).max(1);
    let row_y = |row: usize| pixels(row).mul_add(NODE_H + ROW_GAP, PAD);
    let mut left_rows = 0_usize;
    let mut right_rows = 0_usize;
    let mut resources = Vec::with_capacity(resource_count);
    for index in 0..resource_count {
        if resource_is_left(pipeline, index) {
            resources.push((left_x, row_y(left_rows)));
            left_rows += 1;
        } else {
            resources.push((right_x, row_y(right_rows)));
            right_rows += 1;
        }
    }
    let passes = (0..pipeline.passes.len())
        .map(|row| (pass_x, row_y(row)))
        .collect();
    let width = (RESOURCE_W + PAD + COLUMN_GAP).mul_add(2.0, PASS_W);
    let height = PAD.mul_add(2.0, pixels(rows).mul_add(NODE_H + ROW_GAP, -ROW_GAP));
    PipeLayout {
        width,
        height,
        resources,
        passes,
    }
}

pub fn pipeline_svg(pipeline: &PipelineInfo, marker_id: &str) -> String {
    let layout = layout(pipeline);
    let mut out = String::new();
    let _ = write!(
        out,
        "<svg class=\"diagram\" viewBox=\"0 0 {:.0} {:.0}\" role=\"img\" aria-label=\"pipeline graph\">{}",
        layout.width,
        layout.height,
        arrow_marker(marker_id)
    );
    draw_edges(&mut out, pipeline, &layout, marker_id);
    draw_nodes(&mut out, pipeline, &layout);
    out.push_str("</svg>\n");
    out
}

fn draw_edges(out: &mut String, pipeline: &PipelineInfo, layout: &PipeLayout, marker_id: &str) {
    for (pass_index, pass) in pipeline.passes.iter().enumerate() {
        let Some(&(px, py)) = layout.passes.get(pass_index) else {
            continue;
        };
        for read in &pass.reads {
            if let Some((rx, ry, left)) = resource_at(pipeline, layout, read) {
                if left {
                    edge(
                        out,
                        rx + RESOURCE_W,
                        ry + NODE_H / 2.0,
                        px,
                        py + NODE_H / 2.0,
                        "read",
                        marker_id,
                    );
                } else {
                    edge(
                        out,
                        rx,
                        ry + NODE_H / 2.0,
                        px + PASS_W,
                        py + NODE_H / 2.0,
                        "read",
                        marker_id,
                    );
                }
            }
        }
        for written in &pass.writes {
            if let Some((rx, ry, left)) = resource_at(pipeline, layout, written) {
                if left {
                    edge(
                        out,
                        px,
                        py + NODE_H / 2.0,
                        rx + RESOURCE_W,
                        ry + NODE_H / 2.0,
                        "write",
                        marker_id,
                    );
                } else {
                    edge(
                        out,
                        px + PASS_W,
                        py + NODE_H / 2.0,
                        rx,
                        ry + NODE_H / 2.0,
                        "write",
                        marker_id,
                    );
                }
            }
        }
    }
}

fn resource_at(
    pipeline: &PipelineInfo,
    layout: &PipeLayout,
    name: &str,
) -> Option<(f64, f64, bool)> {
    let index = pipeline
        .resources
        .iter()
        .position(|resource| resource.name == name)?;
    let &(x, y) = layout.resources.get(index)?;
    Some((x, y, resource_is_left(pipeline, index)))
}

fn edge(out: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, label: &str, marker_id: &str) {
    let _ = writeln!(
        out,
        "<line class=\"edge\" x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" marker-end=\"url(#{marker_id})\"/>"
    );
    let _ = writeln!(
        out,
        "<text class=\"elabel\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{label}</text>",
        x1.midpoint(x2),
        y1.midpoint(y2) - 5.0
    );
}

fn draw_nodes(out: &mut String, pipeline: &PipelineInfo, layout: &PipeLayout) {
    for (index, resource) in pipeline.resources.iter().enumerate() {
        let Some(&(x, y)) = layout.resources.get(index) else {
            continue;
        };
        let kind = resource.kind.as_deref().unwrap_or("resource");
        let class = if resource_is_left(pipeline, index) {
            "node resource"
        } else {
            "node output"
        };
        let _ = writeln!(
            out,
            "<g class=\"{class}\"><rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{RESOURCE_W}\" height=\"{NODE_H}\" rx=\"9\"/>"
        );
        let _ = writeln!(
            out,
            "<text class=\"name\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{} <tspan class=\"tag\">· {}</tspan></text>",
            x + RESOURCE_W / 2.0,
            y + 27.0,
            escape(&resource.name),
            escape(kind)
        );
        out.push_str("</g>\n");
    }
    for (index, pass) in pipeline.passes.iter().enumerate() {
        let Some(&(x, y)) = layout.passes.get(index) else {
            continue;
        };
        let subtitle = pass
            .shader
            .as_deref()
            .or(pass.dispatch.as_deref())
            .unwrap_or("");
        let _ = writeln!(
            out,
            "<g class=\"node pass\"><rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{PASS_W}\" height=\"{NODE_H}\" rx=\"9\"/>"
        );
        if subtitle.is_empty() {
            let _ = writeln!(
                out,
                "<text class=\"name\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>",
                x + PASS_W / 2.0,
                y + 27.0,
                escape(&pass.name)
            );
        } else {
            let _ = writeln!(
                out,
                "<text class=\"name\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{} <tspan class=\"tag\">· {}</tspan></text>",
                x + PASS_W / 2.0,
                y + 27.0,
                escape(&pass.name),
                escape(subtitle)
            );
        }
        out.push_str("</g>\n");
    }
}
