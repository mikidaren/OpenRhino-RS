use super::super::trim_split::{
    PlanarLineTrace, SectionKey, TrimSplit, split_convex_planar_fragment,
};
use super::*;
use crate::brep::v2::{measure::measure, primitives::create_box};
use tomo_geom::Plane;

const TOL: f64 = 1e-9;

fn cube(id: &str, dx: f64, dy: f64, dz: f64) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        dx,
        dy,
        dz,
    )
    .unwrap()
}

fn shift(b: &mut BrepBodyV2, d: Vec3) {
    for v in &mut b.vertices {
        v.position = v.position + d;
    }
    for e in &mut b.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            panic!()
        };
        *start = *start + d;
        *end = *end + d;
    }
    for f in &mut b.faces {
        let Surface3D::Plane { frame } = &mut f.surface else {
            panic!()
        };
        frame.origin = frame.origin + d;
    }
}
fn as_selected(f: &ConvexPlanarFragment) -> SelectedConvexFragment<'_> {
    SelectedConvexFragment {
        fragment: f,
        sense: FragmentSense::SelectedAsAuthored,
    }
}

#[test]
fn stitch_bridge_keeps_frozen_authored_masters_and_order_in_a_closed_receipt() {
    let b = cube("body", 2., 3., 4.);
    let fragments = b
        .faces
        .iter()
        .map(|f| ConvexPlanarFragment::from_body(&b, &f.id, TOL).unwrap())
        .collect::<Vec<_>>();
    let mut selected = fragments.iter().map(as_selected).collect::<Vec<_>>();
    let x = stitch_convex_fragments(b.id.clone(), b.placement, &selected, TOL).unwrap();
    selected.reverse();
    let y = stitch_convex_fragments(b.id.clone(), b.placement, &selected, TOL).unwrap();
    assert_eq!(x, y);
    assert_eq!(x.rails.len(), 12);
    for r in &x.rails {
        assert_eq!(r.edge.body, b.id);
        let [a, z] = &r.sources;
        assert_ne!(a.owner, z.owner);
        assert_eq!(a.trim.master, z.trim.master);
        assert_eq!(a.trim.interval.start, z.trim.interval.end);
        assert_eq!(a.trim.interval.end, z.trim.interval.start);
        assert!(a.trim.authored_use.is_some() && z.trim.authored_use.is_some());
    }
    assert_eq!(measure(&x.stitched.body).unwrap().volume, 24.);
}

#[test]
fn stitch_bridge_does_not_pair_same_coordinates_with_different_owners_or_near_weld() {
    let b = cube("body", 2., 3., 4.);
    let fragments = b
        .faces
        .iter()
        .map(|f| ConvexPlanarFragment::from_body(&b, &f.id, TOL).unwrap())
        .collect::<Vec<_>>();
    let mut unrelated = b.clone();
    unrelated.id = BodyId("different body same ids and positions".into());
    let fake = ConvexPlanarFragment::from_body(&unrelated, &unrelated.faces[0].id, TOL).unwrap();
    let mut selected = fragments.iter().map(as_selected).collect::<Vec<_>>();
    selected[0] = as_selected(&fake);
    assert!(
        matches!(stitch_convex_fragments(b.id.clone(),b.placement,&selected,TOL),
        Err(BrepV2Error::UnsupportedDegeneracy{reason,..}) if reason.contains("lacks its opposite"))
    );
    let mut nearby = b.clone();
    shift(&mut nearby, Vec3::new(2f64.powi(-40), 0., 0.));
    let near = ConvexPlanarFragment::from_body(&nearby, &nearby.faces[0].id, TOL).unwrap();
    selected[0] = as_selected(&near);
    assert!(
        matches!(stitch_convex_fragments(b.id.clone(),b.placement,&selected,TOL),
        Err(BrepV2Error::UnsupportedDegeneracy{reason,..}) if reason.contains("lacks its opposite"))
    );
    let mut foreign_frame = b.clone();
    foreign_frame.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::unit_x(),
        ..Plane::xy()
    })
    .unwrap();
    let foreign =
        ConvexPlanarFragment::from_body(&foreign_frame, &foreign_frame.faces[0].id, TOL).unwrap();
    selected[0] = as_selected(&foreign);
    assert!(
        matches!(stitch_convex_fragments(b.id.clone(),b.placement,&selected,TOL),
        Err(BrepV2Error::UnsupportedGeometry{reason,..}) if reason.contains("common output frame"))
    );
}

fn patch_side(p: &ConvexPlanarFragment, axis: usize, bound: f64, lower: bool) -> bool {
    p.uses().iter().all(|e| {
        let q = e.start.point;
        let x = [q.x, q.y, q.z][axis];
        if lower { x <= bound } else { x >= bound }
    })
}
fn cut(
    p: &ConvexPlanarFragment,
    key: SectionKey,
    origin: Vec3,
    dir: Vec3,
    axis: usize,
    bound: f64,
    lower: bool,
) -> ConvexPlanarFragment {
    let frame = p.frame();
    let d = origin - frame.origin;
    let trace = PlanarLineTrace {
        key,
        owner: p.owner().clone(),
        origin,
        direction: dir,
        uv_origin: [d.dot(frame.x_axis), d.dot(frame.y_axis)],
        uv_direction: [dir.dot(frame.x_axis), dir.dot(frame.y_axis)],
    };
    let TrimSplit::Across { left, right, .. } = split_convex_planar_fragment(p, &trace, TOL)
        .unwrap_or_else(|e| panic!("{trace:?}, axis {axis} at {bound}: {e}"))
    else {
        panic!("expected transverse test fixture")
    };
    match (
        patch_side(&left, axis, bound, lower),
        patch_side(&right, axis, bound, lower),
    ) {
        (true, false) => left,
        (false, true) => right,
        _ => panic!("one precisely selected half"),
    }
}

#[test]
fn stitch_bridge_closes_four_actual_ssi_trim_pairs_and_a_reversed_cutter_cap() {
    let host = cube("host", 2., 2., 2.);
    let mut tool = cube("tool", 1., 8., 8.);
    shift(&mut tool, Vec3::new(1., -4., -4.));
    let cap_face = tool
        .faces
        .iter()
        .find(|f| {
            matches!(f.surface,
        Surface3D::Plane{frame} if frame.normal==Vec3::new(-1.,0.,0.))
        })
        .unwrap();
    let mut cap = ConvexPlanarFragment::from_body(&tool, &cap_face.id, TOL).unwrap();
    let mut host_fragments = Vec::new();
    for f in &host.faces {
        let patch = ConvexPlanarFragment::from_body(&host, &f.id, TOL).unwrap();
        let frame = patch.frame();
        let n = frame.normal;
        if n.x == 1. {
            continue;
        }
        if n.x == -1. {
            host_fragments.push(patch);
            continue;
        }
        let (origin, dir, axis, bound, lower) = if n.y != 0. {
            (
                Vec3::new(1., frame.origin.y, 0.),
                Vec3::unit_z(),
                1,
                frame.origin.y,
                n.y > 0.,
            )
        } else {
            (
                Vec3::new(1., 0., frame.origin.z),
                Vec3::unit_y(),
                2,
                frame.origin.z,
                n.z > 0.,
            )
        };
        let k = SectionKey {
            first: patch.owner().clone(),
            second: cap.owner().clone(),
            branch: 0,
        };
        host_fragments.push(cut(&patch, k.clone(), origin, dir, 0, 1., true));
        cap = cut(&cap, k, origin, dir, axis, bound, lower);
    }
    let mut selected = host_fragments.iter().map(as_selected).collect::<Vec<_>>();
    selected.push(SelectedConvexFragment {
        fragment: &cap,
        sense: FragmentSense::ReversedForSelection,
    });
    let result =
        stitch_convex_fragments(BodyId("selected".into()), host.placement, &selected, TOL).unwrap();
    assert_eq!(
        (
            result.stitched.body.faces.len(),
            result.stitched.body.edges.len(),
            result.rails.len()
        ),
        (6, 12, 12)
    );
    assert_eq!(measure(&result.stitched.body).unwrap().volume, 4.);
    let seams = result
        .rails
        .iter()
        .filter(|r| matches!(r.sources[0].trim.rail, RailKey::Section(_)))
        .collect::<Vec<_>>();
    assert_eq!(seams.len(), 4);
    for r in seams {
        let [a, b] = &r.sources;
        assert_ne!(a.owner.body, b.owner.body);
        assert_eq!(a.trim.master, b.trim.master);
        assert!(a.trim.authored_use.is_none() && b.trim.authored_use.is_none());
        assert_eq!(a.trim.interval.increasing(), b.trim.interval.increasing());
    }
}

#[test]
fn stitch_bridge_partitions_one_long_authored_use_only_at_certified_opposite_parameters() {
    let host = cube("host", 2., 2., 2.);
    let mut tool = cube("tool", 1., 4., 4.);
    shift(&mut tool, Vec3::new(1., -1., -1.));
    let cutter = tool
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane{frame} if frame.normal.x == -1.))
        .unwrap();
    let mut faces = Vec::new();
    let mut split_faces = Vec::new();
    let mut impostor = None;
    for f in &host.faces {
        let original = ConvexPlanarFragment::from_body(&host, &f.id, TOL).unwrap();
        if original.frame().normal.z != 1. {
            faces.push(original);
            continue;
        }
        let key = SectionKey {
            first: original.owner().clone(),
            second: TopologyRef {
                body: tool.id.clone(),
                entity: TopologyId::Face(cutter.id.clone()),
            },
            branch: 0,
        };
        let origin = Vec3::new(1., 0., 2.);
        let dir = Vec3::unit_y();
        for lower in [true, false] {
            split_faces.push(cut(&original, key.clone(), origin, dir, 0, 1., lower));
        }
        let mut other = key;
        other.second.body = BodyId("independent co-located plane".into());
        impostor = Some(cut(&original, other, origin, dir, 0, 1., false));
    }

    let mut elected = faces
        .iter()
        .chain(&split_faces)
        .map(as_selected)
        .collect::<Vec<_>>();
    let output = BodyId("selected".into());
    let accepted = stitch_convex_fragments(output.clone(), host.placement, &elected, TOL).unwrap();
    elected.reverse();
    assert_eq!(
        accepted,
        stitch_convex_fragments(output.clone(), host.placement, &elected, TOL).unwrap()
    );
    assert_eq!(accepted.stitched.body.faces.len(), 7);
    assert_eq!(accepted.stitched.body.edges.len(), 15);
    assert_eq!(accepted.stitched.body.vertices.len(), 10);
    assert_eq!(measure(&accepted.stitched.body).unwrap().volume, 8.);
    let atoms = accepted
        .rails
        .iter()
        .flat_map(|a| &a.sources)
        .filter(|u| u.trim.interval != u.authoring_trim.interval)
        .collect::<Vec<_>>();
    assert_eq!(atoms.len(), 4);
    for u in atoms {
        assert_eq!(u.trim.rail, u.authoring_trim.rail);
        assert_eq!(u.trim.authored_use, u.authoring_trim.authored_use);
        assert_eq!(u.trim.master, u.authoring_trim.master);
        assert_eq!(u.authoring_trim.interval.increasing(), UNIT);
        assert_eq!(
            u.trim.interval.increasing().max - u.trim.interval.increasing().min,
            0.5
        );
        assert!([&u.trim.start, &u.trim.end].iter().any(|v| {
            matches!(&v.origin, VertexOrigin::OnRail{rail,parameter}
                    if *rail == u.trim.rail && *parameter == 0.5)
        }));
    }

    // Equal section endpoints and direction do not override body-qualified
    // support ownership, even when the other authored rail spans all match.
    let impostor = impostor.unwrap();
    let mut unsafe_election = faces.iter().map(as_selected).collect::<Vec<_>>();
    unsafe_election.extend([as_selected(&split_faces[0]), as_selected(&impostor)]);
    assert!(matches!(
        stitch_convex_fragments(output.clone(), host.placement, &unsafe_election, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. }) if reason.contains("lacks its opposite")
    ));

    // A true interval gap is not bridged even though all remaining endpoints
    // in this otherwise closed body still lie exactly on authored supports.
    let missing = faces
        .iter()
        .chain(&split_faces[..1])
        .map(as_selected)
        .collect::<Vec<_>>();
    assert!(matches!(
        stitch_convex_fragments(output, host.placement, &missing, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. }) if reason.contains("lacks its opposite")
    ));
}
