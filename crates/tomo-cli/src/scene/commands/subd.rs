//! Subd command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_subd(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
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
                self.check_subd_extrude_display(&current)?;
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
            "quadremesh" | "quad_remesh" => {
                // `QuadRemesh [target_quads] [smooth_iters]` remeshes the
                // last mesh into a quad-dominant SubD cage.
                let source = self.meshes.last().cloned().ok_or_else(|| {
                    "QuadRemesh needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let default_target = (source.triangle_count() / 2).max(6) as f64;
                let target_raw = parsed.num(0, &["target", "target_quads", "quads", "count"], default_target)?;
                let smooth_raw = parsed.num(1, &["smooth", "smooth_iters", "iters"], 0.0)?;
                if !target_raw.is_finite() || target_raw < 1.0 || !smooth_raw.is_finite() || smooth_raw < 0.0 {
                    return Err("QuadRemesh usage: QuadRemesh [target_quads] [smooth_iters]".to_string());
                }
                let remeshed = quad_remesh_trimesh(&source, target_raw as usize, smooth_raw as usize)
                    .map_err(|e| e.to_string())?;
                let faces = remeshed.face_count();
                let name = remeshed.name.clone();
                self.push_subd_mesh(remeshed);
                Ok(format!("QuadRemesh created SubD '{name}' with {faces} face(s) (target {} smooth {})", target_raw as usize, smooth_raw as usize))
            }
            "multipipe" | "multi_pipe" | "subdmultipipe" | "subd_multipipe" => {
                // `MultiPipe [radius] [struts]` builds a SubD pipe network
                // around every curve in the document (each curve is a branch).
                let polylines: Vec<Vec<Vec3>> = self.curves.iter().map(|c| c.points.clone()).filter(|p| p.len() >= 2).collect();
                if polylines.is_empty() {
                    return Err("MultiPipe needs at least one curve with 2+ points; create one with Line/Circle/Rectangle first".to_string());
                }
                let radius = parsed.num(0, &["radius", "r"], 0.5)?;
                require_positive("MultiPipe radius", radius)?;
                let struts_raw = parsed.num(1, &["struts", "segments", "segment_count"], 6.0)?;
                if !struts_raw.is_finite() || struts_raw < 3.0 {
                    return Err("MultiPipe usage: MultiPipe [radius] [struts>=3]".to_string());
                }
                let pipe = subd_multipipe(&polylines, radius, struts_raw as usize).map_err(|e| e.to_string())?;
                let name = pipe.name.clone();
                let faces = pipe.face_count();
                self.push_subd_mesh(pipe);
                Ok(format!("MultiPipe created SubD '{name}' from {} branch(es) r={radius} struts={} ({faces} faces)", polylines.len(), struts_raw as usize))
            }
            "knife" | "knifecut" | "knife_cut" | "subdknife" | "subd_knife" | "subdknifecut" | "subd_knife_cut" => {
                // `Knife [origin] [normal]` cuts the last SubD cage with a plane.
                let (origin, normal, _cap) = parse_slice_plane(&parsed)?;
                let plane = Plane::from_origin_normal(origin, normal);
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "Knife needs a SubD mesh; create one with SubDBox/SubDSphere first".to_string()
                })?;
                let result = subd_knife_cut(&current, &plane).map_err(|e| e.to_string())?;
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("Knife cut last SubD mesh with plane at ({}, {}, {}) normal ({}, {}, {})", origin.x, origin.y, origin.z, normal.x, normal.y, normal.z))
            }
            "softtransform" | "soft_transform" | "subdsofttransform" | "subd_soft_transform" => {
                // `SoftTransform <center x,y,z> <delta x,y,z> [radius]`
                // (or `center=`/`delta=`/`radius=` keys).
                let center = parsed.vec_arg(Some(0), &["center", "centre", "at", "c"])?
                    .unwrap_or(Vec3::zero());
                // Delta is the second vector token unless given by key.
                let delta_from_key = parsed.vec_arg(None, &["delta", "by", "move", "offset"])?;
                let delta = match delta_from_key {
                    Some(d) => Some(d),
                    None => {
                        let vectors: Vec<Vec3> = parsed.pos.iter()
                            .filter(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                            .map(|t| parse_vec3(t, "SoftTransform vector"))
                            .collect::<CliResult<Vec<_>>>()?;
                        vectors.get(1).copied()
                    }
                };
                let delta = delta.ok_or_else(|| "SoftTransform usage: SoftTransform <center x,y,z> <delta x,y,z> [radius]".to_string())?;
                let radius = match kv_num(&parsed, &["radius", "r"])? {
                    Some(r) => r,
                    None => {
                        let number = parsed.pos.iter()
                            .filter(|t| !t.contains(',') && !t.starts_with('[') && !t.starts_with('('))
                            .next()
                            .map(|t| parse_f64(t, "SoftTransform radius"))
                            .transpose()?;
                        number.unwrap_or(2.0)
                    }
                };
                require_positive("SoftTransform radius", radius)?;
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "SoftTransform needs a SubD mesh; create one with SubDBox/SubDSphere/SubDPlane first".to_string()
                })?;
                let result = subd_soft_transform(&current, center, radius, delta);
                if let Some(last) = self.subd_meshes.last_mut() {
                    *last = result;
                }
                self.refresh_last_subd_display();
                Ok(format!("SoftTransform moved last SubD mesh around ({}, {}, {}) radius={radius} by ({}, {}, {})", center.x, center.y, center.z, delta.x, delta.y, delta.z))
            }
            "subdellipsoid" | "subd_ellipsoid" => {
                // `SubDEllipsoid [rx] [ry] [rz] [center x,y,z]`
                let rx = parsed.num(0, &["rx", "x"], 3.0)?;
                let ry = parsed.num(1, &["ry", "y"], 2.0)?;
                let rz = parsed.num(2, &["rz", "z"], 1.5)?;
                let center = parsed.center(3)?;
                require_positive("SubDEllipsoid rx", rx)?;
                require_positive("SubDEllipsoid ry", ry)?;
                require_positive("SubDEllipsoid rz", rz)?;
                let mesh = subd_ellipsoid(center, Vec3::new(rx, ry, rz))
                    .map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDEllipsoid '{name}' radii=({rx}, {ry}, {rz}) ({faces} faces)"))
            }
            "subdtruncatedcone" | "subd_truncated_cone" => {
                // `SubDTruncatedCone [r_bottom] [r_top] [height] [sides] [height_segs]`
                let r_bottom = parsed.num(0, &["r_bottom", "radius_bottom", "bottom"], 3.0)?;
                let r_top = parsed.num(1, &["r_top", "radius_top", "top"], 1.5)?;
                let height = parsed.num(2, &["height", "h"], 3.0)?;
                let sides = subd_seg(&parsed, 3, &["sides", "segments", "segment_count"], 12)?;
                let height_segs = subd_seg(&parsed, 4, &["height_segs", "z_segs"], 2)?;
                require_positive("SubDTruncatedCone r_bottom", r_bottom)?;
                if !r_top.is_finite() || r_top < 0.0 {
                    return Err("SubDTruncatedCone r_top must be finite and >= 0".to_string());
                }
                require_positive("SubDTruncatedCone height", height)?;
                let mesh = subd_truncated_cone(Vec3::zero(), r_bottom, r_top, height, sides, height_segs)
                    .map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created SubDTruncatedCone '{name}' r_bottom={r_bottom} r_top={r_top} h={height} sides={sides} ({faces} faces)"))
            }
            "sweep2subd" | "sweep2_subd" | "sweep2" => {
                // `Sweep2SubD` sweeps a profile along a rail guided by a
                // second rail. With 3+ scene curves the last three are
                // rail, guide rail and profile (in creation order);
                // fewer curves fall back to synthetic guide/profile data.
                let square_at = |c: Vec3| {
                    vec![
                        c + Vec3::new(-0.5, -0.5, 0.0),
                        c + Vec3::new(0.5, -0.5, 0.0),
                        c + Vec3::new(0.5, 0.5, 0.0),
                        c + Vec3::new(-0.5, 0.5, 0.0),
                    ]
                };
                let curve_points: Vec<Vec<Vec3>> = self
                    .curves
                    .iter()
                    .map(|c| c.points.clone())
                    .filter(|p| p.len() >= 2)
                    .collect();
                let (rail, guide, profile) = match curve_points.len() {
                    0 => (
                        vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
                        vec![Vec3::new(0.0, 2.0, 0.0), Vec3::new(5.0, 2.0, 0.0), Vec3::new(10.0, 2.0, 0.0)],
                        square_at(Vec3::zero()),
                    ),
                    1 => {
                        let rail = curve_points[0].clone();
                        let guide: Vec<Vec3> = rail.iter().map(|p| *p + Vec3::new(0.0, 2.0, 0.0)).collect();
                        let profile = square_at(rail[0]);
                        (rail, guide, profile)
                    }
                    2 => {
                        let rail = curve_points[1].clone();
                        let profile = square_at(rail[0]);
                        (rail, curve_points[0].clone(), profile)
                    }
                    _ => {
                        let n = curve_points.len();
                        (curve_points[n - 3].clone(), curve_points[n - 2].clone(), curve_points[n - 1].clone())
                    }
                };
                let mesh = subd_sweep2(&rail, &guide, &profile).map_err(|e| e.to_string())?;
                let name = mesh.name.clone();
                let faces = mesh.face_count();
                self.push_subd_mesh(mesh);
                Ok(format!("Created Sweep2SubD '{name}' rail={}pts guide={}pts profile={}pts ({faces} faces)", rail.len(), guide.len(), profile.len()))
            }
            "radiate" | "subdradiate" | "subd_radiate" => {
                // `Radiate [copies] [total_angle_deg] [center x,y,z] [axis x,y,z]`:
                // fans copies of the last SubD mesh around an axis.
                let copies_raw = parsed.num(0, &["copies", "count", "n"], 4.0)?;
                let angle_deg = parsed.num(1, &["angle", "total_angle", "degrees"], 360.0)?;
                let center = parsed.center(2)?;
                let axis = parsed
                    .vec_arg(Some(3), &["axis"])?
                    .unwrap_or(Vec3::unit_z());
                if !copies_raw.is_finite() || copies_raw < 1.0 || copies_raw > 64.0 || !angle_deg.is_finite() {
                    return Err("Radiate usage: Radiate [copies 1..=64] [total_angle_deg] [center x,y,z] [axis x,y,z]".to_string());
                }
                let current = self.subd_meshes.last().cloned().ok_or_else(|| {
                    "Radiate needs a SubD mesh; create one with SubDBox/SubDEllipsoid first".to_string()
                })?;
                let before = current.vertices.len();
                let result = subd_radiate(&current, center, axis, copies_raw as usize, angle_deg.to_radians())
                    .map_err(|e| e.to_string())?;
                let after = result.vertices.len();
                let name = result.name.clone();
                self.push_subd_mesh(result);
                Ok(format!("Radiate created '{name}' with {} copies ({angle_deg} deg, {before} -> {after} vertices)", copies_raw as usize))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
