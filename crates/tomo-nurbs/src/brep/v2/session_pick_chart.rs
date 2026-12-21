//! Exact literal affine chart; metric tools explicitly require an isometry
//! up to a proven uniform scale, never normalize arbitrary float axes.
use super::super::{
    command::KernelLocalPlaneV2,
    curve_2d::{Curve2D, ExactCurve2D},
    projection::Dyadic as D,
    PCurve2D, ParameterRange, WeightedUv,
};
use super::session_pick_types::PickChartV2;
use super::*;
use crate::curve::{ControlPoint, NurbsCurve};
fn bad(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "picked curve chart",
        reason: s.into(),
    }
    .into()
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn ds(v: Vec3) -> Result<[D; 3]> {
    Ok([D::from_f64(v.x)?, D::from_f64(v.y)?, D::from_f64(v.z)?])
}
fn dot(a: [D; 3], b: [D; 3]) -> Result<D> {
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)?)
}
fn det(a: [D; 3], b: [D; 3], i: usize, j: usize) -> Result<D> {
    Ok(a[i].mul(b[j])?.sub(a[j].mul(b[i])?)?)
}
pub(super) struct PickChart {
    raw: PickChartV2,
    o: [D; 3],
    u: [D; 3],
    v: [D; 3],
    minor: (usize, usize, D),
}
impl PickChart {
    pub(super) fn new(raw: PickChartV2) -> Result<Self> {
        let (o, u, v) = (ds(raw.origin)?, ds(raw.u_axis)?, ds(raw.v_axis)?);
        let mut minor = None;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let x = det(u, v, i, j)?;
            if x.to_f64().ok() != Some(0.) {
                minor = Some((i, j, x));
                break;
            }
        }
        let minor = minor.ok_or_else(|| bad("singular affine chart"))?;
        Ok(Self {
            raw,
            o,
            u,
            v,
            minor,
        })
    }
    pub(super) fn project(&self, p: Vec3) -> Result<[f64; 2]> {
        let mut q = ds(p)?;
        for i in 0..3 {
            q[i] = q[i].sub(self.o[i])?;
        }
        let (i, j, d) = self.minor;
        let uv = [
            det(q, self.v, i, j)?.div_exact(d)?.to_f64()?,
            det(self.u, q, i, j)?.div_exact(d)?.to_f64()?,
        ];
        if self.lift(uv)? != p {
            return Err(bad("point lies outside exact affine chart"));
        }
        Ok(uv)
    }
    pub(super) fn lift(&self, uv: [f64; 2]) -> Result<Vec3> {
        let (a, b) = (D::from_f64(uv[0])?, D::from_f64(uv[1])?);
        let mut p = [0.; 3];
        for i in 0..3 {
            p[i] = self.o[i]
                .add(self.u[i].mul(a)?)?
                .add(self.v[i].mul(b)?)?
                .to_f64()?;
        }
        Ok(Vec3::new(p[0], p[1], p[2]))
    }
    pub(super) fn metric_distance(&self, world: f64) -> Result<f64> {
        let (l, m) = (dot(self.u, self.u)?, dot(self.v, self.v)?);
        if l.to_f64()? != m.to_f64()? || dot(self.u, self.v)?.to_f64()? != 0. {
            return Err(bad("metric editing requires equal orthogonal chart axes"));
        }
        Ok(D::from_f64(world)?.div_exact(l.sqrt_exact()?)?.to_f64()?)
    }
    pub(super) fn area_scale(&self) -> Result<f64> {
        let x = det(self.u, self.v, 1, 2)?;
        let y = det(self.u, self.v, 2, 0)?;
        let z = det(self.u, self.v, 0, 1)?;
        Ok(x.mul(x)?
            .add(y.mul(y)?)?
            .add(z.mul(z)?)?
            .sqrt_exact()?
            .to_f64()?)
    }
    fn cardinal(&self) -> Result<session_curve_edit::Chart> {
        let u = self.raw.u_axis;
        let v = self.raw.v_axis;
        let cardinal = |v: Vec3| {
            xyz(v).into_iter().filter(|x| *x != 0.).count() == 1
                && xyz(v).into_iter().all(|x| matches!(x, -1. | 0. | 1.))
        };
        if !cardinal(u) || !cardinal(v) {
            return Err(bad(
                "analytic circular output requires signed cardinal frame",
            ));
        }
        session_curve_edit::Chart::new(KernelLocalPlaneV2 {
            origin: self.raw.origin,
            x_axis: u,
            y_axis: v,
            normal: u.cross(v),
        })
    }
    pub(super) fn planar(&self, c: &Curve3D) -> Result<ExactCurve2D> {
        match c {
            Curve3D::Line { start, end } => Ok(Curve2D::Line {
                start: self.project(*start)?,
                end: self.project(*end)?,
            }
            .into()),
            Curve3D::NurbsCurve { curve } => {
                if curve.closed {
                    return Err(bad("closed NURBS must use exact polygon chain profile"));
                }
                let (min, max) = curve.domain();
                Ok(ExactCurve2D::try_from(PCurve2D::NurbsCurve {
                    degree: curve.degree,
                    knots: curve.knots.clone(),
                    control_points: curve
                        .control_points
                        .iter()
                        .map(|p| {
                            Ok(WeightedUv {
                                position: self.project(p.pos)?,
                                weight: p.weight,
                            })
                        })
                        .collect::<Result<_>>()?,
                    domain: ParameterRange { min, max },
                })?)
            }
            _ => self.cardinal()?.planar(c),
        }
    }
    pub(super) fn spatial(&self, c: ExactCurve2D) -> Result<Curve3D> {
        match c {
            ExactCurve2D::Primitive(Curve2D::Line { start, end }) => Ok(Curve3D::Line {
                start: self.lift(start)?,
                end: self.lift(end)?,
            }),
            ExactCurve2D::Nurbs(n) => {
                let PCurve2D::NurbsCurve {
                    degree,
                    knots,
                    control_points,
                    ..
                } = n.into_pcurve()
                else {
                    return Err(bad("invalid exact NURBS"));
                };
                Ok(Curve3D::NurbsCurve {
                    curve: NurbsCurve::unchecked(
                        degree,
                        knots,
                        control_points
                            .into_iter()
                            .map(|p| Ok(ControlPoint::new(self.lift(p.position)?, p.weight)))
                            .collect::<Result<_>>()?,
                        false,
                    ),
                })
            }
            _ => self.cardinal()?.spatial(c),
        }
    }
    pub(super) fn chain(&self, c: &Curve3D) -> Result<Vec<Curve2D>> {
        if let Curve3D::NurbsCurve { curve } = c {
            if curve.control_points.len() < 2
                || curve.degree != 1
                || curve.control_points.iter().any(|p| p.weight != 1.)
                || curve.control_points.len() > 257
            {
                return Err(bad("expected bounded unit-weight linear polygon"));
            }
            let n = curve.control_points.len() - 1;
            if curve.knots.len() != n + 3
                || curve.knots[0] != curve.knots[1]
                || curve.knots[n + 1] != curve.knots[n + 2]
                || curve.knots[1..=n + 1].windows(2).any(|w| w[0] >= w[1])
            {
                return Err(bad("expected exact clamped linear polygon spans"));
            }
            return curve
                .control_points
                .windows(2)
                .map(|w| {
                    Ok(Curve2D::Line {
                        start: self.project(w[0].pos)?,
                        end: self.project(w[1].pos)?,
                    })
                })
                .collect();
        }
        match self.planar(c)? {
            ExactCurve2D::Primitive(p) => Ok(vec![p]),
            _ => Err(bad("unsupported polygon source")),
        }
    }
    pub(super) fn ring(&self, r: Vec<Curve2D>) -> Result<Curve3D> {
        if r.len() == 1 {
            return self.spatial(r[0].clone().into());
        }
        let mut controls = Vec::new();
        for (i, p) in r.into_iter().enumerate() {
            let Curve2D::Line { start, end } = p else {
                return Err(bad("mixed analytic ring needs durable polycurve"));
            };
            let a = self.lift(start)?;
            let b = self.lift(end)?;
            if i == 0 {
                controls.push(ControlPoint::new(a, 1.))
            } else if controls.last().map(|p| p.pos) != Some(a) {
                return Err(bad("disconnected region ring"));
            }
            controls.push(ControlPoint::new(b, 1.));
        }
        if controls.first().map(|p| p.pos) != controls.last().map(|p| p.pos) {
            return Err(bad("open region ring"));
        }
        let n = controls.len() - 1;
        let knots = std::iter::once(0.)
            .chain((0..=n).map(|i| i as f64))
            .chain(std::iter::once(n as f64))
            .collect();
        Ok(Curve3D::NurbsCurve {
            curve: NurbsCurve::unchecked(1, knots, controls, true),
        })
    }
}
