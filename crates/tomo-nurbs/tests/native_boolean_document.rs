//! Native Booleans with authored document rows, including cold history.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
    measure::measure,
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentGroupV2, DocumentIdV2,
        DocumentLayerV2, DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2,
        DocumentObjectV2, DocumentOwnerV2,
    },
    BodyId, RigidPlacement,
};

fn id(n: u64) -> DocumentIdV2 {
    DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"))
}
fn eid(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn layer(n: u64, name: &str) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: name.into(),
        parent: None,
        material: None,
        color: [124, 132, 187, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn facade() -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        id: id(3),
        name: "Facing brick".into(),
        ambient: [0; 4],
        diffuse: [149, 73, 41, 0],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        plugin_id: None,
        render_material_id: None,
        use_texture_alpha: false,
        face_bindings: vec![],
    }
}
fn prism(name: &str, origin: [f64; 3], dims: [f64; 3]) -> KernelEntityV2 {
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(origin[0], origin[1], origin[2]),
        ..Plane::xy()
    })
    .unwrap();
    KernelEntityV2::Body {
        body: create_box(
            BodyId(name.into()),
            placement,
            dims[0],
            dims[1],
            dims[2],
        )
        .unwrap(),
    }
}
fn scene(locked_tool: bool) -> KernelSessionV2 {
    fixture(locked_tool, prism("tool", [4.,-1.,-1.], [6.,9.,7.]), false)
}
fn fixture(locked_tool: bool, tool: KernelEntityV2, painted: bool) -> KernelSessionV2 {
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, "Facade"), layer(2, "Solids")],
        materials: vec![facade()],
        groups: vec![DocumentGroupV2 {
            id: id(4),
            name: "First storey".into(),
            members: vec![id(10), id(11), id(12)],
        }],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    for (i, name) in ["wall", "tool", "sentinel"].iter().enumerate() {
        graph.objects.push(DocumentObjectV2 {
            id: id(10 + i as u64),
            name: (*name).into(),
            owner: DocumentOwnerV2::Model,
            mode: if i == 1 && locked_tool { DocumentObjectModeV2::Locked } else { DocumentObjectModeV2::Normal },
            layer: id(if i == 0 { 1 } else { 2 }),
            material: (i == 0).then(|| id(3)),
            material_source: if i == 0 {DocumentMaterialSourceV2::Object} else {DocumentMaterialSourceV2::Layer},
            geometry: DocumentGeometryV2::SessionEntity { id: eid(name) },
        });
    }
    let wall = prism("wall", [0.,0.,0.], [6.,5.,4.]);
    if painted {
        // Painting a real input face must not leave its UUID dangling if
        // the Boolean later consumes the entire body.
        graph.materials[0].face_bindings.push((id(10),wall.body().unwrap().faces[0].id.0.clone()));
    }
    let mut s = KernelSessionV2::new("authored-boolean").unwrap();
    s.import_document_atomic_at(0, graph, vec![
        wall,
        tool,
        prism("sentinel", [16.,0.,0.], [1.,1.,1.]),
    ]).unwrap();
    s
}
fn command(value: Value) -> KernelCommandV2 {
    serde_json::from_value(value).unwrap()
}
fn stage(s: &mut KernelSessionV2, edit: Value) -> KernelOutputV2 {
    s.execute(KernelCommandV2::Preview {
        owner: "boolean-tool".into(),
        base_revision: s.revision(),
        edit: Box::new(command(edit)),
    }).unwrap().output
}

#[test]
fn authored_difference_preview_keeps_result_layer_and_material_with_atomic_undo_and_cold_redo() {
    let mut s = scene(false);
    let original = s.document_graph().unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let KernelOutputV2::Preview { lease, change } = stage(&mut s, json!({
        "type":"boolean", "operation":"difference", "left":"wall", "right":"tool",
    })) else { panic!("expected a real native preview") };
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let graph = s.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(graph.objects, [original.objects[0].clone(),original.objects[2].clone()]);
    assert_eq!(graph.groups[0].members, [id(10),id(12)]);
    assert_eq!(graph.layers, original.layers);
    assert_eq!(graph.materials, original.materials);
    assert_eq!(change.document_removed, [id(11)]);
    assert_eq!(change.removed, [eid("tool")]);
    assert_eq!(measure(s.preview_entity(&lease,&eid("wall")).unwrap().unwrap().body().unwrap()).unwrap().volume,80.);
    let KernelOutputV2::Edited { change: applied } = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap().output
        else { panic!("expected one atomic native commit") };
    assert_eq!(serde_json::to_value(applied).unwrap(),serde_json::to_value(change).unwrap());
    assert_eq!(s.history_depths(), (2,0));
    let cp=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold-authored-boolean",&cp).unwrap();
    let after=cold.document_graph().unwrap().clone();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(),Some(&original));
    assert!(cold.body(&eid("tool")).is_ok());
    let mut redo=KernelSessionV2::import_checkpoint_json("cold-redo",&cold.export_checkpoint_json().unwrap()).unwrap();
    redo.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(redo.document_graph(),Some(&after));
    assert_eq!(redo.body(&eid("wall")).unwrap(),s.body(&eid("wall")).unwrap());
}

#[test]
fn authored_split_preserves_cutter_and_adds_real_output_row_with_target_metadata() {
    let mut s=scene(false);
    let original=s.document_graph().unwrap().clone();
    let KernelOutputV2::Preview{lease,change}=stage(&mut s,json!({
        "type":"split_solid","body":"wall","cutter":"tool","inside_body":"inside"
    })) else {panic!("expected native split preview")};
    let graph=s.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(graph.objects[..3],original.objects);
    let new=&graph.objects[3];
    assert_eq!(new.layer,id(1));
    assert_eq!(new.material,Some(id(3)));
    assert!(graph.groups[0].members.contains(&new.id));
    assert_eq!(new.geometry,DocumentGeometryV2::SessionEntity{id:eid("inside")});
    assert_eq!(change.document_upserted,[new.id.clone()]);
    assert!(change.removed.is_empty());
    s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("split-cold",&s.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&eid("tool")).unwrap(),s.body(&eid("tool")).unwrap());
    assert_eq!(measure(cold.body(&eid("inside")).unwrap()).unwrap().volume,40.);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(),Some(&original));
    assert!(cold.body(&eid("inside")).is_err());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(),s.document_graph());
}

#[test]
fn containing_tool_keeps_its_native_identity_and_consumed_face_paint_has_no_dangling_binding() {
    let mut s=fixture(false,prism("tool",[-1.,-1.,-1.],[8.,7.,6.]),true);
    let original=s.document_graph().unwrap().clone();
    let tool=s.body(&eid("tool")).unwrap().clone();
    let KernelOutputV2::Edited{change}=s.execute(command(json!({
        "type":"boolean","operation":"union","left":"wall","right":"tool",
    }))).unwrap().output else {panic!("expected contained input removal")};
    let graph=s.document_graph().unwrap();
    assert_eq!(graph.objects,[original.objects[1].clone(),original.objects[2].clone()]);
    assert_eq!(graph.groups[0].members,[id(11),id(12)]);
    assert!(graph.materials[0].face_bindings.is_empty());
    assert_eq!(change.document_removed,[id(10)]);
    assert_eq!(s.body(&eid("tool")).unwrap(),&tool);
    let mut cold=KernelSessionV2::import_checkpoint_json("union-cold",&s.export_checkpoint_json().unwrap()).unwrap();
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&original));
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(graph));
}

#[test]
fn split_after_undo_branch_cold_opens_with_fresh_body_topology_and_row_ids() {
    let mut s=scene(false);
    let split=|name|command(json!({"type":"split_solid","body":"wall","cutter":"tool","inside_body":name}));
    let KernelOutputV2::Edited{change: first}=s.execute(split("old-inside")).unwrap().output
        else { panic!("first split should commit") };
    s.execute(KernelCommandV2::Undo{}).unwrap();
    let KernelOutputV2::Edited{change: new}=s.execute(split("new-inside")).unwrap().output
        else { panic!("replacement branch should commit") };
    assert_ne!(first.document_upserted,new.document_upserted);
    assert!(s.body(&eid("old-inside")).is_err());
    let cp=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("split-branch",&cp).unwrap();
    assert_eq!(cold.document_graph(),s.document_graph());
    assert_eq!(cold.body(&eid("new-inside")).unwrap(),s.body(&eid("new-inside")).unwrap());
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    let before=cold.export_checkpoint_json().unwrap();
    assert!(cold.execute(split("old-inside")).is_err());
    assert_eq!(cold.export_checkpoint_json().unwrap(),before);
}

#[test]
fn locked_read_only_cutter_and_forged_graph_transitions_fail_without_silent_edits() {
    let command_json=json!({"type":"split_solid","body":"wall","cutter":"tool","inside_body":"inside"});
    let mut locked=scene(true);
    let before=locked.export_checkpoint_json().unwrap();
    assert!(locked.execute(command(command_json.clone())).is_err());
    assert_eq!(locked.export_checkpoint_json().unwrap(),before);

    let mut s=scene(false);
    s.execute(command(command_json)).unwrap();
    let cp=s.export_checkpoint_json().unwrap();
    for case in 0..3 {
        let mut forged:Value=serde_json::from_str(&cp).unwrap();
        match case {
            0 => forged["edits"][1]["document"]["objects"][3]["layer"]=json!(id(2)),
            1 => {
                let event=forged["edits"][1].as_object_mut().unwrap();
                event.remove("mixed_witness");
                forged.as_object_mut().unwrap().remove("witnessed");
                forged["schema"]=json!("tomo.session-history/4");
            }
            _ => {
                forged["edits"][1]["mixed_witness"]["operation"]["writable"]=json!(["tool"]);
                forged["edits"][1]["mixed_witness"]["operation"]["read_only"]=json!(["wall"]);
            }
        }
        assert!(KernelSessionV2::import_checkpoint_json(format!("forged-{case}"),&forged.to_string()).is_err());
    }
    assert_eq!(s.export_checkpoint_json().unwrap(),cp);
}

#[test]
fn mixed_loose_and_authored_multi_split_keeps_tools_and_binds_each_native_piece() {
    let mut s=scene(false);
    // Exact importer permits loose geometry alongside an existing authored
    // document (a common older-project migration), without inventing a row.
    let loose=prism("loose-cutter",[1.,-1.,-1.],[1.,7.,6.]);
    s.execute(KernelCommandV2::ImportBrep{
        archive:serde_json::to_string(loose.body().unwrap()).unwrap(),
    }).unwrap();
    let original=s.document_graph().unwrap().clone();
    let prior=s.export_checkpoint_json().unwrap();
    let KernelOutputV2::Preview{lease,change}=stage(&mut s,json!({
        "type":"boolean_sets","operation":"split",
        "targets":["wall"],"tools":["tool","loose-cutter"],
    })) else {panic!("expected genuine multi-cutter split")};
    let candidate=s.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(candidate.objects.len(),6);
    assert_eq!(candidate.objects[..3],original.objects);
    for row in &candidate.objects[3..] {
        assert_eq!(row.layer,id(1));
        assert_eq!(row.material,Some(id(3)));
        assert!(candidate.groups[0].members.contains(&row.id));
    }
    assert!(!change.upserted.contains(&eid("tool")));
    assert!(!change.upserted.contains(&eid("loose-cutter")));
    assert!(change.removed.is_empty());
    assert_eq!(change.document_upserted.len(),3);
    assert_eq!(s.export_checkpoint_json().unwrap(),prior);
    s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
    let after=s.document_graph().unwrap().clone();
    assert_eq!(s.body(&eid("loose-cutter")).unwrap(),loose.body().unwrap());
    let mut cold=KernelSessionV2::import_checkpoint_json("mixed-split-cold",&s.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.document_graph(),Some(&after));
    let stock_total=cold.entities().filter(|(key,_)| !["tool","loose-cutter","sentinel"].contains(&key.0.as_str()))
        .map(|(_,e)|measure(e.body().unwrap()).unwrap().volume).sum::<f64>();
    assert!((stock_total-120.).abs()<1e-9);
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&original));
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&after));
}
