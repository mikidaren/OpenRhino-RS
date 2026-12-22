//! Finite authored wire extrusion. No mesh, unbounded-plane fallback, or temporary scene entities.
use super::*;
use crate::brep::v2::{
    extrude_options,
    sweep_extrude::{self, PlanarProfile, ProfileSegment},
    Curve3D,
};
use tomo_geom::{Plane, Vec3};

enum Blade {
    Sheet(BrepBodyV2),
    Solid(BrepBodyV2),
}
fn coord(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn axis(i: usize) -> Vec3 {
    match i {
        0 => Vec3::new(1., 0., 0.),
        1 => Vec3::new(0., 1., 0.),
        _ => Vec3::new(0., 0., 1.),
    }
}
fn cardinal(v: Vec3) -> Result<usize> {
    let q = coord(v);
    let mut ids = (0..3).filter(|&i| q[i] != 0.);
    let first = ids
        .next()
        .ok_or_else(|| invalid("WireCut: zero direction"))?;
    if ids.next().is_some() || !q[first].is_finite() {
        return Err(invalid("WireCut: finite cardinal direction required"));
    }
    Ok(first)
}
fn shifted(a: Vec3, b: Vec3) -> Result<Vec3> {
    let s = a + b;
    for ((a, b), s) in coord(a).into_iter().zip(coord(b)).zip(coord(s)) {
        let z = s - a;
        if !s.is_finite() || (a - (s - z)) + (b - z) != 0. {
            return Err(invalid(
                "WireCut: finite endpoint not exactly representable",
            ));
        }
    }
    Ok(s)
}
fn profile(pts: &[Vec3], u: Vec3, v: Vec3) -> Result<PlanarProfile> {
    let normal = u.cross(v);
    // Zero in-plane origins preserve large coordinates without subtraction.
    let origin = normal * pts[0].dot(normal);
    let uv = |p: Vec3| [p.dot(u), p.dot(v)];
    if pts
        .iter()
        .any(|&p| p != origin + u * p.dot(u) + v * p.dot(v))
    {
        return Err(invalid(
            "WireCut: profile is not in an exact cardinal plane",
        ));
    }
    Ok(PlanarProfile {
        frame: Plane {
            origin,
            x_axis: u,
            y_axis: v,
            normal,
        },
        outer: (0..pts.len())
            .map(|i| ProfileSegment::Line {
                start: uv(pts[i]),
                end: uv(pts[(i + 1) % pts.len()]),
            })
            .collect(),
        holes: vec![],
    })
}
fn blade(wire: &Curve3D, direction: Vec3, depth: f64, both: bool, id: BodyId) -> Result<Blade> {
    if !depth.is_finite() || depth == 0. {
        return Err(invalid(
            "WireCut: finite nonzero penetration depth required",
        ));
    }
    let di = cardinal(direction)?;
    let direction = axis(di) * coord(direction)[di].signum();
    let delta = direction * depth;
    match wire {
        Curve3D::Line { start, end } => {
            let wi = cardinal(*end - *start)?;
            if wi == di {
                return Err(invalid("WireCut: open wire parallel to extrusion"));
            }
            let a = if both {
                shifted(*start, -delta)?
            } else {
                *start
            };
            let b = if both { shifted(*end, -delta)? } else { *end };
            let c = shifted(*end, delta)?;
            let d = shifted(*start, delta)?;
            let u = axis(wi) * (coord(*end)[wi] - coord(*start)[wi]).signum();
            let v = axis(di) * coord(delta)[di].signum();
            Ok(Blade::Sheet(sweep_extrude::create_planar_srf(
                id,
                &profile(&[a, b, c, d], u, v)?,
                GEOMETRY_TOLERANCE,
            )?))
        }
        _ => {
            let p=match wire {
                Curve3D::Circle{frame,radius}=>PlanarProfile{frame:*frame,holes:vec![],outer:vec![ProfileSegment::Arc{center:[0.,0.],radius:*radius,start_angle:0.,sweep_angle:std::f64::consts::TAU}]},
                Curve3D::NurbsCurve{curve} if curve.closed && curve.degree==1 && (4..=257).contains(&curve.control_points.len())=>{
                    let pts:Vec<_>=curve.control_points.iter().map(|c|c.pos).collect();
                    let n=pts.len();
                    if pts.first()!=pts.last() || curve.control_points.iter().any(|c|c.weight!=1.) ||
                       curve.knots.len()!=n+2 || curve.knots[0]!=curve.knots[1] || curve.knots[n]!=curve.knots[n+1] ||
                       curve.knots[1..=n].windows(2).any(|p|p[0]>=p[1]){
                        return Err(invalid("WireCut: closed wire requires a continuous clamped linear ring"))
                    }
                    let flat=(0..3).find(|&i|pts.iter().all(|&p|coord(p)[i]==coord(pts[0])[i])).ok_or_else(||invalid("WireCut: noncardinal or nonplanar closed wire"))?;
                    profile(&pts[..n-1],axis((flat+1)%3),axis((flat+2)%3))?
                }
                _=>return Err(invalid("WireCut: requires a finite straight open line or certified closed planar profile")),
            };
            Ok(Blade::Solid(extrude_options::extrude_direction(
                id,
                &p,
                direction,
                depth,
                both,
                GEOMETRY_TOLERANCE,
            )?))
        }
    }
}
impl KernelSessionV2 {
    pub(in super::super) fn prepare_wire_cut(
        &self,
        wire: EntityIdV2,
        targets: Vec<EntityIdV2>,
        direction: Vec3,
        depth: f64,
        both_sides: bool,
        keep_all: bool,
        output_prefix: String,
    ) -> Result<Option<EntityEdit>> {
        if targets.is_empty()
            || targets.len() > 64
            || !distinct(&targets)
            || targets.contains(&wire)
        {
            return Err(invalid(
                "WireCut: one wire and one to 64 distinct solids required",
            ));
        }
        valid_id(&output_prefix, "WireCut output prefix")?;
        self.check_exact_edit_access(std::slice::from_ref(&wire))?;
        self.check_exact_edit_access(&targets)?;
        let Some(KernelEntityV2::Curve { curve, .. }) = self.entity(&wire) else {
            return Err(invalid("WireCut: selected wire must be an exact curve"));
        };
        let blade_id = BodyId(format!("{output_prefix}:blade"));
        if targets.iter().any(|id| id.0 == blade_id.0) {
            return Err(invalid("WireCut: internal blade identity collision"));
        }
        let cutter = blade(curve, direction, depth, both_sides, blade_id)?;
        let mut parts = Vec::with_capacity(targets.len());
        for (i, id) in targets.iter().enumerate() {
            let b = self.body(id)?;
            let left = BodyId(format!("{output_prefix}:{i}:0"));
            let right = BodyId(format!("{output_prefix}:{i}:1"));
            let (a, z) = match &cutter {
                Blade::Sheet(sheet) => {
                    let p = sheets::cutter_plane(b, sheet)?;
                    let s = edit::split_plane(
                        b,
                        p,
                        left,
                        right,
                        crate::brep::v2::FaceId(format!("{output_prefix}:{i}:section")),
                        GEOMETRY_TOLERANCE,
                    )?;
                    (s.negative, s.positive)
                }
                Blade::Solid(s) => {
                    super::super::session_boolean::wire_split_pair(b, s, left, right)?
                }
            };
            let mut out = vec![KernelEntityV2::Body { body: a }];
            if keep_all {
                out.push(KernelEntityV2::Body { body: z })
            }
            parts.push((vec![id.clone()], out, vec![]));
        }
        self.finish_replacement_parts(parts)
    }
}

#[cfg(test)]
#[path = "session_wire_cut_tests.rs"]
mod tests;
