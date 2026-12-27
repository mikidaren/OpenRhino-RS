//! Partition a complete circular extrusion by a straight generator.
//! The original periodic seam becomes a shared rail. Each wall is an
//! exact trimmed circular arc swept along the cylinder axis.
use super::*;
use std::f64::consts::TAU;
use sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use tomo_geom::{Plane, Vec3};

pub struct CircularWall<'a> {
    source: &'a BrepBodyV2,
    frame: Plane,
    r: f64,
    h: f64,
    caps: [&'a FaceId; 2],
    sectors: Vec<(f64, &'a FaceId)>,
}

impl<'a> CircularWall<'a> {
    /// Read a validated solid. A partial, perforated or oblique sweep
    /// cannot be rebuilt from an unbroken disk.
    pub fn read(b: &'a BrepBodyV2) -> Option<Self> {
        if b.shells.len() != 1
            || b.shells[0].kind != ShellKind::Outer
            || b.faces.iter().any(|f| !f.inner_loops.is_empty())
        {
            return None;
        }
        let mut caps = [None, None];
        let mut spans = vec![];
        let mut support = None;
        for f in &b.faces {
            let (frame, r, h, u, v) = match &f.surface {
                Surface3D::Plane { frame } => {
                    let index = usize::from(f.orientation == Orientation::Forward);
                    if caps[index].replace((frame, &f.id)).is_some() {
                        return None;
                    }
                    continue;
                }
                Surface3D::Cylinder { frame, radius }
                    if f.domain.v.min == 0. && b.faces.len() == 3 =>
                {
                    (
                        *frame,
                        *radius,
                        f.domain.v.max,
                        f.domain.u.min,
                        f.domain.u.max,
                    )
                }
                Surface3D::ExtrudedSurface {
                    profile:
                        Curve3D::Arc {
                            frame,
                            radius,
                            angles,
                        },
                    displacement,
                } if displacement.x == 0.
                    && displacement.y == 0.
                    && displacement.z > 0.
                    && f.domain.u == *angles
                    && f.domain.v.min == 0.
                    && f.domain.v.max == 1. =>
                {
                    (*frame, *radius, displacement.z, angles.min, angles.max)
                }
                _ => return None,
            };
            if frame != Plane::xy()
                || f.orientation != Orientation::Forward
                || support
                    .replace((frame, r, h))
                    .is_some_and(|s| s != (frame, r, h))
            {
                return None;
            }
            spans.push((u, v, &f.id));
        }
        let (frame, r, h) = support?;
        let (base, lo) = caps[0]?;
        let (top, hi) = caps[1]?;
        if *base != frame
            || *top
                != (Plane {
                    origin: Vec3::new(0., 0., h),
                    ..frame
                })
        {
            return None;
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = 0.;
        let mut sectors = vec![];
        for (u, v, id) in spans {
            if (u - end).abs() > 16. * f64::EPSILON {
                return None;
            }
            sectors.push((u, id));
            end = v;
        }
        if (end - TAU).abs() > 16. * f64::EPSILON {
            return None;
        }
        Some(Self {
            source: b,
            frame,
            r,
            h,
            caps: [lo, hi],
            sectors,
        })
    }
    pub fn bounds(&self) -> [Vec3; 2] {
        [Vec3::new(0., 0., 0.), Vec3::new(0., 0., self.h)]
    }
    pub fn radius(&self) -> f64 {
        self.r
    }
    /// In body space, return the periodic parameter only for a full rail.
    pub fn generator(&self, mut a: Vec3, mut b: Vec3, t: f64) -> Option<f64> {
        if a.z > b.z {
            std::mem::swap(&mut a, &mut b)
        }
        let u = a.y.atan2(a.x).rem_euclid(TAU);
        let p = Vec3::new(self.r * u.cos(), self.r * u.sin(), 0.);
        ((p - a).length() <= t && (p + Vec3::new(0., 0., self.h) - b).length() <= t).then_some(u)
    }
    pub fn split(
        &self,
        u: f64,
        prefix: &str,
        t: f64,
    ) -> Result<Option<(BrepBodyV2, FaceId, FaceId)>, BrepV2Error> {
        if !u.is_finite() || !t.is_finite() || t <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "cylinder split",
                reason: "Expected a finite angle and positive finite tolerance".into(),
            });
        }
        let source = self.source;
        let u = u.rem_euclid(TAU);
        let mut angles: Vec<_> = self.sectors.iter().map(|s| s.0).collect();
        angles.push(TAU);
        if angles.iter().any(|&v| (v - u).abs() * self.r <= t) {
            return Ok(None);
        }
        let i = angles.partition_point(|&v| v < u);
        let parent = self.sectors[i - 1].1.clone();
        angles.insert(i, u);
        let outer = angles
            .windows(2)
            .map(|pair| ProfileSegment::Arc {
                center: [0., 0.],
                radius: self.r,
                start_angle: pair[0],
                sweep_angle: pair[1] - pair[0],
            })
            .collect();
        let profile = PlanarProfile {
            frame: self.frame,
            outer,
            holes: vec![],
        };
        let mut out =
            create_extrude_profile(source.id.clone(), &profile, Vec3::new(0., 0., self.h), t)?;
        out.placement = source.placement;
        // Namespace the new trim graph, retaining cap, shell and existing
        // sector identities even when a new angle sorts before an old one.
        boolean::level_graph_cylinder::rename(&mut out, &format!("{prefix}:"));
        let child = out.faces[2 + i].id.clone();
        let mut names = std::collections::BTreeMap::new();
        let mut old = self
            .caps
            .iter()
            .copied()
            .chain(self.sectors.iter().map(|s| s.1));
        for (j, f) in out.faces.iter_mut().enumerate() {
            if j == 2 + i {
                continue;
            }
            let id = old.next().unwrap().clone();
            names.insert(f.id.clone(), id.clone());
            f.id = id;
        }
        out.shells[0].id = source.shells[0].id.clone();
        for f in &mut out.shells[0].faces {
            if let Some(id) = names.get(f) {
                *f = id.clone()
            }
        }
        validate::validate(&out, t)?;
        Ok(Some((out, parent, child)))
    }
}
