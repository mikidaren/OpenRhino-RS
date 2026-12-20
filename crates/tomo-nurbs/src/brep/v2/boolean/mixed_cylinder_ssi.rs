//! Independent axial proof for genuinely nonplanar rational tensor
//! patches. A general circular chart does not have a rational angular
//! inverse. The admitted section is one native analytic generator.
use super::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardinalGenerator {
    PositiveX,
    PositiveY,
    NegativeX,
    NegativeY,
}

impl CardinalGenerator {
    fn chart(self) -> (usize, i128, f64) {
        match self {
            Self::PositiveX => (0, 1, 0.),
            Self::PositiveY => (1, 1, FRAC_PI_2),
            Self::NegativeX => (0, -1, PI),
            Self::NegativeY => (1, -1, PI + FRAC_PI_2),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixedCylinderSection {
    /// The certified common parameterization is exactly affine. This is a
    /// real straight generator, not a displayed chord of a curved trim.
    pub master: Curve3D,
    pub nurbs_pcurve: PCurve2D,
    pub cylinder_pcurve: PCurve2D,
    pub nurbs_subpatches: [NurbsSurface; 2],
    pub axis: IsoAxis,
    pub cut_parameter: f64,
    pub generator: CardinalGenerator,
}

#[derive(Clone, Copy)]
struct CylFrame {
    frame: [usize; 3],
    signs: [i128; 3],
    origin: [Dy; 3],
}

impl CylFrame {
    fn new(frame: Plane) -> Result<Self> {
        RigidPlacement::try_from(frame)?;
        let mut slots = [0; 3];
        let mut signs = [0; 3];
        for (i, v) in [frame.x_axis, frame.y_axis, frame.normal]
            .into_iter()
            .enumerate()
        {
            let v = xyz(v);
            let Some(j) = (0..3).find(|&j| v[j].abs() == 1.) else {
                return Err(unsupported(
                    "axial cylinder certificate requires a cardinal rigid frame",
                ));
            };
            if (0..3).any(|k| k != j && v[k] != 0.) {
                return Err(unsupported(
                    "axial cylinder certificate requires a cardinal rigid frame",
                ));
            }
            slots[i] = j;
            signs[i] = if v[j] > 0. { 1 } else { -1 };
        }
        Ok(Self {
            frame: slots,
            signs,
            origin: dyvec(frame.origin)?,
        })
    }

    fn local(self, p: Vec3) -> Result<[Dy; 3]> {
        let p = dyvec(p)?;
        let at = |i: usize| {
            let k = self.frame[i];
            p[k].sub(self.origin[k])?.mul(Dy(self.signs[i], 0))
        };
        Ok([at(0)?, at(1)?, at(2)?])
    }
}

#[derive(Clone, Copy)]
struct CylPole {
    x: Dy,
    y: Dy,
    z: Dy,
    w: Dy,
}

fn factored_rows(rows: &[Vec<CylPole>], r: Dy) -> Result<Option<(Vec<Vec<Dy>>, i128)>> {
    let baseline = &rows[0];
    if baseline.iter().any(|p| p.y.sign() != 1) {
        return Ok(None);
    }
    let offset = baseline[0].y.sub(r)?;
    if offset == Dy::ZERO {
        return Ok(None);
    }
    // Check the tensor factor before dividing in one candidate axis. An
    // unqualified axis must not prevent the other axis from qualifying.
    if rows.iter().any(|row| {
        row.iter()
            .zip(baseline)
            .any(|(p, b)| p.y != b.y || p.w != b.w || p.z != row[0].z)
    }) {
        return Ok(None);
    }
    let mut controls = Vec::with_capacity(rows.len());
    for row in rows {
        let k = row[0].x.div(offset)?;
        if k.sub(Dy::ONE)?.sign() > 0 || k.add(Dy::ONE)?.sign() < 0 {
            return Ok(None);
        }
        let mut g = Vec::with_capacity(row.len());
        for p in row {
            let d = p.y.sub(r)?;
            if p.x != d.mul(k)? {
                return Ok(None);
            }
            g.push(d.mul(p.w)?);
        }
        controls.push(g);
    }
    Ok(monotone_crossing(&controls)?.map(|sgn| (controls, sgn)))
}

/// Intersect a rational tensor Bézier patch and the owned finite axial
/// chart of a cylinder, at one interior cardinal generator.
///
/// In the selected signed-quadrant frame, prove the actual controls and
/// weights factor the evaluated x(u,v) = (y(v)-R)*k(u), with y>0 and
/// |k|<=1 globally. Then x²+y²−R²=(y−R)*(2R+(y−R)*(1+k²)); the latter
/// factor is positive (for y<R it is bounded below by 2y). The remaining
/// signed homogeneous numerator has one complete exact root across the
/// tensor net. This does not assume away a second cylinder branch.
///
/// Both chart ends must own the supplied axial bounds and reproduce the
/// same affine parameter along the 3D generator. Arbitrary helices,
/// nonlinear angular curves, wrapping and existing trims are not admitted.
pub fn intersect_nurbs_cylinder_axial(
    s: &NurbsSurface,
    support: &Surface3D,
    domain: SurfaceDomain,
    generator: CardinalGenerator,
) -> Result<MixedCylinderSection> {
    let Surface3D::Cylinder { frame, radius } = *support else {
        return Err(unsupported(
            "expected a cylinder for the axial section certificate",
        ));
    };
    let (radial, sign, angle) = generator.chart();
    if !ordered(domain.u)
        || !ordered(domain.v)
        || !radius.is_finite()
        || radius <= 0.
        || domain.u.max - domain.u.min >= TAU
        || !(domain.u.min < angle && angle < domain.u.max)
    {
        return Err(unsupported(
            "requires a positive cylinder radius and an interior cardinal chart generator",
        ));
    }
    let cf = CylFrame::new(frame)?;
    let r = Dy::read(radius)?;
    let (u, v) = (s.degree_u, s.degree_v);
    if !(1..=MAX_DEGREE).contains(&u)
        || !(1..=MAX_DEGREE).contains(&v)
        || s.num_u != u + 1
        || s.num_v != v + 1
        || s.control_points.len() != (u + 1) * (v + 1)
    {
        return Err(unsupported("requires a bounded tensor Bézier control net"));
    }
    let authored = [clamped_knots(u, &s.knots_u)?, clamped_knots(v, &s.knots_v)?];
    let mut local = Vec::new();
    let mut hom = Vec::new();
    for &p in &s.control_points {
        let c = homogeneous(p)?;
        let l = cf.local(p.pos)?;
        local.push(CylPole {
            x: l[1 - radial],
            y: l[radial].mul(Dy(sign, 0))?,
            z: l[2],
            w: c[3],
        });
        hom.push(c);
    }
    let mut chosen = None;
    for axis in [IsoAxis::V, IsoAxis::U] {
        let rows = fix_rows(&local, s.num_u, s.num_v, axis);
        if let Some((g, sgn)) = factored_rows(&rows, r)? {
            chosen = Some((axis, g, sgn));
            break;
        }
    }
    let Some((axis, g, sgn)) = chosen else {
        return Err(unsupported(
            "cannot certify transverse radial factor or exclude a second cylinder branch",
        ));
    };
    let t = root(&g, sgn)?;
    let cross = if axis == IsoAxis::U { 0 } else { 1 };
    let other = 1 - cross;
    let cut_bounds = authored[cross];
    let cut = blend(Dy::read(cut_bounds.min)?, Dy::read(cut_bounds.max)?, t)?.binary64()?;
    if !(cut_bounds.min < cut && cut < cut_bounds.max) {
        return Err(precision());
    }
    let mut low = Vec::new();
    let mut high = Vec::new();
    let mut seam = Vec::new();
    for row in fix_rows(&hom, s.num_u, s.num_v, axis) {
        let (l, h, q) = split_row(&row, t)?;
        low.push(l);
        high.push(h);
        seam.push(euclidean(q)?);
    }
    let mut axial = Vec::new();
    for p in &seam {
        let l = cf.local(p.pos)?;
        if l[1 - radial] != Dy::ZERO || l[radial].mul(Dy(sign, 0))? != r {
            return Err(unsupported(
                "section controls do not exactly belong to the selected native generator",
            ));
        }
        axial.push(l[2])
    }
    let lo = axial[0];
    let hi = axial[axial.len() - 1];
    let (z0, z1) = (lo.binary64()?, hi.binary64()?);
    if !((z0 == domain.v.min && z1 == domain.v.max) || (z1 == domain.v.min && z0 == domain.v.max)) {
        return Err(unsupported(
            "generator endpoints do not own the complete finite axial interval",
        ));
    }
    let n = Dy::new(axial.len() as i128 - 1, 0);
    let span = hi.sub(lo)?;
    for (i, &z) in axial.iter().enumerate() {
        if seam[i].weight != seam[0].weight
            || z.sub(lo)?.mul(n)? != span.mul(Dy::new(i as i128, 0))?
        {
            return Err(unsupported(
                "generator coefficients do not reproduce the affine common trim parameter",
            ));
        }
    }
    let piece = |rows: Vec<Vec<H>>, d: ParameterRange| -> Result<NurbsSurface> {
        let nodes = if axis == IsoAxis::U {
            transpose(&rows)
        } else {
            rows.into_iter().flatten().collect()
        };
        let mut knots = [s.knots_u.clone(), s.knots_v.clone()];
        knots[cross] = bezier_knots([u, v][cross], d);
        let [ku, kv] = knots;
        Ok(NurbsSurface::new(
            u,
            v,
            ku,
            kv,
            s.num_u,
            s.num_v,
            nodes.into_iter().map(euclidean).collect::<Result<_>>()?,
        )?)
    };
    let [a, b] = [authored[other].min, authored[other].max];
    let pc = |t| {
        if axis == IsoAxis::U {
            [cut, t]
        } else {
            [t, cut]
        }
    };
    let unit = ParameterRange { min: 0., max: 1. };
    Ok(MixedCylinderSection {
        master: Curve3D::Line {
            start: seam[0].pos,
            end: seam[seam.len() - 1].pos,
        },
        nurbs_pcurve: PCurve2D::Line {
            start: pc(a),
            end: pc(b),
            domain: unit,
        },
        cylinder_pcurve: PCurve2D::Line {
            start: [angle, z0],
            end: [angle, z1],
            domain: unit,
        },
        nurbs_subpatches: [
            piece(
                low,
                ParameterRange {
                    min: cut_bounds.min,
                    max: cut,
                },
            )?,
            piece(
                high,
                ParameterRange {
                    min: cut,
                    max: cut_bounds.max,
                },
            )?,
        ],
        axis,
        cut_parameter: cut,
        generator,
    })
}

#[cfg(test)]
#[path = "mixed_cylinder_ssi_tests.rs"]
mod tests;

#[path = "finite_cylinder_panel.rs"]
pub mod finite_panel;
