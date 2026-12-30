//! Independent natural bilinear panels, with deliberately conflicting face senses.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{
        EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelLocalPlaneV2, KernelOutputV2,
    },
    extra_surface_ops::{build_exact_nurbs_sheet_body, ExtraSurfaceOpV2},
    measure,
    session::{ExactReplacementV2, KernelSessionV2},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    validate, BodyId, BrepBodyV2, Curve3D, RigidPlacement, ShellKind,
};
use tomo_nurbs::{ControlPoint, NurbsSurface};

const TOL: f64 = 1e-9;

// Counterclockwise as seen from outside. x/y form a 10.5-area
// trapezoid extruded to height 2.5; these slots are not a box.
const RINGS: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

fn points() -> [Vec3; 8] {
    [
        [0., 0., 0.],
        [4., 0., 0.],
        [3., 3., 0.],
        [0., 3., 0.],
        [0., 0., 2.5],
        [4., 0., 2.5],
        [3., 3., 2.5],
        [0., 3., 2.5],
    ]
    .map(|[x, y, z]| Vec3::new(x, y, z))
}

fn panel(i: usize, name: &str, inward: bool) -> BrepBodyV2 {
    panel_in(i, name, inward, points())
}

fn panel_in(i: usize, name: &str, inward: bool, corners: [Vec3; 8]) -> BrepBodyV2 {
    let [a, b, c, d] = RINGS[i].map(|j| corners[j]);
    let s = NurbsSurface::new(
        1,
        1,
        vec![-2., -2., 5., 5.],
        vec![3., 3., 5., 5.],
        2,
        2,
        [a, d, b, c]
            .into_iter()
            .map(|p| ControlPoint::new(p, 1.))
            .collect(),
    )
    .unwrap();
    build_exact_nurbs_sheet_body(BodyId(name.into()), s, inward).unwrap()
}

fn setup(inward: [bool; 6]) -> (KernelSessionV2, Vec<BodyId>) {
    let mut s = KernelSessionV2::new("independent-oriented-panels").unwrap();
    let panels: Vec<_> = [3, 5, 1, 0, 4, 2]
        .map(|i| panel(i, &format!("panel-{i}"), inward[i]))
        .into();
    let ids = panels.iter().map(|p| p.id.clone()).collect();
    s.import_bodies_atomic_at(0, panels).unwrap();
    (s, ids)
}

fn create(sources: Vec<BodyId>) -> Cmd {
    Cmd::ExtraSurfaceOp {
        op: ExtraSurfaceOpV2::CreateSolid { sources },
        output_prefix: "solid".into(),
        layer: None,
        object_ids: None,
    }
}

#[test]
fn independently_flipped_and_all_inward_panels_sew_to_outward_trapezoid() {
    for senses in [[false, true, false, true, true, false], [true; 6]] {
        let (mut s, ids) = setup(senses);
        s.execute(create(ids.clone())).unwrap();
        let solid = s.body(&EntityIdV2("solid_1".into())).unwrap();
        validate::validate(solid, TOL).unwrap();
        assert!(matches!(solid.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
        assert_eq!(
            (solid.vertices.len(), solid.edges.len(), solid.faces.len()),
            (8, 12, 6)
        );
        let authored = points();
        for ring in RINGS {
            for k in 0..4 {
                let (a, b) = (authored[ring[k]], authored[ring[(k + 1) % 4]]);
                let masters: Vec<_> = solid
                    .edges
                    .iter()
                    .filter(|e| {
                        matches!(e.curve, Curve3D::Line { start, end }
                        if (start == a && end == b) || (end == a && start == b))
                    })
                    .collect();
                let [master] = masters.as_slice() else {
                    panic!("each authored boundary has one exact master");
                };
                let uses: Vec<_> = solid
                    .coedges
                    .iter()
                    .filter(|c| c.edge == master.id)
                    .collect();
                let [u, v] = uses.as_slice() else {
                    panic!("each master has two directed uses");
                };
                assert_ne!(u.orientation, v.orientation);
                assert_eq!(u.twin.as_ref(), Some(&v.id));
                assert_eq!(v.twin.as_ref(), Some(&u.id));
            }
        }
        let mp = measure::measure(solid).unwrap();
        assert!((mp.volume - 26.25).abs() <= TOL);
        assert!(mp.centroid.distance(Vec3::new(37. / 21., 10. / 7., 1.25)) <= TOL);
        for (i, sense) in senses.into_iter().enumerate() {
            let original = panel(i, &format!("panel-{i}"), sense);
            assert_eq!(s.body(&EntityIdV2::from(&original.id)).unwrap(), &original);
        }
    }
}

#[test]
fn orientation_does_not_close_an_open_rim_or_accept_three_uses() {
    let (mut s, mut ids) = setup([false, true, false, true, true, false]);
    let open: Vec<_> = ids.iter().filter(|id| id.0 != "panel-1").cloned().collect();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(create(open.clone())).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);

    s.import_bodies_atomic_at(s.revision(), vec![panel(0, "duplicate-bottom", true)])
        .unwrap();
    ids.push(BodyId("duplicate-bottom".into()));
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(create(ids)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);

    let frame = Plane::xy();
    let result = EntityIdV2("open-join".into());
    s.execute(Cmd::ReplaceExact {
        edit: ExactReplacementV2::Join {
            sources: open.iter().map(EntityIdV2::from).collect(),
            result: result.clone(),
            chart: KernelLocalPlaneV2 {
                origin: frame.origin,
                x_axis: frame.x_axis,
                y_axis: frame.y_axis,
                normal: frame.normal,
            },
            closed: false,
            object_ids: vec![],
        },
    })
    .unwrap();
    let body = s.body(&result).unwrap();
    validate::validate(body, TOL).unwrap();
    assert!(matches!(body.shells.as_slice(), [sh] if sh.kind == ShellKind::Open));
    assert_eq!(body.coedges.iter().filter(|c| c.twin.is_none()).count(), 4);
}

#[test]
fn shuffled_oblique_relative_placements_close_without_rounding_any_master() {
    let x = Vec3::new(0.6, 0.8, 0.);
    let y = Vec3::new(-0.8, 0.6, 0.);
    let z = Vec3::unit_z();
    let reference: RigidPlacement = Plane {
        origin: Vec3::zero(),
        x_axis: x,
        y_axis: y,
        normal: z,
    }
    .try_into()
    .unwrap();
    let other: RigidPlacement = Plane {
        // Half an actual encoded oblique axis, not a nearby projection.
        origin: x * 0.5,
        x_axis: y,
        y_axis: z,
        normal: x,
    }
    .try_into()
    .unwrap();
    let other_signed: RigidPlacement = Plane {
        origin: z,
        x_axis: y * -1.,
        y_axis: z,
        normal: x * -1.,
    }
    .try_into()
    .unwrap();

    let authored = points();
    let mut panels = Vec::new();
    for i in [4, 0, 3, 1, 5, 2] {
        let (pose, local) = match i % 3 {
            0 => (other, authored.map(|p| Vec3::new(p.y, p.z, p.x - 0.5))),
            1 => (reference, authored),
            _ => (
                other_signed,
                authored.map(|p| Vec3::new(-p.y, p.z - 1., -p.x)),
            ),
        };
        let mut b = panel_in(i, &format!("oblique-{i}"), i % 2 == 0, local);
        b.placement = pose;
        validate::validate(&b, TOL).unwrap();
        panels.push(b);
    }

    let mut s = KernelSessionV2::new("oblique-independent-sheet-frames").unwrap();
    let ids = panels.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    s.import_bodies_atomic_at(0, panels.clone()).unwrap();
    let baseline = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    let p = s
        .execute(Cmd::Preview {
            owner: "oblique-sheet-proof".into(),
            base_revision: revision,
            edit: Box::new(create(ids)),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = p.output else {
        panic!("expected exact solid preview");
    };
    let id = EntityIdV2("solid_1".into());
    let KernelEntityV2::Body { body } = s.preview_entity(&lease, &id).unwrap().unwrap() else {
        panic!("missing exact solid");
    };
    let body = body.clone();
    assert_eq!(body.placement, reference);
    assert_eq!(s.export_checkpoint_json().unwrap(), baseline);
    validate::validate(&body, TOL).unwrap();
    assert!(matches!(body.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (8, 12, 6)
    );
    for ring in RINGS {
        for k in 0..4 {
            let (a, b) = (authored[ring[k]], authored[ring[(k + 1) % 4]]);
            assert_eq!(
                body.edges
                    .iter()
                    .filter(|e| matches!(e.curve, Curve3D::Line {start,end}
                if (start == a && end == b) || (start == b && end == a)))
                    .count(),
                1
            );
        }
    }
    let expected = reference
        .world_point(Vec3::new(37. / 21., 10. / 7., 1.25))
        .unwrap();
    let mass = measure::measure(&body).unwrap();
    assert!((mass.volume - 26.25).abs() <= TOL);
    assert!((mass.area - (21. + 2.5 * (10. + 10_f64.sqrt()))).abs() <= TOL);
    assert!(mass.centroid.distance(expected) <= TOL);
    s.execute(Cmd::CommitPreview { lease }).unwrap();
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-oblique-prism", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &body);
    cold.execute(Cmd::Undo {}).unwrap();
    assert!(cold.entity(&id).is_none());
    for b in &panels {
        assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(), b);
    }
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &body);

    // Begin with either translated frame. The change between those frames
    // uses two encoded target axes, so the one-axis shortcut cannot prove
    // it. The selected first frame must still preserve every exact master.
    for first in [1, 4] {
        let mut shuffled = panels.clone();
        shuffled.rotate_left(first);
        let placement = shuffled[0].placement;
        let local = if placement == other {
            authored.map(|p| Vec3::new(p.y, p.z, p.x - 0.5))
        } else {
            assert_eq!(placement, other_signed);
            authored.map(|p| Vec3::new(-p.y, p.z - 1., -p.x))
        };
        let ids = shuffled.iter().map(|b| b.id.clone()).collect();
        let mut alternate = KernelSessionV2::new("alternate-oblique-reference").unwrap();
        alternate.import_bodies_atomic_at(0, shuffled).unwrap();
        alternate.execute(create(ids)).unwrap();
        let alternate = alternate.body(&id).unwrap();
        assert_eq!(alternate.placement, placement);
        validate::validate(alternate, TOL).unwrap();
        assert!(matches!(alternate.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
        for ring in RINGS {
            for k in 0..4 {
                let (a, b) = (local[ring[k]], local[ring[(k + 1) % 4]]);
                assert_eq!(alternate.edges.iter().filter(|e| {
                    matches!(e.curve, Curve3D::Line {start,end}
                    if (start == a && end == b) || (start == b && end == a))
                }).count(), 1);
            }
        }
        let mass = measure::measure(alternate).unwrap();
        assert!((mass.volume - 26.25).abs() <= TOL);
        assert!(mass.centroid.distance(expected) <= TOL);
    }
}

#[test]
fn sewing_uses_another_authored_frame_when_the_first_cannot_represent_a_master() {
    let sx = 0.125 + 2_f64.powi(-50);
    let authored = points().map(|p| Vec3::new(p.x * sx, p.y, p.z));
    let mut far = Plane::xy();
    far.origin.x = 2_f64.powi(14);
    // Panel 5 has x == 0 throughout and can represent its boundary in
    // either frame. The other panels' authored low bits cannot survive
    // the far frame, despite its planar profile being within precision.
    for x in [authored[1].x, authored[2].x] {
        assert_ne!((x - far.origin.x) + far.origin.x, x);
    }
    let rim = [[0., 0.], [3., 0.], [3., 2.5], [0., 2.5]];
    let mut first = create_planar_srf(
        BodyId("far".into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(-far.origin.x, 3., 0.),
                x_axis: Vec3::unit_y() * -1.,
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x() * -1.,
            },
            outer: (0..4).map(|i| ProfileSegment::Line {
                start: rim[i],
                end: rim[(i + 1) % 4],
            }).collect(),
            holes: vec![],
        },
        TOL,
    ).unwrap();
    first.placement = far.try_into().unwrap();
    let mut panels = vec![first];
    panels.extend((0..5).map(|i| panel_in(i, &format!("near-{i}"), false, authored)));
    let ids = panels.iter().map(|b| b.id.clone()).collect();
    let mut session = KernelSessionV2::new("authored-reference-fallback").unwrap();
    session.import_bodies_atomic_at(0, panels.clone()).unwrap();
    session.execute(create(ids)).unwrap();
    let id = EntityIdV2("solid_1".into());
    let out = session.body(&id).unwrap();
    validate::validate(out, TOL).unwrap();
    assert_eq!(out.placement, RigidPlacement::try_from(Plane::xy()).unwrap());
    assert_eq!((out.vertices.len(), out.edges.len(), out.faces.len()), (8, 12, 6));
    for a in authored {
        assert_eq!(out.vertices.iter().filter(|v| v.position == a).count(), 1);
    }
    for ring in RINGS {
        for i in 0..4 {
            let (a, b) = (authored[ring[i]], authored[ring[(i + 1) % 4]]);
            assert_eq!(out.edges.iter().filter(|edge| {
                matches!(edge.curve, Curve3D::Line { start, end }
                    if (start == a && end == b) || (start == b && end == a))
            }).count(), 1);
        }
    }
    assert!((measure::measure(out).unwrap().volume - 26.25 * sx).abs() <= TOL);
    let archive = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-reference-fallback", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), out);
    cold.execute(Cmd::Undo {}).unwrap();
    assert!(cold.entity(&id).is_none());
    for source in &panels {
        assert_eq!(cold.body(&EntityIdV2::from(&source.id)).unwrap(), source);
    }
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), out);
}
