//! Solid pure node evaluators: box, cylinder, sphere, cone, torus, plane,
//! extrude, revolve, pipe, lofted tower, beam, rectangular sweep, and
//! section loft.

use tomo_geom::{
    beam_between, boolean_split, chamfer_mesh_edges, extrude_curve, fillet_mesh_edges, loft_curves,
    loft_sections, make_box, make_cone, make_cylinder, make_plane_surface, make_sphere, make_torus,
    pipe_curve, revolve_curve, shell_mesh, sweep_rect_along_curve, Curve, TriMesh, Vec3,
};
use tomo_nurbs::surface_ops_r6::{
    nurbs_ellipsoid, nurbs_pyramid, nurbs_truncated_cone, nurbs_tube,
};
use tomo_nurbs::BrepSolid;

use super::panel_arch::preserve_pbr_from;
use super::{clamp_usize, finite_or, plane_at, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

// Strict correspondence only: no inferred seam for arbitrary quadrilaterals.
fn rectangle_order(sections: &[Curve]) -> Option<[usize; 4]> {
    fn corners(c: &Curve) -> Option<&[Vec3]> {
        use tomo_geom::CurveKind::{Polyline, Rectangle};
        if !c.closed || !matches!(c.kind, Rectangle | Polyline) {
            return None;
        }
        let p = match c.points.as_slice() {
            p if p.len() == 4 => p,
            p if p.len() == 5 && p[4] == p[0] => &p[..4],
            _ => return None,
        };
        if p.iter().any(|q| !q.x.is_finite() || !q.y.is_finite() || !q.z.is_finite() || q.z != p[0].z) {
            return None;
        }
        let x = p[1] - p[0];
        let y = p[2] - p[1];
        let (w, h) = (x.length(), y.length());
        if !(w + h).is_finite() || w.min(h) <= 1e-9
            || x.dot(y).abs() > 1e-9 * w * h
            || (x + (p[3] - p[2])).length() > 1e-9 * w.min(h)
        {
            return None;
        }
        Some(p)
    }
    let [first, second] = sections else { return None };
    let (a, b) = (corners(first)?, corners(second)?);
    if a[0].z == b[0].z { return None; }
    let same = |u: &Vec3, v: &Vec3| u.x == v.x && u.y == v.y;
    let start = b.iter().position(|p| same(&a[0], p))?;
    for step in [1, 3] {
        let order = [0, 1, 2, 3].map(|i| (start + step * i) % 4);
        if a.iter().zip(order).all(|(p, i)| same(p, &b[i])) {
            return Some(order);
        }
    }
    None
}

fn mismatched_rectangle_order(sections: &[Curve]) -> bool {
    rectangle_order(sections).is_some_and(|order| order != [0, 1, 2, 3])
}

// Only the evaluator's local copy changes. Preserve an explicit closing point.
fn align_rectangle_corners(sections: &mut [Curve]) -> bool {
    let Some(order) = rectangle_order(sections) else { return false };
    let points = &mut sections[1].points;
    let sorted = order.map(|i| points[i]);
    points[..4].copy_from_slice(&sorted);
    if points.len() == 5 { points[4] = sorted[0]; }
    true
}

const ALIGN_REFUSAL: &str = "Align corners requires two closed rectangles with identical XY corners at different constant Z heights, Smooth off. Turn off Align corners for other lofts. 角点对齐仅适用于两个平面角点重合、不同标高的水平矩形。请关闭平滑，或关闭角点对齐以保留原配对。";

/// Tessellates an exact B-Rep solid into a display mesh, filling in
/// smooth normals when the tessellator did not provide them.
fn tessellate_brep(brep: &BrepSolid, u_steps: usize, v_steps: usize) -> TriMesh {
    let mut mesh = brep.tessellate(u_steps, v_steps);
    if mesh.normals.len() != mesh.positions.len() {
        mesh.compute_smooth_normals();
    }
    mesh
}

impl<'a> Evaluator<'a> {
    pub(super) fn compute_solid_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Solid --------------------------------------------------
            "solid.box" => {
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_box(width, depth, height, center)),
                )]
            }
            "solid.cylinder" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = positive_or(self.in_f64(node, "height"), 1.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cylinder(radius, height, segments, base)),
                )]
            }
            "solid.sphere" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let u_segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let v_segments = (u_segments / 2).max(3);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_sphere(radius, u_segments, v_segments, center)),
                )]
            }
            "solid.cone" => {
                let radius = positive_or(self.in_f64(node, "radius"), 4.0);
                let height = positive_or(self.in_f64(node, "height"), 10.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cone(radius, height, segments, base)),
                )]
            }
            "solid.torus" => {
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let u_segments = clamp_usize(self.in_i64(node, "u_segments"), 3, 128);
                let v_segments = clamp_usize(self.in_i64(node, "v_segments"), 3, 128);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_torus(
                        major_radius,
                        minor_radius,
                        u_segments,
                        v_segments,
                        center,
                    )),
                )]
            }
            "solid.plane" => {
                if node.params.contains_key("plane") || self.incoming.contains_key(&(node.id.clone(),"plane".into())) {
                    self.diagnose(Some(&node.id), "warning", "An authored orientation requires the native planar sheet route.".into());
                    return None;
                }
                let width = positive_or(self.in_f64(node, "width"), 20.0);
                let depth = positive_or(self.in_f64(node, "depth"), 20.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_plane_surface(width, depth, center)),
                )]
            }
            "solid.extrude" => {
                let input = self.resolve_input(node, "curve");
                // Do not use curve_from_pin's permissive first-item coercion
                // here: this command accepts exactly one Curve, as on Web.
                let rejection = match &input {
                    PinValue::CurveList(_) => Some((
                        "warning",
                        "CurveList input is not supported (expected a single Curve). Connect the desired source curve directly before collecting, or use a separate Extrude for each profile; no geometry was produced.".to_string(),
                    )),
                    PinValue::Geometry(_) | PinValue::GeometryList(_) => {
                        let kind = if matches!(&input, PinValue::Geometry(_)) {
                            "Geometry"
                        } else {
                            "GeometryList"
                        };
                        Some(("error", format!(
                            "expected a Curve input but received {kind} (mesh Geometry). Connect a Curve (or a Move of a Curve) instead; no geometry was produced."
                        )))
                    }
                    _ => None,
                };
                if let Some((severity, reason)) = rejection {
                    let route = match self.incoming.get(&(node.id.clone(), "curve".into())) {
                        Some(wire) => format!(
                            "Wire {}: {}.{} → {}.curve",
                            wire.id, wire.from_node, wire.from_pin, node.id
                        ),
                        None => format!("Input {}.curve", node.id),
                    };
                    self.diagnose(
                        Some(node.id.as_str()),
                        severity,
                        format!("{route}. solid.extrude: {reason}"),
                    );
                    return Some(vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]);
                }
                let curve = Self::curve_from_pin(input);
                let direction = self.in_vec3(node, "direction");
                let cap = self.in_bool(node, "cap");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(extrude_curve(&curve, direction, cap)),
                )]
            }
            "solid.revolve" => {
                let curve = self.in_curve(node, "curve");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 360.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(revolve_curve(
                        &curve,
                        Vec3::zero(),
                        Vec3::unit_z(),
                        angle,
                        segments,
                    )),
                )]
            }
            "solid.pipe" => {
                let curve = self.in_curve(node, "curve");
                let radius = positive_or(self.in_f64(node, "radius"), 0.25);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 64);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(pipe_curve(&curve, radius, segments, true)),
                )]
            }
            "solid.loft_tower" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 64);
                let height = finite_or(self.in_f64(node, "height"), 0.0).max(0.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 1, 128);
                let twist_deg = finite_or(self.in_f64(node, "twist_deg"), 0.0);
                let taper = finite_or(self.in_f64(node, "taper"), 1.0).max(0.0);

                let mut curves: Vec<Curve> = Vec::with_capacity(floors + 1);
                for level in 0..=floors {
                    let t = level as f64 / floors as f64;
                    let level_radius = (radius * (1.0 + (taper - 1.0) * t)).max(0.001);
                    let center = Vec3::new(0.0, 0.0, height * t);
                    let profile = Curve::polygon(plane_at(center), level_radius, sides);
                    curves.push(profile.rotate_z_deg(twist_deg * t, center));
                }
                let mesh = loft_curves(&curves, true);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("curves".to_string(), PinValue::CurveList(curves)),
                ]
            }
            "solid.beam" => {
                let start = self.in_vec3(node, "start");
                let end = self.in_vec3(node, "end");
                let width = positive_or(self.in_f64(node, "width"), 0.4);
                let depth = positive_or(self.in_f64(node, "depth"), 0.4);
                // <= 0 end dimensions fall back to width/depth in the geom layer.
                let end_width = finite_or(self.in_f64(node, "end_width"), 0.0);
                let end_depth = finite_or(self.in_f64(node, "end_depth"), 0.0);
                let mesh = match beam_between(start, end, width, depth, end_width, end_depth) {
                    Ok(mesh) => mesh,
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.beam: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.sweep_rect" => {
                let curve = self.in_curve(node, "curve");
                let width = positive_or(self.in_f64(node, "width"), 0.4);
                let depth = positive_or(self.in_f64(node, "depth"), 0.2);
                let up = self.in_vec3(node, "up");
                let mesh = match sweep_rect_along_curve(&curve, width, depth, up) {
                    Ok(mesh) => mesh,
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.sweep_rect: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.loft_sections" => {
                // Web Hermite and native ruled lofts are different geometry.
                // A saved toggle can be wired, so resolve it like any input.
                let align = self.in_bool(node, "align_corners");
                if self.in_bool(node, "smooth") {
                    self.diagnose(
                        Some(&node.id),
                        "error",
                        if align { ALIGN_REFUSAL } else {
                            "Loft Sections: smooth=true requires Web Hermite. Open in Web or turn Smooth off for a ruled loft."
                        }.to_string(),
                    );
                    return Some(vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]);
                }
                let cap = self.in_bool(node, "cap");
                let mut sections: Vec<Curve> = Vec::with_capacity(4);
                for pin in ["a", "b", "c", "d"] {
                    let input = self.resolve_input(node, pin);
                    if matches!(&input, PinValue::CurveList(_)) {
                        let route = match self.incoming.get(&(node.id.clone(), pin.into())) {
                            Some(w) => format!("Wire {}: {}.{} → {}.{}", w.id, w.from_node, w.from_pin, node.id, pin),
                            None => format!("Input {}.{}", node.id, pin),
                        };
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("{route}. solid.loft_sections: expected a single Curve, received CurveList. Connect each section separately or use list.loft_curve_list.{}", if align { ALIGN_REFUSAL } else { "" }),
                        );
                        return Some(vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]);
                    }
                    let section = Self::curve_from_pin(input);
                    if !section.points.is_empty() {
                        sections.push(section);
                    }
                }
                let mesh = if align && !align_rectangle_corners(&mut sections) {
                    self.diagnose(Some(&node.id), "error", ALIGN_REFUSAL.to_string());
                    TriMesh::new("")
                } else if sections.len() < 2 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "solid.loft_sections: at least two non-empty section curves are required."
                            .to_string(),
                    );
                    TriMesh::new("")
                } else {
                    match loft_sections(&sections, cap) {
                        Ok(mesh) => {
                            if mismatched_rectangle_order(&sections) {
                                self.diagnose(Some(&node.id), "warning", "Loft: rectangle corners do not correspond. For straight walls, match the starting corner and winding. Keep the order for intentional twist. 放样：矩形角点错位。直墙请对齐起点和绕向；有意扭转可保留。".to_string());
                            }
                            mesh
                        }
                        Err(e) => {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                format!("solid.loft_sections: {e}"),
                            );
                            TriMesh::new("")
                        }
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- R6 solid editing ---------------------------------------
            "solid.fillet_edge" => {
                let mesh = self.in_geometry(node, "geometry");
                let radius = finite_or(self.in_f64(node, "radius"), 0.1);
                let segments = clamp_usize(self.in_i64(node, "segments"), 0, 16);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(fillet_mesh_edges(&mesh, radius, segments)),
                )]
            }
            "solid.chamfer_edge" => {
                let mesh = self.in_geometry(node, "geometry");
                let distance = finite_or(self.in_f64(node, "distance"), 0.1);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(chamfer_mesh_edges(&mesh, distance)),
                )]
            }
            "solid.shell" => {
                let mesh = self.in_geometry(node, "geometry");
                let thickness = finite_or(self.in_f64(node, "thickness"), 0.1);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(shell_mesh(&mesh, thickness)),
                )]
            }
            "solid.boolean_split" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                let (outside, inside) = boolean_split(&a, &b);
                vec![
                    (
                        "outside".to_string(),
                        PinValue::Geometry(preserve_pbr_from(outside, &a)),
                    ),
                    (
                        "inside".to_string(),
                        PinValue::Geometry(preserve_pbr_from(inside, &a)),
                    ),
                ]
            }
            // ---- R6 solid primitives (exact NURBS, tessellated) ---------
            "solid.ellipsoid" => {
                let center = self.in_vec3(node, "center");
                let rx = positive_or(self.in_f64(node, "rx"), 1.0);
                let ry = positive_or(self.in_f64(node, "ry"), 1.0);
                let rz = positive_or(self.in_f64(node, "rz"), 1.0);
                let u_steps = clamp_usize(self.in_i64(node, "u_steps"), 2, 128);
                let v_steps = clamp_usize(self.in_i64(node, "v_steps"), 2, 128);
                let mesh = match nurbs_ellipsoid(center, rx, ry, rz) {
                    Ok(brep) => tessellate_brep(&brep, u_steps, v_steps),
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.ellipsoid: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.tcone" => {
                let base = self.in_vec3(node, "base");
                let bottom_radius = positive_or(self.in_f64(node, "bottom_radius"), 2.0);
                let top_radius = finite_or(self.in_f64(node, "top_radius"), 1.0).max(0.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                let u_steps = clamp_usize(self.in_i64(node, "u_steps"), 2, 128);
                let v_steps = clamp_usize(self.in_i64(node, "v_steps"), 2, 128);
                let mesh = match nurbs_truncated_cone(base, bottom_radius, top_radius, height) {
                    Ok(brep) => tessellate_brep(&brep, u_steps, v_steps),
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.tcone: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.pyramid" => {
                let base = self.in_vec3(node, "base");
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 64);
                let radius = positive_or(self.in_f64(node, "radius"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                let top_radius = finite_or(self.in_f64(node, "top_radius"), 0.0).max(0.0);
                let u_steps = clamp_usize(self.in_i64(node, "u_steps"), 2, 128);
                let v_steps = clamp_usize(self.in_i64(node, "v_steps"), 2, 128);
                let mesh = match nurbs_pyramid(base, sides, radius, height, top_radius) {
                    Ok(brep) => tessellate_brep(&brep, u_steps, v_steps),
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.pyramid: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.tube" => {
                let base = self.in_vec3(node, "base");
                let outer_radius = positive_or(self.in_f64(node, "outer_radius"), 1.0);
                let inner_radius = positive_or(self.in_f64(node, "inner_radius"), 0.5);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let u_steps = clamp_usize(self.in_i64(node, "u_steps"), 2, 128);
                let v_steps = clamp_usize(self.in_i64(node, "v_steps"), 2, 128);
                let mesh = match nurbs_tube(base, outer_radius, inner_radius, height) {
                    Ok(brep) => tessellate_brep(&brep, u_steps, v_steps),
                    Err(e) => {
                        self.diagnose(Some(&node.id), "warning", format!("solid.tube: {e}"));
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

#[cfg(test)]
mod seam_tests {
    use super::*;
    use tomo_geom::Plane;

    #[test]
    fn opt_in_preserves_source_and_refuses_other_footprints() {
        let a = Curve::rectangle(Plane::xy(), 4.0, 2.0);
        let mut b = Curve::from_polyline(a.points.iter().map(|p| *p + Vec3::unit_z()).collect(), true);
        b.points.reverse();
        b.points.rotate_left(1);
        let original = [a, b];
        let mut aligned = original.clone();
        assert!(align_rectangle_corners(&mut aligned));
        assert!(mismatched_rectangle_order(&original));
        assert_eq!(rectangle_order(&aligned), Some([0, 1, 2, 3]));
        assert_eq!(aligned[0], original[0]);
        aligned[1].points[0].x += 1.0;
        let before = aligned.clone();
        assert!(!align_rectangle_corners(&mut aligned));
        assert_eq!(before, aligned);
    }

    #[test]
    fn rectangle_order_hint_only_for_the_same_footprint() {
        let a = Curve::rectangle(Plane::xy(), 4.0, 2.0);
        let mut b = Curve::from_polyline(a.points.iter().map(|p| *p + Vec3::unit_z()).collect(), true);
        let check = |top: &Curve| mismatched_rectangle_order(&[a.clone(), top.clone()]);
        assert!(!check(&b));
        b.points.rotate_left(1);
        assert!(check(&b));
        b.points.reverse();
        assert!(check(&b));
        b.points.swap(1, 2);
        assert!(!check(&b));
        b.points.swap(1, 2);
        for p in &mut b.points {
            p.x += 0.01;
        }
        assert!(!check(&b));
    }
}
