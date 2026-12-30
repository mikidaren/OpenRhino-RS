//! Orthographic analytic projection of persistent v2 model edges.
//!
//! This stage keeps the exact master parameter and a depth coordinate. It
//! does not classify visibility, infer silhouettes, sew, or tessellate.
use super::{
    validate, BodyId, BrepBodyV2, BrepV2Error, Curve3D, EdgeId, PCurve2D, ParameterRange,
    RigidPlacement, Surface3D, VertexId,
};
use tomo_geom::{Plane, Vec3};

type Result<T> = std::result::Result<T, BrepV2Error>;
const OP: &str = "exact edge projection";
const MAX_EDGES: usize = 16_384;
const MAX_FACES: usize = 4096;
const MAX_TOPOLOGY_ROWS: usize = 98_304;
const MAX_SPLINE_VALUES: usize = 262_144;
const MAX_OUTPUT_ID_BYTES: usize = 4 * 1024 * 1024;

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry { operation: OP, reason: reason.into() }
}
fn invalid(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field, reason: reason.into() }
}

/// The drawing chart is right-handed: larger depth is nearer the viewer.
/// For a non-unit chart, the row lengths define its paper metric, not its
/// algebraic coefficients.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProjectionView {
    Front,
    Top,
    Right,
    /// From +Y, keeping world +Z up.
    Back,
    /// From -Z, keeping world +X to screen right.
    Bottom,
    /// From -X, keeping world +Z up.
    Left,
    Isometric,
    Custom { origin: Vec3, right: Vec3, up: Vec3, toward_viewer: Vec3 },
}

/// An orthogonal chart certified over its supplied f64 inputs, not a
/// tolerance-normalized frame. Usable on exact SI model coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionFrame {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    toward_viewer: Vec3,
    length_squared: [f64; 3],
}

/// Model projection point: [drawing u, drawing v, toward-viewer depth].
/// Convert to physical paper-coordinate metres by dividing each exact chart
/// coordinate by the corresponding row norm, at the presentation boundary.
pub type ProjectedPoint = [f64; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedControl {
    pub position: ProjectedPoint,
    pub weight: f64,
}

/// Exact affine image of a model support. A line retains its original
/// [0,1] parameter; a conic evaluates as C+A cos(t)+B sin(t) at the
/// original unwrapped t in radians. In particular A/B need not be principal
/// axes and must not be orthogonalized or rescaled here. All three curves
/// retain signed depth. A projection may be rank-deficient in the paper
/// coordinates, such as a vertical edge projected straight down.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectedCurve {
    Line { start: ProjectedPoint, end: ProjectedPoint },
    Conic { center: ProjectedPoint, cosine: ProjectedPoint, sine: ProjectedPoint },
    Nurbs { degree: usize, knots: Vec<f64>, controls: Vec<ProjectedControl> },
}

/// One persistent edge in its native orientation, irrespective of the number
/// of coedges using it. No hidden/visible decision is implied.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedEdge {
    pub body: BodyId,
    pub edge: EdgeId,
    pub start: VertexId,
    pub end: VertexId,
    pub domain: ParameterRange,
    pub curve: ProjectedCurve,
}

// Bounded, canonical dyadic arithmetic. No tolerances or discarding of
// significant bits. Internal terms need not be individually representable
// as f64; only an admitted final coefficient must fit f64 exactly.
#[derive(Clone, Copy)]
pub(super) struct Dyadic {
    pub(super) significand: i128,
    exponent: i32,
}
impl Dyadic {
    pub(super) const ZERO: Self = Self { significand: 0, exponent: 0 };

    pub(super) fn exponent(self) -> i32 { self.exponent }

    fn new(significand: i128, exponent: i32) -> Self {
        if significand == 0 {
            return Self::ZERO;
        }
        let tz = significand.trailing_zeros();
        Self { significand: significand >> tz, exponent: exponent + tz as i32 }
    }

    pub(super) fn from_f64(value: f64) -> Result<Self> {
        if !value.is_finite() {
            return Err(invalid("projection_coordinates", "nonfinite view or model coefficient"));
        }
        let word = value.to_bits();
        let biased = ((word >> 52) & 0x7ff) as i32;
        let hidden = if biased == 0 { 0 } else { 1 << 52 };
        let significand = ((word & ((1 << 52) - 1)) | hidden) as i128;
        Ok(Self::new(
            if word >> 63 == 0 { significand } else { -significand },
            if biased == 0 { -1074 } else { biased - 1023 - 52 },
        ))
    }

    fn negate(self) -> Result<Self> {
        Ok(Self {
            significand: self.significand.checked_neg().ok_or_else(arithmetic_limit)?,
            exponent: self.exponent,
        })
    }

    pub(super) fn add(self, rhs: Self) -> Result<Self> {
        if self.significand == 0 {
            return Ok(rhs);
        }
        if rhs.significand == 0 {
            return Ok(self);
        }
        let e = self.exponent.min(rhs.exponent);
        let scale = |a: Self| -> Result<i128> {
            let step = (a.exponent - e) as u32;
            let factor = 1_i128.checked_shl(step).filter(|&v| v > 0).ok_or_else(arithmetic_limit)?;
            a.significand.checked_mul(factor).ok_or_else(arithmetic_limit)
        };
        let s = scale(self)?.checked_add(scale(rhs)?).ok_or_else(arithmetic_limit)?;
        Ok(Self::new(s, e))
    }

    pub(super) fn sub(self, rhs: Self) -> Result<Self> {
        self.add(rhs.negate()?)
    }

    pub(super) fn mul(self, rhs: Self) -> Result<Self> {
        Ok(Self::new(
            self.significand.checked_mul(rhs.significand).ok_or_else(arithmetic_limit)?,
            self.exponent + rhs.exponent,
        ))
    }

    pub(super) fn div_exact(self,rhs:Self)->Result<Self>{
        if rhs.significand==0{return Err(arithmetic_limit())}
        if self.significand==0{return Ok(Self::ZERO)}
        if self.significand.checked_rem(rhs.significand)!=Some(0){return Err(unsupported("non-dyadic exact ratio"))}
        Ok(Self::new(self.significand.checked_div(rhs.significand).ok_or_else(arithmetic_limit)?,self.exponent.checked_sub(rhs.exponent).ok_or_else(arithmetic_limit)?))
    }
    pub(super) fn sqrt_exact(self)->Result<Self>{
        if self.significand==0{return Ok(Self::ZERO)}
        if self.significand<0||self.exponent%2!=0{return Err(unsupported("non-dyadic exact radical"))}
        let v=self.significand as u128;let q=v.isqrt();
        if q*q!=v{return Err(unsupported("non-dyadic exact radical"))}
        Ok(Self::new(q as i128,self.exponent/2))
    }

    pub(super) fn to_f64(self) -> Result<f64> {
        let sig = self.significand.unsigned_abs();
        if sig == 0 {
            return Ok(0.);
        }
        let nbits = u128::BITS - sig.leading_zeros();
        let high = self.exponent + nbits as i32 - 1;
        if nbits > 53 || self.exponent < -1074 || high > 1023 {
            return Err(unsupported("projected coefficient is not exactly representable as f64"));
        }
        let sign = if self.significand < 0 { 1_u64 << 63 } else { 0 };
        let exponent_and_fraction = if high >= -1022 {
            (((high + 1023) as u64) << 52) | (((sig as u64) << (53 - nbits)) & ((1_u64 << 52) - 1))
        } else {
            (sig as u64) << ((self.exponent + 1074) as u32)
        };
        Ok(f64::from_bits(sign | exponent_and_fraction))
    }
}

fn arithmetic_limit() -> BrepV2Error {
    unsupported("view or model exceeds the bounded exact dyadic arithmetic profile")
}

type DVec = [Dyadic; 3];
fn dyadic(v: Vec3) -> Result<DVec> {
    Ok([Dyadic::from_f64(v.x)?, Dyadic::from_f64(v.y)?, Dyadic::from_f64(v.z)?])
}
fn dot(a: DVec, b: DVec) -> Result<Dyadic> {
    a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)
}
fn cross(a: DVec, b: DVec) -> Result<DVec> {
    Ok([
        a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
        a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,
        a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?,
    ])
}
fn difference(a: DVec, b: DVec) -> Result<DVec> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?, a[2].sub(b[2])?])
}
fn scaled(v: DVec, scale: Dyadic) -> Result<DVec> {
    Ok([v[0].mul(scale)?, v[1].mul(scale)?, v[2].mul(scale)?])
}
fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

impl ProjectionFrame {
    pub fn new(view: ProjectionView) -> Result<Self> {
        let x = Vec3::new(1., 0., 0.);
        let y = Vec3::new(0., 1., 0.);
        let z = Vec3::new(0., 0., 1.);
        let zero = Vec3::new(0., 0., 0.);
        let (origin, right, up, toward_viewer) = match view {
            ProjectionView::Front => (zero, x, z, -y),
            ProjectionView::Top => (zero, x, y, z),
            ProjectionView::Right => (zero, y, z, x),
            ProjectionView::Back => (zero, -x, z, y),
            ProjectionView::Bottom => (zero, x, -y, -z),
            ProjectionView::Left => (zero, -y, z, -x),
            ProjectionView::Isometric => (
                zero, Vec3::new(-1., 1., 0.), Vec3::new(-1., -1., 2.), Vec3::new(1., 1., 1.),
            ),
            ProjectionView::Custom { origin, right, up, toward_viewer } => {
                (origin, right, up, toward_viewer)
            }
        };
        if ![origin, right, up, toward_viewer].into_iter().all(finite) {
            return Err(invalid("projection_frame", "nonfinite origin or basis row"));
        }
        let [r, u, d] = [dyadic(right)?, dyadic(up)?, dyadic(toward_viewer)?];
        if dot(r, u)?.significand != 0
            || dot(r, d)?.significand != 0
            || dot(u, d)?.significand != 0
            || dot(cross(r, u)?, d)?.significand <= 0
        {
            return Err(invalid("projection_frame", "basis is not nonzero, orthogonal and right-handed"));
        }
        let length_squared =
            [dot(r, r)?.to_f64()?, dot(u, u)?.to_f64()?, dot(d, d)?.to_f64()?];
        Ok(Self { origin, right, up, toward_viewer, length_squared })
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }
    pub fn right(&self) -> Vec3 {
        self.right
    }
    pub fn up(&self) -> Vec3 {
        self.up
    }
    pub fn toward_viewer(&self) -> Vec3 {
        self.toward_viewer
    }
    pub fn axis_length_squared(&self) -> [f64; 3] {
        self.length_squared
    }

    fn rows(&self) -> Result<[DVec; 3]> {
        Ok([dyadic(self.right)?, dyadic(self.up)?, dyadic(self.toward_viewer)?])
    }

    /// Project a world point with no implicit placement or normalization.
    pub fn project_point(&self, world: Vec3) -> Result<ProjectedPoint> {
        let p = difference(dyadic(world)?, dyadic(self.origin)?)?;
        let [r, u, d] = self.rows()?;
        Ok([dot(r, p)?.to_f64()?, dot(u, p)?.to_f64()?, dot(d, p)?.to_f64()?])
    }

    /// Apply the body placement and drawing chart as one exact affine map.
    /// The intermediate world point is not rounded through a Vec3.
    pub fn project_local_point(
        &self,
        placement: &RigidPlacement,
        local: Vec3,
    ) -> Result<ProjectedPoint> {
        ExactMap::new(self, placement)?.point(local)
    }
}

struct ExactMap {
    rows: [DVec; 3],
    offset: DVec,
}

impl ExactMap {
    fn new(view: &ProjectionFrame, placement: &RigidPlacement) -> Result<Self> {
        let Plane { origin, x_axis, y_axis, normal } = placement.frame();
        let delta = difference(dyadic(origin)?, dyadic(view.origin)?)?;
        let [a, b, c] = [dyadic(x_axis)?, dyadic(y_axis)?, dyadic(normal)?];
        let [r, u, d] = view.rows()?;
        let compose = |row| -> Result<DVec> { Ok([dot(row, a)?, dot(row, b)?, dot(row, c)?]) };
        Ok(Self {
            rows: [compose(r)?, compose(u)?, compose(d)?],
            offset: [dot(r, delta)?, dot(u, delta)?, dot(d, delta)?],
        })
    }

    fn coeff(&self, p: DVec, offset: DVec) -> Result<ProjectedPoint> {
        Ok([
            dot(self.rows[0], p)?.add(offset[0])?.to_f64()?,
            dot(self.rows[1], p)?.add(offset[1])?.to_f64()?,
            dot(self.rows[2], p)?.add(offset[2])?.to_f64()?,
        ])
    }

    fn point(&self, p: Vec3) -> Result<ProjectedPoint> {
        self.coeff(dyadic(p)?, self.offset)
    }

    fn conic(&self, plane: Plane, rx: f64, ry: f64) -> Result<ProjectedCurve> {
        RigidPlacement::try_from(plane)?;
        if !rx.is_finite() || !ry.is_finite() || rx <= 0. || ry <= 0. {
            return Err(invalid("projection_curve", "nonpositive or nonfinite conic axes"));
        }
        let direction = |v, radius| {
            self.coeff(scaled(dyadic(v)?, Dyadic::from_f64(radius)?)?, [Dyadic::ZERO; 3])
        };
        Ok(ProjectedCurve::Conic {
            center: self.point(plane.origin)?,
            cosine: direction(plane.x_axis, rx)?,
            sine: direction(plane.y_axis, ry)?,
        })
    }

    fn curve(&self, curve: &Curve3D) -> Result<ProjectedCurve> {
        Ok(match curve {
            Curve3D::Line { start, end } => {
                if start == end {
                    return Err(invalid("projection_curve", "model line has coincident endpoints"));
                }
                ProjectedCurve::Line { start: self.point(*start)?, end: self.point(*end)? }
            }
            Curve3D::Arc { frame, radius, angles } => {
                if !angles.min.is_finite()
                    || !angles.max.is_finite()
                    || angles.min >= angles.max
                    || !(angles.max - angles.min).is_finite()
                {
                    return Err(invalid("projection_curve", "arc domain is not finite and increasing"));
                }
                self.conic(*frame, *radius, *radius)?
            }
            Curve3D::Circle { frame, radius } => self.conic(*frame, *radius, *radius)?,
            Curve3D::Ellipse { frame, radius_x, radius_y } => self.conic(*frame, *radius_x, *radius_y)?,
            Curve3D::NurbsCurve { curve } => {
                if curve.control_points.len().saturating_add(curve.knots.len()) > MAX_SPLINE_VALUES {
                    return Err(unsupported("spline exceeds projected coefficient budget"));
                }
                curve.validate()?;
                let mut controls = Vec::new();
                controls.try_reserve_exact(curve.control_points.len())
                    .map_err(|_| unsupported("cannot allocate projected spline controls"))?;
                for cp in &curve.control_points {
                    controls.push(ProjectedControl { position: self.point(cp.pos)?, weight: cp.weight });
                }
                let mut knots = Vec::new();
                knots.try_reserve_exact(curve.knots.len())
                    .map_err(|_| unsupported("cannot allocate projected spline knots"))?;
                knots.extend_from_slice(&curve.knots);
                ProjectedCurve::Nurbs { degree: curve.degree, knots, controls }
            }
        })
    }
}

/// Project a single master curve under the same exact affine rules used by
/// the edge projection. Its trim (if any) remains the caller's information.
pub fn project_curve_exact(
    curve: &Curve3D,
    placement: &RigidPlacement,
    frame: &ProjectionFrame,
) -> Result<ProjectedCurve> {
    ExactMap::new(frame, placement)?.curve(curve)
}

fn curve_values(curve: &Curve3D) -> usize {
    match curve {
        Curve3D::NurbsCurve { curve } => curve.knots.len().saturating_add(curve.control_points.len()),
        _ => 0,
    }
}

fn check_body_budget(body: &BrepBodyV2) -> Result<()> {
    let topology = [
        body.shells.len(), body.faces.len(), body.loops.len(), body.coedges.len(),
        body.edges.len(), body.vertices.len(),
    ].into_iter().fold(0usize, usize::saturating_add);
    let topology = body.shells.iter().map(|s| s.faces.len())
        .chain(body.loops.iter().map(|l| l.coedges.len()))
        .chain(body.faces.iter().map(|f| f.inner_loops.len()))
        .fold(topology, usize::saturating_add);
    if body.edges.len() > MAX_EDGES || body.faces.len() > MAX_FACES || topology > MAX_TOPOLOGY_ROWS {
        return Err(unsupported("body exceeds exact projection topology row budget"));
    }
    let mut spline_values = 0usize;
    let mut record_spline = |n: usize| -> Result<()> {
        spline_values = spline_values.saturating_add(n);
        if spline_values > MAX_SPLINE_VALUES {
            return Err(unsupported("body exceeds aggregate projection spline budget"));
        }
        Ok(())
    };
    let mut id_bytes = body.id.0.len().saturating_mul(body.edges.len());
    for e in &body.edges {
        for text in [&e.id.0, &e.start.0, &e.end.0] {
            id_bytes = id_bytes.saturating_add(text.len());
        }
        if id_bytes > MAX_OUTPUT_ID_BYTES {
            return Err(unsupported("body exceeds projected persistent ID byte budget"));
        }
        record_spline(curve_values(&e.curve))?;
    }
    for h in &body.coedges {
        if let PCurve2D::NurbsCurve { knots, control_points, .. } = &h.pcurve {
            record_spline(knots.len().saturating_add(control_points.len()))?;
        }
    }
    for f in &body.faces {
        let count = match &f.surface {
            Surface3D::NurbsSurface { surface } => surface.control_points.len()
                .saturating_add(surface.knots_u.len()).saturating_add(surface.knots_v.len()),
            Surface3D::ExtrudedSurface { profile, .. } | Surface3D::RevolvedSurface { profile, .. } => {
                curve_values(profile)
            }
            _ => 0,
        };
        record_spline(count)?;
    }
    Ok(())
}

/// Return a stable edge-ID ordered snapshot of exact master curves in the
/// drawing chart. If any source topology or coefficient fails admission,
/// return a typed error, never a partial drawing or a mesh substitute.
pub fn project_body_edges_exact(
    body: &BrepBodyV2,
    frame: &ProjectionFrame,
    tolerance: f64,
) -> Result<Vec<ProjectedEdge>> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(invalid("projection_tolerance", "tolerance must be finite and positive"));
    }
    check_body_budget(body)?;
    validate::validate(body, tolerance)?;
    if super::section_sweep::factored(body) {
        return Err(unsupported("factored SectionSweep rails cannot be stored in the Cartesian projected-curve format"));
    }
    let map = ExactMap::new(frame, &body.placement)?;

    let mut edges = Vec::new();
    edges.try_reserve_exact(body.edges.len())
        .map_err(|_| unsupported("cannot allocate projection edge index"))?;
    edges.extend(body.edges.iter());
    edges.sort_unstable_by(|a, b| a.id.cmp(&b.id));

    let mut result = Vec::new();
    result.try_reserve_exact(edges.len())
        .map_err(|_| unsupported("cannot allocate projected edges"))?;
    for e in edges {
        result.push(ProjectedEdge {
            body: body.id.clone(), edge: e.id.clone(), start: e.start.clone(), end: e.end.clone(),
            domain: e.domain, curve: map.curve(&e.curve)?,
        });
    }
    Ok(result)
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;

#[path = "projection_shadow.rs"]
mod shadow;
pub use shadow::{directional_shadow_on_horizontal_plane, DirectionalShadowFootprint, ShadowVertex};
