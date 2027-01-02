use serde_json::{json, Value};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};
fn f(x: f64) -> Value {
    json!({"kind":"Float","value":x})
}
fn p(x: f64, y: f64, z: f64) -> Value {
    json!({"kind":"Vec3","value":{"x":x,"y":y,"z":z}})
}
fn node(id: &str, kind: &str, params: Value) -> Value {
    json!({"id":id,"kind":kind,"position":[0,0],"params":params})
}
fn wire(a: &str, ap: &str, b: &str, bp: &str) -> Value {
    json!({"id":format!("{a}.{ap}/{b}.{bp}"),"from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp})
}
fn graph(nodes: Vec<Value>, wires: Vec<Value>) -> Value {
    json!({"version":"1","name":"Preview only","description":"","nodes":nodes,"wires":wires})
}
fn preview(graph: &Value, outputs: Value) -> Value {
    serde_json::from_str(&evaluate_exact_blueprint_v2(
        &json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001}).to_string(),
    ))
    .unwrap()
}
fn pin(node: &str, port: &str, id: &str) -> Value {
    json!({"node":node,"port":port,"body":id})
}
fn row<'a>(r: &'a Value, id: &str) -> &'a Value {
    &r["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["entityId"] == id)
        .unwrap()["display"]
}
fn call(registry: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":"preview-only","op":op});
    q.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(registry, &q.to_string())).unwrap()
}
#[test]
fn native_point_line_circle_and_body_can_share_one_read_only_batch() {
    let g = graph(
        vec![
            node(
                "pt",
                "math.make_vec3",
                json!({"x":f(2.25),"y":f(-3.5),"z":f(4.)}),
            ),
            node(
                "line",
                "curve.line",
                json!({"start":p(1.,2.,3.),"end":p(4.,6.,8.)}),
            ),
            node(
                "circle",
                "curve.circle",
                json!({"center":p(10.,15.,2.),"radius":f(2.),"segments":{"kind":"Int","value":3}}),
            ),
            node("box", "solid.box", json!({})),
        ],
        vec![],
    );
    let pins = json!([
        pin("pt", "vec", "preview-point"),
        pin("line", "curve", "preview-line"),
        pin("circle", "curve", "preview-circle"),
        pin("box", "geometry", "preview-box")
    ]);
    let mut reg = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut reg, "open", json!({}))["ok"], true);
    let before = call(&mut reg, "checkpoint", json!({"expectedRevision":0}));
    let r = preview(&g, pins.clone());
    assert_eq!(r["ok"], true, "{r}");
    assert!(r.get("diagnostics").is_none(), "{r}");
    assert_eq!(
        row(&r, "preview-point"),
        &json!({"kind":"point","status":"ready","point":{"x":2.25,"y":-3.5,"z":4.}})
    );
    assert_eq!(row(&r, "preview-line")["representation"], "line");
    assert_eq!(
        row(&r, "preview-line")["positions"],
        json!([[0., 0., 0.], [3., 4., 5.]])
    );
    let c = row(&r, "preview-circle");
    assert_eq!(c["representation"], "conic_polyline");
    assert!(
        c["positions"].as_array().unwrap().len() > 3,
        "native circle must not use legacy segment count"
    );
    assert_eq!(row(&r, "preview-box")["kind"], "body");
    assert_eq!(
        call(&mut reg, "checkpoint", json!({"expectedRevision":0})),
        before
    );
    let rejected = call(
        &mut reg,
        "bake_blueprint_exact",
        json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins}}),
    );
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        call(&mut reg, "checkpoint", json!({"expectedRevision":0})),
        before
    );
}
#[test]
fn vectors_use_actual_signed_world_directions_and_match_bases_without_geometry() {
    let mut g = graph(
        vec![
            node("factor", "input.float_slider", json!({"value":f(-3.)})),
            node("axis", "vector.unit_z", json!({})),
            node(
                "display",
                "vector.display",
                json!({"base":{"kind":"Vec3List","value":[{"x":4.,"y":5.,"z":6.},{"x":-2.,"y":7.,"z":1.}]}}),
            ),
        ],
        vec![
            wire("factor", "value", "axis", "factor"),
            wire("axis", "vec", "display", "vector"),
        ],
    );
    let request = json!([pin("display", "display", "arrow")]);
    for factor in [-3., 6.] {
        g["nodes"][0]["params"]["value"] = f(factor);
        let r = preview(&g, request.clone());
        assert_eq!(r["ok"], true, "{r}");
        let d = row(&r, "arrow");
        assert_eq!(d["kind"], "blueprint_vectors");
        assert_eq!(
            d["arrows"],
            json!([{"base":{"x":4.,"y":5.,"z":6.},"vector":{"x":0.,"y":0.,"z":factor}},{"base":{"x":-2.,"y":7.,"z":1.},"vector":{"x":0.,"y":0.,"z":factor}}])
        );
    }
}
#[test]
fn stock_divide_points_are_real_and_keep_1025_stations() {
    let g = graph(
        vec![
            node(
                "line",
                "curve.line",
                json!({"start":p(0.,2.,3.),"end":p(1024.,2.,3.)}),
            ),
            node(
                "divide",
                "list.curve_divide",
                json!({"count":{"kind":"Int","value":1024},"count_is_segments":{"kind":"Bool","value":true}}),
            ),
        ],
        vec![wire("line", "curve", "divide", "curve")],
    );
    let r = preview(&g, json!([pin("divide", "points", "stations")]));
    assert_eq!(r["ok"], true, "{r}");
    let d = row(&r, "stations");
    assert_eq!(d["kind"], "blueprint_points");
    let points = d["points"].as_array().unwrap();
    assert_eq!(points.len(), 1025);
    assert_eq!(points[0], json!({"x":0.,"y":2.,"z":3.}));
    assert_eq!(points[1024], json!({"x":1024.,"y":2.,"z":3.}));
    assert_eq!(points[17], json!({"x":17.,"y":2.,"z":3.}));
}

#[test]
fn oblique_clockwise_arc_has_native_endpoints_and_invalid_sibling_does_not_hide_it() {
    let g = graph(
        vec![
            node(
                "plane",
                "plane.construct",
                json!({"origin":p(10.,20.,30.),"x_axis":p(1.,0.,0.),"y_axis":p(0.,0.,1.)}),
            ),
            node(
                "arc",
                "curve.arc_plane",
                json!({"radius":f(2.),"start_deg":f(90.),"end_deg":f(0.)}),
            ),
            node(
                "rect",
                "curve.rectangle_plane",
                json!({"width":f(6.),"depth":f(4.)}),
            ),
            node(
                "bad",
                "curve.line",
                json!({"start":p(1.,1.,1.),"end":p(1.,1.,1.)}),
            ),
        ],
        vec![
            wire("plane", "plane", "arc", "plane"),
            wire("plane", "plane", "rect", "plane"),
        ],
    );
    let r = preview(
        &g,
        json!([
            pin("arc", "curve", "arc"),
            pin("rect", "curve", "rect"),
            pin("bad", "curve", "bad")
        ]),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["partial"], true, "{r}");
    assert_eq!(r["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(r["diagnostics"][0]["node"], "bad");
    let arc = row(&r, "arc");
    assert_eq!(arc["representation"], "conic_polyline");
    let origin = arc["placement"]["origin"].clone();
    let start = [
        origin["x"].as_f64().unwrap(),
        origin["y"].as_f64().unwrap(),
        origin["z"].as_f64().unwrap(),
    ];
    let final_local = arc["positions"].as_array().unwrap().last().unwrap();
    let end = std::array::from_fn::<_, 3, _>(|i| start[i] + final_local[i].as_f64().unwrap());
    for (got, want) in start.iter().zip([10., 20., 32.]) {
        assert!((*got - want).abs() < 1e-9);
    }
    for (got, want) in end.iter().zip([12., 20., 30.]) {
        assert!((*got - want).abs() < 1e-9);
    }
    let rect = row(&r, "rect");
    assert_eq!(rect["representation"], "nurbs_polyline");
    let points = rect["positions"].as_array().unwrap();
    assert_eq!(points.first(), points.last());
}
#[test]
fn zero_and_empty_vectors_are_display_values_not_degenerate_cad_objects() {
    let display = |base: Value, vector: Value| {
        graph(
            vec![node(
                "display",
                "vector.display",
                json!({"base":base,"vector":vector}),
            )],
            vec![],
        )
    };
    let g = display(p(2., 3., 4.), p(0., 0., 0.));
    let r = preview(&g, json!([pin("display", "display", "zero")]));
    assert_eq!(
        row(&r, "zero")["arrows"],
        json!([{"base":{"x":2.,"y":3.,"z":4.},"vector":{"x":0.,"y":0.,"z":0.}}])
    );
    let empty = display(json!({"kind":"Vec3List","value":[]}), p(3., 0., 0.));
    let r = preview(&empty, json!([pin("display", "display", "empty")]));
    assert_eq!(row(&r, "empty")["arrows"], json!([]));
    assert!(r.get("diagnostics").is_none());
}

#[test]
fn exact_preview_of_valid_large_graph_is_not_rejected_by_node_count() {
    let mut nodes = (0..4470)
        .map(|i| node(&format!("value_{i}"), "param.number", json!({})))
        .collect::<Vec<_>>();
    nodes.push(node("box", "solid.box", json!({"width":f(2.),"depth":f(3.),"height":f(4.)})));
    let g = graph(nodes, vec![]);
    let response = preview(&g, json!([pin("box","geometry","large-graph-body")]));
    assert_eq!(response["ok"], true, "{response}");
    assert_eq!(response["views"].as_array().unwrap().len(), 1);
    assert!(response.get("diagnostics").is_none());
}

#[test]
fn constructed_plane_preview_uses_actual_right_handed_world_axes_and_never_bakes() {
    let mut g=graph(vec![
        node("plane","plane.construct",json!({"origin":p(1.,2.,3.),"x_axis":p(1.,1.,0.),"y_axis":p(0.,1.,1.)})),
        node("rect","curve.rectangle_plane",json!({"width":f(2.),"depth":f(3.)}))
    ],vec![wire("plane","plane","rect","plane")]);
    let pins=json!([pin("plane","plane","preview-plane"),pin("rect","curve","preview-rect")]);
    let mut reg=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
    let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
    for (x, y, z, o) in [
        ([1./2_f64.sqrt(),1./2_f64.sqrt(),0.],[-1./6_f64.sqrt(),1./6_f64.sqrt(),2./6_f64.sqrt()],[1./3_f64.sqrt(),-1./3_f64.sqrt(),1./3_f64.sqrt()], [1.,2.,3.]),
        ([0.,1.,0.],[0.,0.,1.],[1.,0.,0.],[4.,5.,6.]),
    ] {
        let r=preview(&g,pins.clone());
        assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
        let d=row(&r,"preview-plane");assert_eq!(d["kind"],"blueprint_vectors");
        let arrows=d["arrows"].as_array().unwrap();assert_eq!(arrows.len(),3);
        for (arrow,want) in arrows.iter().zip([x,y,z]) {
            assert_eq!(arrow["base"],p(o[0],o[1],o[2])["value"]);
            for (axis,expected) in ["x","y","z"].into_iter().zip(want){assert!((arrow["vector"][axis].as_f64().unwrap()-expected).abs()<1e-12);}
        }
        // Rectangle downstream uses the same native frame.
        let rect=row(&r,"preview-rect");
        let corners=rect["positions"].as_array().unwrap();
        let edge=|a:usize,b:usize,i:usize|corners[b][i].as_f64().unwrap()-corners[a][i].as_f64().unwrap();
        for i in 0..3 {
            assert!((edge(0,1,i)-2.*x[i]).abs()<1e-12);
            assert!((edge(1,2,i)-3.*y[i]).abs()<1e-12);
        }
        assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
        g["nodes"][0]["params"]=json!({"origin":p(4.,5.,6.),"x_axis":p(0.,1.,0.),"y_axis":p(0.,0.,1.)});
    }
    let rejected=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":[pin("plane","plane","preview-plane")]}}));
    assert_eq!(rejected["ok"],false);
    assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
}

#[test]
fn native_tree_and_cross_reference_previews_keep_authored_point_order() {
    let pts:Vec<_>=(0..7).map(|i|json!({"x":i as f64,"y":2.,"z":3.})).collect();
    let aa=vec![json!({"x":10.,"y":0.,"z":0.}),json!({"x":20.,"y":0.,"z":0.})];
    let bb=vec![json!({"x":0.,"y":1.,"z":0.}),json!({"x":0.,"y":2.,"z":0.}),json!({"x":0.,"y":3.,"z":0.})];
    let branch=json!({"kind":"Vec3Tree","value":[{"path":[8,4,9],"items":[aa[0].clone(),aa[1].clone()]},{"path":[8,1,9],"items":[]},{"path":[8,7,9],"items":bb}]});
    let g=graph(vec![
        node("partition","tree.partition_points",json!({"points":{"kind":"Vec3List","value":pts},"size":{"kind":"Int","value":3}})),
        node("graft","tree.graft_points",json!({})),
        node("flatten","tree.flatten_points",json!({})),
        node("shift","tree.shift_points",json!({})),
        node("simplify","tree.simplify_points",json!({"points":branch})),
        node("prefix","tree.replace_point_path_prefix",json!({"from_prefix":{"kind":"String","value":"4"},"to_prefix":{"kind":"String","value":"6"}})),
        node("cross","list.cross_reference_points",json!({"a":{"kind":"Vec3List","value":aa},"b":{"kind":"Vec3List","value":bb}}))
    ],vec![wire("partition","points","graft","points"),wire("graft","points","flatten","points"),wire("partition","points","shift","points"),wire("simplify","points","prefix","points")]);
    let pins=json!([pin("partition","points","partition"),pin("graft","points","graft"),pin("flatten","points","flatten"),pin("shift","points","shift"),pin("simplify","points","simplify"),pin("prefix","points","prefix"),pin("cross","a","cross-a"),pin("cross","b","cross-b")]);
    let r=preview(&g,pins.clone());
    assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
    for id in ["partition","graft","flatten"] {assert_eq!(row(&r,id)["kind"],"blueprint_points");assert_eq!(row(&r,id)["points"],json!(pts));}
    assert_eq!(row(&r,"shift")["points"],json!([pts[1],pts[2],pts[0],pts[4],pts[5],pts[3],pts[6]]));
    for id in ["simplify","prefix"] {assert_eq!(row(&r,id)["points"],json!([aa[0],aa[1],bb[0],bb[1],bb[2]]));}
    assert_eq!(row(&r,"cross-a")["points"],json!([aa[0],aa[0],aa[0],aa[1],aa[1],aa[1]]));
    assert_eq!(row(&r,"cross-b")["points"],json!([bb[0],bb[1],bb[2],bb[0],bb[1],bb[2]]));
    let mut reg=KernelDocumentRegistryV2::default();assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
    let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
    let rejected=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins}}));
    assert_eq!(rejected["ok"],false);
    assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
}
