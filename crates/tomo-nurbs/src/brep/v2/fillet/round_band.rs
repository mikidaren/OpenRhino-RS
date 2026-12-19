//! Rolling-ball envelope between a coaxial cylinder and its normal support plane.
//! The meridian is a native quarter circle and the envelope is a true toroidal face.
use super::ring_trim;
use crate::brep::v2::{edit::EditedBody, measure::MassProperties, *};
use std::f64::consts::{FRAC_PI_2 as Q, PI, TAU};
use tomo_geom::{Plane, Vec3};
const FULL: ParameterRange = ParameterRange { min: 0., max: TAU };
const UP: ParameterRange = ParameterRange { min: 0., max: Q };
const DOWN: ParameterRange = ParameterRange { min: -Q, max: 0. };
pub(super) fn roll(
    b: &BrepBodyV2,
    e: &EdgeId,
    r: f64,
    id: FaceId,
    t: f64,
) -> Result<EditedBody, BrepV2Error> {
    let trim = ring_trim::ring_trim(b, e, r, &id, t)?;
    let a = trim.cap_radius;
    if a - r <= t {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "fillet_edge",
            reason: "offset would pinch or invert the toroidal envelope".into(),
        });
    }
    let f = Plane {
        origin: trim.frame.origin + trim.frame.normal * trim.wall_z,
        ..trim.frame
    };
    let v = if trim.top { UP } else { DOWN };
    let profile = Curve3D::Arc {
        frame: meridian_frame(f, a),
        radius: r,
        angles: v,
    };
    trim.sew(
        b,
        id,
        Surface3D::Torus {
            frame: f,
            major_radius: a,
            minor_radius: r,
        },
        v,
        profile,
        v,
        t,
    )
}
fn meridian_frame(f: Plane, a: f64) -> Plane {
    Plane {
        origin: f.origin + f.x_axis * a,
        x_axis: f.x_axis,
        y_axis: f.normal,
        normal: f.x_axis.cross(f.normal),
    }
}
#[derive(Clone, Copy)]
struct End {
    tangency_radius: f64,
    blend_radius: f64,
}
/// One cylinder and the cap/band on each end. Each end must be justified
/// independently from the actual face-owned rails; no parameter history or
/// body ID is used to recognize a previously rounded end.
pub(crate) struct RoundBand {
    frame: Plane,
    radius: f64,
    z0: f64,
    height: f64,
    ends: [End; 2],
}
fn face_edges<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<Vec<&'a Edge>> {
    if !f.inner_loops.is_empty() {
        return None;
    }
    let l = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())?;
    l.coedges
        .iter()
        .map(|id| {
            let c = b.coedges.iter().find(|c| &c.id == id)?;
            b.edges.iter().find(|e| e.id == c.edge)
        })
        .collect()
}
fn rail(b: &BrepBodyV2, frame: Plane, radius: f64) -> Option<&Edge> {
    b.edges.iter().find(|e| {
        e.start == e.end
            && e.domain == FULL
            && e.curve == (Curve3D::Circle { frame, radius })
            && b.vertices
                .iter()
                .any(|v| v.id == e.start && v.position == frame.origin + frame.x_axis * radius)
    })
}
fn has_disk(
    b: &BrepBodyV2,
    frame: Plane,
    r: f64,
    want: &Edge,
    orientation: Orientation,
) -> Option<()> {
    let f = b
        .faces
        .iter()
        .find(|f| f.surface == (Surface3D::Plane { frame }) && f.orientation == orientation)?;
    let v = ParameterRange { min: -r, max: r };
    (face_edges(b, f)?.as_slice() == [want] && f.domain == (SurfaceDomain { u: v, v }))
        .then_some(())
}
pub(crate) fn support(b: &BrepBodyV2) -> Option<RoundBand> {
    // Each regular rim edit introduces a face, two edges, a vertex and four
    // directed uses. Counts only dispatch; all geometry and ownership follows.
    let count = b.faces.len().checked_sub(3)?;
    if !(1..=2).contains(&count)
        || b.shells.len() != 1
        || b.shells[0].kind != ShellKind::Outer
        || b.edges.len() != 3 + 2 * count
        || b.vertices.len() != 2 + count
        || b.coedges.len() != 6 + 4 * count
        || b.loops.len() != 3 + count
    {
        return None;
    }
    let cy = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))?;
    let Surface3D::Cylinder { frame: c, radius } = cy.surface else {
        return None;
    };
    if cy.orientation != Orientation::Forward || cy.domain.u != FULL {
        return None;
    }
    let z0 = cy.domain.v.min;
    let h = cy.domain.v.max - z0;
    if !h.is_finite() || h <= 0. {
        return None;
    }
    let ce = face_edges(b, cy)?;
    let mut ends = [End {
        tangency_radius: radius,
        blend_radius: 0.,
    }; 2];
    let mut matched = 0;
    for (i, end) in ends.iter_mut().enumerate() {
        let top = i == 1;
        let z = if top { cy.domain.v.max } else { z0 };
        let sign = if top { 1. } else { -1. };
        let frame = Plane {
            origin: c.origin + c.normal * z,
            ..c
        };
        let ring = rail(b, frame, radius)?;
        if !ce.contains(&ring) {
            return None;
        }
        let orientation = if top {
            Orientation::Forward
        } else {
            Orientation::Reversed
        };
        let v = if top { UP } else { DOWN };
        let mut candidates = b
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Torus { .. }) && f.domain.v == v);
        let Some(tor) = candidates.next() else {
            has_disk(b, frame, radius, ring, orientation)?;
            continue;
        };
        if candidates.next().is_some()
            || tor.orientation != Orientation::Forward
            || tor.domain.u != FULL
        {
            return None;
        }
        let Surface3D::Torus {
            frame: tf,
            major_radius: a,
            minor_radius: r,
        } = tor.surface
        else {
            return None;
        };
        if !(tf == frame && r > 0. && a > r && a + r == radius && radius - r == a) {
            return None;
        }
        let cap = Plane {
            origin: c.origin + c.normal * (z + sign * r),
            ..c
        };
        if cap.origin != frame.origin + frame.normal * (sign * r) || cap.origin == frame.origin {
            return None;
        }
        let inner = rail(b, cap, a)?;
        has_disk(b, cap, a, inner, orientation)?;
        let te = face_edges(b, tor)?;
        if !te.contains(&ring) || !te.contains(&inner) {
            return None;
        }
        let meridian = b.edges.iter().find(|e| {
            e.domain == v
                && e.curve
                    == (Curve3D::Arc {
                        frame: meridian_frame(frame, a),
                        radius: r,
                        angles: v,
                    })
        })?;
        if te.iter().filter(|e| **e == meridian).count() != 2 {
            return None;
        }
        *end = End {
            tangency_radius: a,
            blend_radius: r,
        };
        matched += 1;
    }
    if matched != count {
        return None;
    }
    Some(RoundBand {
        frame: c,
        radius,
        z0,
        height: h,
        ends,
    })
}
impl End {
    // Normalized disk volume and its first local axial moment, obtained
    // from integrating (a+sqrt(r²-s²))² in s from zero to r.
    fn section(self) -> (f64, f64) {
        let (a, r) = (self.tangency_radius, self.blend_radius);
        (
            a * a * r + PI * a * r * r / 2. + (2. / 3.) * r.powi(3),
            a * a * r * r / 2. + (2. / 3.) * a * r.powi(3) + r.powi(4) / 4.,
        )
    }
    fn area(self) -> f64 {
        let (a, r) = (self.tangency_radius, self.blend_radius);
        PI * a * a + 2. * PI * r * (Q * a + r)
    }
}
impl RoundBand {
    fn amounts(&self) -> (f64, f64) {
        let h = self.height;
        let cv = self.radius * self.radius * h;
        let (b, bm) = self.ends[0].section();
        let (t, tm) = self.ends[1].section();
        (cv + b + t, cv * (h / 2.) - bm + t * h + tm)
    }
    pub(crate) fn volume(&self) -> f64 {
        PI * self.amounts().0
    }
    pub(crate) fn measure(&self, b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
        let (v, m) = self.amounts();
        let h = self.height;
        let area = 2. * PI * self.radius * h + self.ends[0].area() + self.ends[1].area();
        let f = self.frame;
        let o = b.placement.world_vector(f.origin + f.normal * self.z0)?;
        let n = b.placement.world_vector(f.normal)?;
        let x = b.placement.world_vector(f.x_axis)?;
        let y = b.placement.world_vector(f.y_axis)?;
        let support = |u: f64, v: f64, w: f64| {
            let q = u.hypot(v);
            let top = w >= 0.;
            let end = self.ends[usize::from(top)];
            (if top { h * w } else { 0. }) + end.tangency_radius * q + end.blend_radius * q.hypot(w)
        };
        let hi = Vec3::new(
            support(x.x, y.x, n.x),
            support(x.y, y.y, n.y),
            support(x.z, y.z, n.z),
        );
        let lo = Vec3::new(
            support(x.x, y.x, -n.x),
            support(x.y, y.y, -n.y),
            support(x.z, y.z, -n.z),
        );
        measure::checked(area, PI * v, o + n * (m / v), o - lo, o + hi)
    }
}
