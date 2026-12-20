use crate::graph_svg::{arrow_marker, edge_point, escape};
use bpc_strict::PlanGraph;
use std::fmt::Write;

const NODE_W: f64 = 160.0;
const NODE_H: f64 = 54.0;
const GAP_X: f64 = 64.0;
const GAP_Y: f64 = 76.0;
const COLUMNS: usize = 4;
const PAD: f64 = 26.0;

fn pixels(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

pub fn plan_svg(plan: &PlanGraph, marker_id: &str) -> String {
    let count = plan.states.len();
    if count == 0 {
        return String::new();
    }
    let columns = pixels(count.min(COLUMNS));
    let rows = pixels(count.div_ceil(COLUMNS));
    let width = PAD.mul_add(2.0, columns.mul_add(NODE_W + GAP_X, -GAP_X));
    let height = PAD.mul_add(2.0, rows.mul_add(NODE_H + GAP_Y, -GAP_Y));
    let positions: Vec<(f64, f64)> = (0..count)
        .map(|index| {
            (
                pixels(index % COLUMNS).mul_add(NODE_W + GAP_X, PAD),
                pixels(index / COLUMNS).mul_add(NODE_H + GAP_Y, PAD),
            )
        })
        .collect();
    let mut out = String::new();
    let _ = write!(
        out,
        "<svg class=\"diagram\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"PLAN state graph\">{}",
        arrow_marker(marker_id)
    );
    for (index, state) in plan.states.iter().enumerate() {
        let Some(&(x, y)) = positions.get(index) else {
            continue;
        };
        for transition in &state.transitions {
            let Some(&(tx, ty)) = positions.get(transition.target) else {
                continue;
            };
            let guard = if transition.guarded { " [guard]" } else { "" };
            let label = format!("{}{}", transition.event, guard);
            if transition.target == index {
                self_loop(&mut out, x, y, marker_id, &label);
            } else {
                let (sx, sy) =
                    edge_point(x, y, NODE_W, NODE_H, tx + NODE_W / 2.0, ty + NODE_H / 2.0);
                let (ex, ey) =
                    edge_point(tx, ty, NODE_W, NODE_H, x + NODE_W / 2.0, y + NODE_H / 2.0);
                let _ = writeln!(
                    out,
                    "<line class=\"edge\" x1=\"{sx:.1}\" y1=\"{sy:.1}\" x2=\"{ex:.1}\" y2=\"{ey:.1}\" marker-end=\"url(#{marker_id})\"/>"
                );
                let _ = writeln!(
                    out,
                    "<text class=\"elabel\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>",
                    sx.midpoint(ex),
                    sy.midpoint(ey) - 6.0,
                    escape(&label)
                );
            }
        }
    }
    for (index, state) in plan.states.iter().enumerate() {
        let Some(&(x, y)) = positions.get(index) else {
            continue;
        };
        draw_state(&mut out, state, x, y, index == 0);
    }
    out.push_str("</svg>\n");
    out
}

fn self_loop(out: &mut String, x: f64, y: f64, marker_id: &str, label: &str) {
    let path = format!(
        "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
        NODE_W.mul_add(0.72, x),
        y,
        NODE_W.mul_add(0.72, x) + 34.0,
        y - 44.0,
        NODE_W.mul_add(0.28, x) + 34.0,
        y - 44.0,
        NODE_W.mul_add(0.28, x),
        y
    );
    let _ = writeln!(
        out,
        "<path class=\"edge\" d=\"{path}\" marker-end=\"url(#{marker_id})\"/>"
    );
    let _ = writeln!(
        out,
        "<text class=\"elabel\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>",
        NODE_W.mul_add(0.5, x),
        y - 50.0,
        escape(label)
    );
}

fn draw_state(out: &mut String, state: &bpc_strict::PlanState, x: f64, y: f64, initial: bool) {
    let class = if !state.reachable {
        "node missing"
    } else if state.final_state {
        "node final"
    } else if initial {
        "node initial"
    } else {
        "node"
    };
    let role = match (initial, state.final_state, state.reachable) {
        (_, _, false) => "unreachable",
        (true, true, true) => "initial, final",
        (true, false, true) => "initial",
        (false, true, true) => "final",
        (false, false, true) => "",
    };
    let _ = writeln!(
        out,
        "<g class=\"{class}\"><rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{NODE_W}\" height=\"{NODE_H}\" rx=\"10\"/>"
    );
    let name_y = if role.is_empty() { y + 32.0 } else { y + 24.0 };
    let _ = writeln!(
        out,
        "<text class=\"name\" x=\"{:.1}\" y=\"{name_y:.1}\" text-anchor=\"middle\">{}</text>",
        x.midpoint(x + NODE_W),
        escape(&state.name)
    );
    if !role.is_empty() {
        let _ = writeln!(
            out,
            "<text class=\"tag\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{role}</text>",
            x.midpoint(x + NODE_W),
            y + 42.0
        );
    }
    out.push_str("</g>\n");
}
