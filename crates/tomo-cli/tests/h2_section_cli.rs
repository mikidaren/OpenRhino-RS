use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    primitives,
    session::KernelSessionV2,
    sweep_extrude::{
        create_extrude_profile, create_heightfield_solid, PlanarProfile, ProfileSegment,
    },
    BodyId, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-section-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn read(&self, f: &str) -> String {
        fs::read_to_string(self.0.join(f)).unwrap()
    }
    fn write(&self, f: &str, s: &str) {
        fs::write(self.0.join(f), s).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn value(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn checkpoint(b: Vec<tomo_nurbs::brep::v2::BrepBodyV2>) -> String {
    let mut s = KernelSessionV2::new("section-test").unwrap();
    s.execute(KernelCommandV2::ImportBrepBatch {
        archives: b
            .iter()
            .map(|b| serde_json::to_string(b).unwrap())
            .collect(),
    })
    .unwrap();
    assert_eq!(s.revision(), 1);
    s.export_checkpoint_json().unwrap()
}
fn ring(p: &[[f64; 2]]) -> Vec<ProfileSegment> {
    p.iter()
        .zip(p.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}
fn wall(k: f64, id: String) -> tomo_nurbs::brep::v2::BrepBodyV2 {
    let p = Plane {
        origin: Vec3::new(0., 5.25, k),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let profile = PlanarProfile {
        frame: p,
        outer: ring(&[
            [0., 0.25],
            [1., 0.25],
            [1., 2.25],
            [2.5, 2.25],
            [2.5, 0.25],
            [8., 0.25],
            [8., 4.],
            [0., 4.],
        ]),
        holes: vec![ring(&[[4.5, 2.5], [4.5, 3.5], [6., 3.5], [6., 2.5]])],
    };
    create_extrude_profile(BodyId(id), &profile, Vec3::new(0., -0.25, 0.), 1e-9).unwrap()
}
fn groups(s: &str) -> Vec<(i32, String)> {
    let rows: Vec<_> = s.lines().collect();
    assert_eq!(rows.len() % 2, 0);
    rows.chunks_exact(2)
        .map(|r| (r[0].trim().parse().unwrap(), r[1].trim().into()))
        .collect()
}
fn records(s: &str) -> Vec<Vec<(i32, String)>> {
    let mut all = vec![];
    let mut row = vec![];
    for g in groups(s) {
        if g.0 == 0 && !row.is_empty() {
            all.push(std::mem::take(&mut row));
        }
        row.push(g);
    }
    if !row.is_empty() {
        all.push(row)
    }
    all
}
fn field(row: &[(i32, String)], tag: i32) -> Option<&str> {
    row.iter().find(|r| r.0 == tag).map(|r| r.1.as_str())
}
fn f(row: &[(i32, String)], tag: i32) -> f64 {
    field(row, tag).unwrap().parse().unwrap()
}
#[test]
fn multi_floor_real_door_window_and_layer_geometry() {
    let d = Scratch::new();
    let bodies = (0..3)
        .map(|i| wall(4. * i as f64, format!("wall{i}")))
        .collect();
    let source = checkpoint(bodies);
    d.write("model.json", &source);
    for i in 0..3 {
        let id = format!("wall{i}");
        let out = format!("wall{i}.dxf");
        let r = value(d.run(&[
            "section",
            "model.json",
            "--body-id",
            &id,
            "--expect-revision",
            "1",
            "--local-axis",
            "y",
            "--offset-m",
            "5.125",
            "--hatch-spacing-m",
            "0.5",
            "--hatch-phase-m",
            "0.125",
            "--out",
            &out,
        ]));
        assert_eq!(r["area_m2"], 25.5);
        assert_eq!(r["loops"].as_array().unwrap().len(), 2);
        assert!(r["loops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["nesting_depth"] == 1 && r["signed_area_m2"] == -1.5));
        let rows = records(&d.read(&out));
        let cut: Vec<_> = rows
            .iter()
            .filter(|r| field(r, 0) == Some("LINE") && field(r, 8) == Some("SECTION_CUT"))
            .collect();
        assert_eq!(cut.len(), 12);
        let hatch: Vec<_> = rows
            .iter()
            .filter(|r| field(r, 0) == Some("LINE") && field(r, 8) == Some("SECTION_HATCH"))
            .collect();
        assert!(!hatch.is_empty());
        for h in hatch {
            let (x, z) = (f(h, 10), f(h, 20) - 4. * i as f64);
            let q = f(h, 11);
            assert_eq!(f(h, 20), f(h, 21));
            assert!(x >= 0. && q <= 8. && x < q);
            if z < 2.25 {
                assert!(q <= 1. || x >= 2.5);
            }
            if z > 2.5 && z < 3.5 {
                assert!(q <= 4.5 || x >= 6.);
            }
        }
        for (name, weight) in [
            ("SECTION_CUT", "50"),
            ("SECTION_HATCH", "13"),
            ("SECTION_VISIBLE", "25"),
            ("SECTION_HIDDEN", "18"),
        ] {
            assert!(rows.iter().any(|r| field(r, 0) == Some("LAYER")
                && field(r, 2) == Some(name)
                && field(r, 370) == Some(weight)));
        }
    }
    assert_eq!(d.read("model.json"), source);
}
#[test]
fn true_circle_roof_and_atomic_rejection() {
    let d = Scratch::new();
    let c = primitives::create_cylinder(
        BodyId("cyl".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.,
        10.,
    )
    .unwrap();
    let knots = vec![0., 0., 0., 1., 1., 1.];
    let mut cp = vec![];
    for i in 0..3 {
        for j in 0..3 {
            cp.push(tomo_nurbs::ControlPoint::unweighted(Vec3::new(
                4. * i as f64,
                4. * j as f64,
                if i == 1 && j == 1 { 8. } else { 4. },
            )))
        }
    }
    let surface = tomo_nurbs::NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, cp).unwrap();
    let roof = create_heightfield_solid(BodyId("roof".into()), Plane::xy(), 8., 8., &surface, 1e-9)
        .unwrap();
    d.write("model.json", &checkpoint(vec![c, roof]));
    let r = value(d.run(&[
        "section",
        "model.json",
        "--body-id",
        "cyl",
        "--expect-revision",
        "1",
        "--local-axis",
        "z",
        "--offset-m",
        "4",
        "--out",
        "circle.dxf",
    ]));
    assert!((r["area_m2"].as_f64().unwrap() - 25. * std::f64::consts::PI).abs() < 1e-10);
    let rows = records(&d.read("circle.dxf"));
    assert_eq!(
        rows.iter()
            .filter(|r| field(r, 0) == Some("CIRCLE")
                && field(r, 8) == Some("SECTION_CUT")
                && f(r, 40) == 5.)
            .count(),
        1
    );
    let r = value(d.run(&[
        "section",
        "model.json",
        "--body-id",
        "roof",
        "--expect-revision",
        "1",
        "--local-axis",
        "y",
        "--offset-m",
        "4",
        "--out",
        "roof.dxf",
    ]));
    assert!((r["area_m2"].as_f64().unwrap() - 112. / 3.).abs() < 1e-10);
    let rows = records(&d.read("roof.dxf"));
    let spline = rows.iter().find(|r| field(r, 0) == Some("SPLINE")).unwrap();
    assert_eq!(field(spline, 71), Some("2"));
    assert_eq!(field(spline, 73), Some("3"));
    let poles = spline
        .iter()
        .filter(|p| p.0 == 20)
        .map(|p| p.1.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(poles, [4., 6., 4.]);
    let before = d.read("roof.dxf");
    assert!(!d
        .run(&[
            "section",
            "model.json",
            "--body-id",
            "roof",
            "--expect-revision",
            "1",
            "--local-axis",
            "y",
            "--offset-m",
            "4",
            "--out",
            "roof.dxf"
        ])
        .status
        .success());
    assert_eq!(d.read("roof.dxf"), before);
    assert!(!d
        .run(&[
            "section",
            "model.json",
            "--body-id",
            "cyl",
            "--expect-revision",
            "1",
            "--local-axis",
            "z",
            "--offset-m",
            "10",
            "--out",
            "bad.dxf"
        ])
        .status
        .success());
    assert!(!d.0.join("bad.dxf").exists());
}
#[test]
fn mcp_real_section_no_paths() {
    let d = Scratch::new();
    let b = primitives::create_box(
        BodyId("box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        2.,
        3.,
    )
    .unwrap();
    let source = checkpoint(vec![b]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["mcp", "--profile", "exact-section"])
        .current_dir(&d.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let frame = json!({"origin":{"x":0,"y":0,"z":1},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}});
    for v in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tomo3d_section","arguments":{"schema":"tomo.section-request/1","checkpoint":source,"body_id":"box","expected_revision":1,"local_frame":frame,"tolerance_m":1e-9,"hatch":{"spacing_m":0.5,"phase_m":0.25},"format":"svg"}}}),
    ] {
        writeln!(stdin, "{v}").unwrap();
    }
    drop(stdin);
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success());
    let rows = String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    let r = rows.last().unwrap();
    assert_eq!(r["result"]["isError"], false);
    let v = &r["result"]["structuredContent"];
    assert_eq!(v["section"]["area_m2"], 8.);
    assert_eq!(v["section"]["hatch"].as_array().unwrap().len(), 4);
    assert!(v["section"]["drawing"].as_str().unwrap().len() > 100);
}
#[test]
fn real_background_and_cross_hatch_layers() {
    let d = Scratch::new();
    let r = RigidPlacement::try_from(Plane::xy()).unwrap();
    let a = primitives::create_box(BodyId("cut".into()), r, 4., 2., 4.).unwrap();
    let b = primitives::create_box(BodyId("back".into()), r, 8., 1., 1.).unwrap();
    d.write("model.json", &checkpoint(vec![a, b]));
    let v = value(d.run(&[
        "section",
        "model.json",
        "--body-id",
        "cut",
        "--expect-revision",
        "1",
        "--local-axis",
        "z",
        "--offset-m",
        "2",
        "--hatch-spacing-m",
        "0.5",
        "--hatch-phase-m",
        "0.125",
        "--hatch-angle-deg",
        "90",
        "--cross-hatch",
        "--background",
        "--out",
        "combined.dxf",
    ]));
    assert_eq!(v["area_m2"], 8.);
    assert_eq!(
        v["background"]["synthetic_caps"].as_array().unwrap().len(),
        1
    );
    let rows = records(&d.read("combined.dxf"));
    for name in [
        "SECTION_VISIBLE",
        "SECTION_HIDDEN",
        "SECTION_CUT",
        "SECTION_HATCH",
    ] {
        assert!(rows
            .iter()
            .any(|r| field(r, 0) == Some("LINE") && field(r, 8) == Some(name)));
    }
    let hatch = rows
        .iter()
        .filter(|r| field(r, 0) == Some("LINE") && field(r, 8) == Some("SECTION_HATCH"))
        .collect::<Vec<_>>();
    assert!(hatch.iter().any(|r| f(r, 10) == f(r, 11)));
    assert!(hatch.iter().any(|r| f(r, 20) == f(r, 21)));
}
#[test]
fn rejects_positional_frame_and_unsafe_integer_before_output() {
    let d = Scratch::new();
    let b = primitives::create_box(
        BodyId("box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        2.,
        4.,
    )
    .unwrap();
    d.write("model.json", &checkpoint(vec![b]));
    for raw in [
        "[[0,0,2],[1,0,0],[0,1,0],[0,0,1]]",
        r#"{"origin":[0,0,2],"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}}"#,
        r#"{"origin":{"x":9007199254740993,"y":0,"z":2},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}}"#,
    ] {
        let o = d.run(&[
            "section",
            "model.json",
            "--body-id",
            "box",
            "--expect-revision",
            "1",
            "--local-frame",
            raw,
            "--out",
            "bad.json",
        ]);
        assert!(!o.status.success());
        assert!(!d.0.join("bad.json").exists());
    }
}
