//! Rhino text command parsing and execution for `SceneDoc`.

use std::collections::HashMap;

use openrhino_geom::{
    beam_between, csg_difference, csg_intersection, csg_union, extract_coplanar_face_region,
    extrude_curve, inset_face_region, linear_array, make_box, make_cone, make_cylinder,
    make_plane_surface, make_sphere, make_torus, mirror_mesh, pipe_curve, polar_array,
    push_pull_face_region, split_mesh_by_plane, sweep_rect_along_curve, Curve, Plane, TriMesh,
    Vec3,
};
use openrhino_nurbs::{BrepFace, BrepSolid, ControlPoint, NurbsCurve, NurbsSurface};
use openrhino_subd::{
    crease_edges, delete_face, remove_all_creases, scale_face, subdivide_cage, SubDMesh,
};
use serde_json::{json, Value};

use super::{CliResult, SceneDoc};

impl SceneDoc {
    /// Apply one command string. Several commands may be chained with `;`
    /// (or newlines); each is applied in order and the returned JSON is the
    /// final document summary plus `command` and `message` fields.
    pub fn apply_command(&mut self, command: &str) -> CliResult<Value> {
        let parts: Vec<&str> = command
            .split([';', '\n'])
            .map(str::trim)
            .filter(|p| !p.is_empty() && !p.starts_with('#') && !p.starts_with("//"))
            .collect();
        if parts.is_empty() {
            return Err("empty command".to_string());
        }
        let mut message = String::new();
        for part in &parts {
            message = self.apply_one(part)?;
        }
        let mut value = self.summary();
        if let Value::Object(map) = &mut value {
            map.insert("command".to_string(), json!(command));
            map.insert("message".to_string(), json!(message));
        }
        Ok(value)
    }

    /// Apply a script text: empty lines and `#`/`//` comments (whole-line
    /// or trailing) are dropped and the remaining commands are chained.
    pub fn apply_script(&mut self, script: &str) -> CliResult<Value> {
        let cleaned = clean_script(script);
        if cleaned.trim().is_empty() {
            return Err("empty script: no commands found".to_string());
        }
        self.apply_command(&cleaned)
    }

    /// Store a SubD cage and push its display mesh: smooth
    /// (2 subdivision levels) in smooth mode, the flat cage in box mode.
    fn push_subd_mesh(&mut self, mesh: SubDMesh) {
        let display = if self.subd_smooth {
            mesh.to_smooth_trimesh(2)
        } else {
            mesh.to_box_trimesh()
        };
        self.subd_meshes.push(mesh);
        self.meshes.push(display);
    }

    /// Rebuild the display mesh of the last SubD cage in place (found by
    /// its `"<name> Smooth"` / `"<name> Box"` display name), pushing a
    /// new mesh when none exists yet.
    fn refresh_last_subd_display(&mut self) {
        let (display, smooth_name, box_name) = {
            let Some(subd) = self.subd_meshes.last() else {
                return;
            };
            let display = if self.subd_smooth {
                subd.to_smooth_trimesh(2)
            } else {
                subd.to_box_trimesh()
            };
            (
                display,
                format!("{} Smooth", subd.name),
                format!("{} Box", subd.name),
            )
        };
        if let Some(index) = self
            .meshes
            .iter()
            .rposition(|m| m.name == smooth_name || m.name == box_name)
        {
            self.meshes[index] = display;
        } else {
            self.meshes.push(display);
        }
    }

    /// Apply `transform` to the last SubD cage, but only when the last
    /// display mesh is that cage's mesh (so parcel transforms of an
    /// unrelated mesh never move a stale cage).
    fn map_last_subd_if_display_is_last(&mut self, transform: impl Fn(Vec3) -> Vec3) {
        let is_last_display = {
            let Some(subd) = self.subd_meshes.last() else {
                return;
            };
            let smooth_name = format!("{} Smooth", subd.name);
            let box_name = format!("{} Box", subd.name);
            self.meshes
                .last()
                .map(|m| m.name == smooth_name || m.name == box_name)
                .unwrap_or(false)
        };
        if !is_last_display {
            return;
        }
        if let Some(subd) = self.subd_meshes.last_mut() {
            for vertex in subd.vertices.iter_mut() {
                *vertex = transform(*vertex);
            }
        }
    }

    /// Shared `BooleanUnion`/`BooleanDifference`/`BooleanIntersection`
    /// driver: resolve the two operand meshes, run `op`, drop both
    /// inputs and push the result (now the last mesh, i.e. the target
    /// of following commands) carrying `mesh_a`'s material.
    fn apply_boolean(
        &mut self,
        parsed: &Parsed,
        label: &str,
        suffix: &str,
        op: fn(&TriMesh, &TriMesh) -> TriMesh,
    ) -> CliResult<String> {
        let (index_a, index_b) = resolve_csg_pair(&self.meshes, parsed, label)?;
        let mesh_a = self.meshes[index_a].clone();
        let mesh_b = self.meshes[index_b].clone();
        let name_a = mesh_a.name.clone();
        let name_b = mesh_b.name.clone();
        let mut result = op(&mesh_a, &mesh_b);
        // `csg_*` already preserves `a`'s metadata; restate it so the
        // material survives any operand-specific shortcut in `geom`.
        result.id = mesh_a.id.clone();
        result.layer = mesh_a.layer.clone();
        result.color = mesh_a.color;
        result.opacity = mesh_a.opacity;
        result.roughness = mesh_a.roughness;
        result.metalness = mesh_a.metalness;
        result.name = if name_a.trim().is_empty() {
            label.to_string()
        } else {
            format!("{name_a}_{suffix}")
        };
        let result_name = result.name.clone();
        let (high, low) = if index_a > index_b {
            (index_a, index_b)
        } else {
            (index_b, index_a)
        };
        self.meshes.remove(high);
        self.meshes.remove(low);
        self.meshes.push(result);
        Ok(format!(
            "{label}: '{name_a}' and '{name_b}' replaced by '{result_name}'"
        ))
    }

    fn apply_one(&mut self, raw: &str) -> CliResult<String> {
        let parsed = parse_command(raw)?;
        match parsed.verb.as_str() {
            "box" => {
                let w = parsed.num(0, &["width", "w"], 10.0)?;
                let d = parsed.num(1, &["depth", "d"], 10.0)?;
                let h = parsed.num(2, &["height", "h"], 10.0)?;
                let center = parsed.center(3)?;
                require_positive("Box width", w)?;
                require_positive("Box depth", d)?;
                require_positive("Box height", h)?;
                self.meshes.push(make_box(w, d, h, center));
                self.nurbs_solids
                    .push(BrepSolid::box_solid(center, w, d, h));
                Ok(format!("Created Box {w} x {d} x {h}"))
            }
            "cylinder" | "cyl" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 32);
                let base = parsed.center(3)?;
                require_positive("Cylinder radius", radius)?;
                require_positive("Cylinder height", height)?;
                self.meshes.push(make_cylinder(radius, height, segments, base));
                self.nurbs_solids
                    .push(BrepSolid::cylinder(base, radius, height));
                Ok(format!("Created Cylinder r={radius} h={height}"))
            }
            "sphere" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let segments = parsed.segments(1, &["segments", "segment_count"], 24);
                let center = parsed.center(2)?;
                require_positive("Sphere radius", radius)?;
                let v_segments = (segments / 2).max(3);
                self.meshes.push(make_sphere(radius, segments, v_segments, center));
                self.nurbs_solids.push(BrepSolid::sphere(center, radius));
                Ok(format!("Created Sphere r={radius}"))
            }
            "cone" => {
                let radius = parsed.num(0, &["radius", "r"], 4.0)?;
                let height = parsed.num(1, &["height", "h"], 10.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 24);
                let base = parsed.center(3)?;
                require_positive("Cone radius", radius)?;
                require_positive("Cone height", height)?;
                self.meshes.push(make_cone(radius, height, segments, base));
                self.nurbs_solids.push(BrepSolid::cone(base, radius, height));
                Ok(format!("Created Cone r={radius} h={height}"))
            }
            "torus" => {
                let major = parsed.num(0, &["major_radius", "major", "r"], 6.0)?;
                let minor = parsed.num(1, &["minor_radius", "minor", "tube_radius"], 1.8)?;
                let u_segments = parsed.segments(2, &["u_segments", "segments"], 28);
                let v_segments = parsed.segments(3, &["v_segments"], 16);
                let center = parsed.center(4)?;
                require_positive("Torus major radius", major)?;
                require_positive("Torus minor radius", minor)?;
                self.meshes
                    .push(make_torus(major, minor, u_segments, v_segments, center));
                self.nurbs_solids
                    .push(BrepSolid::torus(center, major, minor));
                Ok(format!("Created Torus R={major} r={minor}"))
            }
            "plane" => {
                let width = parsed.num(0, &["width", "w"], 20.0)?;
                let depth = parsed.num(1, &["depth", "d"], 20.0)?;
                let center = parsed.center(2)?;
                require_positive("Plane width", width)?;
                require_positive("Plane depth", depth)?;
                self.meshes.push(make_plane_surface(width, depth, center));
                self.nurbs_solids.push(BrepSolid::from_surface(
                    NurbsSurface::plane(
                        Plane::from_origin_normal(center, Vec3::unit_z()),
                        width,
                        depth,
                    ),
                    "Plane",
                ));
                Ok(format!("Created Plane {width} x {depth}"))
            }
            "rectangle" | "rect" => {
                let width = parsed.num(0, &["width", "w"], 10.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let center = parsed.center(2)?;
                require_positive("Rectangle width", width)?;
                require_positive("Rectangle depth", depth)?;
                let curve = Curve::rectangle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    width,
                    depth,
                );
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::rectangle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    width,
                    depth,
                ));
                Ok(format!("Created Rectangle {width} x {depth}"))
            }
            "circle" => {
                // Forms: `Circle <radius> [<center>]` and
                // `Circle <cx,cy,cz> <radius>`.
                let first_is_vec = parsed
                    .pos
                    .first()
                    .map(|t| t.contains(','))
                    .unwrap_or(false);
                let (radius, center, seg_index) = if first_is_vec {
                    let center = parsed.vec_at(0, "Circle center")?;
                    let radius = parsed.num(1, &["radius", "r"], 5.0)?;
                    (radius, center, 2usize)
                } else {
                    let radius = parsed.num(0, &["radius", "r"], 5.0)?;
                    (radius, parsed.center(1)?, 2usize)
                };
                require_positive("Circle radius", radius)?;
                let segments = parsed.segments(seg_index, &["segments", "segment_count"], 32);
                let curve = Curve::circle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    radius,
                    segments,
                );
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::circle(
                    Plane::from_origin_normal(center, Vec3::unit_z()),
                    radius,
                ));
                Ok(format!("Created Circle r={radius}"))
            }
            "line" => {
                let (start, end) = parse_line(&parsed)?;
                self.curves.push(Curve::line(start, end));
                self.nurbs_curves.push(NurbsCurve::line(start, end));
                Ok("Created Line".to_string())
            }
            "extrudecrv" | "extrudecurve" | "extrude_crv" | "extrude" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "ExtrudeCrv needs a curve; create one with Line/Circle/Rectangle first".to_string())?;
                let direction = parse_extrude_direction(&parsed)?;
                let cap = parse_cap(&parsed);
                let mesh = extrude_curve(&curve, direction, cap);
                self.meshes.push(mesh);
                Ok(format!(
                    "Extruded last curve along ({}, {}, {})",
                    direction.x, direction.y, direction.z
                ))
            }
            "pipe" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "Pipe needs a curve; create one with Line/Circle/Rectangle first".to_string())?;
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                let segments = parsed.segments(1, &["segments", "segment_count"], 12);
                require_positive("Pipe radius", radius)?;
                let mesh = pipe_curve(&curve, radius, segments, true);
                self.meshes.push(mesh);
                Ok(format!("Created Pipe r={radius} along last curve"))
            }
            "beam" => {
                let (start, end) = parse_line(&parsed)?;
                let width = parsed.num(2, &["width", "w"], 1.0)?;
                let depth = parsed.num(3, &["depth", "d"], 1.0)?;
                let end_width = parsed.num(4, &["end_width", "ew"], 0.0)?;
                let end_depth = parsed.num(5, &["end_depth", "ed"], 0.0)?;
                let mesh = beam_between(start, end, width, depth, end_width, end_depth)
                    .map_err(|e| e.to_string())?;
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Beam ({}, {}, {}) to ({}, {}, {}) {} x {}",
                    start.x, start.y, start.z, end.x, end.y, end.z, width, depth
                ))
            }
            "arcplane" | "arc_plane" => {
                let origin = parsed
                    .vec_arg(Some(0), &["origin", "at", "center", "o"])?
                    .ok_or_else(|| {
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string()
                    })?;
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis"])?
                    .ok_or_else(|| {
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string()
                    })?;
                let radius = parsed.num(2, &["radius", "r"], f64::NAN)?;
                if !radius.is_finite() {
                    return Err(
                        "ArcPlane usage: ArcPlane ox,oy,oz nx,ny,nz r start_deg end_deg [segments]"
                            .to_string(),
                    );
                }
                let start_deg = parsed.num(3, &["start", "start_deg", "from"], 0.0)?;
                let end_deg = parsed.num(4, &["end", "end_deg", "to"], 90.0)?;
                let segments = parsed.segments(5, &["segments", "segment_count"], 32);
                let curve = Curve::arc_on_plane(
                    Plane::from_origin_normal(origin, normal),
                    radius,
                    start_deg,
                    end_deg,
                    segments,
                )
                .map_err(|e| e.to_string())?;
                self.curves.push(curve);
                self.nurbs_curves.push(NurbsCurve::arc(
                    Plane::from_origin_normal(origin, normal),
                    radius,
                    start_deg,
                    end_deg,
                ));
                Ok(format!(
                    "Created ArcPlane r={radius} from {start_deg} to {end_deg} degrees"
                ))
            }
            "sweeprect" | "sweep_rect" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "SweepRect needs a curve; create one with Line/ArcPlane/Circle first".to_string())?;
                let width = parsed.num(0, &["width", "w"], 1.0)?;
                let depth = parsed.num(1, &["depth", "d"], 1.0)?;
                let up = parsed
                    .vec_arg(Some(2), &["up", "up_hint", "hint", "direction"])?
                    .unwrap_or(Vec3::unit_z());
                let mesh = sweep_rect_along_curve(&curve, width, depth, up)
                    .map_err(|e| e.to_string())?;
                self.meshes.push(mesh);
                Ok(format!("Swept {width} x {depth} rectangle along last curve"))
            }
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
            "rotate" | "rot" => {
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
            "pushpull" | "push_pull" => {
                let tri = parsed.tri_index(0)?;
                let distance = parsed.num(1, &["distance", "dist", "d"], f64::NAN)?;
                if !distance.is_finite() {
                    return Err(
                        "PushPull usage: PushPull <tri_idx> <dist> [extrude|extend]".to_string(),
                    );
                }
                let extrude = !parsed.has_token(&["extend"]);
                let mesh = self
                    .meshes
                    .iter_mut()
                    .rev()
                    .find(|m| tri < m.triangle_count())
                    .ok_or_else(|| {
                        format!("PushPull: triangle index {tri} out of range (no mesh has it)")
                    })?;
                let region = extract_coplanar_face_region(mesh, tri, 5.0)
                    .ok_or_else(|| format!("PushPull: triangle {tri} is degenerate"))?;
                let result =
                    push_pull_face_region(mesh, &region.triangle_indices, distance, extrude);
                *mesh = result;
                Ok(format!(
                    "PushPull triangle {tri} by {distance} ({})",
                    if extrude { "extrude" } else { "extend" }
                ))
            }
            "inset" => {
                let (tri, ratio_raw) = if parsed.kv.contains_key("tri")
                    || parsed.kv.contains_key("triangle")
                    || parsed.kv.contains_key("index")
                {
                    let tri = parsed.tri_index(0)?;
                    let ratio = parsed.num(1, &["ratio", "amount", "inset"], f64::NAN)?;
                    (tri, ratio)
                } else if parsed.pos.len() >= 2 {
                    (parsed.tri_index(0)?, parsed.num(1, &["ratio"], f64::NAN)?)
                } else if parsed.pos.len() == 1 {
                    // `Inset <ratio>` applies to the first face of the last mesh.
                    (0usize, parsed.num(0, &["ratio"], f64::NAN)?)
                } else {
                    return Err("Inset usage: Inset <tri_idx> <ratio>".to_string());
                };
                if !ratio_raw.is_finite() {
                    return Err("Inset usage: Inset <tri_idx> <ratio>".to_string());
                }
                let ratio = if ratio_raw > 1.0 {
                    ratio_raw / 100.0
                } else {
                    ratio_raw
                };
                let mesh = self
                    .meshes
                    .iter_mut()
                    .rev()
                    .find(|m| tri < m.triangle_count())
                    .ok_or_else(|| {
                        format!("Inset: triangle index {tri} out of range (no mesh has it)")
                    })?;
                let region = extract_coplanar_face_region(mesh, tri, 5.0)
                    .ok_or_else(|| format!("Inset: triangle {tri} is degenerate"))?;
                let result = inset_face_region(mesh, &region.triangle_indices, ratio);
                *mesh = result;
                Ok(format!("Inset triangle {tri} by {ratio}"))
            }
            "subdbox" | "subd_box" => {
                let w = parsed.num(0, &["width", "w"], 2.0)?;
                let d = parsed.num(1, &["depth", "d"], 2.0)?;
                let h = parsed.num(2, &["height", "h"], 2.0)?;
                require_positive("SubDBox width", w)?;
                require_positive("SubDBox depth", d)?;
                require_positive("SubDBox height", h)?;
                let sx = subd_seg(&parsed, 3, &["sx", "seg_x", "segments_x"], 1)?;
                let sy = subd_seg(&parsed, 4, &["sy", "seg_y", "segments_y"], 1)?;
                let sz = subd_seg(&parsed, 5, &["sz", "seg_z", "segments_z"], 1)?;
                let mesh = SubDMesh::subd_box(Vec3::zero(), w, d, h, sx, sy, sz);
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDBox {w} x {d} x {h} ({sx} x {sy} x {sz})"))
            }
            "subdsphere" | "subd_sphere" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                require_positive("SubDSphere radius", radius)?;
                self.push_subd_mesh(SubDMesh::subd_sphere(Vec3::zero(), radius));
                Ok(format!("Created SubDSphere r={radius}"))
            }
            "subdcylinder" | "subd_cylinder" | "subdcyl" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                require_positive("SubDCylinder radius", radius)?;
                require_positive("SubDCylinder height", height)?;
                let sides = subd_seg(&parsed, 2, &["sides", "segments", "segment_count"], 12)?;
                let height_segs = subd_seg(&parsed, 3, &["height_segs", "z_segs"], 1)?;
                self.push_subd_mesh(SubDMesh::subd_cylinder(
                    Vec3::zero(),
                    radius,
                    height,
                    sides,
                    height_segs,
                ));
                Ok(format!("Created SubDCylinder r={radius} h={height} sides={sides}"))
            }
            "subdtorus" | "subd_torus" => {
                let major = parsed.num(0, &["major_radius", "major", "r"], 3.0)?;
                let minor = parsed.num(1, &["minor_radius", "minor", "tube_radius"], 1.0)?;
                require_positive("SubDTorus major radius", major)?;
                require_positive("SubDTorus minor radius", minor)?;
                let u_segs = subd_seg(&parsed, 2, &["u", "u_segs", "segments"], 12)?;
                let v_segs = subd_seg(&parsed, 3, &["v", "v_segs"], 8)?;
                self.push_subd_mesh(SubDMesh::subd_torus(
                    Vec3::zero(),
                    major,
                    minor,
                    u_segs,
                    v_segs,
                ));
                Ok(format!("Created SubDTorus R={major} r={minor}"))
            }
            "subdplane" | "subd_plane" => {
                let width = parsed.num(0, &["width", "w"], 4.0)?;
                let depth = parsed.num(1, &["depth", "d"], 4.0)?;
                require_positive("SubDPlane width", width)?;
                require_positive("SubDPlane depth", depth)?;
                let sx = subd_seg(&parsed, 2, &["sx", "seg_x", "segments_x"], 1)?;
                let sy = subd_seg(&parsed, 3, &["sy", "seg_y", "segments_y"], 1)?;
                self.push_subd_mesh(SubDMesh::subd_plane(Vec3::zero(), width, depth, sx, sy));
                Ok(format!("Created SubDPlane {width} x {depth} ({sx} x {sy})"))
            }
            "subdsubdivide" | "subd_subdivide" => {
                let levels_value = parsed.num(0, &["levels", "level"], 1.0)?;
                if !levels_value.is_finite() || levels_value < 0.0 {
                    return Err("SubDSubdivide usage: SubDSubdivide [levels]".to_string());
                }
                // `subdivide_cage` clamps levels to 1..=3 and permanently
                // refines the control cage (not just the display mesh).
                let levels = levels_value as usize;
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDSubdivide needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let subdivided = subdivide_cage(&current, levels);
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = subdivided;
                }
                self.refresh_last_subd_display();
                Ok(format!("Subdivided last SubD mesh {levels} level(s)"))
            }
            "subdextrude" | "subd_extrude" => {
                let face = parsed.tri_index(0)?;
                let distance = parsed.num(1, &["distance", "dist", "d"], f64::NAN)?;
                if !distance.is_finite() {
                    return Err("SubDExtrude usage: SubDExtrude <face_idx> <dist>".to_string());
                }
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDExtrude needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let result = current
                    .extrude_faces(&[face], distance)
                    .map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SubDExtruded face {face} of last SubD mesh by {distance}"))
            }
            "subdinset" | "subd_inset" => {
                let face = parsed.tri_index(0)?;
                let ratio_raw = parsed.num(1, &["ratio", "amount", "inset"], f64::NAN)?;
                if !ratio_raw.is_finite() {
                    return Err("SubDInset usage: SubDInset <face_idx> <ratio>".to_string());
                }
                let ratio = if ratio_raw > 1.0 {
                    ratio_raw / 100.0
                } else {
                    ratio_raw
                };
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDInset needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let result = current
                    .inset_faces(&[face], ratio)
                    .map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SubDInset face {face} of last SubD mesh by {ratio}"))
            }
            "subdcrease" | "subd_crease" | "crease" => {
                // Forms: `SubDCrease [weight]` (every edge of face 0, or
                // of `face=<idx>`, default weight 2.0), `SubDCrease
                // <a>,<b> [weight]`, and the legacy `SubDCrease <v0> <v1>
                // [sharpness]` / `v0=<a> v1=<b> [weight]` single-edge forms.
                const USAGE: &str = "SubDCrease usage: SubDCrease [weight] | SubDCrease <v0> <v1> [sharpness] | SubDCrease face=<idx> [weight]";
                let kv_weight = kv_num(&parsed, &["weight", "sharpness", "sharp"])?;
                let v0_kv = kv_num(&parsed, &["v0", "a"])?;
                let v1_kv = kv_num(&parsed, &["v1", "b"])?;
                let mut edges: Vec<(usize, usize)> = Vec::new();
                let mut face_edges: Option<usize> = None;
                let weight: f64;
                if v0_kv.is_some() || v1_kv.is_some() {
                    let (a, b) = match (v0_kv, v1_kv) {
                        (Some(a), Some(b)) => (a, b),
                        _ => return Err(USAGE.to_string()),
                    };
                    edges.push((subd_index(a, "SubDCrease v0")?, subd_index(b, "SubDCrease v1")?));
                    weight = match (kv_weight, parsed.pos.first()) {
                        (Some(w), _) => w,
                        (None, Some(token)) if !token.contains(',') => {
                            parse_f64(token, "SubDCrease weight")?
                        }
                        (None, _) => 1.0,
                    };
                    if parsed.pos.len() > 1 {
                        return Err(USAGE.to_string());
                    }
                } else if parsed.pos.len() >= 2 && !parsed.pos[0].contains(',') {
                    if parsed.pos.len() > 3 {
                        return Err(USAGE.to_string());
                    }
                    let a = parse_f64(&parsed.pos[0], "SubDCrease v0")?;
                    let b = parse_f64(&parsed.pos[1], "SubDCrease v1")?;
                    edges.push((subd_index(a, "SubDCrease v0")?, subd_index(b, "SubDCrease v1")?));
                    weight = match (kv_weight, parsed.pos.get(2)) {
                        (Some(w), _) => w,
                        (None, Some(token)) => parse_f64(token, "SubDCrease weight")?,
                        (None, None) => 1.0,
                    };
                } else {
                    // No explicit edge indices: all edges of the chosen face.
                    let face_value = kv_num(&parsed, &["face", "face_idx"])?;
                    face_edges = Some(match face_value {
                        Some(v) => subd_index(v, "SubDCrease face")?,
                        None => 0,
                    });
                    if let Some(first) = parsed.pos.first() {
                        if first.contains(',') {
                            if parsed.pos.len() > 2 {
                                return Err(USAGE.to_string());
                            }
                            edges.push(parse_vertex_pair(first, USAGE)?);
                            face_edges = None;
                            weight = match (kv_weight, parsed.pos.get(1)) {
                                (Some(w), _) => w,
                                (None, Some(token)) => parse_f64(token, "SubDCrease weight")?,
                                (None, None) => 2.0,
                            };
                        } else {
                            if parsed.pos.len() > 1 {
                                return Err(USAGE.to_string());
                            }
                            weight = match kv_weight {
                                Some(w) => w,
                                None => parse_f64(first, "SubDCrease weight")?,
                            };
                        }
                    } else {
                        weight = kv_weight.unwrap_or(2.0);
                    }
                }
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDCrease needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    if let Some(face_idx) = face_edges {
                        let face = subd.faces.get(face_idx).cloned().ok_or_else(|| {
                            format!("SubDCrease: invalid face index {face_idx}")
                        })?;
                        if face.len() < 2 {
                            return Err(format!("SubDCrease: degenerate face {face_idx}"));
                        }
                        for i in 0..face.len() {
                            edges.push((face[i], face[(i + 1) % face.len()]));
                        }
                    }
                    crease_edges(subd, &edges, weight);
                }
                let edge_count = edges.len();
                self.refresh_last_subd_display();
                Ok(format!(
                    "SubDCreased {edge_count} edge(s) of last SubD mesh with weight {weight}"
                ))
            }
            "subdremovecrease" | "subd_remove_crease" | "removecrease" | "remove_crease" => {
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDRemoveCrease needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    remove_all_creases(subd);
                }
                self.refresh_last_subd_display();
                Ok("Removed all creases from last SubD mesh".to_string())
            }
            "subdscaleface" | "subd_scale_face" | "scaleface" | "scale_face" => {
                let face = subd_face_arg(&parsed)?;
                let kv_factor = kv_num(&parsed, &["factor", "scale", "f"])?;
                let factor = if let Some(f) = kv_factor {
                    f
                } else if parsed.pos.len() == 1
                    && kv_num(&parsed, &["face", "face_idx", "tri", "triangle", "index"])?
                        .is_some()
                {
                    // `SubDScaleFace <factor> face=<idx>`.
                    parse_f64(&parsed.pos[0], "SubDScaleFace factor")?
                } else {
                    parsed.num(1, &["factor", "scale", "f"], 0.6)?
                };
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDScaleFace needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    scale_face(subd, face, factor)?;
                }
                self.refresh_last_subd_display();
                Ok(format!(
                    "Scaled face {face} of last SubD mesh by {factor}"
                ))
            }
            "subddeleteface" | "subd_delete_face" | "deleteface" | "delete_face" => {
                let face = subd_face_arg(&parsed)?;
                {
                    let subd = self.subd_meshes.last_mut().ok_or_else(|| {
                        "SubDDeleteFace needs a SubD mesh; create one with SubDBox/SubDSphere first"
                            .to_string()
                    })?;
                    delete_face(subd, face)?;
                }
                self.refresh_last_subd_display();
                Ok(format!("Deleted face {face} of last SubD mesh"))
            }
            "subdreflect" | "subd_reflect" => {
                let normal = if let Some(value) = parsed.kv.get("axis") {
                    axis_from_word(value).ok_or_else(|| {
                        format!("SubDReflect axis must be x/y/z, got '{value}'")
                    })?
                } else {
                    let word = parsed.pos.first().map(|t| t.to_ascii_lowercase());
                    match word.as_deref() {
                        Some("y") => Vec3::unit_y(),
                        Some("z") => Vec3::unit_z(),
                        _ => Vec3::unit_x(),
                    }
                };
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SubDReflect needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let plane = Plane::from_origin_normal(Vec3::zero(), normal);
                let result = current.reflect(plane).map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok("Reflected last SubD mesh".to_string())
            }
            "subdtab" | "subd_tab" | "togglesubd" | "toggle_subd" => {
                self.subd_smooth = !self.subd_smooth;
                self.refresh_last_subd_display();
                Ok(format!(
                    "SubD display mode: {}",
                    if self.subd_smooth { "Smooth" } else { "Box" }
                ))
            }
            "tonurbs" | "to_nurbs" | "subdtonurbs" => {
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "ToNURBS needs a SubD mesh; create one with SubDBox/SubDSphere first"
                        .to_string()
                })?;
                let name = current.name.clone();
                let patches = current.to_nurbs_patches();
                let mut faces = Vec::new();
                for patch in &patches {
                    if patch.len() != 4 || patch.iter().any(|row| row.len() != 4) {
                        continue;
                    }
                    let mut control_points = Vec::with_capacity(16);
                    for row in patch {
                        for &point in row {
                            control_points.push(ControlPoint::unweighted(point));
                        }
                    }
                    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
                    if let Ok(surface) =
                        NurbsSurface::new(3, 3, knots.clone(), knots, 4, 4, control_points)
                    {
                        faces.push(BrepFace::new(surface));
                    }
                }
                if faces.is_empty() {
                    return Err("ToNURBS: last SubD mesh produced no NURBS patches".to_string());
                }
                let face_count = faces.len();
                self.nurbs_solids
                    .push(BrepSolid::join(faces, format!("{name} ToNURBS")));
                Ok(format!(
                    "Converted last SubD mesh '{name}' to NURBS ({face_count} patches)"
                ))
            }
            "booleanunion" | "union" | "csgunion" => {
                self.apply_boolean(&parsed, "BooleanUnion", "union", csg_union)
            }
            "booleandifference" | "diff" | "subtract" | "csgdiff" => {
                self.apply_boolean(&parsed, "BooleanDifference", "difference", csg_difference)
            }
            "booleanintersection" | "intersect" | "csgintersect" => {
                self.apply_boolean(
                    &parsed,
                    "BooleanIntersection",
                    "intersection",
                    csg_intersection,
                )
            }
            "sliceplane" | "splitplane" | "clipplane" => {
                let (origin, normal, cap) = parse_slice_plane(&parsed)?;
                let index = self.meshes.len().checked_sub(1).ok_or_else(|| {
                    "SlicePlane needs a mesh; create one first".to_string()
                })?;
                let source = self.meshes[index].clone();
                if source.triangle_count() == 0 {
                    return Err("SlicePlane: target mesh has no triangles".to_string());
                }
                let base_name = if source.name.trim().is_empty() {
                    "Mesh".to_string()
                } else {
                    source.name.clone()
                };
                let (mut front, mut back) =
                    split_mesh_by_plane(&source, origin, normal, cap);
                front.name = format!("{base_name}_front");
                back.name = format!("{base_name}_back");
                let mut parts: Vec<String> = Vec::new();
                let mut replacements: Vec<TriMesh> = Vec::new();
                if front.triangle_count() > 0 {
                    parts.push(format!("front '{}'", front.name));
                    replacements.push(front);
                }
                if back.triangle_count() > 0 {
                    parts.push(format!("back '{}'", back.name));
                    replacements.push(back);
                }
                if replacements.is_empty() {
                    return Err(
                        "SlicePlane: plane does not cut the target mesh (both halves empty)"
                            .to_string(),
                    );
                }
                self.meshes.remove(index);
                self.meshes.extend(replacements);
                Ok(format!(
                    "SlicePlane split '{base_name}' into {} (cap={cap})",
                    parts.join(" + ")
                ))
            }
            "setmaterial" | "material" | "pbr" => {
                let red = parsed.num(0, &["red", "r"], f64::NAN)?;
                let green = parsed.num(1, &["green", "g"], f64::NAN)?;
                let blue = parsed.num(2, &["blue", "b"], f64::NAN)?;
                if !red.is_finite() || !green.is_finite() || !blue.is_finite() {
                    return Err(
                        "SetMaterial usage: SetMaterial <r> <g> <b> [opacity] [roughness] [metalness]"
                            .to_string(),
                    );
                }
                for (label, value) in [("red", red), ("green", green), ("blue", blue)] {
                    if !(0.0..=255.0).contains(&value) {
                        return Err(format!(
                            "SetMaterial {label} must be in 0..=255, got {value}"
                        ));
                    }
                }
                let opacity = parsed.num(3, &["opacity", "alpha", "a"], 1.0)? as f32;
                let roughness = parsed.num(4, &["roughness"], 0.55)? as f32;
                let metalness = parsed.num(5, &["metalness", "metallic"], 0.0)? as f32;
                let color = [red as u8, green as u8, blue as u8];
                // `SceneDoc` has no selection list: like Move/Rotate/Scale,
                // the target is the last mesh.
                let mesh = self.meshes.last_mut().ok_or_else(|| {
                    "SetMaterial needs a mesh; create one first".to_string()
                })?;
                let name = mesh.name.clone();
                let mut updated = mesh.clone().with_pbr(opacity, roughness, metalness);
                updated.color = color;
                *mesh = updated;
                Ok(format!(
                    "SetMaterial on '{name}': color {:?} opacity {} roughness {} metalness {}",
                    mesh.color, mesh.opacity, mesh.roughness, mesh.metalness
                ))
            }
            "what" | "info" => Ok(format!(
                "What: {} mesh(es), {} curve(s), volume {}, surface area {}",
                self.meshes.len(),
                self.curves.len(),
                self.volume(),
                self.surface_area()
            )),
            "clear" => {
                self.meshes.clear();
                self.curves.clear();
                self.nurbs_solids.clear();
                self.nurbs_curves.clear();
                self.subd_meshes.clear();
                self.subd_smooth = true;
                Ok("Cleared document".to_string())
            }
            other => Err(format!(
                "unknown command '{other}'; supported: Box, Cylinder, Sphere, Cone, Torus, \
                 Plane, Rectangle, Circle, Line, ExtrudeCrv, Pipe, Beam, ArcPlane, SweepRect, \
                 ArrayPolar, ArrayLinear, Copy, Move, Rotate, Scale, \
                 Mirror, PushPull, Inset, BooleanUnion, BooleanDifference, BooleanIntersection, \
                 SlicePlane, SetMaterial, What, Clear, \
                 SubDBox, SubDSphere, SubDCylinder, SubDTorus, SubDPlane, SubDSubdivide, \
                 SubDExtrude, SubDInset, SubDCrease, SubDRemoveCrease, SubDScaleFace, \
                 SubDDeleteFace, SubDReflect, SubDTab, ToggleSubD, ToNURBS"
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Command-string parsing
// ---------------------------------------------------------------------------

struct Parsed {
    verb: String,
    pos: Vec<String>,
    kv: HashMap<String, String>,
}

fn parse_command(raw: &str) -> CliResult<Parsed> {
    let mut tokens = raw.split_whitespace();
    let verb = tokens
        .next()
        .ok_or_else(|| "empty command".to_string())?
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase();
    let mut pos = Vec::new();
    let mut kv = HashMap::new();
    for token in tokens {
        let token = token.trim_matches(|c| c == '"' || c == '\'');
        if token.is_empty() {
            continue;
        }
        if let Some(eq) = token.find('=') {
            let key = &token[..eq];
            if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || c == '_' || c == '-')
            {
                kv.insert(
                    key.to_ascii_lowercase().replace('-', "_"),
                    token[eq + 1..].to_string(),
                );
                continue;
            }
        }
        pos.push(token.to_string());
    }
    Ok(Parsed { verb, pos, kv })
}

impl Parsed {
    fn num(&self, index: usize, aliases: &[&str], default: f64) -> CliResult<f64> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_f64(value, alias);
            }
        }
        match self.pos.get(index) {
            Some(token) => parse_f64(token, "argument"),
            None => Ok(default),
        }
    }

    fn segments(&self, index: usize, aliases: &[&str], default: usize) -> usize {
        match self.num(index, aliases, default as f64) {
            Ok(v) if v.is_finite() && v > 0.0 => (v as usize).clamp(3, 256),
            _ => default,
        }
    }

    fn tri_index(&self, index: usize) -> CliResult<usize> {
        for alias in ["tri", "triangle", "triangle_index", "index", "face"] {
            if let Some(value) = self.kv.get(alias) {
                let v = parse_f64(value, alias)?;
                if v < 0.0 {
                    return Err(format!("triangle index must not be negative: {v}"));
                }
                return Ok(v as usize);
            }
        }
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| "missing triangle index".to_string())?;
        let v = parse_f64(token, "triangle index")?;
        if v < 0.0 {
            return Err(format!("triangle index must not be negative: {v}"));
        }
        Ok(v as usize)
    }

    fn has_token(&self, words: &[&str]) -> bool {
        self.pos
            .iter()
            .any(|t| words.iter().any(|w| t.eq_ignore_ascii_case(w)))
            || self.kv.values().any(|v| {
                v.split(',')
                    .any(|part| words.iter().any(|w| part.trim().eq_ignore_ascii_case(w)))
            })
    }

    /// Vector from a `key=x,y,z` alias or a positional `x,y,z` token.
    fn vec_arg(&self, pos_index: Option<usize>, aliases: &[&str]) -> CliResult<Option<Vec3>> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_vec3(value, alias).map(Some);
            }
        }
        if let Some(index) = pos_index {
            if let Some(token) = self.pos.get(index) {
                if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
                    return parse_vec3(token, "vector argument").map(Some);
                }
            }
        }
        Ok(None)
    }

    fn vec_at(&self, index: usize, what: &str) -> CliResult<Vec3> {
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| format!("{what}: missing vector"))?;
        parse_vec3(token, what)
    }

    fn center(&self, pos_index: usize) -> CliResult<Vec3> {
        Ok(self
            .vec_arg(
                Some(pos_index),
                &["center", "centre", "c", "at", "origin", "base"],
            )?
            .unwrap_or(Vec3::zero()))
    }
}

/// Strip empty lines and `#`/`//` comments (whole-line or trailing)
/// from script text, joining the remaining command lines with newlines.
fn clean_script(script: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in script.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let mut end = trimmed.len();
        if let Some(index) = trimmed.find('#') {
            end = end.min(index);
        }
        if let Some(index) = trimmed.find("//") {
            end = end.min(index);
        }
        let cleaned = trimmed[..end].trim();
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

fn parse_f64(token: &str, what: &str) -> CliResult<f64> {
    token
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("expected a number for {what}, got '{token}'"))
}

fn parse_vec3(token: &str, what: &str) -> CliResult<Vec3> {
    let cleaned = token.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    let parts: Vec<&str> = cleaned.split(',').collect();
    if parts.len() != 3 {
        return Err(format!(
            "expected a vector 'x,y,z' for {what}, got '{token}'"
        ));
    }
    Ok(Vec3::new(
        parse_f64(parts[0].trim(), what)?,
        parse_f64(parts[1].trim(), what)?,
        parse_f64(parts[2].trim(), what)?,
    ))
}

/// SubD cage segment count: like `Parsed::segments` but allows 1..32
/// (a single-quad cage face is normal for SubD boxes/planes).
fn subd_seg(parsed: &Parsed, index: usize, aliases: &[&str], default: usize) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 1.0 {
        return Ok(default);
    }
    Ok((value as usize).clamp(1, 32))
}

/// Numeric `key=value` argument by alias, when present.
fn kv_num(parsed: &Parsed, aliases: &[&str]) -> CliResult<Option<f64>> {
    for alias in aliases {
        if let Some(value) = parsed.kv.get(*alias) {
            return parse_f64(value, alias).map(Some);
        }
    }
    Ok(None)
}

/// A validated non-negative SubD vertex/face index parsed from a number.
fn subd_index(value: f64, what: &str) -> CliResult<usize> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "{what} must be a non-negative number, got {value}"
        ));
    }
    Ok(value as usize)
}

/// SubD face argument: a `face=`/`face_idx=`/`tri=`/`index=` key, else the
/// first positional token, else face 0 (so `SubDScaleFace` /
/// `SubDDeleteFace` work with no arguments).
fn subd_face_arg(parsed: &Parsed) -> CliResult<usize> {
    if let Some(value) = kv_num(
        parsed,
        &["face", "face_idx", "tri", "triangle", "triangle_index", "index"],
    )? {
        return subd_index(value, "face index");
    }
    match parsed.pos.first() {
        Some(token) => {
            let value = parse_f64(token, "face index")?;
            subd_index(value, "face index")
        }
        None => Ok(0),
    }
}

/// One `<a>,<b>` SubD vertex-pair token (used by `SubDCrease a,b`).
fn parse_vertex_pair(token: &str, usage: &str) -> CliResult<(usize, usize)> {
    let parts: Vec<&str> = token.split(',').collect();
    if parts.len() != 2 {
        return Err(usage.to_string());
    }
    let a = parse_f64(parts[0].trim(), "SubDCrease v0")?;
    let b = parse_f64(parts[1].trim(), "SubDCrease v1")?;
    Ok((
        subd_index(a, "SubDCrease v0")?,
        subd_index(b, "SubDCrease v1")?,
    ))
}

fn require_positive(what: &str, value: f64) -> CliResult<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{what} must be a positive number, got {value}"));
    }
    Ok(())
}

fn axis_from_word(word: &str) -> Option<Vec3> {
    match word.trim().to_ascii_lowercase().as_str() {
        "x" => Some(Vec3::unit_x()),
        "y" => Some(Vec3::unit_y()),
        "z" => Some(Vec3::unit_z()),
        _ => None,
    }
}

fn parse_line(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let (Some(start), Some(end)) = (
        parsed.vec_arg(None, &["start", "from", "p1"])?,
        parsed.vec_arg(None, &["end", "to", "p2"])?,
    ) {
        return Ok((start, end));
    }
    if parsed.pos.len() >= 2
        && parsed.pos[0].contains(',')
        && parsed.pos[1].contains(',')
    {
        return Ok((
            parse_vec3(&parsed.pos[0], "Line start")?,
            parse_vec3(&parsed.pos[1], "Line end")?,
        ));
    }
    if parsed.pos.len() >= 6 {
        let nums: CliResult<Vec<f64>> = parsed.pos[..6]
            .iter()
            .map(|t| parse_f64(t, "Line point"))
            .collect();
        let nums = nums?;
        return Ok((
            Vec3::new(nums[0], nums[1], nums[2]),
            Vec3::new(nums[3], nums[4], nums[5]),
        ));
    }
    Err("Line usage: Line x1,y1,z1 x2,y2,z2".to_string())
}

fn parse_extrude_direction(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(dir) = parsed.vec_arg(None, &["direction", "dir", "vector", "along"])? {
        return Ok(dir);
    }
    if let Some(dir) = parsed.vec_arg(Some(0), &[])? {
        return Ok(dir);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "ExtrudeCrv direction")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        // `ExtrudeCrv <height>` extrudes along +Z.
        if let Ok(height) = token.parse::<f64>() {
            return Ok(Vec3::new(0.0, 0.0, height));
        }
    }
    if let Some(value) = parsed.kv.get("height").or_else(|| parsed.kv.get("length")) {
        let height = parse_f64(value, "height")?;
        return Ok(Vec3::new(0.0, 0.0, height));
    }
    Ok(Vec3::unit_z())
}

fn parse_cap(parsed: &Parsed) -> bool {
    if parsed.has_token(&["nocap", "no_cap", "open", "uncapped"]) {
        return false;
    }
    if let Some(value) = parsed.kv.get("cap") {
        return !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    true
}

/// Find a mesh by exact id, exact name, case-insensitive id/name, or
/// (fallback) a positional index token. `exclude` keeps the second
/// operand from resolving to the first when both share a name.
fn find_mesh_index(
    meshes: &[TriMesh],
    token: &str,
    exclude: Option<usize>,
) -> Option<usize> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    // Pass 0: exact id/name; pass 1: case-insensitive id/name.
    for exact in [true, false] {
        for (index, mesh) in meshes.iter().enumerate() {
            if Some(index) == exclude {
                continue;
            }
            let matched = if exact {
                mesh.id == token || mesh.name == token
            } else {
                mesh.id.eq_ignore_ascii_case(token) || mesh.name.eq_ignore_ascii_case(token)
            };
            if matched {
                return Some(index);
            }
        }
    }
    if let Ok(index) = token.parse::<usize>() {
        if index < meshes.len() && Some(index) != exclude {
            return Some(index);
        }
    }
    None
}

/// Resolve the two CSG operands: explicit `[a] [b]` tokens (matched by
/// id or name, or `a=`/`b=` keys) win; with no tokens the last two
/// meshes are used (there is no selection list on `SceneDoc`). With a
/// single token the other operand is the last mesh distinct from it.
fn resolve_csg_pair(
    meshes: &[TriMesh],
    parsed: &Parsed,
    label: &str,
) -> CliResult<(usize, usize)> {
    let usage = format!("{label} needs 2 meshes: {label} [a] [b] or create two meshes first");
    if meshes.len() < 2 {
        return Err(usage);
    }
    let token_a = parsed
        .kv
        .get("a")
        .or_else(|| parsed.kv.get("first"))
        .or_else(|| parsed.kv.get("mesh1"))
        .or_else(|| parsed.pos.first());
    let token_b = parsed
        .kv
        .get("b")
        .or_else(|| parsed.kv.get("second"))
        .or_else(|| parsed.kv.get("mesh2"))
        .or_else(|| parsed.pos.get(1));
    let index_a = match token_a {
        Some(token) => find_mesh_index(meshes, token, None)
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        None => meshes.len() - 2,
    };
    let index_b = match token_b {
        Some(token) => find_mesh_index(meshes, token, Some(index_a))
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        // Default second operand: the last mesh other than `a`.
        None if index_a == meshes.len() - 1 => meshes.len() - 2,
        None => meshes.len() - 1,
    };
    if index_a == index_b {
        return Err(format!("{label}: operands must be two different meshes"));
    }
    Ok((index_a, index_b))
}

/// Parse `SlicePlane [ox oy oz nx ny nz [cap]]`, the vector form
/// `SlicePlane ox,oy,oz nx,ny,nz [cap]`, or `origin=`/`normal=` keys.
/// Defaults: origin `(0,0,0)`, normal `(0,0,1)`, `cap = true`.
fn parse_slice_plane(parsed: &Parsed) -> CliResult<(Vec3, Vec3, bool)> {
    let usage = "SlicePlane usage: SlicePlane [ox oy oz nx ny nz [cap]]".to_string();
    let mut origin = parsed
        .vec_arg(None, &["origin", "at", "o"])?
        .unwrap_or(Vec3::zero());
    let mut normal = parsed
        .vec_arg(None, &["normal", "n", "axis"])?
        .unwrap_or(Vec3::unit_z());
    let mut cap = parse_cap(parsed);

    let mut vectors: Vec<Vec3> = Vec::new();
    let mut numbers: Vec<f64> = Vec::new();
    for token in &parsed.pos {
        let word = token.trim().to_ascii_lowercase();
        match word.as_str() {
            "nocap" | "no_cap" | "uncapped" | "open" | "false" | "no" | "off" => {
                cap = false;
                continue;
            }
            "cap" | "capped" | "true" | "yes" | "on" => {
                cap = true;
                continue;
            }
            _ => {}
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vectors.push(parse_vec3(token, "SlicePlane vector")?);
        } else {
            numbers.push(parse_f64(token, "SlicePlane argument")?);
        }
    }
    if let Some(value) = parsed.kv.get("cap") {
        cap = !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    match vectors.len() {
        0 => {}
        1 => {
            if parsed.kv.contains_key("origin")
                || parsed.kv.contains_key("at")
                || parsed.kv.contains_key("o")
            {
                normal = vectors[0];
            } else if parsed.kv.contains_key("normal")
                || parsed.kv.contains_key("n")
                || parsed.kv.contains_key("axis")
            {
                origin = vectors[0];
            } else {
                origin = vectors[0];
            }
        }
        2 => {
            origin = vectors[0];
            normal = vectors[1];
        }
        _ => return Err(usage),
    }
    if vectors.is_empty() {
        match numbers.len() {
            0 => {}
            6 | 7 => {
                origin = Vec3::new(numbers[0], numbers[1], numbers[2]);
                normal = Vec3::new(numbers[3], numbers[4], numbers[5]);
                if numbers.len() == 7 {
                    cap = numbers[6] != 0.0;
                }
            }
            _ => return Err(usage),
        }
    } else if numbers.len() == 1 {
        // `SlicePlane ox,oy,oz nx,ny,nz <cap>`: a lone trailing number.
        cap = numbers[0] != 0.0;
    } else if !numbers.is_empty() {
        return Err(usage);
    }
    if normal == Vec3::zero() {
        return Err("SlicePlane normal must be a non-zero vector".to_string());
    }
    Ok((origin, normal, cap))
}

fn parse_move_delta(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(delta) = parsed.vec_arg(None, &["offset", "delta", "move", "by"])? {
        return Ok(delta);
    }
    if let Some(delta) = parsed.vec_arg(Some(0), &[])? {
        return Ok(delta);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "Move delta")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        let value = parse_f64(token, "Move delta")?;
        return Ok(Vec3::new(value, 0.0, 0.0));
    }
    Err("Move usage: Move dx,dy,dz".to_string())
}

fn parse_rotate(parsed: &Parsed) -> CliResult<(Vec3, f64, Vec3)> {
    let mut axis: Option<Vec3> = None;
    let mut center: Option<Vec3> = None;
    let mut degrees: Option<f64> = None;
    let mut extra_numbers: Vec<f64> = Vec::new();

    if let Some(value) = parsed.kv.get("axis") {
        axis = Some(
            axis_from_word(value)
                .ok_or_else(|| format!("Rotate axis must be x/y/z or x,y,z, got '{value}'"))?,
        );
        // `axis=1,0,0` reaches here only via word parse failure above; handle below.
    }
    if axis.is_none() {
        if let Some(v) = parsed.vec_arg(None, &["axis"])? {
            axis = Some(v);
        }
    }
    if let Some(v) = parsed.vec_arg(
        None,
        &["center", "centre", "c", "at", "origin", "pivot"],
    )? {
        center = Some(v);
    }
    if let Some(value) = parsed
        .kv
        .get("angle")
        .or_else(|| parsed.kv.get("degrees"))
        .or_else(|| parsed.kv.get("deg"))
    {
        degrees = Some(parse_f64(value, "angle")?);
    }

    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            axis = Some(found);
            continue;
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            let vec = parse_vec3(token, "Rotate vector")?;
            if degrees.is_none() && axis.is_none() {
                axis = Some(vec);
            } else if center.is_none() {
                center = Some(vec);
            } else {
                axis = Some(vec);
            }
            continue;
        }
        let number = parse_f64(token, "Rotate angle")?;
        if degrees.is_none() {
            degrees = Some(number);
        } else {
            extra_numbers.push(number);
        }
    }
    if center.is_none() && extra_numbers.len() == 3 {
        center = Some(Vec3::new(
            extra_numbers[0],
            extra_numbers[1],
            extra_numbers[2],
        ));
    } else if !extra_numbers.is_empty() && center.is_none() {
        return Err("Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string());
    }
    let degrees = degrees.ok_or_else(|| {
        "Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string()
    })?;
    Ok((axis.unwrap_or(Vec3::unit_z()), degrees, center.unwrap_or(Vec3::zero())))
}

fn parse_scale(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let Some(factor) = parsed.vec_arg(None, &["factor", "factors", "scale"])? {
        let center = parsed.center(usize::MAX)?;
        return Ok((factor, center));
    }
    if let Some(factor) = parsed.vec_arg(Some(0), &[])? {
        let center = parsed.center(1)?;
        return Ok((factor, center));
    }
    let numbers: Vec<f64> = parsed
        .pos
        .iter()
        .filter(|t| !t.contains(','))
        .map(|t| parse_f64(t, "Scale factor"))
        .collect::<Result<_, _>>()?;
    if numbers.len() >= 3 {
        let center = parsed.center(3)?;
        return Ok((
            Vec3::new(numbers[0], numbers[1], numbers[2]),
            center,
        ));
    }
    if numbers.len() == 1 {
        let s = numbers[0];
        return Ok((Vec3::new(s, s, s), parsed.center(1)?));
    }
    if let Some(value) = parsed.kv.get("factor").or_else(|| parsed.kv.get("s")) {
        let s = parse_f64(value, "Scale factor")?;
        return Ok((Vec3::new(s, s, s), parsed.center(usize::MAX)?));
    }
    Err("Scale usage: Scale sx,sy,sz | Scale s".to_string())
}

fn parse_mirror(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    let mut origin = Vec3::zero();
    let mut normal = Vec3::unit_x();
    if let Some(v) = parsed.vec_arg(None, &["origin", "at", "center"])? {
        origin = v;
    }
    if let Some(v) = parsed.vec_arg(None, &["normal"])? {
        normal = v;
    } else if let Some(value) = parsed.kv.get("axis") {
        normal = axis_from_word(value)
            .ok_or_else(|| format!("Mirror axis must be x/y/z, got '{value}'"))?;
    }
    let mut vecs: Vec<Vec3> = Vec::new();
    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            normal = found;
        } else if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vecs.push(parse_vec3(token, "Mirror vector")?);
        } else {
            return Err("Mirror usage: Mirror [x|y|z|nx,ny,nz]".to_string());
        }
    }
    match vecs.len() {
        0 => {}
        1 => {
            // A single vector is the plane normal through the origin,
            // unless the normal already came from key=value.
            if !parsed.kv.contains_key("normal") && !parsed.kv.contains_key("axis") {
                normal = vecs[0];
            } else {
                origin = vecs[0];
            }
        }
        _ => {
            origin = vecs[0];
            normal = vecs[1];
        }
    }
    Ok((origin, normal))
}

fn rotate_mesh(mesh: &mut TriMesh, axis: Vec3, degrees: f64, center: Vec3) {
    if axis == Vec3::unit_z() {
        mesh.rotate_z_deg(degrees, center);
        return;
    }
    let radians = degrees.to_radians();
    for p in mesh.positions.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    for p in mesh.edges.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    if mesh.normals.len() == mesh.positions.len() {
        for n in mesh.normals.iter_mut() {
            let vector = Vec3::from_f32(*n);
            if vector != Vec3::zero() {
                *n = vector.rotate_axis(axis, radians).to_f32();
            }
        }
    }
}

fn rotate_curve(curve: &Curve, axis: Vec3, degrees: f64, center: Vec3) -> Curve {
    if axis == Vec3::unit_z() {
        return curve.rotate_z_deg(degrees, center);
    }
    let radians = degrees.to_radians();
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| (*p - center).rotate_axis(axis, radians) + center)
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

fn mirror_curve(curve: &Curve, origin: Vec3, normal: Vec3) -> Curve {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| *p - n.scale(2.0 * (*p - origin).dot(n)))
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

fn mirror_point(point: Vec3, origin: Vec3, normal: Vec3) -> Vec3 {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    point - n.scale(2.0 * (point - origin).dot(n))
}

fn mirror_nurbs_curve(curve: &NurbsCurve, origin: Vec3, normal: Vec3) -> NurbsCurve {
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points: curve
            .control_points
            .iter()
            .map(|cp| ControlPoint::new(mirror_point(cp.pos, origin, normal), cp.weight))
            .collect(),
        closed: curve.closed,
    }
}

fn mirror_brep_solid(solid: &BrepSolid, origin: Vec3, normal: Vec3) -> BrepSolid {
    let faces = solid
        .faces
        .iter()
        .map(|face| {
            let mut surface = face.surface.clone();
            for cp in surface.control_points.iter_mut() {
                cp.pos = mirror_point(cp.pos, origin, normal);
            }
            BrepFace::new(surface.flip_normal())
        })
        .collect();
    BrepSolid {
        name: solid.name.clone(),
        faces,
        closed: solid.closed,
    }
}
