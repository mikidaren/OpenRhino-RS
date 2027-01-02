//! Real native SubD project, smooth limit display, native authoring history,
//! independent curve/face inputs, conversion quality and cold persistence.
use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
fn xyz(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}
fn frame(x:f64,y:f64,z:f64)->Value{
    let c=3_f64.sqrt()/2.;let s=0.5;
    json!({"origin":xyz(x,y,z),"x_axis":xyz(c,s,0.),"y_axis":xyz(-s,c,0.),"normal":xyz(0.,0.,1.)})
}
const LAYER:&str="00000000-0000-4000-8000-000000000071";
struct Host{registry:KernelDocumentRegistryV2,document:String,revision:u64,ids:usize,record_checkpoint:bool}
impl Host{
    fn new()->Self{Self{registry:KernelDocumentRegistryV2::default(),document:"subd-native-project".into(),revision:0,ids:4096,record_checkpoint:false}}
    fn call(&mut self,op:&str,fields:Value)->Value{
        // Full display reads/checkpoints are still executed/asserted, but not
        // all duplicated into the parity log. Replay the mutations, actual
        // preview rows, singular reads, quality/measurement and cold archive.
        let record=match op{
            "read"=>fields.get("previewLease").is_some()||fields.get("entityId").is_some(),
            "checkpoint"=>self.record_checkpoint,
            _=>true,
        };
        let mut q=json!({"protocolVersion":2,"documentId":self.document,"op":op});
        if op!="open"&&op!="stage_open"{q["expectedRevision"]=json!(self.revision);}
        q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let raw=q.to_string();let reply=run_session_command_v2(&mut self.registry,&raw);
        let value:Value=serde_json::from_str(&reply).unwrap();
        assert_eq!(value["ok"],true,"{raw}: {reply}");
        if record&&std::env::var_os("TOMO_SUBD_WIRE").is_some(){println!("SUBD_WIRE {}",json!([raw,reply]));}
        self.revision=value["revision"].as_u64().unwrap();value["result"].clone()
    }
    fn exec(&mut self,command:Value)->Value{self.call("execute",json!({"command":command}))}
    fn archive(&mut self)->String{self.call("checkpoint",json!({}))["archive"].as_str().unwrap().into()}
    fn witness_archive(&mut self)->String{self.record_checkpoint=true;let a=self.archive();self.record_checkpoint=false;a}
    fn read(&mut self,ids:Value)->Value{
        self.call("read",json!({"entityId":ids[0],"chordTolerance":0.03}))["views"].clone()
    }
    fn all(&mut self)->Value{self.call("read",json!({"chordTolerance":0.03}))["views"].clone()}
    fn object(&mut self)->String{self.ids+=1;format!("00000000-0000-4000-8000-{:012x}",self.ids)}
    fn authored_curve(&mut self,curve:Value){
        let object_id=self.object();
        self.exec(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{"layer":LAYER,"object_id":object_id,"geometry":curve}}}));
    }
    fn command(&mut self,prefix:&str,op:Value,reserve:usize)->Value{
        let ids=(0..reserve).map(|_|self.object()).collect::<Vec<_>>();
        json!({"type":"extra_subd_op","op":op,"output_prefix":prefix,"layer":LAYER,"object_ids":ids})
    }
    fn preview_edit(&mut self,command:Value)->Value{
        let before=self.archive();let initial=self.all();let base=self.revision;
        let staged=self.exec(json!({"type":"preview","owner":"subd-proof","base_revision":base,"edit":command}));
        assert_eq!(self.revision,base);
        let output=&staged["reply"]["output"];let lease=output["lease"].clone();let ids=output["change"]["upserted"].clone();
        assert!(!ids.as_array().unwrap().is_empty());
        let ghost=self.call("read",json!({"entityIds":ids,"chordTolerance":0.03,"previewLease":lease}))["views"].clone();
        for row in ghost.as_array().unwrap(){
            let d=&row["display"];assert_eq!(d["kind"],"body");assert_eq!(d["status"],"ready");
            assert!(d["positions"].as_array().unwrap().len()>=4);
            assert!(!d["triangleFaceIds"].as_array().unwrap().is_empty());
            assert!(!d["edgeSegmentIds"].as_array().unwrap().is_empty());
        }
        assert_eq!(self.archive(),before);
        self.exec(json!({"type":"commit_preview","lease":lease}));
        assert_eq!(self.revision,base+1);
        let after=self.all();
        for row in ghost.as_array().unwrap(){assert!(after.as_array().unwrap().contains(row));}
        self.exec(json!({"type":"undo"}));assert_eq!(self.all(),initial);
        self.exec(json!({"type":"redo"}));assert_eq!(self.all(),after);
        ghost
    }
    fn subd(&mut self,prefix:&str,op:Value,reserve:usize)->Value{let cmd=self.command(prefix,op,reserve);self.preview_edit(cmd)}
}
fn cage(view:&Value)->&Value{let d=&view["display"];assert_eq!(d["bodyClass"],"subd");&d["subdCage"]}
fn line(id:&str,a:Value,b:Value)->Value{json!({"type":"line","id":id,"start":a,"end":b})}
#[test]
fn native_subd_nine_ops_cold_undo_and_limit_conversion(){
    let mut h=Host::new();h.call("open",json!({}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Native SubD architecture","parent":null,"material":null,"color":[90,100,120,255],
        "plot_color":[0,0,0,255],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}}));
    let plane=h.subd("plane",json!({"op":"plane","placement":frame(0.15,0.23,0.5),"width":3.3,"depth":2.1,"u_count":3,"v_count":2,"flat":false}),1);
    assert_eq!(cage(&plane[0])["faceCount"],6);
    let boxed=h.subd("box",json!({"op":"box","placement":frame(5.15,0.23,0.5),"width":2.2,"depth":1.7,"height":3.1,"x_count":1,"y_count":1,"z_count":1,"flat":false}),1);
    assert_eq!(cage(&boxed[0])["faceCount"],6);
    let sphere=h.subd("sphere",json!({"op":"sphere","placement":frame(10.15,0.23,2.5),"radius":1.3,"segments":2,"flat":false}),1);
    assert_eq!(cage(&sphere[0])["faceCount"],24);
    let cyl=h.subd("cyl",json!({"op":"cylinder","placement":frame(14.15,0.23,0.5),"radius":1.2,"height":-2.7,"radial_count":7,"height_count":2,"cap":true,"flat":false}),1);
    assert!(cage(&cyl[0])["faceCount"].as_u64().unwrap()>14);
    // Smooth/Flat are views of the same cage, not replacement geometry.
    let flat=h.subd("view",json!({"op":"display","sources":["box_1"],"flat":true}),0);
    assert_eq!(flat[0]["display"]["subdFlat"],true);
    assert_eq!(cage(&flat[0]),cage(&boxed[0]));
    assert!(boxed[0]["display"]["indices"].as_array().unwrap().len()>flat[0]["display"]["indices"].as_array().unwrap().len());
    h.subd("view",json!({"op":"display","sources":["box_1"],"flat":false}),0);
    // Real curve masters, not display line samples.
    h.authored_curve(line("profile",xyz(2.,8.,0.),xyz(3.,8.,2.)));
    h.authored_curve(line("loft-a",xyz(5.,8.,1.),xyz(7.,8.,1.)));
    h.authored_curve(line("loft-b",xyz(5.,10.,2.5),xyz(7.,10.,3.)));
    h.authored_curve(line("rail-a",xyz(12.,8.,1.),xyz(15.,8.,1.)));
    h.authored_curve(line("rail-b",xyz(12.,8.,1.),xyz(10.,10.,1.)));
    h.authored_curve(line("rail-c",xyz(12.,8.,1.),xyz(10.,6.,2.)));
    let revolve=h.subd("rev",json!({"op":"revolve","source":"profile","axis_start":xyz(0.,8.,0.),"axis_end":xyz(0.4,8.,3.),"start_angle":0.,"sweep":std::f64::consts::TAU,"profile_count":3,"radial_count":8,"flat":false}),1);
    assert!(cage(&revolve[0])["faceCount"].as_u64().unwrap()>=24);
    let loft=h.subd("loft",json!({"op":"loft","sections":[{"source":"loft-a","seam":0.,"flipped":false},{"source":"loft-b","seam":0.,"flipped":false}],"profile_count":4,"closed_sections":false,"flat":false}),1);
    assert_eq!(cage(&loft[0])["faceCount"],4);
    let pipe=h.subd("pipe",json!({"op":"multi_pipe","sources":["rail-a","rail-b","rail-c"],"radius":0.16,"radial_count":8,"strut_divisions":2,"cap":true,"flat":false}),1);
    assert!(cage(&pipe[0])["faceCount"].as_u64().unwrap()>44);
    let offset=h.subd("off",json!({"op":"offset","sources":["plane_1"],"distance":0.2,"solid":true,"delete_input":false}),1);
    assert!(cage(&offset[0])["faceCount"].as_u64().unwrap()>6);
    let m=h.call("inspect_mass_properties",json!({"entityId":"box_1"}));
    assert_eq!(m["volumeMethod"],"numeric_integral");
    assert!(m["volumeM3"].as_f64().unwrap_or(0.)>0.);
    // Ordinary native transforms preserve actual cage topology and class.
    for op in [json!({"kind":"move","world_displacement":xyz(0.37,-0.15,0.23)}),
        json!({"kind":"rotate_angle","world_pivot":xyz(5.,0.,0.),"world_axis":xyz(1.,0.,1.),"radians":0.5235987755982988}),
        json!({"kind":"scale","world_pivot":xyz(5.,0.,0.),"factors":xyz(1.3,0.8,1.2)})] {
        let edit=h.preview_edit(json!({"type":"transform_batch","targets":[{"kind":"entity","id":"box_1"}],"transform":op}));
        assert_eq!(cage(&edit[0]),cage(&boxed[0]));
    }
    let current=h.read(json!(["box_1"]));let face=current[0]["display"]["triangleFaceIds"][0].clone();
    let extraction=json!({"op":"extract","targets":[{"body":"box_1","face":face}],"tolerance":0.02});
    let q=h.call("query_subd_conversion_quality",json!({"conversion":extraction,"outputPrefix":"extract"}));
    assert_eq!(q["rows"][0]["quality"]["source_faces"],1);
    assert_eq!(q["rows"][0]["quality"]["approximated_source_faces"],0);
    let extracted=h.subd("extract",extraction,256);
    assert_eq!(extracted.as_array().unwrap().len(),1);
    assert!(extracted.as_array().unwrap().iter().all(|v|v["display"].get("bodyClass").is_none()));
    // A real extraordinary sphere face has a finite native fit enclosure,
    // not a fictitious exact regular patch. Source remains unchanged.
    let sphere_view=h.read(json!(["sphere_1"]));let irregular_face=sphere_view[0]["display"]["triangleFaceIds"][0].clone();
    let irregular=json!({"op":"extract","targets":[{"body":"sphere_1","face":irregular_face}],"tolerance":0.02});
    let q=h.call("query_subd_conversion_quality",json!({"conversion":irregular,"outputPrefix":"irregular"}));
    assert_eq!(q["rows"][0]["quality"]["approximated_source_faces"],1);
    assert!(q["rows"][0]["quality"]["approximation_upper_m"].as_f64().unwrap().is_finite());
    let sheets=h.subd("irregular",irregular,256);
    assert!(sheets.as_array().unwrap().iter().all(|v|v["display"].get("bodyClass").is_none()));
    let convert=json!({"op":"to_nurbs","sources":["box_1"],"delete_input":false,"tolerance":0.02});
    let quality=h.call("query_subd_conversion_quality",json!({"conversion":convert,"outputPrefix":"convert"}));
    assert_eq!(quality["rows"][0]["quality"]["source_faces"],6);
    assert_eq!(quality["rows"][0]["quality"]["approximated_source_faces"],0);
    let converted=h.subd("convert",convert,256);
    assert_eq!(converted.as_array().unwrap().len(),6);
    assert!(converted.as_array().unwrap().iter().all(|v|v["display"].get("bodyClass").is_none()));
    let expected:Vec<_>=quality["rows"][0]["quality"]["coverage"].as_array().unwrap().iter()
        .flat_map(|r|r["output_ids"].as_array().unwrap().iter().cloned()).collect();
    for id in expected{assert!(converted.as_array().unwrap().iter().any(|r|r["entityId"]==id));}
    // The ordinary default 2×2×2 segmented box must not take the coarse
    // extraordinary approximation path: its fixed affine grid is exact.
    let grid=h.subd("grid-box",json!({"op":"box","placement":frame(20.15,0.23,0.5),"width":2.2,"depth":1.7,"height":3.1,"x_count":2,"y_count":2,"z_count":2,"flat":false}),1);
    assert_eq!(cage(&grid[0])["faceCount"],24);
    let grid_face=grid[0]["display"]["triangleFaceIds"][0].clone();
    let grid_extract=json!({"op":"extract","targets":[{"body":"grid-box_1","face":grid_face}],"tolerance":0.02});
    let q=h.call("query_subd_conversion_quality",json!({"conversion":grid_extract,"outputPrefix":"grid-face"}));
    assert_eq!(q["rows"][0]["quality"]["exact_affine_grid_faces"],1);
    assert_eq!(q["rows"][0]["quality"]["approximated_source_faces"],0);
    assert_eq!(h.subd("grid-face",grid_extract,256).as_array().unwrap().len(),1);
    let grid_convert=json!({"op":"to_nurbs","sources":["grid-box_1"],"delete_input":false,"tolerance":0.02});
    let q=h.call("query_subd_conversion_quality",json!({"conversion":grid_convert,"outputPrefix":"grid-convert"}));
    assert_eq!(q["rows"][0]["quality"]["exact_affine_grid_faces"],24);
    assert_eq!(q["rows"][0]["quality"]["tolerance_reached"],true);
    assert_eq!(h.subd("grid-convert",grid_convert,256).as_array().unwrap().len(),24);
    let archive=h.witness_archive();let view=h.all();let revision=h.revision;
    h.document="subd-native-cold".into();h.call("stage_open",json!({"archive":archive}));
    assert_eq!(h.revision,revision);assert_eq!(h.all(),view);assert_eq!(h.witness_archive(),archive);
}

#[test]
fn native_subd_control_components_preserve_shared_cage_and_history(){
    use std::collections::BTreeSet;
    let mut h=Host::new();h.call("open",json!({}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Mixed SubD controls","parent":null,"material":null,"color":[90,100,120,255],
        "plot_color":[0,0,0,255],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}}));
    let boxed=h.subd("cage",json!({"op":"box","placement":frame(12.15,-4.23,7.75),
        "width":2.2,"depth":1.7,"height":3.1,"x_count":1,"y_count":1,"z_count":1,"flat":false}),1);
    let open=h.subd("sheet",json!({"op":"plane","placement":frame(-5.15,2.23,1.5),
        "width":4.2,"depth":3.7,"u_count":2,"v_count":2,"flat":true}),1);
    h.authored_curve(line("reference",xyz(0.,-2.,0.),xyz(7.,-2.,3.)));
    let reference=h.read(json!(["reference"]));
    let edge=boxed[0]["display"]["topologyEdgeSnaps"][0]["id"].clone();
    h.subd("crease",json!({"op":"set_crease","targets":[{"body":"cage_1","edge":edge}],"hard":false}),0);
    let original=h.read(json!(["cage_1"]));
    let baseline_archive=h.archive();
    let mut previous=original[0]["display"].clone();
    let initial_open=open[0]["display"].clone();
    let vertices=|d:&Value|d["topologyVertices"].as_array().unwrap().iter()
        .map(|v|v["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let ids=vertices(&previous);
    let edge_row=previous["topologyEdgeSnaps"][0].clone();
    let a=edge_row["start"].as_str().unwrap().to_owned();
    let b=edge_row["end"].as_str().unwrap().to_owned();
    let face=previous["triangleFaceIds"][0].as_str().unwrap().to_owned();
    let open_v=initial_open["topologyVertices"][0]["id"].as_str().unwrap().to_owned();
    let position=|v:&Value|[v[0].as_f64().unwrap(),v[1].as_f64().unwrap(),v[2].as_f64().unwrap()];
    let world=|p:[f64;3], origin:[f64;3]|{
        let(c,s)=(3_f64.sqrt()/2.,0.5);
        [origin[0]+c*p[0]-s*p[1],origin[1]+s*p[0]+c*p[1],origin[2]+p[2]]
    };
    let assert_delta=|before:&Value,after:&Value,selected:&BTreeSet<String>,delta:[f64;3],origin:[f64;3]|{
        assert_eq!(vertices(before),vertices(after));
        assert_eq!(before["subdCage"],after["subdCage"]);
        assert_eq!(before["subdFlat"],after["subdFlat"]);
        assert_eq!(before["placement"],after["placement"]);
        for (a,b) in before["topologyVertices"].as_array().unwrap().iter().zip(after["topologyVertices"].as_array().unwrap()){
            let pa=world(position(&a["position"]),origin);let pb=world(position(&b["position"]),origin);
            let d=if selected.contains(a["id"].as_str().unwrap()){delta}else{[0.;3]};
            for j in 0..3{assert!((pb[j]-pa[j]-d[j]).abs()<1e-10,"{a} {b}");}
        }
        assert_ne!(before["positions"],after["positions"]);
    };
    let delta=[0.23_f64,0.15,0.4];
    // Single control vertex: world motion changes one pole only, with no
    // triangulated substitute and no re-minting the cage handles.
    let edit=h.preview_edit(json!({"type":"transform_subobject","target":{"kind":"vertex","body":"cage_1","vertex":ids[0]},
        "transform":{"kind":"move","world_displacement":xyz(delta[0],delta[1],delta[2])}}));
    assert_delta(&previous,&edit[0]["display"],&BTreeSet::from([ids[0].clone()]),delta,[12.15,-4.23,7.75]);
    previous=edit[0]["display"].clone();
    // Duplicate edge+vertex target shares one vertex: both endpoints travel
    // exactly once. A second body (open flat cage) participates atomically.
    let edit=h.preview_edit(json!({"type":"transform_subobjects","targets":[
        {"kind":"vertex","body":"cage_1","vertex":a},{"kind":"edge","body":"cage_1","edge":edge},
        {"kind":"vertex","body":"sheet_1","vertex":open_v}],
        "transform":{"kind":"move","world_displacement":xyz(-0.12,0.08,0.3)}}));
    let after=edit.as_array().unwrap().iter().find(|x|x["entityId"]=="cage_1").unwrap()["display"].clone();
    let after_open=&edit.as_array().unwrap().iter().find(|x|x["entityId"]=="sheet_1").unwrap()["display"];
    assert_delta(&previous,&after,&BTreeSet::from([a.clone(),b.clone()]),[-0.12,0.08,0.3],[12.15,-4.23,7.75]);
    assert_delta(&initial_open,after_open,&BTreeSet::from([open_v]),[-0.12,0.08,0.3],[-5.15,2.23,1.5]);
    previous=after;
    // Face rotation and edge scale: four selected shared cage corners and
    // two endpoints respectively, never all eight.
    for (target,op,n) in [
        (json!({"kind":"face","body":"cage_1","face":face}),json!({"kind":"rotate_angle","world_pivot":xyz(12.15,-4.23,7.75),"world_axis":xyz(0.,1.,0.),"radians":0.15}),4usize),
        (json!({"kind":"edge","body":"cage_1","edge":edge}),json!({"kind":"scale","world_pivot":xyz(11.,-5.,7.),"factors":xyz(1.1,0.9,1.15)}),2usize)
    ]{
        let edit=h.preview_edit(json!({"type":"transform_subobject","target":target,"transform":op}));
        let d=&edit[0]["display"];
        assert_eq!(vertices(d),ids);assert_eq!(cage(&edit[0]),cage(&boxed[0]));
        let changed=previous["topologyVertices"].as_array().unwrap().iter().zip(d["topologyVertices"].as_array().unwrap())
            .filter(|(a,b)|position(&a["position"]).iter().zip(position(&b["position"])).any(|(x,y)|(x-y).abs()>1e-9)).count();
        // A vertex exactly at the rotation pivot remains fixed.
        assert!(changed==n||n==4&&changed==3,"{changed} of {n}");
        previous=d.clone();
    }
    assert_eq!(h.read(json!(["reference"])),reference);
    let archive=h.witness_archive();let view=h.all();let revision=h.revision;
    assert_ne!(archive,baseline_archive);
    h.document="subd-control-cold".into();h.call("stage_open",json!({"archive":archive}));
    assert_eq!(h.revision,revision);assert_eq!(h.all(),view);assert_eq!(h.witness_archive(),archive);
    h.exec(json!({"type":"undo"}));h.exec(json!({"type":"redo"}));assert_eq!(h.all(),view);
}
