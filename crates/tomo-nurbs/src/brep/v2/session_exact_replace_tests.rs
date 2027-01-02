use super::*;
use crate::brep::v2::command::KernelCommandV2 as Cmd;
use crate::brep::v2::session_document::*;
use crate::brep::v2::*;
use tomo_geom::Plane;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn chart() -> KernelLocalPlaneV2 {
    KernelLocalPlaneV2 {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    }
}
fn line(s: &mut KernelSessionV2, name: &str, a: Vec3, b: Vec3) {
    s.execute(Cmd::Line {
        id: id(name),
        start: a,
        end: b,
    })
    .unwrap();
}
fn join(src: &[&str], out: &str) -> Cmd {
    join_with_closure(src, out, false)
}
fn join_with_closure(src: &[&str], out: &str, closed: bool) -> Cmd {
    Cmd::ReplaceExact {
        edit: ExactReplacementV2::Join {
            sources: src.iter().map(|s| id(s)).collect(),
            result: id(out),
            chart: chart(),
            closed,
            object_ids: vec![],
        },
    }
}
fn split(src: &[&str], cut: &[&str], points: Vec<Vec3>, prefix: &str) -> Cmd {
    Cmd::ReplaceExact {
        edit: ExactReplacementV2::SplitBatch {
            targets: src.iter().map(|s| id(s)).collect(),
            cutters: cut.iter().map(|s| id(s)).collect(),
            points,
            chart: chart(),
            output_prefix: prefix.into(),
        },
    }
}
fn uid(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
fn doc(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    s.execute(Cmd::DocumentEdit { edit }).unwrap();
}
#[test]
fn exact_replace_join_removes_sources_restores_graph_groups_and_replays() {
    let mut s = KernelSessionV2::new("join").unwrap();
    line(&mut s, "a", Vec3::zero(), v(2., 0., 0.));
    line(&mut s, "b", v(2., 1., 0.), v(2., 0., 0.));
    doc(
        &mut s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(1),
            name: "墙".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    let rows = ["a", "b"]
        .iter()
        .enumerate()
        .map(|(i, n)| DocumentObjectV2 {
            id: uid(i as u32 + 2),
            name: n.to_string(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id(n) },
        })
        .collect();
    doc(&mut s, DocumentEditV2::Attach(rows));
    doc(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(9),
            name: "pair".into(),
            members: vec![uid(2), uid(3)],
        }),
    );
    let before = s.document_graph().unwrap().clone();
    let revision = s.revision();
    let wire = serde_json::to_value(join(&["a", "b"], "joined")).unwrap();
    let reply = s.execute(serde_json::from_value(wire).unwrap()).unwrap();
    assert_eq!(reply.revision, revision + 1);
    assert!(s.entity(&id("a")).is_none() && s.entity(&id("b")).is_none());
    assert_eq!(s.document_graph().unwrap().objects.len(), 1);
    assert_eq!(s.document_graph().unwrap().objects[0].layer, uid(1));
    assert_eq!(
        s.document_graph().unwrap().groups[0].members,
        vec![s.document_graph().unwrap().objects[0].id.clone()]
    );
    let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = s.entity(&id("joined")).unwrap()
    else {
        panic!("expected exact polyline")
    };
    assert_eq!(curve.control_points.len(), 3);
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before));
    assert_eq!(cold.entities().count(), 2);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 1);
}
#[test]
fn exact_replace_split_two_targets_by_curve_and_abort_last_miss_without_leak() {
    let mut s = KernelSessionV2::new("split").unwrap();
    for (n, y) in [("a", 0.), ("b", 2.), ("miss", 8.)] {
        line(&mut s, n, v(0., y, 0.), v(4., y, 0.));
    }
    line(&mut s, "knife", v(2., -1., 0.), v(2., 4., 0.));
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(split(&["a", "miss"], &["knife"], vec![], "fresh"))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(split(&["a", "b"], &["knife"], vec![], "fresh"))
        .unwrap();
    for (i, y) in [0., 2.].into_iter().enumerate() {
        for (j, (u, w)) in [(0., 2.), (2., 4.)].into_iter().enumerate() {
            let k = id(&format!("fresh:{i}:{j}"));
            assert_eq!(
                s.entity(&k),
                Some(&KernelEntityV2::Curve {
                    id: k.clone(),
                    curve: Curve3D::Line {
                        start: v(u, y, 0.),
                        end: v(w, y, 0.)
                    }
                })
            );
        }
    }
    assert!(s.entity(&id("knife")).is_some());
    s.execute(Cmd::Undo {}).unwrap();
    assert!(s.entity(&id("a")).is_some() && s.entity(&id("b")).is_some());
    assert_eq!(s.entities().count(), 4);
}
#[test]
fn exact_replace_split_non_dyadic_line_parameter_directly_from_real_point_and_reject_off_line() {
    let mut s = KernelSessionV2::new("point split").unwrap();
    line(&mut s, "axis", v(3., 6., 9.), Vec3::zero());
    s.execute(Cmd::Point {
        id: id("p"),
        point: v(1., 2., 3.),
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(split(&["axis"], &[], vec![v(1., 2., 3. + 1e-14)], "p"))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(split(&["axis"], &["p"], vec![], "g")).unwrap();
    assert_eq!(
        s.entity(&id("g:0:0")),
        Some(&KernelEntityV2::Curve {
            id: id("g:0:0"),
            curve: Curve3D::Line {
                start: v(3., 6., 9.),
                end: v(1., 2., 3.)
            }
        })
    );
    assert!(s.entity(&id("p")).is_some());
}
fn box_body(name: &str, w: f64, d: f64, h: f64) -> BrepBodyV2 {
    primitives::create_box(
        BodyId(name.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        w,
        d,
        h,
    )
    .unwrap()
}
fn extract_face(body: &BrepBodyV2, idx: usize, name: &str) -> BrepBodyV2 {
    let mut b = body.clone();
    b.id = BodyId(name.into());
    let f = b.faces[idx].clone();
    b.faces = vec![f.clone()];
    b.shells[0].kind = ShellKind::Open;
    b.shells[0].faces = vec![f.id];
    b.loops.retain(|l| Some(&l.id) == f.outer_loop.as_ref());
    b.coedges.retain(|c| b.loops[0].coedges.contains(&c.id));
    for c in &mut b.coedges {
        c.twin = None
    }
    b.edges.retain(|e| b.coedges.iter().any(|c| c.edge == e.id));
    b.vertices
        .retain(|v| b.edges.iter().any(|e| e.start == v.id || e.end == v.id));
    validate::validate(&b, GEOMETRY_TOLERANCE).unwrap();
    b
}
#[test]
fn exact_replace_sew_two_real_planar_faces_creates_one_twin_pair_and_cold_undo() {
    let big = box_body("box", 2., 3., 4.);
    let a = extract_face(&big, 0, "a");
    let b = (1..6)
        .map(|i| extract_face(&big, i, "b"))
        .find(|b| {
            a.vertices
                .iter()
                .filter(|v| b.vertices.iter().any(|w| v.position == w.position))
                .count()
                == 2
        })
        .unwrap();
    let mut s = KernelSessionV2::new("surface").unwrap();
    s.import_entities_atomic_at(
        0,
        vec![
            KernelEntityV2::Body { body: a },
            KernelEntityV2::Body { body: b },
        ],
    )
    .unwrap();
    s.execute(join(&["a", "b"], "joined")).unwrap();
    let body = s.body(&id("joined")).unwrap();
    assert_eq!(
        (body.faces.len(), body.edges.len(), body.vertices.len()),
        (2, 7, 6)
    );
    assert_eq!(body.coedges.iter().filter(|c| c.twin.is_some()).count(), 2);
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 2);
}
#[test]
fn exact_replace_join_unsorted_three_dimensional_lines_and_refuse_an_ambiguous_branch() {
    let mut s = KernelSessionV2::new("3d-chain").unwrap();
    line(&mut s, "a", Vec3::zero(), v(1., 2., 3.));
    line(&mut s, "c", v(2., 5., 3.), v(3., 7., 6.));
    line(&mut s, "b", v(2., 5., 3.), v(1., 2., 3.));
    line(&mut s, "branch", v(1., 2., 3.), v(2., 1., 3.));
    let initial = s.export_checkpoint_json().unwrap();
    assert!(s.execute(join(&["a", "c", "b", "branch"], "out")).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), initial);
    s.execute(join(&["a", "c", "b"], "out")).unwrap();
    let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = s.entity(&id("out")).unwrap()
    else {
        panic!()
    };
    let poles: Vec<_> = curve.control_points.iter().map(|p| p.pos).collect();
    assert_eq!(
        poles,
        vec![Vec3::zero(), v(1., 2., 3.), v(2., 5., 3.), v(3., 7., 6.)]
    );
}

fn linear_join_result(s: &KernelSessionV2) -> &crate::NurbsCurve {
    let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = s.entity(&id("out")).unwrap()
    else {
        panic!("expected a joined polyline")
    };
    curve
}

#[test]
fn exact_replace_join_welds_a_unique_3d_gap_without_a_bridge_or_moving_exact_vertices() {
    let mut s = KernelSessionV2::new("gapped 3d chain").unwrap();
    let (a, b, c, d) = (
        v(-1., -2., 3.),
        v(1., 2., 3.),
        v(2., 5., 3.),
        v(3., 7., 6.),
    );
    let near_b = b + v(3e-10, -4e-10, 5e-10);
    line(&mut s, "a", a, b);
    line(&mut s, "b", c, near_b);
    line(&mut s, "c", d, c);

    let revision = s.revision();
    s.execute(join(&["a", "c", "b"], "out")).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(s.entities().count(), 1);
    let curve = linear_join_result(&s);
    assert!(!curve.closed);
    assert_eq!(curve.degree, 1);
    assert_eq!(curve.knots, [0., 0., 1., 2., 3., 3.]);
    let poles: Vec<_> = curve.control_points.iter().map(|p| p.pos).collect();
    assert_eq!(poles.len(), 4);
    assert_eq!((poles[0], poles[2], poles[3]), (a, c, d));
    let half_gap = b.distance(near_b) * 0.5;
    assert!((poles[1].distance(b) - half_gap).abs() < 1e-14);
    assert!((poles[1].distance(near_b) - half_gap).abs() < 1e-14);
    for (i, (start, end)) in [(a, b), (near_b, c), (c, d)].into_iter().enumerate() {
        for t in [0., 0.25, 0.5, 0.75, 1.] {
            assert!(
                curve.evaluate(i as f64 + t).distance(start.lerp(end, t)) <= GEOMETRY_TOLERANCE
            );
        }
    }
}

#[test]
fn exact_replace_join_keeps_loop_direction_and_reopens_welded_closure_with_history() {
    let (a, b, c) = (v(2., 3., 4.), v(3., 6., 5.), v(4., 2., 6.));
    let names = ["c", "b", "a"];
    for gap in [Vec3::zero(), v(3e-10, -4e-10, 5e-10)] {
        let mut s = KernelSessionV2::new("directed join loop").unwrap();
        line(&mut s, "a", a, b);
        line(&mut s, "b", c, b);
        line(&mut s, "c", a + gap, c);
        let sources = names.map(|name| s.entity(&id(name)).unwrap().clone());

        if gap != Vec3::zero() {
            // An already exact open chain remains open unless closure is
            // requested, even when its two free endpoints are nearly coincident.
            s.execute(join(&names, "open-result")).unwrap();
            let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve: open }, .. } = s.entity(&id("open-result")).unwrap() else { panic!("expected open joined polyline") };
            assert!(!open.closed);
            assert_eq!(open.evaluate(0.), a + gap);
            assert_eq!(open.evaluate(3.), a);
            s.execute(Cmd::Undo {}).unwrap();
            assert!(s.entity(&id("open-result")).is_none());
        }

        s.execute(join_with_closure(&names, "out", gap != Vec3::zero()))
            .unwrap();
        let curve = linear_join_result(&s);
        let seam = a + (((a + gap) - a) * 0.5);
        assert!(curve.closed);
        assert_eq!(curve.degree, 1);
        assert_eq!(curve.knots, [0., 0., 1., 2., 3., 3.]);
        let poles: Vec<_> = curve.control_points.iter().map(|p| p.pos).collect();
        assert_eq!(poles, [seam, c, b, seam]);
        assert_eq!(curve.evaluate(0.), curve.evaluate(3.));

        let output = s.entity(&id("out")).unwrap().clone();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
                .unwrap();
        assert_eq!(cold.entity(&id("out")), Some(&output));
        cold.execute(Cmd::Undo {}).unwrap();
        assert!(cold.entity(&id("out")).is_none());
        for (name, source) in names.into_iter().zip(&sources) {
            assert_eq!(cold.entity(&id(name)), Some(source));
        }
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.entities().count(), 1);
        assert_eq!(cold.entity(&id("out")), Some(&output));
    }
}

#[test]
fn exact_replace_join_refuses_out_of_range_ambiguous_or_disjoint_gaps_atomically() {
    let z = Vec3::zero();
    let t = GEOMETRY_TOLERANCE;
    for segments in [
        // Each coordinate is within tolerance, but the 3D distance is not.
        vec![
            (v(-1., 1., 0.), z),
            (v(0.7 * t, 0.7 * t, 0.7 * t), v(1., 2., 3.)),
        ],
        // Two candidates around one endpoint; neither selection order nor
        // chained proximity can resolve this three-way junction.
        vec![
            (v(-1., 1., 0.), z),
            (v(0.75 * t, 0., 0.), v(1., 2., 3.)),
            (v(-0.75 * t, 0., 0.), v(-2., 2., 3.)),
        ],
        // Two separate components, though each has a valid local repair.
        vec![
            (v(-1., 1., 0.), z),
            (v(0.5 * t, 0., 0.), v(1., 2., 3.)),
            (v(8., 9., 10.), v(8., 10., 11.)),
            (v(8., 10., 11. + 0.5 * t), v(9., 11., 12.)),
        ],
    ] {
        let mut s = KernelSessionV2::new("invalid join gap").unwrap();
        let names = &["a", "b", "c", "d"][..segments.len()];
        for (name, (start, end)) in names.iter().zip(segments) {
            line(&mut s, name, start, end);
        }
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(join(names, "out")).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn exact_replace_hidden_or_locked_cutter_refuses_without_writing_targets() {
    for mode in [DocumentObjectModeV2::Hidden, DocumentObjectModeV2::Locked] {
        let mut s = KernelSessionV2::new("guard").unwrap();
        line(&mut s, "a", Vec3::zero(), v(4., 0., 0.));
        line(&mut s, "knife", v(2., -1., 0.), v(2., 1., 0.));
        doc(
            &mut s,
            DocumentEditV2::Initialize(DocumentLayerV2 {
                id: uid(1),
                name: "layer".into(),
                parent: None,
                material: None,
                color: [0; 4],
                plot_color: [0; 4],
                plot_weight_mm: 0.,
                visible: true,
                locked: false,
                expanded: true,
            }),
        );
        doc(
            &mut s,
            DocumentEditV2::Attach(vec![DocumentObjectV2 {
                id: uid(2),
                name: "knife".into(),
                owner: DocumentOwnerV2::Model,
                mode,
                layer: uid(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: id("knife") },
            }]),
        );
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(split(&["a"], &["knife"], vec![], "cut")).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
#[test]
fn exact_replace_split_with_a_finite_sheet_checks_coverage_and_conserves_solid_volume() {
    let base = box_body("target", 4., 4., 4.);
    let cutter_box = box_body("hull", 2., 4., 4.);
    let sheet = (0..6)
        .map(|k| extract_face(&cutter_box, k, "sheet"))
        .find(|b| b.vertices.iter().all(|v| v.position.x == 2.))
        .unwrap();
    let small_box = box_body("tiny", 2., 1., 1.);
    let too_small = (0..6)
        .map(|k| extract_face(&small_box, k, "too-small"))
        .find(|b| b.vertices.iter().all(|v| v.position.x == 2.))
        .unwrap();
    let vol = measure::measure(&base).unwrap().volume;
    let mut s = KernelSessionV2::new("sheet cutter").unwrap();
    s.import_entities_atomic_at(
        0,
        [base, sheet, too_small]
            .map(|body| KernelEntityV2::Body { body })
            .to_vec(),
    )
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(split(&["target"], &["too-small"], vec![], "s"))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(split(&["target"], &["sheet"], vec![], "s"))
        .unwrap();
    let parts =
        ["s:0:0", "s:0:1"].map(|k| measure::measure(s.body(&id(k)).unwrap()).unwrap().volume);
    assert_eq!(parts, [vol / 2., vol / 2.]);
    assert!(s.entity(&id("sheet")).is_some());
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 3);
    assert_eq!(
        measure::measure(s.body(&id("target")).unwrap())
            .unwrap()
            .volume,
        vol
    );
}

#[test]
fn exact_replace_solid_by_solid_keeps_both_exact_parts_and_knife() {
    use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
    let prism = |name: &str, lo: [f64; 3], hi: [f64; 3]| {
        let corners = [
            [lo[0], lo[1]],
            [hi[0], lo[1]],
            [hi[0], hi[1]],
            [lo[0], hi[1]],
        ];
        create_extrude_profile(
            BodyId(name.into()),
            &PlanarProfile {
                frame: Plane {
                    origin: v(0., 0., lo[2]),
                    ..Plane::xy()
                },
                outer: (0..4)
                    .map(|i| ProfileSegment::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    })
                    .collect(),
                holes: vec![],
            },
            v(0., 0., hi[2] - lo[2]),
            GEOMETRY_TOLERANCE,
        )
        .unwrap()
    };
    let a = prism("a", [0., 0., 0.], [6., 5., 4.]);
    let k = prism("k", [4., -1., -1.], [10., 8., 6.]);
    let mut s = KernelSessionV2::new("solid").unwrap();
    s.import_entities_atomic_at(
        0,
        vec![
            KernelEntityV2::Body { body: a.clone() },
            KernelEntityV2::Body { body: k.clone() },
        ],
    )
    .unwrap();
    s.execute(split(&["a"], &["k"], vec![], "pieces")).unwrap();
    assert!(s.entity(&id("a")).is_none());
    assert_eq!(s.body(&id("k")).unwrap(), &k);
    assert_eq!(
        ["pieces:0:0", "pieces:0:1"]
            .map(|id_| measure::measure(s.body(&id(id_)).unwrap()).unwrap().volume),
        [80., 40.]
    );
    let mut cold =
        KernelSessionV2::import_checkpoint_json("reopen", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(&id("a")).unwrap(), &a);
}

#[test]
fn ordinary_split_central_solid_cutter_preserves_every_product_and_native_layer() {
    use crate::brep::v2::primitives::create_box;
    let stock=box_body("stock",8.,3.,3.);
    let knife=create_box(BodyId("knife".into()),RigidPlacement::try_from(Plane{
        origin:v(3.,-1.,-1.),..Plane::xy()
    }).unwrap(),2.,6.,6.).unwrap();
    for linked in [false,true] {
        let mut s=KernelSessionV2::new("ordinary-multi-product-split").unwrap();
        s.import_entities_atomic_at(0,vec![
            KernelEntityV2::Body{body:stock.clone()},
            KernelEntityV2::Body{body:knife.clone()},
        ]).unwrap();
        if linked {
            doc(&mut s,DocumentEditV2::Initialize(DocumentLayerV2 {
                id:uid(1),name:"结构".into(),parent:None,material:None,color:[0;4],plot_color:[0;4],
                plot_weight_mm:0.,visible:true,locked:false,expanded:true,
            }));
            doc(&mut s,DocumentEditV2::Attach([("stock",2),("knife",3)].into_iter().map(|(name,n)|DocumentObjectV2{
                id:uid(n),name:name.into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
                layer:uid(1),material:None,material_source:DocumentMaterialSourceV2::Layer,
                geometry:DocumentGeometryV2::SessionEntity{id:id(name)}
            }).collect()));
        }
        let old=s.revision();
        let old_depth=s.history_depths();
        let before=s.document_graph().cloned();
        let edit=split(&["stock"],&["knife"],vec![],"pieces");
        let reply=if linked {s.execute(edit).unwrap().output} else {
            let KernelOutputV2::Preview{lease,change}=s.execute(Cmd::Preview{
                owner:"ordinary-split".into(),base_revision:old,edit:Box::new(edit),
            }).unwrap().output else {panic!("no complete native split preview")};
            assert_eq!(change.upserted,["pieces:0:0","pieces:0:1","pieces:0:2"].map(id));
            assert_eq!(s.revision(),old);
            let result=s.execute(Cmd::CommitPreview{lease}).unwrap().output;
            let KernelOutputV2::Edited{change:published}= &result else {panic!("missing commit")};
            assert_eq!(&change,published);
            result
        };
        let KernelOutputV2::Edited{change}=reply else {panic!("missing complete native split")};
        assert_eq!(change.removed,vec![id("stock")]);
        assert_eq!(change.upserted,["pieces:0:0","pieces:0:1","pieces:0:2"].map(id));
        assert_eq!(s.revision(),old+1);
        assert_eq!(s.history_depths().0,old_depth.0+1);
        assert_eq!(s.entities().count(),4);
        assert_eq!(s.body(&id("knife")).unwrap(),&knife);
        let products=["pieces:0:0","pieces:0:1","pieces:0:2"].map(|key|{
            let b=s.body(&id(key)).unwrap();
            validate::validate(b,GEOMETRY_TOLERANCE).unwrap();
            assert_eq!(b.shells.len(),1);
            measure::measure(b).unwrap().volume
        });
        assert_eq!(products,[27.,18.,27.]);
        assert_eq!(products.iter().sum::<f64>(),measure::measure(&stock).unwrap().volume);
        if linked {
            let g=s.document_graph().unwrap();
            let owned=g.objects.iter().filter(|r|r.name=="stock").collect::<Vec<_>>();
            assert_eq!(owned.len(),3);
            assert!(owned.iter().all(|row|row.layer==uid(1)));
            assert!(g.objects.iter().any(|row|row.id==uid(3)&&row.name=="knife"));
        }
        let archive=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("independent-cold",&archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
        cold.execute(Cmd::Undo{}).unwrap();
        assert_eq!(cold.body(&id("stock")).unwrap(),&stock);
        assert_eq!(cold.body(&id("knife")).unwrap(),&knife);
        assert_eq!(cold.document_graph(),before.as_ref());
        cold.execute(Cmd::Redo{}).unwrap();
        for key in ["pieces:0:0","pieces:0:1","pieces:0:2"] {
            assert_eq!(cold.body(&id(key)).unwrap(),s.body(&id(key)).unwrap());
        }
        assert_eq!(cold.document_graph(),s.document_graph());
    }
}

#[test]
fn exact_replace_mix_a_line_and_box_against_a_finite_sheet_in_one_revision() {
    let base = box_body("box", 4., 4., 4.);
    let cb = box_body("sheet-source", 2., 4., 4.);
    let sheet = (0..6)
        .map(|i| extract_face(&cb, i, "plane"))
        .find(|s| s.vertices.iter().all(|v| v.position.x == 2.))
        .unwrap();
    let mut s = KernelSessionV2::new("mixed").unwrap();
    s.import_entities_atomic_at(
        0,
        vec![
            KernelEntityV2::Body { body: base },
            KernelEntityV2::Body { body: sheet },
        ],
    )
    .unwrap();
    line(&mut s, "line", v(-2., 1., 1.), v(6., 1., 1.));
    let before = s.revision();
    let r = s
        .execute(split(&["box", "line"], &["plane"], vec![], "mx"))
        .unwrap();
    assert_eq!(r.revision, before + 1);
    assert!(s.body(&id("mx:0:1")).is_ok());
    assert!(
        matches!(s.entity(&id("mx:1:0")),Some(KernelEntityV2::Curve{curve:Curve3D::Line{end,..},..}) if *end==v(2.,1.,1.))
    );
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 3);
}

#[test]
fn exact_replace_wire_refuses_positional_payloads_unknown_fields_and_large_selections() {
    use serde_json::json;
    let base = serde_json::to_value(split(&["a"], &[], vec![v(1., 2., 3.)], "cut")).unwrap();
    for (field, bad) in [
        ("points", json!([[1., 2., 3.]])),
        ("points", json!([{"x":1,"y":2,"z":3,"bogus":1}])),
        ("targets", serde_json::to_value(vec!["slot"; 65]).unwrap()),
        ("unexpected", json!(1)),
    ] {
        let mut cmd = base.clone();
        cmd["edit"][field] = bad;
        assert!(serde_json::from_value::<Cmd>(cmd).is_err(), "{field}");
    }
    let mut cmd = base.clone();
    cmd["edit"]["chart"]["normal"] = json!([0, 0, 1]);
    assert!(serde_json::from_value::<Cmd>(cmd).is_err());
    let mut cmd = base;
    cmd["edit"] = json!(["split_batch", [], [], [], {}, "bad"]);
    assert!(serde_json::from_value::<Cmd>(cmd).is_err());
}

#[test]
fn exact_replace_moved_box_and_translated_sheet_use_their_actual_placements() {
    let mut target = box_body("mass", 4., 4., 4.);
    target.placement = RigidPlacement::try_from(Plane {
        origin: v(100., 200., 300.),
        ..Plane::xy()
    })
    .unwrap();
    let b = box_body("stock", 1., 4., 4.);
    let mut sheet = (0..6)
        .map(|i| extract_face(&b, i, "knife"))
        .find(|s| s.vertices.iter().all(|v| v.position.x == 0.))
        .unwrap();
    sheet.placement = RigidPlacement::try_from(Plane {
        origin: v(102., 200., 300.),
        ..Plane::xy()
    })
    .unwrap();
    let mut s = KernelSessionV2::new("moved").unwrap();
    s.import_entities_atomic_at(
        0,
        vec![
            KernelEntityV2::Body { body: target },
            KernelEntityV2::Body { body: sheet },
        ],
    )
    .unwrap();
    line(&mut s, "line", v(100., 201., 301.), v(104., 201., 301.));
    s.execute(split(&["mass", "line"], &["knife"], vec![], "fresh"))
        .unwrap();
    assert_eq!(
        measure::measure(s.body(&id("fresh:0:0")).unwrap())
            .unwrap()
            .volume,
        32.
    );
    assert!(
        matches!(s.entity(&id("fresh:1:0")),Some(KernelEntityV2::Curve{curve:Curve3D::Line{end,..},..}) if *end==v(102.,201.,301.))
    );
}

#[test]
fn exact_replace_circle_split_by_real_points_retains_seam_spanning_arc_and_radius() {
    let mut s = KernelSessionV2::new("circle").unwrap();
    s.execute(Cmd::Circle {
        id: id("ring"),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        radius: 2.,
    })
    .unwrap();
    s.execute(Cmd::Point {
        id: id("pin"),
        point: v(0., 2., 0.),
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(split(&["ring"], &["pin"], vec![], "arc"))
        .is_err());
    assert!(s
        .execute(split(&["ring"], &["pin"], vec![v(0., -2.0001, 0.)], "arc"))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(split(&["ring"], &["pin"], vec![v(0., -2., 0.)], "arc"))
        .unwrap();
    let angles = ["arc:0:0", "arc:0:1"].map(|k| {
        let KernelEntityV2::Curve {
            curve: Curve3D::Arc { radius, angles, .. },
            ..
        } = s.entity(&id(k)).unwrap()
        else {
            panic!("expected exact arc")
        };
        assert_eq!(*radius, 2.);
        (angles.min, angles.max)
    });
    let q = std::f64::consts::FRAC_PI_2;
    assert_eq!(angles, [(q, 3. * q), (3. * q, 5. * q)]);
    assert!(s.entity(&id("pin")).is_some());
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert!(matches!(
        cold.entity(&id("ring")),
        Some(KernelEntityV2::Curve {
            curve: Curve3D::Circle { .. },
            ..
        })
    ));
}

#[test]
fn exact_replace_join_then_point_split_keeps_corners_and_single_undo_restores_joined_entity() {
    let mut s = KernelSessionV2::new("join-split").unwrap();
    line(&mut s, "a", Vec3::zero(), v(2., 0., 0.));
    line(&mut s, "b", v(2., 0., 0.), v(2., 3., 3.));
    s.execute(join(&["b", "a"], "path")).unwrap();
    let path = s.entity(&id("path")).unwrap().clone();
    s.execute(Cmd::Point {
        id: id("pin"),
        point: v(2., 1., 1.),
    })
    .unwrap();
    s.execute(split(&["path"], &["pin"], vec![], "partial"))
        .unwrap();
    assert!(s.entity(&id("path")).is_none());
    let pieces = ["partial:0:0", "partial:0:1"].map(|k| s.entity(&id(k)).unwrap());
    let corners = pieces
        .iter()
        .flat_map(|e| match e {
            KernelEntityV2::Curve {
                curve: Curve3D::Line { start, end },
                ..
            } => vec![*start, *end],
            KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            } => curve.control_points.iter().map(|p| p.pos).collect(),
            _ => panic!("not an exact curve part"),
        })
        .collect::<Vec<_>>();
    for p in [Vec3::zero(), v(2., 0., 0.), v(2., 3., 3.), v(2., 1., 1.)] {
        assert!(corners.contains(&p))
    }
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.entity(&id("path")), Some(&path));
    assert!(s.entity(&id("pin")).is_some());
    assert!(s.entity(&id("partial:0:0")).is_none());
    s.execute(split(&["path"], &[], vec![v(2., 0., 0.)], "kink"))
        .unwrap();
    assert!(["kink:0:0", "kink:0:1"].iter().all(|k| matches!(
        s.entity(&id(k)),
        Some(KernelEntityV2::Curve {
            curve: Curve3D::Line { .. },
            ..
        })
    )));
}
#[test]
fn exact_replace_split_polyline_self_crossing_ambiguous_parameter_rolls_back() {
    let mut s = KernelSessionV2::new("cross").unwrap();
    s.execute(Cmd::Polyline {
        id: id("x"),
        points: vec![
            v(-1., -1., 0.),
            v(1., 1., 0.),
            v(-1., 1., 0.),
            v(1., -1., 0.),
        ],
        closed: false,
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(split(&["x"], &[], vec![Vec3::zero()], "bad"))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn exact_replace_join_unordered_six_real_box_panels_certifies_closed_solid_and_rejects_overlap() {
    let base = box_body("source", 2., 3., 4.);
    let mut s = KernelSessionV2::new("closed-panel-join").unwrap();
    let mut panels = (0..6)
        .map(|k| KernelEntityV2::Body {
            body: extract_face(&base, k, &format!("p{k}")),
        })
        .collect::<Vec<_>>();
    panels.push(KernelEntityV2::Body {
        body: extract_face(&base, 0, "duplicate"),
    });
    s.import_entities_atomic_at(0, panels).unwrap();
    let initial = s.export_checkpoint_json().unwrap();
    assert!(s.execute(join(&["p0", "duplicate"], "bad")).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), initial);
    s.execute(join(&["p0", "p1", "p4", "p3", "p2", "p5"], "closed"))
        .unwrap();
    let b = s.body(&id("closed")).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
    assert_eq!(measure::measure(b).unwrap().volume, 24.);
    assert!(b.coedges.iter().all(|u| u.twin.is_some()));
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 7);
}

#[test]
fn split_native_spatial_line_uses_finite_contacts_in_top_front_and_right() {
    use crate::brep::v2::command::KernelOutputV2;
    let views=[
        KernelLocalPlaneV2 {origin:v(0.,0.,2.),..chart()},
        KernelLocalPlaneV2 {origin:Vec3::zero(),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_z(),normal:-Vec3::unit_y()},
        KernelLocalPlaneV2 {origin:Vec3::zero(),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_z(),normal:Vec3::unit_x()},
    ];
    for (view,frame) in views.into_iter().enumerate() {
        for reverse in [false,true] {
            let at=|x|v(x,5.,2.);
            let expected=if reverse {[8.,6.,2.,0.]} else {[0.,2.,6.,8.]};
            let mut s=KernelSessionV2::new("native-spatial-line-split").unwrap();
            line(&mut s,"source",at(expected[0]),at(expected[3]));
            line(&mut s,"low",v(2.,4.,2.),v(2.,7.,2.));
            line(&mut s,"same-station",v(1.,4.,2.),v(3.,6.,2.));
            line(&mut s,"high",v(6.,4.,2.),v(6.,7.,2.));
            line(&mut s,"skew",v(4.,4.,3.),v(4.,7.,3.));
            line(&mut s,"past-cutter",v(4.,6.,2.),v(4.,7.,2.));
            line(&mut s,"cutter-end",at(4.),v(4.,7.,2.));
            line(&mut s,"target-end",v(0.,4.,2.),v(0.,7.,2.));
            line(&mut s,"overlap",at(3.),at(5.));
            doc(&mut s,DocumentEditV2::Initialize(DocumentLayerV2 {
                id:uid(1),name:"Spatial rails".into(),parent:None,material:None,color:[0;4],
                plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true,
            }));
            let names=["source","low","same-station","high","skew","past-cutter",
                "cutter-end","target-end","overlap"];
            doc(&mut s,DocumentEditV2::Attach(names.iter().enumerate().map(|(i,name)|DocumentObjectV2 {
                id:uid(i as u32+2),name:(*name).into(),layer:uid(1),owner:DocumentOwnerV2::Model,
                mode:DocumentObjectModeV2::Normal,material:None,material_source:DocumentMaterialSourceV2::Layer,
                geometry:DocumentGeometryV2::SessionEntity {id:id(name)},
            }).collect()));
            let graph=s.document_graph().unwrap().clone();
            let before=s.export_checkpoint_json().unwrap();
            let rev=s.revision();
            let originals=names.map(|name|s.entity(&id(name)).unwrap().clone());
            let command=|cutters:&[&str]|Cmd::ReplaceExact {
                edit:ExactReplacementV2::SplitBatch {
                    targets:vec![id("source")],cutters:cutters.iter().map(|name|id(name)).collect(),
                    points:vec![],chart:frame,output_prefix:"section".into(),
                },
            };
            let draft=|cutters:&[&str]|Cmd::Preview {
                owner:"spatial-line-split".into(),base_revision:rev,edit:Box::new(command(cutters)),
            };
            for bad in [&["past-cutter","skew"][..],&["low","cutter-end"],&["low","target-end"],&["low","overlap"]] {
                assert!(s.execute_at(rev,draft(bad)).is_err());
                assert_eq!(s.export_checkpoint_json().unwrap(),before);
            }
            let mut knives=vec!["high","same-station","low","past-cutter"];
            if view!=0 {knives.push("skew");}
            let preview=|s:&mut KernelSessionV2| {
                let KernelOutputV2::Preview {lease,change}=s.execute_at(rev,draft(&knives)).unwrap().output
                else {panic!("native spatial line split preview");};
                let ids=[id("section:0:0"),id("section:0:1"),id("section:0:2")];
                assert_eq!(change.upserted,ids);
                assert_eq!(change.removed,[id("source")]);
                let staged=s.preview_document_graph(&lease).unwrap().unwrap();
                for (i,section) in ids.iter().enumerate() {
                    let Some(KernelEntityV2::Curve {curve:Curve3D::Line {start,end},..})=
                        s.preview_entity(&lease,section).unwrap()
                    else {panic!("retained native Line interval");};
                    assert_eq!((*start,*end),(at(expected[i]),at(expected[i+1])));
                    let row=staged.objects.iter().find(|row|matches!(&row.geometry,
                        DocumentGeometryV2::SessionEntity {id} if id==section)).unwrap();
                    assert_eq!(row.layer,uid(1));
                    assert_eq!(row.owner,DocumentOwnerV2::Model);
                }
                for row in &graph.objects[1..] {assert!(staged.objects.contains(row));}
                assert_eq!(s.export_checkpoint_json().unwrap(),before);
                (lease,ids)
            };
            let (first,_)=preview(&mut s);
            s.execute_at(rev,Cmd::CancelPreview {lease:first}).unwrap();
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
            let (lease,ids)=preview(&mut s);
            let products=ids.each_ref().map(|id|s.preview_entity(&lease,id).unwrap().unwrap().clone());
            assert_eq!(s.execute_at(rev,Cmd::CommitPreview {lease}).unwrap().revision,rev+1);
            let saved=s.export_checkpoint_json().unwrap();
            let mut cold=KernelSessionV2::import_checkpoint_json("spatial-line-split-cold",&saved).unwrap();
            assert!(ids.iter().zip(products.iter()).all(|(id,expected)|cold.entity(id)==Some(expected)));
            assert!(cold.entity(&id("source")).is_none());
            cold.execute_at(rev+1,Cmd::Undo {}).unwrap();
            assert_eq!(cold.document_graph(),Some(&graph));
            assert!(names.iter().zip(originals.iter()).all(|(name,expected)|cold.entity(&id(name))==Some(expected)));
            assert!(ids.iter().all(|id|cold.entity(id).is_none()));
            cold.execute_at(rev+2,Cmd::Redo {}).unwrap();
            assert!(ids.iter().zip(products.iter()).all(|(id,expected)|cold.entity(id)==Some(expected)));
            assert!(names[1..].iter().zip(originals[1..].iter()).all(|(name,expected)|cold.entity(&id(name))==Some(expected)));
        }
    }
}
