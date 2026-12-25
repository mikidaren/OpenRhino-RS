//! Closed two-station homothetic rounded rectangle. Each horizontal section
//! is a positive uniform scale of the lower convex line/circular-arc ring.
//! Moving circle centers make the four curved bands oblique cones, stored
//! without approximation as degree-(2,1) rational tensor-product surfaces.
use super::{
    primitives::Builder,
    section_sweep::{equivalent_shell, exact_div, exact_mul, exact_sum},
    *,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};
type R<T> = Result<T, BrepV2Error>;
const OP: &str = "rounded_rectangle_loft";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
const K1: [f64; 4] = [0., 0., 1., 1.];
const K2: [f64; 6] = [0., 0., 0., 1., 1., 1.];
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn exact(x: Option<f64>) -> R<f64> {
    x.ok_or_else(|| err("section controls or scale are not exactly representable"))
}
fn uv(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}
#[derive(Debug, Clone, Copy)]
struct Profile {
    a: f64,
    b: f64,
    r: f64,
    h: f64,
    s: f64,
}
impl Profile {
    fn checked(self, t: f64) -> R<Self> {
        let Self { a, b, r, h, s } = self;
        if [a, b, r, h, s, t]
            .iter()
            .any(|x| !x.is_finite() || *x <= 0.)
            || r >= a.min(b)
            || a.max(b).max(h).max(a.max(b) * s) * 128. * f64::EPSILON >= t
            || r * s.min(1.) <= t
            || h <= t
        {
            return Err(err(
                "needs finite positive height/scale and a noncollapsed rounded rectangular ring",
            ));
        }
        let x = exact(exact_sum(a, -r))?;
        let y = exact(exact_sum(b, -r))?;
        if x * s.min(1.) <= t || y * s.min(1.) <= t {
            return Err(err("straight portions collapse at requested precision"));
        }
        for v in [a, b, r, x, y] {
            exact(exact_mul(v, s))?;
        }
        Ok(self)
    }
    fn sections(self) -> R<[Vec<Vec<ControlPoint>>; 2]> {
        let (a, b, r, h, s) = (self.a, self.b, self.r, self.h, self.s);
        let x = exact(exact_sum(a, -r))?;
        let y = exact(exact_sum(b, -r))?;
        let ring = [
            [-x, -b],
            [x, -b],
            [a, -y],
            [a, y],
            [x, b],
            [-x, b],
            [-a, y],
            [-a, -y],
        ];
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        for i in 0..8 {
            let start = ring[i];
            let end = ring[(i + 1) % 8];
            let mut pts = vec![(start, 1.)];
            if i % 2 == 1 {
                let corner = match i {
                    1 => [a, -b],
                    3 => [a, b],
                    5 => [-a, b],
                    _ => [-a, -b],
                };
                pts.push((corner, 1.));
            }
            pts.push((end, if i % 2 == 1 { 2. } else { 1. }));
            let mut lo = Vec::new();
            let mut hi = Vec::new();
            // w1^2/(w0*w2)=1/2, so quarter circle is exact. The
            // unequal endpoint weights are a projective reparameterization
            // of the conventional sqrt(1/2) middle-weight representation.
            for (p, w) in pts {
                let q = [exact(exact_mul(p[0], s))?, exact(exact_mul(p[1], s))?];
                for x in [p[0], p[1], q[0], q[1], h] {
                    exact(exact_mul(x, w))?;
                }
                lo.push(ControlPoint::new(Vec3::new(p[0], p[1], 0.), w));
                hi.push(ControlPoint::new(Vec3::new(q[0], q[1], h), w));
            }
            lower.push(lo);
            upper.push(hi);
        }
        Ok([lower, upper])
    }
}
fn curve(cp: &[ControlPoint]) -> R<NurbsCurve> {
    Ok(NurbsCurve::new(2, K2.to_vec(), cp.to_vec(), false)?)
}
fn generate(id: BodyId, placement: RigidPlacement, p: Profile, t: f64) -> R<BrepBodyV2> {
    let p = p.checked(t)?;
    let sections = p.sections()?;
    generate_sections(id, placement, sections, p.h)
}
/// Shared exact ruled-side and horizontal cap construction. The caller owns
/// the simple oriented ring proof and its two homothetic sections.
pub(super) fn generate_sections(
    id: BodyId,
    placement: RigidPlacement,
    sections: [Vec<Vec<ControlPoint>>; 2],
    height: f64,
) -> R<BrepBodyV2> {
    let n = sections[0].len();
    let mut b = Builder::new(id, placement)?;
    for ring in &sections {
        for cp in ring {
            b.vertex(cp[0].pos);
        }
    }
    let mut rims = Vec::new();
    for (z, ring) in sections.iter().enumerate() {
        for (i, cp) in ring.iter().enumerate() {
            let a = z * n + i;
            let q = z * n + (i + 1) % n;
            rims.push(if cp.len() == 2 {
                b.line(a, q)
            } else {
                b.edge(a, q, Curve3D::NurbsCurve { curve: curve(cp)? }, UNIT)
            });
        }
    }
    let rails = (0..n).map(|i| b.line(i, n + i)).collect::<Vec<_>>();
    for i in 0..n {
        let j = (i + 1) % n;
        let lo = &sections[0][i];
        let hi = &sections[1][i];
        let (degree, knots) = if lo.len() == 2 {
            (1, K1.to_vec())
        } else {
            (2, K2.to_vec())
        };
        let controls = lo.iter().zip(hi).flat_map(|(a, b)| [*a, *b]).collect();
        let surface = NurbsSurface::new(degree, 1, knots, K1.to_vec(), lo.len(), 2, controls)?;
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
        let lower = layer == 0;
        let frame = if lower {
            Plane {
                origin: Vec3::zero(),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_x(),
                normal: -Vec3::unit_z(),
            }
        } else {
            Plane {
                origin: Vec3::new(0., 0., height),
                ..Plane::xy()
            }
        };
        let chart = |v: Vec3| if lower { [v.y, v.x] } else { [v.x, v.y] };
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for point in sections[layer].iter().flatten() {
            let q = chart(point.pos);
            for j in 0..2 {
                low[j] = low[j].min(q[j]);
                high[j] = high[j].max(q[j]);
            }
        }
        let domain = SurfaceDomain {
            u: ParameterRange {
                min: low[0],
                max: high[0],
            },
            v: ParameterRange {
                min: low[1],
                max: high[1],
            },
        };
        let mut trims = Vec::new();
        for j in 0..n {
            let i = if lower { n - 1 - j } else { j };
            let cp = &sections[layer][i];
            let points = if lower {
                cp.iter().rev().copied().collect::<Vec<_>>()
            } else {
                cp.clone()
            };
            let trim = if cp.len() == 2 {
                uv(chart(points[0].pos), chart(points[1].pos))
            } else {
                PCurve2D::NurbsCurve {
                    degree: 2,
                    knots: K2.to_vec(),
                    control_points: points
                        .iter()
                        .map(|p| WeightedUv {
                            position: chart(p.pos),
                            weight: p.weight,
                        })
                        .collect(),
                    domain: UNIT,
                }
            };
            trims.push((
                rims[layer * n + i],
                if lower { Reversed } else { Forward },
                trim,
            ));
        }
        b.face(Surface3D::Plane { frame }, domain, Forward, trims);
    }
    b.finish()
}
/// Exact closed B-Rep for two concentric uniformly scaled rounded rectangles.
/// Supports only positive homothety, not independent radii, offsets, holes,
/// arbitrary freeform sections or rounded polygon approximations.
pub fn create_rounded_rectangle_loft(
    id: BodyId,
    placement: RigidPlacement,
    half_width: f64,
    half_depth: f64,
    radius: f64,
    height: f64,
    top_scale: f64,
    t: f64,
) -> R<BrepBodyV2> {
    let body = generate(
        id,
        placement,
        Profile {
            a: half_width,
            b: half_depth,
            r: radius,
            h: height,
            s: top_scale,
        },
        t,
    )?;
    super::validate::validate(&body, t)?;
    Ok(body)
}
pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer) && b.faces.len()==10 &&
    b.faces.iter().any(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if (s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,1,2))) &&
    b.coedges.iter().any(|c|matches!(c.pcurve,PCurve2D::NurbsCurve{..}))
}
pub(super) struct Proof(Profile);
pub(super) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    if b.vertices.len() != 16
        || b.edges.len() != 24
        || b.faces.len() != 10
        || b.loops.len() != 10
        || b.coedges.len() != 48
    {
        return Err(err("invalid rounded loft incidence counts"));
    }
    let bottom = b
        .vertices
        .iter()
        .filter(|v| v.position.z == 0.)
        .map(|v| v.position)
        .collect::<Vec<_>>();
    let h = b.vertices.iter().map(|v| v.position.z).fold(0., f64::max);
    let top = b
        .vertices
        .iter()
        .filter(|v| v.position.z == h)
        .map(|v| v.position)
        .collect::<Vec<_>>();
    if bottom.len() != 8 || top.len() != 8 || h <= 0. {
        return Err(err("requires two complete horizontal sections"));
    }
    let a = bottom.iter().map(|v| v.x.abs()).fold(0., f64::max);
    let b0 = bottom.iter().map(|v| v.y.abs()).fold(0., f64::max);
    let y = bottom
        .iter()
        .filter(|v| v.x.abs() == a)
        .map(|v| v.y.abs())
        .fold(0., f64::max);
    let r = exact(exact_sum(b0, -y))?;
    let s = exact(exact_div(
        top.iter().map(|v| v.x.abs()).fold(0., f64::max),
        a,
    ))?;
    let p = Profile { a, b: b0, r, h, s }.checked(t)?;
    let expected = generate(b.id.clone(), b.placement, p, t)?;
    equivalent_shell(&expected, b, OP)?;
    // Every intermediate z section is a positive affine uniform scale
    // of the same simple convex rounded rectangle; z=H*v is strictly
    // monotone, so the ruled walls and caps enclose one positive volume.
    Ok(Proof(p))
}
impl Proof {
    /// Quarter-circle rational parameterization is angle 2 atan(u), so
    /// |d angle/du| <= 2. A step 1/n has sagitta <= R/(2 n²).
    /// The homothetic ruled strip is exactly planar between its sampled
    /// generators; every section scales that same chord polygon.
    pub(super) fn display_segments(&self, t: f64) -> R<usize> {
        let p = self.0;
        let radius = p.r * p.s.max(1.);
        let n = (radius / t).sqrt().ceil().max(1.);
        if !t.is_finite() || t <= 0. || !n.is_finite() || n > 262144. {
            return Err(err("rounded loft display chord budget exceeded"));
        }
        Ok(n as usize)
    }

    pub(super) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        let Profile { a, b: b0, r, h, s } = self.0;
        let area = 4. * a * b0 - (4. - std::f64::consts::PI) * r * r;
        let volume = area * h * (1. + s + s * s) / 3.;
        let z = h * (1. + 2. * s + 3. * s * s) / (4. * (1. + s + s * s));
        if !volume.is_finite() || volume <= 0. || !z.is_finite() {
            return Err(err("unrepresentable rounded loft moments"));
        }
        let budget = (r * s.min(1.) * 1e-6).min(1e-6);
        let centroid = measure::placed(
            b.placement.frame().origin,
            b.placement.world_vector(Vec3::new(0., 0., z))?,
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
    #[test]
    fn native_homothetic_closed_rounded_loft_has_exact_rims_and_analytic_mass() {
        let mut native = KernelSessionV2::new("two-station-rounded").unwrap();
        let wire = serde_json::json!({"type":"rounded_rectangle_loft","id":"closed-rounded",
          "placement":{"origin":{"x":0,"y":0,"z":0},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}},
          "half_width":4,"half_depth":3,"radius":1,"height":6,"top_scale":0.5});
        native
            .execute(serde_json::from_value::<KernelCommandV2>(wire).unwrap())
            .unwrap();
        let body = native
            .entity(&EntityIdV2("closed-rounded".into()))
            .unwrap()
            .body()
            .unwrap();
        assert_eq!(
            (
                body.vertices.len(),
                body.edges.len(),
                body.faces.len(),
                body.coedges.len()
            ),
            (16, 24, 10, 48)
        );
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert!(body.coedges.iter().all(|c| c.twin.is_some()));
        let arcs = body
            .faces
            .iter()
            .filter_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface: s } if s.degree_u == 2 => Some(s),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(arcs.len(), 4);
        // The bottom-right quarter circle center is (3,-2), radius 1.
        let s = arcs[0];
        for t in [0., 0.125, 0.5, 0.875, 1.] {
            for v in [0., 0.25, 0.5, 1.] {
                let q = s.evaluate(t, v);
                let scale = 1. - 0.5 * v;
                assert!((q.z - 6. * v).abs() < 1e-12);
                assert!(((q.x - 3. * scale).hypot(q.y + 2. * scale) - scale).abs() < 1e-12);
            }
        }
        let m = measure::volume_centroid(body, 1e-9).unwrap();
        assert!((m.volume - (154. + 3.5 * std::f64::consts::PI)).abs() < 1e-10);
        assert!((m.centroid.z - 6. * 2.75 / 7.).abs() < 1e-12);
        assert_eq!((m.centroid.x, m.centroid.y), (0., 0.));
        let mut bad = body.clone();
        let Surface3D::NurbsSurface { surface } = &mut bad.faces[1].surface else {
            panic!()
        };
        surface.control_points[2].pos.x += 0.125;
        assert!(super::super::validate::validate(&bad, 1e-9).is_err());
        let before = native.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("rounded-cold", &before).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), before);
        assert!(create_rounded_rectangle_loft(
            BodyId("bad".into()),
            body.placement,
            4.,
            3.,
            3.,
            6.,
            0.5,
            1e-9
        )
        .is_err());
    }

    #[test]
    fn native_rounded_loft_display_is_closed_and_shares_exact_master_samples() {
        let b = create_rounded_rectangle_loft(
            BodyId("rounded-view".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            4.,
            3.,
            1.,
            6.,
            0.5,
            1e-9,
        )
        .unwrap();
        let original = b.clone();
        let display = super::super::tessellate::tessellate(&b, 0.01).unwrap();
        let bounds = super::super::tessellate::rounded_loft_display_bounds(&b, 0.01)
            .unwrap()
            .unwrap();
        assert!(display.mesh.triangle_count() <= bounds[0]);
        assert!(display.mesh.positions.len() <= bounds[1]);
        assert!(display.edge_segment_ids.len() <= bounds[2]);
        let key = |v: [f32; 3]| v.map(|x| if x == 0. { 0 } else { x.to_bits() });
        let mut incidence = std::collections::BTreeMap::new();
        for t in display.mesh.indices.chunks_exact(3) {
            let p = t
                .iter()
                .map(|i| key(display.mesh.positions[*i as usize]))
                .collect::<Vec<_>>();
            for i in 0..3 {
                let mut e = [p[i], p[(i + 1) % 3]];
                e.sort();
                assert_ne!(e[0], e[1]);
                *incidence.entry(e).or_insert(0usize) += 1;
            }
        }
        assert!(
            incidence.values().all(|n| *n == 2),
            "display must close every shared edge"
        );
        assert_eq!(b, original);
    }
}
