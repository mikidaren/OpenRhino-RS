//! Intersect a finite 3D stroke with an analytic circle in its native chart.
//! Keep unwrapped arc parameters, including intervals across the zero seam.
use super::*;
use crate::brep::v2::ParameterRange;
use std::f64::consts::TAU;
pub(super) struct Cut {
    pub id: EntityIdV2,
    frame: Plane,
    radius: f64,
    range: Option<ParameterRange>,
    hits: Vec<(f64, Vec3)>,
}
impl Cut {
    pub fn intersect(id: EntityIdV2, curve: &Curve3D, a: Vec3, b: Vec3) -> Option<Self> {
        let (frame, radius, range) = match *curve {
            Curve3D::Circle { frame, radius } => (frame, radius, None),
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => (frame, radius, Some(angles)),
            _ => return None,
        };
        let mut hits = vec![];
        let len = (b - a).length();
        let d = (b - a) * (1. / len);
        let offset = a - frame.origin;
        let z = offset.dot(frame.normal);
        let mut accept = |u: f64| {
            if u < -T || u > len + T {
                return;
            }
            let p = a + d * u.clamp(0., len);
            let q = p - frame.origin;
            let x = q.dot(frame.x_axis);
            let y = q.dot(frame.y_axis);
            if (x.hypot(y) - radius).abs().hypot(q.dot(frame.normal)) > T {
                return;
            }
            let base = range.map_or(0., |r| r.min);
            let mut angle = base + (y.atan2(x) - base).rem_euclid(TAU);
            if (base + TAU - angle) * radius <= T {
                angle = base
            }
            if let Some(r) = range {
                if (angle - r.max) * radius > T {
                    return;
                }
                if (angle - r.min) * radius <= T {
                    angle = r.min
                } else if (r.max - angle) * radius <= T {
                    angle = r.max
                }
            }
            hits.push((angle, p));
        };
        if z.abs() <= T && (b - frame.origin).dot(frame.normal).abs() <= T {
            let u = -offset.dot(d);
            let r = (offset + d * u).length();
            if (r - radius).abs() <= T {
                accept(u)
            } else if r < radius {
                let half = ((radius - r) * (radius + r)).sqrt();
                accept(u - half);
                accept(u + half);
            }
        } else if d.dot(frame.normal) != 0. {
            accept(-z / d.dot(frame.normal));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.dedup_by(|a, b| (a.1 - b.1).length() <= T);
        (!hits.is_empty()).then_some(Self {
            id,
            frame,
            radius,
            range,
            hits,
        })
    }
    pub fn points(&self) -> impl Iterator<Item = P> + '_ {
        self.hits.iter().map(|h| xyz(h.1))
    }
    fn region(&self, id: String, start: f64, end: f64) -> Result<KernelEntityV2> {
        let uv = |a: f64| [a.cos() * self.radius, a.sin() * self.radius];
        let profile = PlanarProfile {
            frame: self.frame,
            outer: vec![
                ProfileSegment::Arc {
                    center: [0., 0.],
                    radius: self.radius,
                    start_angle: start,
                    sweep_angle: end - start,
                },
                ProfileSegment::Line {
                    start: uv(end),
                    end: uv(start),
                },
            ],
            holes: vec![],
        };
        Ok(KernelEntityV2::Body {
            body: create_planar_srf(BodyId(id), &profile, T)?,
        })
    }
    pub fn apply(
        &self,
        g: &Graph,
        used: &mut BTreeSet<(usize, usize)>,
        created: &mut Vec<KernelEntityV2>,
        name: &impl Fn(usize) -> String,
    ) -> Result<bool> {
        let mut angles: Vec<_> = self.hits.iter().map(|h| h.0).collect();
        let mut chord = None;
        if let [(_, a), (_, b)] = self.hits.as_slice() {
            let same = |i: usize, p: Vec3| (v(g.pts[i]) - p).length() <= T;
            chord = g.stroke.iter().copied().find(|&(i, j)| {
                ((same(i, *a) && same(j, *b)) || (same(i, *b) && same(j, *a)))
                    && !used.contains(&(i, j))
            });
        }
        if let Some(r) = self.range {
            if angles[0] != r.min {
                angles.insert(0, r.min)
            }
            if *angles.last().unwrap() != r.max {
                angles.push(r.max)
            }
        } else {
            if angles.len() == 1 {
                return Ok(false);
            }
            angles.push(angles[0] + TAU);
        }
        if angles.len() == 2 && chord.is_none() {
            return Ok(false);
        }
        for pair in angles.windows(2) {
            let (min, max) = (pair[0], pair[1]);
            let id = name(created.len());
            if let Some(e) = chord.filter(|_| {
                self.range.is_none() || (min == self.hits[0].0 && max == self.hits[1].0)
            }) {
                created.push(self.region(id, min, max)?);
                used.insert(e);
            } else {
                created.push(KernelEntityV2::Curve {
                    id: EntityIdV2(id),
                    curve: Curve3D::Arc {
                        frame: self.frame,
                        radius: self.radius,
                        angles: ParameterRange { min, max },
                    },
                });
            }
        }
        Ok(true)
    }
}
