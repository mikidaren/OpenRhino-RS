//! Exact internal planar line-ring partition of a closed planar shell,
//! followed by local signed normal protrusion/recess. No mesh or sampled face.
use super::*;
fn qualified(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}
fn additions(b: &BrepBodyV2, result: &BrepBodyV2) -> TopologyEvolution {
    let mut evo = same_ids(b);
    let prior: BTreeSet<_> = evo
        .preserved
        .iter()
        .map(|r| r.from.entity.clone())
        .collect();
    let next = same_ids(result).preserved;
    let next_ids: BTreeSet<_> = next.iter().map(|r| r.to.entity.clone()).collect();
    evo.deleted = evo
        .preserved
        .iter()
        .filter_map(|r| (!next_ids.contains(&r.from.entity)).then_some(r.from.clone()))
        .collect();
    evo.preserved.retain(|r| next_ids.contains(&r.to.entity));
    evo.created = next
        .into_iter()
        .filter_map(|r| (!prior.contains(&r.to.entity)).then_some(r.to))
        .collect();

    evo
}
pub fn partition_rectangle(
    body: &BrepBodyV2,
    face: &FaceId,
    min: Uv,
    max: Uv,
    new_patch: FaceId,
    tolerance: f64,
) -> R<EditedBody> {
    if !tolerance.is_finite()
        || tolerance <= 0.
        || min.into_iter().chain(max).any(|x| !x.is_finite())
        || !(0..2).all(|i| diff(max[i], min[i]).lo > tolerance)
        || new_patch.0.is_empty()
        || new_patch.0.len() > 256
        || new_patch.0.chars().any(char::is_control)
    {
        return Err(parameter("partition", "invalid rectangle or fresh face ID"));
    }
    Graph::build(body, tolerance)?.require_planar_closed(body, OP)?;
    let fi = body
        .faces
        .iter()
        .position(|f| &f.id == face)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))?;
    let f = &body.faces[fi];
    let chart = Chart::new(f)?;
    let ix = Index::new(body);
    let mut uv = vec![
        [min[0], min[1]],
        [max[0], min[1]],
        [max[0], max[1]],
        [min[0], max[1]],
    ];
    if f.orientation == Orientation::Forward {
        uv.reverse();
    }
    ix.certifies_entry(f, chart, &uv, tolerance)?;
    let p = uv.iter().map(|&u| chart.lift(u)).collect::<R<Vec<_>>>()?;
    let prefix = format!("partition:{}:{}:", new_patch.0.len(), new_patch.0);
    let keys = choose_keys(&prefix, 4);
    let hole = LoopId(format!("{prefix}hole"));
    let rim = LoopId(format!("{prefix}patch"));
    let mut b = body.clone();
    b.faces[fi].inner_loops.push(hole.clone());
    b.loops.push(Loop {
        id: hole,
        coedges: keys.iter().map(|k| k.cp.clone()).collect(),
    });
    b.loops.push(Loop {
        id: rim.clone(),
        coedges: keys.iter().rev().map(|k| k.cq.clone()).collect(),
    });
    for i in 0..4 {
        let j = (i + 1) % 4;
        let k = &keys[i];
        b.vertices.push(Vertex {
            id: k.pv.clone(),
            position: p[i],
        });
        b.edges.push(line(&k.p, &k.pv, &keys[j].pv, p[i], p[j]));
        b.coedges.extend([
            use_line(&k.cp, &k.cq, &k.p, Orientation::Forward, uv[i], uv[j]),
            use_line(&k.cq, &k.cp, &k.p, Orientation::Reversed, uv[j], uv[i]),
        ]);
    }
    b.faces.push(Face {
        id: new_patch.clone(),
        surface: f.surface.clone(),
        domain: SurfaceDomain {
            u: ParameterRange {
                min: min[0],
                max: max[0],
            },
            v: ParameterRange {
                min: min[1],
                max: max[1],
            },
        },
        orientation: f.orientation,
        outer_loop: Some(rim),
        inner_loops: vec![],
    });
    b.shells[0].faces.push(new_patch.clone());
    validate::validate(&b, tolerance)?;
    let mut evolution = additions(body, &b);
    let source = qualified(body, TopologyId::Face(face.clone()));
    let target = qualified(body, TopologyId::Face(new_patch));
    evolution.preserved.retain(|r| r.from != source);
    evolution.created.retain(|r| r != &target);
    evolution.split.push(SplitTopology {
        from: source.clone(),
        into: vec![source, target],
    });
    Ok(EditedBody { body: b, evolution })
}

pub(in crate::brep::v2) fn try_push_pull_partition(
    body: &BrepBodyV2,
    face: &FaceId,
    d: f64,
    t: f64,
) -> R<Option<EditedBody>> {
    let Some(f) = body.faces.iter().find(|f| &f.id == face) else {
        return Ok(None);
    };
    let Some(rim) = f.outer_loop.as_ref() else {
        return Ok(None);
    };
    if !f.inner_loops.is_empty() {
        return Ok(None);
    };
    let Some(r) = body.loops.iter().find(|l| &l.id == rim) else {
        return Ok(None);
    };
    if r.coedges.len() != 4 {
        return Ok(None);
    };
    let ix = Index::new(body);
    let twins = r
        .coedges
        .iter()
        .map(|c| ix.uses.get(c).and_then(|u| u.twin.clone()))
        .collect::<Option<BTreeSet<_>>>();
    let Some(twins) = twins else { return Ok(None) };
    let Some((host, hole)) = body.faces.iter().filter(|h| h.id != f.id).find_map(|h| {
        h.inner_loops
            .iter()
            .filter_map(|l| ix.loops.get(l).copied())
            .find(|l| {
                l.coedges.len() == 4 && l.coedges.iter().cloned().collect::<BTreeSet<_>>() == twins
            })
            .map(|l| (h, l))
    }) else {
        return Ok(None);
    };
    Graph::build(body, t)?.require_planar_closed(body, OP)?;
    crate::brep::v2::edit::check_distance(d, t)?;
    let chart = Chart::new(host)?;
    let cap = Chart::new(f)?;
    if chart.n.0 != cap.n.0 || chart.n.1 != cap.n.1 || chart.p[chart.n.0] != cap.p[cap.n.0] {
        return Err(uncertain("partition supports differ"));
    }
    let mut p = vec![];
    let mut uv = vec![];
    for cid in &hole.coedges {
        let (a, _) = ix.endpoints(cid);
        p.push(a);
        uv.push(chart.project(a)?);
    }
    // Only actual rectangle partitions with four distinct cardinal corners.
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for u in &uv {
        for k in 0..2 {
            lo[k] = lo[k].min(u[k]);
            hi[k] = hi[k].max(u[k]);
        }
    }
    if !(lo[0] < hi[0] && lo[1] < hi[1])
        || uv.iter().enumerate().any(|(i, u)| {
            uv[..i].contains(u)
                || (0..2).any(|k| u[k] != lo[k] && u[k] != hi[k])
                || (u[0] == uv[(i + 1) % 4][0]) == (u[1] == uv[(i + 1) % 4][1])
        })
    {
        return Err(uncertain("partition boundary not rectangular"));
    }
    let mut host_outer = host.clone();
    host_outer.inner_loops.retain(|l| l != &hole.id);
    ix.certifies_entry(&host_outer, chart, &uv, t)?;
    let mut q = vec![];
    for &a in &p {
        let mut a = xyz(a);
        a[chart.n.0] = add(a[chart.n.0], chart.n.1 * d)?;
        q.push(vec(a));
    }
    let prism = p.iter().chain(&q).copied().collect::<Vec<_>>();
    // A negative push reaching a unique actual opposed face can make a
    // through opening. The old patch rim becomes that face's verified hole;
    // preserve its loop/coedge IDs and explicitly delete only the cap face.
    let mut exit = None;
    if d < 0. {
        for g in &body.faces {
            if g.id == host.id || g.id == f.id {
                continue;
            }
            let Ok(gchart) = Chart::new(g) else {
                continue;
            };
            if gchart.n.0 == chart.n.0
                && gchart.n.1 == -chart.n.1
                && gchart.p[chart.n.0] == xyz(q[0])[chart.n.0]
            {
                // Exact endpoint station and strict trimmed-region inclusion.
                let guv = q
                    .iter()
                    .map(|p| gchart.project(*p))
                    .collect::<R<Vec<_>>>()?;
                if ix.certifies_entry(g, gchart, &guv, t).is_ok() {
                    if exit.replace((g.id.clone(), gchart)).is_some() {
                        return Err(uncertain("ambiguous opposed exit face"));
                    }
                }
            }
        }
    }
    if let Some((ref exit_id, _)) = exit {
        // Exclude the selected cap from the swept prism's boundary test;
        // all unrelated source faces must still be provably separated.
        let mut transit = body.clone();
        transit.faces.retain(|g| g.id != f.id);
        prove_transit(&transit, &ix, &host.id, exit_id, &prism, t)?;
    } else {
        prove_transit(body, &ix, &host.id, face, &prism, t)?;
    }
    let mut cap_frame = frame(f, OP)?;
    let mut origin = xyz(cap_frame.origin);
    origin[chart.n.0] = add(origin[chart.n.0], chart.n.1 * d)?;
    cap_frame.origin = vec(origin);
    let direction = normal(f, OP)? * d.signum();
    let h = d.abs();
    let prefix = format!("push-partition:{}:{}:", face.0.len(), face.0);
    let keys = choose_keys(&prefix, 4);
    let mut b = body.clone();
    if let Some((ref exit_id, _)) = exit {
        b.faces
            .iter_mut()
            .find(|g| &g.id == exit_id)
            .unwrap()
            .inner_loops
            .push(rim.clone());
        b.faces.retain(|g| g.id != f.id);
        b.shells[0].faces.retain(|id| id != face);
    } else {
        b.faces.iter_mut().find(|g| g.id == f.id).unwrap().surface =
            Surface3D::Plane { frame: cap_frame };
    }
    for i in 0..4 {
        let j = (i + 1) % 4;
        let prev = (i + 3) % 4;
        let k = &keys[i];
        let c = ix.uses[&hole.coedges[i]];
        let old = &ix.edges[&c.edge];
        let av = if c.orientation == Orientation::Forward {
            &old.start
        } else {
            &old.end
        };
        b.vertices.push(Vertex {
            id: k.qv.clone(),
            position: q[i],
        });
        b.edges.push(line(&k.q, &k.qv, &keys[j].qv, q[i], q[j]));
        b.edges.push(line(&k.link, av, &k.qv, p[i], q[i]));
        let patch_cid = c.twin.as_ref().unwrap();
        let old_use = b.coedges.iter_mut().find(|u| &u.id == patch_cid).unwrap();
        old_use.edge = k.q.clone();
        old_use.orientation = Orientation::Reversed;
        if let Some((_, exit_chart)) = &exit {
            old_use.pcurve = PCurve2D::Line {
                start: exit_chart.project(q[j])?,
                end: exit_chart.project(q[i])?,
                domain: UNIT,
            };
        }
        old_use.twin = Some(k.jamb[2].clone());
        b.coedges.iter_mut().find(|u| u.id == c.id).unwrap().twin = Some(k.jamb[0].clone());
        let (wall, w) = jamb_frame(p[i], p[j], direction, t)?;
        let uvwall = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let reverse = if c.orientation == Orientation::Forward {
            Orientation::Reversed
        } else {
            Orientation::Forward
        };
        b.coedges.extend([
            use_line(&k.jamb[0], &c.id, &c.edge, reverse, uvwall[0], uvwall[1]),
            use_line(
                &k.jamb[1],
                &keys[prev].jamb[3],
                &k.link,
                Orientation::Forward,
                uvwall[1],
                uvwall[2],
            ),
            use_line(
                &k.jamb[2],
                patch_cid,
                &k.q,
                Orientation::Forward,
                uvwall[2],
                uvwall[3],
            ),
            use_line(
                &k.jamb[3],
                &keys[j].jamb[1],
                &keys[j].link,
                Orientation::Reversed,
                uvwall[3],
                uvwall[0],
            ),
        ]);
        b.loops.push(Loop {
            id: k.rim.clone(),
            coedges: k.jamb.to_vec(),
        });
        b.faces.push(Face {
            id: k.face.clone(),
            surface: Surface3D::Plane { frame: wall },
            domain: SurfaceDomain {
                u: ParameterRange { min: 0., max: w },
                v: ParameterRange { min: 0., max: h },
            },
            orientation: Orientation::Forward,
            outer_loop: Some(k.rim.clone()),
            inner_loops: vec![],
        });
        b.shells[0].faces.push(k.face.clone());
    }
    validate::validate(&b, t)?;
    Ok(Some(EditedBody {
        evolution: additions(body, &b),
        body: b,
    }))
}

/// Inset a verified rectangular face by a positive exact local distance,
/// splitting the result into a true selected interior face and outer ring.
pub fn inset_rectangle(
    body: &BrepBodyV2,
    face: &FaceId,
    distance: f64,
    new_patch: FaceId,
    t: f64,
) -> R<EditedBody> {
    if !distance.is_finite() || distance <= t {
        return Err(parameter(
            "inset",
            "positive distance exceeding tolerance required",
        ));
    }
    Graph::build(body, t)?.require_planar_closed(body, OP)?;
    let f = body
        .faces
        .iter()
        .find(|f| &f.id == face)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))?;
    if !f.inner_loops.is_empty() {
        return Err(unsupported(OP, "inset requires an unholed rectangle"));
    }
    let ix = Index::new(body);
    let chart = Chart::new(f)?;
    let rim = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| uncertain("missing rectangle boundary"))?;
    let ring = ix.loops[rim];
    if ring.coedges.len() != 4 {
        return Err(unsupported(OP, "inset requires four rectangle edges"));
    }
    let uv = ring
        .coedges
        .iter()
        .map(|cid| chart.project(ix.endpoints(cid).0))
        .collect::<R<Vec<_>>>()?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for u in &uv {
        for k in 0..2 {
            lo[k] = lo[k].min(u[k]);
            hi[k] = hi[k].max(u[k]);
        }
    }
    if !(lo[0] < hi[0] && lo[1] < hi[1])
        || uv.iter().enumerate().any(|(i, u)| {
            uv[..i].contains(u)
                || (0..2).any(|k| u[k] != lo[k] && u[k] != hi[k])
                || (u[0] == uv[(i + 1) % 4][0]) == (u[1] == uv[(i + 1) % 4][1])
        })
    {
        return Err(unsupported(
            OP,
            "inset requires a true rectangular source boundary",
        ));
    }
    partition_rectangle(
        body,
        face,
        [add(lo[0], distance)?, add(lo[1], distance)?],
        [add(hi[0], -distance)?, add(hi[1], -distance)?],
        new_patch,
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn genuine_partition_and_signed_push_pull() {
        let b = primitives::create_box(
            BodyId("stock".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            8.,
            6.,
            4.,
        )
        .unwrap();
        let id = FaceId("patch".into());
        let x = partition_rectangle(
            &b,
            &FaceId("f1".into()),
            [2., 2.],
            [6., 4.],
            id.clone(),
            1e-8,
        )
        .unwrap();
        assert_eq!(
            (
                x.body.faces.len(),
                x.body.vertices.len(),
                x.body.edges.len()
            ),
            (7, 12, 16)
        );
        assert_eq!(x.evolution.split.len(), 1);
        assert!((measure::volume_centroid(&x.body, 1e-8).unwrap().volume - 192.).abs() < 1e-8);
        for d in [1., -1.] {
            let p = crate::brep::v2::edit::push_pull_face(&x.body, &id, d, 1e-8).unwrap();
            assert_eq!(
                (
                    p.body.faces.len(),
                    p.body.vertices.len(),
                    p.body.edges.len()
                ),
                (11, 16, 24)
            );
            validate::validate(&p.body, 1e-8).unwrap();
            assert!(
                (measure::volume_centroid(&p.body, 1e-8).unwrap().volume - (192. + 8. * d)).abs()
                    < 1e-8
            );
        }
        let through = crate::brep::v2::edit::push_pull_face(&x.body, &id, -4., 1e-8).unwrap();
        assert_eq!(through.body.faces.len(), 10);
        assert!(through.body.faces.iter().all(|f| f.id != id));
        assert!(
            (measure::volume_centroid(&through.body, 1e-8)
                .unwrap()
                .volume
                - 160.)
                .abs()
                < 1e-8
        );
        assert_eq!(through.evolution.deleted.len(), 1);
        assert_eq!(
            through.evolution.deleted[0].entity,
            TopologyId::Face(id.clone())
        );
        assert!(crate::brep::v2::edit::push_pull_face(&x.body, &id, -5., 1e-8).is_err());
        assert!(partition_rectangle(
            &b,
            &FaceId("f1".into()),
            [0., 2.],
            [6., 4.],
            id.clone(),
            1e-8
        )
        .is_err());
        assert!(partition_rectangle(
            &b,
            &FaceId("f1".into()),
            [2., 2.],
            [6., 4.],
            FaceId("f0".into()),
            1e-8
        )
        .is_err());
        let inset =
            inset_rectangle(&b, &FaceId("f1".into()), 1., FaceId("inner".into()), 1e-8).unwrap();
        assert_eq!(inset.body.faces.len(), 7);
        assert!(
            inset_rectangle(&b, &FaceId("f1".into()), 3., FaceId("inner".into()), 1e-8).is_err()
        );
    }
}
