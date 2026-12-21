//! Drafting section command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_drafting_section(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "contour" => {
                // `Contour <spacing> [nx,ny,nz]` sections every mesh with
                // planes perpendicular to the normal and stores the loops.
                let spacing = parsed.num(0, &["spacing", "step", "distance"], 1.0)?;
                if !spacing.is_finite() || spacing <= 0.0 {
                    return Err(
                        "Contour usage: Contour <spacing> [nx,ny,nz]".to_string()
                    );
                }
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis", "dir", "direction"])?
                    .unwrap_or(Vec3::unit_z());
                let curves = contour_meshes(&self.meshes, Vec3::zero(), normal, spacing);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created {count} contour curve(s) at spacing {spacing}"
                ))
            }
            "section" => {
                // `Section <px,py,pz> [nx,ny,nz]` slices every mesh with
                // one plane through the point with the given normal.
                let origin = parsed.vec_at(0, "Section plane origin")?;
                let normal = parsed
                    .vec_arg(Some(1), &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let plane = Plane::from_origin_normal(origin, normal);
                let curves = section_meshes(&self.meshes, &plane);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created {count} section curve(s) through ({}, {}, {})",
                    origin.x, origin.y, origin.z
                ))
            }
            "silhouette" => {
                // `Silhouette [vx,vy,vz]` keeps crease, boundary and
                // front/back facing edges for the view direction.
                let view_dir = parsed
                    .vec_arg(Some(0), &["view", "dir", "direction", "from"])?
                    .unwrap_or(Vec3::unit_z());
                let edges = silhouette_edges(&self.meshes, view_dir);
                let count = edges.len();
                for (start, end) in edges {
                    self.curves.push(Curve::line(start, end));
                }
                Ok(format!("Created {count} silhouette edge(s)"))
            }
            "clippingdrawing" | "clipping_drawing" => {
                // `ClippingDrawing [origin] [normal] [depth] [out.svg]`
                // (also `origin=`/`normal=`/`depth=`/`out=`/`name=` keys).
                if self.meshes.is_empty() {
                    return Err("ClippingDrawing needs a mesh; create one with Box/Sphere first".to_string());
                }
                let mut origin = parsed.vec_arg(None, &["origin", "at", "o"])?
                    .unwrap_or(Vec3::zero());
                let mut normal = parsed.vec_arg(None, &["normal", "n", "axis"])?
                    .unwrap_or(Vec3::unit_z());
                let mut depth = kv_num(&parsed, &["depth", "d"])?;
                let mut out_path = parsed.kv.get("out").cloned();
                let mut vectors: Vec<Vec3> = Vec::new();
                for token in &parsed.pos {
                    if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
                        vectors.push(parse_vec3(token, "ClippingDrawing vector")?);
                    } else if let Ok(value) = token.parse::<f64>() {
                        if depth.is_none() {
                            depth = Some(value);
                        }
                    } else if out_path.is_none() {
                        out_path = Some(token.clone());
                    }
                }
                if vectors.len() > 2 {
                    return Err("ClippingDrawing usage: ClippingDrawing [origin x,y,z] [normal x,y,z] [depth] [out.svg]".to_string());
                }
                if vectors.len() >= 1 {
                    if parsed.kv.contains_key("origin") || parsed.kv.contains_key("at") || parsed.kv.contains_key("o") {
                        normal = vectors[0];
                    } else if parsed.kv.contains_key("normal") || parsed.kv.contains_key("n") || parsed.kv.contains_key("axis") {
                        origin = vectors[0];
                    } else {
                        origin = vectors[0];
                    }
                }
                if vectors.len() >= 2 {
                    normal = vectors[1];
                }
                if normal == Vec3::zero() {
                    return Err("ClippingDrawing normal must be a non-zero vector".to_string());
                }
                let depth = depth.unwrap_or(5.0);
                if !depth.is_finite() || depth < 0.0 {
                    return Err("ClippingDrawing usage: ClippingDrawing [origin x,y,z] [normal x,y,z] [depth>=0] [out.svg]".to_string());
                }
                let show_fill = !parsed.has_token(&["nofill", "no_fill"])
                    && !matches!(parsed.kv.get("fill").map(|v| v.to_ascii_lowercase()).as_deref(), Some("false" | "0" | "no" | "off"));
                let name = parsed.kv.get("name").cloned().unwrap_or_else(|| "ClippingDrawing".to_string());
                let section = ClippingSectionPlane {
                    id: name.clone(),
                    name: name.clone(),
                    plane: Plane::from_origin_normal(origin, normal),
                    depth,
                    hatch_pattern: HatchPattern::Parallel { spacing: 1.0, angle_deg: 45.0 },
                    show_fill,
                };
                if let Some(path) = &out_path {
                    let extension = std::path::Path::new(path)
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.to_ascii_lowercase())
                        .unwrap_or_default();
                    if extension != "svg" {
                        return Err(format!("ClippingDrawing out path must end in .svg, got '{extension}'"));
                    }
                }
                let drawing = extract_clipping_drawing(&self.meshes, &section);
                let cut_count = drawing.cut_curves.len();
                let hatch_count = drawing.hatch_segments.len();
                let background = drawing.background_make2d.segments.len();
                self.curves.extend(drawing.cut_curves.clone());
                let mut message = format!("ClippingDrawing '{name}': {cut_count} cut curve(s), {hatch_count} hatch segment(s), {background} background segment(s)");
                if let Some(path) = out_path {
                    let content = export_clipping_drawing_svg(&drawing, 297.0, 210.0);
                    std::fs::write(&path, content).map_err(|e| format!("failed to write ClippingDrawing output {path}: {e}"))?;
                    message.push_str(&format!("; exported to {path}"));
                }
                Ok(message)
            }
            "make2d" => {
                // `Make2D [top|front|right|perspective|4view] [out_path] [hidden]`
                let include_hidden = parsed.kv.contains_key("hidden")
                    || parsed
                        .pos
                        .iter()
                        .any(|token| token.eq_ignore_ascii_case("hidden"));
                let tokens: Vec<&String> = parsed
                    .pos
                    .iter()
                    .filter(|token| !token.eq_ignore_ascii_case("hidden"))
                    .collect();
                let (view, view_name, out_index) = match tokens
                    .first()
                    .map(|token| token.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("top") => (Make2DView::Top, "top", 1),
                    Some("front") => (Make2DView::Front, "front", 1),
                    Some("right") => (Make2DView::Right, "right", 1),
                    Some("perspective") | Some("persp") | Some("3d") => {
                        (Make2DView::Perspective, "perspective", 1)
                    }
                    Some("4view") | Some("quad") | Some("4") => {
                        (Make2DView::FourView, "4view", 1)
                    }
                    _ => (Make2DView::FourView, "4view", 0),
                };
                let result = make_2d_projection(
                    &self.meshes,
                    &self.curves,
                    view,
                    include_hidden,
                );
                let visible = result.segments.iter().filter(|seg| !seg.hidden).count();
                let hidden = result.segments.len() - visible;
                let mut message = format!(
                    "Make2D {view_name}: {visible} visible, {hidden} hidden segment(s)"
                );
                let out_path = tokens
                    .get(out_index)
                    .map(|token| token.to_string())
                    .or_else(|| parsed.kv.get("out").cloned());
                if let Some(path) = out_path {
                    let extension = std::path::Path::new(&path)
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.to_ascii_lowercase())
                        .unwrap_or_default();
                    let content = match extension.as_str() {
                        "svg" => export_make2d_svg(&result, 297.0, 210.0),
                        "dxf" => export_make2d_dxf(&result),
                        other => {
                            return Err(format!(
                                "Make2D out path must end in .svg or .dxf, got '{other}'"
                            ))
                        }
                    };
                    std::fs::write(&path, content).map_err(|e| {
                        format!("failed to write Make2D output {path}: {e}")
                    })?;
                    message.push_str(&format!("; exported to {path}"));
                }
                Ok(message)
            }
            "sectionprops2d" | "section_props_2d" | "sectionprops" => {
                // `SectionProps2D` reports exact section properties of
                // the last curve (a 2x4 rectangle fallback when empty).
                let source = self.curves.last().cloned().unwrap_or_else(|| Curve {
                    points: vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(2.0, 0.0, 0.0),
                        Vec3::new(2.0, 4.0, 0.0),
                        Vec3::new(0.0, 4.0, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                });
                let pts: Vec<[f64; 2]> = source.points.iter().map(|p| [p.x, p.y]).collect();
                let props = cross_section_properties_2d(&pts);
                Ok(format!(
                    "SectionProps2D area={} perimeter={} centroid=({},{}) ixx={} iyy={} ixy={} section_modulus_x={} section_modulus_y={} rx={} ry={}",
                    props.area,
                    props.perimeter,
                    props.centroid[0],
                    props.centroid[1],
                    props.ixx,
                    props.iyy,
                    props.ixy,
                    props.section_modulus_x,
                    props.section_modulus_y,
                    props.rx,
                    props.ry
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
