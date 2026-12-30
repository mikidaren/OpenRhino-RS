use super::super::{
    measure::measure,
    primitives::create_cylinder,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use super::*;

const TOL: f64 = 1e-9;

fn prism(displacement: Vec3) -> BrepBodyV2 {
    let points = [[0., 0.], [4., 0.], [1., 3.]];
    create_extrude_profile(
        BodyId("independent-triangle".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..points.len())
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % points.len()],
                })
                .collect(),
            holes: vec![],
        },
        displacement,
        TOL,
    )
    .unwrap()
}

fn horizontal_face(body: &BrepBodyV2, z: f64) -> FaceId {
    body.faces
        .iter()
        .find_map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            (frame.origin.z == z && frame.normal.z.abs() == 1.).then(|| f.id.clone())
        })
        .unwrap()
}

fn record(body: &BrepBodyV2, id: &VertexId) -> Vec3 {
    body.vertices.iter().find(|v| &v.id == id).unwrap().position
}

fn preserved(body: &BrepBodyV2, edited: &EditedBody) {
    let evolution = &edited.evolution;
    assert!(evolution.created.is_empty());
    assert!(evolution.deleted.is_empty());
    assert!(evolution.split.is_empty());
    assert!(evolution.merged.is_empty());
    assert!(evolution
        .preserved
        .iter()
        .all(|p| p.from.body == body.id && p.from == p.to));
    assert_eq!(
        evolution.preserved.len(),
        1 + body.shells.len()
            + body.faces.len()
            + body.loops.len()
            + body.coedges.len()
            + body.edges.len()
            + body.vertices.len()
    );
    assert_eq!(edited.body.placement, body.placement);
    assert_eq!(edited.body.shells, body.shells);
    assert_eq!(edited.body.loops, body.loops);
    let wire = serde_json::to_string(&edited.body).unwrap();
    assert_eq!(
        super::super::migrate::decode_v2_json(&wire).unwrap(),
        edited.body
    );
}

#[test]
fn planar_support_push_pull_moves_a_nonbox_face_and_preserves_history_handles() {
    let mut body = prism(Vec3::new(0., 0., 2.));
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(32., -8., 4.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let face = horizontal_face(&body, 2.);
    let after = push_pull_face(&body, &face, 1., TOL).unwrap();
    preserved(&body, &after);
    let bottom = horizontal_face(&body, 0.);
    assert_eq!(
        body.faces.iter().find(|f| f.id == bottom),
        after.body.faces.iter().find(|f| f.id == bottom)
    );
    for p in &body.vertices {
        let expected = if p.position.z == 2. {
            p.position + Vec3::unit_z()
        } else {
            p.position
        };
        assert_eq!(record(&after.body, &p.id), expected);
    }
    let m = measure(&after.body).unwrap();
    assert!((m.volume - 18.).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(33.5, -8. + 5. / 3., 5.)) < 1e-10);
    let restored = push_pull_face(&after.body, &face, -1., TOL).unwrap();
    assert_eq!(restored.body.vertices, body.vertices);
    assert_eq!(restored.evolution, after.evolution);
}

#[test]
fn planar_support_offset_retrims_skew_walls_instead_of_approximating_push_pull() {
    let body = prism(Vec3::new(1., 0., 2.));
    let snapshot = body.clone();
    let face = horizontal_face(&body, 2.);
    let after = offset_face(&body, &face, 1., TOL).unwrap();
    preserved(&body, &after);
    for p in &body.vertices {
        let expected = if p.position.z == 2. {
            p.position + Vec3::new(0.5, 0., 1.)
        } else {
            p.position
        };
        assert!(record(&after.body, &p.id).distance(expected) < 1e-12);
    }
    let m = measure(&after.body).unwrap();
    assert!((m.volume - 18.).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(29. / 12., 1., 1.5)) < 1e-10);
    assert!(matches!(
        push_pull_face(&body, &face, 1., TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: PUSH_PULL, reason })
            if reason == "requested rigid translation conflicts with adjacent support constraints"
    ));
    assert_eq!(body, snapshot);
}

#[test]
fn planar_support_edge_drag_keeps_the_fixed_third_planes_and_edge_id() {
    let body = prism(Vec3::new(0., 0., 2.));
    let edge = body
        .edges
        .iter()
        .find(|e| {
            [&e.start, &e.end].into_iter().all(|id| {
                let p = record(&body, id);
                p.x == 0. && p.y == 0.
            })
        })
        .unwrap();
    let d = Vec3::new(-0.5, -0.5, 0.);
    let out = move_edge(&body, &edge.id, d, TOL).unwrap();
    preserved(&body, &out);
    for id in [&edge.start, &edge.end] {
        assert!(record(&out.body, id).distance(record(&body, id) + d) < 1e-12);
    }
    assert!((measure(&out.body).unwrap().volume - 75. / 4.).abs() < 1e-10);
    for bad in [Vec3::unit_z(), Vec3::new(-0.5, -0.5, 0.25)] {
        assert!(matches!(
            move_edge(&body, &edge.id, bad, TOL),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: MOVE_EDGE,
                ..
            })
        ));
    }
}

#[test]
fn planar_support_wrong_ids_and_collapses_are_typed_and_transactional() {
    let body = prism(Vec3::new(0., 0., 2.));
    let snapshot = body.clone();
    let missing = FaceId("missing".into());
    assert!(matches!(offset_face(&body, &missing, 1., TOL),
        Err(BrepV2Error::MissingReference(TopologyId::Face(id))) if id == missing));
    let top = horizontal_face(&body, 2.);
    assert!(matches!(
        offset_face(&body, &top, -2., TOL),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: OFFSET,
            ..
        })
    ));
    assert_eq!(body, snapshot);

    let cylinder = create_cylinder(
        BodyId("analytic-cap-offset".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    let cylinder_snapshot = cylinder.clone();
    let top = horizontal_face(&cylinder, 2.);
    let after = offset_face(&cylinder, &top, 1., TOL).unwrap();
    preserved(&cylinder, &after);
    // Independent primitive construction: same analytic radius, unchanged
    // base, extended generator, exact top and complete original topology IDs.
    let expected = create_cylinder(cylinder.id.clone(), cylinder.placement, 1., 3.).unwrap();
    assert_eq!(after.body, expected);
    assert_eq!(horizontal_face(&after.body, 3.), top);
    let mass = measure(&after.body).unwrap();
    assert!((mass.volume - 3. * std::f64::consts::PI).abs() < 1e-12);
    assert!((mass.area - 8. * std::f64::consts::PI).abs() < 1e-12);
    assert!(mass.centroid.distance(Vec3::new(0., 0., 1.5)) < 1e-12);
    assert!(matches!(
        offset_face(&cylinder, &top, -2., TOL),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: OFFSET,
            ..
        })
    ));
    assert_eq!(cylinder, cylinder_snapshot);
}

fn open_at(mut body: BrepBodyV2, omit: &[FaceId]) -> BrepBodyV2 {
    let rings = body
        .faces
        .iter()
        .filter(|f| omit.contains(&f.id))
        .flat_map(|f| f.outer_loop.iter().chain(&f.inner_loops))
        .cloned()
        .collect::<BTreeSet<_>>();
    let removed = body
        .loops
        .iter()
        .filter(|r| rings.contains(&r.id))
        .flat_map(|r| r.coedges.iter())
        .cloned()
        .collect::<BTreeSet<_>>();
    body.faces.retain(|f| !omit.contains(&f.id));
    body.loops.retain(|r| !rings.contains(&r.id));
    body.coedges.retain(|c| !removed.contains(&c.id));
    for c in &mut body.coedges {
        if c.twin.as_ref().is_some_and(|id| removed.contains(id)) {
            c.twin = None;
        }
    }
    body.shells[0].kind = ShellKind::Open;
    body.shells[0].faces.retain(|id| !omit.contains(id));
    super::super::validate::validate(&body, TOL).unwrap();
    body
}

#[test]
fn planar_cap_constructs_oblique_face_from_the_same_owned_free_cycle() {
    let closed = prism(Vec3::new(0., 0., 2.));
    let slanted = closed
        .faces
        .iter()
        .find_map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            (frame.normal.x != 0. && frame.normal.y != 0.).then(|| f.id.clone())
        })
        .unwrap();
    let open = open_at(closed, &[slanted]);
    let free: Vec<_> = open
        .coedges
        .iter()
        .filter(|c| c.twin.is_none())
        .map(|c| &c.edge)
        .collect();
    assert_eq!(free.len(), 4);
    let cap_id = FaceId("session-created-cap".into());
    let edited = cap(&open, free[0], cap_id.clone(), TOL).unwrap();
    assert_eq!(edited, cap(&open, free[2], cap_id.clone(), TOL).unwrap());
    assert_eq!(edited.body.shells[0].kind, ShellKind::Outer);
    assert_eq!(edited.body.edges, open.edges);
    assert_eq!(edited.body.vertices, open.vertices);
    assert_eq!(edited.body.placement, open.placement);
    assert!(edited.body.coedges.iter().all(|c| c.twin.is_some()));
    assert_eq!(edited.evolution.created.len(), 6); // face, loop, four reciprocal uses
    assert!(edited
        .evolution
        .created
        .iter()
        .any(|r| r.entity == TopologyId::Face(cap_id.clone())));
    assert_eq!(edited.evolution.preserved, same_ids(&open).preserved);
    let m = measure(&edited.body).unwrap();
    assert!((m.volume - 12.).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(5. / 3., 1., 1.)) < 1e-10);
}

#[test]
fn planar_cap_refuses_two_free_cycles_and_an_exact_nonplanar_cycle() {
    let body = prism(Vec3::new(0., 0., 2.));
    let (bottom, top) = (horizontal_face(&body, 0.), horizontal_face(&body, 2.));
    let two = open_at(body, &[bottom, top]);
    let seed = &two.coedges.iter().find(|c| c.twin.is_none()).unwrap().edge;
    assert!(matches!(
        cap(&two, seed, FaceId("cap".into()), TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: CAP, reason })
            if reason == "the selected cap must own every edge of one free cycle"
    ));

    // Four top vertices, of which one departs by an exactly representable
    // amount below normal model tolerance; the vertical side planes stay
    // fixed. Native open-shell validation is not an exact cap-plane proof.
    let points = [[0., 0.], [4., 0.], [3., 3.], [1., 3.]];
    let base = create_extrude_profile(
        BodyId("nonplanar-free-cycle".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 2.),
        TOL,
    )
    .unwrap();
    let top = horizontal_face(&base, 2.);
    let mut skew = open_at(base, &[top]);
    let graph = Graph::build(&skew, TOL).unwrap();
    let v = skew
        .vertices
        .iter_mut()
        .find(|v| v.position == Vec3::new(0., 0., 2.))
        .unwrap();
    v.position.z += 2f64.powi(-40);
    let moved = v.id.clone();
    for e in &mut skew.edges {
        if e.start == moved || e.end == moved {
            e.curve = Curve3D::Line {
                start: skew.vertices[graph.vertices[&e.start]].position,
                end: skew.vertices[graph.vertices[&e.end]].position,
            };
        }
    }
    for f in &skew.faces {
        let plane = frame(f, CAP).unwrap();
        for lid in f.outer_loop.iter().chain(&f.inner_loops) {
            for id in &skew.loops[graph.loops[lid]].coedges {
                let c = &mut skew.coedges[graph.coedges[id]];
                let e = &skew.edges[graph.edges[&c.edge]];
                let (a, z) = directed_edge(e, c.orientation);
                c.pcurve = PCurve2D::Line {
                    start: projected(plane, skew.vertices[graph.vertices[a]].position, TOL, CAP)
                        .unwrap(),
                    end: projected(plane, skew.vertices[graph.vertices[z]].position, TOL, CAP)
                        .unwrap(),
                    domain: UNIT,
                };
            }
        }
    }
    super::super::validate::validate(&skew, TOL).unwrap();
    let seed = &skew.coedges.iter().find(|c| c.twin.is_none()).unwrap().edge;
    let snapshot = skew.clone();
    assert!(matches!(
        cap(&skew, seed, FaceId("cap".into()), TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: CAP, reason })
            if reason == "one free cycle must be exactly coplanar"
    ));
    assert_eq!(skew, snapshot);
}

fn oblique_cut(origin_x: f64) -> Plane {
    let s = 0.5f64.sqrt();
    Plane {
        origin: Vec3::new(origin_x, 0., 0.),
        x_axis: Vec3::new(s, 0., -s),
        y_axis: Vec3::unit_y(),
        normal: Vec3::new(s, 0., s),
    }
}

fn split_names() -> (BodyId, BodyId, FaceId) {
    (
        BodyId("negative".into()),
        BodyId("positive".into()),
        FaceId("section".into()),
    )
}

#[test]
fn planar_split_oblique_nonbox_conserves_volume_and_body_qualified_lineage() {
    let mut body = prism(Vec3::new(0., 0., 2.));
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(32., -8., 4.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let snapshot = body.clone();
    // The section x+z=5/2 crosses five actual edges of this triangular prism.
    // Integral of width(x) times clamp(5/2-x,0,2) gives 11/2 below the cut.
    let (n, p, section) = split_names();
    let out = split_plane(
        &body,
        oblique_cut(2.5),
        n.clone(),
        p.clone(),
        section.clone(),
        TOL,
    )
    .unwrap();
    assert_eq!(body, snapshot);
    assert_eq!(out.negative.id, n);
    assert_eq!(out.positive.id, p);
    for (half, sign) in [(&out.negative, -1.), (&out.positive, 1.)] {
        assert!(half
            .vertices
            .iter()
            .all(|v| sign * (v.position.x + v.position.z - 2.5) >= 0.));
        assert_eq!(half.placement, body.placement);
        assert_eq!(half.shells[0].kind, ShellKind::Outer);
        assert_eq!(
            (
                half.vertices.len(),
                half.edges.len(),
                half.coedges.len(),
                half.faces.len()
            ),
            (8, 12, 24, 6)
        );
        assert!(half.coedges.iter().all(|c| c.twin.is_some()));
        let cap = half.faces.iter().find(|f| f.id == section).unwrap();
        let Surface3D::Plane { frame } = cap.surface else {
            panic!("section is not analytic");
        };
        assert_eq!(frame.normal.x.abs(), frame.normal.z.abs());
        assert!(frame.normal.x.abs() > 0.5 && frame.normal.y == 0.);
        assert!(sign * frame.normal.dot(oblique_cut(2.5).normal) < 0.);
        let ring = half
            .loops
            .iter()
            .find(|r| Some(&r.id) == cap.outer_loop.as_ref())
            .unwrap();
        for id in &ring.coedges {
            let c = half.coedges.iter().find(|c| &c.id == id).unwrap();
            let e = half.edges.iter().find(|e| e.id == c.edge).unwrap();
            for endpoint in [&e.start, &e.end] {
                let q = record(half, endpoint);
                assert_eq!(q.x + q.z, 2.5);
            }
        }
        let as_json = serde_json::to_string(half).unwrap();
        assert_eq!(
            super::super::migrate::decode_v2_json(&as_json).unwrap(),
            *half
        );
    }
    let mut reordered = body.clone();
    reordered.faces.reverse();
    reordered.loops.reverse();
    reordered.coedges.reverse();
    reordered.edges.reverse();
    reordered.vertices.reverse();
    assert_eq!(
        split_plane(
            &reordered,
            oblique_cut(2.5),
            n.clone(),
            p.clone(),
            section.clone(),
            TOL
        )
        .unwrap(),
        out
    );
    let vn = measure(&out.negative).unwrap().volume;
    let vp = measure(&out.positive).unwrap().volume;
    assert!(
        (vn - 5.5).abs() < 1e-10 && (vp - 6.5).abs() < 1e-10,
        "{vn}, {vp}"
    );
    assert!((vn + vp - measure(&body).unwrap().volume).abs() < 1e-10);

    let e = &out.evolution;
    assert!(e.deleted.is_empty() && e.merged.is_empty());
    assert_eq!(
        e.preserved.len() + e.split.len(),
        same_ids(&body).preserved.len()
    );
    assert!(e
        .preserved
        .iter()
        .all(|r| r.from.body == body.id && r.from.entity == r.to.entity));
    assert!(e.split.iter().all(|r| r.from.body == body.id
        && r.into.len() == 2
        && r.into[0].body == n
        && r.into[1].body == p));
    assert_eq!(
        e.split
            .iter()
            .filter(|r| matches!(r.from.entity, TopologyId::Edge(_)))
            .count(),
        5
    );
    assert_eq!(
        e.split
            .iter()
            .filter(|r| matches!(r.from.entity, TopologyId::Face(_)))
            .count(),
        5
    );
    assert_eq!(
        e.created
            .iter()
            .filter(|r| r.entity == TopologyId::Face(section.clone()))
            .count(),
        2
    );
}

#[test]
fn planar_split_rejects_near_or_outside_planes_and_nonrepresentable_crossings() {
    let body = prism(Vec3::new(0., 0., 2.));
    let snapshot = body.clone();
    let attempt = |plane| {
        let (n, p, section) = split_names();
        split_plane(&body, plane, n, p, section, TOL)
    };
    for offset in [2., 2. + 2f64.powi(-40)] {
        assert!(matches!(
            attempt(oblique_cut(offset)),
            Err(BrepV2Error::UnsupportedDegeneracy { operation: SPLIT, reason })
                if reason == "cut meets or is unresolved near an existing vertex"
        ));
    }
    assert!(matches!(
        attempt(oblique_cut(9.)),
        Err(BrepV2Error::UnsupportedGeometry { operation: SPLIT, reason })
            if reason == "cut does not strictly separate material into two sides"
    ));
    // On the bottom X rail this plane requires x=0.8 / 0.6 exact
    // in binary64. That quotient has no exact dyadic representation.
    let inexact = Plane {
        origin: Vec3::new(0., 0., 1.),
        x_axis: Vec3::new(0.8, 0., -0.6),
        y_axis: Vec3::unit_y(),
        normal: Vec3::new(0.6, 0., 0.8),
    };
    assert!(matches!(
        attempt(inexact),
        Err(BrepV2Error::UnsupportedDegeneracy { operation: SPLIT, reason })
            if reason == "line/plane crossing has no certified exact binary64 witness"
    ));
    assert_eq!(body, snapshot);
}

#[test]
fn diagonal_cut_certifies_the_point_not_the_non_dyadic_parameter() {
    // First cut of a native three-rail chamfer at the origin of a box.
    // Its exact z-coordinate is the stored setback, but the quotient
    // setback / edge_length has an odd denominator.
    let setback = 0.18275279184621257;
    let a = Vec3::zero();
    let z = Vec3::new(0., 0., 2.8611203325718124);
    let s = 1. / 2f64.sqrt();
    let cut = Plane {
        origin: Vec3::new(setback, 0., 0.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::new(s, 0., -s),
        normal: Vec3::new(-s, 0., -s),
    };
    use super::super::projection::Dyadic;
    assert!(Dyadic::from_f64(setback)
        .unwrap()
        .div_exact(Dyadic::from_f64(z.z).unwrap())
        .is_err());
    let da = split_signed(a, cut, TOL).unwrap();
    let dz = split_signed(z, cut, TOL).unwrap();
    let expected = Vec3::new(0., 0., setback);
    assert_eq!(crossing_point(a, z, da, dz, cut).unwrap(), expected);
    assert_eq!(crossing_point(z, a, dz, da, cut).unwrap(), expected);
}

#[test]
fn planar_split_refuses_a_valid_concave_material_shell() {
    let points = [[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
    let body = create_extrude_profile(
        BodyId("concave-L".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..points.len())
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % points.len()],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 2.),
        TOL,
    )
    .unwrap();
    super::super::validate::validate(&body, TOL).unwrap();
    let (n, p, section) = split_names();
    assert!(matches!(
        split_plane(&body, oblique_cut(2.5), n, p, section, TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: SPLIT, reason })
            if reason == "source shell is not strictly convex at an owned face"
    ));
}

#[test]
fn planar_split_preserves_authored_uv_on_fully_retained_and_shorten_uses() {
    let mut body = prism(Vec3::new(0., 0., 2.));
    let base_id = horizontal_face(&body, 0.);
    let g = Graph::build(&body, TOL).unwrap();
    let face = &body.faces[g.faces[&base_id]];
    let ring = body.loops[g.loops[face.outer_loop.as_ref().unwrap()]]
        .coedges
        .clone();
    let eps = 2f64.powi(-34);
    let mut kept = None;
    let mut shortened = None;
    for id in ring {
        let c = &mut body.coedges[g.coedges[&id]];
        let e = &body.edges[g.edges[&c.edge]];
        let (a, z) = directed_edge(e, c.orientation);
        let (a, z) = (
            body.vertices[g.vertices[a]].position,
            body.vertices[g.vertices[z]].position,
        );
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            panic!("prism line");
        };
        if a == Vec3::zero() {
            assert_eq!(*start, [0., 0.]);
            *start = [eps, eps];
        } else if z == Vec3::zero() {
            assert_eq!(*end, [0., 0.]);
            *end = [eps, eps];
        } else {
            continue;
        }
        if a.x.max(z.x) < 2.5 {
            kept = Some(id);
        } else {
            shortened = Some(id);
        }
    }
    let kept = kept.unwrap();
    let shortened = shortened.unwrap();
    super::super::validate::validate(&body, TOL).unwrap();

    let (n, p, section) = split_names();
    let found = split_plane(&body, oblique_cut(2.5), n, p, section, TOL).unwrap();
    let lookup =
        |b: &BrepBodyV2, id: &CoedgeId| b.coedges.iter().find(|c| &c.id == id).unwrap().clone();
    assert_eq!(
        serde_json::to_vec(&lookup(&found.negative, &kept).pcurve).unwrap(),
        serde_json::to_vec(&lookup(&body, &kept).pcurve).unwrap(),
        "a complete old UV segment on a clipped face must not be normalized",
    );
    let old = lookup(&body, &shortened);
    let edited = lookup(&found.negative, &shortened);
    let PCurve2D::Line {
        start: old_start,
        end: old_end,
        domain: old_domain,
    } = old.pcurve
    else {
        panic!("prism line");
    };
    let PCurve2D::Line { start, end, domain } = edited.pcurve else {
        panic!("split line");
    };
    assert_eq!(domain, old_domain);
    if old_start == [eps, eps] {
        assert_eq!(start, old_start);
        assert_ne!(end, old_end);
        assert!(
            end[1] > 0.,
            "the section uses the authored affine trim, not its reprojection"
        );
    } else {
        assert_eq!(old_end, [eps, eps]);
        assert_eq!(end, old_end);
        assert_ne!(start, old_start);
        assert!(
            start[1] > 0.,
            "the section uses the authored affine trim, not its reprojection"
        );
    }
    assert!(found
        .evolution
        .preserved
        .iter()
        .any(|m| m.from.entity == TopologyId::Coedge(kept.clone())
            && m.to.entity == m.from.entity
            && m.to.body == found.negative.id));
}
