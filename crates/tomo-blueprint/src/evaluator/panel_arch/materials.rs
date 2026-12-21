//! Materials node evaluators.
use crate::{graph::NodeInstance, types::PinValue};
use crate::evaluator::Evaluator;
use super::color_channel;
use crate::evaluator::finite_or;

/// Default palette for `transform.color_pattern` when the CSV text yields
/// no valid `r,g,b` triple.
const DEFAULT_COLOR_PALETTE: [[u8; 3]; 4] =
    [[204, 62, 52], [226, 182, 52], [46, 98, 168], [58, 138, 88]];

/// Parses a semicolon-separated list of `r,g,b` triples, skipping
/// malformed tuples. Falls back to [`DEFAULT_COLOR_PALETTE`] when no
/// valid triple survives.
fn parse_color_palette(text: &str) -> Vec<[u8; 3]> {
    let mut palette: Vec<[u8; 3]> = Vec::new();
    for tuple in text.split(';') {
        let tuple = tuple.trim();
        if tuple.is_empty() {
            continue;
        }
        let parts: Vec<&str> = tuple.split(',').collect();
        if parts.len() != 3 {
            continue;
        }
        let mut color = [0u8; 3];
        let mut ok = true;
        for (slot, part) in color.iter_mut().zip(parts.iter()) {
            match part.trim().parse::<f64>() {
                Ok(value) if value.is_finite() => *slot = color_channel(value, 0.0),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            palette.push(color);
        }
    }
    if palette.is_empty() {
        DEFAULT_COLOR_PALETTE.to_vec()
    } else {
        palette
    }
}

impl<'a> Evaluator<'a> {

    pub(super) fn compute_materials(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Color tagging -----------------------------------------
            "transform.set_color" => {
                // `in_geometry` merges a wired `GeometryList` into one
                // mesh, so list inputs are handled gracefully too.
                let mut mesh = self.in_geometry(node, "geometry");
                let r = color_channel(self.in_f64(node, "r"), 220.0);
                let g = color_channel(self.in_f64(node, "g"), 220.0);
                let b = color_channel(self.in_f64(node, "b"), 225.0);
                let name = self.in_string(node, "name");
                mesh.color = [r, g, b];
                if !name.trim().is_empty() {
                    mesh.name = name;
                }
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- Color pattern over a geometry list --------------------
            "transform.color_pattern" => {
                let mut list = match self.resolve_input(node, "list") {
                    PinValue::GeometryList(values) => values,
                    PinValue::Geometry(mesh) => vec![mesh],
                    _ => Vec::new(),
                };
                let palette = parse_color_palette(&self.in_string(node, "palette_csv"));
                let stride = self.in_i64(node, "stride").max(1) as usize;
                for (idx, mesh) in list.iter_mut().enumerate() {
                    mesh.color = palette[(idx / stride) % palette.len()];
                }
                vec![("list".to_string(), PinValue::GeometryList(list))]
            }
            // ---- PBR material tagging ----------------------------------
            "material.pbr" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let r = finite_or(self.in_f64(node, "r"), -1.0);
                let g = finite_or(self.in_f64(node, "g"), -1.0);
                let b = finite_or(self.in_f64(node, "b"), -1.0);
                if r >= 0.0 && g >= 0.0 && b >= 0.0 {
                    mesh.color = [
                        color_channel(r, 0.0),
                        color_channel(g, 0.0),
                        color_channel(b, 0.0),
                    ];
                }
                let opacity = finite_or(self.in_f64(node, "opacity"), 1.0) as f32;
                let roughness = finite_or(self.in_f64(node, "roughness"), 0.55) as f32;
                let metalness = finite_or(self.in_f64(node, "metalness"), 0.0) as f32;
                let name = self.in_string(node, "name");
                mesh = mesh.with_pbr(opacity, roughness, metalness);
                if !name.is_empty() {
                    mesh.name = name;
                }
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}
