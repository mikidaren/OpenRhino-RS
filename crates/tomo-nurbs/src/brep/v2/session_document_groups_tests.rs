use super::*;

fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("aaaaaaaa-bbbb-cccc-dddd-{n:012x}"))
}

fn fixture() -> DocumentGraphV2 {
    crate::io_3dm_v2::prepare_native_3dm_document(include_bytes!(
        "testdata/p2b_native_metadata.3dm"
    )).unwrap().0
}

#[test]
fn group_edit_nested_membership_and_ungroup_preserve_objects() {
    let mut g = fixture();
    let a = g.objects[0].id.clone();
    let b = g.instances[0].id.clone();
    let original_objects = g.objects.clone();
    let original_instances = g.instances.clone();
    GroupEditV2::Group { id: id(1), name: "child".into(), members: vec![a.clone()] }
        .apply(&mut g).unwrap();
    GroupEditV2::Group { id: id(2), name: "parent".into(), members: vec![b.clone(), id(1)] }
        .apply(&mut g).unwrap();
    GroupEditV2::AddMembers { id: id(1), members: vec![b.clone()] }.apply(&mut g).unwrap();
    GroupEditV2::Ungroup { id: id(1) }.apply(&mut g).unwrap();
    assert_eq!(g.groups.iter().find(|x| x.id == id(2)).unwrap().members, vec![b.clone(), a.clone()]);
    GroupEditV2::RemoveMembers { id: id(2), members: vec![b] }.apply(&mut g).unwrap();
    assert_eq!(g.groups.iter().find(|x| x.id == id(2)).unwrap().members, vec![a]);
    assert_eq!(g.objects, original_objects);
    assert_eq!(g.instances, original_instances);
    let cold: DocumentGraphV2 = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    assert_eq!(cold, g);
    assert!(ValidatedDocumentV2::build(cold).is_ok());
}

#[test]
fn group_edit_cycle_missing_duplicate_and_collision_atomic() {
    let mut g = fixture();
    let a = g.objects[0].id.clone();
    GroupEditV2::Group { id: id(1), name: "one".into(), members: vec![a.clone()] }.apply(&mut g).unwrap();
    GroupEditV2::Group { id: id(2), name: "two".into(), members: vec![id(1)] }.apply(&mut g).unwrap();
    let original = g.clone();
    for edit in [
        GroupEditV2::AddMembers { id: id(1), members: vec![id(2)] },
        GroupEditV2::AddMembers { id: id(1), members: vec![id(1)] },
        GroupEditV2::AddMembers { id: id(1), members: vec![a.clone()] },
        GroupEditV2::RemoveMembers { id: id(1), members: vec![id(42)] },
        GroupEditV2::Ungroup { id: id(42) },
        GroupEditV2::Group { id: a.clone(), name: "collision".into(), members: vec![id(1)] },
        GroupEditV2::Group { id: id(3), name: "missing".into(), members: vec![id(42)] },
        GroupEditV2::Group { id: id(3), name: "duplicate".into(), members: vec![a.clone(), a] },
    ] {
        assert!(edit.apply(&mut g).is_err());
        assert_eq!(g, original);
    }
}

#[test]
fn group_edit_wire_strict() {
    let e=GroupEditV2::Ungroup{id:id(1)};
    assert_eq!(serde_json::from_slice::<GroupEditV2>(&serde_json::to_vec(&e).unwrap()).unwrap(),e);
    assert!(serde_json::from_value::<GroupEditV2>(serde_json::json!({
        "op":"ungroup","id":id(1),"unknown":true
    })).is_err());
}
