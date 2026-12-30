//! Public constant-V split across all four real rational sheet charts.
use std::collections::BTreeSet;
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        measure::spline_area_bounds,
        session::KernelSessionV2,
        tessellate::tessellate,
        validate::validate,
        BrepBodyV2, Curve3D, Orientation, PCurve2D, ShellKind, Surface3D, TopologyId,
    },
    NurbsCurve,
};

const TOL: f64 = 1e-9;
const AREA_ERROR: f64 = 1e-7;
const Z: f64 = 0.75;

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("periodic_strip_case.json")).unwrap()
}
fn setup(rows: &[serde_json::Value]) -> KernelSessionV2 {
    let mut live = KernelSessionV2::new("periodic-strip-mixed-cut").unwrap();
    for command in rows {
        live.execute(serde_json::from_value::<Cmd>(command.clone()).unwrap())
            .unwrap();
    }
    live
}
fn eid(id: &str) -> EntityIdV2 {
    EntityIdV2(id.into())
}
fn master(c: &NurbsCurve) -> Vec<u8> {
    serde_json::to_vec(c).unwrap()
}
fn translated_original(b: &BrepBodyV2) -> BTreeSet<Vec<u8>> {
    b.edges
        .iter()
        .filter_map(|e| match &e.curve {
            Curve3D::NurbsCurve { curve } if curve.control_points.iter().all(|p| p.pos.z == 0.) => {
                let mut curve = curve.clone();
                for pole in &mut curve.control_points {
                    pole.pos.z = Z;
                }
                Some(master(&curve))
            }
            _ => None,
        })
        .collect()
}
fn section_masters(b: &BrepBodyV2) -> BTreeSet<Vec<u8>> {
    b.edges
        .iter()
        .filter_map(|e| match &e.curve {
            Curve3D::NurbsCurve { curve } if curve.control_points.iter().all(|p| p.pos.z == Z) => {
                assert_eq!((curve.degree, curve.control_points.len()), (2, 3));
                assert_eq!((e.domain.min, e.domain.max), curve.domain());
                Some(master(curve))
            }
            _ => None,
        })
        .collect()
}
fn chi(b: &BrepBodyV2) -> isize {
    b.vertices.len() as isize - b.edges.len() as isize
        + b.faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>()
}

fn owns_periodic_closure(b: &BrepBodyV2) {
    let mut closure = 0;
    for edge in b
        .edges
        .iter()
        .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
    {
        let uses: Vec<_> = b.coedges.iter().filter(|c| c.edge == edge.id).collect();
        let [a, z] = uses.as_slice() else {
            panic!("expected two true interchart ruling uses")
        };
        assert_eq!(a.twin.as_ref(), Some(&z.id));
        assert_eq!(z.twin.as_ref(), Some(&a.id));
        assert_ne!(a.orientation, z.orientation);
        let (
            PCurve2D::Line {
                start: x, end: y, ..
            },
            PCurve2D::Line {
                start: p, end: q, ..
            },
        ) = (&a.pcurve, &z.pcurve)
        else {
            panic!("missing directed native axial pcurves")
        };
        assert_eq!(x[0], y[0]);
        assert_eq!(p[0], q[0]);
        assert_eq!(x[1], q[1]);
        assert_eq!(y[1], p[1]);
        closure += usize::from(x[0].min(p[0]) == 0. && x[0].max(p[0]) == 1.);
    }
    assert_eq!(
        closure, 1,
        "physical closure seam must have separate pcurves at 0 and 1"
    );
}

fn check_sheet(b: &BrepBodyV2, name: &str, i: usize, expected: &BTreeSet<Vec<u8>>, area: f64) {
    validate(b, TOL).unwrap();
    assert!(matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Open));
    assert_eq!(
        (b.faces.len(), b.vertices.len(), b.edges.len(), chi(b)),
        [(4, 8, 12, 0), (4, 8, 12, 0), (1, 4, 4, 1), (1, 8, 8, 0)][i],
        "{name}"
    );
    assert_eq!(
        &section_masters(b),
        expected,
        "all original section-master records: {name}"
    );
    if i <= 1 {
        assert!(b
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::NurbsSurface { .. })));
        owns_periodic_closure(b);
    } else {
        assert!(matches!(b.faces[0].surface, Surface3D::Plane { .. }));
        assert_eq!(b.faces[0].inner_loops.len(), i - 2);
        let words = b
            .coedges
            .iter()
            .filter_map(|c| match &c.pcurve {
                PCurve2D::NurbsCurve {
                    degree,
                    control_points,
                    ..
                } => {
                    assert_eq!((*degree, control_points.len()), (2, 3));
                    Some(c.orientation)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            words,
            vec![
                if i == 2 {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                };
                4
            ]
        );
    }

    let measured = spline_area_bounds(b, TOL, AREA_ERROR).unwrap();
    assert!(
        measured.lower <= area && area <= measured.upper,
        "{name}: {:?} !⊇ {area}",
        measured
    );
    assert!(measured.upper - measured.lower <= AREA_ERROR);
    let display = tessellate(b, 0.001).unwrap();
    assert_eq!(
        display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
        b.faces.iter().map(|f| &f.id).collect()
    );
    assert_eq!(
        display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
        b.edges.iter().map(|e| &e.id).collect()
    );
    if i == 3 {
        // The exterior display must not fill the hole. The test uses a
        // square strict subset of its true rational boundary, not a
        // substitute analytic circle or a mesh-derived native measure.
        for tri in display.mesh.indices.chunks_exact(3) {
            let p = |j: u32| display.mesh.positions[j as usize];
            let [a, c, d] = [p(tri[0]), p(tri[1]), p(tri[2])];
            let x = (a[0] + c[0] + d[0]) / 3.;
            let y = (a[1] + c[1] + d[1]) / 3.;
            assert!(
                !((x + 0.5).abs() < 0.25 && y.abs() < 0.25),
                "visual plugged real rational opening"
            );
        }
    }
}

#[test]
fn periodic_rational_sheet_split_preserves_four_true_master_owners_and_cold_history() {
    let f = fixture();
    let commands = f["commands"].as_array().unwrap();
    let mut live = setup(&commands[..3]);
    let stock = live.body(&eid("stock")).unwrap().clone();
    let cutter = live.body(&eid("cutter")).unwrap().clone();
    let ring = live.entity(&eid("ring")).unwrap().clone();
    let initial = live.export_checkpoint_json().unwrap();
    let revision = live.revision();
    let expected = translated_original(&stock);
    assert_eq!(expected.len(), 4);
    let edit: Cmd = serde_json::from_value(commands[3].clone()).unwrap();
    let preview = |s: &mut KernelSessionV2| {
        s.execute(Cmd::Preview {
            owner: "periodic-rational-split".into(),
            base_revision: revision,
            edit: Box::new(edit.clone()),
        })
        .unwrap()
        .output
    };
    let KernelOutputV2::Preview { lease, .. } = preview(&mut live) else {
        panic!("expected actual periodic split preview")
    };
    live.execute(Cmd::CancelPreview { lease }).unwrap();
    assert_eq!(live.export_checkpoint_json().unwrap(), initial);
    let KernelOutputV2::Preview { lease, change } = preview(&mut live) else {
        panic!("expected exact periodic split preview")
    };
    assert_eq!(live.export_checkpoint_json().unwrap(), initial);
    assert_eq!(
        change.removed.iter().cloned().collect::<BTreeSet<_>>(),
        [eid("stock"), eid("cutter")].into_iter().collect()
    );
    assert_eq!(
        change
            .topology
            .split
            .iter()
            .filter(|x| matches!(x.from.entity, TopologyId::Face(_)))
            .count(),
        5
    );
    let names = ["below", "above", "disk", "surround"];
    let mut products = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let item = live.preview_entity(&lease, &eid(name)).unwrap().unwrap();
        let b = item.body().unwrap();
        check_sheet(
            b,
            name,
            i,
            &expected,
            f["expected"]["areas"][*name].as_f64().unwrap(),
        );
        products.push(b.clone());
    }
    live.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(live.revision(), revision + 1);
    assert!(live.entity(&eid("stock")).is_none() && live.entity(&eid("cutter")).is_none());
    assert_eq!(live.entity(&eid("ring")), Some(&ring));

    let archive = live.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-periodic-split", &archive).unwrap();
    for (name, b) in names.iter().zip(&products) {
        assert_eq!(cold.body(&eid(name)).unwrap(), b);
    }
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(&eid("stock")).unwrap(), &stock);
    assert_eq!(cold.body(&eid("cutter")).unwrap(), &cutter);
    assert!(names.iter().all(|name| cold.entity(&eid(name)).is_none()));
    cold.execute(Cmd::Redo {}).unwrap();
    for (name, b) in names.iter().zip(&products) {
        assert_eq!(cold.body(&eid(name)).unwrap(), b);
    }
    println!(
        "freeform_periodic_strip valid=1 accepted_and_analytic=1 true_masters=4 open_products=4"
    );
}

#[test]
fn periodic_split_refuses_a_finite_cutter_that_does_not_cover_its_closed_section() {
    let mut f = fixture();
    let rows = f["commands"].as_array_mut().unwrap();
    for segment in rows[2]["profile"]["outer"].as_array_mut().unwrap() {
        for endpoint in ["start", "end"] {
            for v in segment[endpoint].as_array_mut().unwrap() {
                *v = serde_json::json!(v.as_f64().unwrap() * 0.125);
            }
        }
    }
    let mut live = setup(&rows[..3]);
    let initial = live.export_checkpoint_json().unwrap();
    let e = live
        .execute(Cmd::Preview {
            owner: "finite-periodic-cutter".into(),
            base_revision: live.revision(),
            edit: Box::new(serde_json::from_value::<Cmd>(rows[3].clone()).unwrap()),
        })
        .unwrap_err();
    assert!(
        e.to_string().contains("whole positive-weight section hull"),
        "{e}"
    );
    assert_eq!(live.export_checkpoint_json().unwrap(), initial);
}
