//! Certified analytic point classification (no display geometry).
//! A positive tolerance defines per-support bands, not signed distance to a
//! corner. An exterior support wins; strictly inside all bands is Inside;
//! the remaining points are Boundary.
use std::cmp::Ordering::{self, Equal, Greater, Less};
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};

use super::super::{
    validate::validate, BrepBodyV2, BrepV2Error, Curve3D, Face, FaceId, Orientation, PCurve2D,
    ParameterRange, RigidPlacement, ShellKind, Surface3D, TopologyId,
};
use Orientation::{Forward, Reversed};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "solid point classification";
const MAX_FACES: usize = 128;
const MAX_VERTICES: usize = 128;
const MAX_COEDGES: usize = 768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointLocation {
    Inside,
    Boundary,
    Outside,
}

fn unsupported(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn precision() -> BrepV2Error {
    unresolved("exact predicate exceeds its finite dyadic arithmetic budget")
}

fn unresolved(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}

// Low to high nonoverlapping f64 expansion (exact sum of its terms).
// GrowExpansion (TwoSum) and FMA error-free product. Reject exponent loss
// and bound the dynamic expansion; never substitute a rounded predicate.
#[derive(Clone, Debug)]
struct E(Vec<f64>);
impl E {
    fn f(x: f64) -> R<Self> {
        if !x.is_finite() || (x != 0. && !x.is_normal()) {
            Err(precision())
        } else {
            Ok(Self(if x == 0. { vec![] } else { vec![x] }))
        }
    }
    fn grow(&mut self, mut q: f64) -> R<()> {
        if q == 0. {
            return Ok(());
        }
        let mut out = Vec::with_capacity(self.0.len() + 1);
        for &p in &self.0 {
            let sum = q + p;
            let b = sum - q;
            let error = (q - (sum - b)) + (p - b);
            if !sum.is_finite() || !error.is_finite() {
                return Err(precision());
            }
            if error != 0. {
                out.push(error);
            }
            q = sum;
        }
        if q != 0. {
            out.push(q);
        }
        if out.len() > 128 {
            return Err(precision());
        }
        self.0 = out;
        Ok(())
    }
    fn add(&self, rhs: &Self) -> R<Self> {
        let mut out = self.clone();
        for &p in &rhs.0 {
            out.grow(p)?;
        }
        Ok(out)
    }
    fn sub(&self, rhs: &Self) -> R<Self> {
        let mut out = self.clone();
        for &p in &rhs.0 {
            out.grow(-p)?;
        }
        Ok(out)
    }
    fn mul(&self, rhs: &Self) -> R<Self> {
        let mut out = Self(vec![]);
        for &a in &self.0 {
            for &b in &rhs.0 {
                let p = a * b;
                // 2^-960 guard: even a bit 106 below the highest remains
                // representable in binary64.
                if !p.is_finite() || p.abs() < f64::from_bits(63_u64 << 52) {
                    return Err(precision());
                }
                out.grow(a.mul_add(b, -p))?;
                out.grow(p)?;
            }
        }
        Ok(out)
    }
    fn sq(&self) -> R<Self> {
        self.mul(self)
    }
    fn sign(&self) -> Ordering {
        self.0
            .last()
            .map_or(Equal, |&v| if v < 0. { Less } else { Greater })
    }
}

#[derive(Clone, Debug)]
struct V([E; 3]);
impl V {
    fn f(v: Vec3) -> R<Self> {
        Ok(Self([E::f(v.x)?, E::f(v.y)?, E::f(v.z)?]))
    }
    fn add(&self, b: &Self) -> R<Self> {
        Ok(Self([
            self.0[0].add(&b.0[0])?,
            self.0[1].add(&b.0[1])?,
            self.0[2].add(&b.0[2])?,
        ]))
    }
    fn sub(&self, b: &Self) -> R<Self> {
        Ok(Self([
            self.0[0].sub(&b.0[0])?,
            self.0[1].sub(&b.0[1])?,
            self.0[2].sub(&b.0[2])?,
        ]))
    }
    fn scale(&self, t: &E) -> R<Self> {
        Ok(Self([
            self.0[0].mul(t)?,
            self.0[1].mul(t)?,
            self.0[2].mul(t)?,
        ]))
    }
    fn dot(&self, b: &Self) -> R<E> {
        self.0[0]
            .mul(&b.0[0])?
            .add(&self.0[1].mul(&b.0[1])?)?
            .add(&self.0[2].mul(&b.0[2])?)
    }
    fn cross(&self, b: &Self) -> R<Self> {
        let [x, y, z] = &self.0;
        let [u, v, w] = &b.0;
        Ok(Self([
            y.mul(w)?.sub(&z.mul(v)?)?,
            z.mul(u)?.sub(&x.mul(w)?)?,
            x.mul(v)?.sub(&y.mul(u)?)?,
        ]))
    }
    fn zero(&self) -> bool {
        self.0.iter().all(|c| c.sign() == Equal)
    }
}

/// Exact coplanarity and strict convexity of one ordered quadrilateral.
pub(in crate::brep::v2) fn strict_planar_quad(points: [Vec3; 4]) -> R<bool> {
    let [a, b, c, d] = points;
    let p = [V::f(a)?, V::f(b)?, V::f(c)?, V::f(d)?];
    let n = p[1].sub(&p[0])?.cross(&p[3].sub(&p[0])?)?;
    if n.zero() || p[2].sub(&p[0])?.dot(&n)?.sign() != Equal {
        return Ok(false);
    }
    for i in 0..4 {
        let a = p[(i + 1) % 4].sub(&p[i])?;
        let b = p[(i + 2) % 4].sub(&p[(i + 1) % 4])?;
        if a.cross(&b)?.dot(&n)?.sign() != Greater {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Exact, strictly convex quadrilateral facets of a bounded closed polyhedron.
/// Ring order is the material-side traversal already certified by topology.
pub(in crate::brep::v2) fn strict_quad_hull(vertices:&[Vec3],rings:&[[usize;4]])->R<()> {
    let err=||unsupported("quadrilateral hull must have exact planar strictly convex outward facets");
    if vertices.len()!=8 || rings.len()!=6 {return Err(err());}
    let p=vertices.iter().copied().map(V::f).collect::<R<Vec<_>>>()?;
    for ring in rings {
        if ring.iter().any(|&i|i>=p.len()) || ring.iter().collect::<std::collections::BTreeSet<_>>().len()!=4 {return Err(err());}
        let a=&p[ring[0]];let u=p[ring[1]].sub(a)?;let v=p[ring[2]].sub(a)?;let n=u.cross(&v)?;
        if n.zero(){return Err(err());}
        for j in 0..4 {let edge=p[ring[(j+1)%4]].sub(&p[ring[j]])?;let next=p[ring[(j+2)%4]].sub(&p[ring[(j+1)%4]])?;if edge.cross(&next)?.dot(&n)?.sign()!=Greater{return Err(err());}}
        for (j,q) in p.iter().enumerate(){let expected=if ring.contains(&j){Equal}else{Less};if q.sub(a)?.dot(&n)?.sign()!=expected{return Err(err());}}
    }
    Ok(())
}
pub(in crate::brep::v2) fn exact_quad_chart_winding(uv:[[f64;2];4],orientation:Orientation)->R<bool>{let expect=if orientation==Forward{Greater}else{Less};for j in 0..4{if uv_side(uv[j],uv[(j+1)%4],uv[(j+2)%4])?!=expect{return Ok(false);}}Ok(true)}
pub(in crate::brep::v2) fn exact_plane_trim_point(frame:Plane,uv:[f64;2],v:Vec3)->R<bool>{Ok(lift(frame,uv)?.sub(&V::f(v)?)?.zero())}

/// Convert a ratio with a positive exact denominator to nearest binary64,
/// proving the rounding cell against exact midpoint numerators. The f64
/// quotient here is just an initial candidate; neither it nor the rounded
/// transpose of a represented rotation decides the station ordering.
fn round_ratio(n: &E, d: &E) -> R<f64> {
    if n.sign() == Equal {
        return Ok(0.);
    }
    let mut q = n.0.iter().sum::<f64>() / d.0.iter().sum::<f64>();
    let twice = n.mul(&E::f(2.)?)?;
    for _ in 0..4 {
        let lower = q.next_down();
        let upper = q.next_up();
        let midpoint = |neighbor| d.mul(&E::f(q)?.add(&E::f(neighbor)?)?);
        let even = q.to_bits() & 1 == 0;
        let lo = twice.sub(&midpoint(lower)?)?.sign();
        let hi = twice.sub(&midpoint(upper)?)?.sign();
        if lo == Less || (lo == Equal && !even) {
            q = lower;
        } else if hi == Greater || (hi == Equal && !even) {
            q = upper;
        } else {
            return Ok(q);
        }
    }
    Err(precision())
}

pub(super) struct AlignedBoxStations {
    numerator: [[E; 2]; 3],
    denominator: E,
    /// Indexed `[axis][tool_side][stock_side]`, before either station is
    /// rounded into the output's persistent local chart.
    pub(super) order: [[[Ordering; 2]; 2]; 3],
}
impl AlignedBoxStations {
    pub(super) fn represented(
        &self,
        stock: [[f64; 3]; 2],
        (mouth_axis, cut_side, mouth): (usize, usize, f64),
        keep_stock_faces: bool,
    ) -> R<[[f64; 3]; 2]> {
        let mut out = [[0.; 3]; 2];
        for i in 0..3 {
            for side in 0..2 {
                // The unused portion of the tool is clipped by the exact
                // stock plane; do not require its discarded endpoint to
                // have a place in the output's carrier.
                if i == mouth_axis && side == cut_side {
                    out[side][i] = mouth;
                    continue;
                }
                let station = round_ratio(&self.numerator[i][side], &self.denominator)?;
                for k in 0..2 {
                    if keep_stock_faces && station.partial_cmp(&stock[k][i]) != Some(self.order[i][side][k]) {
                        // Neither invent clearance at real contact nor turn
                        // different material stations into one equality.
                        return Err(unresolved("ordered Boolean supports collapse in the local B-Rep carrier"));
                    }
                }
                out[side][i] = station;
            }
            if out[0][i] >= out[1][i] {
                return Err(unresolved("positive Boolean span collapses in the local B-Rep carrier"));
            }
        }
        Ok(out)
    }
}

/// Order an aligned box's support stations in the stock chart. Identical
/// authored bases leave a pure local translation. Cramer's rule on their
/// exact represented coefficients avoids rounding the survey-space corners
/// or assuming the rounded basis has exactly unit-length columns.
pub(super) fn aligned_box_stations(
    stock: Plane,
    tool: Plane,
    stock_bounds: [[f64; 3]; 2],
    tool_bounds: [[f64; 3]; 2],
) -> R<Option<AlignedBoxStations>> {
    if [stock.x_axis, stock.y_axis, stock.normal] != [tool.x_axis, tool.y_axis, tool.normal] {
        return Ok(None);
    }
    let [x, y, z] = [V::f(stock.x_axis)?, V::f(stock.y_axis)?, V::f(stock.normal)?];
    let delta = V::f(tool.origin)?.sub(&V::f(stock.origin)?)?;
    let dual = [y.cross(&z)?, z.cross(&x)?, x.cross(&y)?];
    let d = x.dot(&dual[0])?;
    if d.sign() != Greater {
        return Err(precision());
    }
    let mut numerator = std::array::from_fn(|_| std::array::from_fn(|_| E(Vec::new())));
    let mut order = [[[Equal; 2]; 2]; 3];
    for i in 0..3 {
        let shift = delta.dot(&dual[i])?;
        for side in 0..2 {
            let n = shift.add(&d.mul(&E::f(tool_bounds[side][i])?)?)?;
            for k in 0..2 {
                order[i][side][k] = n.sub(&d.mul(&E::f(stock_bounds[k][i])?)?)?.sign();
            }
            numerator[i][side] = n;
        }
    }
    Ok(Some(AlignedBoxStations { numerator, denominator: d, order }))
}

#[derive(Debug)]
enum Support {
    Plane {
        origin: V,
        outward: V,
        band: E,
    },
    Cylinder {
        origin: V,
        axis: V,
        radius: E,
        tolerance: E,
        limits: CylinderLimits,
    },
}
impl Support {
    fn plane(frame: Plane, sense: Orientation, tolerance: &E) -> R<Self> {
        let mut outward = V::f(frame.x_axis)?.cross(&V::f(frame.y_axis)?)?;
        if outward.dot(&V::f(frame.normal)?)?.sign() != Greater {
            return Err(unsupported("plane chart handedness is not certified"));
        }
        if sense == Reversed {
            outward = outward.scale(&E::f(-1.)?)?;
        }
        let band = outward.dot(&outward)?.mul(&tolerance.sq()?)?;
        Ok(Self::Plane {
            origin: V::f(frame.origin)?,
            outward,
            band,
        })
    }
    // Homogeneous coordinates p/den in the local model (den > 0).
    fn classify(&self, p: &V, den: &E) -> R<PointLocation> {
        use PointLocation::{Boundary, Inside, Outside};
        match self {
            Self::Plane {
                origin,
                outward,
                band,
            } => {
                let d = p.sub(&origin.scale(den)?)?.dot(outward)?;
                let far = d.sq()?.sub(&band.mul(&den.sq()?)?)?.sign() == Greater;
                Ok(match (d.sign(), far) {
                    (Greater, true) => Outside,
                    (Less, true) => Inside,
                    _ => Boundary,
                })
            }
            Self::Cylinder {
                origin,
                axis,
                radius,
                tolerance,
                ..
            } => {
                // Certified unit axis: cross product norm is radial distance.
                let cross = p.sub(&origin.scale(den)?)?.cross(axis)?;
                let radial2 = cross.dot(&cross)?;
                let outer = radius.add(tolerance)?.mul(den)?.sq()?;
                if radial2.sub(&outer)?.sign() == Greater {
                    return Ok(Outside);
                }
                let inner = radius.sub(tolerance)?;
                if inner.sign() == Greater && radial2.sub(&inner.mul(den)?.sq()?)?.sign() == Less {
                    return Ok(Inside);
                }
                Ok(Boundary)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct CylinderLimits {
    axial: ParameterRange,
    caps: [FaceId; 2],
}

/// An exact interior constant-V cut of a certified full cylinder. This
/// receipt alone does not fit a finite disk into an arbitrary cutter trim.
#[derive(Clone, Debug, PartialEq)]
pub struct PerpendicularCylinderCut {
    axial: ParameterRange,
    caps: [FaceId; 2],
    cut_v: f64,
    outward_increases_v: bool,
}

impl PerpendicularCylinderCut {
    pub fn axial_range(&self) -> ParameterRange {
        self.axial
    }
    /// Owned lower and upper cap FaceIds in increasing wall V order.
    pub fn caps(&self) -> &[FaceId; 2] {
        &self.caps
    }
    pub fn cut_v(&self) -> f64 {
        self.cut_v
    }
    /// True iff axial V greater than cut_v is outside the cutter halfspace.
    pub fn outward_increases_v(&self) -> bool {
        self.outward_increases_v
    }
}

/// Snapshot of one certified strict convex polytope or fully capped right
/// circular cylinder. No IDs are generated or modified.
#[derive(Debug)]
pub struct CertifiedSolid {
    supports: Vec<(FaceId, Support)>,
    placement: RigidPlacement,
    convex_vertices: Option<Vec<V>>,
    tolerance: f64,
}

impl CertifiedSolid {
    pub fn from_body(body: &BrepBodyV2, tolerance: f64) -> R<Self> {
        if !tolerance.is_finite() || tolerance <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "tolerance",
                reason: "expected a finite positive length".into(),
            });
        }
        if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            || body.faces.len() > MAX_FACES
            || body.vertices.len() > MAX_VERTICES
            || body.coedges.len() > MAX_COEDGES
            || body.edges.len() > MAX_COEDGES
            || body.loops.len() > MAX_FACES
            || body.shells[0].faces.len() > MAX_FACES
            || body.loops.iter().any(|r| r.coedges.len() > MAX_COEDGES)
            || body.faces.iter().any(|f| !f.inner_loops.is_empty())
        {
            return Err(unsupported(
                "requires a bounded single outer shell, no void or open shell",
            ));
        }
        let planar = body
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }));
        let cylinder = body.faces.len() == 3
            && body
                .faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
                .count()
                == 1
            && body
                .faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
                .count()
                == 2;
        if !planar && !cylinder {
            return Err(unsupported(
                "requires convex line/plane boundaries or one full cylinder with exact disk caps",
            ));
        }
        if body
            .coedges
            .iter()
            .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            || body
                .edges
                .iter()
                .any(|e| !matches!(e.curve, Curve3D::Line { .. } | Curve3D::Circle { .. }))
        {
            return Err(unsupported(
                "requires authored line, circle and disk/line chart data",
            ));
        }
        // Existing closed-manifold, ownership and reciprocal twin checks.
        // The stronger exact certificates never rely on sampled agreement.
        validate(body, tolerance)?;
        let t = E::f(tolerance)?;
        let (supports, convex_vertices) = if planar {
            (
                convex(body, &t)?,
                Some(
                    body.vertices
                        .iter()
                        .map(|v| V::f(v.position))
                        .collect::<R<_>>()?,
                ),
            )
        } else {
            (cylinder_solid(body, &t, tolerance)?, None)
        };
        Ok(Self {
            supports,
            placement: body.placement,
            convex_vertices,
            tolerance,
        })
    }

    /// The axial cylinder cut only needs the finite cutter's six true
    /// halfspaces. If an ordinary orthogonal extrusion rounded a side's
    /// parametrization, prove the box using its owned model-space rails,
    /// never by modifying the cutter or trusting a bounding box alone.
    pub(super) fn for_finite_cylinder_cutter(body: &BrepBodyV2, tolerance: f64) -> R<Self> {
        match Self::from_body(body, tolerance) {
            Err(error @ BrepV2Error::UnsupportedGeometry { .. }) => {
                match cardinal_cutter_supports(body, tolerance) {
                    Ok(supports) => Ok(Self {
                        supports,
                        placement: body.placement,
                        convex_vertices: Some(
                            body.vertices.iter().map(|v| V::f(v.position)).collect::<R<_>>()?,
                        ),
                        tolerance,
                    }),
                    Err(BrepV2Error::UnsupportedGeometry { .. }) => Err(error),
                    Err(e) => Err(e),
                }
            }
            certified => certified,
        }
    }

    pub fn classify_local(&self, point: Vec3) -> R<PointLocation> {
        self.classify(&query(point)?, &E::f(1.)?)
    }

    /// Invert the actual stored placement by exact Cramer's rule. No rounded
    /// world-local subtraction or transpose approximation enters the signs.
    /// The tolerance remains in local model metres.
    pub fn classify_world(&self, point: Vec3) -> R<PointLocation> {
        let frame = self.placement.frame();
        let a = V::f(frame.x_axis)?;
        let b = V::f(frame.y_axis)?;
        let c = V::f(frame.normal)?;
        let p = query(point)?.sub(&V::f(frame.origin)?)?;
        let bc = b.cross(&c)?;
        let det = a.dot(&bc)?;
        if det.sign() != Greater {
            return Err(precision());
        }
        self.classify(
            &V([p.dot(&bc)?, p.dot(&c.cross(&a)?)?, p.dot(&a.cross(&b)?)?]),
            &det,
        )
    }

    /// Side of the named face's oriented *untrimmed support*, not inclusion
    /// in the bounded face patch. Inside is the material-facing side.
    pub fn classify_face_local(&self, face: &FaceId, point: Vec3) -> R<PointLocation> {
        self.supports
            .iter()
            .find(|(id, _)| id == face)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))?
            .1
            .classify(&query(point)?, &E::f(1.)?)
    }

    /// Proves that a consumer treating the proposed stored normal as the
    /// plane's covector uses exactly this face's oriented supporting plane.
    /// A same-oriented in-plane shift of the origin does not change the plane.
    pub fn matches_outward_planar_support(&self, face: &FaceId, proposed: Plane) -> R<bool> {
        let (_, support) = self
            .supports
            .iter()
            .find(|(id, _)| id == face)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))?;
        let Support::Plane {
            origin, outward, ..
        } = support
        else {
            return Ok(false);
        };
        let candidate = V::f(proposed.normal)?;
        Ok(outward.cross(&candidate)?.zero()
            && outward.dot(&candidate)?.sign() == Greater
            && V::f(proposed.origin)?.sub(origin)?.dot(outward)?.sign() == Equal)
    }

    /// Verify an untrimmed oriented plane against a constant V supplied by
    /// analytic SSI, using the actual chart's X cross Y and cap ownership.
    /// The whole section is transversely in the wall interior beyond both
    /// cap tolerance bands. Caller separately verifies shared local frame
    /// and finite cutter-trim coverage.
    pub fn certify_perpendicular_cylinder_cut(
        &self,
        wall: &FaceId,
        cutter: Plane,
        outward: Orientation,
        ssi_v: f64,
    ) -> R<PerpendicularCylinderCut> {
        let support = self.support(wall)?;
        let plane = Support::plane(cutter, outward, &E::f(1.)?)?;
        perpendicular_cut(support, &plane, ssi_v)
    }

    /// Stronger finite-solid admission: one actual oriented face of an
    /// equally placed convex planar cutter cuts the cylinder, while *every*
    /// other cutter support strictly contains the full cylinder. Therefore
    /// membership in the cutter on this cylinder is exactly membership in
    /// the one cutter halfspace; not a vote at boundary sample points.
    pub fn certify_cylinder_cut_by_convex(
        &self,
        wall: &FaceId,
        cutter: &Self,
        cutter_face: &FaceId,
        ssi_v: f64,
    ) -> R<PerpendicularCylinderCut> {
        if self.placement != cutter.placement
            || self.tolerance != cutter.tolerance
            || cutter.convex_vertices.is_none()
        {
            return Err(unsupported(
                "cylinder cut needs an equally placed certified convex planar cutter and a common tolerance",
            ));
        }
        let cylinder = self.support(wall)?;
        let cut = perpendicular_cut(cylinder, cutter.support(cutter_face)?, ssi_v)?;
        for (id, support) in &cutter.supports {
            if id != cutter_face && !contains_full_cylinder(support, cylinder)? {
                return Err(unsupported(
                    "another cutter face clips the cylinder or enters its clearance band",
                ));
            }
        }
        Ok(cut)
    }

    /// Find the one actual cutter face that crosses every cylinder
    /// generator. The other *finite* cutter faces must be proved clear of
    /// the full stock, not just clear of a few sampled rim points.
    pub(super) fn oblique_cylinder_cutter<'a>(
        &self,
        wall: &FaceId,
        cutter: &'a BrepBodyV2,
    ) -> R<Option<(&'a Face, bool)>> {
        if self.placement != cutter.placement {
            return Ok(None);
        }
        let cylinder = self.support(wall)?;
        let Support::Cylinder { limits, .. } = cylinder else {
            return Ok(None);
        };
        if !cutter.faces.iter().any(|f| {
            matches!(f.surface, Surface3D::Plane { frame }
                if frame.normal.z != 0. && (frame.normal.x != 0. || frame.normal.y != 0.))
        }) {
            return Ok(None);
        }
        // Already-supported convex stock is preferred. The narrow fallback
        // proves all six full directed quad supports of the finite cutter
        // within the same tolerance used by native source validation.
        let supports = match Self::from_body(cutter, self.tolerance) {
            Ok(valid) => valid.supports,
            Err(BrepV2Error::UnsupportedGeometry { .. }) => {
                let Some(supports) = finite_quad_cutter(cutter, self.tolerance)? else {
                    return Ok(None);
                };
                supports
            }
            Err(e) => return Err(e),
        };
        let mut chosen = None;
        for (id, support) in supports {
            if contains_full_cylinder(&support, cylinder)? {
                continue;
            }
            if chosen.is_some() {
                return Ok(None);
            }
            let Some(face) = cutter.faces.iter().find(|f| f.id == id) else {
                return Ok(None);
            };
            let Surface3D::Plane { frame } = face.surface else {
                return Ok(None);
            };
            let n = frame.x_axis.cross(frame.y_axis);
            if n.z == 0. || (n.x == 0. && n.y == 0.) {
                return Ok(None);
            }
            let a = axial_disk_side(&support, cylinder, limits.axial.min)?;
            let b = axial_disk_side(&support, cylinder, limits.axial.max)?;
            if !matches!((a, b), (Less, Greater) | (Greater, Less)) {
                return Ok(None);
            }
            chosen = Some((face, b == Greater));
        }
        Ok(chosen)
    }

    fn support(&self, face: &FaceId) -> R<&Support> {
        self.supports
            .iter()
            .find(|(id, _)| id == face)
            .map(|(_, support)| support)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))
    }

    /// Sufficient disjointness certificate, not a complete SAT. True iff
    /// one planar support excludes every vertex of the other convex polytope
    /// beyond this certificate's tolerance; affine extrema occur at vertices.
    pub fn strictly_separates(&self, other: &Self) -> R<bool> {
        if self.placement != other.placement {
            return Err(unsupported("separation requires identical body placements"));
        }
        let vertices = other
            .convex_vertices
            .as_ref()
            .ok_or_else(|| unsupported("separation needs a certified opposing convex polytope"))?;
        let den = E::f(1.)?;
        for (_, support) in &self.supports {
            if matches!(support, Support::Plane { .. }) {
                let mut excludes = true;
                for p in vertices {
                    if support.classify(p, &den)? != PointLocation::Outside {
                        excludes = false;
                        break;
                    }
                }
                if excludes {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn classify(&self, point: &V, den: &E) -> R<PointLocation> {
        let mut result = PointLocation::Inside;
        for (_, support) in &self.supports {
            match support.classify(point, den)? {
                PointLocation::Outside => return Ok(PointLocation::Outside),
                PointLocation::Boundary => result = PointLocation::Boundary,
                PointLocation::Inside => {}
            }
        }
        Ok(result)
    }
}

fn perpendicular_cut(
    cylinder: &Support,
    plane: &Support,
    ssi_v: f64,
) -> R<PerpendicularCylinderCut> {
    let Support::Cylinder {
        origin,
        axis,
        limits,
        tolerance,
        ..
    } = cylinder
    else {
        return Err(unsupported(
            "selected wall is not a certified full cylinder",
        ));
    };
    let Support::Plane {
        origin: cut_origin,
        outward,
        ..
    } = plane
    else {
        return Err(unsupported("selected cutter is not planar"));
    };
    if !ssi_v.is_finite() {
        return Err(BrepV2Error::InvalidParameter {
            field: "ssi_v",
            reason: "expected a finite constant cylinder V".into(),
        });
    }
    if !axis.cross(outward)?.zero() {
        return Err(unsupported(
            "cutter plane is not exactly perpendicular to the cylinder axis",
        ));
    }
    let direction = axis.dot(outward)?.sign();
    if direction == Equal {
        return Err(unsupported("cutter has no oriented planar support"));
    }
    let v = E::f(ssi_v)?;
    // The cylinder frame is exactly unit, so projection requires no division.
    if cut_origin.sub(origin)?.dot(axis)?.sub(&v)?.sign() != Equal {
        return Err(unsupported(
            "SSI constant V does not exactly match the cutter plane",
        ));
    }
    let from_low = v.sub(&E::f(limits.axial.min)?)?;
    let from_high = E::f(limits.axial.max)?.sub(&v)?;
    for gap in [&from_low, &from_high] {
        if gap.add(tolerance)?.sign() == Less {
            return Err(unsupported(
                "plane section does not meet the finite cylinder wall",
            ));
        }
    }
    if from_low.sub(tolerance)?.sign() != Greater || from_high.sub(tolerance)?.sign() != Greater {
        return Err(unresolved(
            "section hits or enters the tolerance band of a cylinder cap",
        ));
    }
    Ok(PerpendicularCylinderCut {
        axial: limits.axial,
        caps: limits.caps.clone(),
        cut_v: ssi_v,
        outward_increases_v: direction == Greater,
    })
}

fn contains_full_cylinder(plane: &Support, cylinder: &Support) -> R<bool> {
    let Support::Plane {
        origin: plane_origin,
        outward,
        band,
    } = plane
    else {
        return Err(unsupported("cutter clearance needs a planar support"));
    };
    let Support::Cylinder {
        origin,
        axis,
        radius,
        limits,
        ..
    } = cylinder
    else {
        return Err(unsupported("cutter clearance needs a certified cylinder"));
    };
    let axial_slope = axis.dot(outward)?;
    let endpoint = if axial_slope.sign() == Greater {
        limits.axial.max
    } else {
        limits.axial.min
    };
    // The maximum affine support value on the cylinder includes the axial
    // endpoint and radial disk extrema. Prove -d > A+B without sqrt, where
    // d is the axial endpoint affine value, A radial support, B tolerance.
    let d = origin
        .sub(plane_origin)?
        .dot(outward)?
        .add(&axial_slope.mul(&E::f(endpoint)?)?)?;
    if d.sign() != Less {
        return Ok(false);
    }
    let radial = axis.cross(outward)?;
    let a2 = radial.dot(&radial)?.mul(&radius.sq()?)?;
    let c = d.sq()?.sub(&a2)?.sub(band)?;
    if c.sign() != Greater {
        return Ok(false);
    }
    Ok(c.sq()?.sub(&E::f(4.)?.mul(&a2)?.mul(band)?)?.sign() == Greater)
}

// Whole disk on one side of a plane's tolerance band. The signed axis
// endpoint and radial extremum use exact expansions and a square comparison.
fn axial_disk_side(plane: &Support, cylinder: &Support, axial: f64) -> R<Ordering> {
    let Support::Plane { origin, outward, band } = plane else {
        return Ok(Equal);
    };
    let Support::Cylinder { origin: o, axis, radius, .. } = cylinder else {
        return Ok(Equal);
    };
    let d = o.sub(origin)?.dot(outward)?.add(&axis.dot(outward)?.mul(&E::f(axial)?)?)?;
    let radial = axis.cross(outward)?;
    let a2 = radial.dot(&radial)?.mul(&radius.sq()?)?;
    let c = d.sq()?.sub(&a2)?.sub(band)?;
    if c.sign() == Greater
        && c.sq()?.sub(&E::f(4.)?.mul(&a2)?.mul(band)?)?.sign() == Greater
    {
        Ok(d.sign())
    } else {
        Ok(Equal)
    }
}

fn finite_quad_cutter(body: &BrepBodyV2, tolerance: f64) -> R<Option<Vec<(FaceId, Support)>>> {
    use std::collections::{BTreeMap, BTreeSet};
    use PointLocation::{Boundary, Inside};
    if !matches!(&body.shells[..], [s] if s.kind == ShellKind::Outer)
        || body.faces.len() != 6 || body.vertices.len() != 8 || body.edges.len() != 12
        || body.coedges.len() != 24 || body.loops.len() != 6
        || body.edges.iter().any(|e| e.domain != range(0., 1.) || !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Ok(None);
    }
    validate(body, tolerance)?;
    let t = E::f(tolerance)?;
    let one = E::f(1.)?;
    let edges = body.edges.iter().map(|e| (&e.id, e)).collect::<BTreeMap<_, _>>();
    let mut supports = Vec::with_capacity(6);
    for face in &body.faces {
        let Surface3D::Plane { frame } = face.surface else {
            return Ok(None);
        };
        if !face.inner_loops.is_empty() {
            return Ok(None);
        }
        let uses = outer(body, face)?;
        let mut owned = BTreeSet::new();
        let mut uv = Vec::with_capacity(4);
        for co in uses {
            let PCurve2D::Line { start, domain, .. } = co.pcurve else {
                return Ok(None);
            };
            if domain != range(0., 1.) {
                return Ok(None);
            }
            let e = edges[&co.edge];
            let v = if co.orientation == Forward { &e.start } else { &e.end };
            if !owned.insert(v) {
                return Ok(None);
            }
            uv.push(start);
        }
        let Ok(quad) = uv.try_into() else {
            return Ok(None);
        };
        if !exact_quad_chart_winding(quad, face.orientation)? {
            return Ok(None);
        }
        let support = Support::plane(frame, face.orientation, &t)?;
        for v in &body.vertices {
            let want = if owned.contains(&v.id) { Boundary } else { Inside };
            if support.classify(&V::f(v.position)?, &one)? != want {
                return Ok(None);
            }
        }
        supports.push((face.id.clone(), support));
    }
    Ok(Some(supports))
}

fn query(p: Vec3) -> R<V> {
    if [p.x, p.y, p.z].iter().any(|v| !v.is_finite()) {
        return Err(BrepV2Error::InvalidParameter {
            field: "point",
            reason: "expected a finite point".into(),
        });
    }
    V::f(p)
}
fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn lift(frame: Plane, uv: [f64; 2]) -> R<V> {
    V::f(frame.origin)?
        .add(&V::f(frame.x_axis)?.scale(&E::f(uv[0])?)?)?
        .add(&V::f(frame.y_axis)?.scale(&E::f(uv[1])?)?)
}
fn uv_side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> R<Ordering> {
    let diff = |a, b| E::f(a)?.sub(&E::f(b)?);
    diff(b[0], a[0])?
        .mul(&diff(p[1], a[1])?)?
        .sub(&diff(b[1], a[1])?.mul(&diff(p[0], a[0])?)?)
        .map(|s| s.sign())
}

/// Exact orientation outside a metric band about a projected line.
pub(in crate::brep::v2) fn projected_line_side(
    a: [f64; 2], b: [f64; 2], p: [f64; 2], tolerance: f64,
) -> R<Ordering> {
    let diff = |a, b| E::f(a)?.sub(&E::f(b)?);
    let u = diff(b[0], a[0])?;
    let v = diff(b[1], a[1])?;
    let det = u.mul(&diff(p[1], a[1])?)?.sub(&v.mul(&diff(p[0], a[0])?)?)?;
    let band = E::f(tolerance)?;
    let edge_sq = u.mul(&u)?.add(&v.mul(&v)?)?;
    let band_sq = band.mul(&band)?.mul(&edge_sq)?;
    if det.mul(&det)?.sub(&band_sq)?.sign() == Greater {
        Ok(det.sign())
    } else {
        Ok(Equal)
    }
}

pub(super) fn certify_cardinal_rail_box(body: &BrepBodyV2, tolerance: f64) -> R<()> {
    cardinal_cutter_supports(body, tolerance).map(drop)
}

fn cardinal_cutter_supports(
    body: &BrepBodyV2,
    tolerance: f64,
) -> R<Vec<(FaceId, Support)>> {
    let bad = || unsupported("finite cardinal cutter must own all six full planar sides");
    if !matches!(&body.shells[..], [s] if s.kind == ShellKind::Outer)
        || body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || body.coedges.len() != 24
        || body.loops.len() != 6
    {
        return Err(bad());
    }
    validate(body, tolerance)?;
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &body.vertices {
        let p = xyz(v.position);
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    if (0..3).any(|i| lo[i] >= hi[i]) {
        return Err(bad());
    }
    let mut corners = std::collections::BTreeMap::new();
    let mut all = 0_u8;
    for v in &body.vertices {
        let p = xyz(v.position);
        let mut corner = 0_u8;
        for i in 0..3 {
            if p[i] == hi[i] {
                corner |= 1 << i;
            } else if p[i] != lo[i] {
                return Err(bad());
            }
        }
        if all & (1 << corner) != 0 {
            return Err(bad());
        }
        all |= 1 << corner;
        corners.insert(&v.id, (corner, v.position));
    }
    let mut rail_masks = std::collections::BTreeMap::new();
    let mut unique_rails = std::collections::BTreeSet::new();
    for e in &body.edges {
        let &(a, p) = corners.get(&e.start).ok_or_else(bad)?;
        let &(b, q) = corners.get(&e.end).ok_or_else(bad)?;
        if !(a ^ b).is_power_of_two()
            || e.domain != range(0., 1.)
            || e.curve != (Curve3D::Line { start: p, end: q })
        {
            return Err(bad());
        }
        let mask = (1_u8 << a) | (1_u8 << b);
        if !unique_rails.insert(mask) {
            return Err(bad());
        }
        rail_masks.insert(&e.id, mask);
    }
    let t = E::f(tolerance)?;
    let mut owned = 0_u8;
    let mut supports = Vec::with_capacity(6);
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(bad());
        };
        let ring = outer(body, f)?;
        if !f.inner_loops.is_empty() || ring.len() != 4 {
            return Err(bad());
        }
        let mut mask = 0_u8;
        let mut side_rails = std::collections::BTreeSet::new();
        for co in ring {
            // Native validation proved exact incidence and endpoint fit
            // within the existing length tolerance; with two affine rails
            // the worst discrepancy occurs at an endpoint. Never infer a
            // straight side from a curved chart or a repeated model rail.
            if !matches!(co.pcurve, PCurve2D::Line { .. }) || !side_rails.insert(&co.edge) {
                return Err(bad());
            }
            mask |= rail_masks.get(&co.edge).ok_or_else(bad)?;
        }
        // Each complete side corresponds to a constant bit of the eight
        // corners. Its four connected, single-axis rails enclose the whole
        // face, not a smaller rectangle or a diagonal triangular window.
        let (axis, upper) = (0..3)
            .flat_map(|i| [(i, false), (i, true)])
            .find(|&(i, high)| {
                let side = (0..8).fold(0_u8, |m, j| {
                    if (j & (1 << i) != 0) == high { m | (1 << j) } else { m }
                });
                side == mask
            })
            .ok_or_else(bad)?;
        let bit = 1 << (2 * axis + usize::from(upper));
        let coordinate = if upper { hi[axis] } else { lo[axis] };
        if owned & bit != 0
            || xyz(frame.origin)[axis] != coordinate
            || xyz(frame.x_axis)[axis] != 0.
            || xyz(frame.y_axis)[axis] != 0.
        {
            return Err(bad());
        }
        let support = Support::plane(frame, f.orientation, &t)?;
        // A consistently oriented body support faces away from the
        // opposing corner. Compare exact sign; do not normalize axes.
        let Support::Plane { origin, outward, .. } = &support else {
            return Err(bad());
        };
        let opposite = body.vertices.iter().find(|v| xyz(v.position)[axis] != coordinate).ok_or_else(bad)?;
        if V::f(opposite.position)?.sub(origin)?.dot(outward)?.sign() != Less {
            return Err(bad());
        }
        owned |= bit;
        supports.push((f.id.clone(), support));
    }
    Ok(supports)
}

fn convex(body: &BrepBodyV2, tolerance: &E) -> R<Vec<(FaceId, Support)>> {
    let error = || {
        unsupported("planar shell must tile its strict convex hull with exact authored line/chart coincidence")
    };
    if body.faces.len() < 4 || body.vertices.len() < 4 {
        return Err(error());
    }
    let mut supports = Vec::new();
    for face in &body.faces {
        let Surface3D::Plane { frame } = face.surface else {
            return Err(error());
        };
        let ring = outer(body, face)?;
        if ring.len() < 3 || ring.len() > body.vertices.len() {
            return Err(error());
        }
        let mut corners = Vec::with_capacity(ring.len());
        let mut ids = Vec::with_capacity(ring.len());
        let mut next = Vec::with_capacity(ring.len());
        for co in ring {
            let edge = body
                .edges
                .iter()
                .find(|e| e.id == co.edge)
                .ok_or_else(error)?;
            let Curve3D::Line { start: a, end: b } = edge.curve else {
                return Err(error());
            };
            let PCurve2D::Line { start, end, .. } = co.pcurve else {
                return Err(error());
            };
            let (i, j) = if co.orientation == Forward {
                (&edge.start, &edge.end)
            } else {
                (&edge.end, &edge.start)
            };
            let p = body
                .vertices
                .iter()
                .find(|v| &v.id == i)
                .ok_or_else(error)?
                .position;
            let q = body
                .vertices
                .iter()
                .find(|v| &v.id == j)
                .ok_or_else(error)?
                .position;
            let (a, b) = if co.orientation == Forward {
                (a, b)
            } else {
                (b, a)
            };
            if edge.domain != range(0., 1.)
                || a != p
                || b != q
                || i == j
                || ids.contains(&i)
                || !lift(frame, start)?.sub(&V::f(p)?)?.zero()
                || !lift(frame, end)?.sub(&V::f(q)?)?.zero()
            {
                return Err(error());
            }
            for [u, v] in [start, end] {
                if !(face.domain.u.min <= u
                    && u <= face.domain.u.max
                    && face.domain.v.min <= v
                    && v <= face.domain.v.max)
                {
                    return Err(error());
                }
            }
            ids.push(i);
            next.push((j, end));
            corners.push(start);
        }
        let sense = if face.orientation == Forward {
            Greater
        } else {
            Less
        };
        for i in 0..ids.len() {
            let j = (i + 1) % ids.len();
            if next[i] != (ids[j], corners[j]) {
                return Err(error());
            }
            for (k, &corner) in corners.iter().enumerate() {
                if k != i && k != j && uv_side(corners[i], corners[j], corner)? != sense {
                    return Err(error());
                }
            }
        }
        let support = Support::plane(frame, face.orientation, tolerance)?;
        let Support::Plane {
            origin, outward, ..
        } = &support
        else {
            return Err(error());
        };
        let mut other = false;
        for v in &body.vertices {
            let side = V::f(v.position)?.sub(origin)?.dot(outward)?.sign();
            if ids.contains(&&v.id) {
                if side != Equal {
                    return Err(error());
                }
            } else {
                if side != Less {
                    return Err(error());
                }
                other = true;
            }
        }
        if !other {
            return Err(error());
        }
        supports.push((face.id.clone(), support));
    }
    // Each recorded face is a whole hull facet: all and only its vertices
    // are coplanar, a strict simple convex boundary orders them, and every
    // edge has an oppositely directed twin. Thus no hull facet can be missing.
    Ok(supports)
}

fn outer<'a>(body: &'a BrepBodyV2, face: &Face) -> R<Vec<&'a super::super::Coedge>> {
    let error = || unsupported("expected one authored outer trim without holes");
    if !face.inner_loops.is_empty() {
        return Err(error());
    }
    let id = face.outer_loop.as_ref().ok_or_else(error)?;
    let ring = body.loops.iter().find(|r| &r.id == id).ok_or_else(error)?;
    ring.coedges
        .iter()
        .map(|id| body.coedges.iter().find(|c| &c.id == id).ok_or_else(error))
        .collect()
}

fn cylinder_solid(body: &BrepBodyV2, tolerance: &E, t: f64) -> R<Vec<(FaceId, Support)>> {
    let error = || {
        unsupported("cylinder requires exact full seam, two owned circular caps, and a right orthonormal local frame")
    };
    let wall = body
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(error)?;
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        return Err(error());
    };
    if wall.orientation != Forward
        || wall.domain.u != range(0., TAU)
        || body.vertices.len() != 2
        || body.edges.len() != 3
        || body.coedges.len() != 6
    {
        return Err(error());
    }
    let x = V::f(frame.x_axis)?;
    let y = V::f(frame.y_axis)?;
    let z = V::f(frame.normal)?;
    let o = V::f(frame.origin)?;
    let one = E::f(1.)?;
    let r = E::f(radius)?;
    for v in [&x, &y, &z] {
        if v.dot(v)?.sub(&one)?.sign() != Equal {
            return Err(error());
        }
    }
    if !x.cross(&y)?.sub(&z)?.zero() || r.sign() != Greater {
        return Err(error());
    }
    let (lo, hi) = (wall.domain.v.min, wall.domain.v.max);
    if E::f(hi)?.sub(&E::f(lo)?)?.sub(&E::f(t)?)?.sign() != Greater {
        return Err(error());
    }
    let c0 = o.add(&z.scale(&E::f(lo)?)?)?;
    let c1 = o.add(&z.scale(&E::f(hi)?)?)?;
    let p0 = c0.add(&x.scale(&r)?)?;
    let p1 = c1.add(&x.scale(&r)?)?;
    let mut wall_ring = outer(body, wall)?;
    if wall_ring.len() != 4 {
        return Err(error());
    }
    let uv = [[0., lo], [TAU, lo], [TAU, hi], [0., hi]];
    let rail_at = wall_ring.iter().position(|c| matches!(c.pcurve, PCurve2D::Line { start, end, .. } if start == uv[0] && end == uv[1])).ok_or_else(error)?;
    wall_ring.rotate_left(rail_at);
    for (i, c) in wall_ring.iter().enumerate() {
        if !matches!(c.pcurve, PCurve2D::Line { start, end, .. } if start == uv[i] && end == uv[(i+1)%4])
            || c.orientation != if i < 2 { Forward } else { Reversed }
        {
            return Err(error());
        }
    }
    if wall_ring[1].edge != wall_ring[3].edge
        || wall_ring[1].twin.as_ref() != Some(&wall_ring[3].id)
        || wall_ring[0].edge == wall_ring[2].edge
    {
        return Err(error());
    }
    let seam = body
        .edges
        .iter()
        .find(|e| e.id == wall_ring[1].edge)
        .ok_or_else(error)?;
    let Curve3D::Line { start, end } = seam.curve else {
        return Err(error());
    };
    let a = body
        .vertices
        .iter()
        .find(|v| v.id == seam.start)
        .ok_or_else(error)?;
    let b = body
        .vertices
        .iter()
        .find(|v| v.id == seam.end)
        .ok_or_else(error)?;
    if !(0. <= seam.domain.min && seam.domain.min < seam.domain.max && seam.domain.max <= 1.)
        || a.id == b.id
    {
        return Err(error());
    }
    // Keep the original affine master, even when its utilized interval is
    // cropped. Prove both exact endpoints with no rounded interpolation.
    // The two authored UV seams have increasing/decreasing axial V and
    // opposite coedge senses; affine maps agreeing at their endpoints
    // coincide over the whole interval after normalizing progression.
    let master_start = V::f(start)?;
    let delta = V::f(end)?.sub(&master_start)?;
    let from_master = |t| master_start.add(&delta.scale(&E::f(t)?)?);
    for (t, anchor, expected) in [
        (seam.domain.min, a.position, p0),
        (seam.domain.max, b.position, p1),
    ] {
        let anchor = V::f(anchor)?;
        if !from_master(t)?.sub(&anchor)?.zero() || !expected.sub(&anchor)?.zero() {
            return Err(error());
        }
    }
    let mut supports = Vec::with_capacity(3);
    for (wall_use, center, anchor, cap_sense) in [
        (wall_ring[0], c0, &a.id, Reversed),
        (wall_ring[2], c1, &b.id, Forward),
    ] {
        let rail = body
            .edges
            .iter()
            .find(|e| e.id == wall_use.edge)
            .ok_or_else(error)?;
        let Curve3D::Circle {
            frame: rail_frame,
            radius: rail_radius,
        } = rail.curve
        else {
            return Err(error());
        };
        if &rail.start != anchor
            || &rail.end != anchor
            || rail.domain != range(0., TAU)
            || rail_radius != radius
            || rail_frame.x_axis != frame.x_axis
            || rail_frame.y_axis != frame.y_axis
            || rail_frame.normal != frame.normal
            || !center.sub(&V::f(rail_frame.origin)?)?.zero()
        {
            return Err(error());
        }
        let mut cap = None;
        for face in body.faces.iter().filter(|f| f.id != wall.id) {
            if let [co] = outer(body, face)?.as_slice() {
                if wall_use.twin.as_ref() != Some(&co.id) {
                    continue;
                }
                let Surface3D::Plane { frame: cap_frame } = face.surface else {
                    return Err(error());
                };
                if co.edge != rail.id
                    || co.orientation != cap_sense
                    || face.orientation != cap_sense
                    || cap_frame != rail_frame
                    || face.domain.u != range(-radius, radius)
                    || face.domain.v != range(-radius, radius)
                    || co.pcurve
                        != (PCurve2D::Arc {
                            center: [0., 0.],
                            radius,
                            angles: range(0., TAU),
                            reversed: cap_sense == Reversed,
                        })
                {
                    return Err(error());
                }
                cap = Some((
                    face.id.clone(),
                    Support::plane(cap_frame, cap_sense, tolerance)?,
                ));
            }
        }
        supports.push(cap.ok_or_else(error)?);
    }
    let [lower, upper] = supports.as_slice() else {
        return Err(error());
    };
    let caps = [lower.0.clone(), upper.0.clone()];
    supports.insert(
        0,
        (
            wall.id.clone(),
            Support::Cylinder {
                origin: o,
                axis: z,
                radius: r,
                tolerance: tolerance.clone(),
                limits: CylinderLimits {
                    axial: range(lo, hi),
                    caps,
                },
            },
        ),
    );
    Ok(supports)
}

#[cfg(test)]
#[path = "classify_tests.rs"]
mod tests;
