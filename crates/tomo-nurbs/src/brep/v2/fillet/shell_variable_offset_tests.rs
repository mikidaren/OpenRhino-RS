use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    RigidPlacement,
};
use tomo_geom::Plane;

const TOL: f64 = 1e-9;
fn identity() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn stock() -> BrepBodyV2 {
    create_box(BodyId("stock".into()), identity(), 6., 4., 2.).unwrap()
}
fn cavity() -> ShellId {
    ShellId("cavity".into())
}
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}
fn step_both(body: &BrepBodyV2) {
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(body, schema).unwrap();
        assert!(step.contains("BREP_WITH_VOIDS"));
        assert!(!step.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(*body, read_step(&step).unwrap());
    }
}
fn check_lineage(base: &BrepBodyV2, edited: &EditedBody) {
    let result = &edited.body;
    assert_eq!(result.id, base.id);
    assert_eq!(result.placement, base.placement);
    assert_eq!(result.shells.len(), 2);
    assert_eq!(result.shells[0], base.shells[0]);
    assert_eq!(result.shells[1].kind, ShellKind::Void);
    assert_eq!(result.shells[1].id, cavity());
    assert!(result.coedges.iter().all(|coedge| coedge.twin.is_some()));
    assert_eq!(edited.evolution.preserved, same_ids(base).preserved);
    let authored: BTreeSet<_> = edited
        .evolution
        .created
        .iter()
        .chain(edited.evolution.preserved.iter().map(|link| &link.to))
        .map(|key| (key.body.clone(), key.entity.clone()))
        .collect();
    let retained = same_ids(result).preserved;
    assert_eq!(authored.len(), retained.len());
    assert!(retained
        .iter()
        .all(|r| authored.contains(&(r.to.body.clone(), r.to.entity.clone()))));
    assert!(edited.evolution.created.iter().all(|r| r.body == base.id));
    assert!(edited.evolution.split.is_empty());
    assert!(edited.evolution.merged.is_empty());
    assert!(edited.evolution.deleted.is_empty());
    validate::validate(result, TOL).unwrap();
}

#[test]
fn wave_b_variable_shell_separates_inner_and_outer_and_roundtrips_ap214_ap242() {
    let base = stock();
    let exact_original = base.clone();
    for (i, o) in [(0.125, 0.25), (0.25, 0.125), (0., 0.375), (0.375, 0.)] {
        let edited = shell_solid_between(&base, cavity(), i, o, TOL).unwrap();
        check_lineage(&base, &edited);
        let m = measure(&edited.body).unwrap();
        close(m.bounds.min.x, -o);
        close(m.bounds.max.x, 6. + o);
        close(
            m.volume,
            (6. + 2. * o) * (4. + 2. * o) * (2. + 2. * o)
                - (6. - 2. * i) * (4. - 2. * i) * (2. - 2. * i),
        );
        // Neither the chart nor the persistent outer shell identity is rebuilt
        // when only the cavity moves.
        if o == 0. {
            assert_eq!(
                &edited.body.faces[..base.faces.len()],
                base.faces.as_slice()
            );
        }
        if i == 0. {
            let original_positions: Vec<_> = base.vertices.iter().map(|v| v.position).collect();
            let cavity_positions: Vec<_> = edited.body.vertices[base.vertices.len()..]
                .iter()
                .map(|v| v.position)
                .collect();
            assert_eq!(cavity_positions, original_positions);
        }
        step_both(&edited.body);
    }
    assert_eq!(base, exact_original);
}

fn oblique_prism() -> BrepBodyV2 {
    let xy = [[0., 0.], [3., 0.], [0., 4.]];
    let outer = xy
        .iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId("oblique".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        TOL,
    )
    .unwrap()
}

#[test]
fn wave_b_variable_shell_arbitrary_support_rows_are_order_independent_on_an_oblique_hull() {
    let base = oblique_prism();
    let rows = base
        .faces
        .iter()
        .map(|f| {
            let n = normal(f, OP).unwrap();
            let (inward, outward) = if n.z == 1. {
                (0.5, 0.25)
            } else if n.z == -1. {
                (0.25, 0.125)
            } else if n.y == -1. {
                (0.25, 0.)
            } else {
                (0.25, 0.125)
            };
            ShellSupportDistancesV2 {
                face: f.id.clone(),
                inward,
                outward,
            }
        })
        .collect::<Vec<_>>();
    let x = shell_solid_with_supports(&base, cavity(), &rows, TOL).unwrap();
    let reversed = rows.into_iter().rev().collect::<Vec<_>>();
    let y = shell_solid_with_supports(&base, cavity(), &reversed, TOL).unwrap();
    assert_eq!(x.body, y.body);
    assert_eq!(x.evolution, y.evolution);
    check_lineage(&base, &x);
    // Analytic area of 4*x + 3*y <= h, x,y >= 0 is h²/24.
    // Translate each lower corner onto the origin before evaluating h.
    let outer = 13.125_f64.powi(2) / 24. * 4.375;
    let inner = 9.0_f64.powi(2) / 24. * 3.25;
    close(measure(&x.body).unwrap().volume, outer - inner);
    // This authored 3–4–5 chart is valid at model tolerance but raw
    // STEP convex support cannot reproduce it exactly. Refuse rather than
    // silently reauthor the sloping boundary to make a round-trip pass.
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert!(matches!(
            write_step(&x.body, schema),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

#[test]
fn wave_b_variable_shell_keeps_five_millimetre_ligaments_in_local_survey_coordinates() {
    let mut base = stock();
    base.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e8, -1e8, 1000.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let i = 0.005;
    let o = 0.015;
    let x = shell_solid_between(&base, cavity(), i, o, TOL).unwrap();
    check_lineage(&base, &x);
    close(
        measure(&x.body).unwrap().volume,
        (6. + 2. * o) * (4. + 2. * o) * (2. + 2. * o)
            - (6. - 2. * i) * (4. - 2. * i) * (2. - 2. * i),
    );
    let cavity_vertices = &x.body.vertices[base.vertices.len()..];
    close(
        cavity_vertices
            .iter()
            .map(|v| v.position.x)
            .fold(f64::INFINITY, f64::min),
        i,
    );
    close(
        cavity_vertices
            .iter()
            .map(|v| v.position.x)
            .fold(f64::NEG_INFINITY, f64::max),
        6. - i,
    );
}

#[test]
fn wave_b_variable_shell_failures_leave_source_and_ids_unchanged() {
    let base = stock();
    let original = serde_json::to_vec(&base).unwrap();
    for (i, o) in [
        (-0.1, 0.1),
        (0.1, -0.1),
        (0., 0.),
        (0.1, TOL),
        (TOL / 2., 0.1),
        (f64::INFINITY, 0.),
        (f64::MAX, f64::MAX),
        (f64::NAN, 0.1),
    ] {
        assert!(
            matches!(
                shell_solid_between(&base, cavity(), i, o, TOL),
                Err(BrepV2Error::InvalidParameter { .. })
            ),
            "{i}, {o}"
        );
        assert_eq!(serde_json::to_vec(&base).unwrap(), original);
    }
    for i in [1. - TOL / 8., 1., 1.01] {
        assert!(shell_solid_between(&base, cavity(), i, 0.125, TOL).is_err());
        assert_eq!(serde_json::to_vec(&base).unwrap(), original);
    }
    for id in [
        base.shells[0].id.clone(),
        ShellId(base.id.0.clone()),
        ShellId(" ".into()),
    ] {
        assert!(matches!(
            shell_solid_between(&base, id, 0.125, 0.125, TOL),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }

    let mut rows = base
        .faces
        .iter()
        .map(|f| ShellSupportDistancesV2 {
            face: f.id.clone(),
            inward: 0.125,
            outward: 0.,
        })
        .collect::<Vec<_>>();
    assert!(shell_solid_with_supports(&base, cavity(), &rows[1..], TOL).is_err());
    let last = rows.len() - 1;
    let known = rows[last].face.clone();
    rows[last].face = rows[0].face.clone();
    assert!(matches!(
        shell_solid_with_supports(&base, cavity(), &rows, TOL),
        Err(BrepV2Error::InvalidParameter { .. })
    ));
    rows[last].face = FaceId("unowned".into());
    assert!(matches!(
        shell_solid_with_supports(&base, cavity(), &rows, TOL),
        Err(BrepV2Error::MissingReference(TopologyId::Face(_)))
    ));
    rows[last].face = known;
    assert!(shell_solid_with_supports(&base, cavity(), &rows, TOL).is_ok());
    assert_eq!(serde_json::to_vec(&base).unwrap(), original);

    let curved = create_cylinder(BodyId("curve".into()), identity(), 2., 3.).unwrap();
    assert!(matches!(
        shell_solid_between(&curved, cavity(), 0.125, 0.25, TOL),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn wave_b_variable_shell_support_rows_are_named_and_strict_through_json_bytes() {
    let input = r#"{"face":"south","inward":0.125,"outward":0.25}"#;
    let distances: ShellSupportDistancesV2 = serde_json::from_str(input).unwrap();
    assert_eq!(distances.face, FaceId("south".into()));
    assert_eq!((distances.inward, distances.outward), (0.125, 0.25));
    assert_eq!(serde_json::to_string(&distances).unwrap(), input);
    for bad in [
        r#"["south",0.125,0.25]"#,
        r#"{"face":"south","inward":0.125,"inward":0.25,"outward":0.25}"#,
        r#"{"face":"south","inward":0.125}"#,
        r#"{"face":"south","inward":0.125,"outward":0.25,"scale":2}"#,
    ] {
        assert!(
            serde_json::from_str::<ShellSupportDistancesV2>(bad).is_err(),
            "{bad}"
        );
    }
}

fn selected_support(body: &BrepBodyV2, direction: Vec3) -> FaceId {
    body.faces
        .iter()
        .find(|f| normal(f, OP).unwrap() == direction)
        .unwrap()
        .id
        .clone()
}

fn offset_open_supports(body: &BrepBodyV2, aper: &[FaceId]) -> Vec<ShellSupportDistancesV2> {
    body.faces
        .iter()
        .map(|f| {
            let normal = normal(f, OP).unwrap();
            let (inward, outward) = if aper.contains(&f.id) {
                (0., 0.)
            } else if normal.x == -1. {
                (0.125, 0.25)
            } else if normal.x == 1. {
                (0.25, 0.125)
            } else if normal.y == -1. {
                (0.375, 0.125)
            } else {
                (0., 0.25)
            };
            ShellSupportDistancesV2 {
                face: f.id.clone(),
                inward,
                outward,
            }
        })
        .collect()
}

#[test]
fn wave_b_variable_open_supports_two_apertures_closed_shell_and_exact_step() {
    let base = stock();
    let openings = [
        selected_support(&base, -Vec3::unit_z()),
        selected_support(&base, Vec3::unit_z()),
    ];
    let supports = offset_open_supports(&base, &openings);
    let edited = shell_solid_with_supports_and_openings(&base, &openings, &supports, TOL).unwrap();
    validate::validate(&edited.body, TOL).unwrap();
    assert_eq!(edited.body.id, base.id);
    assert_eq!(edited.body.placement, base.placement);
    assert_eq!(edited.body.shells.len(), 1);
    assert_eq!(edited.body.shells[0].kind, ShellKind::Outer);
    assert_eq!(edited.body.shells[0].id, base.shells[0].id);
    assert_eq!(edited.body.faces.len(), 10);
    for id in &openings {
        let original = base.faces.iter().find(|f| &f.id == id).unwrap();
        let rim = edited.body.faces.iter().find(|f| &f.id == id).unwrap();
        assert_eq!(rim.surface, original.surface);
        assert_eq!(rim.outer_loop, original.outer_loop);
        assert_eq!(rim.inner_loops.len(), 1);
    }
    assert!(edited.body.coedges.iter().all(|c| c.twin.is_some()));
    let m = measure(&edited.body).unwrap();
    // Meter-exact fixture: two opposite apertures share the original z
    // planes. The material volume is the outer minus inner XY area x 2 m.
    assert_eq!(m.volume, 2. * (6.375 * 4.375 - 5.625 * 3.625));
    assert_eq!(m.volume, 15.);
    assert_eq!(edited.evolution.preserved, same_ids(&base).preserved);
    assert!(edited
        .evolution
        .created
        .iter()
        .all(|key| key.body == base.id));
    assert!(edited.evolution.deleted.is_empty());
    let swap = [openings[1].clone(), openings[0].clone()];
    let reversed = supports.into_iter().rev().collect::<Vec<_>>();
    let second = shell_solid_with_supports_and_openings(&base, &swap, &reversed, TOL).unwrap();
    assert_eq!(
        serde_json::to_vec(&second.body).unwrap(),
        serde_json::to_vec(&edited.body).unwrap()
    );
    assert_eq!(second.evolution, edited.evolution);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&edited.body, schema).unwrap();
        assert!(step.contains("MANIFOLD_SOLID_BREP"));
        assert!(step.matches("FACE_BOUND(").count() >= 2);
        assert!(!step.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(read_step(&step).unwrap(), edited.body);
    }
}

#[test]
fn wave_b_variable_open_supports_uniform_composition_preserves_legacy_bytes() {
    let base = stock();
    let openings = [
        selected_support(&base, -Vec3::unit_z()),
        selected_support(&base, Vec3::unit_z()),
    ];
    let rows = base
        .faces
        .iter()
        .map(|f| ShellSupportDistancesV2 {
            face: f.id.clone(),
            inward: if openings.contains(&f.id) { 0. } else { 0.25 },
            outward: 0.,
        })
        .collect::<Vec<_>>();
    let legacy =
        crate::brep::v2::fillet::shell_open_faces::shell_open_faces(&base, &openings, 0.25, TOL)
            .unwrap();
    let composed = shell_solid_with_supports_and_openings(&base, &openings, &rows, TOL).unwrap();
    assert_eq!(
        serde_json::to_vec(&legacy.body).unwrap(),
        serde_json::to_vec(&composed.body).unwrap()
    );
    assert_eq!(legacy.evolution, composed.evolution);
}

#[test]
fn wave_b_uniform_adjacent_apertures_keep_public_body_and_lineage() {
    use crate::brep::v2::{command::EntityIdV2, session::KernelSessionV2};

    let base = stock();
    let id = EntityIdV2::from(&base.id);
    let mut original = KernelSessionV2::new("uniform-adjacent-source").unwrap();
    original.import_bodies_atomic_at(0, vec![base]).unwrap();
    let checkpoint = original.export_checkpoint_json().unwrap();
    let recovered =
        KernelSessionV2::import_checkpoint_json("uniform-adjacent-recovered", &checkpoint).unwrap();
    let source = recovered.body(&id).unwrap();
    let openings = [
        selected_support(source, Vec3::unit_z()),
        selected_support(source, Vec3::unit_x()),
    ];
    let supports = source
        .faces
        .iter()
        .map(|f| ShellSupportDistancesV2 {
            face: f.id.clone(),
            inward: if openings.contains(&f.id) { 0. } else { 0.25 },
            outward: 0.,
        })
        .collect::<Vec<_>>();

    let legacy =
        crate::brep::v2::fillet::shell_openings::shell_openings(source, &openings, 0.25, TOL)
            .unwrap();
    let composed =
        shell_solid_with_supports_and_openings(source, &openings, &supports, TOL).unwrap();
    assert_eq!(composed, legacy);
    assert_eq!(
        serde_json::to_vec(&composed.body).unwrap(),
        serde_json::to_vec(&legacy.body).unwrap()
    );
    assert_eq!(recovered.export_checkpoint_json().unwrap(), checkpoint);
}

#[test]
fn wave_b_variable_open_supports_refuse_contact_shift_and_near_collapse() {
    let base = stock();
    let unchanged = serde_json::to_vec(&base).unwrap();
    let openings = [
        selected_support(&base, -Vec3::unit_z()),
        selected_support(&base, Vec3::unit_z()),
    ];
    let adjacent = [
        openings[1].clone(),
        selected_support(&base, Vec3::unit_x()),
        selected_support(&base, Vec3::unit_y()),
    ];
    let rows = offset_open_supports(&base, &adjacent);
    let triple = shell_solid_with_supports_and_openings(&base, &adjacent, &rows, TOL).unwrap();
    validate::validate(&triple.body, TOL).unwrap();
    assert_eq!(
        (
            triple.body.vertices.len(),
            triple.body.edges.len(),
            triple.body.faces.len()
        ),
        (14, 21, 9)
    );
    let mut rows = offset_open_supports(&base, &openings);
    rows.iter_mut()
        .find(|x| x.face == openings[0])
        .unwrap()
        .outward = 0.125;
    assert!(matches!(
        shell_solid_with_supports_and_openings(&base, &openings, &rows, TOL),
        Err(BrepV2Error::InvalidParameter { .. })
    ));
    let rows = offset_open_supports(&base, &openings);
    for inward in [3. - TOL / 8., 3., 3. + TOL] {
        let mut near = rows.clone();
        for normal in [-Vec3::unit_x(), Vec3::unit_x()] {
            let id = selected_support(&base, normal);
            near.iter_mut().find(|x| x.face == id).unwrap().inward = inward;
        }
        assert!(shell_solid_with_supports_and_openings(&base, &openings, &near, TOL).is_err());
        assert_eq!(serde_json::to_vec(&base).unwrap(), unchanged);
    }
}

#[test]
fn wave_b_variable_shell_command_failure_preserves_preview_and_cold_redo() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::json;
    let original = stock();
    let mut s = KernelSessionV2::new("support/transaction").unwrap();
    let id = EntityIdV2::from(&original.id);
    s.import_bodies_atomic_at(0, vec![original.clone()])
        .unwrap();
    let preview = s
        .execute(KernelCommandV2::Preview {
            owner: "pointer".into(),
            base_revision: 1,
            edit: Box::new(KernelCommandV2::Move {
                body: original.id.clone(),
                world_displacement: Vec3::new(1., 0., 0.),
            }),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        panic!("expected a move preview");
    };
    let before = s.export_checkpoint_json().unwrap();
    let good_rows = original
        .faces
        .iter()
        .map(|f| ShellSupportDistancesV2 {
            face: f.id.clone(),
            inward: 0.125,
            outward: 0.25,
        })
        .collect::<Vec<_>>();
    let mut bad_rows = good_rows.clone();
    bad_rows.last_mut().unwrap().inward = -0.125;
    let partial =
        json!({"type":"shell_support_offsets","body":id,"void_shell":cavity(),"supports":bad_rows});
    for wire in [
        partial,
        json!({"type":"shell_between","body":id,"void_shell":cavity(),"inward":1.0,"outward":0.25}),
    ] {
        let command: KernelCommandV2 = serde_json::from_value(wire).unwrap();
        assert!(command.is_mutating());
        assert!(s.execute_at(1, command).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.active_preview(), Some(&lease));
    }
    let wire = json!({"type":"shell_support_offsets","body":id,"void_shell":cavity(),"supports":good_rows});
    let cmd: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
    assert!(cmd.is_mutating());
    let committed = s.execute_at(1, cmd).unwrap();
    assert_eq!((committed.base_revision, committed.revision), (1, 2));
    assert!(s.active_preview().is_none());
    let body = s.body(&id).unwrap().clone();
    assert_eq!(body.shells[1].id, cavity());
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id).unwrap(), &original);
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("support/reopened", &archive).unwrap();
    assert_eq!(cold.history_depths(), (1, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &body);
}

#[test]
fn wave_b_variable_open_supports_command_replays_and_refuses_atomically() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    let base = stock();
    let entity = EntityIdV2::from(&base.id);
    let openings = [
        selected_support(&base, -Vec3::unit_z()),
        selected_support(&base, Vec3::unit_z()),
    ];
    let supports = offset_open_supports(&base, &openings);
    let expected =
        shell_solid_with_supports_and_openings(&base, &openings, &supports, TOL).unwrap();
    let mut session = KernelSessionV2::new("open-asymmetric-shell").unwrap();
    session
        .import_bodies_atomic_at(0, vec![base.clone()])
        .unwrap();
    let original = session.export_checkpoint_json().unwrap();
    let mut bad_supports = supports.clone();
    bad_supports
        .iter_mut()
        .find(|s| s.face == openings[1])
        .unwrap()
        .outward = 0.125;
    let bad = KernelCommandV2::ShellSupportOffsetsWithOpenings {
        body: base.id.clone(),
        opening_faces: openings.to_vec(),
        supports: bad_supports,
    };
    assert!(session.execute_at(1, bad).is_err());
    assert_eq!(session.revision(), 1);
    assert_eq!(session.export_checkpoint_json().unwrap(), original);
    let command = KernelCommandV2::ShellSupportOffsetsWithOpenings {
        body: base.id.clone(),
        opening_faces: openings.to_vec(),
        supports,
    };
    let named = serde_json::to_vec(&command).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_slice(&named).unwrap();
    assert!(decoded.is_mutating());
    let receipt = session.execute_at(1, decoded).unwrap();
    let KernelOutputV2::Edited { change } = receipt.output else {
        panic!("expected shell commit");
    };
    assert_eq!(change.topology, expected.evolution);
    assert_eq!(session.revision(), 2);
    assert_eq!(session.body(&entity).unwrap(), &expected.body);
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.body(&entity).unwrap(), &base);
    let before_redo = session.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("open-asymmetric-shell-cold", &before_redo)
            .unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&entity).unwrap(), &expected.body);
}

#[test]
fn wave_b_asymmetric_adjacent_apertures_and_chain_exact_step() {
    let base = stock();
    let top = selected_support(&base, Vec3::unit_z());
    let east = selected_support(&base, Vec3::unit_x());
    let west = selected_support(&base, -Vec3::unit_x());
    for (selected, volume, area, slices) in [
        (vec![top.clone(), east.clone()], 20.8359375, 120.40625, 2),
        (vec![top.clone(), east, west], 17.71875, 104.90625, 4),
    ] {
        let mut rows = offset_open_supports(&base, &selected);
        for row in &mut rows {
            if row.face == selected_support(&base, -Vec3::unit_z()) {
                row.inward = 0.25;
                row.outward = 0.125;
            }
        }
        let edited = shell_solid_with_supports_and_openings(&base, &selected, &rows, TOL).unwrap();
        let measured = measure(&edited.body).unwrap();
        close(measured.volume, volume);
        close(measured.area, area);
        assert_eq!(
            (
                edited.body.vertices.len(),
                edited.body.edges.len(),
                edited.body.faces.len()
            ),
            (16, 24, 10)
        );
        assert!(edited
            .body
            .faces
            .iter()
            .all(|face| face.inner_loops.is_empty()));
        let split_edges: Vec<_> = edited
            .evolution
            .split
            .iter()
            .filter(|s| matches!(s.from.entity, TopologyId::Edge(_)))
            .collect();
        assert!(split_edges.iter().all(|s| s.into.len() == 2));
        assert_eq!(
            split_edges.iter().map(|s| s.into.len()).sum::<usize>(),
            slices
        );
        let top_split = edited
            .evolution
            .split
            .iter()
            .find(|s| s.from.entity == TopologyId::Face(top.clone()));
        assert_eq!(top_split.map(|s| s.into.len()), (slices == 4).then_some(2));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let raw = write_step(&edited.body, schema).unwrap();
            assert!(raw.contains("MANIFOLD_SOLID_BREP("));
            assert_eq!(read_step(&raw).unwrap(), edited.body);
        }
        rows.reverse();
        let reverse = selected.into_iter().rev().collect::<Vec<_>>();
        assert_eq!(
            shell_solid_with_supports_and_openings(&base, &reverse, &rows, TOL).unwrap(),
            edited
        );
    }
}

#[test]
fn wave_b_asymmetric_adjacent_rejects_local_rail_collapse_despite_large_material() {
    use crate::brep::v2::{command::EntityIdV2, session::KernelSessionV2};

    let base = stock();
    let id = EntityIdV2::from(&base.id);
    let mut session = KernelSessionV2::new("rail-clearance-source").unwrap();
    session.import_bodies_atomic_at(0, vec![base]).unwrap();
    let checkpoint = session.export_checkpoint_json().unwrap();
    let source = session.body(&id).unwrap();
    let openings = [
        selected_support(source, Vec3::unit_x()),
        selected_support(source, Vec3::unit_z()),
    ];
    let mut rows = offset_open_supports(source, &openings);
    let bottom = selected_support(source, -Vec3::unit_z());
    let row = rows.iter_mut().find(|r| r.face == bottom).unwrap();
    row.inward = 0.25;
    row.outward = 0.125;
    let ends = [
        selected_support(source, -Vec3::unit_y()),
        selected_support(source, Vec3::unit_y()),
    ];
    let supports = |gap: f64| {
        let mut probe = rows.clone();
        for s in &mut probe {
            if ends.contains(&s.face) {
                s.inward = 2. - gap / 2.;
            }
        }
        probe
    };
    let tolerance = 2_f64.powi(-26);
    let outer_volume = 6.25 * 4.375 * 2.125;
    let inner_section = 5.875 * 1.75;
    let admissible_gap = 0.125;
    let safe = shell_solid_with_supports_and_openings(
        source,
        &openings,
        &supports(admissible_gap),
        tolerance,
    )
    .unwrap();
    close(
        measure(&safe.body).unwrap().volume,
        outer_volume - inner_section * admissible_gap,
    );

    for gap in [tolerance / 4., 0., -tolerance / 4.] {
        // The regularized volume remains large even when the aperture's
        // shared inner rail is too short, coincident, or inverted.
        assert!(outer_volume - inner_section * gap.max(0.) > 58.);
        assert!(shell_solid_with_supports_and_openings(
            source,
            &openings,
            &supports(gap),
            tolerance,
        )
        .is_err());
        assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    }
}
