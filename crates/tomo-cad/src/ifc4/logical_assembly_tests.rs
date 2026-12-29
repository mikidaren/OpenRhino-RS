use super::*;
use tomo_nurbs::brep::v2::primitives::create_box;

fn uid(n: usize) -> String {
    format!("10012233-4455-6677-8899-{n:012x}")
}
fn translated(x: f64, y: f64, z: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    }
}

#[test]
fn factorized_stair_retains_parent_aggregate_and_landing_semantics() {
    let spatial = [
        ("site", "project", Ifc4SpatialKind::Site),
        ("building", "site", Ifc4SpatialKind::Building),
        ("storey", "building", Ifc4SpatialKind::Storey),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, parent, kind))| Ifc4Spatial {
        id: id.into(),
        uuid: uid(2 + i * 2),
        name: id.into(),
        parent_id: parent.into(),
        aggregation_uuid: uid(3 + i * 2),
        kind,
        world_frame: translated(4., 8., 0.),
    })
    .collect();
    let occurrences = ["first", "second", "landing"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Ifc4Occurrence {
            body_id: BodyId(name.into()),
            uuid: uid(10 + i),
            name: name.into(),
            storey_id: "storey".into(),
            containment_uuid: uid(20 + i),
            class: if i == 2 {
                Ifc4ElementClass::Slab
            } else {
                Ifc4ElementClass::StairFlight
            },
            predefined_type: Some(if i == 2 { "LANDING" } else { "STRAIGHT" }.into()),
            object_type: None,
            layer: None,
            material: None,
            quantity: None,
        })
        .collect::<Vec<_>>();
    let assembly = Ifc4Assembly {
        uuid: uid(30),
        name: "Stair".into(),
        class: Ifc4ElementClass::Stair,
        predefined_type: Some("STRAIGHT_RUN_STAIR".into()),
        object_type: None,
        storey_id: "storey".into(),
        world_frame: translated(10., 20., 3.),
        containment_uuid: uid(31),
        aggregation_uuid: uid(32),
        member_uuids: occurrences.iter().map(|p| p.uuid.clone()).collect(),
    };
    let model = Ifc4Model {
        project: Ifc4Project {
            id: "project".into(),
            uuid: uid(1),
            name: "Project".into(),
        },
        spatial,
        materials: vec![],
        occurrences,
        assemblies: vec![assembly.clone()],
    };
    let bodies = model
        .occurrences
        .iter()
        .map(|p| {
            create_box(
                p.body_id.clone(),
                RigidPlacement::try_from(Plane::xy()).unwrap(),
                1.,
                1.,
                0.5,
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let local = write_ifc4(&model, &bodies.iter().collect::<Vec<_>>()).unwrap();
    let factors = model
        .occurrences
        .iter()
        .enumerate()
        .map(|(i, p)| (p.body_id.clone(), vec![translated(10. + i as f64, 20., 3.)]))
        .collect();
    let groups = vec![
        Ifc4LogicalProduct {
            uuid: uid(40),
            body_ids: vec![bodies[0].id.clone(), bodies[1].id.clone()],
        },
        Ifc4LogicalProduct {
            uuid: uid(41),
            body_ids: vec![bodies[2].id.clone()],
        },
    ];
    let (text, count) =
        compose_factorized_logical_exchange(&local, &model, &factors, &groups).unwrap();
    assert_eq!(count, 2);
    let doc = parse_spf(&text).unwrap();
    let find = |uuid: &str| {
        let guid = ifc_guid(uuid).unwrap();
        doc.rows
            .iter()
            .find(|(_, row)| row.args.first() == Some(&V::String(guid.clone())))
            .unwrap()
    };
    let (parent_id, parent) = find(&assembly.uuid);
    let (flight_id, flight) = find(&uid(40));
    let (landing_id, landing) = find(&uid(41));
    assert_eq!(parent.keyword, "IFCSTAIR");
    assert_eq!(parent.args[6], V::Null);
    assert_eq!(flight.keyword, "IFCSTAIRFLIGHT");
    assert_eq!(flight.args.last(), Some(&V::Enum("STRAIGHT".into())));
    assert_eq!(landing.keyword, "IFCSLAB");
    assert_eq!(landing.args.last(), Some(&V::Enum("LANDING".into())));
    let (_, agg) = find(&assembly.aggregation_uuid);
    assert_eq!(agg.keyword, "IFCRELAGGREGATES");
    assert_eq!(agg.args[4], V::Ref(*parent_id));
    assert_eq!(
        agg.args[5],
        V::List(vec![V::Ref(*flight_id), V::Ref(*landing_id)])
    );
    let (_, cont) = find(&assembly.containment_uuid);
    assert_eq!(cont.args[4], V::List(vec![V::Ref(*parent_id)]));
    // Landing has two local placement factors: inverse(actual assembly
    // frame), then authored world factor. Parentage and inverse translation
    // must not accidentally use the storey's (4,8,0).
    let leaf = &doc.rows[&rf(&landing.args[5]).unwrap()];
    let inverse_place = &doc.rows[&rf(&leaf.args[0]).unwrap()];
    assert_eq!(inverse_place.args[0], parent.args[5]);
    let inverse_axis = &doc.rows[&rf(&inverse_place.args[1]).unwrap()];
    let inverse_point = &doc.rows[&rf(&inverse_axis.args[0]).unwrap()];
    let V::List(coords) = &inverse_point.args[0] else {
        panic!("point expected")
    };
    assert_eq!(coords, &vec![V::Real(-10.), V::Real(-20.), V::Real(-3.)]);
    assert_eq!(text.matches("=IFCSTAIRFLIGHT(").count(), 1);
    assert_eq!(text.matches("=IFCSLAB(").count(), 1);
    assert_eq!(text.matches("=IFCRELAGGREGATES(").count(), 4);

    let mut mismatch = model.clone();
    mismatch.occurrences[1].predefined_type = Some("WINDER".into());
    let different = write_ifc4(&mismatch, &bodies.iter().collect::<Vec<_>>()).unwrap();
    assert!(matches!(
        compose_factorized_logical_exchange(&different, &mismatch, &factors, &groups),
        Err(Ifc4Error::Invalid(
            "logical parts must share predefined and object type"
        ))
    ));
    let mut collision = groups.clone();
    collision[0].uuid = assembly.uuid;
    assert!(matches!(
        compose_factorized_logical_exchange(&local, &model, &factors, &collision),
        Err(Ifc4Error::Invalid("duplicate or empty logical IFC product"))
    ));
}
