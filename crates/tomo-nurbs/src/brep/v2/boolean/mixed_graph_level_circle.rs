//! Exact angular-chart-compatible circular crossings of a genuine polynomial
//! height graph. Unlike a varying-height circle lift, the admitted spatial
//! seam is an actual analytic Circle, with the SAME angular parameter in
//! the affine square roof chart and the native vertical cylinder chart.
use super::*;
use crate::brep::v2::boolean::classify::CertifiedSolid;
use crate::brep::v2::{BrepBodyV2, FaceId, Orientation, ShellKind, TopologyId, TopologyRef};
use std::f64::consts::TAU;

const MAX_GRAPH_DEGREE: usize = 8;
const MAX_POLY: usize = 2 * (MAX_GRAPH_DEGREE * 2) + 1;

#[derive(Debug, Clone, PartialEq)]
pub struct LevelGraphCylinderSection {
    pub graph_owner: TopologyRef,
    pub cylinder_owner: TopologyRef,
    pub placement: RigidPlacement,
    /// Exact analytic circle in graph-local SI. No fitted curve and no
    /// rational tangent-half-angle cylinder parameter mismatch.
    pub master: Curve3D,
    pub graph_pcurve: PCurve2D,
    pub cylinder_pcurve: PCurve2D,
    pub center: [f64; 2],
    pub radius: f64,
    pub height: f64,
    pub cylinder_top: f64,
}
type Poly = Vec<Dy>;
fn n(x: i128) -> Dy {
    Dy::new(x, 0)
}
fn sum(a: &[Dy], b: &[Dy]) -> Result<Poly> {
    let mut r = vec![Dy::ZERO; a.len().max(b.len())];
    for (i, &x) in a.iter().enumerate() {
        r[i] = r[i].add(x)?;
    }
    for (i, &x) in b.iter().enumerate() {
        r[i] = r[i].add(x)?;
    }
    Ok(r)
}
fn scale(a: &[Dy], k: Dy) -> Result<Poly> {
    a.iter().map(|&x| x.mul(k)).collect()
}
fn product(a: &[Dy], b: &[Dy]) -> Result<Poly> {
    let len = a
        .len()
        .checked_add(b.len())
        .and_then(|v| v.checked_sub(1))
        .filter(|&x| x <= MAX_POLY)
        .ok_or_else(precision)?;
    let mut r = vec![Dy::ZERO; len];
    for (i, &u) in a.iter().enumerate() {
        for (j, &v) in b.iter().enumerate() {
            r[i + j] = r[i + j].add(u.mul(v)?)?;
        }
    }
    Ok(r)
}
fn pow(a: &[Dy], k: usize) -> Result<Poly> {
    let mut r = vec![Dy::ONE];
    for _ in 0..k {
        r = product(&r, a)?;
    }
    Ok(r)
}
fn choose(p: usize, i: usize) -> i128 {
    let i = i.min(p - i);
    (0..i).fold(1i128, |a, k| a * (p - k) as i128 / (k + 1) as i128)
}
fn basis_numerators(p: usize, u: &[Dy], w: &[Dy]) -> Result<Vec<Poly>> {
    let inv = sum(w, &scale(u, n(-1))?)?;
    (0..=p)
        .map(|i| scale(&product(&pow(u, i)?, &pow(&inv, p - i)?)?, n(choose(p, i))))
        .collect()
}
fn graph_width(s: &NurbsSurface, t: f64) -> Result<Dy> {
    let p = s.degree_u;
    let q = s.degree_v;
    let knots = |k: &[f64], d: usize| {
        k.len() == 2 * (d + 1)
            && k[..=d].iter().all(|&x| x == 0.)
            && k[d + 1..].iter().all(|&x| x == 1.)
    };
    if !t.is_finite()
        || t <= 0.
        || !(1..=MAX_GRAPH_DEGREE).contains(&p)
        || !(1..=MAX_GRAPH_DEGREE).contains(&q)
        || s.num_u != p + 1
        || s.num_v != q + 1
        || s.control_points.len() != (p + 1) * (q + 1)
        || !knots(&s.knots_u, p)
        || !knots(&s.knots_v, q)
    {
        return Err(unsupported(
            "level-circle proof requires bounded full clamped polynomial Bezier graph",
        ));
    }
    let end = s.control_points.last().ok_or_else(precision)?.pos;
    let w = Dy::read(end.x)?;
    if end.x != end.y || end.x <= t {
        return Err(unsupported(
            "angular circular roof trim requires exact square affine XY chart",
        ));
    }
    let mut curved = false;
    let first = s.control_points[0].pos.z;
    for i in 0..=p {
        for j in 0..=q {
            let c = s.control_points[i * (q + 1) + j];
            let pt = dyvec(c.pos)?;
            if c.weight != 1.
                || c.pos.z <= t
                || xyz(c.pos)
                    .iter()
                    .any(|x| x.abs() * 128. * f64::EPSILON >= t)
                || pt[0] != w.mul(n(i as i128))?.div(n(p as i128))?
                || pt[1] != w.mul(n(j as i128))?.div(n(q as i128))?
            {
                return Err(unsupported(
                    "roof controls must prove positive polynomial affine square projection exactly",
                ));
            }
            curved |= c.pos.z != first;
        }
    }
    if !curved {
        return Err(unsupported(
            "constant planar roof is not a freeform level-circle crossing",
        ));
    }
    Ok(w)
}
struct LevelSpec {
    w: Dy,
    center: [Dy; 2],
    rn: Dy,
    h: Dy,
}
fn spec(s: &NurbsSurface, center: [f64; 2], radius: f64, t: f64) -> Result<LevelSpec> {
    let w = graph_width(s, t)?;
    let c = [Dy::read(center[0])?, Dy::read(center[1])?];
    let r = Dy::read(radius)?;
    let eps = Dy::read(t)?;
    if r.sub(eps)?.sign() != 1 {
        return Err(unsupported("collapsed or nonpositive cylinder radius"));
    }
    for a in c {
        if a.sub(r)?.sub(eps)?.sign() != 1 || w.sub(a.add(r)?)?.sub(eps)?.sign() != 1 {
            return Err(unsupported(
                "circle footprint must be strictly interior to the square graph",
            ));
        }
    }
    let cn = [c[0].div(w)?, c[1].div(w)?];
    let rn = r.div(w)?;
    // Cayley quarter circle: W=1+t², radial coordinates
    // (1−t²)/W and 2t/W. Use the four signed cardinal rotations.
    let den = [Dy::ONE, Dy::ZERO, Dy::ONE];
    let dx = [Dy::ONE, Dy::ZERO, n(-1)];
    let dy = [Dy::ZERO, n(2), Dy::ZERO];
    let mut level = None;
    for q in 0..4 {
        let (x, y) = match q {
            0 => (dx, dy),
            1 => (scale(&dy, n(-1))?.try_into().map_err(|_| precision())?, dx),
            2 => (
                scale(&dx, n(-1))?.try_into().map_err(|_| precision())?,
                scale(&dy, n(-1))?.try_into().map_err(|_| precision())?,
            ),
            _ => (dy, scale(&dx, n(-1))?.try_into().map_err(|_| precision())?),
        };
        let u = sum(&scale(&den, cn[0])?, &scale(&x, rn)?)?;
        let v = sum(&scale(&den, cn[1])?, &scale(&y, rn)?)?;
        let ub = basis_numerators(s.degree_u, &u, &den)?;
        let vb = basis_numerators(s.degree_v, &v, &den)?;
        let mut numerator = vec![Dy::ZERO; 2 * (s.degree_u + s.degree_v) + 1];
        for (i, a) in ub.iter().enumerate() {
            for (j, b) in vb.iter().enumerate() {
                numerator = sum(
                    &numerator,
                    &scale(
                        &product(a, b)?,
                        Dy::read(s.control_points[i * s.num_v + j].pos.z)?,
                    )?,
                )?;
            }
        }
        let h = *level.get_or_insert(numerator[0]); // W(0)=1.
        if numerator != scale(&pow(&den, s.degree_u + s.degree_v)?, h)? {
            return Err(unsupported(
                "circle lift is not exactly level; analytic angular pcurve not supported",
            ));
        }
    }
    Ok(LevelSpec {
        w,
        center: cn,
        rn,
        h: level.ok_or_else(precision)?,
    })
}
/// Certify a complete circle's height by homogeneous polynomial identity,
/// not sampled fit, nominal radius or equal quarter endpoints. In the
/// positive affine-XY graph chart the roof normal has a nonzero Z
/// component, whereas the cylinder normal is purely horizontal. Hence
/// the coincident circular section is a transverse support intersection.
pub(in crate::brep::v2) fn certify_level_support(
    s: &NurbsSurface,
    center: [f64; 2],
    radius: f64,
    t: f64,
) -> Result<(f64, [f64; 2], f64)> {
    let q = spec(s, center, radius, t)?;
    Ok((
        q.h.binary64()?,
        [q.center[0].binary64()?, q.center[1].binary64()?],
        q.rn.binary64()?,
    ))
}
/// Certify a bounded cone's unique complete transverse circular section
/// with a positive polynomial graph. This is support-level evidence only:
/// it does not construct or certify a closed Boolean result.
///
/// The candidate height is an exact authored graph pole, not a sampled
/// fitted root. Along any ray from the cone centre the cone's upper
/// boundary has derivative -1/k, k=base_radius/apex. A Bernstein hull
/// bound on |dz/dx|+|dz/dy| strictly below 1/k therefore proves a single
/// crossing on every ray, once the complete circle is certified by the
/// homogeneous polynomial identity above. Exact dyadics are used for
/// the comparison, so cancellation or an unrepresentable value refuses.
pub(in crate::brep::v2) fn certify_level_cone_support(
    s: &NurbsSurface,
    center: [f64; 2],
    base_radius: f64,
    apex: f64,
    t: f64,
) -> Result<(f64, f64, [f64; 2], f64)> {
    let w = graph_width(s, t)?;
    let eps = Dy::read(t)?;
    let base = Dy::read(base_radius)?;
    let a = Dy::read(apex)?;
    if base.sub(eps)?.sign() != 1 || a.sub(eps)?.sign() != 1 {
        return Err(unsupported("nonpositive or collapsed cone"));
    }
    for c in center {
        let d = Dy::read(c)?;
        if d.sub(base)?.sub(eps)?.sign() != 1 || w.sub(d.add(base)?)?.sub(eps)?.sign() != 1 {
            return Err(unsupported(
                "cone base must be strictly inside graph footprint",
            ));
        }
    }
    for cp in &s.control_points {
        if a.sub(Dy::read(cp.pos.z)?)?.sub(eps)?.sign() != 1 {
            return Err(unsupported(
                "cone apex must be above the entire roof control hull",
            ));
        }
    }
    let k = base.div(a)?;
    let h = Dy::read(s.control_points[0].pos.z)?;
    let r = k.mul(a.sub(h)?)?;
    if r.sub(eps)?.sign() != 1 || base.sub(r)?.sub(eps)?.sign() != 1 {
        return Err(unsupported(
            "candidate cone intersection circle is degenerate",
        ));
    }
    let (p, q) = (s.degree_u, s.degree_v);
    let mut du = Dy::ZERO;
    let mut dv = Dy::ZERO;
    let abs = |x: Dy| if x.sign() < 0 { x.neg() } else { Ok(x) };
    for i in 0..=p {
        for j in 0..=q {
            let h0 = Dy::read(s.control_points[i * (q + 1) + j].pos.z)?;
            if i < p {
                let diff = abs(Dy::read(s.control_points[(i + 1) * (q + 1) + j].pos.z)?.sub(h0)?)?;
                if diff.sub(du)?.sign() > 0 {
                    du = diff;
                }
            }
            if j < q {
                let diff = abs(Dy::read(s.control_points[i * (q + 1) + j + 1].pos.z)?.sub(h0)?)?;
                if diff.sub(dv)?.sign() > 0 {
                    dv = diff;
                }
            }
        }
    }
    // Rational derivative bound is compared without dividing by width.
    let bound = k.mul(du.mul(n(p as i128))?.add(dv.mul(n(q as i128))?)?)?;
    if w.sub(bound)?.sign() != 1 {
        return Err(unsupported(
            "cone/graph crossing is not provably unique and transverse along rays",
        ));
    }
    let radius = r.binary64()?;
    let (height, uv, rn) = certify_level_support(s, center, radius, t)?;
    if Dy::read(height)? != h {
        return Err(unsupported(
            "level roof circle does not equal source cone height",
        ));
    }
    Ok((height, radius, uv, rn))
}

fn signed_cardinal(v: Vec3) -> bool {
    xyz(v).iter().filter(|&&x| x == 0.).count() == 2 && xyz(v).iter().any(|x| x.abs() == 1.)
}
fn translation(a: RigidPlacement, b: RigidPlacement) -> Result<[Dy; 3]> {
    let a = a.frame();
    let b = b.frame();
    if [a.x_axis, a.y_axis, a.normal] != [b.x_axis, b.y_axis, b.normal]
        || ![a.x_axis, a.y_axis, a.normal]
            .into_iter()
            .all(signed_cardinal)
    {
        return Err(unsupported(
            "level-circle requires shared exact signed cardinal orientation",
        ));
    }
    let x = dyvec(a.origin)?;
    let y = dyvec(b.origin)?;
    let d = [y[0].sub(x[0])?, y[1].sub(x[1])?, y[2].sub(x[2])?];
    Ok([
        dot(d, dyvec(a.x_axis)?)?,
        dot(d, dyvec(a.y_axis)?)?,
        dot(d, dyvec(a.normal)?)?,
    ])
}
/// Source-owned transverse level-circle section of a canonical polynomial
/// heightfield solid and a full vertical cylinder with common base z=0
/// and a top strictly above the complete roof control hull.
pub fn certify_level_graph_cylinder_section(
    graph: &BrepBodyV2,
    roof: &FaceId,
    cylinder: &BrepBodyV2,
    t: f64,
) -> Result<LevelGraphCylinderSection> {
    use crate::brep::v2::{
        boolean::mixed_trim::same_heightfield_parent, sweep_extrude::create_heightfield_solid,
        validate::validate,
    };
    validate(graph, t)?;
    validate(cylinder, t)?;
    if graph.id == cylinder.id || !matches!(graph.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
    {
        return Err(unsupported("requires distinct source and closed graph"));
    }
    let face = graph
        .faces
        .iter()
        .find(|f| &f.id == roof)
        .ok_or_else(|| unsupported("missing source graph owner"))?;
    let Surface3D::NurbsSurface { surface } = &face.surface else {
        return Err(unsupported("source face is not polynomial roof"));
    };
    let w = graph_width(surface, t)?.binary64()?;
    let expected =
        create_heightfield_solid(graph.id.clone(), graph.placement.frame(), w, w, surface, t)?;
    same_heightfield_parent(graph, &expected)?;
    CertifiedSolid::from_body(cylinder, t)?;
    let wall = cylinder
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(|| unsupported("missing analytic cylinder owner"))?;
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        unreachable!()
    };
    if frame != Plane::xy()
        || wall.orientation != Orientation::Forward
        || wall.domain.u != (ParameterRange { min: 0., max: TAU })
        || wall.domain.v.min != 0.
    {
        return Err(unsupported("requires full native vertical cylinder chart"));
    }
    let d = translation(graph.placement, cylinder.placement)?;
    if d[2] != Dy::ZERO {
        return Err(unsupported("requires exact common floor z=0"));
    }
    let center = [d[0].binary64()?, d[1].binary64()?];
    let top = wall.domain.v.max;
    if surface.control_points.iter().any(|p| {
        Dy::read(top)
            .and_then(|z| z.sub(Dy::read(p.pos.z)?).and_then(|d| d.sub(Dy::read(t)?)))
            .map_or(true, |d| d.sign() != 1)
    }) {
        return Err(unsupported(
            "cylinder top does not strictly extend above the full roof control hull",
        ));
    }
    let (height, uv, r) = certify_level_support(surface, center, radius, t)?;
    let fr = Plane {
        origin: Vec3::new(center[0], center[1], height),
        ..Plane::xy()
    };
    Ok(LevelGraphCylinderSection {
        graph_owner: TopologyRef {
            body: graph.id.clone(),
            entity: TopologyId::Face(face.id.clone()),
        },
        cylinder_owner: TopologyRef {
            body: cylinder.id.clone(),
            entity: TopologyId::Face(wall.id.clone()),
        },
        placement: graph.placement,
        master: Curve3D::Circle { frame: fr, radius },
        graph_pcurve: PCurve2D::Arc {
            center: uv,
            radius: r,
            angles: ParameterRange { min: 0., max: TAU },
            reversed: false,
        },
        cylinder_pcurve: PCurve2D::Line {
            start: [0., height],
            end: [TAU, height],
            domain: ParameterRange { min: 0., max: TAU },
        },
        center,
        radius,
        height,
        cylinder_top: top,
    })
}

/// A source-owned analytic cone/roof section with the original authored
/// apex, radius and chart. No closed Boolean shell is implied by this
/// certificate alone.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelGraphConeSection {
    pub graph_owner: TopologyRef,
    pub cone_owner: TopologyRef,
    pub placement: RigidPlacement,
    pub master: Curve3D,
    pub graph_pcurve: PCurve2D,
    pub cone_pcurve: PCurve2D,
    pub center: [f64; 2],
    pub base_radius: f64,
    pub apex_height: f64,
    pub slope: f64,
    pub semi_angle: f64,
    pub radius: f64,
    pub height: f64,
}

/// Admit only the canonical complete original cone and original closed
/// graph. Source labels may differ, but every geometry, trim orientation
/// and face domain is checked against its canonical primitive. A tolerated
/// angle drift is not sufficient for the exact chart proof.
pub fn certify_level_graph_cone_section(
    graph: &BrepBodyV2,
    roof: &FaceId,
    cone: &BrepBodyV2,
    t: f64,
) -> Result<LevelGraphConeSection> {
    use crate::brep::v2::{
        boolean::{level_graph_cylinder::equivalent, mixed_trim::same_heightfield_parent},
        primitives::create_cone,
        sweep_extrude::create_heightfield_solid,
        validate::validate,
    };
    validate(graph, t)?;
    validate(cone, t)?;
    if graph.id == cone.id || !matches!(graph.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
        return Err(unsupported(
            "requires distinct closed source graph and cone",
        ));
    }
    let face = graph
        .faces
        .iter()
        .find(|f| &f.id == roof)
        .ok_or_else(|| unsupported("missing graph owner"))?;
    let Surface3D::NurbsSurface { surface } = &face.surface else {
        return Err(unsupported("source face is not polynomial roof"));
    };
    let w = graph_width(surface, t)?.binary64()?;
    let parent =
        create_heightfield_solid(graph.id.clone(), graph.placement.frame(), w, w, surface, t)?;
    same_heightfield_parent(graph, &parent)?;
    let mut conical = cone
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Cone { .. }));
    let wall = conical
        .next()
        .ok_or_else(|| unsupported("missing analytic cone owner"))?;
    if conical.next().is_some() {
        return Err(unsupported("multiple cone owners"));
    }
    let Surface3D::Cone {
        apex_frame,
        semi_angle,
    } = wall.surface
    else {
        unreachable!()
    };
    let mut circles = cone.edges.iter().filter_map(|e| match e.curve {
        Curve3D::Circle { radius, .. } => Some(radius),
        _ => None,
    });
    let base = circles
        .next()
        .ok_or_else(|| unsupported("missing original cone base circle"))?;
    if circles.next().is_some() {
        return Err(unsupported("requires complete original cone"));
    }
    let apex = apex_frame.origin.z;
    let canonical = create_cone(cone.id.clone(), cone.placement, base, apex)?;
    equivalent(&canonical, cone)?;
    let slope = Dy::read(base)?.div(Dy::read(apex)?)?;
    // Cone masters store the authored rim/axis independently of the
    // canonical angle. Admit only a chart whose implemented tan gives
    // exactly the same binary64 slope for that original generator.
    if Dy::read(semi_angle.tan())? != slope {
        return Err(unsupported(
            "canonical cone angular chart and exact authored slope differ",
        ));
    }
    let delta = translation(graph.placement, cone.placement)?;
    if delta[2] != Dy::ZERO {
        return Err(unsupported("requires exact common floor z=0"));
    }
    let center = [delta[0].binary64()?, delta[1].binary64()?];
    let (height, radius, uv, rn) = certify_level_cone_support(surface, center, base, apex, t)?;
    let axial = Dy::read(apex)?.sub(Dy::read(height)?)?.binary64()?;
    let frame = Plane {
        origin: Vec3::new(center[0], center[1], height),
        ..Plane::xy()
    };
    Ok(LevelGraphConeSection {
        graph_owner: TopologyRef {
            body: graph.id.clone(),
            entity: TopologyId::Face(face.id.clone()),
        },
        cone_owner: TopologyRef {
            body: cone.id.clone(),
            entity: TopologyId::Face(wall.id.clone()),
        },
        placement: graph.placement,
        master: Curve3D::Circle { frame, radius },
        graph_pcurve: PCurve2D::Arc {
            center: uv,
            radius: rn,
            angles: ParameterRange { min: 0., max: TAU },
            reversed: false,
        },
        // Cone native axis points downward, while level master is +Z.
        cone_pcurve: PCurve2D::Line {
            start: [TAU, axial],
            end: [0., axial],
            domain: ParameterRange { min: 0., max: TAU },
        },
        center,
        base_radius: base,
        apex_height: apex,
        slope: slope.binary64()?,
        semi_angle,
        radius,
        height,
    })
}

// Reduced exact rational sums of bounded dyadic polynomial coefficients.
// Disk monomials integrate to pi times rational factors; postpone the
// irrational factor until after exact coefficient cancellation.
#[derive(Clone, Copy)]
struct Rat {
    num: Dy,
    den: i128,
}
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}
impl Rat {
    const ZERO: Self = Self {
        num: Dy::ZERO,
        den: 1,
    };
    fn new(mut num: Dy, mut den: i128) -> Result<Self> {
        if den <= 0 {
            return Err(precision());
        }
        if num == Dy::ZERO {
            return Ok(Self::ZERO);
        }
        let shift = den.trailing_zeros();
        den >>= shift;
        num = Dy::new(num.0, num.1 - shift as i32);
        let g = gcd(num.0.unsigned_abs(), den as u128) as i128;
        Ok(Self {
            num: Dy::new(num.0 / g, num.1),
            den: den / g,
        })
    }
    fn add(self, b: Self) -> Result<Self> {
        let g = gcd(self.den as u128, b.den as u128) as i128;
        let a = self.num.mul(n(b.den / g))?;
        let z = b.num.mul(n(self.den / g))?;
        Self::new(
            a.add(z)?,
            (self.den / g).checked_mul(b.den).ok_or_else(precision)?,
        )
    }
    fn times_ratio(self, a: i128, b: i128) -> Result<Self> {
        Self::new(
            self.num.mul(n(a))?,
            self.den.checked_mul(b).ok_or_else(precision)?,
        )
    }
    fn value(self) -> Result<f64> {
        // Preserve the original exact-integer conversion path verbatim.
        // Otherwise this is a *final measurement scalar*, not a geometry
        // coordinate. Both i128->binary64 casts have relative error <=
        // 2^-53, division adds <=2^-53, and a normal power-of-two scale
        // is exact. Thus the final rounded ratio has relative error
        // <4*EPSILON, with no coefficient cancellation at this stage.
        let q = match (self.num.binary64(), n(self.den).binary64()) {
            (Ok(a), Ok(b)) => a / b,
            _ => {
                if !(-1022..=1023).contains(&self.num.1) {
                    return Err(precision());
                }
                let ratio = (self.num.0 as f64) / (self.den as f64);
                let value = ratio * 2f64.powi(self.num.1);
                if !ratio.is_normal() || !value.is_normal() {
                    return Err(precision());
                }
                value
            }
        };
        if !q.is_finite() {
            return Err(precision());
        }
        Ok(q)
    }
}
type Poly2 = Vec<Vec<Dy>>;
fn coefficients(s: &NurbsSurface, u: Poly, v: Poly) -> Result<Poly2> {
    let ub = basis_numerators(s.degree_u, &u, &[Dy::ONE])?;
    let vb = basis_numerators(s.degree_v, &v, &[Dy::ONE])?;
    let mut result = vec![vec![Dy::ZERO; s.degree_v + 1]; s.degree_u + 1];
    for (i, a) in ub.iter().enumerate() {
        for (j, b) in vb.iter().enumerate() {
            let h = Dy::read(s.control_points[i * s.num_v + j].pos.z)?;
            for (k, &x) in a.iter().enumerate() {
                for (l, &y) in b.iter().enumerate() {
                    result[k][l] = result[k][l].add(h.mul(x)?.mul(y)?)?;
                }
            }
        }
    }
    Ok(result)
}
fn square(a: &Poly2) -> Result<Poly2> {
    let mut r = vec![vec![Dy::ZERO; 2 * a[0].len() - 1]; 2 * a.len() - 1];
    for (i, row) in a.iter().enumerate() {
        for (j, &x) in row.iter().enumerate() {
            for (k, other) in a.iter().enumerate() {
                for (l, &y) in other.iter().enumerate() {
                    r[i + k][j + l] = r[i + k][j + l].add(x.mul(y)?)?;
                }
            }
        }
    }
    Ok(r)
}
fn disk_factor(i: usize, j: usize) -> Result<Rat> {
    if i % 2 != 0 || j % 2 != 0 {
        return Ok(Rat::ZERO);
    }
    // Integral over unit disk of x^(2a)y^(2b), divided by pi.
    // Descend one even exponent at a time:
    // I[a,b]/I[a−1,b]=(2a−1)/(2(a+b+1)).
    let (mut a, mut b) = (i / 2, j / 2);
    let mut f = Rat::new(Dy::ONE, 1)?;
    while a > 0 || b > 0 {
        let k = if a > 0 { a } else { b };
        f = f.times_ratio((2 * k - 1) as i128, (2 * (a + b + 1)) as i128)?;
        if a > 0 {
            a -= 1;
        } else {
            b -= 1;
        }
    }
    Ok(f)
}
fn integral(a: &Poly2, disk: bool, du: usize, dv: usize) -> Result<f64> {
    let mut q = Rat::ZERO;
    for (i, row) in a.iter().enumerate() {
        for (j, &c) in row.iter().enumerate() {
            let (u, v) = (i + du, j + dv);
            let k = if disk {
                disk_factor(u, v)?
            } else {
                Rat::new(Dy::ONE, ((u + 1) * (v + 1)) as i128)?
            };
            q = q.add(Rat::new(c.mul(k.num)?, k.den)?)?;
        }
    }
    Ok(q.value()? * if disk { std::f64::consts::PI } else { 1. })
}
#[derive(Debug, Clone, Copy)]
pub(in crate::brep::v2) struct LocalGraphMoments {
    pub volume: f64,
    pub first: Vec3,
}
/// Exact coefficient integration over the normalized square and the
/// interior circle. First moments are body-local. No quadrature samples;
/// pi and final rational division are evaluated only after exact sums.
pub(in crate::brep::v2) fn graph_local_moments(
    s: &NurbsSurface,
    center: [f64; 2],
    radius: f64,
    t: f64,
) -> Result<(LocalGraphMoments, LocalGraphMoments)> {
    let proof = spec(s, center, radius, t)?;
    let q = coefficients(s, vec![Dy::ZERO, Dy::ONE], vec![Dy::ZERO, Dy::ONE])?;
    let p = coefficients(
        s,
        vec![proof.center[0], proof.rn],
        vec![proof.center[1], proof.rn],
    )?;
    let w = proof.w.binary64()?;
    let jac = proof.w.mul(proof.w)?.binary64()?;
    let r = Dy::read(radius)?;
    let r2 = r.mul(r)?.binary64()?;
    let v = jac * integral(&q, false, 0, 0)?;
    let m = Vec3::new(
        jac * w * integral(&q, false, 1, 0)?,
        jac * w * integral(&q, false, 0, 1)?,
        jac * 0.5 * integral(&square(&q)?, false, 0, 0)?,
    );
    let vi = r2 * integral(&p, true, 0, 0)?;
    let mi = Vec3::new(
        center[0] * vi + r2 * radius * integral(&p, true, 1, 0)?,
        center[1] * vi + r2 * radius * integral(&p, true, 0, 1)?,
        r2 * 0.5 * integral(&square(&p)?, true, 0, 0)?,
    );
    if !v.is_finite()
        || !vi.is_finite()
        || v <= vi
        || vi <= 0.
        || !xyz(m).iter().chain(xyz(mi).iter()).all(|x| x.is_finite())
    {
        return Err(precision());
    }
    Ok((
        LocalGraphMoments {
            volume: v,
            first: m,
        },
        LocalGraphMoments {
            volume: vi,
            first: mi,
        },
    ))
}

#[cfg(test)]
mod cone_support_tests {
    use super::*;
    fn roof(change: f64) -> NurbsSurface {
        let zs = [
            [8., 8., 8., 8., 8.],
            [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
            [8., 2045. / 256., 479. / 64. + change, 2045. / 256., 8.],
            [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
            [8., 8., 8., 8., 8.],
        ];
        let cp = (0..5)
            .flat_map(|i| {
                (0..5).map(move |j| {
                    crate::ControlPoint::new(Vec3::new(2. * i as f64, 2. * j as f64, zs[i][j]), 1.)
                })
            })
            .collect();
        let knots = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
        NurbsSurface::new(4, 4, knots.clone(), knots, 5, 5, cp).unwrap()
    }
    #[test]
    fn cone_circle_support_proves_unique_transverse_level_without_sampling() {
        let (h, r, c, uv) = certify_level_cone_support(&roof(0.), [4., 4.], 3., 12., 1e-9).unwrap();
        assert_eq!((h, r, c, uv), (8., 1., [0.5, 0.5], 0.125));
    }
    #[test]
    fn cone_circle_support_refuses_nonlevel_and_wrong_shape() {
        assert!(certify_level_cone_support(&roof(1. / 16.), [4., 4.], 3., 12., 1e-9).is_err());
        assert!(certify_level_cone_support(&roof(0.), [2., 4.], 3., 12., 1e-9).is_err());
        assert!(certify_level_cone_support(&roof(0.), [4., 4.], 3., 11., 1e-9).is_err());
        assert!(certify_level_cone_support(&roof(0.), [4., 4.], 3., 8., 1e-9).is_err());
    }

    #[test]
    fn cone_circle_section_checks_actual_source_owners_and_exact_angle() {
        use crate::brep::v2::{
            primitives::create_cone, sweep_extrude::create_heightfield_solid, BodyId,
        };
        let a = create_heightfield_solid(
            BodyId("cone-stock".into()),
            Plane::xy(),
            8.,
            8.,
            &roof(0.),
            1e-9,
        )
        .unwrap();
        let p = RigidPlacement::try_from(Plane {
            origin: Vec3::new(4., 4., 0.),
            ..Plane::xy()
        })
        .unwrap();
        let b = create_cone(BodyId("cone-tool".into()), p, 3., 12.).unwrap();
        let rid = a
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap()
            .id
            .clone();
        let section = certify_level_graph_cone_section(&a, &rid, &b, 1e-9).unwrap();
        assert_eq!(
            (section.height, section.radius, section.slope),
            (8., 1., 0.25)
        );
        assert_eq!(section.graph_owner.body, a.id);
        assert_eq!(section.cone_owner.body, b.id);
        let mut bad = b.clone();
        let f = bad
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface, Surface3D::Cone { .. }))
            .unwrap();
        let Surface3D::Cone { semi_angle, .. } = &mut f.surface else {
            unreachable!()
        };
        *semi_angle = semi_angle.next_up();
        assert!(certify_level_graph_cone_section(&a, &rid, &bad, 1e-9).is_err());
    }
}

pub(in crate::brep::v2) fn recover_cone_base(r:f64,a:f64,h:f64)->Result<f64>{
 Dy::read(r)?.mul(Dy::read(a)?)?.div(Dy::read(a)?.sub(Dy::read(h)?)?)?.binary64()
}
pub(in crate::brep::v2) fn exact_cone_line_subset(a:Vec3,b:Vec3,x:Vec3,y:Vec3)->Result<bool>{
 let a=dyvec(a)?;let b=dyvec(b)?;let d=[b[0].sub(a[0])?,b[1].sub(a[1])?,b[2].sub(a[2])?];
 for p in [dyvec(x)?,dyvec(y)?]{let q=[p[0].sub(a[0])?,p[1].sub(a[1])?,p[2].sub(a[2])?];
 if cross(d,q)? != [Dy::ZERO;3]{return Ok(false);}
 for i in 0..3{if d[i].sign()>=0&&(q[i].sign()<0||d[i].sub(q[i])?.sign()<0)||d[i].sign()<0&&(q[i].sign()>0||q[i].sub(d[i])?.sign()<0){return Ok(false);}}
 }Ok(x!=y)
}

#[cfg(test)]
#[test]
fn final_rational_measurement_rounding_is_bounded() {
    let n0 = (1i128 << 60) + 1;
    let exact = Rat::new(Dy::new(n0, -60), 3).unwrap();
    assert!(exact.num.binary64().is_err());
    assert!((exact.value().unwrap() - 1. / 3.).abs() < 4. * f64::EPSILON / 3.);
    assert_eq!(Rat::new(n(7), 3).unwrap().value().unwrap(), 7. / 3.);
    assert!(Rat::new(Dy::new(n0, -1100), 3).unwrap().value().is_err());
}
