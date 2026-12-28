//! Native control lattices are a passive session read, not tessellated grips.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc});
    q.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let raw = q.to_string();
    let output = run_session_command_v2(reg, &raw);
    if std::env::var_os("TOMO_CONTROL_WIRE").is_some() {
        println!("CONTROL_WIRE {}", json!([raw, output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn ok(reg: &mut KernelDocumentRegistryV2, doc: &str, q: Value) -> Value {
    let r = call(reg, doc, q);
    assert_eq!(r["ok"], true, "{r}");
    r
}
fn edit(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) {
    assert_eq!(
        ok(
            reg,
            doc,
            json!({"op":"execute","expectedRevision":rev,"command":command})
        )["revision"],
        rev + 1
    );
}
fn position(v: &Value) -> Vec3 {
    Vec3::new(
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    )
}
#[test]
fn passive_weighted_native_curve_and_placed_sheet_lattices() {
    let doc = "control-lattice-weighted";
    let mut reg = KernelDocumentRegistryV2::default();
    ok(&mut reg, doc, json!({"op":"open"}));
    let poles = [
        [0., 0., 0., 1.],
        [1., 4., 1., 2.],
        [3., -2., 0., 0.5],
        [4., 1., 2., 1.],
    ];
    edit(
        &mut reg, doc,
        0,
        json!({"type":"nurbs_curve","id":"curve","degree":3,"knots":[0.,0.,0.,0.,1.,1.,1.,1.],
        "controls":poles,"closed":false}),
    );
    let angle = 30_f64.to_radians();
    let (s, c) = angle.sin_cos();
    let (origin, x, y) = (
        Vec3::new(2., 3., 4.),
        Vec3::new(c, s, 0.),
        Vec3::new(-s, c, 0.),
    );
    let frame = json!({"origin":origin,"x_axis":x,"y_axis":y,"normal":Vec3::unit_z()});
    let points = [[0., 0.], [2., 0.], [2., 3.], [0., 3.]];
    let outer: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"kind":"line","start":p,"end":points[(i+1)%4]}))
        .collect();
    edit(
        &mut reg, doc,
        1,
        json!({"type":"planar_srf","id":"sheet","profile":{"frame":frame,"outer":outer,"holes":[]}}),
    );
    let before = ok(&mut reg, doc, json!({"op":"checkpoint","expectedRevision":2}));
    let reply = ok(
        &mut reg, doc,
        json!({"op":"query_control_lattice","expectedRevision":2,"entityIds":["curve","sheet"]}),
    );
    let rows = reply["result"]["lattices"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let a = rows.iter().find(|r| r["entityId"] == "curve").unwrap();
    assert_eq!(a["editable"], true);
    assert_eq!(a["source"], "stored_nurbs");
    assert_eq!(a["dimensions"], json!([4]));
    let p = &a["controls"][1];
    assert_eq!(position(&p["position"]), Vec3::new(1., 4., 1.));
    let u = p["greville"]["parameter"][0].as_f64().unwrap();
    assert!((u - 1. / 3.).abs() < 1e-12);
    let basis = [
        (1. - u).powi(3),
        3. * u * (1. - u).powi(2),
        3. * u * u * (1. - u),
        u.powi(3),
    ];
    let den: f64 = basis.iter().zip(poles).map(|(b, p)| b * p[3]).sum();
    let expect = basis.iter().zip(poles).fold(Vec3::zero(), |acc, (b, p)| {
        acc + Vec3::new(p[0], p[1], p[2]) * (b * p[3] / den)
    });
    assert!(position(&p["greville"]["position"]).distance(expect) < 1e-12);
    let b = rows.iter().find(|r| r["entityId"] == "sheet").unwrap();
    assert_eq!(b["source"], "analytic_derived");
    assert_eq!(b["editable"], true);
    assert_eq!(b["dimensions"], json!([2, 2]));
    assert!(b["faceId"].as_str().is_some());
    let corners = [
        origin,
        origin + x * 2.,
        origin + y * 3.,
        origin + x * 2. + y * 3.,
    ];
    for (i, p) in b["controls"].as_array().unwrap().iter().enumerate() {
        assert_eq!(p["uIndex"], i / 2);
        assert_eq!(p["vIndex"], i % 2);
        assert!(corners
            .iter()
            .any(|c| c.distance(position(&p["position"])) < 1e-12));
        assert!(position(&p["position"]).distance(position(&p["greville"]["position"])) < 1e-12);
    }
    assert_eq!(
        before,
        ok(&mut reg, doc, json!({"op":"checkpoint","expectedRevision":2}))
    );
    assert_eq!(
        call(
            &mut reg, doc,
            json!({"op":"query_control_lattice","expectedRevision":1,"entityIds":["curve"]})
        )["error"]["code"],
        "staleRevision"
    );
    ok(&mut reg, doc, json!({"op":"close","expectedRevision":2}));
}

#[test]
fn native_surface_net_is_row_major_and_greville_is_not_the_control_position() {
    let doc = "control-lattice-surface";
    let mut reg = KernelDocumentRegistryV2::default();
    ok(&mut reg, doc, json!({"op":"open"}));
    let controls: Vec<_> = (0..3)
        .flat_map(|i| {
            (0..4).map(move |j| {
                Vec3::new(
                    i as f64,
                    j as f64,
                    (i * j) as f64 * 0.1 + (i * i * j * j) as f64 * 0.2,
                )
            })
        })
        .collect();
    edit(
        &mut reg, doc,
        0,
        json!({"type":"extra_surface_op","output_prefix":"sheet","op":{"op":"srf_pt_grid","u_count":3,"v_count":4,"degree_u":2,"degree_v":3,"points":controls}}),
    );
    let out = ok(
        &mut reg, doc,
        json!({"op":"query_control_lattice","expectedRevision":1,"entityIds":["sheet_1"]}),
    );
    let lattice = &out["result"]["lattices"][0];
    assert_eq!(lattice["source"], "stored_nurbs");
    assert_eq!(lattice["dimensions"], json!([3, 4]));
    assert_eq!(lattice["degree"], json!([2, 3]));
    for (index, row) in lattice["controls"].as_array().unwrap().iter().enumerate() {
        assert_eq!(row["index"], index);
        assert_eq!(row["uIndex"], index / 4);
        assert_eq!(row["vIndex"], index % 4);
        assert!(position(&row["position"]).distance(controls[index]) < 1e-12);
    }
    let row = &lattice["controls"][5];
    let u = row["greville"]["parameter"][0].as_f64().unwrap();
    let v = row["greville"]["parameter"][1].as_f64().unwrap();
    assert!((u - 0.5).abs() < 1e-12 && (v - 1. / 3.).abs() < 1e-12);
    let ub = [(1. - u).powi(2), 2. * u * (1. - u), u * u];
    let vb = [
        (1. - v).powi(3),
        3. * v * (1. - v).powi(2),
        3. * v * v * (1. - v),
        v.powi(3),
    ];
    let mut expect = Vec3::zero();
    for i in 0..3 {
        for j in 0..4 {
            expect = expect + controls[i * 4 + j] * (ub[i] * vb[j]);
        }
    }
    assert!(position(&row["greville"]["position"]).distance(expect) < 1e-12);
    assert!(position(&row["position"]).distance(expect) > 0.01);
    ok(&mut reg, doc, json!({"op":"close","expectedRevision":1}));
}
