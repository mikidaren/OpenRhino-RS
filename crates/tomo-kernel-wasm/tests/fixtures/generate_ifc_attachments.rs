use tomo_cad::ifc4::*;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, RigidPlacement};
fn model(seed: u64, id: BodyId, kind: Ifc4ElementClass, frame: Plane) -> Ifc4Model {
    let u = |n: u64| format!("00112233-4455-4677-8899-{:012x}", seed + n);
    Ifc4Model {
        assemblies: vec![],
        project: Ifc4Project {
            id: "p".into(),
            uuid: u(1),
            name: format!("Building {seed}"),
        },
        spatial: vec![
            Ifc4Spatial {
                id: "site".into(),
                uuid: u(2),
                name: "Site".into(),
                parent_id: "p".into(),
                aggregation_uuid: u(3),
                kind: Ifc4SpatialKind::Site,
                world_frame: Plane::xy(),
            },
            Ifc4Spatial {
                id: "building".into(),
                uuid: u(4),
                name: "Building".into(),
                parent_id: "site".into(),
                aggregation_uuid: u(5),
                kind: Ifc4SpatialKind::Building,
                world_frame: Plane::xy(),
            },
            Ifc4Spatial {
                id: "storey".into(),
                uuid: u(6),
                name: format!("Floor {seed}"),
                parent_id: "building".into(),
                aggregation_uuid: u(7),
                kind: Ifc4SpatialKind::Storey,
                world_frame: frame,
            },
        ],
        materials: vec![],
        occurrences: vec![Ifc4Occurrence {
            body_id: id,
            uuid: u(8),
            name: format!("Component {seed}"),
            storey_id: "storey".into(),
            containment_uuid: u(9),
            class: kind,
            predefined_type: None,
            object_type: None,
            layer: None,
            material: None,
            quantity: None,
        }],
    }
}
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let host = create_box(
        BodyId("attachment-wall".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        1.,
        4.,
    )
    .unwrap();
    let cut = create_box(
        BodyId("attachment-void".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(2., -1., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        3.,
        4.,
        3.,
    )
    .unwrap();
    let m = model(100, host.id.clone(), Ifc4ElementClass::Wall, Plane::xy());
    let opening = Ifc4Opening {
        host_body_id: host.id.clone(),
        predefined_type: Ifc4OpeningType::Opening,
        uuid: "00112233-4455-4677-8899-000000000078".into(),
        name: "Generic doorway".into(),
        relation_uuid: "00112233-4455-4677-8899-000000000079".into(),
        body: &cut,
    };
    let a = write_ifc4_with_openings(&m, &[&host], &[opening]).unwrap();
    let parsed = read_ifc4_planar_exchange(&a.text).unwrap();
    assert_eq!(parsed.openings.len(), 1);
    std::fs::write(format!("{dir}/ifc-attachments-wall.ifc"), a.text).unwrap();
    let p = Plane {
        origin: Vec3::new(20., 0., 3.),
        ..Plane::xy()
    };
    let body = create_box(
        BodyId("attachment-column".into()),
        RigidPlacement::try_from(p).unwrap(),
        0.5,
        0.5,
        3.,
    )
    .unwrap();
    let m = model(
        200,
        body.id.clone(),
        Ifc4ElementClass::Column,
        Plane {
            origin: Vec3::new(0., 0., 3.),
            ..Plane::xy()
        },
    );
    let b = write_ifc4(&m, &[&body]).unwrap();
    std::fs::write(format!("{dir}/ifc-attachments-column.ifc"), b.text).unwrap();
}
