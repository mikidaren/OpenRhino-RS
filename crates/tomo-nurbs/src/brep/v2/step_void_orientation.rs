//! Orientation adapter shared by the bounded planar STEP writer and reader.
//! Does not decide shell roles or certify geometry/containment.
use super::{err, BrepBodyV2, Orientation, PCurve2D, ShellId, Surface3D, R};
use std::collections::{BTreeMap, BTreeSet};

fn reverse(sense: Orientation) -> Orientation {
    match sense {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Box,
    Convex,
    NestedPrism,
}

pub(super) fn orient_planar_void(body: &mut BrepBodyV2, void: &ShellId, convex: bool) -> R<()> {
    orient(
        body,
        void,
        if convex {
            Profile::Convex
        } else {
            Profile::Box
        },
    )
}

pub(super) fn orient_nested_prism_void(body: &mut BrepBodyV2, void: &ShellId) -> R<()> {
    orient(body, void, Profile::NestedPrism)
}

/// Reverse the actual directed boundary of one selected closed planar shell.
///
/// Native V2 faces point into the cavity. A STEP ORIENTED_CLOSED_SHELL with
/// orientation FALSE instead references an ordinary (outward) CLOSED_SHELL.
/// The same involution translates each way; the caller resolves the void
/// role and checks all geometry, and keeps this outward view out of public V2.
/// There is no rotation of loop starts, parameter remapping, or arithmetic.
fn orient(body: &mut BrepBodyV2, void: &ShellId, profile: Profile) -> R<()> {
    use super::ShellKind;

    // Prepare the whole edit first. In particular, stale/duplicated
    // references must not apply the reversal to a record twice.
    let (faces, loops, changes) = {
        let invalid = || err("invalid planar box cavity ownership for STEP orientation");
        let mut owners = body.shells.iter().filter(|shell| &shell.id == void);
        let shell = owners.next().ok_or_else(invalid)?;
        if owners.next().is_some()
            || shell.kind != ShellKind::Void
            || (if profile == Profile::Box {
                shell.faces.len() != 6
            } else {
                !(4..=64).contains(&shell.faces.len())
            })
        {
            return Err(invalid());
        }
        macro_rules! index {
            ($rows:expr) => {{
                let rows = &$rows;
                let map: BTreeMap<_, _> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| (&row.id, i))
                    .collect();
                if map.len() != rows.len() {
                    return Err(invalid());
                }
                map
            }};
        }
        let face_index = index!(body.faces);
        let loop_index = index!(body.loops);
        let coedge_index = index!(body.coedges);
        let mut faces = BTreeSet::new();
        let mut loops = BTreeSet::new();
        let mut changes = BTreeMap::new();
        let mut edges = BTreeSet::new();

        for id in &shell.faces {
            let f = *face_index.get(id).ok_or_else(invalid)?;
            let face = &body.faces[f];
            if !faces.insert(f)
                || !matches!(face.surface, Surface3D::Plane { .. })
                || (profile != Profile::NestedPrism && !face.inner_loops.is_empty())
            {
                return Err(invalid());
            }
            let outer = face.outer_loop.as_ref().ok_or_else(invalid)?;
            for lid in std::iter::once(outer).chain(&face.inner_loops) {
                let l = *loop_index.get(lid).ok_or_else(invalid)?;
                let ring = &body.loops[l];
                if !loops.insert(l)
                    || (if profile == Profile::Box {
                        ring.coedges.len() != 4
                    } else {
                        !(3..=64).contains(&ring.coedges.len())
                    })
                {
                    return Err(invalid());
                }
                for id in &ring.coedges {
                    let c = *coedge_index.get(id).ok_or_else(invalid)?;
                    let coedge = &body.coedges[c];
                    let PCurve2D::Line { start, end, domain } = coedge.pcurve else {
                        return Err(err(
                            "STEP cavity orientation requires straight chart segments",
                        ));
                    };
                    let replacement = PCurve2D::Line {
                        start: end,
                        end: start,
                        domain,
                    };
                    if changes.insert(c, replacement).is_some() {
                        return Err(invalid());
                    }
                    edges.insert(&coedge.edge);
                }
            }
        }

        if body.shells.iter().filter(|s| &s.id != void).any(|s| {
            s.faces
                .iter()
                .any(|id| face_index.get(id).is_some_and(|f| faces.contains(f)))
        }) || body
            .faces
            .iter()
            .enumerate()
            .filter(|(i, _)| !faces.contains(i))
            .any(|(_, f)| {
                f.outer_loop
                    .iter()
                    .chain(&f.inner_loops)
                    .any(|id| loop_index.get(id).is_some_and(|l| loops.contains(l)))
            })
            || body
                .loops
                .iter()
                .enumerate()
                .filter(|(i, _)| !loops.contains(i))
                .any(|(_, l)| {
                    l.coedges.iter().any(|id| {
                        coedge_index
                            .get(id)
                            .is_some_and(|c| changes.contains_key(c))
                    })
                })
            || body
                .coedges
                .iter()
                .enumerate()
                .any(|(i, c)| !changes.contains_key(&i) && edges.contains(&c.edge))
        {
            return Err(invalid());
        }

        if (profile == Profile::Box && edges.len() != 12) || edges.len() * 2 != changes.len() {
            return Err(invalid());
        }
        for &i in changes.keys() {
            let c = &body.coedges[i];
            let j = *coedge_index
                .get(c.twin.as_ref().ok_or_else(invalid)?)
                .ok_or_else(invalid)?;
            let twin = &body.coedges[j];
            if !changes.contains_key(&j)
                || twin.edge != c.edge
                || twin.twin.as_ref() != Some(&c.id)
                || twin.orientation == c.orientation
            {
                return Err(invalid());
            }
        }
        (faces, loops, changes)
    };

    for i in faces {
        let face = &mut body.faces[i];
        face.orientation = reverse(face.orientation);
    }
    for i in loops {
        body.loops[i].coedges.reverse();
    }
    for (i, replacement) in changes {
        let c = &mut body.coedges[i];
        c.orientation = reverse(c.orientation);
        c.pcurve = replacement;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{primitives::create_box, BodyId, RigidPlacement, ShellKind};
    use tomo_geom::{Plane, Vec3};

    fn box_as_void() -> BrepBodyV2 {
        // create_box gives the outward-oriented base shell. Mark its role as
        // the STEP void operand, which is still outward before translation.
        let mut body = create_box(
            BodyId("step-void-orientation-box".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.5,
            3.,
            2.5,
        )
        .unwrap();
        body.shells[0].kind = ShellKind::Void;
        body
    }

    #[test]
    fn step_void_orientation_reverses_actual_segments_and_restores_every_bit() {
        let mut body = box_as_void();
        // A signed zero compares equal geometrically but not on the wire.
        // Exact reversal moves the bit pattern rather than reprojecting UVs.
        let PCurve2D::Line { start, .. } = &mut body.coedges[0].pcurve else {
            panic!("expected straight chart segment");
        };
        assert_eq!(start[0], 0.);
        start[0] = -0.;
        let originally_outward = body.clone();
        let fixture_bits = serde_json::to_vec(&body).unwrap();
        let id = body.shells[0].id.clone();

        orient_planar_void(&mut body, &id, false).unwrap();
        assert_eq!(body.shells, originally_outward.shells);
        assert_eq!(body.edges, originally_outward.edges);
        assert_eq!(body.vertices, originally_outward.vertices);
        assert_eq!(body.placement, originally_outward.placement);

        let center = Vec3::new(1.25, 1.5, 1.25);
        for (before, after) in originally_outward.faces.iter().zip(&body.faces) {
            assert_eq!(before.id, after.id);
            assert_eq!(before.surface, after.surface);
            assert_eq!(before.domain, after.domain);
            assert_eq!(before.outer_loop, after.outer_loop);
            assert_eq!(before.inner_loops, after.inner_loops);
            let Surface3D::Plane { frame } = after.surface else {
                panic!("expected an analytic plane");
            };
            let n = |sense| {
                if sense == Orientation::Forward {
                    frame.normal
                } else {
                    -frame.normal
                }
            };
            assert!(n(before.orientation).dot(center - frame.origin) < 0.);
            assert!(n(after.orientation).dot(center - frame.origin) > 0.);

            let l = after.outer_loop.as_ref().unwrap();
            let old = originally_outward
                .loops
                .iter()
                .find(|r| &r.id == l)
                .unwrap();
            let new = body.loops.iter().find(|r| &r.id == l).unwrap();
            assert!(new.coedges.iter().eq(old.coedges.iter().rev()));

            let mut previous_end = None;
            let mut first_start = None;
            for cid in &new.coedges {
                let old = originally_outward
                    .coedges
                    .iter()
                    .find(|c| &c.id == cid)
                    .unwrap();
                let new = body.coedges.iter().find(|c| &c.id == cid).unwrap();
                assert_eq!(old.edge, new.edge);
                assert_eq!(old.twin, new.twin);
                assert_ne!(old.orientation, new.orientation);
                let (
                    PCurve2D::Line {
                        start: old_s,
                        end: old_e,
                        domain: old_d,
                    },
                    PCurve2D::Line {
                        start: new_s,
                        end: new_e,
                        domain: new_d,
                    },
                ) = (&old.pcurve, &new.pcurve)
                else {
                    panic!("expected straight chart segments")
                };
                assert_eq!(
                    ([old_s.map(f64::to_bits), old_e.map(f64::to_bits)], old_d),
                    ([new_e.map(f64::to_bits), new_s.map(f64::to_bits)], new_d),
                );
                let start = frame.point_at(new_s[0], new_s[1]);
                let end = frame.point_at(new_e[0], new_e[1]);
                let e = body.edges.iter().find(|e| e.id == new.edge).unwrap();
                let (a, b) = if new.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                let point = |id| body.vertices.iter().find(|v| &v.id == id).unwrap().position;
                assert_eq!((start, end), (point(a), point(b)));
                if let Some(p) = previous_end {
                    assert_eq!(p, start);
                }
                first_start.get_or_insert(start);
                previous_end = Some(end);
            }
            assert_eq!(first_start, previous_end);
        }

        orient_planar_void(&mut body, &id, false).unwrap();
        assert_eq!(body, originally_outward);
        assert_eq!(serde_json::to_vec(&body).unwrap(), fixture_bits);
    }

    #[test]
    fn step_void_orientation_rejects_alias_and_nonlinear_chart_before_any_write() {
        for mutation in [0, 1, 2, 3] {
            let mut body = box_as_void();
            let id = body.shells[0].id.clone();
            match mutation {
                0 => body.loops[5].coedges[3] = body.loops[5].coedges[2].clone(),
                1 => {
                    let mut foreign = body.shells[0].clone();
                    foreign.id.0.push_str("-other-owner");
                    foreign.kind = ShellKind::Outer;
                    body.shells.push(foreign);
                }
                2 => {
                    body.coedges.last_mut().unwrap().pcurve = PCurve2D::Arc {
                        center: [0., 0.],
                        radius: 1.,
                        angles: crate::brep::v2::ParameterRange { min: 0., max: 1. },
                        reversed: false,
                    };
                }
                3 => body.coedges.last_mut().unwrap().twin = None,
                _ => unreachable!(),
            }
            let before = serde_json::to_vec(&body).unwrap();
            assert!(matches!(
                orient_planar_void(&mut body, &id, false),
                Err(crate::brep::v2::BrepV2Error::UnsupportedInterchange(_)),
            ));
            assert_eq!(serde_json::to_vec(&body).unwrap(), before);
        }
    }
}
