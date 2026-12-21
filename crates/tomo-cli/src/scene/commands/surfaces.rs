//! Surfaces command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_surfaces(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "extrudecrv" | "extrudecurve" | "extrude_crv" | "extrude" => {
                let curve = self
                    .curves
                    .last()
                    .cloned()
                    .ok_or_else(|| "ExtrudeCrv needs a curve; create one with Line/Circle/Rectangle first".to_string())?;
                let direction = parse_extrude_direction(&parsed)?;
                let cap = parse_cap(&parsed);
                let mesh = super::super::extrusion::world_mesh(&curve, direction, cap)?;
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
                    try_push_pull_face_region(mesh, &region.triangle_indices, distance, extrude)
                        .map_err(|message| format!("PushPull: {message}"))?;
                *mesh = result;
                Ok(format!(
                    "PushPull triangle {tri} by {distance} ({})",
                    if extrude { "extrude" } else { "extend" }
                ))
            }
            "inset" => {
                let (tri, ratio) = parsed.inset_args()?;
                let mesh = self.meshes.last_mut().ok_or("Inset: no mesh")?;
                if tri >= mesh.triangle_count() {
                    return Err(format!("Inset: triangle {tri} out of range on last mesh"));
                }
                let region = extract_coplanar_face_region(mesh, tri, 5.0)
                    .ok_or_else(|| format!("Inset: triangle {tri} is degenerate"))?;
                let result = inset_face_region(mesh, &region.triangle_indices, ratio);
                *mesh = result;
                Ok(format!("Inset triangle {tri} by {ratio}"))
            }
            "project" | "projecttosrf" | "project_to_srf" => {
                // `Project [direction x,y,z] [samples]` projects the last
                // NURBS curve onto the last surface along a direction.
                let curve = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Project needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let surface = self.last_surface();
                let direction_arg = parsed.vec_arg(Some(0), &["direction", "dir", "d"])?;
                let direction = direction_arg.unwrap_or(Vec3::new(0.0, 0.0, -1.0));
                let samples_index = if direction_arg.is_some() { 1 } else { 0 };
                let samples = parsed.segments(samples_index, &["samples", "sample_count"], 32);
                let projected = nurbs_project_curve_to_surface(&curve, &surface, direction, samples)
                    .map_err(|e| e.to_string())?;
                let count = projected.len();
                for projected_curve in projected {
                    self.push_sampled_nurbs_curve(projected_curve);
                }
                Ok(format!("Project created {count} curve(s) on the last surface along ({}, {}, {})", direction.x, direction.y, direction.z))
            }
            "pull" | "pulltosrf" | "pull_to_srf" => {
                // `Pull [samples]` pulls the last NURBS curve onto the
                // last surface by closest point.
                let curve = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Pull needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let surface = self.last_surface();
                let samples = parsed.segments(0, &["samples", "sample_count"], 32);
                let pulled = nurbs_pull_curve_to_surface(&curve, &surface, samples)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(pulled);
                Ok(format!("Pull created a curve on the last surface ({points} points)"))
            }
            "extractisocurve" | "extract_isocurve" | "isocurve" => {
                // `ExtractIsoCurve [u|v] [param]` extracts an exact
                // isoparametric curve from the last surface.
                let surface = self.last_surface();
                let mut is_u = true;
                let mut param_index = 0usize;
                if let Some(first) = parsed.pos.first() {
                    if first.eq_ignore_ascii_case("u") {
                        is_u = true;
                        param_index = 1;
                    } else if first.eq_ignore_ascii_case("v") {
                        is_u = false;
                        param_index = 1;
                    }
                }
                if let Some(value) = parsed.kv.get("is_u") {
                    is_u = !matches!(value.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off");
                }
                let param = match parsed.kv.get(if is_u { "u" } else { "v" }) {
                    Some(value) => parse_f64(value, "param")?,
                    None => parsed.num(param_index, &["param", "t"], 0.5)?,
                };
                let curve = nurbs_extract_isocurve(&surface, is_u, param)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("ExtractIsoCurve {}={param} ({points} points)", if is_u { "u" } else { "v" }))
            }
            "globaledgecontinuity" | "global_edge_continuity" => {
                // `GlobalEdgeContinuity [g0_tol] [g1_tol_deg] [samples]`
                // audits shared edges of every NURBS solid (read-only).
                if self.nurbs_solids.is_empty() {
                    return Err("GlobalEdgeContinuity needs a NURBS solid; create one with Box/Sphere first".to_string());
                }
                let g0_tol = parsed.num(0, &["g0", "g0_tol", "tol"], 1e-6)?;
                let g1_tol = parsed.num(1, &["g1", "g1_tol", "g1_tol_deg", "angle"], 1.0)?;
                let samples_raw = parsed.num(2, &["samples", "sample_count"], 9.0)?;
                if !g0_tol.is_finite() || g0_tol < 0.0 || !g1_tol.is_finite() || g1_tol < 0.0 || !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("GlobalEdgeContinuity usage: GlobalEdgeContinuity [g0_tol] [g1_tol_deg] [samples>=2]".to_string());
                }
                let solids = self.nurbs_solids.clone();
                let report = global_edge_continuity(&solids, g0_tol, g1_tol, samples_raw as usize);
                Ok(format!("GlobalEdgeContinuity: {} shared edge(s), worst G0 gap {:.6}, worst G1 angle {:.3} deg, G0 {}, G1 {}", report.pairs.len(), report.worst_g0_gap, report.worst_g1_angle_deg, if report.all_pass_g0 { "pass" } else { "fail" }, if report.all_pass_g1 { "pass" } else { "fail" }))
            }
            "drape" => {
                // `Drape [nx] [ny] [z_top]` drapes a surface over the last mesh.
                let target = self.meshes.last().cloned().ok_or_else(|| {
                    "Drape needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let nx_raw = parsed.num(0, &["nx", "u_samples"], 8.0)?;
                let ny_raw = parsed.num(1, &["ny", "v_samples"], 8.0)?;
                let default_top = target
                    .positions
                    .iter()
                    .map(|p| p[2] as f64)
                    .fold(f64::NEG_INFINITY, f64::max)
                    + 1.0;
                let z_top = parsed.num(2, &["z_top", "top", "z"], default_top)?;
                if !nx_raw.is_finite() || nx_raw < 2.0 || !ny_raw.is_finite() || ny_raw < 2.0 || !z_top.is_finite() {
                    return Err("Drape usage: Drape [nx>=2] [ny>=2] [z_top]".to_string());
                }
                let surface = nurbs_drape_surface(&target, nx_raw as usize, ny_raw as usize, z_top)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "Drape");
                Ok(format!("Created Drape surface over '{}' {}x{} z_top={z_top}", target.name, nx_raw as usize, ny_raw as usize))
            }
            "devloft" | "dev_loft" => {
                // `DevLoft [samples]` lofts between the last two NURBS curves.
                if self.nurbs_curves.len() < 2 {
                    return Err("DevLoft needs two NURBS curves; create them with Line/Circle/Rectangle first".to_string());
                }
                let samples_raw = parsed.num(0, &["samples", "sample_count"], 16.0)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("DevLoft usage: DevLoft [samples>=2]".to_string());
                }
                let (c1, c2) = {
                    let n = self.nurbs_curves.len();
                    (self.nurbs_curves[n - 2].clone(), self.nurbs_curves[n - 1].clone())
                };
                let surface = nurbs_dev_loft(&c1, &c2, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "DevLoft");
                Ok(format!("Created DevLoft surface from last two curves samples={}", samples_raw as usize))
            }
            "tweensurfaces" | "tween_surfaces" | "tween" => {
                // `TweenSurfaces [count]` interpolates between the
                // surface pair (see `surface_pair`).
                let count_raw = parsed.num(0, &["count", "n", "surfaces"], 3.0)?;
                if !count_raw.is_finite() || count_raw < 1.0 || count_raw > 32.0 {
                    return Err("TweenSurfaces usage: TweenSurfaces [count 1..=32]".to_string());
                }
                let (s1, s2) = self.surface_pair();
                let surfaces = nurbs_tween_surfaces(&s1, &s2, &TweenSurfaces::new(count_raw as usize))
                    .map_err(|e| e.to_string())?;
                let count = surfaces.len();
                for (i, surface) in surfaces.into_iter().enumerate() {
                    self.push_nurbs_surface(surface, &format!("TweenSurfaces{i}"));
                }
                Ok(format!("Created {count} TweenSurfaces surface(s)"))
            }
            "variablefillet" | "variable_fillet" | "variablefilletsrf" | "variable_fillet_srf" => {
                // `VariableFilletSrf [radius] [samples] [edge]`
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                let samples_raw = parsed.num(1, &["samples", "sample_count"], 12.0)?;
                let edge_raw = parsed.num(2, &["edge", "edge_idx"], 0.0)?;
                require_positive("VariableFilletSrf radius", radius)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 || !edge_raw.is_finite() || edge_raw < 0.0 {
                    return Err("VariableFilletSrf usage: VariableFilletSrf [radius>0] [samples>=2] [edge>=0]".to_string());
                }
                let (s1, s2) = self.surface_pair();
                let params = VariableFilletSrf::constant(radius, samples_raw as usize);
                let surface = nurbs_variable_fillet_srf(&s1, &s2, edge_raw as usize, &params)
                    .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(surface, "VariableFilletSrf");
                Ok(format!("Created VariableFilletSrf radius={radius} samples={} edge={}", samples_raw as usize, edge_raw as usize))
            }
            "intersectsrf" | "intersect_srf" => {
                // `IntersectSrf [tolerance]` intersects the surface pair
                // (see `surface_pair`) and pushes the intersection curves.
                let tol = parsed.num(0, &["tolerance", "tol"], 0.01)?;
                require_positive("IntersectSrf tolerance", tol)?;
                let (s1, s2) = self.surface_pair();
                let curves = nurbs_surface_surface_intersect(&s1, &s2, tol)
                    .map_err(|e| e.to_string())?;
                let count = curves.len();
                for curve in curves {
                    self.push_sampled_nurbs_curve(curve);
                }
                Ok(format!("Created {count} IntersectSrf curve(s) tol={tol}"))
            }
            "unrollsrf" | "unroll_srf" => {
                // `UnrollSrf [samples_u] [samples_v]` unrolls the last
                // surface into the plane z=0 and pushes the flat surface.
                let su_raw = parsed.num(0, &["samples_u", "u_samples", "u"], 16.0)?;
                let sv_raw = parsed.num(1, &["samples_v", "v_samples", "v"], 8.0)?;
                if !su_raw.is_finite() || su_raw < 1.0 || !sv_raw.is_finite() || sv_raw < 1.0 {
                    return Err("UnrollSrf usage: UnrollSrf [samples_u>=1] [samples_v>=1]".to_string());
                }
                let surface = self.last_surface();
                let (flat, distortion) =
                    nurbs_unroll_developable_ssi(&surface, su_raw as usize, sv_raw as usize)
                        .map_err(|e| e.to_string())?;
                self.push_nurbs_surface(flat, "UnrollSrf");
                Ok(format!("Created UnrollSrf distortion={distortion}"))
            }
            "contournurbs" | "contour_nurbs" => {
                // `ContourNurbs [spacing] [origin x,y,z] [normal x,y,z]`
                // (also `spacing=`/`origin=`/`normal=` keys) contours the
                // last surface at parallel level planes.
                let origin = parsed
                    .vec_arg(None, &["origin", "at", "o"])?
                    .unwrap_or(Vec3::zero());
                let normal = parsed
                    .vec_arg(None, &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let spacing = match kv_num(&parsed, &["spacing", "distance", "dist"])? {
                    Some(value) => value,
                    None => parsed
                        .pos
                        .iter()
                        .filter_map(|token| token.parse::<f64>().ok())
                        .next()
                        .unwrap_or(1.0),
                };
                require_positive("ContourNurbs spacing", spacing)?;
                let surface = self.last_surface();
                let curves = nurbs_contour_surface(&surface, origin, normal, spacing)
                    .map_err(|e| e.to_string())?;
                let count = curves.len();
                for curve in curves {
                    self.push_sampled_nurbs_curve(curve);
                }
                Ok(format!("Created {count} ContourNurbs curve(s) spacing={spacing}"))
            }
            "minimalsurface" | "minimal_surface" | "tpms" => {
                // `MinimalSurface [kind] [size] [periods] [resolution] [iso_level]`
                // (kind may also be `Kind=gyroid|schwarz_p|schwarz_d`).
                let mut kind_text = parsed
                    .kv
                    .get("kind")
                    .cloned()
                    .unwrap_or_else(|| "gyroid".to_string());
                let mut base = 0usize;
                if !parsed.kv.contains_key("kind") {
                    if let Some(first) = parsed.pos.get(0) {
                        if first.chars().any(|c| c.is_ascii_alphabetic())
                            && !first.contains(',')
                        {
                            kind_text = first.clone();
                            base = 1;
                        }
                    }
                }
                let kind_lower = kind_text.to_ascii_lowercase();
                let kind = if kind_lower.contains("schwarz") && kind_lower.contains('d')
                    || kind_lower.contains("diamond")
                {
                    TpmsKind::SchwarzD
                } else if kind_lower.contains("schwarz") {
                    TpmsKind::SchwarzP
                } else {
                    TpmsKind::Gyroid
                };
                let size = parsed.num(base, &["size", "s"], 8.0)?;
                let periods = parsed.num(base + 1, &["periods", "period"], 1.5)?;
                let resolution =
                    arch_count(&parsed, base + 2, &["resolution", "res"], 10)?;
                let iso_level = parsed.num(base + 3, &["iso", "iso_level", "level"], 0.0)?;
                require_positive("MinimalSurface size", size)?;
                require_positive("MinimalSurface periods", periods)?;
                if !iso_level.is_finite() {
                    return Err(format!(
                        "MinimalSurface iso_level must be a finite number, got {iso_level}"
                    ));
                }
                let mesh =
                    tpms_minimal_surface_mesh(kind, size, periods, resolution, iso_level);
                let tris = mesh.triangle_count();
                let mesh_name = mesh.name.clone();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created MinimalSurface kind={kind_lower} mesh={mesh_name} size={size} periods={periods} resolution={resolution} iso_level={iso_level} with {tris} triangle(s)"
                ))
            }
            "tensilecanopy" | "tensile_canopy" | "tensilemembrane" => {
                // `TensileCanopy [width] [depth] [nx] [ny] [high_z] [low_z] [load_z] [iterations]`
                let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
                let width = parsed.num(0, &["width", "w"], 12.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let nx = arch_count(&parsed, 2, &["nx"], 12)?;
                let ny = arch_count(&parsed, 3, &["ny"], 10)?;
                let high_z = finite_or(parsed.num(4, &["high_z", "high"], 5.0)?, 5.0);
                let low_z = finite_or(parsed.num(5, &["low_z", "low"], 1.0)?, 1.0);
                let load_z = finite_or(parsed.num(6, &["load_z", "load"], -0.08)?, -0.08);
                let iterations =
                    arch_count(&parsed, 7, &["iterations", "iters"], 40)?;
                require_positive("TensileCanopy width", width)?;
                require_positive("TensileCanopy depth", depth)?;
                let mesh = tensile_membrane_relax(
                    width,
                    depth,
                    nx,
                    ny,
                    [high_z, high_z, low_z, low_z],
                    load_z,
                    iterations,
                );
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created TensileCanopy width={width} depth={depth} nx={nx} ny={ny} high_z={high_z} low_z={low_z} load_z={load_z} iterations={iterations} with {tris} triangle(s)"
                ))
            }
            "planarsrf" | "planar_srf" => {
                let width = parsed.num(0, &["width", "w"], 10.0)?;
                let depth = parsed.num(1, &["depth", "d"], 10.0)?;
                let center = parsed.center(2)?;
                require_positive("PlanarSrf width", width)?;
                require_positive("PlanarSrf depth", depth)?;
                self.meshes.push(make_plane_surface(width, depth, center));
                self.nurbs_solids.push(BrepSolid::from_surface(
                    NurbsSurface::plane(
                        Plane::from_origin_normal(center, Vec3::unit_z()),
                        width,
                        depth,
                    ),
                    "PlanarSrf",
                ));
                Ok(format!("Created PlanarSrf {width} x {depth}"))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
