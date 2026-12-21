//! Perpendicular exact sections of normal round-through-hole extrusions.
//! Reuse the structural exchange certificate; preserve actual half-wall
//! ownership and original vertical rail witnesses.
use super::*;
use std::f64::consts::PI;
fn edges<'a>(b: &'a BrepBodyV2, f: &Face) -> R<Vec<(&'a Coedge, &'a Edge)>> {
    let lid = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| bad("section owner loop missing"))?;
    uses(b, lid)
}
fn uses<'a>(b: &'a BrepBodyV2, lid: &LoopId) -> R<Vec<(&'a Coedge, &'a Edge)>> {
    let l = b
        .loops
        .iter()
        .find(|l| &l.id == lid)
        .ok_or_else(|| bad("section loop missing"))?;
    l.coedges
        .iter()
        .map(|cid| {
            let c = b
                .coedges
                .iter()
                .find(|c| &c.id == cid)
                .ok_or_else(|| bad("section coedge missing"))?;
            let e = b
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| bad("section edge missing"))?;
            Ok((c, e))
        })
        .collect()
}
pub(super) fn section(b: &BrepBodyV2, p: Plane, t: f64) -> R<Option<SectionResult>> {
    if !super::super::step_round_void_cert::round_void_profile(b) {
        return Ok(None);
    }
    if p.normal != Vec3::unit_z() || chart(p)?.axis_length_squared() != [1.; 3] {
        return Err(bad("round void section requires +Z unit chart"));
    }
    validate::validate(b, t)?;
    let caps = b
        .faces
        .iter()
        .filter(|f| !f.inner_loops.is_empty())
        .collect::<Vec<_>>();
    let [a, c] = caps.as_slice() else {
        return Err(bad("round void caps"));
    };
    let frame = |f: &Face| {
        if let Surface3D::Plane { frame } = f.surface {
            if frame.normal == Vec3::unit_z() {
                Ok(frame)
            } else {
                Err(bad("round void cap axis"))
            }
        } else {
            Err(bad("round void cap support"))
        }
    };
    let za = frame(a)?.origin.z;
    let zc = frame(c)?.origin.z;
    let (bottom, top, lo, hi) = if za < zc {
        (*a, *c, za, zc)
    } else {
        (*c, *a, zc, za)
    };
    if top.orientation != Orientation::Forward || bottom.orientation != Orientation::Reversed {
        return Err(bad("round void cap senses"));
    }
    let z = p.origin.z;
    if z < lo - t || z > hi + t {
        return Ok(Some(result(b, p, vec![], 0.)));
    }
    if z <= lo + t || z >= hi - t {
        return Err(deg("round void section cap contact"));
    }
    let owner = |e: &Edge| -> R<(&Face, Vec<EdgeId>)> {
        let found = b
            .faces
            .iter()
            .filter(|f| f.id != top.id && f.id != bottom.id)
            .filter_map(|f| {
                edges(b, f)
                    .ok()
                    .filter(|u| u.iter().any(|(_, x)| x.id == e.id))
                    .map(|u| (f, u))
            })
            .collect::<Vec<_>>();
        let [(f, u)] = found.as_slice() else {
            return Err(bad("round void wall ownership"));
        };
        let rails = u
            .iter()
            .filter_map(|(_, e)| {
                if let Curve3D::Line { start, end } = e.curve {
                    if start.x == end.x
                        && start.y == end.y
                        && start.z.min(end.z) == lo
                        && start.z.max(end.z) == hi
                    {
                        Some(e.id.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if rails.len() != 2 {
            return Err(bad("round void original rails"));
        }
        Ok((*f, rails))
    };
    let mut loops = vec![];
    let mut total = 0.;
    let ids = std::iter::once(
        top.outer_loop
            .as_ref()
            .ok_or_else(|| bad("round void outer"))?,
    )
    .chain(top.inner_loops.iter());
    for (li, lid) in ids.enumerate() {
        let u = uses(b, lid)?;
        let mut segments = vec![];
        let mut twice = D::ZERO;
        let mut circle = None::<(Vec3, f64)>;
        for (co, e) in u {
            let (f, rails) = owner(e)?;
            let curve = match e.curve {
                Curve3D::Line { start, end } if li == 0 && e.domain == UNIT => {
                    if start.z != hi || end.z != hi {
                        return Err(bad("round void line depth"));
                    }
                    let Surface3D::Plane { frame } = f.surface else {
                        return Err(bad("round void outer wall support"));
                    };
                    let n = frame.normal;
                    if ![
                        Vec3::unit_x(),
                        -Vec3::unit_x(),
                        Vec3::unit_y(),
                        -Vec3::unit_y(),
                    ]
                    .contains(&n)
                        || n.dot(start - frame.origin) != 0.
                        || n.dot(end - frame.origin) != 0.
                    {
                        return Err(bad("round void noncardinal wall"));
                    }
                    let a = Vec3::new(start.x, start.y, z);
                    let c = Vec3::new(end.x, end.y, z);
                    let x = D::from_f64(a.x)?
                        .mul(D::from_f64(c.y)?)?
                        .sub(D::from_f64(a.y)?.mul(D::from_f64(c.x)?)?)?;
                    twice = if co.orientation == Orientation::Forward {
                        twice.add(x)?
                    } else {
                        twice.sub(x)?
                    };
                    Curve3D::Line { start: a, end: c }
                }
                Curve3D::Arc {
                    frame: mut af,
                    radius,
                    angles,
                } if li > 0 => {
                    let Surface3D::ExtrudedSurface {
                        profile:
                            Curve3D::Arc {
                                frame: bf,
                                radius: br,
                                angles: ba,
                            },
                        displacement,
                    } = f.surface.clone()
                    else {
                        return Err(bad("round void arc wall support"));
                    };
                    if br != radius
                        || ba != angles
                        || af.origin.z != hi
                        || bf.origin.z != lo
                        || af.origin.x != bf.origin.x
                        || af.origin.y != bf.origin.y
                        || af.x_axis != bf.x_axis
                        || af.y_axis != bf.y_axis
                        || af.normal != bf.normal
                        || displacement.x != 0.
                        || displacement.y != 0.
                        || D::from_f64(bf.origin.z)?
                            .add(D::from_f64(displacement.z)?)?
                            .to_f64()?
                            != hi
                        || angles.max - angles.min != PI
                    {
                        return Err(bad("round void exact master translate"));
                    }
                    af.origin.z = z;
                    if circle
                        .replace((af.origin, radius))
                        .is_some_and(|v| v != (af.origin, radius))
                    {
                        return Err(bad("round void inconsistent hole conic"));
                    }
                    Curve3D::Arc {
                        frame: af,
                        radius,
                        angles,
                    }
                }
                _ => return Err(bad("round void section boundary unsupported")),
            };
            segments.push(SectionSegment {
                curve,
                domain: e.domain,
                orientation: co.orientation,
                face: f.id.clone(),
                source_edges: rails,
            });
        }
        let area = if li == 0 {
            if segments.len() != 4 {
                return Err(bad("round void outer rectangle"));
            }
            twice.to_f64()? * 0.5
        } else {
            if segments.len() != 2 {
                return Err(bad("round void half-wall count"));
            }
            let (_, r) = circle.ok_or_else(|| bad("round void radius"))?;
            -PI * r * r
        };
        if (li == 0 && area <= 0.) || (li > 0 && area >= 0.) || !area.is_finite() {
            return Err(bad("round void ring orientation"));
        }
        total += area;
        loops.push(SectionLoop {
            segments,
            signed_area_m2: area,
            nesting_depth: usize::from(li != 0),
        });
    }
    if !total.is_finite() || total <= 0. || total > 1e8 {
        return Err(bad("round void area budget"));
    }
    // Analytic cap loops and exact translated side masters define the section.
    Ok(Some(result(b, p, loops, total)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_round_void_section_with_curved_hatch() {
        use super::super::super::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let p = [[-10., -10.], [10., -10.], [10., 10.], [-10., 10.]];
        let b = create_extrude_profile(
            BodyId("round-void".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..4)
                    .map(|i| ProfileSegment::Line {
                        start: p[i],
                        end: p[(i + 1) % 4],
                    })
                    .collect(),
                holes: vec![vec![ProfileSegment::Arc {
                    center: [0., 0.],
                    radius: 5.,
                    start_angle: 0.,
                    sweep_angle: std::f64::consts::TAU,
                }]],
            },
            Vec3::new(0., 0., 4.),
            1e-9,
        )
        .unwrap();
        let s = section_body(
            &b,
            Plane {
                origin: Vec3::new(0., 0., 2.),
                ..Plane::xy()
            },
            1e-9,
        )
        .unwrap();
        assert_eq!(s.loops().len(), 2);
        assert!((s.area_m2() - (400. - 25. * PI)).abs() < 1e-9);
        let h = super::super::hatch::hatch_with_spec(
            &s,
            super::super::hatch::HatchSpec {
                spacing_m: 6.,
                phase_m: 3.,
                angle_deg: 0,
                cross: false,
            },
        )
        .unwrap();
        assert_eq!(h.len(), 6);
        assert_eq!(
            h.iter().map(|x| (x.end[0] - x.start[0]).abs()).sum::<f64>(),
            64.
        );
    }
}
