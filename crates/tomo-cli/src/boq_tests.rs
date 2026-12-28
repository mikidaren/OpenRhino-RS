use super::*;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    primitives::create_box,
    sweep_extrude::{create_extrude_profile, create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, Curve3D, ParameterRange,
};
fn ring(p: &[[f64; 2]]) -> Vec<ProfileSegment> {
    p.iter()
        .copied()
        .zip(p.iter().copied().cycle().skip(1))
        .map(|(start, end)| ProfileSegment::Line { start, end })
        .collect()
}
fn panel() -> PlanarProfile {
    PlanarProfile {
        frame: Plane::xy(),
        outer: ring(&[[0., 0.], [6., 0.], [6., 4.], [0., 4.]]),
        holes: vec![ring(&[[1., 1.], [1., 3.], [4., 3.], [4., 1.]])],
    }
}
fn boxed(id: &str) -> KernelEntityV2 {
    KernelEntityV2::Body {
        body: create_box(
            BodyId(id.into()),
            Plane::xy().try_into().unwrap(),
            4.,
            2.,
            3.,
        )
        .unwrap(),
    }
}
fn curve(id: &str, curve: Curve3D) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: EntityIdV2(id.into()),
        curve,
    }
}
fn session(es: Vec<KernelEntityV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("boq").unwrap();
    s.import_entities_atomic_at(0, es).unwrap();
    s
}
fn encloses([lo, hi]: [f64; 2], v: f64) {
    assert!(lo <= v && v <= hi && hi - lo < 1e-8, "{lo} <= {v} <= {hi}");
}
#[test]
fn boq_measures_true_hole_trim_and_signed_volume_not_bounding_rectangle() {
    let b = create_extrude_profile(BodyId("slab".into()), &panel(), Vec3::new(0., 0., 2.), 1e-9)
        .unwrap();
    let s = session(vec![KernelEntityV2::Body { body: b }, boxed("box")]);
    let r = boq_report(&s, &Default::default()).unwrap();
    assert!(r.complete, "{r:?}");
    let slab = &r.rows[1];
    assert_eq!(slab.entity_id, "slab");
    encloses(
        [
            slab.metrics.bottom_area_m2.lower.unwrap(),
            slab.metrics.bottom_area_m2.upper.unwrap(),
        ],
        18.,
    );
    assert_eq!(slab.metrics.net_volume_m3.value, Some(36.));
    assert_eq!(slab.metrics.surface_area_m2.value, Some(96.));
    let g = &r.layers[0].metrics;
    encloses(g.bottom_area_m2.interval_subtotal.unwrap(), 26.);
    assert_eq!(g.net_volume_m3.analytic_subtotal, Some(60.));
    assert_eq!(g.curve_length_m.applicable_count, 0);
}
#[test]
fn boq_length_interval_traces_line_arc_circle_and_clamped_weighted_polyline() {
    use tomo_nurbs::{ControlPoint, NurbsCurve};
    let p = |x, y| Vec3::new(x, y, 0.);
    let poly = NurbsCurve::new(
        1,
        vec![0., 0., 0.3, 1., 1.],
        vec![
            ControlPoint::new(p(0., 0.), 1.),
            ControlPoint::new(p(3., 4.), 2.),
            ControlPoint::new(p(3., 6.), 1.),
        ],
        false,
    )
    .unwrap();
    for (c, want) in [
        (
            Curve3D::Line {
                start: p(0., 0.),
                end: p(3., 4.),
            },
            5.,
        ),
        (
            Curve3D::Circle {
                frame: Plane::xy(),
                radius: 2.,
            },
            4. * std::f64::consts::PI,
        ),
        (
            Curve3D::Arc {
                frame: Plane::xy(),
                radius: 3.,
                angles: ParameterRange { min: 1., max: 2.5 },
            },
            4.5,
        ),
        (Curve3D::NurbsCurve { curve: poly }, 7.),
    ] {
        encloses(geometry::length(&c).unwrap(), want);
    }
}
#[test]
fn boq_never_counts_solid_edges_as_curve_length_or_open_sheet_as_volume() {
    let s = session(vec![
        KernelEntityV2::Body {
            body: create_planar_srf(BodyId("sheet".into()), &panel(), 1e-9).unwrap(),
        },
        curve(
            "wire",
            Curve3D::Line {
                start: Vec3::zero(),
                end: Vec3::new(0., -3., 4.),
            },
        ),
    ]);
    let r = boq_report(&s, &Default::default()).unwrap();
    assert!(r.complete, "{r:?}");
    let g = &r.layers[0].metrics;
    assert_eq!(g.bottom_area_m2.applicable_count, 0);
    assert_eq!(g.net_volume_m3.applicable_count, 0);
    encloses(g.curve_length_m.interval_subtotal.unwrap(), 5.);
    encloses(g.surface_area_m2.interval_subtotal.unwrap(), 18.);
}
#[test]
fn boq_partial_is_not_zero_and_strict_refuses_unsupported_spline() {
    use tomo_nurbs::{ControlPoint, NurbsCurve};
    let curved = NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(Vec3::zero(), 1.),
            ControlPoint::new(Vec3::new(1., 2., 0.), 1.),
            ControlPoint::new(Vec3::new(2., 0., 0.), 1.),
        ],
        false,
    )
    .unwrap();
    let s = session(vec![
        curve("spline", Curve3D::NurbsCurve { curve: curved }),
        boxed("box"),
    ]);
    let r = boq_report(&s, &Default::default()).unwrap();
    assert!(!r.complete);
    assert!(!r.layers[0].complete);
    let q = &r.rows[1].metrics.curve_length_m;
    assert_eq!(q.method, "unavailable");
    assert!(q.lower.is_none() && q.value.is_none());
    assert_eq!(r.layers[0].metrics.curve_length_m.missing_count, 1);
    assert!(boq_report(
        &s,
        &BoqOptions {
            require_complete: true,
            ..Default::default()
        }
    )
    .is_err());
    let selected = boq_report(
        &s,
        &BoqOptions {
            entity_ids: vec!["box".into()],
            require_complete: true,
        },
    )
    .unwrap();
    assert!(selected.complete);
    assert_eq!(selected.rows.len(), 1);
}
#[test]
fn boq_cold_json_csv_deterministic_and_spreadsheet_safe() {
    let s = session(vec![boxed("=SUM(1,2)"), boxed("中文")]);
    let r = boq_report(&s, &Default::default()).unwrap();
    let cold =
        KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
            .unwrap();
    let second = boq_report(&cold, &Default::default()).unwrap();
    assert_eq!(
        serde_json::to_vec(&r).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    let csv = report_csv(&r).unwrap();
    assert_eq!(csv, report_csv(&second).unwrap());
    assert!(csv.contains("entity,\"'=SUM(1,2)\",,,net_volume_m3,analytic_numeric,24,"));
    assert!(csv.contains("entity,中文,,,bottom_area_m2,certified_interval,,"));
}
#[test]
fn boq_only_accepts_known_unique_selections() {
    let s = session(vec![boxed("box")]);
    for names in [vec!["box", "box"], vec!["missing"], vec![""]] {
        assert!(boq_report(
            &s,
            &BoqOptions {
                entity_ids: names.into_iter().map(str::to_owned).collect(),
                require_complete: false
            }
        )
        .is_err());
    }
}
#[test]
fn boq_document_model_layers_and_unexpanded_definition_are_not_double_counted() {
    use tomo_nurbs::brep::v2::session_document::*;
    let uid = |i: u8| DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"));
    let layer = |i| DocumentLayerV2 {
        id: uid(i),
        name: "柱,一层".into(),
        parent: None,
        material: None,
        color: [0; 4],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    };
    let a = boxed("A");
    let b = boxed("B");
    let template = boxed("template");
    let object = |i, l, geometry| DocumentObjectV2 {
        id: uid(i),
        name: "".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: uid(l),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry,
    };
    let mut tpl = object(
        12,
        1,
        DocumentGeometryV2::DefinitionEntity { entity: template.into() },
    );
    tpl.owner = DocumentOwnerV2::Definition { id: uid(20) };
    tpl.mode = DocumentObjectModeV2::DefinitionMember;
    let transform = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1), layer(2)],
        materials: vec![],
        groups: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: uid(20),
            name: "template".into(),
            description: "".into(),
            url: "".into(),
            url_tag: "".into(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: "".into(),
            members: vec![uid(12)],
        }],
        objects: vec![
            object(10, 1, DocumentGeometryV2::SessionEntity { id: a.id() }),
            object(11, 2, DocumentGeometryV2::SessionEntity { id: b.id() }),
            tpl,
        ],
        instances: vec![DocumentInstanceV2 {
            id: uid(30),
            name: "occurrence".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: uid(20),
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: transform,
            metre_transform: transform,
        }],
    };
    let mut s = KernelSessionV2::new("occurrences").unwrap();
    s.import_document_atomic_at(0, graph, vec![a, b]).unwrap();
    let r = boq_report(&s, &Default::default()).unwrap();
    assert!(!r.complete);
    assert_eq!(r.notes[0].code, "unresolved_block_instance");
    assert_eq!(r.rows.len(), 2);
    assert_eq!(r.layers.len(), 2);
    assert!(r.layers.iter().all(|l| !l.complete
        && l.entity_count == 1
        && l.metrics.net_volume_m3.analytic_subtotal == Some(24.)));
    assert_eq!(r.layers[0].layer_name, r.layers[1].layer_name);
    assert_ne!(r.layers[0].layer_id, r.layers[1].layer_id);
    assert!(report_csv(&r).unwrap().contains("\"柱,一层\""));
}

#[test]
fn boq_placed_box_measures_world_contact_and_refuses_oblique_projection() {
    use tomo_nurbs::brep::v2::RigidPlacement;
    let frame = Plane {
        origin: Vec3::new(1e6, -2e6, 7.),
        x_axis: Vec3::unit_z(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::new(-1., 0., 0.),
    };
    let b = create_box(
        BodyId("rotated".into()),
        RigidPlacement::try_from(frame).unwrap(),
        4.,
        2.,
        3.,
    )
    .unwrap();
    // The 2-by-3 end is now at the lowest *world* elevation.
    encloses(geometry::bottom(&b).unwrap(), 6.);
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let tilted = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(d, 0., d),
        y_axis: Vec3::unit_y(),
        normal: Vec3::new(-d, 0., d),
    };
    let b = create_box(
        BodyId("oblique".into()),
        RigidPlacement::try_from(tilted).unwrap(),
        4.,
        2.,
        3.,
    )
    .unwrap();
    let s = session(vec![KernelEntityV2::Body { body: b }]);
    let r = boq_report(&s, &Default::default()).unwrap();
    assert!(!r.complete);
    assert_eq!(r.rows[0].metrics.bottom_area_m2.method, "unavailable");
    assert!(r.rows[0].metrics.net_volume_m3.value.is_some());
}

#[test]
fn exact_point_has_identity_but_no_fabricated_takeoff_quantities() {
    let s = session(vec![
        boxed("box"),
        KernelEntityV2::Point { id: EntityIdV2("stake".into()), point: Vec3::new(3.,4.,5.) },
    ]);
    let b = boq_report(&s, &Default::default()).unwrap();
    assert!(b.complete);
    let stake = b.rows.iter().find(|r| r.entity_id == "stake").unwrap();
    assert_eq!(stake.kind, "point");
    assert!(stake.metrics.items().iter().all(|(_,q)| q.method == "not_applicable"
        && q.value.is_none() && q.lower.is_none() && q.upper.is_none()));
    assert_eq!(b.layers[0].entity_count,2);
    assert_eq!(b.layers[0].metrics.curve_length_m.applicable_count,0);
    let t = takeoff::takeoff_report(&s,&Default::default()).unwrap();
    assert!(t.notes.iter().any(|n| n.code == "points_not_measured"));
    assert_eq!(t.rows.len(),1);
}
