pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub fn arrow_marker(id: &str) -> String {
    format!(
        "<defs><marker id=\"{id}\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"#475569\"/></marker></defs>"
    )
}

pub fn edge_point(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    toward_x: f64,
    toward_y: f64,
) -> (f64, f64) {
    let center_x = x + width / 2.0;
    let center_y = y + height / 2.0;
    let dx = toward_x - center_x;
    let dy = toward_y - center_y;
    let scale_x = if dx.abs() < f64::EPSILON {
        f64::INFINITY
    } else {
        (width / 2.0) / dx.abs()
    };
    let scale_y = if dy.abs() < f64::EPSILON {
        f64::INFINITY
    } else {
        (height / 2.0) / dy.abs()
    };
    let scale = scale_x.min(scale_y);
    if scale.is_finite() {
        (dx.mul_add(scale, center_x), dy.mul_add(scale, center_y))
    } else {
        (center_x, center_y)
    }
}
