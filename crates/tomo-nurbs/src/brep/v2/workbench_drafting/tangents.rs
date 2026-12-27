//! Optional tangent edges: test the two real surface normals at shared
//! edge samples. Affine occurrence transforms preserve tangency, so both
//! normals can safely be computed in the same native body-local chart.
use super::super::{stable_angle::sin_cos, Coedge, Edge, PCurve2D};
use super::*;
fn uv(c: &Coedge, s: f64) -> [f64; 2] {
    let s = if c.orientation == Orientation::Forward {
        s
    } else {
        1. - s
    };
    match &c.pcurve {
        PCurve2D::Line { start, end, .. } => mix(*start, *end, s),
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let f = if *reversed { 1. - s } else { s };
            let (si, co) = sin_cos(angles.min + (angles.max - angles.min) * f);
            [center[0] + radius * co, center[1] + radius * si]
        }
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } => {
            let c = crate::NurbsCurve {
                degree: *degree,
                knots: knots.clone(),
                control_points: control_points
                    .iter()
                    .map(|p| {
                        crate::ControlPoint::new(
                            Vec3::new(p.position[0], p.position[1], 0.),
                            p.weight,
                        )
                    })
                    .collect(),
                closed: false,
            };
            let p = c.evaluate(domain.min + (domain.max - domain.min) * s);
            [p.x, p.y]
        }
    }
}
fn derivative(c: &Curve3D, t: f64) -> Vec3 {
    match c {
        Curve3D::Line { start, end } => *end - *start,
        Curve3D::NurbsCurve { curve } => curve.derivative(t),
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            let (s, c) = sin_cos(t);
            (frame.y_axis * c - frame.x_axis * s) * *radius
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let (s, c) = sin_cos(t);
            frame.y_axis * (radius_y * c) - frame.x_axis * (radius_x * s)
        }
    }
}
fn normal(f: &Face, co: &Coedge, s: f64, p: Vec3) -> Vec3 {
    match &f.surface {
        Surface3D::Plane { frame } => frame.normal,
        Surface3D::Sphere { frame, .. } => (p - frame.origin).normalize(),
        Surface3D::Cylinder { frame, .. } => {
            let r = p - frame.origin;
            (r - frame.normal * r.dot(frame.normal)).normalize()
        }
        Surface3D::Cone {
            apex_frame: frame,
            semi_angle,
        } => {
            let r = p - frame.origin;
            let (si, c) = sin_cos(*semi_angle);
            let perp = (r - frame.normal * r.dot(frame.normal)).normalize();
            (perp * c - frame.normal * si).normalize()
        }
        Surface3D::Torus {
            frame,
            major_radius,
            ..
        } => {
            let r = p - frame.origin;
            let ring = (r - frame.normal * r.dot(frame.normal)).normalize();
            (r - ring * *major_radius).normalize()
        }
        Surface3D::NurbsSurface { surface } => {
            let [u, v] = uv(co, s);
            let (_, su, sv) = surface.derivatives(u, v);
            su.cross(sv).normalize()
        }
        Surface3D::ExtrudedSurface {
            profile,
            displacement,
        } => derivative(profile, uv(co, s)[0])
            .cross(*displacement)
            .normalize(),
        Surface3D::RevolvedSurface {
            profile,
            axis_origin,
            axis_direction,
        } => {
            let [u, v] = uv(co, s);
            let axis = axis_direction.normalize();
            let (s, c) = sin_cos(v);
            let du = derivative(profile, u);
            let rotated = du * c + axis.cross(du) * s + axis * (axis.dot(du) * (1. - c));
            rotated.cross(axis.cross(p - *axis_origin)).normalize()
        }
    }
}
pub(super) fn shared_tangent(e: &Edge, a: (&Face, &Coedge), b: (&Face, &Coedge)) -> bool {
    if a.0.surface == b.0.surface {
        return true;
    }
    [0.125, 0.5, 0.875].into_iter().all(|s| {
        let p = geometry::eval(&e.curve, e.domain.min + (e.domain.max - e.domain.min) * s);
        let (na, nb) = (normal(a.0, a.1, s, p), normal(b.0, b.1, s, p));
        na.length() > 0. && nb.length() > 0. && na.cross(nb).length() <= 1e-9
    })
}
