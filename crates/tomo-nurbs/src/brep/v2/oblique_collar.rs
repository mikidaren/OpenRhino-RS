//! Normal inward extrusion at the end of a translated quarter-sector.
//!
//! The stock's horizontal section at sweep station s is Q+(a,b)s; the
//! removed tool's section is Q+(a,b), for s in [cut,1]. When a,b > 0,
//! every stock point beyond both tool legs is inside the tool's circle:
//! relative to the tool center both coordinates are nonnegative and each
//! is no larger than its coordinate relative to the stock center. Thus
//! the exact subtraction has two cutter planes and one floor, *not* a
//! new swept arc wall. The retained stock circle is clipped at those
//! planes using its rational chart, not chords or fitted intersections.
use super::{edit, primitives::Builder, stable_angle, *};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;
use tomo_geom::{Plane, Vec3};

mod mass;
mod ownership;
#[cfg(test)]
mod tests;

const OP: &str = "push_pull_oblique_inward";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const QUADRANT: ParameterRange = ParameterRange {
    min: 0.,
    max: FRAC_PI_2,
};
const K2: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const K3: [f64; 8] = [0., 0., 0., 0., 1., 1., 1., 1.];
const WEIGHTS: [f64; 3] = [1., 1., 2.];
type R<T> = Result<T, BrepV2Error>;
use Orientation::{Forward as F, Reversed as Rv};

pub(super) const ENDS: [[usize; 2]; 18] = [
    [0, 1],
    [1, 2],
    [2, 0],
    [0, 3],
    [1, 6],
    [6, 4],
    [2, 7],
    [7, 5],
    [3, 4],
    [5, 3],
    [6, 9],
    [9, 10],
    [10, 7],
    [8, 9],
    [10, 8],
    [8, 3],
    [4, 9],
    [10, 5],
];
const LOOPS: [&[(usize, Orientation)]; 9] = [
    &[(2, Rv), (1, Rv), (0, Rv)],
    &[(0, F), (4, F), (5, F), (8, Rv), (3, Rv)],
    &[(2, F), (3, F), (9, Rv), (7, Rv), (6, Rv)],
    &[(1, F), (6, F), (12, Rv), (11, Rv), (10, Rv), (4, Rv)],
    &[(10, F), (16, Rv), (5, Rv)],
    &[(12, F), (7, F), (17, Rv)],
    &[(13, F), (11, F), (14, F)],
    &[(15, F), (8, F), (16, F), (13, Rv)],
    &[(14, Rv), (17, F), (9, F), (15, Rv)],
];

fn err(reason: &str) -> BrepV2Error {
    edit::unstable(OP, reason)
}
fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn uv_line(start: [f64; 2], end: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start,
        end,
        domain: UNIT,
    }
}
fn uv(fr: Plane, p: Vec3) -> [f64; 2] {
    let d = p - fr.origin;
    [d.dot(fr.x_axis), d.dot(fr.y_axis)]
}
fn plane(o: Vec3, x: Vec3, y: Vec3) -> Plane {
    let n = x.cross(y).normalize();
    Plane {
        origin: o,
        x_axis: x,
        y_axis: n.cross(x),
        normal: n,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) frame: Plane,
    pub(super) r: f64,
    top: Vec3,
    floor: Vec3,
    pub(super) d: Vec3,
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) h: f64,
    pub(super) cut: f64,
    pub(super) lo: f64,
    pub(super) hi: f64,
    u0: f64,
    u1: f64,
}

impl Shape {
    fn chart(frame: Plane, r: f64, top: Vec3, floor: Vec3, t: f64) -> R<Option<Self>> {
        RigidPlacement::try_from(frame)?;
        let d = top - frame.origin;
        let [a, b, h] = [frame.x_axis, frame.y_axis, frame.normal].map(|v| d.dot(v));
        let rise = (floor - frame.origin).dot(frame.normal);
        let cut = rise / h;
        let [x, y] = [a, b].map(|v| v * (1. - cut));
        if !(a > t && b > t && rise > t && h - rise > t && r - x.hypot(y) > t) {
            return Ok(None); // different intersections, or no positive-depth corner
        }
        let low_x = (r - y).sqrt() * (r + y).sqrt();
        let high_y = (r - x).sqrt() * (r + x).sqrt();
        let lo = stable_angle::atan2(y, low_x);
        let hi = stable_angle::atan2(high_y, x);
        let u0 = y / (r + low_x);
        let u1 = high_y / (r + x);
        // Bound the stored algebraic root residual in model units, not an
        // angle tolerance. Near a tangent/vanishing residual, the above
        // strict topology is not the right finite clipping case.
        let scale = frame.origin.length() + r + d.length() + floor.length();
        let residual = (r * stable_angle::sin_cos(lo).0 - y)
            .abs()
            .max((r * stable_angle::sin_cos(hi).1 - x).abs());
        if !(u0 > 0. && u0 < u1 && u1 < 1. && residual + 512. * f64::EPSILON * scale <= t) {
            return Err(err(
                "circle-plane trim endpoints cannot be certified at model precision",
            ));
        }
        Ok(Some(Self {
            frame,
            r,
            top,
            floor,
            d,
            a,
            b,
            h,
            cut,
            lo,
            hi,
            u0,
            u1,
        }))
    }
    fn at(self, x: f64, y: f64, s: f64) -> Vec3 {
        self.frame.point_at(x, y) + self.d * s
    }
    pub(super) fn radial(self, theta: f64) -> [f64; 2] {
        let (s, c) = stable_angle::sin_cos(theta);
        [self.r * c, self.r * s]
    }
    pub(super) fn lower(self, theta: f64, s: f64) -> Vec3 {
        let [x, y] = self.radial(theta);
        self.at(x, y, s)
    }
    pub(super) fn height(self, theta: f64, tail: usize) -> f64 {
        let [x, y] = self.radial(theta);
        1. - if tail == 0 { y / self.b } else { x / self.a }
    }
    pub(super) fn cut_line(self, x: f64, y: f64, tail: usize) -> Vec3 {
        // Use the tool's exact plane coordinate directly. The other two
        // coordinates are an affine lift of the true quarter-circle.
        if tail == 0 {
            let s = 1. - y / self.b;
            self.frame.point_at(x + self.a * s, self.b) + self.frame.normal * (self.h * s)
        } else {
            let s = 1. - x / self.a;
            self.frame.point_at(self.a, y + self.b * s) + self.frame.normal * (self.h * s)
        }
    }
    fn circle_poles(self) -> [[f64; 2]; 3] {
        [[self.r, 0.], [self.r, self.r], [0., self.r]]
    }
    pub(super) fn vertices(self) -> [Vec3; 11] {
        [
            self.frame.origin,
            self.lower(0., 0.),
            self.lower(FRAC_PI_2, 0.),
            self.top,
            self.lower(0., 1.),
            self.lower(FRAC_PI_2, 1.),
            self.lower(0., self.cut),
            self.lower(FRAC_PI_2, self.cut),
            self.floor + self.frame.x_axis * self.a + self.frame.y_axis * self.b,
            self.lower(self.lo, self.cut),
            self.lower(self.hi, self.cut),
        ]
    }
    pub(super) fn supports(self) -> [Plane; 6] {
        let f = self.frame;
        let start = self.vertices()[8];
        [
            f,
            plane(f.origin, f.x_axis, self.d),
            plane(f.origin, f.y_axis, -self.d),
            Plane {
                origin: self.floor,
                ..f
            },
            plane(start, f.normal, f.x_axis),
            plane(start, f.y_axis, f.normal),
        ]
    }
    fn graph_curve(self, tail: usize) -> R<NurbsCurve> {
        // x=R(1-u²)/(1+u²), y=2Ru/(1+u²). An affine lift retains
        // the same quadratic weights. Trim the master, not its poles.
        Ok(NurbsCurve::new(
            2,
            K2.to_vec(),
            self.circle_poles()
                .into_iter()
                .zip(WEIGHTS)
                .map(|([x, y], w)| ControlPoint::new(self.cut_line(x, y, tail), w))
                .collect(),
            false,
        )?)
    }
    fn graph_uv(self, tail: usize, rev: bool) -> PCurve2D {
        // Homogeneous cubic for (u, 1-y(u)/b), or (u, 1-x(u)/a).
        // Multiplying all Bernstein coefficients by 3 gives integral W.
        let w = [3., 3., 4., 6.];
        let u = [0., 1., 2., 6.];
        let circle = if tail == 0 {
            [0., 2., 4., 6.]
        } else {
            [3., 3., 2., 0.]
        };
        let p = self.r / if tail == 0 { self.b } else { self.a };
        let mut cp: Vec<_> = (0..4)
            .map(|i| WeightedUv {
                position: [u[i] / w[i], (w[i] - p * circle[i]) / w[i]],
                weight: w[i],
            })
            .collect();
        let mut d = if tail == 0 {
            range(0., self.u0)
        } else {
            range(self.u1, 1.)
        };
        if rev {
            cp.reverse();
            d = range(1. - d.max, 1. - d.min);
        }
        PCurve2D::NurbsCurve {
            degree: 3,
            knots: K3.to_vec(),
            control_points: cp,
            domain: d,
        }
    }
    fn tensor(self) -> R<NurbsSurface> {
        Ok(NurbsSurface::new(
            2,
            1,
            K2.to_vec(),
            vec![0., 0., 1., 1.],
            3,
            2,
            self.circle_poles()
                .into_iter()
                .zip(WEIGHTS)
                .flat_map(|([x, y], w)| {
                    [
                        ControlPoint::new(self.at(x, y, 0.), w),
                        ControlPoint::new(self.at(x, y, 1.), w),
                    ]
                })
                .collect(),
        )?)
    }
}

fn template(shape: Shape, id: BodyId, placement: RigidPlacement) -> R<BrepBodyV2> {
    let p = shape.vertices();
    let mut b = Builder::new(id, placement)?;
    for v in p {
        b.vertex(v);
    }
    let arcs = [
        QUADRANT,
        range(0., shape.lo),
        range(shape.lo, shape.hi),
        range(shape.hi, FRAC_PI_2),
    ];
    let floor_arc = Plane {
        origin: shape.frame.origin + shape.d * shape.cut,
        ..shape.frame
    };
    let cuts = [shape.graph_curve(0)?, shape.graph_curve(1)?];
    let curve_range = [range(0., shape.u0), range(shape.u1, 1.)];
    for (i, [a, z]) in ENDS.into_iter().enumerate() {
        let arc = match i {
            1 => Some((shape.frame, arcs[0])),
            10..=12 => Some((floor_arc, arcs[i - 9])),
            _ => None,
        };
        if let Some((frame, angles)) = arc {
            b.edge(
                a,
                z,
                Curve3D::Arc {
                    frame,
                    radius: shape.r,
                    angles,
                },
                angles,
            );
        } else if i >= 16 {
            b.edge(
                a,
                z,
                Curve3D::NurbsCurve {
                    curve: cuts[i - 16].clone(),
                },
                curve_range[i - 16],
            );
        } else {
            b.line(a, z);
        }
    }
    let supports = shape.supports();
    let s = Surface3D::NurbsSurface {
        surface: shape.tensor()?,
    };
    let cv = [
        None,
        Some([0., 0.]),
        Some([1., 0.]),
        None,
        Some([0., 1.]),
        Some([1., 1.]),
        Some([0., shape.cut]),
        Some([1., shape.cut]),
        None,
        Some([shape.u0, shape.cut]),
        Some([shape.u1, shape.cut]),
    ];
    for (i, ring) in LOOPS.into_iter().enumerate() {
        if (3..=5).contains(&i) {
            let boundary: Vec<_> = ring
                .iter()
                .map(|&(e, o)| {
                    let [a, z] = if o == F {
                        ENDS[e]
                    } else {
                        let [a, z] = ENDS[e];
                        [z, a]
                    };
                    let pc = if e >= 16 {
                        shape.graph_uv(e - 16, o == Rv)
                    } else {
                        uv_line(
                            cv[a].ok_or_else(|| err("missing stock start chart"))?,
                            cv[z].ok_or_else(|| err("missing stock end chart"))?,
                        )
                    };
                    Ok((e, o, pc))
                })
                .collect::<R<_>>()?;
            let domain = match i {
                3 => SurfaceDomain {
                    u: UNIT,
                    v: range(0., shape.cut),
                },
                4 => SurfaceDomain {
                    u: range(0., shape.u0),
                    v: range(shape.cut, 1.),
                },
                _ => SurfaceDomain {
                    u: range(shape.u1, 1.),
                    v: range(shape.cut, 1.),
                },
            };
            b.face(s.clone(), domain, F, boundary);
        } else {
            let f = supports[if i < 3 { i } else { i - 3 }];
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            let mut track = |q: [f64; 2]| {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
                q
            };
            let boundary: Vec<_> = ring
                .iter()
                .map(|&(e, o)| {
                    let [a, z] = if o == F {
                        ENDS[e]
                    } else {
                        let [a, z] = ENDS[e];
                        [z, a]
                    };
                    let [x, y] = [p[a], p[z]].map(|v| track(uv(f, v)));
                    let pc = match e {
                        1 | 11 => PCurve2D::Arc {
                            center: uv(
                                f,
                                if e == 1 {
                                    shape.frame.origin
                                } else {
                                    floor_arc.origin
                                },
                            ),
                            radius: shape.r,
                            angles: if e == 1 { arcs[0] } else { arcs[2] },
                            reversed: o == Rv,
                        },
                        16 | 17 => {
                            let mut c = cuts[e - 16].clone();
                            let mut d = curve_range[e - 16];
                            if o == Rv {
                                c = c.reverse();
                                d = range(1. - d.max, 1. - d.min);
                            }
                            let cp = c
                                .control_points
                                .iter()
                                .map(|cp| WeightedUv {
                                    position: track(uv(f, cp.pos)),
                                    weight: cp.weight,
                                })
                                .collect();
                            PCurve2D::NurbsCurve {
                                degree: 2,
                                knots: c.knots,
                                control_points: cp,
                                domain: d,
                            }
                        }
                        _ => uv_line(x, y),
                    };
                    (e, o, pc)
                })
                .collect();
            b.face(
                Surface3D::Plane { frame: f },
                SurfaceDomain {
                    u: range(lo[0], hi[0]),
                    v: range(lo[1], hi[1]),
                },
                if i == 0 { Rv } else { F },
                boundary,
            );
        }
    }
    b.finish()
}

pub(super) struct Certified {
    pub(super) shape: Shape,
    pub(super) faces: [FaceId; 9],
    pub(super) edges: [EdgeId; 18],
}

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(), [s] if s.kind==ShellKind::Outer)
        && (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
        ) == (11, 18, 9, 9, 36)
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 3
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count()
            == 4
}
fn face_ring<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<&'a Loop> {
    let id = f.outer_loop.as_ref()?;
    b.loops.iter().find(|l| &l.id == id)
}
fn uses<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<Vec<&'a Coedge>> {
    face_ring(b, f)?
        .coedges
        .iter()
        .map(|id| b.coedges.iter().find(|c| &c.id == id))
        .collect()
}
fn owned<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<Vec<&'a Edge>> {
    uses(b, f)?
        .iter()
        .map(|c| b.edges.iter().find(|e| e.id == c.edge))
        .collect()
}
fn sole<T>(mut x: impl Iterator<Item = T>) -> Option<T> {
    let first = x.next()?;
    if x.next().is_some() {
        None
    } else {
        Some(first)
    }
}
fn anchors(b: &BrepBodyV2, t: f64) -> R<Shape> {
    let (frame, r) = sole(b.edges.iter().filter_map(|e| match e.curve {
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if angles == QUADRANT => Some((frame, radius)),
        _ => None,
    }))
    .ok_or_else(|| err("no unique original quarter circle"))?;
    let top = sole(b.edges.iter().filter_map(|e| {
        let Curve3D::Line { start, end } = e.curve else {
            return None;
        };
        let other = if start == frame.origin {
            end
        } else if end == frame.origin {
            start
        } else {
            return None;
        };
        ((other - frame.origin).dot(frame.normal) > t).then_some(other)
    }))
    .ok_or_else(|| err("no unique retained origin rail"))?;
    let floor=sole(b.faces.iter().filter_map(|f| {
        let Surface3D::Plane {frame:fr}=f.surface else {return None};
        (fr.normal==frame.normal && owned(b,f)?.iter().any(|e| matches!(e.curve,Curve3D::Arc{angles,..} if angles.min>0.&&angles.max<FRAC_PI_2)))
            .then_some(fr.origin)
    })).ok_or_else(||err("no clipped planar floor"))?;
    Shape::chart(frame, r, top, floor, t)?.ok_or_else(|| err("invalid finite inward clip envelope"))
}

/// A reconstruction certificate keyed only by geometry and actual ordered
/// ownership, not names, row order, or a trusted marker. Verifies homogeneous
/// curve and surface controls plus all directed UV trims. The ordinary
/// manifold check runs first via validate; no mesh is used for certification.
pub(super) fn certify(b: &BrepBodyV2, t: f64) -> R<Certified> {
    let shape = anchors(b, t)?;
    let canonical = template(shape, b.id.clone(), b.placement)?;
    let mut v = BTreeMap::new();
    for (i, p) in canonical.vertices.iter().enumerate() {
        let same = sole(b.vertices.iter().filter(|q| q.position == p.position))
            .ok_or_else(|| err("inconsistent algebraic clip vertex"))?;
        v.insert(same.id.clone(), i);
    }
    let mut es = Vec::new();
    for (i, e) in canonical.edges.iter().enumerate() {
        let [a, z] = ENDS[i];
        let same = sole(b.edges.iter().filter(|other| {
            v.get(&other.start) == Some(&a)
                && v.get(&other.end) == Some(&z)
                && other.curve == e.curve
                && other.domain == e.domain
        }))
        .ok_or_else(|| err("inconsistent clipped edge master or interval"))?;
        es.push(same.id.clone());
    }
    let mut fs = Vec::new();
    for (i, f) in canonical.faces.iter().enumerate() {
        let same = sole(b.faces.iter().filter(|q| {
            q.surface == f.surface
                && q.domain == f.domain
                && q.orientation == f.orientation
                && q.inner_loops.is_empty()
        }))
        .ok_or_else(|| err("inconsistent retained/cutter face chart"))?;
        let actual = uses(b, same).ok_or_else(|| err("missing clipped ring"))?;
        let template = uses(&canonical, f).ok_or_else(|| err("missing clip template ring"))?;
        let n = actual.len();
        if n != template.len()
            || !(0..n).any(|k| {
                (0..n).all(|j| {
                    let a = actual[(j + k) % n];
                    let q = template[j];
                    a.edge == es[LOOPS[i][j].0]
                        && a.orientation == q.orientation
                        && a.pcurve == q.pcurve
                })
            })
        {
            return Err(err(
                "clip boundary does not certify directed trim ownership",
            ));
        }
        fs.push(same.id.clone());
    }
    Ok(Certified {
        shape,
        faces: fs.try_into().map_err(|_| err("missing clip support"))?,
        edges: es.try_into().map_err(|_| err("missing clip master"))?,
    })
}

pub(super) fn try_inward(
    b: &BrepBodyV2,
    cap: &FaceId,
    distance: f64,
    t: f64,
) -> R<Option<edit::EditedBody>> {
    if distance >= 0.
        || b.faces.len() != 5
        || (b.vertices.len(), b.edges.len()) != (6, 9)
        || !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
    {
        return Ok(None);
    }
    let Some((wall, frame, r, disp)) = sole(b.faces.iter().filter_map(|f| match f.surface {
        Surface3D::ExtrudedSurface {
            profile:
                Curve3D::Arc {
                    frame,
                    radius,
                    angles,
                },
            displacement,
        } if angles == QUADRANT => Some((f, frame, radius, displacement)),
        _ => None,
    })) else {
        return Ok(None);
    };
    let Some((i, picked)) = b.faces.iter().enumerate().find(|(_, f)| &f.id == cap) else {
        return Ok(None);
    };
    if !matches!(picked.surface, Surface3D::Plane { .. }) {
        return Ok(None);
    }
    let n = edit::normal(picked, OP)?;
    if n.distance(frame.normal) * r > t {
        return Ok(None);
    }
    let Some((base, back)) = super::validate::translated_edit_caps(b, i, t)? else {
        return Ok(None);
    };
    if (back + disp).length() > t {
        return Ok(None);
    }
    let Some(base) = b.faces.get(base) else {
        return Err(err("missing translated base owner"));
    };
    let top = frame.origin + disp;
    let h = disp.dot(frame.normal);
    let floor = frame.origin + frame.normal * (h + distance);
    let Some(s) = Shape::chart(frame, r, top, floor, t)? else {
        return Ok(None);
    };
    // Require the actual two radial trims to end at the circle center;
    // a general arc-plus-two-lines polygon is not this quadrant.
    if !s.vertices()[..6].iter().all(|q| {
        b.vertices
            .iter()
            .filter(|v| v.position.distance(*q) <= t)
            .count()
            == 1
    }) {
        return Ok(None);
    }
    let out = template(s, b.id.clone(), b.placement)?;
    ownership::publish(b, out, s, &base.id, cap, &wall.id, t).map(Some)
}

pub(super) use mass::relative_mass;
