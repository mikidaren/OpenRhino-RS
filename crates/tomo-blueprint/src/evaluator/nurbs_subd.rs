//! NURBS exact-surface and Rhino SubD pure node evaluators.
//!
//! The NURBS nodes build exact rational geometry with
//! `tomo-nurbs` (`BrepSolid` solids for cylinder/sphere/torus,
//! `NurbsSurface` revolve/loft/sweep1 for curve-driven shapes) and
//! return it tessellated as blueprint `Geometry`. The SubD nodes build
//! control cages with `tomo-subd` and display them either as the
//! flat box-mode cage or as the Catmull-Clark smooth limit surface;
//! `subd.to_nurbs_box` additionally runs the full
//! SubD -> `to_nurbs_patches()` -> bicubic `NurbsSurface` ->
//! `BrepSolid` conversion pipeline.

mod polyline4;

use tomo_geom::{Curve, CurveKind, TriMesh, Vec3};
use tomo_nurbs::{BrepFace, BrepSolid, ControlPoint, NurbsCurve, NurbsSurface};
use tomo_subd::SubDMesh;

use super::{clamp_usize, finite_or, nurbs_curve_to_curve, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

/// Lifts a blueprint curve to an exact `NurbsCurve`.
///
/// Piecewise-straight kinds (`Rectangle`/`Polyline`/`Polygon`/`Line`)
/// lift via [`NurbsCurve::polyline`] so corners stay exact — a cubic
/// interpolant through square corners bulges smoothly outward.
/// Smooth sampled kinds (`Nurbs`/`Circle`/`Arc`/`Helix`) lift via
/// interpolating cubic, falling back to a control-point B-spline.
/// Returns `None` for empty or non-finite curves.
pub(super) fn curve_to_nurbs(curve: &Curve) -> Option<NurbsCurve> {
    if curve.points.len() < 2
        || curve
            .points
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
    {
        return None;
    }
    let piecewise = matches!(
        curve.kind,
        CurveKind::Rectangle | CurveKind::Polyline | CurveKind::Polygon | CurveKind::Line
    );
    if piecewise {
        NurbsCurve::polyline(&curve.points, curve.closed)
            .ok()
            .or_else(|| NurbsCurve::from_control_points(&curve.points, 1, curve.closed).ok())
    } else {
        NurbsCurve::interpolate_cubic(&curve.points, curve.closed)
            .ok()
            .or_else(|| {
                let degree = 3usize.min(curve.points.len() - 1);
                NurbsCurve::from_control_points(&curve.points, degree, curve.closed).ok()
            })
    }
}

/// Check the native graph's extrusion preconditions, before constructing a
/// surface or capped body. This is admission, not a curved shell certificate.
fn checked_blueprint_extrusion(profile: &NurbsCurve, dir: Vec3) -> Result<BrepSolid, &'static str> {
    let direction_length = dir.length();
    if !direction_length.is_finite() || direction_length <= 1e-12 {
        return Err("extrusion direction must be finite and longer than 1e-12 m");
    }
    if !profile.closed {
        return Ok(BrepSolid::from_surface(NurbsSurface::extrude(profile, dir), "Extrude"));
    }

    // Account for roundoff in represented coordinates without projecting the
    // profile. The exact same input control net is used by the cap builder.
    let scale = profile
        .control_points
        .iter()
        .flat_map(|cp| [cp.pos.x.abs(), cp.pos.y.abs(), cp.pos.z.abs()])
        .fold(1.0_f64, f64::max);
    let tol = (64.0 * f64::EPSILON * scale).clamp(1e-12, 1e-6);
    let gap = profile.start_point().distance(profile.end_point());
    if !gap.is_finite() || gap > tol {
        return Err("capped extrusion requires a closed profile without an endpoint gap");
    }

    // Pick two well-separated directions in O(n).  Positive-weight NURBS
    // stay in the affine hull of their controls; checking every control
    // rather than only a few evaluated samples cannot miss a warped span.
    let origin = profile.control_points[0].pos;
    let offsets = || profile.control_points.iter().map(|cp| cp.pos.sub(origin));
    let longest = |a: &Vec3, b: &Vec3| a.length().total_cmp(&b.length());
    let axis = offsets().max_by(longest).unwrap_or_default();
    let span = axis.length();
    if !span.is_finite() || span <= tol {
        return Err("capped extrusion requires a non-degenerate planar control net");
    }
    let unit_axis = axis.scale(1.0 / span);
    let normal = offsets()
        .map(|offset| unit_axis.cross(offset))
        .max_by(longest)
        .unwrap_or_default();
    let width = normal.length();
    if !width.is_finite() || width <= tol {
        return Err("capped extrusion requires a non-degenerate planar control net");
    }
    let unit_normal = normal.scale(1.0 / width);
    if offsets().any(|offset| offset.dot(unit_normal).abs() > tol) {
        return Err("capped extrusion requires a planar control net");
    }
    if dir.dot(unit_normal).abs() <= tol {
        return Err("extrusion direction must leave the profile plane");
    }
    Ok(BrepSolid::extrude_capped(profile, dir))
}

/// SubD display: smooth Catmull-Clark limit surface at `level`, or
/// the flat control cage in box mode.
fn subd_display(mesh: &SubDMesh, level: usize, smooth: bool) -> TriMesh {
    if smooth {
        mesh.to_smooth_trimesh(level)
    } else {
        mesh.to_box_trimesh()
    }
}

/// Parses an optional JSON array of positive weights. Returns
/// `Ok(None)` for an empty/blank string (unit weights).
fn parse_weights_json(text: &str) -> Result<Option<Vec<f64>>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid weights_json: {e}"))?;
    let items = value
        .as_array()
        .ok_or_else(|| "weights_json must be a JSON array of numbers".to_string())?;
    let mut weights = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let weight = item
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(|| format!("weights_json weight {index} must be positive and finite"))?;
        weights.push(weight);
    }
    Ok(Some(weights))
}

/// The first face surface of a solid, honouring its `reversed` flag.
fn first_surface(brep: &BrepSolid) -> Option<NurbsSurface> {
    brep.faces.first().map(|face| {
        if face.reversed {
            face.surface.flip_normal()
        } else {
            face.surface.clone()
        }
    })
}

/// Wraps a trimmed face into an exact offset shell when `thickness`
/// is non-zero, otherwise returns the open single-face solid. A shell
/// that cannot be built (e.g. an untrimmed face) falls back to the
/// plain face so the node still yields usable geometry.
fn shell_or_face(face: BrepFace, thickness: f64, name: &str) -> BrepSolid {
    if thickness.is_finite() && thickness.abs() >= 1e-12 {
        if let Ok(shell) = BrepSolid::offset_trimmed_shell(&face, thickness, name) {
            return shell;
        }
    }
    BrepSolid {
        name: name.to_string(),
        faces: vec![face],
        closed: false,
    }
}

impl<'a> Evaluator<'a> {
    fn warn_empty(&mut self, node: &NodeInstance, message: String) -> TriMesh {
        self.diagnose(Some(&node.id), "warning", message);
        TriMesh::new("")
    }

    fn steps(&mut self, node: &NodeInstance) -> (usize, usize) {
        (
            clamp_usize(self.in_i64(node, "u_steps"), 1, 128),
            clamp_usize(self.in_i64(node, "v_steps"), 1, 128),
        )
    }

    /// Tessellation for `nurbs.loft`: an explicitly supplied (wired or
    /// param) `u_samples`/`v_samples` wins, then an explicitly supplied
    /// `u_steps`/`v_steps`, otherwise the smooth catalog defaults
    /// (28 x 20) carried by the `u_samples`/`v_samples` pins apply.
    /// This keeps legacy graphs that only set `u_steps`/`v_steps`
    /// tessellating exactly as before.
    fn loft_tessellation(&mut self, node: &NodeInstance, dense: bool) -> (usize, usize) {
        let u_samples_explicit = self
            .incoming
            .contains_key(&(node.id.clone(), "u_samples".to_string()))
            || node.params.contains_key("u_samples");
        let u_steps_explicit = self
            .incoming
            .contains_key(&(node.id.clone(), "u_steps".to_string()))
            || node.params.contains_key("u_steps");
        let v_samples_explicit = self
            .incoming
            .contains_key(&(node.id.clone(), "v_samples".to_string()))
            || node.params.contains_key("v_samples");
        let v_steps_explicit = self
            .incoming
            .contains_key(&(node.id.clone(), "v_steps".to_string()))
            || node.params.contains_key("v_steps");
        let u_pin = if u_samples_explicit || !u_steps_explicit { "u_samples" } else { "u_steps" };
        let requested = self.in_i64(node, u_pin);
        // Dense rings need the exact request for validation, not a clamped grid.
        let u = if dense {
            usize::try_from(requested).unwrap_or(0)
        } else {
            clamp_usize(requested, 1, 128)
        };
        let v = if v_samples_explicit || !v_steps_explicit {
            clamp_usize(self.in_i64(node, "v_samples"), 1, 128)
        } else {
            clamp_usize(self.in_i64(node, "v_steps"), 1, 128)
        };
        (u, v)
    }

    fn level(&mut self, node: &NodeInstance) -> usize {
        clamp_usize(self.in_i64(node, "level"), 0, 4)
    }

    /// Explicit `u_samples` x `v_samples` tessellation (falling back to
    /// the catalog defaults carried on those pins).
    fn samples(&mut self, node: &NodeInstance) -> (usize, usize) {
        (
            clamp_usize(self.in_i64(node, "u_samples"), 1, 128),
            clamp_usize(self.in_i64(node, "v_samples"), 1, 128),
        )
    }

    /// Resolves an exact B-Rep pin (`Brep`/`BrepList`/`NurbsSurface`).
    fn in_brep(&mut self, node: &NodeInstance, pin_id: &str) -> Option<BrepSolid> {
        let value = self.resolve_input(node, pin_id);
        super::pin_as_brep(&value)
    }

    /// Standard three-pin surface result shared by `nurbs.sweep2`,
    /// `nurbs.network_srf` and `nurbs.blend_srf`: the exact surface,
    /// an exact B-Rep (an offset shell when `thickness` > 0, otherwise
    /// a single trimmed-able face), and its tessellation.
    fn surface_outputs(
        &mut self,
        surface: Option<NurbsSurface>,
        name: &str,
        thickness: f64,
        u_samples: usize,
        v_samples: usize,
    ) -> Vec<(String, PinValue)> {
        match surface {
            Some(surface) => {
                let brep = if thickness.is_finite() && thickness.abs() >= 1e-12 {
                    // An offset shell needs a trimmed face with UV loops;
                    // wrapping the full parameter rectangle gives the
                    // natural boundary of the surface.
                    match BrepFace::trimmed(surface.clone(), None, &[], 8) {
                        Ok(face) => shell_or_face(face, thickness, name),
                        Err(_) => BrepSolid::from_surface(surface.clone(), name),
                    }
                } else {
                    BrepSolid::from_surface(surface.clone(), name)
                };
                let mesh = brep.tessellate(u_samples, v_samples);
                vec![
                    ("surface".to_string(), PinValue::NurbsSurface(surface)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                ]
            }
            None => {
                let empty = super::empty_brep();
                vec![
                    (
                        "surface".to_string(),
                        PinValue::NurbsSurface(super::empty_nurbs_surface()),
                    ),
                    ("brep".to_string(), PinValue::Brep(empty.clone())),
                    ("geometry".to_string(), PinValue::Geometry(TriMesh::new(""))),
                ]
            }
        }
    }

    pub(super) fn compute_nurbs_subd_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- NURBS exact solids -------------------------------------
            "nurbs.cylinder" => {
                let base = self.in_vec3(node, "base");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let (u_steps, v_steps) = self.steps(node);
                let brep = BrepSolid::cylinder(base, radius, height);
                let mesh = brep.tessellate(u_steps, v_steps);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            "nurbs.sphere" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let (u_steps, v_steps) = self.steps(node);
                let brep = BrepSolid::sphere(center, radius);
                let mesh = brep.tessellate(u_steps, v_steps);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            "nurbs.torus" => {
                let center = self.in_vec3(node, "center");
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let (u_steps, v_steps) = self.steps(node);
                let brep = BrepSolid::torus(center, major_radius, minor_radius);
                let mesh = brep.tessellate(u_steps, v_steps);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            "nurbs.extrude" => {
                let curve = self.in_curve(node, "curve");
                let direction = self.in_vec3(node, "direction");
                let (u_steps, v_steps) = self.steps(node);
                match curve_to_nurbs(&curve) {
                    Some(profile) => {
                        let brep = match checked_blueprint_extrusion(&profile, direction) {
                            Ok(brep) => brep,
                            Err(reason) => {
                                let mesh = self.warn_empty(node, format!("nurbs.extrude: {reason}."));
                                return Some(vec![
                                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                                    ("brep".to_string(), PinValue::Brep(super::empty_brep())),
                                ]);
                            }
                        };
                        let mesh = brep.tessellate(u_steps, v_steps);
                        vec![
                            ("geometry".to_string(), PinValue::Geometry(mesh)),
                            ("brep".to_string(), PinValue::Brep(brep)),
                        ]
                    }
                    None => {
                        let mesh = self.warn_empty(
                            node,
                            "nurbs.extrude: curve must have at least two finite points."
                                .to_string(),
                        );
                        vec![
                            ("geometry".to_string(), PinValue::Geometry(mesh)),
                            ("brep".to_string(), PinValue::Brep(super::empty_brep())),
                        ]
                    }
                }
            }
            // ---- NURBS curve-driven surfaces ----------------------------
            "nurbs.revolve" => {
                let curve = self.in_curve(node, "curve");
                let axis_origin = self.in_vec3(node, "axis_origin");
                let axis_dir = self.in_vec3(node, "axis_dir");
                let angle_deg = finite_or(self.in_f64(node, "angle_deg"), 360.0);
                let (u_steps, v_steps) = self.steps(node);
                let brep = match curve_to_nurbs(&curve) {
                    Some(profile) => {
                        let surface =
                            NurbsSurface::revolve(&profile, axis_origin, axis_dir, angle_deg);
                        BrepSolid::from_surface(surface, "NurbsRevolve")
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.revolve: curve must have at least two finite points."
                                .to_string(),
                        );
                        super::empty_brep()
                    }
                };
                let mesh = brep.tessellate(u_steps, v_steps);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            "nurbs.loft" => {
                let curves = self.in_curve_list(node, "curves");
                let restricted = self.in_bool(node, "polyline4_v1");
                let dense = restricted && curves.first().is_some_and(|c| c.points.len() > 128);
                let (u_steps, v_steps) = self.loft_tessellation(node, dense);
                if restricted {
                    if let Err(reason) = polyline4::check(&curves, u_steps, v_steps) {
                        let mesh = self.warn_empty(node, format!("nurbs.loft polyline4_v1: {reason}"));
                        return Some(vec![
                            ("geometry".to_string(), PinValue::Geometry(mesh)),
                            ("brep".to_string(), PinValue::Brep(super::empty_brep())),
                        ]);
                    }
                }
                let sections: Vec<NurbsCurve> = curves.iter().filter_map(curve_to_nurbs).collect();
                let brep = if sections.len() < 2 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "nurbs.loft: at least two non-empty curves are required.".to_string(),
                    );
                    super::empty_brep()
                } else {
                    BrepSolid::from_surface(NurbsSurface::loft(&sections), "NurbsLoft")
                };
                let mesh = brep.tessellate(u_steps, v_steps);
                if restricted && polyline4::collapsed(&mesh, u_steps, v_steps) {
                    let mesh = self.warn_empty(node,
                        "nurbs.loft polyline4_v1: samples collapse at native precision.".to_string());
                    return Some(vec![
                        ("geometry".to_string(), PinValue::Geometry(mesh)),
                        ("brep".to_string(), PinValue::Brep(super::empty_brep())),
                    ]);
                }
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            "nurbs.sweep1" => {
                let rail = self.in_curve(node, "rail");
                let profile = self.in_curve(node, "profile");
                let (u_steps, v_steps) = self.steps(node);
                let brep = match (curve_to_nurbs(&rail), curve_to_nurbs(&profile)) {
                    (Some(rail), Some(profile)) => BrepSolid::from_surface(
                        NurbsSurface::sweep1(&rail, &profile),
                        "NurbsSweep1",
                    ),
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.sweep1: rail and profile must each have at least two finite points."
                                .to_string(),
                        );
                        super::empty_brep()
                    }
                };
                let mesh = brep.tessellate(u_steps, v_steps);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("brep".to_string(), PinValue::Brep(brep)),
                ]
            }
            // ---- NURBS high-order curves and surfaces -------------------
            "nurbs.curve_high_degree" => {
                // `points_json`/`weights_json` are normally JSON strings,
                // but wired `Vec3List` points / `FloatList` weights carry
                // the same data without serialization.
                let points_result = match self.resolve_input(node, "points_json") {
                    PinValue::Vec3List(points) => Ok(points),
                    PinValue::Curve(curve) => Ok(curve.points),
                    _ => super::curves::parse_points_json(&self.in_string(node, "points_json")),
                };
                let weights_result = match self.resolve_input(node, "weights_json") {
                    PinValue::FloatList(list) => {
                        if list.iter().all(|w| w.is_finite() && *w > 0.0) {
                            Ok(Some(list))
                        } else {
                            Err("weights must be positive and finite".to_string())
                        }
                    }
                    PinValue::Float(value) => Ok(Some(vec![value])),
                    _ => parse_weights_json(&self.in_string(node, "weights_json")),
                };
                let degree = clamp_usize(self.in_i64(node, "degree"), 1, 7);
                let closed = self.in_bool(node, "closed");
                match points_result {
                    Ok(points) if points.len() >= 2 => {
                        let weights = match weights_result {
                            Ok(Some(weights)) if weights.len() == points.len() => weights,
                            Ok(Some(_)) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    "nurbs.curve_high_degree: weights_json length does not match \
                                     points_json; using unit weights."
                                        .to_string(),
                                );
                                vec![1.0; points.len()]
                            }
                            Ok(None) => vec![1.0; points.len()],
                            Err(message) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.curve_high_degree: {message}"),
                                );
                                vec![1.0; points.len()]
                            }
                        };
                        match NurbsCurve::from_weighted_points(&points, &weights, degree, closed) {
                            Ok(nurbs) => {
                                let curve = nurbs_curve_to_curve(&nurbs, 48);
                                vec![
                                    ("nurbs_curve".to_string(), PinValue::NurbsCurve(nurbs)),
                                    ("curve".to_string(), PinValue::Curve(curve)),
                                ]
                            }
                            Err(e) => {
                                let message = format!("nurbs.curve_high_degree: {e}");
                                self.diagnose(Some(&node.id), "warning", message);
                                vec![
                                    (
                                        "nurbs_curve".to_string(),
                                        PinValue::NurbsCurve(super::empty_nurbs_curve()),
                                    ),
                                    ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                                ]
                            }
                        }
                    }
                    Ok(_) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.curve_high_degree: at least two points are required."
                                .to_string(),
                        );
                        vec![
                            (
                                "nurbs_curve".to_string(),
                                PinValue::NurbsCurve(super::empty_nurbs_curve()),
                            ),
                            ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                        ]
                    }
                    Err(message) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("nurbs.curve_high_degree: {message}"),
                        );
                        vec![
                            (
                                "nurbs_curve".to_string(),
                                PinValue::NurbsCurve(super::empty_nurbs_curve()),
                            ),
                            ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                        ]
                    }
                }
            }
            "nurbs.crv_2view" => {
                let plan_curve = self.in_curve(node, "plan_curve");
                let elev_curve = self.in_curve(node, "elev_curve");
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                let result = match (curve_to_nurbs(&plan_curve), curve_to_nurbs(&elev_curve)) {
                    (Some(plan), Some(elev)) => {
                        match tomo_nurbs::nurbs_crv_2view(&plan, &elev, samples) {
                            Ok(nurbs) => Some(nurbs),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.crv_2view: {e}"),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.crv_2view: plan and elevation curves must each have at least \
                             two finite points."
                                .to_string(),
                        );
                        None
                    }
                };
                match result {
                    Some(nurbs) => {
                        let curve = nurbs_curve_to_curve(&nurbs, samples);
                        vec![
                            ("nurbs_curve".to_string(), PinValue::NurbsCurve(nurbs)),
                            ("curve".to_string(), PinValue::Curve(curve)),
                        ]
                    }
                    None => vec![
                        (
                            "nurbs_curve".to_string(),
                            PinValue::NurbsCurve(super::empty_nurbs_curve()),
                        ),
                        ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                    ],
                }
            }
            "nurbs.blend_curves" => {
                let c0 = self.in_curve(node, "c0");
                let c1 = self.in_curve(node, "c1");
                let g2 = self.in_bool(node, "g2");
                let bulge0 = self.in_f64(node, "bulge0");
                let bulge1 = self.in_f64(node, "bulge1");
                let result = match (curve_to_nurbs(&c0), curve_to_nurbs(&c1)) {
                    (Some(a), Some(b)) => {
                        match tomo_nurbs::nurbs_blend_curves(&a, &b, g2, bulge0, bulge1) {
                            Ok(nurbs) => Some(nurbs),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.blend_curves: {e}"),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.blend_curves: c0 and c1 must each have at least two finite \
                             points."
                                .to_string(),
                        );
                        None
                    }
                };
                match result {
                    Some(nurbs) => {
                        let curve = nurbs_curve_to_curve(&nurbs, 64);
                        vec![
                            ("nurbs_curve".to_string(), PinValue::NurbsCurve(nurbs)),
                            ("curve".to_string(), PinValue::Curve(curve)),
                        ]
                    }
                    None => vec![
                        (
                            "nurbs_curve".to_string(),
                            PinValue::NurbsCurve(super::empty_nurbs_curve()),
                        ),
                        ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                    ],
                }
            }
            "nurbs.rebuild_curve" => {
                let curve = self.in_curve(node, "curve");
                let degree = clamp_usize(self.in_i64(node, "degree"), 1, 7);
                let ctrl_count = clamp_usize(self.in_i64(node, "ctrl_count"), 2, 1024);
                let result = match curve_to_nurbs(&curve) {
                    Some(profile) => {
                        match tomo_nurbs::nurbs_rebuild_curve(&profile, degree, ctrl_count) {
                            Ok(nurbs) => Some(nurbs),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.rebuild_curve: {e}"),
                                );
                                None
                            }
                        }
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.rebuild_curve: curve must have at least two finite points."
                                .to_string(),
                        );
                        None
                    }
                };
                match result {
                    Some(nurbs) => {
                        let curve = nurbs_curve_to_curve(&nurbs, 64);
                        vec![
                            ("nurbs_curve".to_string(), PinValue::NurbsCurve(nurbs)),
                            ("curve".to_string(), PinValue::Curve(curve)),
                        ]
                    }
                    None => vec![
                        (
                            "nurbs_curve".to_string(),
                            PinValue::NurbsCurve(super::empty_nurbs_curve()),
                        ),
                        ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                    ],
                }
            }
            "nurbs.perp_frames" => {
                let curve = self.in_curve(node, "curve");
                let count = clamp_usize(self.in_i64(node, "count"), 0, 1024);
                let frames = match curve_to_nurbs(&curve) {
                    Some(profile) => tomo_nurbs::nurbs_perp_frames(&profile, count),
                    None => {
                        if count > 0 {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                "nurbs.perp_frames: curve must have at least two finite points."
                                    .to_string(),
                            );
                        }
                        Vec::new()
                    }
                };
                let mut origins = Vec::with_capacity(frames.len());
                let mut tangents = Vec::with_capacity(frames.len());
                let mut normals = Vec::with_capacity(frames.len());
                let mut binormals = Vec::with_capacity(frames.len());
                for frame in frames {
                    origins.push(frame.origin);
                    tangents.push(frame.tangent);
                    normals.push(frame.normal);
                    binormals.push(frame.binormal);
                }
                vec![
                    ("points".to_string(), PinValue::Vec3List(origins)),
                    ("tangents".to_string(), PinValue::Vec3List(tangents)),
                    ("normals".to_string(), PinValue::Vec3List(normals)),
                    ("binormals".to_string(), PinValue::Vec3List(binormals)),
                ]
            }
            "nurbs.sweep2" => {
                let rail1 = self.in_curve(node, "rail1");
                let rail2 = self.in_curve(node, "rail2");
                let profiles = self.in_curve_list(node, "profiles");
                let (u_samples, v_samples) = self.samples(node);
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.0);
                let surface = match (
                    curve_to_nurbs(&rail1),
                    curve_to_nurbs(&rail2),
                    profiles
                        .iter()
                        .filter_map(curve_to_nurbs)
                        .collect::<Vec<_>>(),
                ) {
                    (Some(rail1), Some(rail2), sections) if !sections.is_empty() => {
                        match NurbsSurface::sweep2(&rail1, &rail2, &sections, v_samples) {
                            Ok(surface) => Some(surface),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.sweep2: {e}"),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.sweep2: rails must be non-empty and at least one profile is \
                             required."
                                .to_string(),
                        );
                        None
                    }
                };
                self.surface_outputs(surface, "NurbsSweep2", thickness, u_samples, v_samples)
            }
            "nurbs.network_srf" => {
                let u_curves = self.in_curve_list(node, "u_curves");
                let v_curves = self.in_curve_list(node, "v_curves");
                let (u_samples, v_samples) = self.samples(node);
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.0);
                let u: Vec<NurbsCurve> = u_curves.iter().filter_map(curve_to_nurbs).collect();
                let v: Vec<NurbsCurve> = v_curves.iter().filter_map(curve_to_nurbs).collect();
                let surface = if u.is_empty() || v.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "nurbs.network_srf: at least one u curve and one v curve are required."
                            .to_string(),
                    );
                    None
                } else {
                    match NurbsSurface::network_srf(&u, &v) {
                        Ok(surface) => Some(surface),
                        Err(e) => {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                format!("nurbs.network_srf: {e}"),
                            );
                            None
                        }
                    }
                };
                self.surface_outputs(surface, "NurbsNetworkSrf", thickness, u_samples, v_samples)
            }
            "nurbs.blend_srf" => {
                let srf_a = self.in_brep(node, "srf_a");
                let srf_b = self.in_brep(node, "srf_b");
                let edge_a = clamp_usize(self.in_i64(node, "edge_a"), 0, 3);
                let edge_b = clamp_usize(self.in_i64(node, "edge_b"), 0, 3);
                let bulge = finite_or(self.in_f64(node, "bulge"), 1.0);
                let g2 = self.in_bool(node, "g2");
                let (u_samples, v_samples) = self.samples(node);
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.0);
                let surface = match (
                    srf_a.as_ref().and_then(first_surface),
                    srf_b.as_ref().and_then(first_surface),
                ) {
                    (Some(a), Some(b)) => {
                        match NurbsSurface::blend_srf(&a, edge_a, &b, edge_b, bulge, g2) {
                            Ok(surface) => Some(surface),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.blend_srf: {e}"),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.blend_srf: srf_a and srf_b must each carry a B-Rep face."
                                .to_string(),
                        );
                        None
                    }
                };
                self.surface_outputs(surface, "NurbsBlendSrf", thickness, u_samples, v_samples)
            }
            "nurbs.planar_trimmed" => {
                let outer_curve = self.in_curve(node, "outer_curve");
                let holes = self.in_curve_list(node, "holes");
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.0);
                let (u_samples, v_samples) = self.samples(node);
                let brep = match curve_to_nurbs(&outer_curve) {
                    Some(outer) => {
                        let holes: Vec<NurbsCurve> =
                            holes.iter().filter_map(curve_to_nurbs).collect();
                        match BrepFace::planar_trimmed(&outer, &holes, u_samples.max(v_samples)) {
                            Ok(face) => Some(shell_or_face(face, thickness, "NurbsPlanarTrimmed")),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.planar_trimmed: {e}"),
                                );
                                None
                            }
                        }
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.planar_trimmed: outer_curve must have at least two finite \
                             points."
                                .to_string(),
                        );
                        None
                    }
                };
                let brep = brep.unwrap_or_else(super::empty_brep);
                let mesh = brep.tessellate(u_samples, v_samples);
                vec![
                    ("brep".to_string(), PinValue::Brep(brep)),
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                ]
            }
            "nurbs.trim_srf" => {
                let surface_brep = self.in_brep(node, "surface");
                let outer_curve = self.in_curve(node, "outer_curve");
                let holes = self.in_curve_list(node, "holes");
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.0);
                let (u_samples, v_samples) = self.samples(node);
                let base = surface_brep.as_ref().and_then(first_surface);
                let brep = match (base, curve_to_nurbs(&outer_curve)) {
                    (Some(surface), Some(outer)) => {
                        let holes: Vec<NurbsCurve> =
                            holes.iter().filter_map(curve_to_nurbs).collect();
                        match BrepFace::trimmed(
                            surface,
                            Some(&outer),
                            &holes,
                            u_samples.max(v_samples),
                        ) {
                            Ok(face) => Some(shell_or_face(face, thickness, "NurbsTrimSrf")),
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.trim_srf: {e}"),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.trim_srf: surface must carry a B-Rep face and outer_curve at \
                             least two finite points."
                                .to_string(),
                        );
                        None
                    }
                };
                let brep = brep.unwrap_or_else(super::empty_brep);
                let mesh = brep.tessellate(u_samples, v_samples);
                vec![
                    ("brep".to_string(), PinValue::Brep(brep)),
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                ]
            }
            "nurbs.project_curve" => {
                let curve = self.in_curve(node, "curve");
                let surface_brep = self.in_brep(node, "surface");
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                let result = match (
                    curve_to_nurbs(&curve),
                    surface_brep.as_ref().and_then(first_surface),
                ) {
                    (Some(profile), Some(surface)) => {
                        let (_uv, pulled) = tomo_nurbs::project_curve_to_surface_uv(
                            &surface, &profile, samples,
                        );
                        Some(pulled)
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.project_curve: curve must have at least two finite points and \
                             surface must carry a B-Rep face."
                                .to_string(),
                        );
                        None
                    }
                };
                match result {
                    Some(nurbs) => {
                        let curve = nurbs_curve_to_curve(&nurbs, samples);
                        vec![
                            ("nurbs_curve".to_string(), PinValue::NurbsCurve(nurbs)),
                            ("curve".to_string(), PinValue::Curve(curve)),
                        ]
                    }
                    None => vec![
                        (
                            "nurbs_curve".to_string(),
                            PinValue::NurbsCurve(super::empty_nurbs_curve()),
                        ),
                        ("curve".to_string(), PinValue::Curve(super::empty_curve())),
                    ],
                }
            }
            "nurbs.offset_shell" => {
                let source = self.in_brep(node, "brep");
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.5);
                let (u_samples, v_samples) = self.samples(node);
                let brep = match source.as_ref().and_then(|brep| brep.faces.first()) {
                    Some(face) => {
                        match BrepSolid::offset_trimmed_shell(face, thickness, "NurbsOffsetShell") {
                            Ok(shell) => shell,
                            Err(e) => {
                                self.diagnose(
                                    Some(&node.id),
                                    "warning",
                                    format!("nurbs.offset_shell: {e}"),
                                );
                                super::empty_brep()
                            }
                        }
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.offset_shell: brep must carry at least one trimmed face."
                                .to_string(),
                        );
                        super::empty_brep()
                    }
                };
                let mesh = brep.tessellate(u_samples, v_samples);
                vec![
                    ("brep".to_string(), PinValue::Brep(brep)),
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                ]
            }
            // ---- SubD ---------------------------------------------------
            "subd.box" => {
                let center = self.in_vec3(node, "center");
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let level = self.level(node);
                let smooth = self.in_bool(node, "smooth");
                let cage = SubDMesh::subd_box(center, width, depth, height, 1, 1, 1);
                let mesh = subd_display(&cage, level, smooth);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "subd.sphere" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let level = self.level(node);
                let smooth = self.in_bool(node, "smooth");
                let cage = SubDMesh::subd_sphere(center, radius);
                let mesh = subd_display(&cage, level, smooth);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "subd.cylinder" => {
                let base = self.in_vec3(node, "base");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 64);
                let level = self.level(node);
                let smooth = self.in_bool(node, "smooth");
                let cage = SubDMesh::subd_cylinder(base, radius, height, sides, 1);
                let mesh = subd_display(&cage, level, smooth);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "subd.torus" => {
                let center = self.in_vec3(node, "center");
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let u_segs = clamp_usize(self.in_i64(node, "u_segs"), 3, 64);
                let v_segs = clamp_usize(self.in_i64(node, "v_segs"), 3, 64);
                let level = self.level(node);
                let smooth = self.in_bool(node, "smooth");
                let cage = SubDMesh::subd_torus(center, major_radius, minor_radius, u_segs, v_segs);
                let mesh = subd_display(&cage, level, smooth);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "subd.extrude_box" => {
                let center = self.in_vec3(node, "center");
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let face_index = self.in_i64(node, "face_index");
                let distance = finite_or(self.in_f64(node, "distance"), 1.5);
                let level = self.level(node);
                let cage = SubDMesh::subd_box(center, width, depth, height, 1, 1, 1);
                let mesh = if face_index < 0 || face_index as usize >= cage.face_count() {
                    self.warn_empty(
                        node,
                        format!(
                            "subd.extrude_box: face_index {face_index} out of range for {} faces.",
                            cage.face_count()
                        ),
                    )
                } else {
                    match cage.extrude_faces(&[face_index as usize], distance) {
                        Ok(extruded) => extruded.to_smooth_trimesh(level),
                        Err(e) => self.warn_empty(node, format!("subd.extrude_box: {e}")),
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "subd.to_nurbs_box" => {
                let center = self.in_vec3(node, "center");
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let (u_steps, v_steps) = self.steps(node);
                let cage = SubDMesh::subd_box(center, width, depth, height, 1, 1, 1);
                // Each patch is rows[v][u] of a 4x4 bicubic control net;
                // clamped cubic knots make it a Bezier patch.
                let knots = || vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
                let mut faces: Vec<BrepFace> = Vec::new();
                for patch in cage.to_nurbs_patches() {
                    let valid = patch.len() == 4
                        && patch.iter().all(|row| {
                            row.len() == 4
                                && row
                                    .iter()
                                    .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
                        });
                    if !valid {
                        continue;
                    }
                    let mut control_points: Vec<ControlPoint> = Vec::with_capacity(16);
                    for iu in 0..4 {
                        for iv in 0..4 {
                            control_points.push(ControlPoint::unweighted(patch[iv][iu]));
                        }
                    }
                    if let Ok(surface) =
                        NurbsSurface::new(3, 3, knots(), knots(), 4, 4, control_points)
                    {
                        faces.push(BrepFace::new(surface));
                    }
                }
                let mesh = if faces.is_empty() {
                    self.warn_empty(
                        node,
                        "subd.to_nurbs_box: no valid NURBS patches could be extracted.".to_string(),
                    )
                } else {
                    BrepSolid::join(faces, "SubDToNurbsBox").tessellate(u_steps, v_steps)
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluator::evaluate_graph;
    use crate::graph::{BlueprintGraph, Wire};
    use tomo_geom::{CurveKind, Vec3};

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            label: None,
        }
    }

    fn viewport_graph(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "NURBS SubD Node Test".to_string(),
            description: "Single pure NURBS/SubD node feeding a viewport".to_string(),
            nodes: vec![
                node(id, kind, params),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![Wire {
                id: "w1".to_string(),
                from_node: id.to_string(),
                from_pin: "geometry".to_string(),
                to_node: "vp".to_string(),
                to_pin: "geometry".to_string(),
            }],
        }
    }

    fn assert_valid_mesh(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "mesh has no triangles");
        assert_eq!(mesh.indices.len() % 3, 0, "index count not a multiple of 3");
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len()),
            "index out of range"
        );
        assert!(
            mesh.positions
                .iter()
                .all(|p| p.iter().all(|x| x.is_finite())),
            "non-finite position"
        );
        assert!(
            mesh.normals.iter().all(|n| n.iter().all(|x| x.is_finite())),
            "non-finite normal"
        );
    }

    fn single_mesh(graph: &BlueprintGraph) -> TriMesh {
        let result = evaluate_graph(graph);
        let errors: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(result.meshes.len(), 1, "expected exactly one mesh");
        let mesh = result.meshes.into_iter().next().unwrap();
        assert_valid_mesh(&mesh);
        mesh
    }

    fn assert_bbox_near(mesh: &TriMesh, min: Vec3, max: Vec3, tol: f64) {
        let bbox = mesh.bounding_box();
        for (actual, expected) in [(bbox.min, min), (bbox.max, max)] {
            assert!(
                (actual.x - expected.x).abs() < tol
                    && (actual.y - expected.y).abs() < tol
                    && (actual.z - expected.z).abs() < tol,
                "bbox {actual:?} != {expected:?} (tol {tol})"
            );
        }
    }

    fn extents(mesh: &TriMesh) -> Vec3 {
        let bbox = mesh.bounding_box();
        Vec3::new(
            bbox.max.x - bbox.min.x,
            bbox.max.y - bbox.min.y,
            bbox.max.z - bbox.min.z,
        )
    }

    fn rect_curve(half: f64, z: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(-half, -half, z),
                Vec3::new(half, -half, z),
                Vec3::new(half, half, z),
                Vec3::new(-half, half, z),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        }
    }

    fn assert_vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "vec {actual:?} != {expected:?} (tol {tol})"
        );
    }

    #[test]
    fn nurbs_sphere_node_builds_exact_sphere() {
        let mesh = single_mesh(&viewport_graph(
            "s",
            "nurbs.sphere",
            vec![
                ("center", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
                ("radius", PinValue::Float(2.0)),
                ("u_steps", PinValue::Int(24)),
                ("v_steps", PinValue::Int(16)),
            ],
        ));
        assert_eq!(mesh.name, "Sphere");
        assert_eq!(mesh.triangle_count(), 2 * 24 * 16);
        assert_bbox_near(
            &mesh,
            Vec3::new(8.0, -2.0, 3.0),
            Vec3::new(12.0, 2.0, 7.0),
            1e-3,
        );
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(
            volume > 28.0 && volume < 34.0,
            "sphere volume {volume} (exact 33.51)"
        );

        // No params: catalog defaults radius 1 at the origin.
        let mesh = single_mesh(&viewport_graph("s", "nurbs.sphere", vec![]));
        assert_bbox_near(
            &mesh,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
            1e-3,
        );
    }

    #[test]
    fn nurbs_loft_node_lofts_curve_list() {
        let mesh = single_mesh(&viewport_graph(
            "loft",
            "nurbs.loft",
            vec![
                (
                    "curves",
                    PinValue::CurveList(vec![rect_curve(1.0, 0.0), rect_curve(2.0, 3.0)]),
                ),
                ("u_steps", PinValue::Int(8)),
                ("v_steps", PinValue::Int(8)),
            ],
        ));
        assert_eq!(mesh.name, "NurbsLoft");
        assert_eq!(mesh.triangle_count(), 2 * 8 * 8);
        let bbox = mesh.bounding_box();
        assert!(bbox.min.z.abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 3.0).abs() < 1e-6, "max.z {}", bbox.max.z);
        let e = extents(&mesh);
        assert!(e.x > 3.0 && e.x < 4.6, "loft x extent {}", e.x);
        assert!(e.y > 3.0 && e.y < 4.6, "loft y extent {}", e.y);
        assert!((e.z - 3.0).abs() < 1e-6, "loft z extent {}", e.z);
    }

    #[test]
    fn subd_box_smooth_vs_box_mode() {
        let params = |smooth: bool| {
            vec![
                ("center", PinValue::Vec3(Vec3::zero())),
                ("width", PinValue::Float(2.0)),
                ("depth", PinValue::Float(2.0)),
                ("height", PinValue::Float(2.0)),
                ("level", PinValue::Int(2)),
                ("smooth", PinValue::Bool(smooth)),
            ]
        };

        let boxed = single_mesh(&viewport_graph("b", "subd.box", params(false)));
        assert_eq!(boxed.name, "SubD Box Box");
        assert_eq!(boxed.triangle_count(), 12);
        assert_bbox_near(
            &boxed,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
            1e-4,
        );

        let smooth = single_mesh(&viewport_graph("b", "subd.box", params(true)));
        assert_eq!(smooth.name, "SubD Box Smooth");
        assert_eq!(smooth.triangle_count(), 192);
        assert!(smooth.triangle_count() > boxed.triangle_count());
        let e = extents(&smooth);
        for extent in [e.x, e.y, e.z] {
            assert!(
                extent > 1.8 && extent <= 2.001,
                "smooth box extent {extent} should shrink only slightly from 2"
            );
        }
    }

    #[test]
    fn subd_sphere_node_builds_smooth_sphere() {
        let params = |smooth: bool| {
            vec![
                ("center", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
                ("radius", PinValue::Float(2.0)),
                ("level", PinValue::Int(2)),
                ("smooth", PinValue::Bool(smooth)),
            ]
        };

        let boxed = single_mesh(&viewport_graph("s", "subd.sphere", params(false)));
        assert_eq!(boxed.triangle_count(), 108);

        let mesh = single_mesh(&viewport_graph("s", "subd.sphere", params(true)));
        assert_eq!(mesh.name, "SubD Sphere Smooth");
        assert!(mesh.triangle_count() > boxed.triangle_count());
        let bbox = mesh.bounding_box();
        let centre = Vec3::new(
            (bbox.min.x + bbox.max.x) * 0.5,
            (bbox.min.y + bbox.max.y) * 0.5,
            (bbox.min.z + bbox.max.z) * 0.5,
        );
        assert!(
            (centre.x - 10.0).abs() < 0.05
                && centre.y.abs() < 0.05
                && (centre.z - 5.0).abs() < 0.05,
            "sphere bbox centre {centre:?}"
        );
        let e = extents(&mesh);
        for extent in [e.x, e.y, e.z] {
            assert!(
                extent > 3.5 && extent <= 4.001,
                "subd sphere extent {extent}"
            );
        }
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(
            volume > 15.0 && volume < 34.0,
            "subd sphere volume {volume}"
        );
    }

    #[test]
    fn subd_extrude_box_node_extrudes_face() {
        let mesh = single_mesh(&viewport_graph(
            "e",
            "subd.extrude_box",
            vec![
                ("center", PinValue::Vec3(Vec3::zero())),
                ("width", PinValue::Float(2.0)),
                ("depth", PinValue::Float(2.0)),
                ("height", PinValue::Float(2.0)),
                ("face_index", PinValue::Int(0)),
                ("distance", PinValue::Float(1.5)),
                ("level", PinValue::Int(2)),
            ],
        ));
        // 10 cage faces (6 - 1 + cap + 4 walls) at level 2 = 10*16 quads.
        assert_eq!(mesh.triangle_count(), 320);
        let bbox = mesh.bounding_box();
        // Face 0 of the box cage is the +Z face, extruded by 1.5.
        assert!(bbox.max.z > 2.2, "extruded top z {}", bbox.max.z);
        assert!(bbox.min.z > -1.01, "base z {}", bbox.min.z);
        let e = extents(&mesh);
        assert!(e.z > 3.0, "extruded z extent {}", e.z);
        assert!(e.x > 1.8 && e.x <= 2.001, "extruded x extent {}", e.x);
    }

    #[test]
    fn subd_to_nurbs_box_node_runs_full_pipeline() {
        let mesh = single_mesh(&viewport_graph(
            "n",
            "subd.to_nurbs_box",
            vec![
                ("center", PinValue::Vec3(Vec3::zero())),
                ("width", PinValue::Float(2.0)),
                ("depth", PinValue::Float(2.0)),
                ("height", PinValue::Float(2.0)),
                ("u_steps", PinValue::Int(8)),
                ("v_steps", PinValue::Int(8)),
            ],
        ));
        assert_eq!(mesh.name, "SubDToNurbsBox");
        // Six box faces -> six bicubic patches at 8x8 tessellation.
        assert_eq!(mesh.triangle_count(), 6 * 2 * 8 * 8);
        let e = extents(&mesh);
        for extent in [e.x, e.y, e.z] {
            assert!(
                extent > 1.9 && extent <= 6.01,
                "to-nurbs extent {extent} must stay inside the extrapolated control hull"
            );
        }
    }

    fn out_value(graph: &BlueprintGraph, node_id: &str, pin: &str) -> PinValue {
        let mut evaluator = Evaluator::new(graph);
        evaluator.evaluate_output(node_id, pin)
    }

    fn no_errors(graph: &BlueprintGraph) -> crate::graph::EvaluationResult {
        let result = evaluate_graph(graph);
        let errors: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        result
    }

    fn two_node_graph(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "NURBS Node Output Test".to_string(),
            description: "Single node with no wires; outputs read directly".to_string(),
            nodes: vec![node(id, kind, params)],
            wires: Vec::new(),
        }
    }

    #[test]
    fn nurbs_high_degree_curve_emits_exact_and_sampled() {
        let graph = two_node_graph(
            "c",
            "nurbs.curve_high_degree",
            vec![
                (
                    "points_json",
                    PinValue::String("[[0,0,0],[2,0,6],[5,0,4],[8,0,0]]".to_string()),
                ),
                ("degree", PinValue::Int(5)),
                ("closed", PinValue::Bool(false)),
            ],
        );
        let nurbs = match out_value(&graph, "c", "nurbs_curve") {
            PinValue::NurbsCurve(curve) => curve,
            other => panic!("expected a NURBS curve, got {other:?}"),
        };
        assert_eq!(nurbs.degree, 3, "degree clamps to points.len() - 1");
        let sampled = match out_value(&graph, "c", "curve") {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve, got {other:?}"),
        };
        assert_eq!(sampled.kind, CurveKind::Nurbs);
        assert!(sampled.points.len() >= 32);
        assert!((sampled.points[0].x).abs() < 1e-9);
        assert!((sampled.points[sampled.points.len() - 1].x - 8.0).abs() < 1e-6);

        // Explicit weights shorten the arc towards the weighted point.
        let weighted = two_node_graph(
            "c",
            "nurbs.curve_high_degree",
            vec![
                (
                    "points_json",
                    PinValue::String("[[0,0,0],[5,0,0],[10,0,0]]".to_string()),
                ),
                ("weights_json", PinValue::String("[1, 0.2, 1]".to_string())),
                ("degree", PinValue::Int(2)),
            ],
        );
        let nurbs = match out_value(&weighted, "c", "nurbs_curve") {
            PinValue::NurbsCurve(curve) => curve,
            other => panic!("expected a NURBS curve, got {other:?}"),
        };
        let (a, b) = nurbs.domain();
        let mid = nurbs.evaluate((a + b) * 0.5);
        assert!((mid.x - 5.0).abs() < 1e-9, "symmetric mid x {}", mid.x);
        // A light middle weight pulls the quarter point towards the start
        // (unweighted quadratic would sit at x = 2.5 there).
        let quarter = nurbs.evaluate(a + (b - a) * 0.25);
        assert!(
            quarter.x < 2.0,
            "light middle weight must pull x towards 0, got {}",
            quarter.x
        );
    }

    #[test]
    fn nurbs_crv_2view_combines_plan_and_elevation() {
        let plan = Curve {
            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let elev = Curve {
            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 5.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let graph = two_node_graph(
            "c",
            "nurbs.crv_2view",
            vec![
                ("plan_curve", PinValue::Curve(plan)),
                ("elev_curve", PinValue::Curve(elev)),
                ("samples", PinValue::Int(24)),
            ],
        );
        let sampled = match out_value(&graph, "c", "curve") {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve, got {other:?}"),
        };
        assert!(sampled.points.len() >= 16);
        // The result lifts X along Z: start at z 0, end at z 5.
        assert!(sampled.points[0].z.abs() < 1e-6);
        assert!((sampled.points[sampled.points.len() - 1].z - 5.0).abs() < 1e-3);
    }

    #[test]
    fn nurbs_blend_and_rebuild_curve_emit_curves() {
        let c0 = Curve {
            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let c1 = Curve {
            points: vec![Vec3::new(8.0, 4.0, 0.0), Vec3::new(8.0, 8.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let blend = two_node_graph(
            "b",
            "nurbs.blend_curves",
            vec![
                ("c0", PinValue::Curve(c0.clone())),
                ("c1", PinValue::Curve(c1)),
                ("g2", PinValue::Bool(true)),
                ("bulge0", PinValue::Float(1.0)),
                ("bulge1", PinValue::Float(1.0)),
            ],
        );
        let nurbs = match out_value(&blend, "b", "nurbs_curve") {
            PinValue::NurbsCurve(curve) => curve,
            other => panic!("expected a NURBS curve, got {other:?}"),
        };
        assert_eq!(nurbs.degree, 5, "G2 blend is a quintic");
        let (a, b) = nurbs.domain();
        assert_vec_approx(nurbs.evaluate(a), Vec3::new(4.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(nurbs.evaluate(b), Vec3::new(8.0, 4.0, 0.0), 1e-9);

        let rebuild = two_node_graph(
            "r",
            "nurbs.rebuild_curve",
            vec![
                ("curve", PinValue::Curve(c0)),
                ("degree", PinValue::Int(3)),
                ("ctrl_count", PinValue::Int(8)),
            ],
        );
        let nurbs = match out_value(&rebuild, "r", "nurbs_curve") {
            PinValue::NurbsCurve(curve) => curve,
            other => panic!("expected a NURBS curve, got {other:?}"),
        };
        assert_eq!(nurbs.degree, 3);
        let (a, b) = nurbs.domain();
        assert_vec_approx(nurbs.evaluate(a), Vec3::zero(), 1e-6);
        assert_vec_approx(nurbs.evaluate(b), Vec3::new(4.0, 0.0, 0.0), 1e-6);
    }

    #[test]
    fn nurbs_perp_frames_are_orthonormal() {
        let line = Curve {
            points: vec![Vec3::zero(), Vec3::new(0.0, 0.0, 10.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let graph = two_node_graph(
            "f",
            "nurbs.perp_frames",
            vec![
                ("curve", PinValue::Curve(line)),
                ("count", PinValue::Int(5)),
            ],
        );
        let (points, tangents, normals, binormals) = (
            out_value(&graph, "f", "points"),
            out_value(&graph, "f", "tangents"),
            out_value(&graph, "f", "normals"),
            out_value(&graph, "f", "binormals"),
        );
        let points = points.as_vec3_list().cloned().unwrap();
        let tangents = tangents.as_vec3_list().cloned().unwrap();
        let normals = normals.as_vec3_list().cloned().unwrap();
        let binormals = binormals.as_vec3_list().cloned().unwrap();
        assert_eq!(points.len(), 5);
        assert_eq!(tangents.len(), 5);
        assert_eq!(normals.len(), 5);
        assert_eq!(binormals.len(), 5);
        for tangent in &tangents {
            assert_vec_approx(*tangent, Vec3::unit_z(), 1e-9);
        }
        for ((normal, binormal), tangent) in normals.iter().zip(&binormals).zip(&tangents) {
            assert!((normal.length() - 1.0).abs() < 1e-9);
            assert!((binormal.length() - 1.0).abs() < 1e-9);
            assert!(normal.dot(*tangent).abs() < 1e-9);
            assert!(binormal.dot(*tangent).abs() < 1e-9);
            assert!(normal.dot(*binormal).abs() < 1e-9);
        }
    }

    #[test]
    fn nurbs_cylinder_and_sphere_emit_matching_brep() {
        let cylinder = two_node_graph(
            "c",
            "nurbs.cylinder",
            vec![
                ("radius", PinValue::Float(2.0)),
                ("height", PinValue::Float(5.0)),
            ],
        );
        let brep = out_value(&cylinder, "c", "brep");
        let brep = brep.as_brep().expect("cylinder emits a brep");
        assert!(brep.closed);
        let mesh = match out_value(&cylinder, "c", "geometry") {
            PinValue::Geometry(mesh) => mesh,
            other => panic!("expected geometry, got {other:?}"),
        };
        assert_valid_mesh(&mesh);
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        let expected = std::f64::consts::PI * 4.0 * 5.0;
        assert!(
            volume > expected * 0.9 && volume < expected * 1.1,
            "cylinder volume {volume}"
        );

        let sphere = two_node_graph("s", "nurbs.sphere", vec![("radius", PinValue::Float(1.0))]);
        let brep = out_value(&sphere, "s", "brep");
        assert!(brep.as_brep().is_some_and(|brep| brep.closed));
    }

    #[test]
    fn nurbs_extrude_builds_capped_prism() {
        // Closed square in XY extruded along +Z.
        let profile = Curve {
            points: vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        };
        let graph = two_node_graph(
            "e",
            "nurbs.extrude",
            vec![
                ("curve", PinValue::Curve(profile)),
                ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                ("u_steps", PinValue::Int(8)),
                ("v_steps", PinValue::Int(8)),
            ],
        );
        let brep = out_value(&graph, "e", "brep");
        let brep = brep.as_brep().expect("extrude emits a brep");
        assert!(brep.closed);
        let bbox = brep.bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 1.0).abs() < 1e-6, "max.x {}", bbox.max.x);
        assert!((bbox.max.z - 3.0).abs() < 1e-6, "max.z {}", bbox.max.z);
    }

    #[test]
    fn nurbs_sweep2_network_and_blend_emit_surfaces() {
        let rail1 = Curve {
            points: vec![Vec3::zero(), Vec3::new(10.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let rail2 = Curve {
            points: vec![Vec3::new(0.0, 6.0, 0.0), Vec3::new(10.0, 6.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let profile = Curve {
            points: vec![Vec3::zero(), Vec3::new(0.0, 6.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let sweep2 = two_node_graph(
            "s",
            "nurbs.sweep2",
            vec![
                ("rail1", PinValue::Curve(rail1.clone())),
                ("rail2", PinValue::Curve(rail2.clone())),
                ("profiles", PinValue::CurveList(vec![profile.clone()])),
                ("u_samples", PinValue::Int(8)),
                ("v_samples", PinValue::Int(8)),
            ],
        );
        let result = no_errors(&sweep2);
        assert!(result.meshes.is_empty() || result.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(matches!(
            out_value(&sweep2, "s", "surface"),
            PinValue::NurbsSurface(_)
        ));
        assert!(out_value(&sweep2, "s", "brep").as_brep().is_some());

        // Network surface through a grid of lines.
        let u_lines: Vec<Curve> = (0..=1)
            .map(|i| {
                let y = i as f64 * 5.0;
                Curve {
                    points: vec![Vec3::new(0.0, y, 0.0), Vec3::new(10.0, y, 0.0)],
                    closed: false,
                    kind: CurveKind::Line,
                }
            })
            .collect();
        let v_lines: Vec<Curve> = (0..=1)
            .map(|i| {
                let x = i as f64 * 10.0;
                Curve {
                    points: vec![Vec3::new(x, 0.0, 0.0), Vec3::new(x, 5.0, 0.0)],
                    closed: false,
                    kind: CurveKind::Line,
                }
            })
            .collect();
        let network = two_node_graph(
            "n",
            "nurbs.network_srf",
            vec![
                ("u_curves", PinValue::CurveList(u_lines)),
                ("v_curves", PinValue::CurveList(v_lines)),
                ("u_samples", PinValue::Int(8)),
                ("v_samples", PinValue::Int(8)),
            ],
        );
        no_errors(&network);
        assert!(matches!(
            out_value(&network, "n", "surface"),
            PinValue::NurbsSurface(_)
        ));

        // thickness > 0 turns the swept surface into a closed offset shell.
        let thick = two_node_graph(
            "s",
            "nurbs.sweep2",
            vec![
                ("rail1", PinValue::Curve(rail1.clone())),
                ("rail2", PinValue::Curve(rail2.clone())),
                ("profiles", PinValue::CurveList(vec![profile.clone()])),
                ("u_samples", PinValue::Int(8)),
                ("v_samples", PinValue::Int(8)),
                ("thickness", PinValue::Float(0.4)),
            ],
        );
        no_errors(&thick);
        let brep = out_value(&thick, "s", "brep");
        let brep = brep.as_brep().expect("thick sweep2 emits a brep");
        assert!(brep.closed, "thickness must produce a closed shell");
    }

    #[test]
    fn nurbs_planar_trimmed_brep_and_shell() {
        let outer = Curve {
            points: vec![
                Vec3::new(-2.0, -2.0, 0.0),
                Vec3::new(2.0, -2.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::new(-2.0, 2.0, 0.0),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        };
        let hole = Curve {
            points: vec![
                Vec3::new(-0.5, -0.5, 0.0),
                Vec3::new(0.5, -0.5, 0.0),
                Vec3::new(0.5, 0.5, 0.0),
                Vec3::new(-0.5, 0.5, 0.0),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        };
        let graph = two_node_graph(
            "p",
            "nurbs.planar_trimmed",
            vec![
                ("outer_curve", PinValue::Curve(outer)),
                ("holes", PinValue::CurveList(vec![hole])),
                ("u_samples", PinValue::Int(16)),
                ("v_samples", PinValue::Int(16)),
            ],
        );
        let brep = out_value(&graph, "p", "brep");
        let brep = brep.as_brep().expect("planar trimmed emits a brep");
        assert_eq!(brep.faces.len(), 1);
        assert_eq!(brep.faces[0].uv_loops.len(), 2, "outer loop plus one hole");
        let mesh = match out_value(&graph, "p", "geometry") {
            PinValue::Geometry(mesh) => mesh,
            other => panic!("expected geometry, got {other:?}"),
        };
        assert_valid_mesh(&mesh);
        // 4 x 4 outline minus a 1 x 1 hole -> ~15 units of area.
        let (_, area) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(area > 14.0 && area < 16.0, "trimmed area {area}");
    }

    #[test]
    fn nurbs_surface_nodes_and_projection_chain() {
        // Build a planar trimmed face, trim it again, offset it into a
        // shell, and project a curve onto it: exercises trim_srf,
        // offset_shell and project_curve end to end.
        let outer = Curve {
            points: vec![
                Vec3::new(-2.0, -2.0, 0.0),
                Vec3::new(2.0, -2.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::new(-2.0, 2.0, 0.0),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        };
        let prep_graph = two_node_graph(
            "p",
            "nurbs.planar_trimmed",
            vec![
                ("outer_curve", PinValue::Curve(outer.clone())),
                ("u_samples", PinValue::Int(12)),
                ("v_samples", PinValue::Int(12)),
            ],
        );
        let mut prep = Evaluator::new(&prep_graph);
        let face = prep
            .evaluate_output("p", "brep")
            .as_brep()
            .cloned()
            .expect("planar face");

        let trim = two_node_graph(
            "t",
            "nurbs.trim_srf",
            vec![
                ("surface", PinValue::Brep(face.clone())),
                ("outer_curve", PinValue::Curve(outer.clone())),
                ("u_samples", PinValue::Int(12)),
                ("v_samples", PinValue::Int(12)),
            ],
        );
        let trimmed = out_value(&trim, "t", "brep");
        assert!(trimmed.as_brep().is_some_and(|b| !b.faces.is_empty()));

        let shell = two_node_graph(
            "o",
            "nurbs.offset_shell",
            vec![
                ("brep", PinValue::Brep(face.clone())),
                ("thickness", PinValue::Float(0.5)),
                ("u_samples", PinValue::Int(12)),
                ("v_samples", PinValue::Int(12)),
            ],
        );
        let shelled = out_value(&shell, "o", "brep");
        let shelled = shelled.as_brep().expect("offset shell emits a brep");
        assert!(shelled.closed, "offset shell must be a closed solid");
        assert!(shelled.faces.len() >= 3);

        let line = Curve {
            points: vec![Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let project = two_node_graph(
            "j",
            "nurbs.project_curve",
            vec![
                ("curve", PinValue::Curve(line)),
                ("surface", PinValue::Brep(face)),
                ("samples", PinValue::Int(24)),
            ],
        );
        let pulled = out_value(&project, "j", "curve");
        let pulled = match pulled {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve, got {other:?}"),
        };
        // The projected curve stays on the z=0 plane it was pulled onto.
        for point in &pulled.points {
            assert!(point.z.abs() < 1e-6, "projected point off plane: {point:?}");
        }
        assert!(pulled.points.len() >= 16);
    }

    #[test]
    fn nurbs_brep_output_consumes_new_brep_pin() {
        // nurbs.cylinder -> output.nurbs_brep, verifying the upgraded
        // node's `brep` pin feeds the exact B-Rep output path.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "NURBS Brep Output Chain".to_string(),
            description: "Exact cylinder into output.nurbs_brep".to_string(),
            nodes: vec![
                node(
                    "c",
                    "nurbs.cylinder",
                    vec![
                        ("radius", PinValue::Float(1.5)),
                        ("height", PinValue::Float(3.0)),
                    ],
                ),
                node("out", "output.nurbs_brep", vec![]),
            ],
            wires: vec![Wire {
                id: "w".to_string(),
                from_node: "c".to_string(),
                from_pin: "brep".to_string(),
                to_node: "out".to_string(),
                to_pin: "brep".to_string(),
            }],
        };
        let result = no_errors(&graph);
        assert_eq!(result.nurbs_solids.len(), 1);
        assert_eq!(result.meshes.len(), 1);
        assert_valid_mesh(&result.meshes[0]);
        assert_eq!(result.meshes[0].name, "Cylinder");
    }
}
