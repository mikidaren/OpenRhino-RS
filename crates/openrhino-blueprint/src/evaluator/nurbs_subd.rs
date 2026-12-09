//! NURBS exact-surface and Rhino SubD pure node evaluators.
//!
//! The NURBS nodes build exact rational geometry with
//! `openrhino-nurbs` (`BrepSolid` solids for cylinder/sphere/torus,
//! `NurbsSurface` revolve/loft/sweep1 for curve-driven shapes) and
//! return it tessellated as blueprint `Geometry`. The SubD nodes build
//! control cages with `openrhino-subd` and display them either as the
//! flat box-mode cage or as the Catmull-Clark smooth limit surface;
//! `subd.to_nurbs_box` additionally runs the full
//! SubD -> `to_nurbs_patches()` -> bicubic `NurbsSurface` ->
//! `BrepSolid` conversion pipeline.

use openrhino_geom::{Curve, CurveKind, TriMesh};
use openrhino_nurbs::{BrepFace, BrepSolid, ControlPoint, NurbsCurve, NurbsSurface};
use openrhino_subd::SubDMesh;

use super::{clamp_usize, finite_or, positive_or, Evaluator};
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

/// SubD display: smooth Catmull-Clark limit surface at `level`, or
/// the flat control cage in box mode.
fn subd_display(mesh: &SubDMesh, level: usize, smooth: bool) -> TriMesh {
    if smooth {
        mesh.to_smooth_trimesh(level)
    } else {
        mesh.to_box_trimesh()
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
    fn loft_tessellation(&mut self, node: &NodeInstance) -> (usize, usize) {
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
        let u = if u_samples_explicit || !u_steps_explicit {
            clamp_usize(self.in_i64(node, "u_samples"), 1, 128)
        } else {
            clamp_usize(self.in_i64(node, "u_steps"), 1, 128)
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
                let mesh = BrepSolid::cylinder(base, radius, height).tessellate(u_steps, v_steps);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "nurbs.sphere" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let (u_steps, v_steps) = self.steps(node);
                let mesh = BrepSolid::sphere(center, radius).tessellate(u_steps, v_steps);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "nurbs.torus" => {
                let center = self.in_vec3(node, "center");
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let (u_steps, v_steps) = self.steps(node);
                let mesh =
                    BrepSolid::torus(center, major_radius, minor_radius).tessellate(u_steps, v_steps);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- NURBS curve-driven surfaces ----------------------------
            "nurbs.revolve" => {
                let curve = self.in_curve(node, "curve");
                let axis_origin = self.in_vec3(node, "axis_origin");
                let axis_dir = self.in_vec3(node, "axis_dir");
                let angle_deg = finite_or(self.in_f64(node, "angle_deg"), 360.0);
                let (u_steps, v_steps) = self.steps(node);
                let mesh = match curve_to_nurbs(&curve) {
                    Some(profile) => {
                        NurbsSurface::revolve(&profile, axis_origin, axis_dir, angle_deg)
                            .tessellate(u_steps, v_steps, "NurbsRevolve")
                    }
                    None => self.warn_empty(
                        node,
                        "nurbs.revolve: curve must have at least two finite points.".to_string(),
                    ),
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "nurbs.loft" => {
                let curves = self.in_curve_list(node, "curves");
                let (u_steps, v_steps) = self.loft_tessellation(node);
                let sections: Vec<NurbsCurve> =
                    curves.iter().filter_map(curve_to_nurbs).collect();
                let mesh = if sections.len() < 2 {
                    self.warn_empty(
                        node,
                        "nurbs.loft: at least two non-empty curves are required.".to_string(),
                    )
                } else {
                    NurbsSurface::loft(&sections).tessellate(u_steps, v_steps, "NurbsLoft")
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "nurbs.sweep1" => {
                let rail = self.in_curve(node, "rail");
                let profile = self.in_curve(node, "profile");
                let (u_steps, v_steps) = self.steps(node);
                let mesh = match (curve_to_nurbs(&rail), curve_to_nurbs(&profile)) {
                    (Some(rail), Some(profile)) => {
                        NurbsSurface::sweep1(&rail, &profile)
                            .tessellate(u_steps, v_steps, "NurbsSweep1")
                    }
                    _ => self.warn_empty(
                        node,
                        "nurbs.sweep1: rail and profile must each have at least two finite points."
                            .to_string(),
                    ),
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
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
    use openrhino_geom::{CurveKind, Vec3};

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            label: None,
        }
    }

    fn viewport_graph(
        id: &str,
        kind: &str,
        params: Vec<(&str, PinValue)>,
    ) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "NURBS SubD Node Test".to_string(),
            description: "Single pure NURBS/SubD node feeding a viewport".to_string(),
            nodes: vec![node(id, kind, params), node("vp", "output.viewport", vec![])],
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
            mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()),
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
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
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
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 15.0 && volume < 34.0, "subd sphere volume {volume}");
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
}
