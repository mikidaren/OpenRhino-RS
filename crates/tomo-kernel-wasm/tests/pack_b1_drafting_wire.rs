//! Read-only engineering drawing through the same native JSON host used by Tauri.
//! To repeat the physical Web test see apps/desktop/proofs/pack-b1-drafting.py.
#[path = "../../../apps/desktop/src-tauri/src/kernel_session_v2_host.rs"]
mod native;
use native::NativeKernelSessionV2;
use serde_json::{json, Value};
use std::{io::Write, time::Instant};

struct Witness {
    host: NativeKernelSessionV2,
    rev: u64,
    doc: &'static str,
    trace: Option<std::fs::File>,
}
impl Witness {
    fn new() -> Self {
        let trace =
            std::env::var_os("TOMO_PACK_B1_TRACE").map(|p| std::fs::File::create(p).unwrap());
        Self {
            host: Default::default(),
            rev: 0,
            doc: "b1-building",
            trace,
        }
    }
    fn rpc(&mut self, label: &str, op: &str, fields: Value) -> Value {
        let mut input = json!({"protocolVersion":2,"documentId":self.doc,"op":op});
        if op != "open" {
            input["expectedRevision"] = json!(self.rev);
        }
        input
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let input = input.to_string();
        let started = Instant::now();
        let raw = self.host.dispatch(&input).unwrap();
        let elapsed_ms = started.elapsed().as_secs_f64() * 1e3;
        if let Some(f) = self.trace.as_mut() {
            writeln!(
                f,
                "{}",
                json!({"label":label,"request":input,"reply":raw,"nativeMs":elapsed_ms})
            )
            .unwrap();
        }
        let r: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(r["ok"], true, "{label} {}", r["error"]);
        if op == "execute" {
            self.rev += 1;
        }
        assert_eq!(
            r["revision"], self.rev,
            "a drawing/inspection must not mutate the model: {label}"
        );
        r["result"].clone()
    }
    fn exec(&mut self, cmd: Value) {
        self.rpc("create fixture", "execute", json!({"command":cmd}));
    }
    fn draw(&mut self, label: &str, view: &str, output: &str, unit: &str, options: Value) -> Value {
        let mut q = json!({"format":"make2d","view":view,"output":output,"unit":unit,"scaleDenominator":100.0,
            "includeHidden":true});
        q.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        self.rpc(label, "export_exact", json!({"export":q}))
    }
}
fn p(a: [f64; 3]) -> Value {
    json!({"x":a[0],"y":a[1],"z":a[2]})
}
fn stock(id: &str, at: [f64; 3], size: [f64; 3]) -> Value {
    json!({"type":"box","id":id,"placement":{"origin":p(at),"x_axis":p([1.,0.,0.]),
        "y_axis":p([0.,1.,0.]),"normal":p([0.,0.,1.])},"width":size[0],"depth":size[1],"height":size[2]})
}
fn src(curve: &str, a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type":"line","id":curve,"start":p(a),"end":p(b)})
}
fn cut() -> Value {
    json!({"section":{"origin":[0,0,1.5],"normal":[0,0,1]}})
}
fn strokes(r: &Value) -> impl Iterator<Item = &Value> {
    r["views"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| v["strokes"].as_array().unwrap().iter())
}
#[test]
fn mixed_building_four_views_units_and_parity() {
    let mut w = Witness::new();
    w.rpc("open", "open", json!({}));
    w.exec(stock("wall", [0.15, 0.23, 0.], [10., 1., 3.]));
    w.exec(stock("window-a", [2.15, -0.27, 1.], [1., 2., 1.]));
    w.exec(stock("window-b", [6.15, -0.27, 1.], [1.5, 2., 1.]));
    w.exec(json!({"type":"boolean_sets","operation":"difference","targets":["wall"],"tools":["window-a","window-b"]}));
    let wall = w.rpc(
        "genuine window wall",
        "inspect_mass_properties",
        json!({"entityId":"wall"}),
    );
    assert!((wall["volumeM3"].as_f64().unwrap() - 27.5).abs() < 1e-9);
    w.exec(stock("lower-slab", [-0.5, 1.4, 0.], [12., 9., 0.3]));
    w.exec(stock("offset-upper-slab", [1., 1.6, 3.], [12., 9., 0.3]));
    w.exec(src("slope-datum", [-11., -8., 0.25], [-8., -4., 1.25]));
    // A rear handrail crosses the window apertures, making it possible to
    // distinguish a true hole from an overdrawn outline in the Front result.
    w.exec(src("rear-rail", [-1., 1.35, 1.5], [11., 1.35, 1.5]));
    let before = w.rpc("UI checkpoint", "checkpoint", json!({}));
    let front = w.draw("front through two windows", "front", "drawing", "m", json!({}));
    let mut rail: [f64; 2] = [0., 0.];
    for s in strokes(&front).filter(|s| s["source"] == "rear-rail") {
        let points = s["points"].as_array().unwrap();
        let i = match s["layer"].as_str() {
            Some("visible") => 0,
            Some("hidden") => 1,
            _ => continue,
        };
        for ab in points.windows(2) {
            let d = |axis: usize| ab[1][axis].as_f64().unwrap() - ab[0][axis].as_f64().unwrap();
            rail[i] += d(0).hypot(d(1));
        }
    }
    // Rail is 12m: 2m outside the wall + 2.5m visible through real openings.
    assert!(
        (rail[0] - 4.5).abs() < 1e-7 && (rail[1] - 7.5).abs() < 1e-7,
        "wrong front aperture visibility: {rail:?}"
    );
    for view in [
        "4view",
        "top",
        "front",
        "right",
        "isometric",
        "perspective",
        "current",
    ] {
        let mut opts = cut();
        if view == "current" {
            opts["camera"] = json!({"eye":[15,-20,12],"target":[3,2,1],"up":[0,0,1],"projection":"perspective","fovYDegrees":47,"near":0.01,"far":1000});
        }
        let r = w.draw(&format!("{view} geometry"), view, "drawing", "m", opts);
        assert_eq!(
            r["views"].as_array().unwrap().len(),
            if view == "4view" { 4 } else { 1 },
            "{view}"
        );
        assert!(
            strokes(&r).any(|s| s["source"] == "slope-datum"),
            "missing curve: {view}"
        );
        assert!(strokes(&r).any(|s| s["layer"] == "visible"), "{view}");
        if view == "4view" {
            assert!(strokes(&r).any(|s| s["layer"] == "hidden"));
            assert!(strokes(&r).any(|s| s["layer"] == "section"));
        }
    }
    for fmt in ["svg", "dxf"] {
        w.draw(&format!("building.{fmt}"), "4view", fmt, "mm", cut());
        for u in ["mm", "cm", "m", "ft", "in"] {
            w.draw(
                &format!("datum-{u}.{fmt}"),
                "top",
                fmt,
                u,
                json!({"scope":{"ids":["slope-datum"]}}),
            );
        }
    }
    assert_eq!(
        w.rpc("read-only invariant", "checkpoint", json!({}))["archive"],
        before["archive"]
    );
    // Synthetic public fixture: a 4x4 column grid on three floors, two
    // stepped slabs and a pierced ground-floor wall. 51 bodies + 2 curves.
    for level in 0..3 {
        for row in 0..4 {
            for bay in 0..4 {
                let id = format!("L{level}-row{row}-bay{bay}");
                w.exec(stock(
                    &id,
                    [
                        bay as f64 * 2.5 + level as f64 * 0.4,
                        row as f64 * 2.5 + 1.7,
                        level as f64 * 3.,
                    ],
                    [0.28, 0.28, 3.],
                ));
            }
        }
    }
    let drawing = w.draw("51 bodies + 2 curves", "4view", "drawing", "m", json!({}));
    let sources = strokes(&drawing)
        .filter_map(|s| s["source"].as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for id in [
        "wall",
        "lower-slab",
        "offset-upper-slab",
        "slope-datum",
        "rear-rail",
    ] {
        assert!(sources.contains(id), "missing {id}");
    }
    assert_eq!(sources.iter().filter(|s| s.starts_with('L')).count(), 48);
    if w.trace.is_some() {
        w.rpc("UI medium checkpoint", "checkpoint", json!({}));
    }
    optical_witness(&mut w);
    linked_fixture(&mut w);
}

// A perspective drawing has true paper/model scale only on its target plane.
// Two equal, unoccluded 4m steel lines at depths 10 and 5 must measure 4 and 8.
fn optical_witness(w: &mut Witness) {
    w.exec(src("back-depth-probe", [28., 27., 0.], [32., 27., 0.]));
    w.exec(src("front-depth-probe", [28., 29., 5.], [32., 29., 5.]));
    let r=w.draw("two depths optical scale","current","drawing","m",json!({
       "scope":{"ids":["back-depth-probe","front-depth-probe"]},
       "camera":{"eye":[30,30,10],"target":[30,30,0],"up":[0,1,0],"projection":"perspective","fovYDegrees":64}}));
    for (id, expected) in [("back-depth-probe", 4.), ("front-depth-probe", 8.)] {
        let actual: f64 = strokes(&r)
            .filter(|s| s["source"] == id && s["layer"] == "visible")
            .flat_map(|s| s["points"].as_array().unwrap().windows(2))
            .map(|pair| {
                (pair[1][0].as_f64().unwrap() - pair[0][0].as_f64().unwrap())
                    .hypot(pair[1][1].as_f64().unwrap() - pair[0][1].as_f64().unwrap())
            })
            .sum();
        assert!(
            (actual - expected).abs() < 1e-8,
            "{id}: {actual} != {expected}"
        );
    }
    let pose = |x: f64| json!({"origin":p([x,23.,1.]),"x_axis":p([1.,0.,0.]),"y_axis":p([0.,1.,0.]),"normal":p([0.,0.,1.])});
    w.exec(json!({"type":"cylinder","id":"round-column","placement":pose(30.),"radius":1.,"height":3.}));
    w.exec(json!({"type":"sphere","id":"dome","placement":pose(35.),"radius":1.5}));
    let r = w.draw(
        "round silhouettes",
        "front",
        "drawing",
        "m",
        json!({"scope":{"ids":["round-column","dome"]}}),
    );
    let mut sides = vec![];
    let mut angles = [false; 12];
    for s in strokes(&r).filter(|s| s["layer"] == "visible") {
        let pts = s["points"].as_array().unwrap();
        let xy = |q: &Value| [q[0].as_f64().unwrap(), q[1].as_f64().unwrap()];
        if s["source"] == "round-column" {
            let [a, b] = [xy(&pts[0]), xy(pts.last().unwrap())];
            if (a[0] - b[0]).abs() < 1e-7 && ((a[1] - b[1]).abs() - 3.).abs() < 1e-7 {
                sides.push(a[0]);
            }
        } else if s["source"] == "dome" {
            for q in pts {
                let [x, z] = xy(q);
                let (dx, dz) = (x - 35., z - 1.);
                if (dx.hypot(dz) - 1.5).abs() < 1e-6 {
                    let a = dz.atan2(dx).rem_euclid(std::f64::consts::TAU);
                    angles[((a * 12. / std::f64::consts::TAU).floor() as usize) % 12] = true;
                }
            }
        }
    }
    for x in [29., 31.] {
        assert!(
            sides.iter().any(|s| (s - x).abs() < 1e-7),
            "missing tangent generator at {x} ({sides:?})"
        );
    }
    assert!(
        angles.iter().all(|a| *a),
        "projecting a seam is not a spherical outline: {angles:?}"
    );
}

fn linked_fixture(w: &mut Witness) {
    w.doc = "b1-linked";
    w.rev = 0;
    w.rpc("open graph", "open", json!({}));
    let id = |n: u32| format!("00000000-0000-0000-0000-{n:012x}");
    let edit =
        |kind: &str, edit: Value| json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}});
    w.exec(edit("initialize",json!({"id":id(1),"name":"Building","parent":null,"material":null,
       "color":[64,128,190,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})));
    for (i, cmd) in [
        (2, stock("module-column", [-2., 0., 0.], [1., 1., 2.])),
        (3, src("module-level", [-2., 0., 1.], [-1., 1., 1.])),
        (4, stock("loose-wall", [3., 0., 0.], [1., 1., 2.])),
        (5, src("loose-line", [3., -1., 0.], [4., -1., 1.])),
    ] {
        w.exec(edit(
            "create_on_layer",
            json!({"object_id":id(i),"layer":id(1),"geometry":cmd}),
        ));
    }
    let instance = |n: u32, dx: f64| {
        let m = [
            [1., 0., 0., dx],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        json!({"id":id(n),"name":format!("Bay {n}"),"owner":{"kind":"model"},"mode":"normal",
            "definition":id(6),"layer":id(1),"material":null,"material_source":"layer","native_transform":m,"metre_transform":m})
    };
    w.exec(edit("block",json!({"operation":"define_with_initial_instance","definition":{"id":id(6),
        "name":"Linked bay","description":"","url":"","url_tag":"","units":0,"metres_per_unit":1.,"custom_unit_name":"",
        "members":[id(2),id(3)]},"model_objects":[id(2),id(3)],"instance":instance(7,0.)})));
    w.exec(edit(
        "block",
        json!({"operation":"insert","instance":instance(8,18.)}),
    ));
    w.exec(edit("group",json!({"op":"group","id":id(9),"name":"Loose ground-floor members","members":[id(4),id(5)]})));
    w.rpc("UI linked checkpoint", "checkpoint", json!({}));
    let r = w.draw(
        "mixed linked group + one occurrence",
        "top",
        "drawing",
        "m",
        json!({"scope":{"ids":[id(9),id(7)]}}),
    );
    assert_eq!(r["summary"], json!({"bodies":2,"curves":2,"skipped":0}));
    let sources = strokes(&r)
        .map(|s| s["source"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    for expected in [
        "loose-line".into(),
        "loose-wall".into(),
        format!("{}/{}", id(7), id(2)),
        format!("{}/{}", id(7), id(3)),
    ] {
        assert!(sources.contains(expected.as_str()), "{sources:?}");
    }
    assert!(!sources.iter().any(|s| s.contains(&id(8))));
}
