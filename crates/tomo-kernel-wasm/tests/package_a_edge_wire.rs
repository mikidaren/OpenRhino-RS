//! Package A M3: native multi-edge features across the session boundary.
//! TOMO_PACKAGE_A_EDGE_WITNESS=1 emits raw native request/reply pairs for
//! Node and Chromium parity; TOMO_PACKAGE_A_EDGE_FIXTURES exports physical
//! picking fixtures, actual original edge IDs and measured expected outputs.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    measure::measure,
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    validate::validate,
    BrepBodyV2, Curve3D, RigidPlacement, ShellKind,
};

type Host = KernelDocumentRegistryV2;
const CHORD: f64 = 0.001;
const TOLERANCE: f64 = 1e-9;
const SENTINEL: &str = "sentinel";

fn rpc(host: &mut Host, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"documentId":doc, "protocolVersion":2, "op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let request = request.to_string();
    let reply = run_session_command_v2(host, &request);
    if std::env::var_os("TOMO_PACKAGE_A_EDGE_WITNESS").is_some() {
        println!("PACKAGE_A_EDGE_WIRE {}", json!([request, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn ok(reply: Value, revision: u64) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], revision, "{reply}");
    reply["result"].clone()
}

fn exec(host: &mut Host, doc: &str, rev: u64, command: Value, result_rev: u64) -> Value {
    ok(
        rpc(
            host,
            doc,
            "execute",
            json!({"expectedRevision":rev,"command":command}),
        ),
        result_rev,
    )
}

fn output(result: &Value) -> &Value {
    &result["reply"]["output"]
}

fn archive(host: &mut Host, doc: &str, rev: u64) -> String {
    ok(
        rpc(host, doc, "checkpoint", json!({"expectedRevision":rev})),
        rev,
    )["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn read(host: &mut Host, doc: &str, rev: u64) -> Value {
    ok(
        rpc(
            host,
            doc,
            "read",
            json!({"expectedRevision":rev,"chordTolerance":CHORD}),
        ),
        rev,
    )
}

fn box_cmd(id: &str, origin: [f64; 3], size: [f64; 3], degrees: f64) -> Value {
    let [x, y, z] = origin;
    let [width, depth, height] = size;
    let (s, c) = degrees.to_radians().sin_cos();
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, y, z),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    json!({"type":"box","id":id,"placement":placement,"width":width,"depth":depth,"height":height})
}

fn uuid(n: u64) -> String {
    format!("00000000-0000-0000-0000-{n:012x}")
}

fn doc_edit(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn layer(n: u64, name: &str) -> Value {
    json!({"id":uuid(n),"name":name,"parent":null,"material":null,
      "color":[45,120,180,0],"plot_color":[0,0,0,0],
      "plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn setup(host: &mut Host, doc: &str, geometry: Vec<Value>, authored: bool) -> u64 {
    ok(rpc(host, doc, "open", json!({})), 0);
    let mut rev = 0;
    if authored {
        exec(
            host,
            doc,
            rev,
            doc_edit("initialize", layer(10, "Default")),
            rev + 1,
        );
        rev += 1;
        exec(
            host,
            doc,
            rev,
            doc_edit(
                "layer",
                json!([{"kind":"create","layer":layer(11,"Building structure")}]),
            ),
            rev + 1,
        );
        rev += 1;
    }
    for (i, command) in geometry
        .into_iter()
        .chain(std::iter::once(box_cmd(
            SENTINEL,
            [-4., 1., 0.],
            [1., 2., 3.],
            0.,
        )))
        .enumerate()
    {
        let target_layer = if command["id"] == SENTINEL { 10 } else { 11 };
        let command = if authored {
            doc_edit(
                "create_on_layer",
                json!({"layer":uuid(target_layer),"object_id":uuid(100+i as u64),"geometry":command}),
            )
        } else {
            command
        };
        exec(host, doc, rev, command, rev + 1);
        rev += 1;
    }
    rev
}

fn checkpoint_session(name: &str, text: &str) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json(name, text).unwrap()
}

fn view_map(v: &Value) -> BTreeMap<String, Value> {
    v["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["entityId"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

fn same_content(lhs: &KernelSessionV2, rhs: &KernelSessionV2) {
    assert_eq!(
        lhs.entities().collect::<Vec<_>>(),
        rhs.entities().collect::<Vec<_>>()
    );
    assert_eq!(lhs.document_graph(), rhs.document_graph());
}

fn save_fixture(doc: &str, revision: u64, checkpoint: &str, command:&Value, expected:&Value) {
    let Some(dir) = std::env::var_os("TOMO_PACKAGE_A_EDGE_FIXTURES") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{doc}.json")),
        json!({"kernelRevision":revision,"kernelCheckpoint":checkpoint,"command":command,"expected":expected}).to_string(),
    )
    .unwrap();
}

/// See exact preview outputs, commit that same lease, and cold-open both
/// underlying archives. Undo and Redo must each be a single native step.
fn exercise(
    host: &mut Host,
    doc: &str,
    rev: u64,
    command: Value,
) -> (KernelSessionV2, KernelSessionV2, Value) {
    let before = archive(host, doc, rev);
    let before_view = read(host, doc, rev);
    let before_session = checkpoint_session("before", &before);
    let preview = exec(
        host,
        doc,
        rev,
        json!({"type":"preview","owner":"package-a-edge","base_revision":rev,"edit":command}),
        rev,
    );
    let out = output(&preview);
    let ids = out["change"]["upserted"]
        .as_array()
        .unwrap_or_else(|| panic!("{preview}"));
    let lease = &out["lease"];
    assert!(lease.is_object(), "{preview}");
    let scope = if ids.is_empty() {
        let removed = out["change"]["removed"].as_array().unwrap();
        assert!(!removed.is_empty(), "{preview}");
        json!({"entityId":removed[0]})
    } else {
        json!({"entityIds":ids})
    };
    let mut fields = json!({"expectedRevision":rev,"previewLease":lease,"chordTolerance":CHORD});
    fields
        .as_object_mut()
        .unwrap()
        .extend(scope.as_object().unwrap().clone());
    let ghost = ok(rpc(host, doc, "read", fields), rev);
    let ghost_rows = view_map(&ghost);
    assert_eq!(ghost_rows.len(), ids.len(), "{ghost}");
    assert!(ghost_rows
        .values()
        .all(|row| row["display"]["kind"] == "body" && row["display"]["status"] == "ready"));
    assert_eq!(
        archive(host, doc, rev),
        before,
        "preview mutated committed history"
    );
    assert_eq!(
        read(host, doc, rev),
        before_view,
        "preview leaked into committed display"
    );

    let result = exec(
        host,
        doc,
        rev,
        json!({"type":"commit_preview","lease":lease}),
        rev + 1,
    );
    let change = &output(&result)["change"];
    assert_eq!(
        change, &out["change"],
        "commit diverged from exact staged edit"
    );
    let after_view = read(host, doc, rev + 1);
    let after_rows = view_map(&after_view);
    for (id, row) in ghost_rows {
        assert_eq!(
            after_rows.get(&id),
            Some(&row),
            "paint/commit geometry mismatch: {id}"
        );
    }
    for id in change["removed"].as_array().unwrap() {
        assert!(
            !after_rows.contains_key(id.as_str().unwrap()),
            "{id} was not removed"
        );
    }
    let before_rows = view_map(&before_view);
    assert_eq!(after_rows[SENTINEL], before_rows[SENTINEL]);
    assert_eq!(
        after_view["undoDepth"].as_u64().unwrap(),
        before_view["undoDepth"].as_u64().unwrap() + 1
    );
    let after = archive(host, doc, rev + 1);
    let after_session = checkpoint_session("after", &after);
    assert_eq!(before_session.document_graph(),after_session.document_graph());
    let mass = |session:&KernelSessionV2| session.entities()
        .map(|(id,e)|(id.0.clone(),measure(e.body().unwrap()).unwrap().volume))
        .collect::<BTreeMap<_,_>>();
    let before_mass=mass(&before_session);let after_mass=mass(&after_session);
    assert_eq!(before_mass.len(),after_mass.len());
    let up=change["upserted"].as_array().unwrap();
    assert!(change["removed"].as_array().unwrap().is_empty());
    for id in up{
        let id=id.as_str().unwrap();
        assert!(after_mass[id]<before_mass[id]);
        let body=after_session.entity(&EntityIdV2(id.into())).unwrap().body().unwrap();
        validate(body,TOLERANCE).unwrap();
        assert!(body.shells.iter().any(|shell|shell.kind==ShellKind::Outer));
        assert!(body.shells.iter().all(|shell|shell.kind!=ShellKind::Open));
    }
    let expected=json!({"beforeVolumes":before_mass,"afterVolumes":after_mass,"upserted":up,"checkpoint":after,
        "edgesByBody":command["members"]});
    save_fixture(doc,rev,&before,&command,&expected);
    if let Some(graph)=after_session.document_graph(){
        // Same public export/import transport used by the desktop command.
        // The real standard file is cold-opened in a separate document, never
        // the source session or its native .tomo history.
        use base64::{Engine,engine::general_purpose::STANDARD};
        let exported=ok(rpc(host,doc,"export_exact",json!({"expectedRevision":rev+1,
            "export":{"format":"3dm","version":8}})),rev+1);
        let bytes=STANDARD.decode(exported["bytesBase64"].as_str().unwrap()).unwrap();
        assert_eq!(bytes.len(),exported["byteLength"].as_u64().unwrap() as usize);
        assert_eq!(&bytes[..24],b"3D Geometry File Format ");
        if let Some(dir)=std::env::var_os("TOMO_PACKAGE_A_EDGE_3DM_FIXTURES"){
            let dir=std::path::PathBuf::from(dir);assert!(dir.is_absolute()&&dir.is_dir());
            std::fs::write(dir.join(format!("{doc}.3dm")),&bytes).unwrap();
        }
        let exchange=format!("{doc}-3dm-cold");
        ok(rpc(host,&exchange,"open",json!({})),0);
        exec(host,&exchange,0,json!({"type":"import_3dm_document","bytes":bytes}),1);
        let decoded=checkpoint_session("3dm-cold",&archive(host,&exchange,1));
        let g=decoded.document_graph().unwrap();
        assert_eq!(g.objects,graph.objects);
        assert_eq!(g.layers,graph.layers);
        assert_eq!(g.groups,graph.groups);
        assert_eq!(g.materials,graph.materials);
        assert_eq!(g.definitions,graph.definitions);
        assert_eq!(g.instances,graph.instances);
        assert_eq!(g.unit_system,graph.unit_system);
        assert_eq!(decoded.entities().count(),after_session.entities().count());
        let physical=|b:&BrepBodyV2,p:Vec3|{let f=b.placement.frame();f.origin+f.x_axis*p.x+f.y_axis*p.y+f.normal*p.z};
        for (id,source) in after_session.entities(){
            let source=source.body().unwrap();
            let actual=decoded.body(id).unwrap();
            validate(actual,TOLERANCE).unwrap();
            assert_eq!(source.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),actual.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
            assert_eq!(source.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),actual.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
            assert_eq!(source.vertices.len(),actual.vertices.len());
            for (v,w) in source.vertices.iter().zip(&actual.vertices){
                assert_eq!(v.id,w.id);
                assert!(physical(source,v.position).distance(physical(actual,w.position))<=TOLERANCE);
            }
            assert!((measure(actual).unwrap().volume-after_mass[&id.0]).abs()<=TOLERANCE*measure(source).unwrap().area.max(1.));
        }
        assert_eq!(archive(host,doc,rev+1),after,"3DM export/cold import changed source history");
    }
    assert_eq!(
        after_session.history_depths(),
        (before_session.history_depths().0 + 1, 0)
    );
    if let Some(graph) = after_session.document_graph() {
        assert_eq!(
            graph.layers,
            before_session.document_graph().unwrap().layers
        );
        let row = |s: &KernelSessionV2| {
            s.document_graph().unwrap().objects.iter().find(|row|
                matches!(&row.geometry, DocumentGeometryV2::SessionEntity{id} if id.0 == SENTINEL))
                .unwrap().clone()
        };
        assert_eq!(row(&after_session), row(&before_session));
    }

    let cold = format!("{doc}-cold");
    ok(
        rpc(host, &cold, "stage_open", json!({"archive":after})),
        rev + 1,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 1)), after_rows);
    exec(host, &cold, rev + 1, json!({"type":"undo"}), rev + 2);
    same_content(
        &checkpoint_session("undo", &archive(host, &cold, rev + 2)),
        &before_session,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 2)), before_rows);
    exec(host, &cold, rev + 2, json!({"type":"redo"}), rev + 3);
    same_content(
        &checkpoint_session("redo", &archive(host, &cold, rev + 3)),
        &after_session,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 3)), after_rows);
    (before_session, after_session, change.clone())
}


fn vertical(body:&BrepBodyV2)->Vec<String>{
    // Body-local native line endpoint deltas identify the original vertical
    // rails of these rectangular/skew prism fixtures without display ordinals.
    body.edges.iter().filter_map(|e|match &e.curve {
        Curve3D::Line{start,end} if (start.x-end.x).abs()<TOLERANCE&&(start.y-end.y).abs()<TOLERANCE&&
            (start.z-end.z).abs()>TOLERANCE=>Some(e.id.0.clone()),
        _=>None,
    }).collect()
}
fn top(body:&BrepBodyV2)->Vec<String>{
    let z=body.vertices.iter().map(|v|v.position.z).fold(f64::NEG_INFINITY,f64::max);
    body.edges.iter().filter_map(|e|match &e.curve {
        Curve3D::Line{start,end} if (start.z-z).abs()<TOLERANCE&&(end.z-z).abs()<TOLERANCE=>Some(e.id.0.clone()),
        _=>None,
    }).collect()
}
fn batch(session:&KernelSessionV2,ids:&[&str],fillet:bool,rim:bool)->Value {
    let mut members=Vec::new();
    for id in ids{
        let b=session.entity(&EntityIdV2((*id).into())).unwrap().body().unwrap();
        let edges=if rim{top(b)}else{vertical(b)};
        assert_eq!(edges.len(),4,"{id}");
        for (i,edge) in edges.into_iter().enumerate(){
            let mut row=json!({"target":{"body":id,"edge":edge},"new_face":format!("feature-{i}")});
            row[if fillet{"radius"}else{"distance"}]=json!(0.2);
            members.push(row);
        }
    }
    json!({"type":if fillet{"fillet_edges"}else{"chamfer_edges"},"members":members})
}
fn scenario(fillet:bool,kind:&str){
    let mut host=Host::default();
    let op=if fillet{"fillet"}else{"chamfer"};
    let doc=format!("{op}-{kind}");
    let degrees=if matches!(kind,"rotated30"|"skew"){30.}else{0.};
    let is_multi=kind=="multi-body";
    let mut geometry=vec![box_cmd("stock",[0.15,0.23,0.],[4.,3.,2.],degrees)];
    if is_multi {geometry.push(box_cmd("second",[7.,0.23,0.],[4.,3.,2.],30.));}
    let mut rev=setup(&mut host,&doc,geometry,true);
    if kind=="skew" {
        exec(&mut host,&doc,rev,json!({"type":"transform_batch","targets":[{"kind":"entity","id":"stock"}],
            "transform":{"kind":"scale_axis","world_pivot":{"x":0.15,"y":0.23,"z":0.},
            "world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}}),rev+1);
        rev+=1;
    }
    let before=checkpoint_session("before-choice",&archive(&mut host,&doc,rev));
    let ids:&[&str]=if is_multi{&["stock","second"]}else{&["stock"]};
    let mut command=batch(&before,ids,fillet,kind=="top-rim");
    if kind=="single" { command["members"].as_array_mut().unwrap().truncate(1); }
    let (_,after,change)=exercise(&mut host,&doc,rev,command);
    assert_eq!(change["upserted"].as_array().unwrap().len(),ids.len());
    for id in ids {
        assert!(after.entity(&EntityIdV2((*id).into())).unwrap().body().unwrap().faces.len()>
            before.entity(&EntityIdV2((*id).into())).unwrap().body().unwrap().faces.len());
    }
}
#[test] fn fillet_decimal_vertical(){scenario(true,"decimal")}
#[test] fn chamfer_decimal_vertical(){scenario(false,"decimal")}
#[test] fn fillet_rotated_vertical(){scenario(true,"rotated30")}
#[test] fn chamfer_rotated_vertical(){scenario(false,"rotated30")}
#[test] fn fillet_skew_vertical(){scenario(true,"skew")}
#[test] fn chamfer_skew_vertical(){scenario(false,"skew")}
#[test] fn fillet_top_rim(){scenario(true,"top-rim")}
#[test] fn chamfer_top_rim(){scenario(false,"top-rim")}
#[test] fn fillet_multi_body(){scenario(true,"multi-body")}
#[test] fn chamfer_multi_body(){scenario(false,"multi-body")}

#[test] fn fillet_single_native_edge(){scenario(true,"single")}
#[test] fn chamfer_single_native_edge(){scenario(false,"single")}
