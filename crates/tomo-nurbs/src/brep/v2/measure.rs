//! Analytic mass properties for certified planar shells, primitives and translated sections.
//! No display buffers participate in integration or bounds.
use super::*;

mod bezier_prism_mass;
#[cfg(test)]
#[path = "measure/bezier_prism_mass_tests.rs"]
mod bezier_prism_mass_tests;
mod planar_sweep;
pub(super) use self::planar_sweep::{uv_rings, trims, planar_tensor};
use self::planar_sweep::{axial, certify_tight_linear_uv, planar, planar_shell_properties, swept, tensor_shell, planar_integrals};
#[cfg(test)]
use self::planar_sweep::skew_arc_area;
mod moments;
pub use self::moments::{volume_centroid};
pub(super) use self::moments::{full_tensor_face};
mod bounds;
pub use self::bounds::{spline_bounds};
use self::bounds::bezier_spans;
#[cfg(test)]
use self::bounds::{affine_vertex_outside_hole, closed_survey_roof, translated_extremum, spline_bounds_in_frame};
mod area_integrals;
use self::area_integrals::{bezier_product_weight, jacobian_hull, jacobian_area, planar_area_interval, bounded_roof_area, bounded_rational_canopy_area, ruled_strip_panel_area, integrate_rational_hull, rational_loft_area};
mod area;
pub use self::area::{affine_sheet_bounds, spline_area_bounds};
mod quarter_sector;
use self::quarter_sector::{right_quarter_sector};
mod variable_fillet_mass;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{BoundingBox, Plane, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    pub area: f64,
    pub volume: f64,
    /// Coordinates after the rigid body placement.
    pub centroid: Vec3,
    pub bounds: BoundingBox,
}

pub(super) enum Natural {
    Sphere(f64),
    Torus(f64, f64),
}
pub(super) fn unsupported(op: &'static str, msg: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: msg.to_owned(),
    }
}
pub(super) fn natural<'a>(
    b: &'a BrepBodyV2,
    op: &'static str,
) -> Result<(&'a Face, Plane, Natural), BrepV2Error> {
    let ([shell], [f]) = (&b.shells[..], &b.faces[..]) else {
        return Err(unsupported(
            op,
            "expected one complete natural face in one shell",
        ));
    };
    if shell.kind != ShellKind::Outer
        || shell.faces.as_slice() != std::slice::from_ref(&f.id)
        || f.outer_loop.is_some()
        || !f.inner_loops.is_empty()
        || f.orientation != Orientation::Forward
        || !b.vertices.is_empty()
        || !b.loops.is_empty()
        || !b.edges.is_empty()
        || !b.coedges.is_empty()
    {
        return Err(unsupported(
            op,
            "only boundaryless outward-facing surfaces without orphan topology are supported",
        ));
    }
    let u = f.domain.u;
    let v = f.domain.v;
    // Refuse ambiguous or partial domains rather than filling the missing part.
    if u.min != 0.0 || u.max != TAU {
        return Err(unsupported(op, "expected full periodic u domain"));
    }
    let (frame, geom) = match f.surface {
        Surface3D::Sphere { frame, radius }
            if radius.is_finite() && radius > 0.0 && v.min == -FRAC_PI_2 && v.max == FRAC_PI_2 =>
        {
            (frame, Natural::Sphere(radius))
        }
        Surface3D::Torus {
            frame,
            major_radius: r,
            minor_radius: s,
        } if r.is_finite() && s.is_finite() && r > s && s > 0. && v.min == 0. && v.max == TAU => {
            (frame, Natural::Torus(r, s))
        }
        _ => {
            return Err(unsupported(
                op,
                "expected full nondegenerate sphere or ring torus",
            ))
        }
    };
    RigidPlacement::try_from(frame)?;
    Ok((f, frame, geom))
}

// An analytic skin cannot get a positive solid volume through one of the
// legacy tagged mass routes. Its explicit sheet-area query is separate.
pub(super) fn has_open_analytic_skin(b: &BrepBodyV2) -> bool {
    b.shells.iter().filter(|s| s.kind == ShellKind::Open).any(|s| {
        b.faces.iter().any(|f| {
            matches!(f.surface, Surface3D::Sphere { .. } | Surface3D::Cylinder { .. })
                && s.faces.contains(&f.id)
        })
    })
}

pub fn measure(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
    measure_with_tolerance(b, 1e-9)
}
/// Geometry-fit tolerance for checking persisted trims is separate from display tolerance.
pub fn measure_with_tolerance(b: &BrepBodyV2, t: f64) -> Result<MassProperties, BrepV2Error> {
    if has_open_analytic_skin(b) {
        return Err(unsupported("measure", "solid moments require a closed analytic support"));
    }
    if super::native_subd::candidate(b) { return super::native_subd::measure(b); }
    if super::extra_primitives::candidate(b) {
        return super::extra_primitives::mass_properties(b);
    }
    if super::extra_surface_ops::candidate(b) {
        return super::extra_surface_ops::mass_properties(b);
    }
    place_properties(b, relative_properties(b, t)?)
}
fn place_properties(b: &BrepBodyV2, mut m: MassProperties) -> Result<MassProperties, BrepV2Error> {
    let e = m.bounds.max - m.bounds.min;
    let budget = e.x.min(e.y).min(e.z).mul_add(1e-6, 0.).min(1e-6);
    let o = b.placement.frame().origin;
    m.centroid = placed(o, m.centroid, budget)?;
    m.bounds = BoundingBox::new(
        placed(o, m.bounds.min, budget)?,
        placed(o, m.bounds.max, budget)?,
    );
    Ok(m)
}
pub(super) fn placed(o: Vec3, v: Vec3, budget: f64) -> Result<Vec3, BrepV2Error> {
    let add = |a: f64, v: f64| -> Result<f64, BrepV2Error> {
        let z = a + v;
        // FastTwoSum, larger term first: compare the actual rounding error,
        // not an arbitrary cut-off on the project's distance from origin.
        let lost = if a.abs() >= v.abs() {
            (z - a) - v
        } else {
            (z - v) - a
        };
        if !z.is_finite() || !lost.is_finite() || lost.abs() > budget {
            return Err(crate::brep::placement::PlacementError::PrecisionLoss.into());
        }
        Ok(z)
    };
    Ok(Vec3::new(add(o.x, v.x)?, add(o.y, v.y)?, add(o.z, v.z)?))
}
// First rotate into world axes near the local origin. Apply placement translation
// only once to the finished properties, where lost digits can be certified.
fn relative_properties(b: &BrepBodyV2, t: f64) -> Result<MassProperties, BrepV2Error> {
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "must be positive and finite".into(),
        });
    }
    if let Some(Ok(proof)) = super::fillet::variable_fillet::closed_section_proof(b, t) {
        return variable_fillet_mass::properties(b, &proof, t);
    }
    if let Some(Ok(proof)) = super::fillet::oblique_edge_roll::proof(b, t) {
        return proof.relative_mass(b, t);
    }
    super::validate::validate(b, t)?;
    if super::hemisphere_shell::candidate(b) {
        return super::hemisphere_shell::properties(b, t);
    }
    if super::revolved_sector_solid::candidate(b) {
        return super::revolved_sector_solid::properties(b, t);
    }
    if let Some(proof) = super::validate::translated_collar_proof(b, t) {
        let a = relative_properties(&proof.stock, t)?;
        let b = relative_properties(&proof.collar, t)?;
        let volume = a.volume + b.volume;
        let centroid = a.centroid + (b.centroid - a.centroid) * (b.volume / volume);
        return checked(
            a.area + b.area - 2. * proof.shared_area,
            volume,
            centroid,
            Vec3::new(a.bounds.min.x.min(b.bounds.min.x), a.bounds.min.y.min(b.bounds.min.y), a.bounds.min.z.min(b.bounds.min.z)),
            Vec3::new(a.bounds.max.x.max(b.bounds.max.x), a.bounds.max.y.max(b.bounds.max.y), a.bounds.max.z.max(b.bounds.max.z)),
        );
    }
    if super::oblique_collar::candidate(b) {
        if let Ok(proof) = super::oblique_collar::certify(b,t) {
            return super::oblique_collar::relative_mass(b,proof);
        }
    }
    if super::boolean::oblique_cylinder::candidate(b) {
        if let Ok(proof) = super::boolean::oblique_cylinder::proof(b, t) {
            return proof.relative_mass(b);
        }
    }
    if super::edit::bezier_prism_candidate(b) {
        let proof = super::edit::certified_bezier_prism(b, t)?;
        return bezier_prism_mass::properties(b, &proof, t);
    }
    if super::subd_limit::periodic::candidate(b) {
        return Err(unsupported("measure","closed periodic polynomial surface area requires certified area interval"));
    }
    if super::fillet::edge_fillet_rim::candidate(b) {
        return super::fillet::edge_fillet_rim::certificate(b,t)?.properties(b);
    }
    if super::fillet::spherical_star::candidate(b) {
        return super::fillet::spherical_star::properties(b,t);
    }
    if super::validate::spherical_seam_candidate(b) {
        return Err(unsupported(
            "measure",
            "finite spherical seam requires certified trimmed mass properties",
        ));
    }
    if let Some(band) = super::fillet::round_band::support(b) {
        return band.measure(b);
    }
    if super::fillet::edge_chamfer::has_frustum(b) {
        return super::fillet::edge_chamfer::axial_profile(b, t)?.properties(b);
    }
    if super::boolean::curved_opening::candidate(b) {
        return super::boolean::curved_opening::relative_mass(b, t, relative_properties);
    }
    if super::validate::verified_orthogonal_box_void(b, t)
        || super::validate::sealed_cardinal_box_void(b, t).is_some_and(|proof| proof.is_ok())
    {
        return planar_shell_properties(b, true);
    }
    // The generic multi-shell validator has already proved the two convex
    // polyhedra, inward/outward signs, and strict containment. Summing the
    // actual oriented Green integrals thus subtracts the void, instead of
    // measuring each shell as positive material. Vertex bounds suffice for
    // purely linear boundaries; do not infer bounds of a curved trim.
    if b.shells.len() == 2
        && b.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && b.shells.iter().any(|s| s.kind == ShellKind::Void)
        && b.faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        && b.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        && b.coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        let finite_prism = super::validate::verified_nested_line_prism(b, t);
        if !finite_prism && b.faces.iter().any(|f| !f.inner_loops.is_empty()) {
            return Err(unsupported(
                "measure",
                "perforated cavity requires a certified nested line prism",
            ));
        }
        for f in &b.faces {
            certify_tight_linear_uv(b, f)?;
        }
        // Finite prisms may carry large tangential chart origins. Rebase
        // on the lifted boundary; the same signed integrals account for
        // the real cap holes on both exterior and cavity shells.
        return planar_shell_properties(b, finite_prism);
    }
    if let Some((_, _, frame, r)) = super::validate::hemisphere_support(b) {
        let o = b.placement.world_vector(frame.origin)?;
        let n = b.placement.world_vector(frame.normal)?;
        let x = vec_components(b.placement.world_vector(frame.x_axis)?);
        let y = vec_components(b.placement.world_vector(frame.y_axis)?);
        let z = vec_components(n);
        // An axial extreme of a half-ball is either its pole along that
        // world coordinate (if feasible), or the projected equator.
        let extent = |j: usize| r * (x[j] * x[j] + y[j] * y[j]).sqrt();
        let full = |j: usize| r * (x[j] * x[j] + y[j] * y[j] + z[j] * z[j]).sqrt();
        let lo = |j| if z[j] <= 0. { full(j) } else { extent(j) };
        let hi = |j| if z[j] >= 0. { full(j) } else { extent(j) };
        return checked(
            3. * PI * r * r,
            (2. * PI / 3.) * r * r * r,
            o + n * (3. * r / 8.),
            o - Vec3::new(lo(0), lo(1), lo(2)),
            o + Vec3::new(hi(0), hi(1), hi(2)),
        );
    }
    let (frame, g) = match natural(b, "measure") {
        Ok((_, fr, g)) => (fr, g),
        Err(err) if b.faces.iter().all(|f| f.outer_loop.is_none()) => return Err(err),
        Err(_) => {
            if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
                return Err(unsupported(
                    "measure",
                    "solid moments require a closed outer shell",
                ));
            }
            if b.faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            {
                return planar(b);
            }
            let f = b
                .faces
                .iter()
                .find(|f| !matches!(f.surface, Surface3D::Plane { .. }))
                .ok_or_else(|| unsupported("measure", "missing solid support"))?;
            match f.surface {
                Surface3D::Sphere { frame, radius } => (frame, Natural::Sphere(radius)),
                Surface3D::Torus {
                    frame,
                    major_radius,
                    minor_radius,
                } => (frame, Natural::Torus(major_radius, minor_radius)),
                Surface3D::NurbsSurface { .. } => {
                    return match right_quarter_sector(b) {
                        Some(s) => s.properties(b),
                        None => tensor_shell(b),
                    };
                }
                Surface3D::ExtrudedSurface { .. } => {
                    // A line extrusion is itself planar; a valid chart
                    // may interchange its along-cap and axial axes. Only
                    // a circular support witnesses the cap separation.
                    let (wall, direction) = b
                        .faces
                        .iter()
                        .find_map(|wall| match wall.surface {
                            Surface3D::ExtrudedSurface {
                                profile: Curve3D::Arc { .. } | Curve3D::Circle { .. },
                                displacement,
                            } => Some((wall, displacement)),
                            _ => None,
                        })
                        .ok_or_else(|| unsupported("measure", "no circular swept wall witness"))?;
                    // validate matches the complete v-boundaries to the
                    // paired cap trims and proves common rail translation.
                    // direction is dS/dv, not the cap-to-cap vector; its
                    // sign simply selects which cap is the start section.
                    let sweep = direction * (wall.domain.v.max - wall.domain.v.min);
                    let length = sweep.length();
                    if !length.is_finite() || length <= 0. {
                        return Err(BrepV2Error::UnsupportedDegeneracy {
                            operation: "measure",
                            reason: "complete sweep displacement is not representable".into(),
                        });
                    }
                    return swept(b, sweep);
                }
                Surface3D::Cylinder { frame, radius } => {
                    if let Some(grid)=super::circular_grid::Grid::read(b){return axial(b,frame,radius,0.,*grid.z.last().unwrap(),false)}
                    return axial(b, frame, radius, f.domain.v.min, f.domain.v.max, false)
                }
                Surface3D::Cone {
                    apex_frame,
                    semi_angle,
                } => {
                    return axial(
                        b,
                        apex_frame,
                        semi_angle.tan() * f.domain.v.max,
                        0.,
                        f.domain.v.max,
                        true,
                    )
                }
                _ => {
                    return Err(unsupported(
                        "measure",
                        "no analytic integral for requested solid",
                    ))
                }
            }
        }
    };
    let c = b.placement.world_vector(frame.origin)?;
    let x = b.placement.world_vector(frame.x_axis)?;
    let y = b.placement.world_vector(frame.y_axis)?;
    let (a, v, e) = match g {
        Natural::Sphere(r) => (
            4. * PI * r * r,
            (4. / 3.) * PI * r * r * r,
            Vec3::new(r, r, r),
        ),
        Natural::Torus(r, s) => (
            4. * PI * PI * r * s,
            2. * PI * PI * r * s * s,
            Vec3::new(
                r * x.x.hypot(y.x) + s,
                r * x.y.hypot(y.y) + s,
                r * x.z.hypot(y.z) + s,
            ),
        ),
    };
    let lo = c - e;
    let hi = c + e;
    if !a.is_finite()
        || !v.is_finite()
        || a <= 0.
        || v <= 0.
        || ![lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
            .iter()
            .all(|s| s.is_finite())
        || lo.x >= hi.x
        || lo.y >= hi.y
        || lo.z >= hi.z
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "measure",
            reason: "mass properties or placed bounds exceed f64 precision".into(),
        });
    }
    Ok(MassProperties {
        area: a,
        volume: v,
        centroid: c,
        bounds: BoundingBox::new(lo, hi),
    })
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;

pub(super) fn checked(
    a: f64,
    v: f64,
    c: Vec3,
    lo: Vec3,
    hi: Vec3,
) -> Result<MassProperties, BrepV2Error> {
    if [a, v, c.x, c.y, c.z, lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
        .iter()
        .any(|p| !p.is_finite())
        || a <= 0.
        || v <= 0.
        || lo.x >= hi.x
        || lo.y >= hi.y
        || lo.z >= hi.z
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "measure",
            reason: "non-finite, zero-size or sub-precision solid".into(),
        });
    }
    Ok(MassProperties {
        area: a,
        volume: v,
        centroid: c,
        bounds: BoundingBox::new(lo, hi),
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidMoments {
    pub volume: f64,
    pub centroid: Vec3,
}

/// For each world axis the *true* minimum is in [min_lo,min_hi], and
/// the true maximum is in [max_lo,max_hi]. A requested error is a bound
/// on each interval's width, not a guessed number of display samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtremumBounds {
    pub min_lo: [f64; 3],
    pub min_hi: [f64; 3],
    pub max_lo: [f64; 3],
    pub max_hi: [f64; 3],
}

#[derive(Clone, Copy)]
pub(super) struct Iv {
    pub(super) lo: f64,
    pub(super) hi: f64,
}
impl Iv {
    pub(super) fn exact(a: f64) -> Self {
        Self { lo: a, hi: a }
    }
    pub(super) fn plus(self, b: Self) -> Self {
        Self {
            lo: (self.lo + b.lo).next_down(),
            hi: (self.hi + b.hi).next_up(),
        }
    }
    pub(super) fn scale(self, b: f64) -> Self {
        if b == 0. {
            return Self::exact(0.);
        }
        let a = self.lo * b;
        let z = self.hi * b;
        Self {
            lo: a.min(z).next_down(),
            hi: a.max(z).next_up(),
        }
    }
    fn half(self, b: Self) -> Self {
        self.scale(0.5).plus(b.scale(0.5))
    }
    pub(super) fn deweight(self, w: Self) -> Result<Self, BrepV2Error> {
        if w.lo <= 0. || !w.hi.is_finite() {
            return Err(unsupported(
                "spline_bounds",
                "homogeneous interval crossed zero weight",
            ));
        }
        let q = [
            self.lo / w.lo,
            self.lo / w.hi,
            self.hi / w.lo,
            self.hi / w.hi,
        ];
        if !q.iter().all(|x| x.is_finite()) {
            return Err(unsupported("spline_bounds", "non-finite world interval"));
        }
        Ok(Self {
            lo: q.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: q
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        })
    }
}
pub(super) type Hbox = [Iv; 4];
fn vec_components(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn world_iv(fr: Plane, p: Vec3) -> [Iv; 3] {
    let o = vec_components(fr.origin);
    let x = vec_components(fr.x_axis);
    let y = vec_components(fr.y_axis);
    let z = vec_components(fr.normal);
    std::array::from_fn(|i| {
        Iv::exact(o[i])
            .plus(Iv::exact(x[i]).scale(p.x))
            .plus(Iv::exact(y[i]).scale(p.y))
            .plus(Iv::exact(z[i]).scale(p.z))
    })
}
pub(super) fn casteljau_half(mut row: Vec<Hbox>) -> (Vec<Hbox>, Vec<Hbox>) {
    let mut a = vec![row[0]];
    let mut z = vec![row[row.len() - 1]];
    while row.len() > 1 {
        for i in 0..row.len() - 1 {
            row[i] = std::array::from_fn(|k| row[i][k].half(row[i + 1][k]))
        }
        row.pop();
        a.push(row[0]);
        z.push(row[row.len() - 1]);
    }
    z.reverse();
    (a, z)
}
struct Hull {
    nu: usize,
    nv: usize,
    controls: Vec<Hbox>,
}
impl Hull {
    fn split(&self, along_u: bool) -> (Self, Self) {
        let mut a = self.controls.clone();
        let mut b = a.clone();
        let (n, m) = if along_u {
            (self.nv, self.nu)
        } else {
            (self.nu, self.nv)
        };
        for i in 0..n {
            let index = |j: usize| {
                if along_u {
                    j * self.nv + i
                } else {
                    i * self.nv + j
                }
            };
            let (l, r) = casteljau_half((0..m).map(|j| self.controls[index(j)]).collect());
            for j in 0..m {
                a[index(j)] = l[j];
                b[index(j)] = r[j];
            }
        }
        (
            Self {
                nu: self.nu,
                nv: self.nv,
                controls: a,
            },
            Self {
                nu: self.nu,
                nv: self.nv,
                controls: b,
            },
        )
    }
}
#[cfg(test)]
#[path = "measure_survey_roof_tests.rs"]
mod survey_roof_tests;

/// Closed interval enclosing the true surface area (model units squared).
/// The interval reflects numerical and analytic uncertainty; it is not a
/// mesh-area estimate or a claim that general curved area is elementary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaBounds {
    pub lower: f64,
    pub upper: f64,
}

impl Iv {
    pub(super) fn minus(self, b: Self) -> Self {
        Self {
            lo: (self.lo - b.hi).next_down(),
            hi: (self.hi - b.lo).next_up(),
        }
    }
    pub(super) fn times(self, b: Self) -> Self {
        let q = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        // Overflow or NaN is rejected at the enclosure boundary.
        if !q.iter().all(|a| a.is_finite()) {
            return Self {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            };
        }
        Self {
            lo: q.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: q
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        }
    }
}
fn interval_vec(p: Vec3) -> [Iv; 3] {
    vec_components(p).map(Iv::exact)
}
fn interval_cross(a: [Iv; 3], b: [Iv; 3]) -> [Iv; 3] {
    std::array::from_fn(|i| {
        a[(i + 1) % 3]
            .times(b[(i + 2) % 3])
            .minus(a[(i + 2) % 3].times(b[(i + 1) % 3]))
    })
}
pub(super) fn interval_norm(p: [Iv; 3]) -> Iv {
    let mut l: f64 = 0.;
    let mut h: f64 = 0.;
    for a in p {
        let min = if a.lo <= 0. && a.hi >= 0. {
            0.
        } else {
            a.lo.abs().min(a.hi.abs())
        };
        let max = a.lo.abs().max(a.hi.abs());
        l = (l + (min * min).next_down()).next_down();
        h = (h + (max * max).next_up()).next_up();
    }
    Iv {
        lo: l.max(0.).sqrt().next_down().max(0.),
        hi: h.sqrt().next_up(),
    }
}
/// Certified area and world area-centroid of an exact trimmed affine sheet.
/// The centroid is for the remaining surface, not for a closed solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AffineSheetBounds {
    pub area: AreaBounds,
    pub centroid_lower: [f64; 3],
    pub centroid_upper: [f64; 3],
}

#[cfg(test)]
#[path = "revolve_area_tests.rs"]
mod revolve_area_tests;

#[cfg(test)]
#[path = "affine_sheet_measure_tests.rs"]
mod affine_sheet_measure_tests;

#[cfg(test)]
#[path = "affine_sheet_bounds_tests.rs"]
mod affine_sheet_bounds_tests;

#[cfg(test)]
#[path = "partial_revolution_area_tests.rs"]
mod partial_revolution_area_tests;

#[path = "revolution_bounds.rs"]
mod revolution_bounds;

#[path = "closed_ridge_moments.rs"]
mod closed_ridge_moments;

#[path = "closed_ridge_rational_moments.rs"]
mod closed_ridge_rational_moments;

#[cfg(test)]
#[test]
fn exact_public_rational_ridge_moments_from_the_checked_native_body() {
    use crate::brep::v2::validate::{
        closed_ridge_cert_tests::fixture, experimental_rational_ridge_proof,
    };
    let body = fixture(1.5);
    let proof = experimental_rational_ridge_proof(&body, 1e-9).unwrap();
    let m = closed_ridge_rational_moments::closed_ridge_rational_moments(&body, proof).unwrap();
    assert!((m.volume - 8.394854965300789).abs() < 1e-12);
    assert!((m.centroid.z - 1.0507386261923538).abs() < 1e-12);
    assert_eq!(volume_centroid(&body, 1e-9).unwrap(), m);
}

#[path = "closed_ridge_rational_area.rs"]
mod closed_ridge_rational_area;

#[cfg(test)]
#[test]
fn rational_closed_ridge_area_receive_exact_native_proof_without_a_mesh() {
    use crate::brep::v2::validate::{
        closed_ridge_cert_tests::fixture, weighted_closed_ridge_certificate,
    };
    let b = fixture(1.5);
    let proof = weighted_closed_ridge_certificate(&b, 1e-9)
        .unwrap()
        .unwrap();
    let area = closed_ridge_rational_area::closed_ridge_rational_area_bounds(proof, 0.02).unwrap();
    assert!(area.lower <= 24.163697654372555 && area.upper >= 24.163697654372555);
    assert!(area.upper - area.lower <= 0.02, "{area:?}");
    let public = spline_area_bounds(&b, 1e-9, 0.02).unwrap();
    assert_eq!(
        [public.lower.to_bits(), public.upper.to_bits()],
        [area.lower.to_bits(), area.upper.to_bits()]
    );
    assert!(matches!(
        spline_area_bounds(&b, 1e-9, 1e-16),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "spline_area",
            ..
        })
    ));
}
