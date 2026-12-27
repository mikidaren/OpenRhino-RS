//! Package A M4: native body shell/offset/cap across the session JSON boundary.
//! TOMO_PACKAGE_A_SOLID_WITNESS=1 emits raw native request/reply pairs for
//! Node and Chromium parity; TOMO_PACKAGE_A_SOLID_FIXTURES exports physical
//! picking fixtures, actual original IDs and measured expected outputs.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    measure::measure,
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    validate::validate,
    BrepBodyV2, Surface3D, RigidPlacement, ShellKind,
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
    if std::env::var_os("TOMO_PACKAGE_A_SOLID_WITNESS").is_some() {
        println!("PACKAGE_A_SOLID_WIRE {}", json!([request, reply]));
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
    let Some(dir) = std::env::var_os("TOMO_PACKAGE_A_SOLID_FIXTURES") else {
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
        json!({"type":"preview","owner":"package-a-solid","base_revision":rev,"edit":command}),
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
        .filter_map(|(id,e)|e.body().map(|body|(id.0.clone(),measure(body).ok().map(|m|m.volume))))
        .collect::<BTreeMap<_,_>>();
    let before_mass=mass(&before_session);let after_mass=mass(&after_session);
    assert_eq!(before_mass.len(),after_mass.len());
    let up=change["upserted"].as_array().unwrap();
    assert!(change["removed"].as_array().unwrap().is_empty());
    for id in up{
        let id=id.as_str().unwrap();
        let after=after_mass[id].expect("closed solid volume after edit");
        match command["type"].as_str().unwrap(){
            "shell_solids"=>assert!(after<before_mass[id].unwrap()),
            "offset_solids"=>{
                let member=command["members"].as_array().unwrap().iter().find(|m|m["body"]==id).unwrap();
                if member["signed_distance"].as_f64().unwrap()>0.{assert!(after>before_mass[id].unwrap());}
                else{assert!(after<before_mass[id].unwrap());}
            }
            "cap_solids"=>assert!(after>0.),
            _=>panic!("unexpected solid feature"),
        }
        let body=after_session.entity(&EntityIdV2(id.into())).unwrap().body().unwrap();
        validate(body,TOLERANCE).unwrap();
        assert!(body.shells.iter().any(|shell|shell.kind==ShellKind::Outer));
        assert!(body.shells.iter().all(|shell|shell.kind!=ShellKind::Open));
    }
    let expected=json!({"beforeVolumes":before_mass,"afterVolumes":after_mass,"upserted":up,"checkpoint":after,
        "members":command["members"]});
    save_fixture(doc,rev,&before,&command,&expected);
    // Native cold-reopen and history below are the exact persisted editable
    // project; this is independent of any external exchange-format support.
    let affected=up.iter().map(|id|id.as_str().unwrap()).collect::<std::collections::BTreeSet<_>>();
    for (id,source) in before_session.entities(){
        if !affected.contains(id.0.as_str()){
            assert_eq!(after_session.entity(id),Some(source),"unselected native entity changed: {}",id.0);
            assert_eq!(after_rows.get(&id.0),before_rows.get(&id.0),"unselected display changed: {}",id.0);
        }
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



fn native_body<'a>(s:&'a KernelSessionV2,id:&str)->&'a BrepBodyV2 {
    s.entity(&EntityIdV2(id.into())).unwrap().body().unwrap()
}
fn face(body:&BrepBodyV2,axis:Vec3,z:f64)->String {
    body.faces.iter().find_map(|f|match &f.surface{
        Surface3D::Plane{frame} if frame.normal.dot(axis).abs()>0.999&&
            (frame.origin.dot(axis)-z).abs()<TOLERANCE=>Some(f.id.0.clone()),
        _=>None,
    }).unwrap()
}
fn scale_skew(host:&mut Host,doc:&str,rev:u64,id:&str)->u64{
    exec(host,doc,rev,json!({"type":"transform_batch","targets":[{"kind":"entity","id":id}],
        "transform":{"kind":"scale_axis","world_pivot":{"x":0.15,"y":0.23,"z":0.},
        "world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}}),rev+1);
    rev+1
}
fn shell(doc:&str,degrees:f64,skew:bool,open:usize,multi:bool){
    let mut host=Host::default();
    let mut geometry=vec![box_cmd("stock",[0.15,0.23,0.],[4.,3.,2.],degrees)];
    if multi{geometry.push(box_cmd("second",[7.,0.23,0.],[4.,3.,2.],30.));}
    let mut rev=setup(&mut host,doc,geometry,true);
    let before=checkpoint_session("original",&archive(&mut host,doc,rev));
    let b=native_body(&before,"stock");
    let mut openings=vec![face(b,Vec3::unit_z(),2.)];
    if open>1{openings.push(face(b,Vec3::unit_y(),0.));}
    if skew{rev=scale_skew(&mut host,doc,rev,"stock");}
    let boundary=if open==0{json!({"kind":"sealed","void_shell":"cavity"})}else{json!({"kind":"open","opening_faces":openings})};
    let mut members=vec![json!({"body":"stock","inward_thickness":0.2,"boundary":boundary})];
    if multi{members.push(json!({"body":"second","inward_thickness":0.2,"boundary":{"kind":"sealed","void_shell":"second-cavity"}}));}
    let (_,after,_)=exercise(&mut host,doc,rev,json!({"type":"shell_solids","members":members}));
    if !skew{
        let expected=match open{0=>9.024,1=>7.152,2=>5.856,_=>unreachable!()};
        assert_mass(&after,"stock",expected);
    }
    if multi{assert_mass(&after,"second",9.024);}
}
fn assert_mass(s:&KernelSessionV2,id:&str,expected:f64){
    let actual=measure(native_body(s,id)).unwrap().volume;
    assert!((actual-expected).abs()<1e-8,"{id}: {actual} != {expected}");
}
fn offset(doc:&str,degrees:f64,skew:bool,distance:f64,second:Option<f64>){
    let mut host=Host::default();let mut geometry=vec![box_cmd("stock",[0.15,0.23,0.],[4.,3.,2.],degrees)];
    if second.is_some(){geometry.push(box_cmd("second",[7.,0.23,0.],[4.,3.,2.],0.));}
    let mut rev=setup(&mut host,doc,geometry,true);
    if skew{rev=scale_skew(&mut host,doc,rev,"stock");}
    let mut members=vec![json!({"body":"stock","signed_distance":distance})];
    if let Some(distance)=second{members.push(json!({"body":"second","signed_distance":distance}));}
    let (_,after,_)=exercise(&mut host,doc,rev,json!({"type":"offset_solids","members":members}));
    let expected=|d:f64|(4.+2.*d)*(3.+2.*d)*(2.+2.*d);
    if !skew{assert_mass(&after,"stock",expected(distance));}
    if let Some(distance)=second{assert_mass(&after,"second",expected(distance));}
}
fn concave_shell(doc:&str,open:bool){
    let mut host=Host::default();
    let points=[[0.,0.],[6.,0.],[6.,2.],[2.,2.],[2.,5.],[0.,5.]];
    let outer=points.iter().zip(points.iter().cycle().skip(1)).map(|(start,end)|json!({"kind":"line","start":start,"end":end})).collect::<Vec<_>>();
    let geometry=json!({"type":"extrude_profile","id":"stock","profile":{"frame":Plane::xy(),"outer":outer,"holes":[]},
        "displacement":{"x":0.,"y":0.,"z":3.}});
    let rev=setup(&mut host,doc,vec![geometry],true);
    let before=checkpoint_session("L-prism",&archive(&mut host,doc,rev));
    assert_mass(&before,"stock",54.);
    let body=native_body(&before,"stock");
    let boundary=if open{
        // Top + south: the latter is the long exterior side of this L.
        json!({"kind":"open","opening_faces":[face(body,Vec3::unit_z(),3.),"side:0:0"]})
    }else{json!({"kind":"sealed","void_shell":"cavity"})};
    let (_,after,_)=exercise(&mut host,doc,rev,json!({"type":"shell_solids","members":[{"body":"stock","inward_thickness":0.15,"boundary":boundary}]}));
    assert_mass(&after,"stock",if open{9.41175}else{14.067});
}
fn offset_with_void(doc:&str,open:bool,d:f64){
    let mut host=Host::default();
    let mut rev=setup(&mut host,doc,vec![box_cmd("stock",[0.15,0.23,0.],[6.,4.,2.],0.)],true);
    let before=checkpoint_session("box",&archive(&mut host,doc,rev));
    let boundary=if open{
        json!({"kind":"open","opening_faces":[face(native_body(&before,"stock"),Vec3::unit_z(),2.)]})
    }else{json!({"kind":"sealed","void_shell":"cavity"})};
    exec(&mut host,doc,rev,json!({"type":"shell_solids","members":[{"body":"stock","inward_thickness":0.25,"boundary":boundary}]}),rev+1);rev+=1;
    let (_,after,_)=exercise(&mut host,doc,rev,json!({"type":"offset_solids","members":[{"body":"stock","signed_distance":d}]}));
    // Material grows/shrinks on both boundaries, preserving a real aperture
    // or enclosed cavity. Compare independent rectangular support geometry.
    let cavity_height=if open{1.75}else{1.5-2.*d};
    let expected=(6.+2.*d)*(4.+2.*d)*(2.+2.*d)-(5.5-2.*d)*(3.5-2.*d)*cavity_height;
    assert_mass(&after,"stock",expected);
    let body=native_body(&after,"stock");
    if open{assert_eq!(body.faces.iter().filter(|f|!f.inner_loops.is_empty()).count(),1);}
    else{assert!(body.shells.iter().any(|s|s.kind==ShellKind::Void));}
}
fn cap(doc:&str,kind:&str,closed_volume:f64){
    let mut host=Host::default();
    let mut rev=setup(&mut host,doc,vec![],true);
    let points=if kind=="concave"{
        json!([{"x":0.,"y":0.,"z":0.},{"x":4.,"y":0.,"z":0.},{"x":4.,"y":1.,"z":0.},
            {"x":1.,"y":1.,"z":0.},{"x":1.,"y":3.,"z":0.},{"x":0.,"y":3.,"z":0.}])
    }else{
        json!([{"x":0.,"y":0.,"z":0.},{"x":4.,"y":0.,"z":0.},{"x":4.,"y":3.,"z":0.},{"x":0.,"y":3.,"z":0.}])
    };
    let curve=if kind=="circle"{
        json!({"type":"circle","id":"profile","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"radius":1.})
    }else{json!({"type":"polyline","id":"profile","points":points,"closed":true})};
    exec(&mut host,doc,rev,doc_edit("create_on_layer",json!({"layer":uuid(11),"object_id":uuid(201),"geometry":curve})),rev+1);rev+=1;
    exec(&mut host,doc,rev,json!({"type":"extrude_sources_batch","layer":uuid(11),"sources":[{"source":{"kind":"curve","id":"profile"},"entity_id":"stock","object_id":uuid(202)}],
        "world_displacement":{"x":0.,"y":0.,"z":2.}}),rev+1);rev+=1;
    let before=checkpoint_session("open",&archive(&mut host,doc,rev));
    assert!(native_body(&before,"stock").shells.iter().any(|r|r.kind==ShellKind::Open));
    let (_,after,_)=exercise(&mut host,doc,rev,json!({"type":"cap_solids","members":[{"body":"stock","face_prefix":"caps"}]}));
    let result=native_body(&after,"stock");
    assert!(result.coedges.iter().all(|c|c.twin.is_some()));
    let mass=measure(result).unwrap().volume;
    assert!((mass-closed_volume).abs()<1e-7,"{doc}: {mass} != {closed_volume}");
}
/// A real four-span polynomial cubic, not an ellipse or polyline stand-in.
/// Its Green profile integral is 159/20 square metres; both sweeps have two
/// metres normal height, so the independent expected closed volume is 15.9.
fn cap_cubic(doc:&str,skew:bool){
    let mut host=Host::default();
    let mut rev=setup(&mut host,doc,vec![],true);
    let mut controls=[
        [2.,0.,0.,1.],[2.,0.5,0.,1.],[0.5,1.5,0.,1.],[0.,1.5,0.,1.],
        [-0.5,1.5,0.,1.],[-2.,0.5,0.,1.],[-2.,0.,0.,1.],[-2.,-0.5,0.,1.],
        [-0.5,-1.5,0.,1.],[0.,-1.5,0.,1.],[0.5,-1.5,0.,1.],[2.,-0.5,0.,1.],[2.,0.,0.,1.],
    ];
    // Exercise both source windings; keep the original rational edge masters.
    if skew{controls.reverse();}
    let knots=[0.,0.,0.,0.,1.,1.,1.,2.,2.,2.,3.,3.,3.,4.,4.,4.,4.];
    let curve=json!({"type":"nurbs_curve","id":"profile","degree":3,"knots":knots,"controls":controls,"closed":true});
    exec(&mut host,doc,rev,doc_edit("create_on_layer",json!({"layer":uuid(11),"object_id":uuid(201),"geometry":curve})),rev+1);rev+=1;
    let displacement=if skew{Vec3::new(0.5,0.25,2.)}else{Vec3::new(0.,0.,2.)};
    exec(&mut host,doc,rev,json!({"type":"extrude_sources_batch","layer":uuid(11),"sources":[{"source":{"kind":"curve","id":"profile"},"entity_id":"stock","object_id":uuid(202)}],
        "world_displacement":displacement}),rev+1);rev+=1;
    let original=checkpoint_session("cubic-open",&archive(&mut host,doc,rev));
    let open=native_body(&original,"stock");
    assert_eq!((open.faces.len(),open.edges.len(),open.vertices.len()),(4,12,8));
    assert!(open.shells.iter().any(|shell|shell.kind==ShellKind::Open));
    assert!(open.faces.iter().all(|f|matches!(f.surface,Surface3D::NurbsSurface{..})));
    let (before,after,change)=exercise(&mut host,doc,rev,json!({"type":"cap_solids","members":[{"body":"stock","face_prefix":"cubic-caps"}]}));
    let open=native_body(&before,"stock");
    let capped=native_body(&after,"stock");
    assert_eq!((capped.faces.len(),capped.edges.len(),capped.vertices.len()),(6,12,8));
    assert_eq!(capped.vertices,open.vertices);assert_eq!(capped.edges,open.edges);
    assert_eq!(capped.placement,open.placement);
    assert!(capped.shells.iter().all(|shell|shell.kind==ShellKind::Outer));
    assert!(capped.coedges.iter().all(|c|c.twin.is_some()));
    assert_eq!(capped.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    assert_eq!(change["topology"]["created"].as_array().unwrap().len(),12); // two faces, two loops, eight edge uses
    for kind in ["deleted","split","merged"]{assert!(change["topology"][kind].as_array().unwrap().is_empty());}
    let mass=measure(capped).unwrap();
    assert!((mass.volume-15.9).abs()<1e-8,"{doc}: {mass:?}");
    assert!(mass.centroid.distance(displacement*0.5)<1e-8);
    assert_eq!(after.entity(&EntityIdV2("profile".into())),original.entity(&EntityIdV2("profile".into())));
}
#[test]fn sealed_shell_decimal(){shell("sealed-shell-decimal",0.,false,0,false)}
#[test]fn one_open_face_rotated(){shell("shell-rotated-open",30.,false,1,false)}
#[test]fn adjacent_open_faces_skew(){shell("shell-skew-adjacent",30.,true,2,false)}
#[test]fn shell_two_authored_bodies(){shell("shell-mixed-bodies",0.,false,2,true)}
#[test]fn offset_outward_rotated(){offset("offset-outward-rotated",30.,false,0.2,None)}
#[test]fn offset_inward_skew(){offset("offset-inward-skew",30.,true,-0.2,None)}
#[test]fn offset_multi_mixed_sign(){offset("offset-mixed-bodies",0.,false,0.2,Some(-0.2))}
#[test]fn offset_multi_same_direction(){offset("offset-batch-outward",0.,false,0.2,Some(0.2))}
#[test]fn shell_concave_sealed(){concave_shell("shell-concave-sealed",false)}
#[test]fn shell_concave_adjacent(){concave_shell("shell-concave-adjacent",true)}
#[test]fn offset_closed_cavity(){offset_with_void("offset-closed-cavity",false,0.15)}
#[test]fn offset_open_aperture(){offset_with_void("offset-open-aperture",true,-0.1)}
#[test]fn cap_rectangle_two_holes(){cap("cap-rectangle","rectangle",24.)}
#[test]fn cap_concave_two_holes(){cap("cap-concave","concave",12.)}
#[test]fn cap_round_two_holes(){cap("cap-circle","circle",2.*std::f64::consts::PI)}
#[test]fn cap_cubic_polynomial_two_holes(){cap_cubic("cap-cubic",false)}
#[test]fn cap_cubic_reversed_skew_two_holes(){cap_cubic("cap-cubic-skew",true)}
