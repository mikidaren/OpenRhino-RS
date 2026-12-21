use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use tomo_geom::Plane;

const T: f64 = 1e-9;
fn block() -> BrepBodyV2 {
    create_box(
        BodyId("shell-openings".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        6.,
        4.,
        3.,
    )
    .unwrap()
}
fn select(b: &BrepBodyV2, n: Vec3) -> FaceId {
    b.faces
        .iter()
        .find(|f| normal(f, OP).ok() == Some(n))
        .unwrap()
        .id
        .clone()
}
fn near(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-10, "{x:?} != {y:?}")
}
fn shell_characteristic(body: &BrepBodyV2) -> isize {
    body.vertices.len() as isize - body.edges.len() as isize + body.faces.len() as isize
        - body
            .faces
            .iter()
            .map(|f| f.inner_loops.len() as isize)
            .sum::<isize>()
}
fn twin_check(body: &BrepBodyV2) {
    assert!(body.coedges.iter().all(|c| {
        let w = body
            .coedges
            .iter()
            .find(|n| Some(&n.id) == c.twin.as_ref())
            .unwrap();
        w.twin.as_ref() == Some(&c.id) && w.edge == c.edge && w.orientation != c.orientation
    }));
}
fn both_steps(b: &BrepBodyV2, profile: &str) {
    for (schema, name) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
        let step = write_step(b, schema).unwrap_or_else(|e| panic!("{profile} {name} {e:?}"));
        assert_eq!(&read_step(&step).unwrap(), b);
        assert!(!step.contains("TRIANGULATED_FACE"));
        if let Ok(dir) = std::env::var("TOMO_SHELL_PROOF_DIR") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{profile}-{name}.step")),
                step,
            )
            .unwrap();
        }
    }
}

#[test]
fn wave_b_shell_openings_adjacent_exact_topology_and_external_oracle() {
    let b = block();
    let hi = select(&b, Vec3::unit_z());
    let side = select(&b, Vec3::unit_x());
    let a = shell_openings(&b, &[hi.clone(), side.clone()], 0.25, T).unwrap();
    assert_eq!(shell_openings(&b, &[side, hi], 0.25, T).unwrap(), a);
    let r = &a.body;
    assert_eq!(r.id, b.id);
    assert_eq!((r.shells.len(), r.shells[0].kind), (1, ShellKind::Outer));
    assert_eq!(
        (
            r.vertices.len(),
            r.edges.len(),
            r.faces.len(),
            r.coedges.len()
        ),
        (16, 24, 10, 48)
    );
    assert!(r.faces.iter().all(|f| f.inner_loops.is_empty()));
    assert_eq!(shell_characteristic(r), 2);
    twin_check(r);
    let m = measure(r).unwrap();
    near(m.volume, 533. / 32.);
    near(m.area, 1117. / 8.);
    near(m.centroid.x, 11021. / 4264.);
    near(m.centroid.y, 2.);
    near(m.centroid.z, 4625. / 4264.);
    let splits: Vec<_> = a
        .evolution
        .split
        .iter()
        .map(|x| (&x.from.entity, x.into.len()))
        .collect();
    assert_eq!(splits.len(), 3);
    assert_eq!(
        splits
            .iter()
            .filter(|(k, n)| matches!(k, TopologyId::Edge(_)) && *n == 2)
            .count(),
        1
    );
    assert_eq!(
        splits
            .iter()
            .filter(|(k, n)| matches!(k, TopologyId::Coedge(_)) && *n == 2)
            .count(),
        2
    );
    assert!(a.evolution.deleted.is_empty());
    both_steps(r, "adjacent");
}

#[test]
fn wave_b_shell_openings_opposite_apertures_are_existing_certified_annuli() {
    let b = block();
    let faces = [select(&b, Vec3::unit_z()), select(&b, -Vec3::unit_z())];
    let r = shell_openings(&b, &faces, 0.25, T).unwrap();
    assert_eq!(
        r,
        super::super::shell_open_faces::shell_open_faces(&b, &faces, 0.25, T).unwrap()
    );
    assert_eq!(
        r.body
            .faces
            .iter()
            .filter(|f| f.inner_loops.len() == 1)
            .count(),
        2
    );
    assert_eq!(shell_characteristic(&r.body), 0);
    let m = measure(&r.body).unwrap();
    near(m.volume, 14.25);
    near(m.area, 123.5);
    both_steps(&r.body, "opposite");
}

#[test]
fn wave_b_shell_openings_two_contacts_split_a_face_and_its_loop() {
    let b = block();
    let top = select(&b, Vec3::unit_z());
    let faces = [
        top.clone(),
        select(&b, Vec3::unit_x()),
        select(&b, -Vec3::unit_x()),
    ];
    let r = shell_openings(&b, &faces, 0.25, T).unwrap();
    assert!(r.body.faces.iter().all(|f| f.id != top));
    let rmap = r
        .evolution
        .split
        .iter()
        .find(|x| x.from.entity == TopologyId::Face(top.clone()))
        .unwrap();
    assert_eq!(rmap.into.len(), 2);
    assert!(r
        .evolution
        .split
        .iter()
        .any(|x| matches!(x.from.entity, TopologyId::Loop(_)) && x.into.len() == 2));
    assert_eq!(shell_characteristic(&r.body), 2);
    twin_check(&r.body);
    near(measure(&r.body).unwrap().volume, 14.25);
    both_steps(&r.body, "two-contacts");
}

#[test]
fn wave_b_shell_openings_oblique_source_does_not_need_a_box_constructor() {
    let xyz = [[0., 0.], [8., 0.], [0., 15.]];
    let outer = xyz
        .iter()
        .zip(xyz.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    let b = create_extrude_profile(
        BodyId("triangle".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap();
    let r = shell_openings(
        &b,
        &[select(&b, Vec3::unit_z()), select(&b, -Vec3::unit_x())],
        0.75,
        T,
    )
    .unwrap();
    near(
        measure(&r.body).unwrap().volume,
        240. - 0.5 * 6.75 * 12.65625 * 3.25,
    );
    r.body
        .faces
        .iter()
        .for_each(|f| assert!(f.inner_loops.is_empty()));
    twin_check(&r.body);
    both_steps(&r.body, "oblique");
}

#[test]
fn wave_b_shell_openings_pentagonal_sleeve_keeps_isolated_hole_and_joined_rims() {
    // The oblique outer support uses an 8–15–17 chart; a faithful STEP
    // reconstruct can retain its chart instead of normalizing a near-unit axis.
    let xy = [[0., 0.], [24., 0.], [24., 8.], [16., 23.], [0., 23.]];
    let profile = xy
        .iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    let b = create_extrude_profile(
        BodyId("shell-pentagon".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: profile,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap();
    let near_side = select(&b, -Vec3::unit_y());
    let right = select(&b, Vec3::unit_x());
    let far_side = select(&b, Vec3::unit_y());
    let r = shell_openings(&b, &[right, near_side, far_side.clone()], 15. / 16., T).unwrap();
    let holes: Vec<_> = r
        .body
        .faces
        .iter()
        .filter(|f| !f.inner_loops.is_empty())
        .collect();
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].id, far_side);
    assert_eq!(holes[0].inner_loops.len(), 1);
    assert_eq!(shell_characteristic(&r.body), 0);
    assert_eq!(r.body.faces.len(), 11);
    let m = measure(&r.body).unwrap();
    near(m.volume, 32_913_375. / 32_768.);
    twin_check(&r.body);
    both_steps(&r.body, "isolated-and-joined");
}

#[test]
fn h3_shell_openings_stationary_corner_admits_curvature_and_degenerate_thickness_refuse() {
    let b = block();
    let prev = b.clone();
    let corner = [
        select(&b, Vec3::unit_x()),
        select(&b, Vec3::unit_y()),
        select(&b, Vec3::unit_z()),
    ];
    let admitted = shell_openings(&b, &corner, 0.25, T).unwrap();
    assert_eq!(
        (
            admitted.body.vertices.len(),
            admitted.body.edges.len(),
            admitted.body.faces.len()
        ),
        (14, 21, 9)
    );
    near(
        measure(&admitted.body).unwrap().volume,
        72. - 5.75 * 3.75 * 2.75,
    );
    both_steps(&admitted.body, "three-uniform-apertures");
    let pair = &corner[1..];
    for t in [0., 1e-12, 3., 4., f64::INFINITY] {
        assert!(shell_openings(&b, pair, t, T).is_err(), "thickness {t}");
    }
    assert!(shell_openings(&b, &[pair[0].clone(), pair[0].clone()], 0.25, T).is_err());
    assert!(matches!(
        shell_openings(&b, &[FaceId("no face".into())], 0.25, T),
        Err(BrepV2Error::MissingReference(_))
    ));
    assert_eq!(prev, b);
    let cy = create_cylinder(BodyId("curved".into()), b.placement, 2., 4.).unwrap();
    assert!(matches!(
        shell_openings(&cy, &[cy.faces[0].id.clone()], 0.25, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
#[test]
fn h3_three_stationary_supports_thin_shell_actual_topology_and_step() {
    use crate::brep::v2::fillet::shell_offset::{
        shell_solid_with_supports_and_openings, ShellSupportDistancesV2,
    };
    let b = create_box(
        BodyId("h3-thin-three".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e8, 1e7, 0.),
            ..Plane::xy()
        })
        .unwrap(),
        8.,
        6.,
        4.,
    )
    .unwrap();
    let selections = [
        select(&b, Vec3::unit_x()),
        select(&b, Vec3::unit_y()),
        select(&b, Vec3::unit_z()),
    ];
    let rows = b
        .faces
        .iter()
        .map(|f| {
            let n = normal(f, OP).unwrap();
            let (inward, outward) = if selections.contains(&f.id) {
                (0., 0.)
            } else if n == -Vec3::unit_x() {
                (1. / 256., 1. / 256.)
            } else if n == -Vec3::unit_y() {
                (1. / 512., 1. / 256.)
            } else {
                (1. / 1024., 1. / 1024.)
            };
            ShellSupportDistancesV2 {
                face: f.id.clone(),
                inward,
                outward,
            }
        })
        .collect::<Vec<_>>();
    let r = shell_solid_with_supports_and_openings(&b, &selections, &rows, T).unwrap();
    assert_eq!(
        (
            r.body.vertices.len(),
            r.body.edges.len(),
            r.body.faces.len(),
            r.body.coedges.len()
        ),
        (14, 21, 9, 42)
    );
    assert_eq!(r.body.placement, b.placement);
    twin_check(&r.body);
    assert_eq!(shell_characteristic(&r.body), 2);
    let m = measure(&r.body).unwrap();
    near(m.volume, 62920707. / 134217728.);
    near(m.area, 13644547. / 65536.);
    both_steps(&r.body, "h3-three-stationary");
    let mut disconnected = vec![
        select(&b, Vec3::unit_x()),
        select(&b, -Vec3::unit_x()),
        select(&b, Vec3::unit_y()),
        select(&b, -Vec3::unit_y()),
    ];
    assert!(shell_openings(&b, &disconnected, 0.125, T).is_err());
    disconnected.reverse();
    assert!(shell_openings(&b, &disconnected, 0.125, T).is_err());
}
