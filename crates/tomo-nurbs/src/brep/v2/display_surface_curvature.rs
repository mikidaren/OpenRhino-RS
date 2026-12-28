//! Derived curvature for the exact surface supporting each displayed vertex.
//! The mesh supplies the vertex order and owning face, not its curvature.
use super::super::{BrepBodyV2, Face, FaceId, Orientation, Surface3D};
use super::BodyDisplay;
use crate::NurbsSurface;
use serde::Serialize;
use std::collections::HashMap;
use tomo_geom::Vec3;

type Principal = [f64; 2];

#[derive(Serialize)]
#[serde(untagged)]
pub enum DisplayPrincipalCurvature {
    Uniform(Principal),
    Vertices(Vec<Option<Principal>>),
}

fn ordered(a: f64, b: f64) -> Option<Principal> {
    (a.is_finite() && b.is_finite()).then(|| [a.min(b), a.max(b)])
}

fn spline_curvature(surface: &NurbsSurface, u: f64, v: f64, sign: f64) -> Option<Principal> {
    let (_, su, sv, suu, svv, suv) = surface.second_derivatives_with_mixed(u, v);
    let cross = su.cross(sv);
    let area = cross.length();
    if area <= 0.0 || !area.is_finite() {
        return None;
    }
    let n = cross * (sign / area);
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let (l, m, n2) = (n.dot(suu), n.dot(suv), n.dot(svv));
    let determinant = area * area;
    let gaussian = (l * n2 - m * m) / determinant;
    let mean = (e * n2 - 2.0 * f * m + g * l) / (2.0 * determinant);
    let d = (mean * mean - gaussian).max(0.0).sqrt();
    ordered(mean - d, mean + d)
}

fn curve_at_face(
    face: &Face,
    point: Vec3,
    tol: f64,
    hint: Option<(f64, f64)>,
) -> Option<Principal> {
    let sign = if face.orientation == Orientation::Forward {
        1.0
    } else {
        -1.0
    };
    match &face.surface {
        Surface3D::Plane { .. } => Some([0.0, 0.0]),
        Surface3D::Sphere { radius, .. } => ordered(-sign / radius, -sign / radius),
        Surface3D::Cylinder { radius, .. } => ordered(-sign / radius, 0.0),
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => {
            let q = point - apex_frame.origin;
            let axial = q.dot(apex_frame.normal);
            let radial = (q - apex_frame.normal * axial).length();
            ordered(-sign * semi_angle.cos() / radial, 0.0)
        }
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } => {
            let q = point - frame.origin;
            let radial = (q - frame.normal * q.dot(frame.normal)).length();
            let ct = (radial - major_radius) / minor_radius;
            ordered(-sign / minor_radius, -sign * ct / radial)
        }
        Surface3D::NurbsSurface { surface } => {
            // A regular untrimmed sheet already has a native lattice. Match
            // its UV to the packed world position before using it as a witness.
            if let Some((u, v)) = hint {
                if surface.evaluate(u, v).distance(point) <= tol {
                    return spline_curvature(surface, u, v, sign);
                }
            }
            let (u, v, _, distance) = surface.closest_uv(point);
            if distance > tol {
                return None;
            }
            spline_curvature(surface, u, v, sign)
        }
        _ => None,
    }
}

pub fn principal_at_display_vertices(
    body: &BrepBodyV2,
    display: &BodyDisplay,
    tol: f64,
) -> Option<DisplayPrincipalCurvature> {
    if body
        .faces
        .iter()
        .all(|face| matches!(face.surface, Surface3D::Plane { .. }))
    {
        return Some(DisplayPrincipalCurvature::Uniform([0.0, 0.0]));
    }
    let faces: HashMap<&FaceId, &Face> = body.faces.iter().map(|face| (&face.id, face)).collect();
    let mut owners = vec![None; display.mesh.positions.len()];
    // Tessellators supply the exact face ID for each triangle. Existing
    // first ownership at an analytic shared seam is deterministic.
    for (triangle, face) in display
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&display.triangle_face_ids)
    {
        for &vertex in triangle {
            if let Some(row) = owners.get_mut(vertex as usize) {
                if row.is_none() {
                    *row = faces.get(face).copied();
                }
            }
        }
    }
    let regular_spline = match body.faces.as_slice() {
        [Face {
            surface: Surface3D::NurbsSurface { surface },
            ..
        }] if super::super::extra_surface_ops::candidate(body) => {
            let nu = (surface.num_u * 4).clamp(12, 32);
            let nv = (surface.num_v * 4).clamp(12, 32);
            ((nu + 1) * (nv + 1) == display.mesh.positions.len()).then_some((surface, nu, nv))
        }
        _ => None,
    };
    let same_placement = body.placement == display.placement;
    let values: Vec<_> = display
        .mesh
        .positions
        .iter()
        .zip(owners)
        .enumerate()
        .map(|(i, (p, face))| {
            let p = Vec3::from_f32(*p);
            let p = if same_placement {
                p
            } else {
                body.placement
                    .local_point(display.placement.world_point(p).ok()?)
                    .ok()?
            };
            let hint = regular_spline.map(|(s, nu, nv)| {
                let (u0, u1) = s.domain_u();
                let (v0, v1) = s.domain_v();
                (
                    u0 + (u1 - u0) * (i / (nv + 1)) as f64 / nu as f64,
                    v0 + (v1 - v0) * (i % (nv + 1)) as f64 / nv as f64,
                )
            });
            curve_at_face(face?, p, tol.max(1e-8), hint)
        })
        .collect();
    let first = values.iter().find_map(|row| *row)?;
    if values.iter().all(|value| *value == Some(first)) {
        Some(DisplayPrincipalCurvature::Uniform(first))
    } else {
        Some(DisplayPrincipalCurvature::Vertices(values))
    }
}
