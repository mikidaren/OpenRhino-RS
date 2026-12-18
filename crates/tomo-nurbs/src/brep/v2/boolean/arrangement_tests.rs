use super::super::super::{
    primitives::create_box,
    sweep_extrude::{create_extrude_profile, create_planar_srf, PlanarProfile, ProfileSegment},
};
use super::super::trim_split::{RailKey, TrimUse};
use super::*;
use tomo_geom::{Plane, Vec3};

const T: f64 = 1e-9;

fn profile(origin: Vec3, vertices: &[[f64; 2]]) -> PlanarProfile {
    PlanarProfile {
        frame: Plane {
            origin,
            ..Plane::xy()
        },
        outer: (0..vertices.len())
            .map(|i| ProfileSegment::Line {
                start: vertices[i],
                end: vertices[(i + 1) % vertices.len()],
            })
            .collect(),
        holes: vec![],
    }
}
fn sheet(z: f64, points: &[[f64; 2]]) -> BrepBodyV2 {
    create_planar_srf(
        BodyId("sheet".into()),
        &profile(Vec3::new(0., 0., z), points),
        T,
    )
    .unwrap()
}
fn box_(id: &str, w: f64, d: f64, h: f64) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        w,
        d,
        h,
    )
    .unwrap()
}
fn support(body: &BrepBodyV2, axis: usize, value: f64) -> FaceId {
    let xyz = |v: Vec3| [v.x, v.y, v.z];
    body.faces
        .iter()
        .find_map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            (xyz(frame.normal)[axis].abs() == 1. && xyz(frame.origin)[axis] == value)
                .then(|| f.id.clone())
        })
        .unwrap()
}
fn sq() -> [[f64; 2]; 4] {
    [[-4., -4.], [4., -4.], [4., 4.], [-4., 4.]]
}
fn measure_patch(uses: &[TrimUse]) -> f64 {
    uses.iter()
        .map(|u| u.start.point.x * u.end.point.y - u.end.point.x * u.start.point.y)
        .sum::<f64>()
        .abs()
        * 0.5
}

#[test]
fn arrangement_proves_whole_patches_and_reuses_authorship_in_a_deterministic_order() {
    let source = sheet(1., &sq());
    let peer = box_("peer", 2., 2., 3.);
    let ids: Vec<_> = peer.faces.iter().map(|f| f.id.clone()).collect();
    let face = source.faces[0].id.clone();
    let result =
        arrange_convex_planar_face(&source, &face, &peer, &ids, T, ArrangementLimits::default())
            .unwrap();
    assert_eq!(result.patches.len(), 9);
    let mut inside = 0.;
    let mut outside = 0.;
    for p in &result.patches {
        assert_eq!(p.evidence.len(), 6);
        assert_eq!(p.fragment.owner(), &result.source);
        let a = measure_patch(p.fragment.uses());
        match &p.location {
            FragmentLocation::InsideAll => {
                assert!(p.evidence.iter().all(|e| e.side == HalfSpaceSide::Inside));
                assert!(p.fragment.uses().iter().all(|u| {
                    let a = u.start.point;
                    (0. ..=2.).contains(&a.x) && (0. ..=2.).contains(&a.y) && a.z == 1.
                }));
                inside += a;
            }
            FragmentLocation::OutsideAtLeastOne { witness } => {
                assert_eq!(
                    p.evidence
                        .iter()
                        .find(|e| e.side == HalfSpaceSide::Outside)
                        .map(|e| &e.support),
                    Some(witness)
                );
                outside += a;
            }
        }
    }
    assert_eq!((inside, outside), (4., 60.));
    let mut permuted = peer.clone();
    permuted.faces.reverse();
    permuted.vertices.reverse();
    let reversed: Vec<_> = ids.iter().cloned().rev().collect();
    assert_eq!(
        arrange_convex_planar_face(
            &source,
            &face,
            &permuted,
            &reversed,
            T,
            ArrangementLimits::default()
        )
        .unwrap(),
        result
    );
}

#[test]
fn arrangement_reclips_a_previously_created_rail_on_a_nonrectangular_face() {
    let body = sheet(
        1.,
        &[
            [-3., -1.],
            [-1., -3.],
            [3., -3.],
            [3., 3.],
            [-1., 3.],
            [-3., 1.],
        ],
    );
    let peer = box_("peer", 2., 2., 3.);
    let face = &body.faces[0].id;
    let ids = [support(&peer, 0, 0.), support(&peer, 1, 0.)];
    let arrangement =
        arrange_convex_planar_face(&body, face, &peer, &ids, T, ArrangementLimits::default())
            .unwrap();
    assert_eq!(arrangement.patches.len(), 4);
    let first = &arrangement.support_order[0];
    let mut shared = vec![];
    for p in &arrangement.patches {
        let u = p
            .fragment
            .uses()
            .iter()
            .find(|u| {
                matches!(&u.rail,
                    RailKey::Section(key) if &key.first == first || &key.second == first
                )
            })
            .unwrap();
        assert!(u.start.point == Vec3::new(0., 0., 1.) || u.end.point == Vec3::new(0., 0., 1.));
        shared.push(u.interval.increasing());
    }
    shared.sort_by(|a, b| a.min.total_cmp(&b.min));
    assert_eq!(shared[0], shared[1]);
    assert_eq!(shared[2], shared[3]);
    assert_eq!(shared[0].max, shared[2].min);
}

#[test]
fn arrangement_canonicalizes_shared_ssi_masters_across_operands() {
    let a = box_("A", 4., 4., 4.);
    let b = create_extrude_profile(
        BodyId("B".into()),
        &profile(
            Vec3::new(2., 0., 1.),
            &[[0., 0.], [4., 0.], [4., 4.], [0., 4.]],
        ),
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap();
    let af = support(&a, 2, 4.);
    let bf = support(&b, 0, 2.);
    let ar =
        arrange_convex_planar_face(&a, &af, &b, &[bf.clone()], T, ArrangementLimits::default())
            .unwrap();
    let br =
        arrange_convex_planar_face(&b, &bf, &a, &[af], T, ArrangementLimits::default()).unwrap();
    let rail = |r: &FaceArrangement| {
        r.patches[0]
            .fragment
            .uses()
            .iter()
            .find(|u| matches!(u.rail, RailKey::Section(_)))
            .unwrap()
            .clone()
    };
    let (au, bu) = (rail(&ar), rail(&br));
    assert_eq!(au.rail, bu.rail);
    assert_eq!(au.master, bu.master);
    assert_eq!(au.interval.increasing(), bu.interval.increasing());
}

#[test]
fn arrangement_refuses_vertex_contact_coincidence_and_resource_overrun() {
    let peer = box_("peer", 2., 2., 3.);
    let lim = ArrangementLimits::default();
    let first = support(&peer, 1, 0.);
    let contact = sheet(1., &[[-4., 0.], [4., 0.], [4., 4.], [-4., 4.]]);
    assert!(matches!(
        arrange_convex_planar_face(&contact, &contact.faces[0].id, &peer, &[first.clone()], T, lim),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. }) if reason.contains("vertex")
    ));
    let zero = sheet(0., &sq());
    assert!(matches!(
        arrange_convex_planar_face(&zero, &zero.faces[0].id, &peer, &[support(&peer, 2, 0.)], T, lim),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("coincident")
    ));
    let bounded = sheet(1., &sq());
    let single = ArrangementLimits {
        fragments: 1,
        ..lim
    };
    assert!(matches!(
        arrange_convex_planar_face(&bounded, &bounded.faces[0].id, &peer, &[first], T, single),
        Err(BrepV2Error::UnsupportedDegeneracy { operation: OP, reason }) if reason.contains("budget")
    ));
    let corner = sheet(
        1.,
        &[
            [-4., 2f64.powi(-32)],
            [4., 2f64.powi(-32)],
            [4., 4.],
            [-4., 4.],
        ],
    );
    assert!(matches!(
        arrange_convex_planar_face(&corner, &corner.faces[0].id, &peer, &[support(&peer, 1, 0.)], T, lim),
        Err(BrepV2Error::UnsupportedDegeneracy { operation: OP, reason }) if reason.contains("exact contact")
    ));
}
