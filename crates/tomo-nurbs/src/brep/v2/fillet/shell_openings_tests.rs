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
fn annular_aperture_has_separate_flange_and_liner_and_retains_genus_one() {
    let rectangle = |x0, y0, x1, y1| {
        let points = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: points[i],
                end: points[(i + 1) % 4],
            })
            .collect()
    };
    let stock = create_extrude_profile(
        BodyId("annular-shell".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: rectangle(0., 0., 6., 4.),
            holes: vec![rectangle(2., 1., 4., 3.)],
        },
        Vec3::new(0., 0., 3.),
        T,
    )
    .unwrap();
    let opening = select(&stock, Vec3::unit_z());
    let cap = stock.faces.iter().find(|f| f.id == opening).unwrap();
    let before = stock.clone();
    let edit = shell_openings(&stock, &[opening.clone()], 0.25, T).unwrap();
    let out = &edit.body;
    let [change] = edit.evolution.split.as_slice() else {
        panic!("the source cap is the only split entity");
    };
    assert_eq!(change.from.entity, TopologyId::Face(opening.clone()));
    let [a, z] = change.into.as_slice() else {
        panic!("annular subtraction must leave exactly two material regions");
    };
    let region = |r: &TopologyRef| {
        out.faces
            .iter()
            .find(|f| r.entity == TopologyId::Face(f.id.clone()))
            .unwrap()
    };
    let (flange, liner) = (region(a), region(z));
    assert_eq!(flange.outer_loop, cap.outer_loop);
    assert_eq!(liner.inner_loops, cap.inner_loops);
    assert_eq!(flange.surface, cap.surface);
    assert_eq!(liner.surface, cap.surface);
    assert!(stock.loops.iter().all(|l| out.loops.contains(l)));
    assert!(stock.coedges.iter().all(|c| out.coedges.contains(c)));
    assert!(stock.edges.iter().all(|e| out.edges.contains(e)));
    assert_eq!(out.shells.len(), 1);
    assert_eq!(out.shells[0].kind, ShellKind::Outer);
    assert_eq!(shell_characteristic(out), 0);
    twin_check(out);
    let m = measure(out).unwrap();
    near(m.volume, 97. / 4.);
    near(m.area, 201.);
    near(m.centroid.x, 3.);
    near(m.centroid.y, 2.);
    near(m.centroid.z, 1021. / 776.);
    let display = crate::brep::v2::tessellate::tessellate(out, 0.001).unwrap();
    assert!(display.triangle_face_ids.contains(&flange.id));
    assert!(display.triangle_face_ids.contains(&liner.id));
    assert!(out
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
    assert!(shell_openings(&stock, &[opening], 1.01, T).is_err());
    assert_eq!(stock, before);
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

#[test]
fn engineering_shell_decimal_rotation_and_scale1d_keeps_real_rims_and_cavity() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        fillet::shell_offset::shell_solid,
        session::KernelSessionV2,
    };
    let d = 0.15;
    for skew in [false, true] {
        let (s, c) = 30_f64.to_radians().sin_cos();
        let mut source = block();
        source.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(0.15, 0.23, 0.),
            x_axis: Vec3::new(c, s, 0.),
            y_axis: Vec3::new(-s, c, 0.),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let top = select(&source, Vec3::unit_z());
        let bottom = select(&source, -Vec3::unit_z());
        let front = select(&source, -Vec3::unit_y());
        let right = select(&source, Vec3::unit_x());
        let mut live = KernelSessionV2::new("engineering-shell").unwrap();
        live.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&source).unwrap(),
        })
        .unwrap();
        if skew {
            live.execute(serde_json::from_value(serde_json::json!({
                "type": "transform_batch",
                "targets": [{"kind":"entity","id":source.id.0}],
                "transform": {"kind":"scale_axis","world_pivot":{"x":0.15,"y":0.23,"z":0.},"world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}
            })).unwrap()).unwrap();
        }
        let b = live.body(&EntityIdV2(source.id.0.clone())).unwrap();
        let nfront = normal(b.faces.iter().find(|f| f.id == front).unwrap(), OP).unwrap();
        let nright = normal(b.faces.iter().find(|f| f.id == right).unwrap(), OP).unwrap();
        if skew {
            assert!(
                nfront.dot(nright).abs() > 1e-3,
                "real nonorthogonal Scale1D incidence"
            );
        }
        let original_volume = measure(b).unwrap().volume;
        for open in [
            vec![],
            vec![top.clone()],
            vec![top.clone(), bottom.clone()],
            vec![top.clone(), front.clone()],
            vec![top.clone(), front.clone(), right.clone()],
            vec![front.clone(), right.clone()],
        ] {
            let mut ratio = 1.;
            // Independent parallelepiped support-distance volume formula:
            // fixed orientation, inner volume scales along each of three
            // oblique directions by its fractional retained slab depth.
            for id in [&top, &front, &right] {
                let f = b.faces.iter().find(|f| &f.id == id).unwrap();
                let n = normal(f, OP).unwrap();
                let opp = b
                    .faces
                    .iter()
                    .find(|q| normal(q, OP).unwrap().dot(n) < -1. + 1e-9)
                    .unwrap();
                let depth = (frame(f, OP).unwrap().origin - frame(opp, OP).unwrap().origin)
                    .dot(n)
                    .abs();
                let shifted =
                    usize::from(!open.contains(id)) + usize::from(!open.contains(&opp.id));
                ratio *= 1. - (shifted as f64) * d / depth;
            }
            let cut = if open.is_empty() {
                shell_solid(b, ShellId("engineering-cavity".into()), d, T)
            } else {
                shell_openings(b, &open, d, T)
            };
            let r = cut.unwrap_or_else(|e| panic!("skew={skew} openings={open:?}: {e:?}"));
            let out = &r.body;
            validate::validate(out, T).unwrap();
            twin_check(out);
            near(measure(out).unwrap().volume, original_volume * (1. - ratio));
            assert_eq!(out.placement, b.placement);
            assert_eq!(out.shells.len(), if open.is_empty() { 2 } else { 1 });
            let mut saved = KernelSessionV2::new("shell-saved").unwrap();
            saved
                .execute(KernelCommandV2::ImportBrep {
                    archive: serde_json::to_string(out).unwrap(),
                })
                .unwrap();
            let bytes = saved.export_checkpoint_json().unwrap();
            let cold = KernelSessionV2::import_checkpoint_json("shell-cold", &bytes).unwrap();
            assert_eq!(cold.body(&EntityIdV2(out.id.0.clone())).unwrap(), out);
            assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
        }
    }
}

#[test]
fn concave_l_stock_sealed_and_shared_apertures_actual_volume_and_cold_open() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        fillet::shell_offset::shell_solid,
        session::KernelSessionV2,
    };
    let xy = [[0., 0.], [6., 0.], [6., 2.], [2., 2.], [2., 5.], [0., 5.]];
    let mut b = create_extrude_profile(
        BodyId("l-shell".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: segments_fixture(&xy),
            holes: vec![],
        },
        Vec3::new(0., 0., 3.),
        T,
    )
    .unwrap();
    let (s, c) = 30_f64.to_radians().sin_cos();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0.15, 0.23, 0.),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let top = select(&b, Vec3::unit_z());
    let bottom = select(&b, -Vec3::unit_z());
    // IDs distinguish the finite side of the lower bar from the parallel
    // reentrant side. No selection by infinite supporting plane.
    let south = FaceId("side:0:0".into());
    let east = FaceId("side:0:1".into());
    for d in [0.15, 0.25] {
        let full = (6. - 2. * d) * (2. - 2. * d) + (2. - 2. * d) * 3.;
        let south_open = (6. - 2. * d) * (2. - d) + (2. - 2. * d) * 3.;
        for (open, expected) in [
            (vec![], 54. - full * (3. - 2. * d)),
            (vec![top.clone()], 54. - full * (3. - d)),
            (vec![top.clone(), bottom.clone()], 54. - full * 3.),
            (
                vec![top.clone(), south.clone()],
                54. - south_open * (3. - d),
            ),
            (
                vec![top.clone(), south.clone(), east.clone()],
                54. - (south_open + d * (2. - d)) * (3. - d),
            ),
        ] {
            let r = if open.is_empty() {
                shell_solid(&b, ShellId("l-void".into()), d, T)
            } else {
                shell_openings(&b, &open, d, T)
            }
            .unwrap();
            let out = &r.body;
            validate::validate(out, T).unwrap();
            twin_check(out);
            near(measure(out).unwrap().volume, expected);
            assert_eq!(out.shells.len(), if open.is_empty() { 2 } else { 1 });
            assert_eq!(out.placement, b.placement);
            let mut live = KernelSessionV2::new("l-shell-save").unwrap();
            live.execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(out).unwrap(),
            })
            .unwrap();
            let file = live.export_checkpoint_json().unwrap();
            let cold = KernelSessionV2::import_checkpoint_json("l-shell-cold", &file).unwrap();
            assert_eq!(cold.body(&EntityIdV2(out.id.0.clone())).unwrap(), out);
            assert_eq!(cold.export_checkpoint_json().unwrap(), file);
        }
    }
}

fn segments_fixture(xy: &[[f64; 2]]) -> Vec<ProfileSegment> {
    xy.iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}
