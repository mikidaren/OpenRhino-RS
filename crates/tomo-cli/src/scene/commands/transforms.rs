//! Transforms command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_transforms(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "arraypolar" | "array_polar" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayPolar usage: ArrayPolar <count> [total_deg]".to_string());
                }
                let count = count_value as usize;
                let total_deg = parsed.num(1, &["total", "total_deg", "angle", "degrees"], 360.0)?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayPolar needs a mesh; create one first".to_string())?;
                let merged = polar_array(&source, count, Vec3::zero(), total_deg);
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "Created polar array of {count} copies over {total_deg} degrees"
                ))
            }
            "arraylinear" | "array_linear" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayLinear usage: ArrayLinear <count> dx,dy,dz".to_string());
                }
                let count = count_value as usize;
                let step = parsed
                    .vec_arg(Some(1), &["step", "offset", "delta", "by"])?
                    .ok_or_else(|| "ArrayLinear usage: ArrayLinear <count> dx,dy,dz".to_string())?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayLinear needs a mesh; create one first".to_string())?;
                let merged = linear_array(&source, count, step);
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "Created linear array of {count} copies stepping ({}, {}, {})",
                    step.x, step.y, step.z
                ))
            }
            "duplicate" | "copy" => {
                let mesh = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "Copy needs a mesh; create one first".to_string())?;
                let name = mesh.name.clone();
                self.meshes.push(mesh);
                Ok(format!("Duplicated last mesh '{name}'"))
            }
            "move" | "translate" => {
                let delta = parse_move_delta(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.translate(delta);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let moved = solid.translate(delta);
                        *solid = moved;
                    }
                    self.map_last_subd_if_display_is_last(|p| p + delta);
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.translate(delta);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let moved = nurbs.translate(delta);
                        *nurbs = moved;
                    }
                } else {
                    return Err("Move: nothing to move (document is empty)".to_string());
                }
                Ok(format!(
                    "Moved by ({}, {}, {})",
                    delta.x, delta.y, delta.z
                ))
            }
            "rotate" | "rot" | "rotate3d" => {
                let (axis, degrees, center) = parse_rotate(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        rotate_mesh(mesh, axis, degrees, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let rotated = solid.rotate_axis(center, axis, degrees);
                        *solid = rotated;
                    }
                    let radians = degrees.to_radians();
                    self.map_last_subd_if_display_is_last(|p| {
                        (p - center).rotate_axis(axis, radians) + center
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = rotate_curve(curve, axis, degrees, center);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let rotated = nurbs.rotate_axis(center, axis, degrees);
                        *nurbs = rotated;
                    }
                } else {
                    return Err("Rotate: nothing to rotate (document is empty)".to_string());
                }
                Ok(format!("Rotated {degrees} degrees"))
            }
            "scale" => {
                let (factor, center) = parse_scale(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.scale(factor, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let scaled = solid.scale(factor, center);
                        *solid = scaled;
                    }
                    self.map_last_subd_if_display_is_last(|p| {
                        let d = p - center;
                        center + Vec3::new(d.x * factor.x, d.y * factor.y, d.z * factor.z)
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.scale(factor, center);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let scaled = nurbs.scale(factor, center);
                        *nurbs = scaled;
                    }
                } else {
                    return Err("Scale: nothing to scale (document is empty)".to_string());
                }
                Ok(format!(
                    "Scaled by ({}, {}, {})",
                    factor.x, factor.y, factor.z
                ))
            }
            "mirror" | "flip" => {
                let (origin, normal) = parse_mirror(&parsed)?;
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        let source = mesh.clone();
                        *mesh = mirror_mesh(&source, origin, normal);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let mirrored = mirror_brep_solid(solid, origin, normal);
                        *solid = mirrored;
                    }
                    self.map_last_subd_if_display_is_last(|p| mirror_point(p, origin, normal));
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = mirror_curve(curve, origin, normal);
                    if let Some(nurbs) = self.nurbs_curves.last_mut() {
                        let mirrored = mirror_nurbs_curve(nurbs, origin, normal);
                        *nurbs = mirrored;
                    }
                } else {
                    return Err("Mirror: nothing to mirror (document is empty)".to_string());
                }
                Ok("Mirrored last object".to_string())
            }
            "maelstrom" => {
                // `Maelstrom [angle_deg] [radius] [center]` twists the last mesh.
                let angle = parsed.num(0, &["angle", "angle_deg", "degrees"], 90.0)?;
                let radius = parsed.num(1, &["radius", "r"], 2.0)?;
                let center = parsed.center(2)?;
                if !angle.is_finite() || !radius.is_finite() || radius < 0.0 {
                    return Err("Maelstrom usage: Maelstrom [angle_deg] [radius] [center x,y,z]".to_string());
                }
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "Maelstrom needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let name = mesh.name.clone();
                let source = mesh.clone();
                let result = maelstrom_mesh(&source, center, angle, radius);
                let tris = result.triangle_count();
                *mesh = result;
                mesh.name = name.clone();
                Ok(format!("Maelstrom twisted '{name}' by {angle} deg radius={radius} ({tris} triangles)"))
            }
            "scale1d" | "scale_1d" => {
                let mut axis = Vec3::unit_x();
                if let Some(value) = parsed.kv.get("axis") {
                    axis = axis_from_word(value).ok_or_else(|| {
                        format!("Scale1D axis must be x/y/z, got '{value}'")
                    })?;
                }
                let mut factor: Option<f64> = None;
                if let Some(value) = parsed
                    .kv
                    .get("factor")
                    .or_else(|| parsed.kv.get("scale"))
                {
                    factor = Some(parse_f64(value, "Scale1D factor")?);
                }
                for token in &parsed.pos {
                    if let Some(found) = axis_from_word(token) {
                        axis = found;
                    } else if factor.is_none() {
                        if let Ok(value) = token.parse::<f64>() {
                            factor = Some(value);
                        }
                    }
                }
                let factor = factor.unwrap_or(2.0);
                let center = parsed.center(usize::MAX)?;
                let factor_vec = if axis == Vec3::unit_y() {
                    Vec3::new(1.0, factor, 1.0)
                } else if axis == Vec3::unit_z() {
                    Vec3::new(1.0, 1.0, factor)
                } else {
                    Vec3::new(factor, 1.0, 1.0)
                };
                if !self.meshes.is_empty() {
                    if let Some(mesh) = self.meshes.last_mut() {
                        mesh.scale(factor_vec, center);
                    }
                    if let Some(solid) = self.nurbs_solids.last_mut() {
                        let scaled = solid.scale(factor_vec, center);
                        *solid = scaled;
                    }
                    self.map_last_subd_if_display_is_last(|pt| {
                        let d = pt - center;
                        center
                            + Vec3::new(
                                d.x * factor_vec.x,
                                d.y * factor_vec.y,
                                d.z * factor_vec.z,
                            )
                    });
                } else if let Some(curve) = self.curves.last_mut() {
                    *curve = curve.scale(factor_vec, center);
                } else {
                    return Err("Scale1D: nothing to scale (document is empty)".to_string());
                }
                Ok(format!(
                    "Scale1D: scaled last object by ({}, {}, {}) about ({}, {}, {})",
                    factor_vec.x, factor_vec.y, factor_vec.z, center.x, center.y, center.z
                ))
            }
            "arraycrv" | "array_crv" | "arraycurve" | "array_curve" => {
                let count_value = parsed.num(0, &["count", "n"], f64::NAN)?;
                if !count_value.is_finite() || count_value < 1.0 {
                    return Err("ArrayCrv usage: ArrayCrv <count> (along the last curve)".to_string());
                }
                let count = count_value as usize;
                let mut points = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| {
                        "ArrayCrv needs a curve; create one with Line/Circle/Rectangle first"
                            .to_string()
                    })?
                    .points;
                let curve_closed = self.curves.last().map(|c| c.closed).unwrap_or(false);
                if curve_closed && points.len() > 1 {
                    let first = points[0];
                    let last = points[points.len() - 1];
                    if (first - last).x.abs() < 1e-9
                        && (first - last).y.abs() < 1e-9
                        && (first - last).z.abs() < 1e-9
                    {
                        points.pop();
                    }
                }
                if points.len() < 2 {
                    return Err("ArrayCrv: last curve has fewer than two points".to_string());
                }
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .ok_or_else(|| "ArrayCrv needs a mesh; create one first".to_string())?;
                let mut segment_lengths = Vec::with_capacity(points.len() - 1);
                let mut total_length = 0.0f64;
                for pair in points.windows(2) {
                    let d = pair[1] - pair[0];
                    let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
                    segment_lengths.push(len);
                    total_length += len;
                }
                let start_point = points[0];
                let point_at = |dist: f64| -> Vec3 {
                    let mut remaining = dist;
                    for (i, len) in segment_lengths.iter().enumerate() {
                        if remaining <= *len || i + 1 == segment_lengths.len() {
                            let t = if *len > 0.0 {
                                (remaining / len).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            return points[i] + (points[i + 1] - points[i]) * t;
                        }
                        remaining -= len;
                    }
                    *points.last().unwrap()
                };
                let mut merged = source.clone();
                for index in 1..count {
                    let t = if count == 1 {
                        0.0
                    } else {
                        index as f64 / (count - 1) as f64
                    };
                    let offset = point_at(total_length * t) - start_point;
                    let base = merged.positions.len() as u32;
                    for pos in &source.positions {
                        merged.positions.push([
                            pos[0] + offset.x as f32,
                            pos[1] + offset.y as f32,
                            pos[2] + offset.z as f32,
                        ]);
                    }
                    merged.normals.extend(source.normals.iter().copied());
                    if source.edges.is_empty() {
                        // No wireframe edges to translate.
                    } else {
                        for e in &source.edges {
                            merged.edges.push([
                                e[0] + offset.x as f32,
                                e[1] + offset.y as f32,
                                e[2] + offset.z as f32,
                            ]);
                        }
                    }
                    merged.indices.extend(source.indices.iter().map(|i| i + base));
                }
                if let Some(last) = self.meshes.last_mut() {
                    *last = merged;
                }
                Ok(format!(
                    "ArrayCrv: created {count} copies along last curve (length {total_length})"
                ))
            }
            "setpt" | "set_pt" => {
                let mut vecs: Vec<Vec3> = Vec::new();
                for token in &parsed.pos {
                    if token.contains(',')
                        || token.starts_with('[')
                        || token.starts_with('(')
                    {
                        vecs.push(parse_vec3(token, "SetPt point")?);
                    }
                }
                if vecs.is_empty() {
                    if let (Some(x), Some(y), Some(z)) = (
                        parsed.kv.get("x"),
                        parsed.kv.get("y"),
                        parsed.kv.get("z"),
                    ) {
                        vecs.push(Vec3::new(
                            parse_f64(x, "SetPt x")?,
                            parse_f64(y, "SetPt y")?,
                            parse_f64(z, "SetPt z")?,
                        ));
                    }
                }
                if vecs.is_empty() {
                    return Err("SetPt usage: SetPt x,y,z [x,y,z ...]".to_string());
                }
                if !self.curves.is_empty() {
                    let curve = self.curves.last_mut().unwrap();
                    let count = curve.points.len();
                    for (i, point) in curve.points.iter_mut().enumerate() {
                        *point = vecs[i.min(vecs.len() - 1)];
                    }
                    Ok(format!(
                        "SetPt: set {count} curve point(s) from {} supplied point(s)",
                        vecs.len()
                    ))
                } else if let Some(mesh) = self.meshes.last_mut() {
                    let count = mesh.positions.len();
                    for (i, pos) in mesh.positions.iter_mut().enumerate() {
                        let v = vecs[if vecs.len() == 1 {
                            0
                        } else {
                            i % vecs.len()
                        }];
                        *pos = [v.x as f32, v.y as f32, v.z as f32];
                    }
                    Ok(format!(
                        "SetPt: set {count} mesh vertex(es) from {} supplied point(s)",
                        vecs.len()
                    ))
                } else {
                    Err("SetPt: nothing to set (document is empty)".to_string())
                }
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
