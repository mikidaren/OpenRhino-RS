//! Exact rational section sweep: a strictly convex polygon is transported by
//! the planar Cayley rotation R(a t), while the vertical station is strictly
//! increasing. The complete side faces are tensor-product rational quadratics,
//! not sampled floor plates, meshes or approximations to a helicoid.
//!
//! Input is a CCW polygon in local z=0 and a signed tangent-half-angle a.
//! Keep the original Cartesian NURBS encoding when it can store all
//! coefficients. Otherwise use the same exact rational tensor in factored
//! homogeneous form, derived from the authored binary64 inputs as exact
//! dyadics. Its rounded Cartesian view is not the geometry authority.
use super::{primitives::Builder, *};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};

type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
const MAX_SIDES: usize = 128;
const KNOTS: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const OP: &str = "section_sweep";
fn err(msg: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: msg.to_owned(),
    }
}
pub(super) fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (s.is_finite() && small - (s - large) == 0.).then_some(s)
}
pub(super) fn exact_mul(a: f64, b: f64) -> Option<f64> {
    let p = a * b;
    if a == 0. || b == 0. || a.abs() == 1. || b.abs() == 1. {
        return p.is_finite().then_some(p);
    }
    (p.is_finite()
        && p.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -p) == 0.)
        .then_some(p)
}
pub(super) fn exact_div(a: f64, b: f64) -> Option<f64> {
    let q = a / b;
    (q.is_finite() && exact_mul(q, b)? == a).then_some(q)
}
fn exact_sub(a: f64, b: f64) -> Option<f64> {
    exact_sum(a, -b)
}
fn exact_cross(a: Vec3, b: Vec3, c: Vec3) -> Option<f64> {
    exact_sub(
        exact_mul(exact_sub(b.x, a.x)?, exact_sub(c.y, a.y)?)?,
        exact_mul(exact_sub(b.y, a.y)?, exact_sub(c.x, a.x)?)?,
    )
}
fn uv(p: [f64; 2], q: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: p,
        end: q,
        domain: UNIT,
    }
}

fn control_row(p: Vec3, h: f64, a: f64) -> Option<[ControlPoint; 3]> {
    // D(t)=1+a²t². Numerators for x/y are the Cayley rotation
    // (1−a²t²)I + 2atJ. The z numerator is H(t+a²t²).
    let a2 = exact_mul(a, a)?;
    let w = exact_sum(1., a2)?;
    let c = exact_sub(1., a2)?;
    let s = exact_mul(2., a)?;
    let x1 = exact_sub(p.x, exact_mul(a, p.y)?)?;
    let y1 = exact_sum(p.y, exact_mul(a, p.x)?)?;
    let x2 = exact_div(exact_sub(exact_mul(c, p.x)?, exact_mul(s, p.y)?)?, w)?;
    let y2 = exact_div(exact_sum(exact_mul(c, p.y)?, exact_mul(s, p.x)?)?, w)?;
    // The exact z numerator is defined by the stored Euclidean heights and
    // weights. H·w is not a stored control coefficient.
    Some([
        ControlPoint::new(p, 1.),
        ControlPoint::new(Vec3::new(x1, y1, exact_mul(h, 0.5)?), 1.),
        ControlPoint::new(Vec3::new(x2, y2, h), w),
    ])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Cartesian,
    Factored,
}

/// One binary64 view of the exact factored row. The factors, not these
/// quotient/product roundings, define the body in the factored encoding.
fn cartesian_view(p: Vec3, h: f64, a: f64) -> Option<[ControlPoint; 3]> {
    let a2 = a * a;
    let w = 1. + a2;
    let c = 1. - a2;
    let s = 2. * a;
    let row = [
        ControlPoint::new(p, 1.),
        ControlPoint::new(Vec3::new((-a).mul_add(p.y, p.x), a.mul_add(p.x, p.y), h * 0.5), 1.),
        ControlPoint::new(Vec3::new(c.mul_add(p.x, -s * p.y) / w, c.mul_add(p.y, s * p.x) / w, h), w),
    ];
    (w.is_finite()
        && row.iter().all(|p| [p.pos.x, p.pos.y, p.pos.z].into_iter().all(f64::is_finite)))
        .then_some(row)
}

fn prove_profile(profile: &[Vec3], h: f64, a: f64, t: f64) -> R<()> {
    if !t.is_finite()
        || t <= 0.
        || !h.is_finite()
        || h <= t
        || !a.is_finite()
        || a == 0.
        || !(3..=MAX_SIDES).contains(&profile.len())
    {
        return Err(err("requires finite positive height/tolerance, a finite nonzero signed tangent-half-angle, and 3–128 section vertices"));
    }
    let scale = profile
        .iter()
        .flat_map(|p| [p.x.abs(), p.y.abs()])
        .fold(h, f64::max);
    if scale * 128. * f64::EPSILON >= t
        || profile
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite() || p.z != 0.)
    {
        return Err(err(
            "profile coordinates are outside the local precision budget or not on z=0",
        ));
    }
    let n = profile.len();
    // Every other vertex must be strictly on the left of every directed
    // boundary edge. This certifies one convex, simple, noncollapsed ring,
    // including against self-crossing/star orderings or collinear vertices.
    for i in 0..n {
        let p = profile[i];
        let q = profile[(i + 1) % n];
        let len = p.distance(q);
        if len <= t {
            return Err(err("collapsed section edge"));
        }
        for (j, r) in profile.iter().enumerate() {
            if j == i || j == (i + 1) % n {
                continue;
            }
            let cross = exact_cross(p, q, *r)
                .ok_or_else(|| err("section orientation cannot be certified exactly"))?;
            if cross <= t * len {
                return Err(err("section must be strictly convex and counterclockwise"));
            }
        }
    }
    Ok(())
}

fn generate(
    id: BodyId,
    placement: RigidPlacement,
    profile: &[Vec3],
    h: f64,
    a: f64,
    t: f64,
    encoding: Option<Encoding>,
) -> R<BrepBodyV2> {
    prove_profile(profile, h, a, t)?;
    let exact = || profile.iter().map(|p| control_row(*p, h, a)).collect::<Option<Vec<_>>>();
    let factored = || {
        profile
            .iter()
            .map(|p| cartesian_view(*p, h, a))
            .collect::<Option<Vec<_>>>()
    };
    let (encoding, rows) = match encoding {
        Some(Encoding::Cartesian) => (
            Encoding::Cartesian,
            exact().ok_or_else(|| err("rational section controls are not exactly representable"))?,
        ),
        Some(Encoding::Factored) => (
            Encoding::Factored,
            factored().ok_or_else(|| err("non-finite section view"))?,
        ),
        None => match exact() {
            Some(rows) => (Encoding::Cartesian, rows),
            None => (Encoding::Factored, factored().ok_or_else(|| err("non-finite section view"))?),
        },
    };
    let mut b = Builder::new(id, placement)?;
    let n = profile.len();
    for p in profile {
        b.vertex(*p);
    }
    for row in &rows {
        b.vertex(row[2].pos);
    }
    let mut rims = vec![];
    for layer in 0..2 {
        for i in 0..n {
            rims.push(b.line(layer * n + i, layer * n + (i + 1) % n));
        }
    }
    let mut rails = vec![];
    for (i, row) in rows.iter().enumerate() {
        let curve = NurbsCurve::new(2, KNOTS.to_vec(), row.to_vec(), false)?;
        rails.push(b.edge(i, n + i, Curve3D::NurbsCurve { curve }, UNIT));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let surface = NurbsSurface::new(
            1,
            2,
            vec![0., 0., 1., 1.],
            KNOTS.to_vec(),
            2,
            3,
            rows[i].into_iter().chain(rows[j]).collect(),
        )?;
        b.face(
            Surface3D::NurbsSurface { surface },
            PATCH,
            Forward,
            [
                (rims[i], Forward, uv([0., 0.], [1., 0.])),
                (rails[j], Forward, uv([1., 0.], [1., 1.])),
                (rims[n + i], Reversed, uv([1., 1.], [0., 1.])),
                (rails[i], Reversed, uv([0., 1.], [0., 0.])),
            ],
        );
    }
    for layer in 0..2 {
        let bottom = layer == 0;
        let frame = Plane {
            origin: Vec3::new(0., 0., if bottom { 0. } else { h }),
            x_axis: if bottom {
                Vec3::unit_y()
            } else {
                Vec3::unit_x()
            },
            y_axis: if bottom {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            },
            normal: if bottom {
                -Vec3::unit_z()
            } else {
                Vec3::unit_z()
            },
        };
        let pts = rows
            .iter()
            .map(|r| {
                if bottom {
                    [r[0].pos.y, r[0].pos.x]
                } else {
                    [r[2].pos.x, r[2].pos.y]
                }
            })
            .collect::<Vec<_>>();
        let minmax = |axis: usize| ParameterRange {
            min: pts.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min),
            max: pts
                .iter()
                .map(|p| p[axis])
                .fold(f64::NEG_INFINITY, f64::max),
        };
        let dom = SurfaceDomain {
            u: minmax(0),
            v: minmax(1),
        };
        let cap = (0..n)
            .map(|k| {
                let i = if bottom { n - 1 - k } else { k };
                let j = (i + 1) % n;
                let (dir, p, q) = if bottom {
                    (Reversed, pts[j], pts[i])
                } else {
                    (Forward, pts[i], pts[j])
                };
                (rims[layer * n + i], dir, uv(p, q))
            })
            .collect::<Vec<_>>();
        b.face(Surface3D::Plane { frame }, dom, Forward, cap);
    }
    let mut body = b.finish()?;
    if encoding == Encoding::Factored {
        body.schema = BrepSchemaV2::CayleySectionSweep(CayleySectionSweepV2 { tan_half_angle: a });
    }
    Ok(body)
}

/// Closed exact rational loft of an arbitrary admitted polygon, with one
/// continuous rotating cross-section family. The curve is not a constant-pitch
/// helix, which would require a different exact representation.
pub fn create_section_sweep(
    id: BodyId,
    placement: RigidPlacement,
    profile: &[Vec3],
    height: f64,
    tan_half_angle: f64,
    tolerance: f64,
) -> R<BrepBodyV2> {
    let body = generate(id, placement, profile, height, tan_half_angle, tolerance, None)?;
    super::validate::validate(&body, tolerance)?;
    Ok(body)
}

pub(super) fn factored(b: &BrepBodyV2) -> bool {
    matches!(b.schema, BrepSchemaV2::CayleySectionSweep(_))
}

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    factored(b) || (matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        && b.faces
            .iter()
            .filter(|f| {
                matches!(&f.surface,Surface3D::NurbsSurface{surface:s}
            if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(1,2,2,3)
            && s.control_points.iter().any(|c|c.weight!=1.))
            })
            .count()
            >= 3
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            == 2)
}

pub(super) struct Proof {
    profile: Vec<Vec3>,
    height: f64,
    a: f64,
}
/// Prove the entire persisted record against the authored polynomial
/// coefficients and incident edge uses. IDs are NOT regenerated or matched
/// by spelling; imported or reordered records must satisfy the same geometry
/// and topology. The validation caller additionally checks full vertex links.
pub(super) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    let bottom=b.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if frame.origin.z==0. && frame.normal == -Vec3::unit_z()))
        .ok_or_else(||err("missing canonical bottom section cap"))?;
    let h = b
        .faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Plane { frame } if frame.normal == Vec3::unit_z() => Some(frame.origin.z),
            _ => None,
        })
        .ok_or_else(|| err("missing canonical top section cap"))?;
    let l = bottom
        .outer_loop
        .as_ref()
        .and_then(|id| b.loops.iter().find(|l| &l.id == id))
        .ok_or_else(|| err("missing bottom ring"))?;
    if !(3..=MAX_SIDES).contains(&l.coedges.len()) {
        return Err(err("invalid polygon ring size"));
    }
    let mut profile = vec![];
    for cid in l.coedges.iter().rev() {
        let c = b
            .coedges
            .iter()
            .find(|c| &c.id == cid)
            .ok_or_else(|| err("missing bottom coedge"))?;
        let e = b
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| err("missing bottom edge"))?;
        let end = if c.orientation == Forward {
            &e.end
        } else {
            &e.start
        };
        profile.push(
            b.vertices
                .iter()
                .find(|v| &v.id == end)
                .ok_or_else(|| err("missing bottom section vertex"))?
                .position,
        );
    }
    let (encoding, a) = if let BrepSchemaV2::CayleySectionSweep(meta) = &b.schema {
        (Encoding::Factored, meta.tan_half_angle)
    } else {
        let a = b
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface: s } if s.control_points.len() == 6 => {
                    let p = s.control_points[0].pos;
                    let q = s.control_points[1].pos;
                    if p.x.abs() >= p.y.abs() && p.x != 0. {
                        exact_div(exact_sub(q.y, p.y)?, p.x)
                    } else if p.y != 0. {
                        exact_div(exact_sub(p.x, q.x)?, p.y)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .ok_or_else(|| err("missing exactly authored rotation parameter"))?;
        (Encoding::Cartesian, a)
    };
    let expected = generate(b.id.clone(), b.placement, &profile, h, a, t, Some(encoding))?;
    if expected.schema != b.schema {
        return Err(err("section carrier does not match the proven coefficient law"));
    }
    equivalent_shell(&expected, b, OP)?;
    // Mathematical closure is stronger than coincidence: every horizontal
    // section is R(a t) applied to the same convex simple polygon. R has
    // determinant 1, D>0, and z'(t)=H(1+2a²t−a²t²)/D²>0 on [0,1].
    // Thus the section map is globally injective and outward-oriented,
    // proving a non-self-intersecting watertight positive-volume shell.
    Ok(Proof {
        profile,
        height: h,
        a,
    })
}
pub(super) fn equivalent_shell(e: &BrepBodyV2, b: &BrepBodyV2, operation: &'static str) -> R<()> {
    let bad = || {
        BrepV2Error::UnsupportedGeometry { operation, reason: "persisted section sweep topology or exact coefficients differ from the certified section law".into() }
    };
    if [
        e.faces.len(),
        e.loops.len(),
        e.coedges.len(),
        e.edges.len(),
        e.vertices.len(),
        e.shells.len(),
    ] != [
        b.faces.len(),
        b.loops.len(),
        b.coedges.len(),
        b.edges.len(),
        b.vertices.len(),
        b.shells.len(),
    ] || !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
    {
        return Err(bad());
    }
    let mut vm = std::collections::BTreeMap::new();
    for v in &e.vertices {
        let found = b
            .vertices
            .iter()
            .filter(|x| x.position == v.position)
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        vm.insert(&v.id, &found[0].id);
    }
    let mut em = std::collections::BTreeMap::new();
    for edge in &e.edges {
        let found = b
            .edges
            .iter()
            .filter(|x| {
                vm.get(&edge.start).is_some_and(|v| *v == &x.start)
                    && vm.get(&edge.end).is_some_and(|v| *v == &x.end)
                    && x.curve == edge.curve
                    && x.domain == edge.domain
            })
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        em.insert(&edge.id, &found[0].id);
    }
    for f in &e.faces {
        let found = b
            .faces
            .iter()
            .filter(|x| {
                x.surface == f.surface
                    && x.domain == f.domain
                    && x.orientation == f.orientation
                    && x.inner_loops.is_empty()
            })
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        let el = e
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .ok_or_else(bad)?;
        let bl = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == found[0].outer_loop.as_ref())
            .ok_or_else(bad)?;
        if el.coedges.len() != bl.coedges.len() {
            return Err(bad());
        }
        let ec = el
            .coedges
            .iter()
            .map(|id| e.coedges.iter().find(|c| &c.id == id).ok_or_else(bad))
            .collect::<R<Vec<_>>>()?;
        let bc = bl
            .coedges
            .iter()
            .map(|id| b.coedges.iter().find(|c| &c.id == id).ok_or_else(bad))
            .collect::<R<Vec<_>>>()?;
        if !(0..ec.len()).any(|k| {
            ec.iter().enumerate().all(|(j, c)| {
                let d = bc[(j + k) % bc.len()];
                em.get(&c.edge).is_some_and(|e| *e == &d.edge)
                    && d.orientation == c.orientation && d.pcurve == c.pcurve
            })
        }) {
            return Err(bad());
        }
    }
    Ok(())
}
impl Proof {
    pub(super) fn profile(&self) -> &[Vec3] {
        &self.profile
    }

    /// Outward enclosure of each exact homogeneous Bernstein coefficient.
    /// The scalar leaves are the authored binary64 numbers interpreted as
    /// exact dyadics; products and quotients of these leaves need not be.
    pub(super) fn homogeneous_row(&self, p: Vec3) -> [measure::Hbox; 3] {
        use measure::Iv;
        let one = Iv::exact(1.);
        let a = Iv::exact(self.a);
        let a2 = a.times(a);
        let c = one.minus(a2);
        let w = one.plus(a2);
        let s = a.scale(2.);
        let x = Iv::exact(p.x);
        let y = Iv::exact(p.y);
        [
            [x, y, Iv::exact(0.), one],
            [x.minus(a.times(y)), y.plus(a.times(x)), Iv::exact(self.height).scale(0.5), one],
            [c.times(x).minus(s.times(y)), c.times(y).plus(s.times(x)), w.scale(self.height), w],
        ]
    }

    /// Uniform error between the factored rational law and the Cartesian
    /// view used solely for drawing. For positive Bernstein basis/weights,
    /// C-C' is bounded by the maximum Euclidean control displacement plus
    /// 2*max|P'|*max|w-w'|/min(w). This includes rail and cap-rim samples.
    pub(super) fn view_error(&self) -> R<f64> {
        use measure::{interval_norm, Iv};
        let mut positions = 0_f64;
        let mut radius = 0_f64;
        let mut weights = 0_f64;
        let mut min_weight = f64::INFINITY;
        for &p in &self.profile {
            let view = cartesian_view(p, self.height, self.a)
                .ok_or_else(|| err("non-finite section view"))?;
            for (h, cp) in self.homogeneous_row(p).into_iter().zip(view) {
                let [x, y, z] = [cp.pos.x, cp.pos.y, cp.pos.z].map(Iv::exact);
                radius = radius.max(interval_norm([x, y, z]).hi);
                let displacement = [
                    h[0].deweight(h[3])?.minus(x),
                    h[1].deweight(h[3])?.minus(y),
                    h[2].deweight(h[3])?.minus(z),
                ];
                positions = positions.max(interval_norm(displacement).hi);
                let dw = h[3].minus(Iv::exact(cp.weight));
                weights = weights.max(dw.lo.abs().max(dw.hi.abs()));
                min_weight = min_weight.min(h[3].lo);
            }
        }
        let drift = Iv::exact(radius).scale(2.).scale(weights).deweight(Iv::exact(min_weight))?;
        Ok(Iv::exact(positions).plus(drift).hi)
    }

    /// Global Hessian norm bounds in the authored [0,1]² side charts.
    pub(super) fn display_hessian(&self) -> (f64, f64, f64) {
        let upper_add = |x: f64, y: f64| (x + y).next_up();
        let upper_mul = |x: f64, y: f64| (x * y).next_up();
        let a = self.a.abs();
        let a2 = upper_mul(a, a);
        let mut radius: f64 = 0.;
        let mut edge: f64 = 0.;
        for (p, q) in self.profile.iter().zip(self.profile.iter().cycle().skip(1)) {
            radius = radius.max(upper_add(p.x.abs(), p.y.abs()));
            edge = edge.max(upper_add((p.x - q.x).abs().next_up(), (p.y - q.y).abs().next_up()));
        }
        // S(u,t)=R(phi(t))((1-u)P+uQ)+z(t)Z, phi=2 atan(a*t).
        // S_uu=0, |phi'| <= 2|a| and |phi''| <= (3sqrt(3)/4)a² < 2a².
        // Therefore |S_ut| <= 2|a|·|Q-P| and the horizontal S_tt
        // norm is <= (2a² + 4a²)·radius.
        //
        // Set y = a*t and F(y) = (1-i*y)^-1. Then z/H =
        // 1-Re(F)+Im(F)/a and |F''|=2/(1+y²)^(3/2) <= 2.
        // Thus |z''| <= 2H·(|a|+a²). L1 gives outward-safe radius
        // and edge bounds without assumptions about direction or aspect.
        let mixed = upper_mul(upper_mul(2., a), edge);
        let vertical = upper_mul(upper_mul(2., self.height), upper_add(a, a2));
        let station = upper_add(upper_mul(upper_mul(6., a2), radius), vertical);
        (0., station, mixed)
    }

    pub(super) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        // Triangulate the polygon in its own chart about its first
        // vertex; this is an exact Green/fan integral, NOT display mesh mass.
        // Prove the section area exactly. Report the final area·height
        // product with one binary64 rounding, without changing the solid.
        let origin = self.profile[0];
        let mut double_area = 0.;
        let mut mx = 0.;
        let mut my = 0.;
        let bad = || err("section area is not exactly representable");
        for i in 1..self.profile.len() - 1 {
            let p = self.profile[i];
            let q = self.profile[i + 1];
            let cross = exact_cross(origin, p, q).ok_or_else(bad)?;
            double_area = exact_sum(double_area, cross).ok_or_else(bad)?;
            mx += ((p.x - origin.x) + (q.x - origin.x)) * cross;
            my += ((p.y - origin.y) + (q.y - origin.y)) * cross;
        }
        let volume = exact_mul(double_area, 0.5).ok_or_else(bad)? * self.height;
        let cx = origin.x + mx / (3. * double_area);
        let cy = origin.y + my / (3. * double_area);
        // Integrate the exact section centroid after rotation w.r.t. z.
        // With phi=2 atan(a*t), z/H=sin(phi)/(2a)+(1-cos(phi))/2.
        // The closed-form integrals below are normalized by H.
        let angle = 2. * self.a.atan();
        let d = 1. + self.a * self.a;
        let sn = 2. * self.a / d;
        let cs = (1. - self.a * self.a) / d;
        let int_cos = (angle + sn * cs) / (4. * self.a) + sn * sn / 4.;
        let int_sin = sn * sn / (4. * self.a) + (angle - sn * cs) / 4.;
        let local = Vec3::new(
            int_cos * cx - int_sin * cy,
            int_sin * cx + int_cos * cy,
            self.height * 0.5,
        );
        if !volume.is_finite() || volume <= 0. || !local.x.is_finite() || !local.y.is_finite() {
            return Err(err("unrepresentable section mass properties"));
        }
        // Match the native scalar measurement policy: translate the
        // finished rotated moment only once, with actual FastTwoSum residual
        // checking. A local centroid offset must not silently disappear at a
        // distant survey datum. The smallest admitted section-edge length or
        // height supplies a conservative one-ppm budget, capped at 1 µm.
        let shortest = self
            .profile
            .iter()
            .zip(self.profile.iter().cycle().skip(1))
            .map(|(p, q)| p.distance(*q))
            .fold(self.height, f64::min);
        let budget = (shortest * 1e-6).min(1e-6);
        let centroid = measure::placed(
            b.placement.frame().origin,
            b.placement.world_vector(local)?,
            budget,
        )?;
        Ok(measure::SolidMoments { volume, centroid })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    fn square() -> Vec<Vec3> {
        [(-2., -2.), (2., -2.), (2., 2.), (-2., 2.)]
            .map(|(x, y)| Vec3::new(x, y, 0.))
            .to_vec()
    }
    fn identity() -> RigidPlacement {
        RigidPlacement::try_from(Plane::xy()).unwrap()
    }
    fn solid(p: &[Vec3], h: f64, a: f64) -> BrepBodyV2 {
        create_section_sweep(BodyId("section".into()), identity(), p, h, a, 1e-9).unwrap()
    }
    #[test]
    fn closed_section_sweep_preserves_continuous_exact_quarter_turn() {
        let p = square();
        let body = solid(&p, 16., 1.);
        assert_eq!(
            (
                body.vertices.len(),
                body.edges.len(),
                body.faces.len(),
                body.coedges.len()
            ),
            (8, 12, 6, 24)
        );
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert!(body.coedges.iter().all(|c| c.twin.is_some()));
        for (i, face) in body.faces[..4].iter().enumerate() {
            let Surface3D::NurbsSurface { surface: s } = &face.surface else {
                panic!("missing exact rational skin")
            };
            for (j, point) in [p[i], p[(i + 1) % 4]].iter().enumerate() {
                let row = &s.control_points[j * 3..j * 3 + 3];
                let (x, y) = (point.x, point.y);
                for (c, want) in row.iter().zip([
                    [x, y, 0., 1.],
                    [x - y, x + y, 8., 1.],
                    [-2. * y, 2. * x, 32., 2.],
                ]) {
                    assert_eq!(
                        [
                            c.pos.x * c.weight,
                            c.pos.y * c.weight,
                            c.pos.z * c.weight,
                            c.weight
                        ],
                        want
                    );
                }
            }
            for t in [0., 0.125, 0.5, 0.875, 1.] {
                let d = 1. + t * t;
                let (co, si, z) = ((1. - t * t) / d, 2. * t / d, 16. * t * (1. + t) / d);
                for u in [0., 0.4, 1.] {
                    let v = p[i].lerp(p[(i + 1) % 4], u);
                    let expected = Vec3::new(co * v.x - si * v.y, si * v.x + co * v.y, z);
                    assert!(s.evaluate(u, t).distance(expected) < 1e-12);
                }
            }
        }
        let mass = measure::volume_centroid(&body, 1e-9).unwrap();
        assert_eq!(mass.volume, 256.);
        assert_eq!(mass.centroid, Vec3::new(0., 0., 8.));
        let b = measure::spline_bounds(&body, 1e-9, 1e-5).unwrap();
        for axis in 0..2 {
            let e = 8f64.sqrt();
            assert!(b.min_lo[axis] <= -e && b.min_hi[axis] >= -e);
            assert!(b.max_lo[axis] <= e && b.max_hi[axis] >= e);
        }
        assert!(b.min_lo[2] <= 0. && b.min_hi[2] >= 0. && b.max_lo[2] <= 16. && b.max_hi[2] >= 16.);
        let area = measure::spline_area_bounds(&body, 1e-9, 0.05).unwrap();
        assert!(area.lower > 288. && area.upper - area.lower <= 0.05);
    }
    #[test]
    fn generic_polygon_signed_and_variable_rotation() {
        let triangle = [(-2., 0.), (2., 0.), (0., 4.)].map(|(x, y)| Vec3::new(x, y, 0.));
        let b = solid(&triangle, 8., -1.);
        let m = measure::volume_centroid(&b, 1e-9).unwrap();
        assert_eq!(m.volume, 64.);
        // Independent numerical integration is preferable to repeating the
        // formula under test: integrate the rotated section centroid in z.
        let n = 16_384;
        let mut q = Vec3::zero();
        for i in 0..n {
            let t = (f64::from(i) + 0.5) / f64::from(n);
            let d = 1. + t * t;
            let dz = (1. + 2. * t - t * t) / (d * d);
            q = q + Vec3::new(2. * t / d * 4. / 3., (1. - t * t) / d * 4. / 3., 0.)
                * (dz / f64::from(n));
        }
        assert!(m.centroid.distance(Vec3::new(q.x, q.y, 4.)) < 1e-7);
        let rect =
            [(-5., -10.), (5., -10.), (5., 10.), (-5., 10.)].map(|(x, y)| Vec3::new(x, y, 0.));
        let b = solid(&rect, 8., 0.5);
        assert_eq!(measure::volume_centroid(&b, 1e-9).unwrap().volume, 1600.);
        assert_eq!(b.vertices[4].position, Vec3::new(5., -10., 8.));
    }
    #[test]
    fn section_sweep_refuses_mutation_and_invalid_polygon_without_repair() {
        let p = square();
        let b = solid(&p, 16., 1.);
        for mut bad in [b.clone(), b.clone(), b.clone(), b.clone()]
            .into_iter()
            .enumerate()
            .map(|(i, mut bad)| {
                match i {
                    0 => {
                        let Surface3D::NurbsSurface { surface: s } = &mut bad.faces[0].surface
                        else {
                            panic!()
                        };
                        s.control_points[1].pos.x = 0.25;
                    }
                    1 => {
                        bad.coedges[0].twin = None;
                    }
                    2 => {
                        bad.edges[8].domain.max = 0.99;
                    }
                    _ => {
                        bad.faces[0].orientation = Reversed;
                    }
                }
                bad
            })
        {
            assert!(super::super::validate::validate(&bad, 1e-9).is_err());
            bad.vertices.reverse();
            assert!(super::super::validate::validate(&bad, 1e-9).is_err());
        }
        let mut reordered = b.clone();
        reordered.faces.reverse();
        reordered.edges.reverse();
        reordered.vertices.reverse();
        assert!(super::super::validate::validate(&reordered, 1e-9).is_ok());
        let mut star = p.clone();
        star.swap(1, 2);
        assert!(
            create_section_sweep(BodyId("bad".into()), identity(), &star, 16., 1., 1e-9).is_err()
        );
        // The old Cartesian-only encoding still correctly fails for the
        // odd-denominator controls of this square. The public operation
        // now retains that same exact surface law in factored form.
        assert!(generate(
            BodyId("old-chart".into()), identity(), &p, 16., 0.5, 1e-9,
            Some(Encoding::Cartesian)
        ).is_err());
        assert!(factored(&solid(&p, 16., 0.5)));
        assert!(create_section_sweep(BodyId("bad".into()), identity(), &p, 16., 0., 1e-9).is_err());
    }
    #[test]
    fn decimal_section_sweep_preserves_factored_rational_law_cold() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../corpus/failures/kernel/section-sweep-decimal-cayley.json"
        )).unwrap();
        let cmd: KernelCommandV2 = serde_json::from_value(fixture["commands"][0].clone()).unwrap();
        let mut session = KernelSessionV2::new("decimal-section").unwrap();
        session.execute(cmd).unwrap();
        let id = EntityIdV2("section-sweep-decimal".into());
        let body = session.body(&id).unwrap();
        let BrepSchemaV2::CayleySectionSweep(meta) = &body.schema else {
            panic!("non-dyadic vertices must not use the rounded Cartesian view as truth");
        };
        assert_eq!(meta.tan_half_angle.to_bits(), 0.73_f64.to_bits());
        assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (8, 12, 6));
        let proof = certificate(body, 1e-9).unwrap();

        // Independent endpoint oracle: f64(0.73)=n/d exactly. For P=(-2,-1)
        // a rational rotation sends P to (X/W,Y/W), with integer numerator
        // formula here; the simplified denominators have odd factors, so
        // the endpoint is not any dyadic coordinate or a reparametrization.
        let n = 1_643_813_863_990_231_i128;
        let d = 2_251_799_813_685_248_i128;
        let w = d*d + n*n;
        let x = -2*(d*d - n*n) + 2*n*d;
        let y = -(d*d - n*n) - 4*n*d;
        assert_eq!(meta.tan_half_angle, n as f64 / d as f64);
        assert_ne!(x % w, 0);
        assert_ne!(y % w, 0);
        assert_eq!(w & 1, 1);
        let h = proof.homogeneous_row(Vec3::new(-2., -1., 0.))[2];
        for (j, numerator) in [x, y].into_iter().enumerate() {
            let actual = h[j].deweight(h[3]).unwrap();
            let independent = numerator as f64 / w as f64;
            assert!(actual.lo <= independent && independent <= actual.hi);
            assert!(actual.hi - actual.lo < 1e-13);
        }
        assert!(proof.view_error().unwrap() < 1e-13);
        let mass = measure::volume_centroid(body, 1e-9).unwrap();
        assert_eq!(mass.volume, 3.496);
        assert!(mass.centroid.distance(Vec3::new(0.13212, -0.7721, 12.48551)) < 2e-8);
        let area = measure::spline_area_bounds(body, 1e-9, 0.05).unwrap();
        assert!(area.lower <= 30.19432462569611 && 30.19432462569611 <= area.upper);
        assert!(area.upper - area.lower <= 0.05);
        let bounds = measure::spline_bounds(body, 1e-9, 1e-6).unwrap();
        let fr = body.placement;
        // Independent rational point evaluation, including the authored
        // oblique placement. The hull bounds cover the entire law rather
        // than relying on these probes to estimate its extrema.
        for p in proof.profile() {
            for k in 0..=32 {
                let v = f64::from(k) / 32.;
                let a = (n as f64 / d as f64) * v;
                let (sn, cs) = (2. * a.atan()).sin_cos();
                let z = 0.437 * (v + a*a) / (1. + a*a);
                let p = fr.world_point(Vec3::new(cs*p.x - sn*p.y, sn*p.x + cs*p.y, z)).unwrap();
                for (j, p) in [p.x, p.y, p.z].into_iter().enumerate() {
                    assert!(p >= bounds.min_lo[j] && p <= bounds.max_hi[j]);
                }
            }
        }

        let view = super::super::tessellate::tessellate(body, 0.01).unwrap();
        assert!(body.edges.iter().all(|edge| view.edge_segment_ids.contains(&edge.id)));
        assert!(body.faces.iter().all(|face| view.triangle_face_ids.contains(&face.id)));
        // Rigid edits and copied document records retain the factored law.
        let moved = super::super::transform::move_body(
            body, -body.placement.frame().origin, 1e-9,
        ).unwrap().body;
        assert_eq!(moved.placement.frame().origin, Vec3::zero());
        assert_eq!(moved.faces, body.faces);
        assert_eq!(moved.schema, body.schema);
        let copy = super::super::transform::copy_body(&moved, BodyId("copy".into()), 1e-9)
            .unwrap().body;
        assert_eq!(copy.schema, moved.schema);
        assert_eq!(measure::volume_centroid(&copy, 1e-9).unwrap().volume, 3.496);

        let stock = super::super::primitives::create_box(
            BodyId("far".into()),
            RigidPlacement::try_from(Plane { origin: Vec3::new(100., 0., 0.), ..Plane::xy() }).unwrap(),
            1., 1., 1.,
        ).unwrap();
        let far = super::super::boolean::ops::boolean_op(
            body, &stock, super::super::boolean::ops::BooleanOpV2::Difference, 1e-9,
        ).unwrap();
        assert_eq!(far.bodies, vec![body.clone()]);
        let mut replay = KernelSessionV2::new("section-strict-import").unwrap();
        for b in [body, &stock] {
            replay.execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            }).unwrap();
        }
        assert_eq!(replay.body(&id).unwrap(), body);
        let untouched = replay.export_checkpoint_json().unwrap();
        replay.execute(KernelCommandV2::Boolean {
            operation: super::super::boolean::ops::BooleanOpV2::Difference,
            left: body.id.clone(), right: stock.id.clone(),
        }).unwrap();
        assert_eq!(replay.export_checkpoint_json().unwrap(), untouched);

        let bottom = body.faces.iter().find(|f| matches!(f.surface,
            Surface3D::Plane { frame } if frame.normal == -Vec3::unit_z()
        )).unwrap();
        let extracted = super::super::edit_subobject::extract_face(
            body, &bottom.id, BodyId("bottom-copy".into()), Vec3::zero(), 1e-9,
        ).unwrap();
        assert_eq!(extracted.schema, BrepSchemaV2::V2);
        let rail = body.edges.iter().find(|edge| matches!(edge.curve, Curve3D::NurbsCurve { .. })).unwrap();
        assert!(super::super::edit_subobject::extract_edge(body, &rail.id, Vec3::zero()).is_err());
        assert!(super::super::step_io::write_step(body, super::super::step_io::StepSchema::Ap242).is_err());

        // Verify native 3DM's actual cold proof also forbids silently
        // exporting ordinary rounded NURBS, even for identity placement.
        let mut aligned = KernelSessionV2::new("section-identity-pose").unwrap();
        aligned.execute(KernelCommandV2::SectionSweep {
            id: BodyId("identity-pose".into()), placement: identity(),
            profile: proof.profile().to_vec(), height: 0.437, tan_half_angle: 0.73,
        }).unwrap();
        for source in [&session, &aligned] {
            let scoped = super::super::workbench_exchange::export_scope(source, None, None).unwrap();
            use crate::io_3dm_v2::{write_native_3dm_document, Native3dmWriteVersion};
            for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
                assert!(write_native_3dm_document(&scoped, version).is_err());
            }
        }

        let before = body.clone();
        let archive = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-decimal", &archive).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &before);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.body(&id).is_err());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &before);

        // Provenance can neither be silently erased nor disagree with any
        // rail/control/cap record, even by a sub-tolerance amount.
        let mut changed = before.clone();
        changed.schema = BrepSchemaV2::V2;
        assert!(super::super::validate::validate(&changed, 1e-9).is_err());
        changed.schema = BrepSchemaV2::CayleySectionSweep(CayleySectionSweepV2 {
            tan_half_angle: 0.73_f64.next_up(),
        });
        assert!(super::super::validate::validate(&changed, 1e-9).is_err());
        changed.schema = before.schema.clone();
        let Surface3D::NurbsSurface { surface } = &mut changed.faces[0].surface else { panic!() };
        surface.control_points[2].pos.x = surface.control_points[2].pos.x.next_up();
        assert!(super::super::validate::validate(&changed, 1e-9).is_err());
    }

    #[test]
    fn section_sweep_world_centroid_precision_refuses_swallowed_offset() {
        let mut body = solid(&square(), 16., 1.);
        let frame = Plane {
            origin: Vec3::new(10., 20., 30.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        };
        body.placement = RigidPlacement::try_from(frame).unwrap();
        let m = measure::volume_centroid(&body, 1e-9).unwrap();
        assert_eq!((m.volume, m.centroid), (256., Vec3::new(18., 20., 30.)));
        body.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e20, 20., 30.),
            ..frame
        })
        .unwrap();
        // Local solid remains perfectly valid. Only reporting the world
        // centroid would lose an 8 m offset by rounding at that survey datum.
        super::super::validate::validate(&body, 1e-9).unwrap();
        assert!(matches!(
            measure::volume_centroid(&body, 1e-9),
            Err(BrepV2Error::Placement(
                crate::brep::placement::PlacementError::PrecisionLoss
            ))
        ));
    }
    #[test]
    fn section_sweep_wire_checkpoint_and_history() {
        let mut s = KernelSessionV2::new("section-sweep").unwrap();
        let cmd = KernelCommandV2::SectionSweep {
            id: BodyId("section".into()),
            placement: identity(),
            profile: square(),
            height: 16.,
            tan_half_angle: 1.,
        };
        let wire = serde_json::to_string(&cmd).unwrap();
        let cmd: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
        assert!(cmd.is_mutating());
        s.execute(cmd).unwrap();
        let id = EntityIdV2("section".into());
        let b = s.body(&id).unwrap().clone();
        let archive = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-section-sweep", &archive).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.body(&id).is_err());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
        let before = cold.export_checkpoint_json().unwrap();
        let bad = KernelCommandV2::SectionSweep {
            id: BodyId("invalid".into()),
            placement: identity(),
            profile: square(),
            height: 0.,
            tan_half_angle: 1.,
        };
        assert!(cold.execute(bad).is_err());
        assert_eq!(cold.export_checkpoint_json().unwrap(), before);
    }
}
