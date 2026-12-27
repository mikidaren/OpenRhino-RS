//! Complete tensor grid on one cylinder. Columns are angular intervals,
//! rows are axial intervals. Caps, rails and rings share master edges.
use super::*;
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};
type R<T> = Result<T, BrepV2Error>;
fn span(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn line(start: [f64; 2], end: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start,
        end,
        domain: span(0., 1.),
    }
}
fn bad() -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "cylinder grid",
        reason: "Expected a complete circular grid with distinct rings and generators.".into(),
    }
}
pub(super) struct Grid {
    pub r: f64,
    pub u: Vec<f64>,
    pub z: Vec<f64>,
}
impl Grid {
    pub fn read(b: &BrepBodyV2) -> Option<Self> {
        let [lo, hi, first, rest @ ..] = b.faces.as_slice() else {
            return None;
        };
        let Surface3D::Cylinder { frame, radius } = first.surface else {
            return None;
        };
        if rest.is_empty()
            || frame != Plane::xy()
            || !matches!(lo.surface, Surface3D::Plane { .. })
            || !matches!(hi.surface, Surface3D::Plane { .. })
            || !rest.iter().all(|f| f.surface == first.surface)
        {
            return None;
        }
        let mut u = vec![0.];
        let mut z = vec![0.];
        for f in &b.faces[2..] {
            if f.domain.v.min == 0. {
                u.push(f.domain.u.max)
            }
            if f.domain.u.min == 0. {
                z.push(f.domain.v.max)
            }
        }
        if z.len() < 3
            || u.len() < 2
            || *u.last()? != TAU
            || (u.len() - 1).checked_mul(z.len() - 1)? != b.faces.len() - 2
        {
            return None;
        }
        Some(Self { r: radius, u, z })
    }
    pub fn build(&self, source: &BrepBodyV2, t: f64) -> R<BrepBodyV2> {
        let r = self.r;
        if !(r.is_finite() && r > t && t > 0.)
            || self
                .u
                .windows(2)
                .any(|w| !w[1].is_finite() || (w[1] - w[0]) * r <= t)
            || self
                .z
                .windows(2)
                .any(|w| !w[1].is_finite() || w[1] - w[0] <= t)
        {
            return Err(bad());
        }
        let mut b = primitives::Builder::new(source.id.clone(), source.placement)?;
        let n = self.u.len() - 1;
        let mut rings = vec![];
        let mut rails = vec![];
        let mut prior = vec![];
        let mut caps = vec![];
        for (j, &h) in self.z.iter().enumerate() {
            let fr = Plane {
                origin: Vec3::new(0., 0., h),
                ..Plane::xy()
            };
            let vertices: Vec<_> = self.u[..n]
                .iter()
                .map(|a| b.vertex(fr.point_at(r * a.cos(), r * a.sin())))
                .collect();
            if j > 0 {
                rails.push(
                    prior
                        .iter()
                        .zip(&vertices)
                        .map(|(&a, &c)| b.line(a, c))
                        .collect::<Vec<_>>(),
                )
            }
            let mut row = vec![];
            let mut boundary = vec![];
            for (i, pair) in self.u.windows(2).enumerate() {
                let angles = span(pair[0], pair[1]);
                let curve = if n == 1 {
                    Curve3D::Circle {
                        frame: fr,
                        radius: r,
                    }
                } else {
                    Curve3D::Arc {
                        frame: fr,
                        radius: r,
                        angles,
                    }
                };
                let edge = b.edge(vertices[i], vertices[(i + 1) % n], curve, angles);
                row.push(edge);
                if j == 0 || j == self.z.len() - 1 {
                    boundary.push((
                        edge,
                        if j == 0 { Reversed } else { Forward },
                        PCurve2D::Arc {
                            center: [0., 0.],
                            radius: r,
                            angles,
                            reversed: j == 0,
                        },
                    ));
                }
            }
            if !boundary.is_empty() {
                if j == 0 {
                    boundary.reverse()
                }
                caps.push((fr, boundary));
            }
            rings.push(row);
            prior = vertices;
        }
        for (i, (frame, edges)) in caps.into_iter().enumerate() {
            b.face(
                Surface3D::Plane { frame },
                SurfaceDomain {
                    u: span(-r, r),
                    v: span(-r, r),
                },
                if i == 0 { Reversed } else { Forward },
                edges,
            )
        }
        for (j, z) in self.z.windows(2).enumerate() {
            let (p, q) = (z[0], z[1]);
            for (i, u) in self.u.windows(2).enumerate() {
                let (a, c) = (u[0], u[1]);
                b.face(
                    Surface3D::Cylinder {
                        frame: Plane::xy(),
                        radius: r,
                    },
                    SurfaceDomain {
                        u: span(a, c),
                        v: span(p, q),
                    },
                    Forward,
                    [
                        (rings[j][i], Forward, line([a, p], [c, p])),
                        (rails[j][(i + 1) % n], Forward, line([c, p], [c, q])),
                        (rings[j + 1][i], Reversed, line([c, q], [a, q])),
                        (rails[j][i], Reversed, line([a, q], [a, p])),
                    ],
                );
            }
        }
        b.finish()
    }
}
