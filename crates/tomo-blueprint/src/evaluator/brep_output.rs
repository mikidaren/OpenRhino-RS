//! B-Rep-aware output, upstream style resolution and exact transforms.
use super::*;

/// Styling inherited by exact geometry from `transform.set_color` /
/// `material.pbr` nodes upstream of an output (a `BrepSolid` carries no
/// material of its own).
#[derive(Default)]
struct BrepStyle {
    color: Option<[u8; 3]>,
    pbr: Option<(f32, f32, f32)>,
}

/// Clamps one RGB channel (given as a float) into `0..=255`.
fn color_channel_from(value: f64, fallback: f64) -> u8 {
    finite_or(value, fallback).round().clamp(0.0, 255.0) as u8
}

impl<'a> Evaluator<'a> {
    // ---- B-Rep passthrough helpers ------------------------------------

    /// True when the node has a wired or parameter-supplied value for
    /// `pin_id`, i.e. the pin is not just sitting on its catalog default.
    fn pin_supplied(&self, node: &NodeInstance, pin_id: &str) -> bool {
        node.params.contains_key(pin_id)
            || self
                .incoming
                .contains_key(&(node.id.clone(), pin_id.to_string()))
    }

    /// Resolves the exact B-Rep payload of a node: an optional `brep`
    /// pin (Brep/BrepList) or, failing that, a `geometry` pin that
    /// already carries exact geometry.
    fn resolve_brep_input(&mut self, node: &NodeInstance) -> Option<Vec<BrepSolid>> {
        self.resolve_brep_source(node)
            .and_then(|value| pin_as_brep_list(&value))
    }

    /// The raw pin value that carries a node's exact geometry.
    fn resolve_brep_source(&mut self, node: &NodeInstance) -> Option<PinValue> {
        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            if pin_as_brep_list(&value).is_some() {
                return Some(value);
            }
        }
        None
    }

    /// Colour/PBR applied by `transform.set_color` / `material.pbr`
    /// nodes standing between a B-Rep and its output. Read from their
    /// parameters while walking upstream, so exact geometry keeps its
    /// styling even though `PinValue::Brep` carries no material. The
    /// style node closest to the output wins.
    fn inherited_brep_style(&self, node_id: &str, pin_id: &str) -> BrepStyle {
        let mut colors: Vec<Option<[u8; 3]>> = Vec::new();
        let mut pbrs: Vec<Option<(f32, f32, f32)>> = Vec::new();
        let mut cursor = (node_id.to_string(), pin_id.to_string());
        for _ in 0..16 {
            let Some(&wire) = self.incoming.get(&cursor) else {
                break;
            };
            if let Some(upstream) = self.nodes.get(&wire.from_node) {
                match upstream.kind.as_str() {
                    "transform.set_color" => {
                        if upstream.params.contains_key("r")
                            || upstream.params.contains_key("g")
                            || upstream.params.contains_key("b")
                        {
                            let channel = |pin: &str, fallback: f64| {
                                upstream
                                    .params
                                    .get(pin)
                                    .and_then(PinValue::as_f64)
                                    .map(|v| color_channel_from(v, fallback))
                            };
                            colors.push(Some([
                                channel("r", 220.0).unwrap_or(220),
                                channel("g", 220.0).unwrap_or(220),
                                channel("b", 225.0).unwrap_or(225),
                            ]));
                        } else {
                            colors.push(None);
                        }
                        pbrs.push(None);
                    }
                    "material.pbr" => {
                        let rgb = ["r", "g", "b"].iter().all(|pin| {
                            upstream
                                .params
                                .get(*pin)
                                .and_then(PinValue::as_f64)
                                .is_some_and(|v| v >= 0.0)
                        });
                        colors.push(rgb.then(|| {
                            [
                                color_channel_from(
                                    upstream.params["r"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                                color_channel_from(
                                    upstream.params["g"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                                color_channel_from(
                                    upstream.params["b"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                            ]
                        }));
                        if upstream.params.contains_key("opacity")
                            || upstream.params.contains_key("roughness")
                            || upstream.params.contains_key("metalness")
                        {
                            let read = |pin: &str, fallback: f64| {
                                upstream
                                    .params
                                    .get(pin)
                                    .and_then(PinValue::as_f64)
                                    .unwrap_or(fallback) as f32
                            };
                            pbrs.push(Some((
                                read("opacity", 1.0),
                                read("roughness", 0.55),
                                read("metalness", 0.0),
                            )));
                        } else {
                            pbrs.push(None);
                        }
                    }
                    _ => {}
                }
            }
            cursor = (wire.from_node.clone(), wire.from_pin.clone());
        }
        BrepStyle {
            color: colors.into_iter().flatten().next(),
            pbr: pbrs.into_iter().flatten().next(),
        }
    }

    /// Colour, layer and PBR styling shared by the viewport and the
    /// dedicated NURBS/B-Rep output node.
    fn styled_brep_meshes(
        &mut self,
        node: &NodeInstance,
        source_pin: &str,
        breps: &[BrepSolid],
        explicit_color: bool,
    ) -> Vec<TriMesh> {
        let name = self.in_string(node, "name");
        let layer = self.in_string(node, "layer");
        // Only an explicitly supplied colour overrides the inherited one;
        // missing r/g/b pins must not silently paint the solid black.
        let explicit_rgb = explicit_color.then(|| {
            (
                clamp_u8(self.in_i64(node, "r")),
                clamp_u8(self.in_i64(node, "g")),
                clamp_u8(self.in_i64(node, "b")),
            )
        });
        let style = self.inherited_brep_style(&node.id, source_pin);
        let node_pbr = if self.pin_supplied(node, "opacity")
            || self.pin_supplied(node, "roughness")
            || self.pin_supplied(node, "metalness")
        {
            Some((
                self.pbr_channel(node, "opacity", 1.0),
                self.pbr_channel(node, "roughness", 0.55),
                self.pbr_channel(node, "metalness", 0.0),
            ))
        } else {
            None
        };
        let pbr = node_pbr.or(style.pbr);
        let multiple = breps.len() > 1;

        breps
            .iter()
            .enumerate()
            .map(|(index, brep)| {
                let mut mesh = brep_tessellation(brep);
                if !name.trim().is_empty() {
                    mesh.name = if multiple && index > 0 {
                        format!("{name} {index}")
                    } else {
                        name.clone()
                    };
                } else if !brep.name.trim().is_empty() {
                    mesh.name = if multiple && index > 0 {
                        format!("{} {index}", brep.name)
                    } else {
                        brep.name.clone()
                    };
                } else if mesh.name.trim().is_empty() {
                    mesh.name = "Brep".to_string();
                }
                if !layer.trim().is_empty() {
                    mesh.layer = layer.clone();
                } else if mesh.layer.trim().is_empty() {
                    mesh.layer = "Default".to_string();
                }
                match explicit_rgb {
                    Some(rgb) if rgb != (0, 0, 0) => mesh.color = [rgb.0, rgb.1, rgb.2],
                    _ => {
                        if let Some(color) = style.color {
                            mesh.color = color;
                        }
                    }
                }
                if let Some((opacity, roughness, metalness)) = pbr {
                    mesh = mesh.with_pbr(opacity, roughness, metalness);
                }
                if mesh.id.trim().is_empty() {
                    mesh.id = format!("{}-{index}", node.id);
                }
                mesh
            })
            .collect()
    }

    /// Reads a PBR channel from the node's own params/wires, falling
    /// back to `fallback` when the pin is absent (catalog gaps aside).
    fn pbr_channel(&mut self, node: &NodeInstance, pin: &str, fallback: f32) -> f32 {
        if self.pin_supplied(node, pin) {
            finite_or(self.in_f64(node, pin), fallback as f64) as f32
        } else {
            fallback
        }
    }

    /// Executes `output.nurbs_brep`: pushes the exact solids into
    /// `nurbs_solids` and their styled tessellations into `meshes`.
    pub(super) fn execute_nurbs_brep(&mut self, node: &NodeInstance) {
        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            let Some(mut list) = pin_as_brep_list(&value) else {
                continue;
            };
            list.retain(|brep| !brep.faces.is_empty());
            if list.is_empty() {
                self.diagnose(
                    Some(&node.id),
                    "warning",
                    "output.nurbs_brep received a B-Rep with no faces.".to_string(),
                );
                return;
            }
            let explicit_color = ["r", "g", "b"]
                .iter()
                .any(|pin| self.pin_supplied(node, pin));
            let styled = self.styled_brep_meshes(node, pin, &list, explicit_color);
            self.nurbs_solids.extend(list);
            self.meshes.extend(styled);
            return;
        }
        self.diagnose(
            Some(&node.id),
            "warning",
            "output.nurbs_brep received no B-Rep input.".to_string(),
        );
    }

    /// `output.viewport` dispatch: exact B-Rep inputs are pushed as
    /// solids with tessellated meshes; mesh inputs keep the legacy path.
    pub(super) fn execute_viewport_dispatch(&mut self, node: &NodeInstance) {
        let explicit_color = ["r", "g", "b"]
            .iter()
            .any(|pin| self.pin_supplied(node, pin));

        let mut has_mesh_input = false;
        let mut pushed = false;

        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            if matches!(&value, PinValue::Geometry(_) | PinValue::GeometryList(_)) {
                has_mesh_input = true;
                continue;
            }
            let Some(list) = pin_as_brep_list(&value) else {
                continue;
            };
            let list: Vec<BrepSolid> = list
                .into_iter()
                .filter(|brep| !brep.faces.is_empty())
                .collect();
            if list.is_empty() {
                continue;
            }
            let styled = self.styled_brep_meshes(node, pin, &list, explicit_color);
            self.nurbs_solids.extend(list);
            self.meshes.extend(styled);
            pushed = true;
        }

        // Mesh inputs keep the legacy viewport path; so does a viewport
        // with nothing wired at all (it produces the legacy warning).
        // Exact B-Rep geometry is fully handled above, so the legacy
        // path would only duplicate it as an empty default mesh.
        if has_mesh_input || !pushed {
            self.execute_viewport(node);
        }
    }

    /// Transform/styling nodes given a B-Rep: instead of flattening the
    /// exact geometry to a tessellated mesh, they map the exact solid
    /// (`translate`/`rotate_z`/`scale`) or pass it straight through
    /// (`set_color`/`material.pbr` — their colour and PBR parameters are
    /// picked up by the output node from the wire's upstream chain).
    pub(super) fn compute_brep_transform_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let brep_aware = matches!(
            node.kind.as_str(),
            "transform.move"
                | "transform.translate"
                | "transform.rotate_z"
                | "transform.scale"
                | "transform.set_color"
                | "material.pbr"
        );
        if !brep_aware {
            return None;
        }
        // Remember whether the input was a single solid so the output
        // keeps the caller's exact value shape (`Brep` stays `Brep`).
        let single = matches!(self.resolve_brep_source(node), Some(PinValue::Brep(_)));
        let breps = self.resolve_brep_input(node)?;

        let transformed: Vec<BrepSolid> = match node.kind.as_str() {
            "transform.move" | "transform.translate" => {
                let offset = self.in_vec3(node, "offset");
                breps.iter().map(|b| b.translate(offset)).collect()
            }
            "transform.rotate_z" => {
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                let center = self.in_vec3(node, "center");
                breps
                    .iter()
                    .map(|b| b.rotate_axis(center, Vec3::unit_z(), angle))
                    .collect()
            }
            "transform.scale" => {
                let factor = self.in_vec3(node, "factor");
                let center = self.in_vec3(node, "center");
                breps.iter().map(|b| b.scale(factor, center)).collect()
            }
            _ => breps,
        };
        let named = self.in_string(node, "name");
        let mut transformed: Vec<BrepSolid> = transformed
            .into_iter()
            .map(|mut brep| {
                if !named.trim().is_empty() {
                    brep.name = named.clone();
                }
                brep
            })
            .collect();
        let value = if single && transformed.len() == 1 {
            PinValue::Brep(transformed.remove(0))
        } else {
            PinValue::BrepList(transformed)
        };
        Some(vec![("geometry".to_string(), value)])
    }
}
