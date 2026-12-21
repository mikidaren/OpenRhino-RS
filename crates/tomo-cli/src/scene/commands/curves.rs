//! Curves command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_curves(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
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
            "elmo" => {
                // `Elmo [target_cps] [degree] [smooth_weight]` rebuilds the
                // last NURBS curve.
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "Elmo needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let target_raw = parsed.num(0, &["cps", "count", "control_points", "points", "target"], current.control_points.len() as f64)?;
                let degree_raw = parsed.num(1, &["degree", "deg"], current.degree as f64)?;
                let smooth = parsed.num(2, &["smooth", "weight", "smooth_weight"], 0.0)?;
                if !target_raw.is_finite() || target_raw < 2.0 || !degree_raw.is_finite() || degree_raw < 1.0 {
                    return Err("Elmo usage: Elmo [target_cps>=2] [degree>=1] [smooth_weight]".to_string());
                }
                let rebuilt = elmo_rebuild_curve(&current, target_raw as usize, degree_raw as usize, smooth)
                    .map_err(|e| e.to_string())?;
                let cps = rebuilt.control_points.len();
                let degree = rebuilt.degree;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = rebuilt;
                }
                Ok(format!("Elmo rebuilt last NURBS curve with {cps} control point(s) degree={degree} smooth={smooth}"))
            }
            "inflatecrv" | "inflate_crv" | "inflatecurve" | "inflate_curve" => {
                // `InflateCrv [amount]` offsets the last NURBS curve in its plane.
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "InflateCrv needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let amount = parsed.num(0, &["amount", "dist", "distance", "offset"], 0.5)?;
                let inflated = inflate_curve_2d(&current, amount).map_err(|e| e.to_string())?;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = inflated;
                }
                Ok(format!("InflateCrv inflated last NURBS curve by {amount}"))
            }
            "stretchcrv" | "stretch_crv" | "stretchcurve" | "stretch_curve" => {
                // `StretchCrv [target_length] [start|end]` (end is default).
                let current = self.nurbs_curves.last().cloned().ok_or_else(|| {
                    "StretchCrv needs a NURBS curve; create one with Line/Circle/Rectangle first".to_string()
                })?;
                let from_end = if parsed.has_token(&["start"]) || parsed.kv.get("from").map(|v| v.eq_ignore_ascii_case("start")).unwrap_or(false) {
                    false
                } else {
                    true
                };
                let default_len = current.approximate_length(65) * 1.5;
                let target_len = parsed.num(0, &["length", "target", "target_len", "len"], default_len)?;
                require_positive("StretchCrv target length", target_len)?;
                let stretched = stretch_curve(&current, from_end, target_len).map_err(|e| e.to_string())?;
                if let Some(last) = self.nurbs_curves.last_mut() {
                    *last = stretched;
                }
                Ok(format!("StretchCrv stretched last NURBS curve to length {target_len} from {}", if from_end { "end" } else { "start" }))
            }
            "catenary" => {
                // `Catenary [start x,y,z] [end x,y,z] [length] [samples]`
                let start = parsed
                    .vec_arg(Some(0), &["start", "from", "p1"])?
                    .unwrap_or(Vec3::new(-5.0, 0.0, 0.0));
                let end = parsed
                    .vec_arg(Some(1), &["end", "to", "p2"])?
                    .unwrap_or(Vec3::new(5.0, 0.0, 0.0));
                let length = parsed.num(2, &["length", "len"], 14.0)?;
                let samples_raw = parsed.num(3, &["samples", "sample_count"], 24.0)?;
                require_positive("Catenary length", length)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Catenary usage: Catenary [start x,y,z] [end x,y,z] [length] [samples>=2]".to_string());
                }
                let curve = nurbs_catenary(start, end, length, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Catenary from ({}, {}, {}) to ({}, {}, {}) length={length} ({points} points)", start.x, start.y, start.z, end.x, end.y, end.z))
            }
            "parabola" => {
                // `Parabola [vertex x,y,z] [focus x,y,z] [extent] [samples]`
                let vertex = parsed
                    .vec_arg(Some(0), &["vertex", "at", "origin"])?
                    .unwrap_or(Vec3::zero());
                let focus = parsed
                    .vec_arg(Some(1), &["focus"])?
                    .unwrap_or(Vec3::new(0.0, 0.0, 2.0));
                let extent = parsed.num(2, &["extent", "size"], 6.0)?;
                let samples_raw = parsed.num(3, &["samples", "sample_count"], 24.0)?;
                require_positive("Parabola extent", extent)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Parabola usage: Parabola [vertex x,y,z] [focus x,y,z] [extent] [samples>=2]".to_string());
                }
                let curve = nurbs_parabola(vertex, focus, extent, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Parabola vertex=({:.3}, {:.3}, {:.3}) extent={extent} ({points} points)", vertex.x, vertex.y, vertex.z))
            }
            "hyperbola" => {
                // `Hyperbola [center x,y,z] [a] [b] [extent] [samples]`
                let center = parsed.center(0)?;
                let a = parsed.num(1, &["a", "semi_major"], 4.0)?;
                let b = parsed.num(2, &["b", "semi_minor"], 2.0)?;
                let extent = parsed.num(3, &["extent"], 1.2)?;
                let samples_raw = parsed.num(4, &["samples", "sample_count"], 24.0)?;
                require_positive("Hyperbola a", a)?;
                require_positive("Hyperbola b", b)?;
                require_positive("Hyperbola extent", extent)?;
                if !samples_raw.is_finite() || samples_raw < 2.0 {
                    return Err("Hyperbola usage: Hyperbola [center x,y,z] [a] [b] [extent] [samples>=2]".to_string());
                }
                let curve = nurbs_hyperbola(center, a, b, extent, samples_raw as usize)
                    .map_err(|e| e.to_string())?;
                let points = self.push_sampled_nurbs_curve(curve);
                Ok(format!("Created Hyperbola centre=({:.3}, {:.3}, {:.3}) a={a} b={b} extent={extent} ({points} points)", center.x, center.y, center.z))
            }
            "curveboolean2d" | "curve_boolean_2d" | "curveboolean" => {
                // `CurveBoolean2D [union|difference|intersection|xor]`
                // (also `operation=`/`op=`) over the last two curves;
                // falls back to overlapping 4x4 squares when fewer exist.
                let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Curve {
                    points: vec![
                        Vec3::new(x0, y0, 0.0),
                        Vec3::new(x1, y0, 0.0),
                        Vec3::new(x1, y1, 0.0),
                        Vec3::new(x0, y1, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                };
                let op_word = parsed
                    .kv
                    .get("operation")
                    .or_else(|| parsed.kv.get("op"))
                    .cloned()
                    .unwrap_or_else(|| {
                        parsed
                            .pos
                            .first()
                            .map(|t| t.to_ascii_lowercase())
                            .unwrap_or_else(|| "union".to_string())
                    });
                let (op, op_name) = match op_word.as_str() {
                    "difference" | "diff" | "subtract" | "minus" => {
                        (CurveBool2DOp::Difference, "difference")
                    }
                    "intersection" | "intersect" | "and" => {
                        (CurveBool2DOp::Intersection, "intersection")
                    }
                    "xor" | "symmetric_difference" => (CurveBool2DOp::Xor, "xor"),
                    _ => (CurveBool2DOp::Union, "union"),
                };
                let usable: Vec<Curve> = self
                    .curves
                    .iter()
                    .filter(|c| c.points.len() >= 3)
                    .cloned()
                    .collect();
                let (curve_a, curve_b) = if usable.len() >= 2 {
                    (
                        usable[usable.len() - 2].clone(),
                        usable[usable.len() - 1].clone(),
                    )
                } else if usable.len() == 1 {
                    (usable[0].clone(), rect(2.0, 2.0, 6.0, 6.0))
                } else {
                    (rect(0.0, 0.0, 4.0, 4.0), rect(2.0, 2.0, 6.0, 6.0))
                };
                let result = curve_boolean_2d(&curve_a, &curve_b, op);
                let area: f64 = result
                    .iter()
                    .map(|c| {
                        let mut s = 0.0;
                        for i in 0..c.points.len() {
                            let p = c.points[i];
                            let q = c.points[(i + 1) % c.points.len()];
                            s += p.x * q.y - q.x * p.y;
                        }
                        (0.5 * s).abs()
                    })
                    .sum();
                let count = result.len();
                self.curves.extend(result);
                Ok(format!(
                    "Created CurveBoolean2D operation={op_name} with {count} curve(s) area={area}"
                ))
            }
            "offsetmiter2d" | "offset_miter_2d" | "offset2dmiter" => {
                // `OffsetMiter2D [distance] [miter_limit]` over the last
                // curve (a 4x4 square fallback on an empty document).
                let distance = parsed.num(0, &["distance", "dist", "d"], 0.5)?;
                let miter_limit = parsed.num(1, &["miter_limit", "limit", "miter"], 4.0)?;
                let source = self.curves.last().cloned().unwrap_or_else(|| Curve {
                    points: vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(4.0, 0.0, 0.0),
                        Vec3::new(4.0, 4.0, 0.0),
                        Vec3::new(0.0, 4.0, 0.0),
                    ],
                    closed: true,
                    kind: CurveKind::Polyline,
                });
                let offset = curve_offset_2d_miter(&source, distance, miter_limit);
                self.curves.push(offset);
                Ok(format!(
                    "Created OffsetMiter2D distance={distance} miter_limit={miter_limit}"
                ))
            }
            "extend" | "extendcrv" | "extend_curve" => {
                let distance = parsed.num(0, &["distance", "dist", "by", "amount"], 1.0)?;
                let curve = self.curves.last_mut().ok_or_else(|| {
                    "Extend needs a curve; create one with Line/Circle first".to_string()
                })?;
                if curve.points.len() < 2 {
                    return Err("Extend: last curve has fewer than two points".to_string());
                }
                let end = *curve.points.last().unwrap();
                let prev = curve.points[curve.points.len() - 2];
                let d = end - prev;
                let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
                if len <= 0.0 || !len.is_finite() {
                    return Err("Extend: last curve segment has zero length".to_string());
                }
                let new_point = end + d * (distance / len);
                curve.points.push(new_point);
                Ok(format!(
                    "Extend: extended last curve by {distance} to ({}, {}, {})",
                    new_point.x, new_point.y, new_point.z
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
