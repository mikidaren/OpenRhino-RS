//! Exact change of parameter chart between a quarter-circle master and a
//! separately authored, possibly reflected planar end-face basis.
//! The certificate is on the *entire directed curve*, not samples: start,
//! tangent and the circular center/radius determine its whole harmonic lift.
use crate::brep::v2::*;
use std::f64::consts::FRAC_PI_2 as Q;
use tomo_geom::{Plane, Vec3};

fn quadrant(f: Plane, v: Vec3) -> Option<u8> {
    [f.x_axis, f.y_axis, -f.x_axis, -f.y_axis]
        .iter()
        .position(|&a| a == v)
        .map(|i| i as u8)
}
/// The model-edge forward traversal can have a negative pcurve basis sense
/// even when the owning coedge uses it forward. Compute both independently.
pub(crate) fn end_chart(e: &Edge, s: &Surface3D, o: Orientation) -> Option<(PCurve2D, bool)> {
    let Surface3D::Plane { frame: p } = *s else {
        return None;
    };
    let Curve3D::Arc {
        frame: f,
        radius,
        angles,
    } = e.curve
    else {
        return None;
    };
    if angles != (ParameterRange { min: 0., max: Q })
        || e.domain != angles
        || !radius.is_finite()
        || radius <= 0.
    {
        return None;
    }
    let a = quadrant(p, f.x_axis)?;
    let z = quadrant(p, f.y_axis)?;
    let (low, reflection) = match (z + 4 - a) % 4 {
        1 => (a, false),
        3 => (z, true),
        _ => return None,
    };
    let cc = f.origin - p.origin;
    let center = [cc.dot(p.x_axis), cc.dot(p.y_axis)];
    if p.point_at(center[0], center[1]) != f.origin {
        return None;
    }
    let reversed = (o == Orientation::Reversed) ^ reflection;
    Some((
        PCurve2D::Arc {
            center,
            radius,
            angles: ParameterRange {
                min: f64::from(low) * Q,
                max: f64::from(low + 1) * Q,
            },
            reversed,
        },
        reflection,
    ))
}

/// Caller also runs native closed-shell validation (finite translated caps,
/// all pcurve-to-edge traces, twins, orientation and volume). In addition
/// require two truly translated circles and exact tangent supporting planes
/// on the two generator uses. Face order and persistent ID spelling do not
/// select what is accepted.
pub(crate) fn certified_normal_round(b: &BrepBodyV2) -> bool {
    if !matches!(&b.shells[..],[s] if s.kind==ShellKind::Outer) {
        return false;
    }
    let mut walls = b
        .faces
        .iter()
        .filter(|f| !matches!(f.surface, Surface3D::Plane { .. }));
    let Some(w) = walls.next() else { return false };
    if walls.next().is_some() || w.orientation != Orientation::Forward || !w.inner_loops.is_empty()
    {
        return false;
    }
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles,
        },
        displacement: d,
    } = w.surface
    else {
        return false;
    };
    let h = d.dot(frame.normal);
    if angles != (ParameterRange { min: 0., max: Q })
        || d != frame.normal * h
        || !(h.is_finite() && h > 0.)
        || w.domain
            != (SurfaceDomain {
                u: angles,
                v: ParameterRange { min: 0., max: 1. },
            })
    {
        return false;
    }
    let Some(lid) = &w.outer_loop else {
        return false;
    };
    let Some(r) = b.loops.iter().find(|l| &l.id == lid) else {
        return false;
    };
    if r.coedges.len() != 4 {
        return false;
    }
    let mut slots = [false; 4];
    for cid in &r.coedges {
        let Some(c) = b.coedges.iter().find(|c| &c.id == cid) else {
            return false;
        };
        let Some(twin) = c
            .twin
            .as_ref()
            .and_then(|id| b.coedges.iter().find(|c| &c.id == id))
        else {
            return false;
        };
        let Some(e) = b.edges.iter().find(|e| e.id == c.edge) else {
            return false;
        };
        let Some(face) = b.faces.iter().find(|f| {
            f.outer_loop.iter().chain(&f.inner_loops).any(|lid| {
                b.loops
                    .iter()
                    .find(|l| &l.id == lid)
                    .is_some_and(|l| l.coedges.contains(&twin.id))
            })
        }) else {
            return false;
        };
        let Surface3D::Plane { frame: p } = face.surface else {
            return false;
        };
        let outward = if face.orientation == Orientation::Forward {
            p.normal
        } else {
            -p.normal
        };
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return false;
        };
        let (a, z) = if c.orientation == Orientation::Forward {
            (start, end)
        } else {
            (end, start)
        };
        let slot = if a[1] == z[1] && a[0] == 0. && z[0] == Q && (a[1] == 0. || a[1] == 1.) {
            let top = a[1] == 1.;
            let center = frame.origin + d * a[1];
            let Curve3D::Arc {
                frame: ef,
                radius: er,
                angles: ea,
            } = e.curve
            else {
                return false;
            };
            if ef
                != (Plane {
                    origin: center,
                    ..frame
                })
                || er != radius
                || ea != angles
                || outward != if top { frame.normal } else { -frame.normal }
                || end_chart(e, &face.surface, twin.orientation)
                    .is_none_or(|(pc, _)| pc != twin.pcurve)
            {
                return false;
            }
            if top {
                2
            } else {
                0
            }
        } else if a[0] == z[0] && a[1] == 0. && z[1] == 1. && (a[0] == 0. || a[0] == Q) {
            let high = a[0] == Q;
            let dir = if high { frame.y_axis } else { frame.x_axis };
            let onset = frame.origin + dir * radius;
            if outward != dir
                || (onset - p.origin).dot(outward) != 0.
                || e.curve
                    != (Curve3D::Line {
                        start: onset,
                        end: onset + d,
                    })
            {
                return false;
            }
            if high {
                1
            } else {
                3
            }
        } else {
            return false;
        };
        if std::mem::replace(&mut slots[slot], true) {
            return false;
        }
    }
    slots.into_iter().all(|v| v)
}
