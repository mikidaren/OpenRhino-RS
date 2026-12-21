//! Panel nurbs node evaluators.
use crate::{graph::NodeInstance, types::PinValue};
use crate::evaluator::Evaluator;
use super::color_channel;
use crate::evaluator::{clamp_usize,finite_or,positive_or,nurbs_subd::curve_to_nurbs};
use tomo_geom::{Curve,CurveKind,TriMesh,Vec3};
use tomo_nurbs::{nurbs_fillet_corner,nurbs_offset_planar_curve,nurbs_surface_curvature,nurbs_surface_iso_curve,offset_surface_shell,panelize_diagrid,panelize_diagrid_brep,panelize_hex_grid,panelize_louvers,panelize_quad_grid,surface_from_grid,BrepFace,BrepSolid,NurbsCurve,NurbsSurface};

/// Samples a NURBS curve back into a blueprint (`CurveKind::Nurbs`)
/// curve at `samples` evenly spaced parameters (at least 2).
fn sample_nurbs_curve(curve: &NurbsCurve, samples: usize) -> Curve {
    let n = samples.max(2);
    let (u0, u1) = curve.domain();
    let points: Vec<Vec3> = (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            curve.evaluate(u0 + (u1 - u0) * t)
        })
        .collect();
    Curve {
        points,
        closed: curve.closed,
        kind: CurveKind::Nurbs,
    }
}

/// The empty curve returned alongside a warning by the `nurbs.*`
/// curve nodes when their input cannot be processed.
fn empty_nurbs_curve() -> Curve {
    Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Nurbs,
    }
}

impl<'a> Evaluator<'a> {
    /// Lifts the node's `curves` input to NURBS curves and lofts them
    /// into one surface. Warns and returns `None` when fewer than two
    /// non-empty curves survive the lift.
    fn loft_surface_for_panel(&mut self, node: &NodeInstance) -> Option<NurbsSurface> {
        let curves = self.in_curve_list(node, "curves");
        let sections: Vec<NurbsCurve> = curves.iter().filter_map(curve_to_nurbs).collect();
        if sections.len() < 2 {
            self.diagnose(
                Some(&node.id),
                "warning",
                format!(
                    "{}: at least two non-empty curves are required to loft a surface.",
                    node.kind
                ),
            );
            return None;
        }
        Some(NurbsSurface::loft(&sections))
    }

    /// Builds a NURBS surface directly from the rectangular grid of
    /// control points given by the node's `curves` input (one curve
    /// per row, via `surface_from_grid`). Warns and returns `None`
    /// when fewer than two curves, or curves of unequal length (< 2
    /// points), are supplied.
    fn grid_surface_for_nurbs(&mut self, node: &NodeInstance) -> Option<NurbsSurface> {
        let curves: Vec<Curve> = self
            .in_curve_list(node, "curves")
            .into_iter()
            .filter(|curve| !curve.points.is_empty())
            .collect();
        if curves.len() >= 2
            && curves
                .iter()
                .all(|curve| curve.points.len() == curves[0].points.len())
            && curves[0].points.len() >= 2
        {
            let grid: Vec<Vec<Vec3>> = curves.iter().map(|curve| curve.points.clone()).collect();
            match surface_from_grid(&grid, 3, 3) {
                Ok(surface) => Some(surface),
                Err(error) => {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        format!(
                            "{}: could not build a grid surface from the curves ({error}).",
                            node.kind
                        ),
                    );
                    None
                }
            }
        } else {
            self.diagnose(
                Some(&node.id),
                "warning",
                format!(
                    "{}: at least two curves with equal, non-zero point counts \
                     are required to build a grid surface.",
                    node.kind
                ),
            );
            None
        }
    }

    pub(super) fn compute_panel_nurbs(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>> {
        let outputs = match node.kind.as_str() {
            "arch.glass_curtain" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let mullion_w = positive_or(self.in_f64(node, "mullion_w"), 0.08);
                let mullion_d = positive_or(self.in_f64(node, "mullion_d"), 0.15);
                let glass_opacity = finite_or(self.in_f64(node, "glass_opacity"), 0.42);
                let glass_color = [
                    color_channel(self.in_f64(node, "glass_r"), 148.0),
                    color_channel(self.in_f64(node, "glass_g"), 198.0),
                    color_channel(self.in_f64(node, "glass_b"), 228.0),
                ];
                let frame_color = [
                    color_channel(self.in_f64(node, "frame_r"), 52.0),
                    color_channel(self.in_f64(node, "frame_g"), 58.0),
                    color_channel(self.in_f64(node, "frame_b"), 66.0),
                ];
                let curves: Vec<Curve> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .filter(|curve| !curve.points.is_empty())
                    .collect();
                // Prefer a control-point grid surface when every curve
                // shares one point count; otherwise fall back to lofting.
                let grid_surface = if curves.len() >= 2
                    && curves
                        .iter()
                        .all(|curve| curve.points.len() == curves[0].points.len())
                    && curves[0].points.len() >= 2
                {
                    let grid: Vec<Vec<Vec3>> =
                        curves.iter().map(|curve| curve.points.clone()).collect();
                    surface_from_grid(&grid, 3, 3).ok()
                } else {
                    None
                };
                let surface = match grid_surface {
                    Some(surface) => Some(surface),
                    None => self.loft_surface_for_panel(node),
                };
                let (frames, glass) = match surface {
                    Some(surface) => {
                        panelize_quad_grid(&surface, u_divs, v_divs, mullion_w, mullion_d, true)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                let frames = frames.with_color(frame_color).with_pbr(1.0, 0.28, 0.65);
                let glass =
                    glass
                        .with_color(glass_color)
                        .with_pbr(glass_opacity as f32, 0.08, 0.08);
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            // ---- Panelization on a lofted NURBS surface ----------------
            "panel.shell" => {
                let thickness = positive_or(self.in_f64(node, "thickness"), 0.6);
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                // Accepted for catalog compatibility; `NurbsSurface::loft`
                // picks its v-degree internally from the section count.
                let degree_v = clamp_usize(self.in_i64(node, "degree_v"), 1, 3);
                let _ = degree_v;
                match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        let mesh = offset_surface_shell(&surf, thickness, u_divs, v_divs);
                        // Exact B-Rep of the same shell: trimming the lofted
                        // surface over its natural boundary and offsetting it
                        // keeps every skin exact NURBS for STEP export.
                        let brep = match BrepFace::trimmed(surf.clone(), None, &[], 8) {
                            Ok(face) => BrepSolid::offset_trimmed_shell(
                                &face,
                                thickness,
                                "PanelShell",
                            )
                            .unwrap_or(BrepSolid {
                                name: "PanelShell".to_string(),
                                faces: vec![face],
                                closed: false,
                            }),
                            Err(_) => BrepSolid::from_surface(surf, "PanelShell"),
                        };
                        vec![
                            ("geometry".to_string(), PinValue::Geometry(mesh)),
                            ("brep".to_string(), PinValue::Brep(brep)),
                        ]
                    }
                    None => vec![
                        ("geometry".to_string(), PinValue::Geometry(TriMesh::new(""))),
                        (
                            "brep".to_string(),
                            PinValue::Brep(BrepSolid {
                                name: "PanelShell".to_string(),
                                faces: Vec::new(),
                                closed: false,
                            }),
                        ),
                    ],
                }
            }
            "panel.diagrid_brep" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 2, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 2, 128);
                let strut_w = positive_or(self.in_f64(node, "strut_w"), 0.12);
                let strut_d = positive_or(self.in_f64(node, "strut_d"), 0.18);
                let inset_glass = finite_or(self.in_f64(node, "inset_glass"), 0.04).max(0.0);
                // Accept a B-Rep face or a bare NurbsSurface on the `brep`
                // pin; a NurbsSurface wraps into a single full-domain face.
                let face = match self.resolve_input(node, "brep") {
                    PinValue::Brep(solid) => solid.faces.first().cloned(),
                    PinValue::BrepList(list) => {
                        list.first().and_then(|solid| solid.faces.first().cloned())
                    }
                    PinValue::NurbsSurface(surface) => {
                        BrepFace::trimmed(surface, None, &[], 8).ok()
                    }
                    _ => None,
                };
                match face {
                    Some(face) => {
                        let (frame_breps, glass_breps, frames, glass) = panelize_diagrid_brep(
                            &face,
                            u_divs,
                            v_divs,
                            strut_w,
                            strut_d,
                            inset_glass,
                        );
                        vec![
                            (
                                "frames_brep".to_string(),
                                PinValue::BrepList(frame_breps),
                            ),
                            ("glass_brep".to_string(), PinValue::BrepList(glass_breps)),
                            ("frames".to_string(), PinValue::Geometry(frames)),
                            ("glass".to_string(), PinValue::Geometry(glass)),
                        ]
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "panel.diagrid_brep: brep must carry a B-Rep face or a \
                             NurbsSurface."
                                .to_string(),
                        );
                        vec![
                            ("frames_brep".to_string(), PinValue::BrepList(Vec::new())),
                            ("glass_brep".to_string(), PinValue::BrepList(Vec::new())),
                            ("frames".to_string(), PinValue::Geometry(TriMesh::new(""))),
                            ("glass".to_string(), PinValue::Geometry(TriMesh::new(""))),
                        ]
                    }
                }
            }
            "panel.quad_grid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let frame_w = positive_or(self.in_f64(node, "frame_w"), 0.18);
                let frame_d = positive_or(self.in_f64(node, "frame_d"), 0.25);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_quad_grid(&surf, u_divs, v_divs, frame_w, frame_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.diagrid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let strut_w = positive_or(self.in_f64(node, "strut_w"), 0.22);
                let strut_d = positive_or(self.in_f64(node, "strut_d"), 0.32);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_diagrid(&surf, u_divs, v_divs, strut_w, strut_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.hex_grid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let frame_w = positive_or(self.in_f64(node, "frame_w"), 0.20);
                let frame_d = positive_or(self.in_f64(node, "frame_d"), 0.28);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_hex_grid(&surf, u_divs, v_divs, frame_w, frame_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.louvers" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let blade_d = positive_or(self.in_f64(node, "blade_d"), 0.65);
                let blade_t = positive_or(self.in_f64(node, "blade_t"), 0.06);
                let open_angle_deg = finite_or(self.in_f64(node, "open_angle_deg"), 35.0);
                let along_u = self.in_bool(node, "along_u");
                let mesh = match self.loft_surface_for_panel(node) {
                    Some(surf) => panelize_louvers(
                        &surf,
                        u_divs,
                        v_divs,
                        blade_d,
                        blade_t,
                        open_angle_deg.to_radians(),
                        along_u,
                    ),
                    None => TriMesh::new(""),
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- NURBS engineering curves & surface samples ----------
            "nurbs.fillet_corner" => {
                let p0 = self.in_vec3(node, "p0");
                let corner = self.in_vec3(node, "corner");
                let p1 = self.in_vec3(node, "p1");
                let radius = finite_or(self.in_f64(node, "radius"), 1.0);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match nurbs_fillet_corner(p0, corner, p1, radius) {
                    Some((t0, t1, arc)) => vec![
                        (
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&arc, samples)),
                        ),
                        ("t0".to_string(), PinValue::Vec3(t0)),
                        ("t1".to_string(), PinValue::Vec3(t1)),
                    ],
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!(
                                "nurbs.fillet_corner: cannot fillet this corner with \
                                 radius {radius} (degenerate/collinear segments or the \
                                 tangent length exceeds a segment); returning an empty \
                                 curve with t0 = t1 = corner."
                            ),
                        );
                        vec![
                            ("curve".to_string(), PinValue::Curve(empty_nurbs_curve())),
                            ("t0".to_string(), PinValue::Vec3(corner)),
                            ("t1".to_string(), PinValue::Vec3(corner)),
                        ]
                    }
                }
            }
            "nurbs.offset_curve" => {
                let curve = self.in_curve(node, "curve");
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match curve_to_nurbs(&curve) {
                    Some(nurbs) => {
                        let offset = nurbs_offset_planar_curve(&nurbs, distance, samples);
                        vec![(
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&offset, samples)),
                        )]
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.offset_curve: input curve has fewer than two \
                             finite points; returning an empty curve."
                                .to_string(),
                        );
                        vec![("curve".to_string(), PinValue::Curve(empty_nurbs_curve()))]
                    }
                }
            }
            "nurbs.iso_curve" => {
                let along_u = self.in_bool(node, "along_u");
                let param = finite_or(self.in_f64(node, "param"), 0.5);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match self.grid_surface_for_nurbs(node) {
                    Some(surface) => {
                        let iso = nurbs_surface_iso_curve(&surface, along_u, param, samples);
                        vec![(
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&iso, samples)),
                        )]
                    }
                    None => {
                        vec![("curve".to_string(), PinValue::Curve(empty_nurbs_curve()))]
                    }
                }
            }
            "nurbs.curvature_sample" => {
                let u = finite_or(self.in_f64(node, "u"), 0.5);
                let v = finite_or(self.in_f64(node, "v"), 0.5);
                match self.grid_surface_for_nurbs(node) {
                    Some(surface) => {
                        let sample = nurbs_surface_curvature(&surface, u, v);
                        vec![
                            ("point".to_string(), PinValue::Vec3(sample.point)),
                            ("normal".to_string(), PinValue::Vec3(sample.normal)),
                            ("gaussian".to_string(), PinValue::Float(sample.gaussian)),
                            ("mean".to_string(), PinValue::Float(sample.mean)),
                        ]
                    }
                    None => vec![
                        ("point".to_string(), PinValue::Vec3(Vec3::zero())),
                        (
                            "normal".to_string(),
                            PinValue::Vec3(Vec3::new(0.0, 0.0, 1.0)),
                        ),
                        ("gaussian".to_string(), PinValue::Float(0.0)),
                        ("mean".to_string(), PinValue::Float(0.0)),
                    ],
                }
            }
            _ => return None,
        };
        Some(outputs)
    }
}
