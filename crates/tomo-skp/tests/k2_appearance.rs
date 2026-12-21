use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{create_vff, VffCreateOptions};
use tomo_skp::exact_appearance::*;
fn fixture() -> Vec<u8> {
    let mut w = create_vff(VffCreateOptions {
        guid_seed: Some(90),
        save_time: Some(1),
        definition_time: Some(1),
        ..Default::default()
    })
    .unwrap();
    let front = w.add_material("Stone", &[10, 20, 30], None, &[]).unwrap();
    let back = w
        .add_material("Glass", &[33, 44, 55], Some(0.75), &[])
        .unwrap();
    let t = w
        .add_layer("二层", Some(&[212, 67, 91]), true, &[])
        .unwrap();
    let mut panel = w
        .add_component_definition("Panel", &DefinitionOptions::default())
        .unwrap();
    let pts = [[0., 0., 0.], [2., 0., 0.], [2., 3., 0.], [0., 3., 0.]];
    panel
        .add_face(
            &pts,
            &FaceOptions {
                material: Some(front),
                ..Default::default()
            },
        )
        .unwrap();
    let panel = panel.close().unwrap();
    let mut wall = w
        .add_component_definition("Wall", &Default::default())
        .unwrap();
    wall.add_instance(&panel, &Default::default()).unwrap();
    let wall = wall.close().unwrap();
    w.add_instance(
        &wall,
        &InstanceOptions {
            material: Some(back),
            layer: Some(t),
            ..Default::default()
        },
    )
    .unwrap();
    w.add_instance(
        &wall,
        &InstanceOptions {
            translation: [10., 0., 0.],
            ..Default::default()
        },
    )
    .unwrap();
    w.to_bytes().unwrap()
}
fn check(bytes: &[u8]) {
    let a = read_skp_appearance(bytes).unwrap();
    let outer = a.root.instances[0].definition;
    assert_eq!(a.root.instances[1].definition, outer);
    let inner = &a.definitions[&outer].instances[0];
    assert_eq!(inner.material, None);
    let (&face, authored) = a.definitions[&inner.definition]
        .faces
        .first_key_value()
        .unwrap();
    assert_eq!(authored.back, None);
    let first = a.resolve_face(&[0, 0], face).unwrap();
    assert_eq!(first.tag.as_deref(), Some("二层"));
    assert_eq!(a.materials[first.front.unwrap()].rgba, [10, 20, 30, 255]);
    let glass = &a.materials[first.back.unwrap()];
    assert_eq!(glass.name, "Glass");
    assert_eq!(glass.opacity, 0.75);
    let other = a.resolve_face(&[1, 0], face).unwrap();
    assert_eq!(other.back, None);
    assert_eq!(other.tag, None);
    let tag = a.tags.iter().find(|t| t.name == "二层").unwrap();
    assert_eq!((tag.color, tag.hidden), ([212, 67, 91], true));
}
#[test]
fn nested_shared_definition_keeps_authored_and_inherited_face_sides_and_tags() {
    let src = fixture();
    check(&src);
    let out = export_skp_face_appearance_vff(&src, 5).unwrap();
    check(&out);
    assert_eq!(out, export_skp_face_appearance_vff(&src, 5).unwrap());
}
#[test]
fn texture_palette_and_missing_paths_are_refused() {
    let mut a = read_skp_appearance(&fixture()).unwrap();
    assert!(matches!(
        a.resolve_face(&[123456], 1),
        Err(SkpAppearanceError::MissingEntity)
    ));
    a.materials[0].textured = true;
    let mut b = create_vff(Default::default()).unwrap();
    assert!(matches!(
        a.write_palette(&mut b),
        Err(SkpAppearanceError::Unsupported(_))
    ));
}
#[test]
fn malformed_file_has_a_parse_error() {
    assert!(matches!(
        read_skp_appearance(b"not a model"),
        Err(SkpAppearanceError::Parse(_))
    ));
}

#[test]
fn sheet_is_not_an_architectural_solid() {
    assert!(matches!(
        export_skp_architectural_appearance_vff(&fixture(), 5),
        Err(SkpAppearanceError::Unsupported(_))
    ));
}

#[test]
fn root_group_native_kind_and_both_face_paints_survive() {
    use openskp::create::GroupOptions;
    let mut w = create_vff(Default::default()).unwrap();
    let outside = w
        .add_material("Outer", &[10, 200, 40], Some(0.5), &[])
        .unwrap();
    let inside = w.add_material("Inner", &[55, 33, 22], None, &[]).unwrap();
    let mut group = w
        .add_group(&GroupOptions {
            name: Some("北墙".into()),
            ..Default::default()
        })
        .unwrap();
    group
        .add_face(
            &[[0., 0., 0.], [0., 2., 0.], [1., 1., 0.]],
            &FaceOptions {
                material: Some(outside),
                back_material: Some(inside),
                ..Default::default()
            },
        )
        .unwrap();
    group.close().unwrap();
    let src = w.to_bytes().unwrap();
    for b in [&src, &export_skp_face_appearance_vff(&src, 91).unwrap()] {
        let m = openskp::parse_skp(b, &Default::default()).unwrap();
        let i = &m.root().instances[0];
        assert_eq!(i.name, "北墙");
        let d = &m.definitions[&i.ref_idx.unwrap()];
        assert!(d.is_group);
        let f = d.faces.values().next().unwrap();
        assert_eq!(
            m.material_by_id(f.material_id.unwrap()).unwrap().name,
            "Outer"
        );
        assert_eq!(
            m.material_by_id(f.back_material_id.unwrap()).unwrap().name,
            "Inner"
        );
    }
}

#[test]
fn distinct_native_group_definition_and_placement_names_cannot_silently_merge() {
    let mut w = create_vff(Default::default()).unwrap();
    let mut d = w
        .add_component_definition(
            "WallPrototype",
            &DefinitionOptions {
                is_group: true,
                ..Default::default()
            },
        )
        .unwrap();
    let p = [
        [0., 0., 0.],
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
        [1., 0., 1.],
        [1., 1., 1.],
        [0., 1., 1.],
    ];
    for ring in [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ] {
        d.add_face(&ring.map(|i| p[i]), &Default::default())
            .unwrap();
    }
    let d = d.close().unwrap();
    w.add_instance(
        &d,
        &InstanceOptions {
            name: Some("WestWall".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let bytes = w.to_bytes().unwrap();
    let plan =
        tomo_skp::prepare_skp_architectural_vff_batch("group-name", &bytes, &Default::default())
            .unwrap();
    assert_eq!(plan.bodies.len(), 1);
    assert!(
        matches!(export_skp_architectural_appearance_vff(&bytes,123),Err(SkpAppearanceError::Unsupported(detail)) if detail.contains("cold definition/placement"))
    );
}

#[test]
fn authored_face_attributes_cannot_disappear_during_projection() {
    let mut w = create_vff(Default::default()).unwrap();
    let mut f = FaceOptions::default();
    f.attributes.insert(
        "FireRatingMinutes".into(),
        openskp::create::AttributeValue::Int32(90),
    );
    w.add_face(&[[0., 0., 0.], [0., 1., 0.], [1., 1., 0.]], &f)
        .unwrap();
    let bytes = w.to_bytes().unwrap();
    let m = openskp::parse_skp(&bytes, &Default::default()).unwrap();
    assert!(!m
        .root()
        .faces
        .values()
        .next()
        .unwrap()
        .attribute_dictionaries
        .is_empty());
    assert!(
        matches!(export_skp_face_appearance_vff(&bytes,2),Err(SkpAppearanceError::Unsupported(detail)) if detail.contains("attribute dictionaries"))
    );
}
