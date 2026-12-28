use super::*;
use crate::brep::v2::command::KernelCommandV2;

#[test]
fn revise_definition_members_mixed_cardinality_cold_history() {
    let mut g = graph();
    let template = g.objects.pop().unwrap();
    let body = |id: String, x: f64| KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId(id),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, 0., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            1.,
            1.,
            1.,
        )
        .unwrap(),
    };
    for i in 2..=5 {
        let mut row = template.clone();
        row.id = u(i);
        row.name = format!("Body {i}");
        row.owner = DocumentOwnerV2::Definition { id: u(10) };
        row.mode = DocumentObjectModeV2::DefinitionMember;
        row.geometry = DocumentGeometryV2::DefinitionEntity {
            entity: body(format!("body-{i}"), (i as f64) * 3.).into(),
        };
        g.objects.push(row);
    }
    g.definitions.push(definition(10, (2..=5).map(u).collect()));
    g.instances
        .extend([instance(11, 10, 1., 0.), instance(12, 10, 1., 30.)]);
    g.groups.push(DocumentGroupV2 {
        id: u(20),
        name: "Selected group".into(),
        members: vec![u(2), u(3), u(4), u(5), u(11)],
    });
    let mut session = open(g.clone(), vec![]);
    let rev = session.revision();
    let original = session.export_checkpoint_json().unwrap();
    let part = |i: u32, x: f64| BlockReplacementMemberV2 {
        new_object: u(i),
        name: format!("New {i}"),
        replacement: body(format!("replace-{}", u(i).0), x),
    };
    let source = |i: u32, replacements| BlockSourceReplacementV2 {
        source_object: u(i),
        expected_entity: e(&format!("body-{i}")),
        replacements,
    };
    let plan = BlockDefinitionReplacementV2 {
        definition: u(10),
        expected_members: (2..=5).map(u).collect(),
        expected_instances: vec![u(11), u(12)],
        edits: vec![
            source(4, vec![part(31, 12.), part(32, 14.)]),
            source(2, vec![]),
            source(3, vec![part(30, 9.)]),
        ],
    };
    let cmd = |d| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::ReviseDefinitionMembers {
            definitions: vec![d],
        }),
    };
    let mut stale = plan.clone();
    stale.expected_instances.pop();
    assert!(session.execute(cmd(stale)).is_err());
    let mut empty = plan.clone();
    empty.edits = (2..=5).map(|i| source(i, vec![])).collect();
    assert!(session.execute(cmd(empty)).is_err());
    let legacy = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::ReplaceDefinitionMembersBatch {
            definitions: vec![plan.clone()],
        }),
    };
    assert!(session.execute(legacy).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), original);
    let wire = serde_json::to_string(&cmd(plan)).unwrap();
    session
        .execute_at(rev, serde_json::from_str(&wire).unwrap())
        .unwrap();
    assert_eq!(session.revision(), rev + 1);
    let after = session.document_graph().unwrap().clone();
    assert_eq!(
        after.definitions[0].members,
        vec![u(30), u(31), u(32), u(5)]
    );
    assert_eq!(
        after.groups[0].members,
        vec![u(30), u(31), u(32), u(5), u(11)]
    );
    assert_eq!(after.objects.last(), g.objects.last());
    assert_eq!(after.instances, g.instances);
    assert_eq!(after.layers, g.layers);
    assert_eq!(after.materials, g.materials);
    for root in [u(11), u(12)] {
        assert_eq!(
            session
                .resolve_document_occurrence_factors(&root, 8)
                .unwrap()
                .len(),
            4
        );
    }
    let raw = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("revision-cold", &raw).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
}
