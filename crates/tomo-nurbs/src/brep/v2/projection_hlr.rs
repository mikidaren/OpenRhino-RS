//! Exact, bounded orthographic hidden-line classification against planar B-Rep
//! masks with straight exterior/interior rings, certified axial cylinder caps,
//! exact spherical and polynomial graph depth masks. Analytic projected masters
//! are never replaced by sampled lines. Unsupported intervals fail closed.
use super::projection::{ProjectedCurve, ProjectedEdge, ProjectionFrame};
use super::{
    validate::validate, BodyId, BrepBodyV2, BrepV2Error, Curve3D, EdgeId, FaceId, Orientation,
    PCurve2D, ParameterRange, Surface3D,
};
use std::cmp::Ordering::{self, Equal, Greater, Less};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2 as Q, PI, TAU};
use tomo_geom::{Plane, Vec3};

#[path = "projection_face_hit.rs"]
pub mod face_hit;

#[path = "projection_graph_hlr.rs"]
mod graph;
#[path = "projection_sphere_hlr.rs"]
mod sphere;

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "projection.hidden_line";
const MAX_BODIES: usize = 32;
const MAX_FACES: usize = 256;
const MAX_RAILS: usize = 2048;
const MAX_CANDIDATES: usize = 768;
const MAX_EVENTS: usize = 2048;
const MAX_SPANS: usize = 8192;
const ANGLES: [f64; 5] = [0., Q, PI, 3. * Q, TAU];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    Hidden,
}

/// Every strictly front covering face, in stable author-ID order. This is
/// not a nearest-face claim. The occluding closed region includes hole rims,
/// but not the interior of any hole.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FaceOccluder {
    pub body: BodyId,
    pub face: FaceId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisibilitySpan {
    pub body: BodyId,
    pub edge: EdgeId,
    /// Increasing interval on the original analytic master (never a refit).
    pub interval: ParameterRange,
    pub visibility: Visibility,
    pub occluders: Vec<FaceOccluder>,
}

fn unsupported(s: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: s.into(),
    }
}
fn unresolved(s: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: s.into(),
    }
}
fn arithmetic() -> BrepV2Error {
    unresolved("exact visibility predicate exceeded its bounded dyadic arithmetic")
}

/// A normalized signed integer times 2^e. We never shift a signed value
/// without multiplication overflow checks, and never substitute f64 signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct D(i128, i32);
impl D {
    const ZERO: Self = Self(0, 0);
    const ONE: Self = Self(1, 0);
    fn normalize(m: i128, e: i32) -> Self {
        if m == 0 {
            return Self::ZERO;
        }
        let k = m.trailing_zeros();
        Self(m >> k, e + k as i32)
    }
    fn f(v: f64) -> R<Self> {
        if !v.is_finite() {
            return Err(arithmetic());
        }
        let bits = v.to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i32;
        let k = (bits & ((1u64 << 52) - 1)) as i128;
        let m = if exp == 0 { k } else { k | (1i128 << 52) };
        Ok(Self::normalize(
            if bits >> 63 != 0 { -m } else { m },
            if exp == 0 { -1074 } else { exp - 1075 },
        ))
    }
    fn sign(self) -> Ordering {
        self.0.cmp(&0)
    }
    fn neg(self) -> R<Self> {
        Ok(Self(self.0.checked_neg().ok_or_else(arithmetic)?, self.1))
    }
    fn abs(self) -> R<Self> {
        if self.sign() == Less {
            self.neg()
        } else {
            Ok(self)
        }
    }
    fn add(self, b: Self) -> R<Self> {
        if self == Self::ZERO {
            return Ok(b);
        }
        if b == Self::ZERO {
            return Ok(self);
        }
        if self.1 == b.1 && self.0.unsigned_abs() == b.0.unsigned_abs() && self.sign() != b.sign() {
            return Ok(Self::ZERO);
        }
        let e = self.1.min(b.1);
        let shift = |v: Self| {
            let m = 1i128
                .checked_shl((v.1 - e) as u32)
                .filter(|k| *k > 0)
                .ok_or_else(arithmetic)?;
            v.0.checked_mul(m).ok_or_else(arithmetic)
        };
        Ok(Self::normalize(
            shift(self)?.checked_add(shift(b)?).ok_or_else(arithmetic)?,
            e,
        ))
    }
    fn sub(self, b: Self) -> R<Self> {
        self.add(b.neg()?)
    }
    fn mul(self, b: Self) -> R<Self> {
        Ok(Self::normalize(
            self.0.checked_mul(b.0).ok_or_else(arithmetic)?,
            self.1 + b.1,
        ))
    }
    fn cmp(self, b: Self) -> R<Ordering> {
        Ok(self.sub(b)?.sign())
    }
}
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}
#[derive(Clone, Copy, Debug)]
struct Ratio {
    n: D,
    d: D,
}
impl Ratio {
    fn new(mut n: D, mut d: D) -> R<Self> {
        if d == D::ZERO {
            return Err(arithmetic());
        }
        if d.sign() == Less {
            n = n.neg()?;
            d = d.neg()?;
        }
        if n == D::ZERO {
            return Ok(Self::from_d(n));
        }
        let g = gcd(n.0.unsigned_abs(), d.0 as u128) as i128;
        Ok(Self {
            n: D(n.0 / g, n.1 - d.1),
            d: D(d.0 / g, 0),
        })
    }
    fn from_d(n: D) -> Self {
        Self { n, d: D::ONE }
    }
    fn cmp(self, b: Self) -> R<Ordering> {
        self.n.mul(b.d)?.cmp(b.n.mul(self.d)?)
    }
    fn midpoint(self, b: Self) -> R<Self> {
        Self::new(
            self.n.mul(b.d)?.add(b.n.mul(self.d)?)?,
            self.d.mul(b.d)?.mul(D(1, 1))?,
        )
    }
    fn exact_float(self) -> R<f64> {
        let unrepresentable =
            || unresolved("visibility boundary is not exactly representable on the line master");
        if self.d != D::ONE {
            return Err(unrepresentable());
        }
        let D(m, e) = self.n;
        if m == 0 {
            return Ok(0.);
        }
        if m.unsigned_abs().ilog2() >= 53 || !(-1074..=1023).contains(&e) {
            return Err(unrepresentable());
        }
        let scale = f64::from_bits(if e >= -1022 {
            ((e + 1023) as u64) << 52
        } else {
            1u64 << (e + 1074)
        });
        let x = (m as f64) * scale;
        if D::f(x).ok() != Some(self.n) {
            return Err(unrepresentable());
        }
        Ok(x)
    }
}
type P2 = [D; 2];
type P3 = [D; 3];
fn p3(p: [f64; 3]) -> R<P3> {
    Ok([D::f(p[0])?, D::f(p[1])?, D::f(p[2])?])
}
fn vec(p: Vec3) -> R<P3> {
    p3([p.x, p.y, p.z])
}
fn sub3(a: P3, b: P3) -> R<P3> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?, a[2].sub(b[2])?])
}
fn cross3(a: P3, b: P3) -> R<P3> {
    Ok([
        a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
        a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,
        a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?,
    ])
}
fn dot(a: P3, b: P3) -> R<D> {
    a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)
}
fn xy(a: P3) -> P2 {
    [a[0], a[1]]
}

#[derive(Clone, Copy)]
struct RegionSide {
    p: P2,
    q: P2,
    delta: P2,
}
impl RegionSide {
    fn line(p: P2, q: P2) -> R<Self> {
        Ok(Self {
            p,
            q,
            delta: [q[0].sub(p[0])?, q[1].sub(p[1])?],
        })
    }
    fn support(&self, c: CameraCurve) -> R<F> {
        Ok(F {
            a: self.delta[0]
                .mul(c.p[1].sub(self.p[1])?)?
                .sub(self.delta[1].mul(c.p[0].sub(self.p[0])?)?)?,
            b: self.delta[0].mul(c.a[1])?.sub(self.delta[1].mul(c.a[0])?)?,
            c: self.delta[0].mul(c.b[1])?.sub(self.delta[1].mul(c.b[0])?)?,
        })
    }
}
struct PlanarMask {
    origin: P3,
    normal: P3,
    rings: Vec<Vec<RegionSide>>,
    disk_radius_sq: Option<D>,
}
enum MaskKind {
    Planar(PlanarMask),
    Sphere(sphere::SphereMask),
    Graph(graph::GraphMask),
}
struct Mask {
    owner: FaceOccluder,
    kind: MaskKind,
    bounds: [P2; 2],
}
impl PlanarMask {
    fn depth(&self, c: CameraCurve) -> R<F> {
        let n = self.normal;
        let mut f = F {
            a: dot(n, sub3(self.origin, c.p)?)?,
            b: dot(n, c.a)?.neg()?,
            c: dot(n, c.b)?.neg()?,
        };
        if n[2].sign() == Less {
            f = F {
                a: f.a.neg()?,
                b: f.b.neg()?,
                c: f.c.neg()?,
            };
        }
        Ok(f)
    }
}
impl Mask {
    fn disjoint_box(&self, bounds: [P2; 2]) -> R<bool> {
        for axis in 0..2 {
            if bounds[1][axis].cmp(self.bounds[0][axis])? == Less
                || bounds[0][axis].cmp(self.bounds[1][axis])? == Greater
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn exact_lift(f: Plane, uv: [f64; 2], p: Vec3) -> R<()> {
    let (o, x, y, q) = (vec(f.origin)?, vec(f.x_axis)?, vec(f.y_axis)?, vec(p)?);
    let (u, v) = (D::f(uv[0])?, D::f(uv[1])?);
    for i in 0..3 {
        if o[i].add(x[i].mul(u)?)?.add(y[i].mul(v)?)? != q[i] {
            return Err(unresolved(
                "planar occluder trim is not an exact lift of its authored spatial edge",
            ));
        }
    }
    Ok(())
}
/// Prove the authored range really terminates at the recorded 3D topology.
/// Merely validating within a length tolerance is not sufficient for a mask.
fn exact_line_ends(master: [Vec3; 2], span: ParameterRange, vertices: [Vec3; 2]) -> R<()> {
    let a = vec(master[0])?;
    let d = sub3(vec(master[1])?, a)?;
    for (t, expected) in [span.min, span.max].into_iter().zip(vertices) {
        let t = D::f(t)?;
        let expected = vec(expected)?;
        for i in 0..3 {
            if a[i].add(d[i].mul(t)?)? != expected[i] {
                return Err(unresolved(
                    "occlusion trim endpoint differs from its exact line restriction",
                ));
            }
        }
    }
    Ok(())
}

/// The existing solid/rim certificate ties both projected cap discs back
/// to the authored closed cylinder. Its axial wall is edge-on: it has no
/// filled projected area. Keep both caps, not just the nearest one.
fn axial_cap_masks(body: &BrepBodyV2, view: &ProjectionFrame, tolerance: f64) -> R<Vec<Mask>> {
    use super::projection_cylinder::make_2d_isolated_cylinder;
    let drawing = make_2d_isolated_cylinder(std::slice::from_ref(body), view, tolerance)?;
    let [near, far] = drawing.pieces() else {
        return Err(unsupported(
            "cylinder mask requires an axial orthographic view",
        ));
    };
    let near_face = far
        .occluding_face
        .as_ref()
        .ok_or_else(|| unsupported("missing axial cap"))?;
    let mut planes = body
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Plane { .. }));
    let a = planes
        .next()
        .ok_or_else(|| unsupported("missing cylinder cap"))?;
    let b = planes
        .next()
        .ok_or_else(|| unsupported("missing cylinder cap"))?;
    let far_face = if &a.id == near_face {
        &b.id
    } else if &b.id == near_face {
        &a.id
    } else {
        return Err(unsupported("unowned axial cap"));
    };
    if planes.next().is_some() || near.occluding_face.is_some() {
        return Err(unsupported("unexpected cylinder caps"));
    }
    let mut masks = Vec::new();
    for (piece, face) in [(near, near_face), (far, far_face)] {
        let ProjectedCurve::Conic {
            center,
            cosine,
            sine,
        } = piece.curve
        else {
            return Err(unsupported("axial cap requires exact projected circle"));
        };
        let (o, a, b) = (p3(center)?, p3(cosine)?, p3(sine)?);
        if a[2] != D::ZERO
            || b[2] != D::ZERO
            || dot(a, b)? != D::ZERO
            || dot(a, a)? != dot(b, b)?
            || dot(a, a)?.sign() != Greater
        {
            return Err(unresolved("cap is not an exact projected circle"));
        }
        // Sum of absolute components bounds the whole circle without sqrt.
        let mut bounds = [xy(o); 2];
        for i in 0..2 {
            let ext = a[i].abs()?.add(b[i].abs()?)?;
            bounds[0][i] = o[i].sub(ext)?;
            bounds[1][i] = o[i].add(ext)?;
        }
        masks.push(Mask {
            owner: FaceOccluder {
                body: body.id.clone(),
                face: face.clone(),
            },
            kind: MaskKind::Planar(PlanarMask {
                origin: o,
                normal: [D::ZERO, D::ZERO, D::ONE],
                rings: Vec::new(),
                disk_radius_sq: Some(dot(a, a)?),
            }),
            bounds,
        });
    }
    Ok(masks)
}

/// A planar graph companion wall can have a curved eave. If its
/// authored plane has rank one in the drawing chart, no trim on that plane
/// can enclose filled projected area. Prove the rank using exact composed
/// basis coefficients, not a tolerance-normalized world normal.
fn plane_edge_on(body: &BrepBodyV2, frame: Plane, view: &ProjectionFrame) -> R<bool> {
    let pose = body.placement.frame();
    let axes = [vec(pose.x_axis)?, vec(pose.y_axis)?, vec(pose.normal)?];
    let row = |axis: Vec3| -> R<P3> {
        let a = vec(axis)?;
        Ok([dot(a, axes[0])?, dot(a, axes[1])?, dot(a, axes[2])?])
    };
    let (r, u) = (row(view.right())?, row(view.up())?);
    let (x, y) = (vec(frame.x_axis)?, vec(frame.y_axis)?);
    Ok(dot(r, x)?
        .mul(dot(u, y)?)?
        .sub(dot(r, y)?.mul(dot(u, x)?)?)?
        == D::ZERO)
}

fn mask_table(bodies: &[BrepBodyV2], view: &ProjectionFrame, tolerance: f64) -> R<Vec<Mask>> {
    mask_table_with_edge_on(bodies, view, tolerance, &mut |_, _, _| Ok(()))
}

// HLR wants only filled masks. Face identity queries also need to notice an
// edge-on sheet on the actual ray; pass it only *after* native trims,
// placement, closure and exact planarity have been certified.
fn mask_table_with_edge_on(
    bodies: &[BrepBodyV2],
    view: &ProjectionFrame,
    tolerance: f64,
    edge_on: &mut dyn FnMut(P3, P3, &[Vec<P3>]) -> R<()>,
) -> R<Vec<Mask>> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a positive finite validation tolerance".into(),
        });
    }
    // Resource checks run before validation or allocating lookup maps.
    let mut faces = 0usize;
    let mut rails = 0usize;
    if bodies.len() > MAX_BODIES {
        return Err(unsupported("too many occluding bodies"));
    }
    for b in bodies {
        faces = faces.checked_add(b.faces.len()).ok_or_else(arithmetic)?;
        rails = rails.checked_add(b.coedges.len()).ok_or_else(arithmetic)?;
        let mut borrowed = 0usize;
        for ring in &b.loops {
            borrowed = borrowed
                .checked_add(ring.coedges.len())
                .ok_or_else(arithmetic)?;
        }
        if faces > MAX_FACES
            || rails > MAX_RAILS
            || borrowed > MAX_RAILS
            || b.shells.iter().any(|s| s.faces.len() > MAX_FACES)
            || b.faces.iter().any(|f| f.inner_loops.len() > MAX_RAILS)
            || b.vertices.len() > MAX_RAILS
            || b.edges.len() > MAX_RAILS
            || b.loops.len() > MAX_RAILS
            || b.shells.len() > MAX_FACES
        {
            return Err(unsupported("planar visibility ownership budget exceeded"));
        }
    }
    let mut masks = Vec::new();
    let mut ids = BTreeSet::new();
    for b in bodies {
        if !ids.insert(&b.id) {
            return Err(unsupported("duplicate occluder body ID"));
        }
        validate(b, tolerance)?;
        if b.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        {
            masks.extend(axial_cap_masks(b, view, tolerance)?);
            continue;
        }
        if b.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Sphere { .. }))
        {
            masks.extend(sphere::masks(b, view)?);
            continue;
        }
        let has_graph = b
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }));
        let loops: BTreeMap<_, _> = b.loops.iter().map(|v| (&v.id, v)).collect();
        let uses: BTreeMap<_, _> = b.coedges.iter().map(|v| (&v.id, v)).collect();
        let edges: BTreeMap<_, _> = b.edges.iter().map(|v| (&v.id, v)).collect();
        let verts: BTreeMap<_, _> = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
        for f in &b.faces {
            if matches!(f.surface, Surface3D::NurbsSurface { .. }) {
                let g = graph::GraphMask::from_face(b, f, view)?;
                masks.push(Mask {
                    owner: FaceOccluder {
                        body: b.id.clone(),
                        face: f.id.clone(),
                    },
                    bounds: g.bounds,
                    kind: MaskKind::Graph(g),
                });
                continue;
            }
            let Surface3D::Plane { frame } = f.surface else {
                return Err(unsupported(
                    "nonplanar occluding supports have no planar visibility certificate",
                ));
            };
            if has_graph && plane_edge_on(b, frame, view)? {
                continue;
            }
            let Some(outer) = &f.outer_loop else {
                return Err(unsupported("planar occluding support has no outer ring"));
            };
            let mut rings = Vec::new();
            for id in std::iter::once(outer).chain(f.inner_loops.iter()) {
                let l = loops
                    .get(id)
                    .ok_or_else(|| unsupported("missing occlusion loop"))?;
                let mut ring = Vec::new();
                let mut tail = None;
                for id in &l.coedges {
                    let c = uses
                        .get(id)
                        .ok_or_else(|| unsupported("missing occlusion coedge"))?;
                    let e = edges
                        .get(&c.edge)
                        .ok_or_else(|| unsupported("missing occlusion master"))?;
                    let PCurve2D::Line { start, end, .. } = c.pcurve else {
                        return Err(unsupported("occluder requires straight authored trims"));
                    };
                    let Curve3D::Line {
                        start: master_start,
                        end: master_end,
                    } = e.curve
                    else {
                        return Err(unsupported(
                            "occluder requires straight authored spatial edges",
                        ));
                    };
                    let v = [
                        *verts
                            .get(&e.start)
                            .ok_or_else(|| unsupported("missing occlusion vertex"))?,
                        *verts
                            .get(&e.end)
                            .ok_or_else(|| unsupported("missing occlusion vertex"))?,
                    ];
                    exact_line_ends([master_start, master_end], e.domain, v)?;
                    let (a, z) = match c.orientation {
                        Orientation::Forward => (v[0], v[1]),
                        Orientation::Reversed => (v[1], v[0]),
                    };
                    exact_lift(frame, start, a)?;
                    exact_lift(frame, end, z)?;
                    let pp = p3(view.project_local_point(&b.placement, a)?)?;
                    let zz = p3(view.project_local_point(&b.placement, z)?)?;
                    if tail.is_some_and(|v| v != pp) {
                        return Err(unresolved("projected occlusion ring is not exactly closed"));
                    }
                    tail = Some(zz);
                    ring.push(pp);
                }
                if ring.len() < 3 || ring.first().copied() != tail {
                    return Err(unresolved(
                        "projected occlusion ring lacks a closed polygon",
                    ));
                }
                rings.push(ring);
            }
            let origin = rings[0][0];
            let mut normal = None;
            // Try the actual projected polygon sides: no rounded normal or
            // camera transpose is assumed. A line of viewing rays has no area.
            let first = sub3(rings[0][1], origin)?;
            for &p in &rings[0][2..] {
                let n = cross3(first, sub3(p, origin)?)?;
                if n != [D::ZERO; 3] {
                    normal = Some(n);
                    break;
                }
            }
            let Some(normal) = normal else {
                return Err(unresolved("occlusion plane projection collapsed"));
            };
            for p in rings.iter().flatten() {
                if dot(normal, sub3(*p, origin)?)? != D::ZERO {
                    return Err(unresolved("projected planar mask lost exact coplanarity"));
                }
            }
            if normal[2] == D::ZERO {
                edge_on(origin, normal, &rings)?;
                continue;
            } // exact edge-on sheet, no filled shadow
            let mut bounds = [xy(origin); 2];
            let mut sides = Vec::new();
            for ring in rings {
                let mut out = Vec::new();
                for i in 0..ring.len() {
                    let p = xy(ring[i]);
                    let q = xy(ring[(i + 1) % ring.len()]);
                    if p == q {
                        return Err(unresolved("projected face has a collapsed trim side"));
                    }
                    for j in 0..2 {
                        if p[j].cmp(bounds[0][j])? == Less {
                            bounds[0][j] = p[j];
                        }
                        if p[j].cmp(bounds[1][j])? == Greater {
                            bounds[1][j] = p[j];
                        }
                    }
                    out.push(RegionSide::line(p, q)?);
                }
                sides.push(out);
            }
            masks.push(Mask {
                owner: FaceOccluder {
                    body: b.id.clone(),
                    face: f.id.clone(),
                },
                kind: MaskKind::Planar(PlanarMask {
                    origin,
                    normal,
                    rings: sides,
                    disk_radius_sq: None,
                }),
                bounds,
            });
        }
    }
    masks.sort_by(|a, b| a.owner.cmp(&b.owner));
    Ok(masks)
}

#[derive(Clone, Copy)]
struct CameraCurve {
    p: P3,
    a: P3,
    b: P3,
}
impl CameraCurve {
    fn line(p: [f64; 3], q: [f64; 3]) -> R<Self> {
        let p = p3(p)?;
        Ok(Self {
            p,
            a: sub3(p3(q)?, p)?,
            b: [D::ZERO; 3],
        })
    }
    fn conic(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> R<Self> {
        Ok(Self {
            p: p3(p)?,
            a: p3(a)?,
            b: p3(b)?,
        })
    }
    /// Bound the actual affine restriction, not the master's t=0 and t=1
    /// construction points. For an affine coordinate the exact interval
    /// extrema are its two authored end evaluations, also when extrapolated.
    fn line_bounds(self, interval: ParameterRange) -> R<[P2; 2]> {
        let (a, b) = (D::f(interval.min)?, D::f(interval.max)?);
        let mut bounds = [[D::ZERO; 2]; 2];
        for i in 0..2 {
            let low_end = self.p[i].add(self.a[i].mul(a)?)?;
            let high_end = self.p[i].add(self.a[i].mul(b)?)?;
            if low_end.cmp(high_end)? == Greater {
                bounds[0][i] = high_end;
                bounds[1][i] = low_end;
            } else {
                bounds[0][i] = low_end;
                bounds[1][i] = high_end;
            }
        }
        Ok(bounds)
    }
    fn conic_bounds(self) -> R<[P2; 2]> {
        let mut bounds = [[D::ZERO; 2]; 2];
        for i in 0..2 {
            let extent = self.a[i].abs()?.add(self.b[i].abs()?)?;
            bounds[0][i] = self.p[i].sub(extent)?;
            bounds[1][i] = self.p[i].add(extent)?;
        }
        Ok(bounds)
    }
    fn axis(self, i: usize, at: D) -> R<F> {
        Ok(F {
            a: self.p[i].sub(at)?,
            b: self.a[i],
            c: self.b[i],
        })
    }
}
#[derive(Clone, Copy)]
struct F {
    a: D,
    b: D,
    c: D,
}
#[derive(Clone, Copy)]
enum Witness {
    Line(Ratio),
    Quadrant(usize),
}
fn opposite(a: Ordering, b: Ordering) -> bool {
    matches!((a, b), (Less, Greater) | (Greater, Less))
}
/// sign of a+b*sqrt(k) from signs and exact comparison of squares.
fn radical(a: D, b: D, k: D) -> R<Ordering> {
    if a == D::ZERO {
        return Ok(b.sign());
    }
    if b == D::ZERO || a.sign() == b.sign() {
        return Ok(a.sign());
    }
    Ok(match a.mul(a)?.cmp(b.mul(b)?.mul(k)?)? {
        Greater => a.sign(),
        Equal => Equal,
        Less => b.sign(),
    })
}
impl F {
    fn line_root(self) -> R<Option<Ratio>> {
        if self.b == D::ZERO {
            Ok(None)
        } else {
            Ok(Some(Ratio::new(self.a.neg()?, self.b)?))
        }
    }
    fn sign(self, w: Witness) -> R<Ordering> {
        match w {
            Witness::Line(t) => Ok(self.a.mul(t.d)?.add(self.b.mul(t.n)?)?.sign()),
            Witness::Quadrant(q) => {
                let b = if q == 1 || q == 2 {
                    self.b.neg()?
                } else {
                    self.b
                };
                let c = if q == 2 || q == 3 {
                    self.c.neg()?
                } else {
                    self.c
                };
                // cos/sin at the quadrant midpoint have magnitude 1/sqrt(2).
                radical(b.add(c)?, self.a, D(1, 1))
            }
        }
    }
    fn angular_end(self, q: usize) -> R<D> {
        self.a.add(match q % 4 {
            0 => self.b,
            1 => self.c,
            2 => self.b.neg()?,
            _ => self.c.neg()?,
        })
    }
    fn derivative_end(self, q: usize) -> R<D> {
        match q % 4 {
            0 => Ok(self.c),
            1 => self.b.neg(),
            2 => self.c.neg(),
            _ => Ok(self.b),
        }
    }
    fn extrema(self, q: usize) -> R<(Ordering, Ordering, Option<Ordering>)> {
        let a = self.angular_end(q)?.sign();
        let b = self.angular_end(q + 1)?.sign();
        let d0 = self.derivative_end(q)?.sign();
        let d1 = self.derivative_end(q + 1)?.sign();
        if !opposite(d0, d1) {
            return Ok((a, b, None));
        }
        let amplitude = self.b.mul(self.b)?.add(self.c.mul(self.c)?)?;
        let c = radical(
            self.a,
            if d0 == Greater { D::ONE } else { D(-1, 0) },
            amplitude,
        )?;
        Ok((a, b, Some(c)))
    }
    fn noncardinal_zero(self, q: usize) -> R<bool> {
        let (a, b, c) = self.extrema(q)?;
        if opposite(a, b) {
            return Ok(true);
        }
        Ok(c.is_some_and(|v| v == Equal || opposite(a, v) || opposite(b, v)))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Outside,
    Boundary,
    Inside,
}
fn between_closed(a: Ordering, b: Ordering) -> bool {
    !matches!((a, b), (Less, Less) | (Greater, Greater))
}
fn on_side_box(e: &RegionSide, c: CameraCurve, w: Witness) -> R<bool> {
    for axis in 0..2 {
        if !between_closed(
            c.axis(axis, e.p[axis])?.sign(w)?,
            c.axis(axis, e.q[axis])?.sign(w)?,
        ) {
            return Ok(false);
        }
    }
    Ok(true)
}
fn ring_location(r: &[RegionSide], c: CameraCurve, w: Witness) -> R<Region> {
    let mut inside = false;
    for e in r {
        let signed = e.support(c)?.sign(w)?;
        if signed == Equal && on_side_box(e, c, w)? {
            return Ok(Region::Boundary);
        }
        let p_side = c.axis(1, e.p[1])?.sign(w)?;
        let q_side = c.axis(1, e.q[1])?.sign(w)?;
        if (p_side == Less) != (q_side == Less) && signed == e.delta[1].sign() {
            inside = !inside;
        }
    }
    Ok(if inside {
        Region::Inside
    } else {
        Region::Outside
    })
}
/// A*t² + 2*B*t + C is negative inside the projected disk.
fn disk_quadratic(c: CameraCurve, o: P3, r2: D) -> R<[D; 3]> {
    let (x, y) = (c.p[0].sub(o[0])?, c.p[1].sub(o[1])?);
    let (u, v) = (c.a[0], c.a[1]);
    Ok([
        u.mul(u)?.add(v.mul(v)?)?,
        x.mul(u)?.add(y.mul(v)?)?,
        x.mul(x)?.add(y.mul(y)?)?.sub(r2)?,
    ])
}
fn disk_sign([a, b, c]: [D; 3], t: Ratio) -> R<Ordering> {
    let n = t.n;
    let d = t.d;
    Ok(a.mul(n)?
        .mul(n)?
        .add(b.mul(D(1, 1))?.mul(n)?.mul(d)?)?
        .add(c.mul(d)?.mul(d)?)?
        .sign())
}
fn disk_line_events(events: &mut Vec<Ratio>, coeff: [D; 3], lo: Ratio, hi: Ratio) -> R<()> {
    let [a, b, c] = coeff;
    if a == D::ZERO {
        return Ok(());
    }
    let det = b.mul(b)?.sub(a.mul(c)?)?;
    if det.sign() == Less {
        return Ok(());
    }
    let vertex = Ratio::new(b.neg()?, a)?;
    if det == D::ZERO {
        // Splitting at tangency prevents a midpoint on the rim being
        // mistaken for a positive-length hidden span.
        if interior(vertex, lo, hi)? {
            insert(events, vertex)?;
        }
        return Ok(());
    }
    let (l, h) = (disk_sign(coeff, lo)?, disk_sign(coeff, hi)?);
    if (l != Greater && h != Greater) || (l != Less && h != Less && !interior(vertex, lo, hi)?) {
        return Ok(());
    }
    let m = det.0 as u128;
    let root = m.isqrt();
    if det.1 % 2 != 0 || root * root != m {
        return Err(unresolved(
            "disk visibility transition has non-dyadic radical",
        ));
    }
    let s = D::normalize(root as i128, det.1 / 2);
    for n in [b.neg()?.sub(s)?, b.neg()?.add(s)?] {
        let t = Ratio::new(n, a)?;
        if interior(t, lo, hi)? {
            insert(events, t)?;
        }
    }
    Ok(())
}

fn covering(m: &Mask, c: CameraCurve, w: Witness) -> R<bool> {
    let m = match &m.kind {
        MaskKind::Planar(p) => p,
        MaskKind::Sphere(p) => return p.covering(c, w),
        MaskKind::Graph(p) => return p.covering(c, w),
    };
    if m.depth(c)?.sign(w)? != Greater {
        return Ok(false);
    }
    if let Some(r2) = m.disk_radius_sq {
        return match w {
            Witness::Line(t) => Ok(disk_sign(disk_quadratic(c, m.origin, r2)?, t)? != Greater),
            Witness::Quadrant(_) => {
                // A concentric circular trace has a constant radial predicate.
                let (a, b) = ([c.a[0], c.a[1], D::ZERO], [c.b[0], c.b[1], D::ZERO]);
                if xy(c.p) != xy(m.origin) || dot(a, b)? != D::ZERO || dot(a, a)? != dot(b, b)? {
                    return Err(unsupported(
                        "nonconcentric conic/disk visibility is uncertified",
                    ));
                }
                Ok(dot(a, a)?.cmp(r2)? != Greater)
            }
        };
    }
    match ring_location(&m.rings[0], c, w)? {
        Region::Outside => Ok(false),
        Region::Boundary => Ok(true),
        Region::Inside => {
            for r in &m.rings[1..] {
                if ring_location(r, c, w)? == Region::Inside {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }
}
fn insert(events: &mut Vec<Ratio>, t: Ratio) -> R<()> {
    let mut l = 0;
    let mut r = events.len();
    while l < r {
        let m = l + (r - l) / 2;
        match events[m].cmp(t)? {
            Less => l = m + 1,
            Greater => r = m,
            Equal => return Ok(()),
        }
    }
    if events.len() >= MAX_EVENTS {
        return Err(unsupported("visibility event budget exceeded"));
    }
    events.insert(l, t);
    Ok(())
}
fn interior(t: Ratio, lo: Ratio, hi: Ratio) -> R<bool> {
    Ok(t.cmp(lo)? == Greater && t.cmp(hi)? == Less)
}
fn line_events(events: &mut Vec<Ratio>, c: CameraCurve, m: &Mask, lo: Ratio, hi: Ratio) -> R<()> {
    let m = match &m.kind {
        MaskKind::Planar(p) => p,
        MaskKind::Sphere(p) => return p.line_events(events, c, lo, hi),
        MaskKind::Graph(p) => return p.line_events(events, c, lo, hi),
    };
    if let Some(t) = m.depth(c)?.line_root()? {
        if interior(t, lo, hi)? {
            insert(events, t)?;
        }
    }
    if let Some(r2) = m.disk_radius_sq {
        let depth = m.depth(c)?;
        if depth.sign(Witness::Line(lo))? != Greater && depth.sign(Witness::Line(hi))? != Greater {
            return Ok(());
        }
        return disk_line_events(events, disk_quadratic(c, m.origin, r2)?, lo, hi);
    }
    for e in m.rings.iter().flatten() {
        let f = e.support(c)?;
        if let Some(t) = f.line_root()? {
            if interior(t, lo, hi)? && on_side_box(e, c, Witness::Line(t))? {
                insert(events, t)?;
            }
        } else if f.a == D::ZERO {
            // A trace lying on a projected boundary is clipped by the
            // actual segment's endpoints, not sampled along the overlap.
            let dim = usize::from(e.delta[0] == D::ZERO);
            for p in [e.p, e.q] {
                if let Some(t) = c.axis(dim, p[dim])?.line_root()? {
                    if interior(t, lo, hi)? {
                        insert(events, t)?;
                    }
                }
            }
        }
    }
    Ok(())
}
fn owners(c: CameraCurve, w: Witness, masks: &[&Mask]) -> R<Vec<FaceOccluder>> {
    let mut result = Vec::new();
    for m in masks {
        if covering(m, c, w)? {
            result.push(m.owner.clone());
        }
    }
    Ok(result)
}
fn mk_span(edge: &ProjectedEdge, lo: f64, hi: f64, occluders: Vec<FaceOccluder>) -> VisibilitySpan {
    VisibilitySpan {
        body: edge.body.clone(),
        edge: edge.edge.clone(),
        interval: ParameterRange { min: lo, max: hi },
        visibility: if occluders.is_empty() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
        occluders,
    }
}
fn line_spans(edge: &ProjectedEdge, c: CameraCurve, masks: &[&Mask]) -> R<Vec<VisibilitySpan>> {
    let (lo, hi) = (
        Ratio::from_d(D::f(edge.domain.min)?),
        Ratio::from_d(D::f(edge.domain.max)?),
    );
    let mut events = vec![lo, hi];
    for m in masks {
        line_events(&mut events, c, m, lo, hi)?;
    }
    let mut intervals: Vec<(Ratio, Ratio, Vec<FaceOccluder>)> = Vec::new();
    for w in events.windows(2) {
        let qualifiers = owners(c, Witness::Line(w[0].midpoint(w[1])?), masks)?;
        if let Some(last) = intervals.last_mut().filter(|v| v.2 == qualifiers) {
            last.1 = w[1];
        } else {
            intervals.push((w[0], w[1], qualifiers));
        }
    }
    intervals
        .into_iter()
        .map(|(a, b, m)| Ok(mk_span(edge, a.exact_float()?, b.exact_float()?, m)))
        .collect()
}
fn conic_spans(edge: &ProjectedEdge, c: CameraCurve, masks: &[&Mask]) -> R<Vec<VisibilitySpan>> {
    let quarter = |a| {
        ANGLES.iter().position(|&v| v == a).ok_or_else(|| {
            unsupported("curved visibility currently requires source ends at exact cardinal tokens")
        })
    };
    let (start, end) = (quarter(edge.domain.min)?, quarter(edge.domain.max)?);
    let mut output: Vec<VisibilitySpan> = Vec::new();
    for q in start..end {
        let mut active = Vec::new();
        for &m in masks {
            let p =
                match &m.kind {
                    MaskKind::Planar(p) => p,
                    MaskKind::Sphere(p) => {
                        if p.prepare_conic_quadrant(c, q)? {
                            active.push(m);
                        }
                        continue;
                    }
                    MaskKind::Graph(p) => {
                        if p.prepare_conic_quadrant(c, q)? {
                            active.push(m);
                        }
                        continue;
                    }
                };
            let depth = p.depth(c)?;
            let (low, high, middle) = depth.extrema(q)?;
            if low != Greater && high != Greater && middle != Some(Greater) {
                continue;
            }
            if depth.noncardinal_zero(q)? {
                return Err(unresolved(
                    "curved occlusion depth boundary has a noncardinal root",
                ));
            }
            for e in p.rings.iter().flatten() {
                if e.support(c)?.noncardinal_zero(q)? {
                    return Err(unresolved(
                        "curved occlusion trim has an uncertified noncardinal root",
                    ));
                }
            }
            active.push(m);
        }
        let m = owners(c, Witness::Quadrant(q), &active)?;
        if let Some(last) = output.last_mut().filter(|v| v.occluders == m) {
            last.interval.max = ANGLES[q + 1];
        } else {
            output.push(mk_span(edge, ANGLES[q], ANGLES[q + 1], m));
        }
    }
    Ok(output)
}

/// Classify the original projected edge domains under exact bounded planar
/// masks. The caller may use a distinct source and occluder set. Hidden spans
/// have at least one strictly nearer covering face; a same-depth incident
/// face does not hide its own edge. Axially viewed closed cylinders contribute
/// two exact disk masks; certified full spheres and polynomial graph faces
/// contribute their original analytic depth masks. Other curved supports are
/// refused, never made transparent.
pub fn classify_projected_edges(
    edges: &[ProjectedEdge],
    occluder_bodies: &[BrepBodyV2],
    frame: &ProjectionFrame,
    tolerance: f64,
) -> R<Vec<VisibilitySpan>> {
    if edges.len() > MAX_CANDIDATES {
        return Err(unsupported("too many analytic candidate edges"));
    }
    let masks = mask_table(occluder_bodies, frame, tolerance)?;
    let mut ordered = edges.iter().collect::<Vec<_>>();
    ordered.sort_by(|a, b| (&a.body, &a.edge).cmp(&(&b.body, &b.edge)));
    let mut out = Vec::new();
    let mut prior = None;
    for edge in ordered {
        let key = (&edge.body, &edge.edge);
        if prior == Some(key) {
            return Err(unsupported("duplicate projected master ID"));
        }
        prior = Some(key);
        if !edge.domain.min.is_finite()
            || !edge.domain.max.is_finite()
            || edge.domain.min >= edge.domain.max
        {
            return Err(unsupported("invalid projected master domain"));
        }
        // Always return the original full span when no occluding mask can
        // affect it; cardinal token restrictions apply only to curved cuts.
        let result = match &edge.curve {
            ProjectedCurve::Line { start, end } => {
                let c = CameraCurve::line(*start, *end)?;
                let bounds = c.line_bounds(edge.domain)?;
                let mut active = Vec::new();
                for m in &masks {
                    if !m.disjoint_box(bounds)? {
                        active.push(m);
                    }
                }
                if active.is_empty() {
                    vec![mk_span(edge, edge.domain.min, edge.domain.max, vec![])]
                } else {
                    line_spans(edge, c, &active)?
                }
            }
            ProjectedCurve::Conic {
                center,
                cosine,
                sine,
            } => {
                let c = CameraCurve::conic(*center, *cosine, *sine)?;
                let bounds = c.conic_bounds()?;
                let mut active = Vec::new();
                for m in &masks {
                    if !m.disjoint_box(bounds)? {
                        active.push(m);
                    }
                }
                if active.is_empty() {
                    vec![mk_span(edge, edge.domain.min, edge.domain.max, vec![])]
                } else {
                    conic_spans(edge, c, &active)?
                }
            }
            ProjectedCurve::Nurbs { .. } if masks.is_empty() => {
                vec![mk_span(edge, edge.domain.min, edge.domain.max, vec![])]
            }
            ProjectedCurve::Nurbs { .. } => {
                return Err(unsupported(
                    "NURBS visibility with occluders has no exact span certificate",
                ))
            }
        };
        if out.len() + result.len() > MAX_SPANS {
            return Err(unsupported("visibility output exceeds span budget"));
        }
        out.extend(result);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "projection_hlr_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "projection_axial_disk_tests.rs"]
mod axial_disk_tests;
