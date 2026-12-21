//! Public CLI entry points in fresh OS processes. All inputs are constructed
//! examples (a measured rectangular room, a survey triangle, and a two-entity
//! drawing), not purported vendor samples. No program source is inspected.
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
use tomo_cad::{CadEntity, CadUnits};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};

const PROJECT: &str = "房间 甲.json";
const LINEWORK: &str = include_str!("fixtures/k3_architecture/architectural-survey.dxf");
const TRIANGLE: &[u8] = include_bytes!("fixtures/k3_architecture/survey-triangle.obj");

struct Site(PathBuf);
impl Site {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("k3-建筑-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        c.current_dir(&self.0).args(args);
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    fn read(&self, f: &str) -> Vec<u8> {
        fs::read(self.0.join(f)).unwrap()
    }
    fn put(&self, f: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.0.join(f), bytes).unwrap()
    }
    fn project(&self) -> Value {
        let mut session = KernelSessionV2::new("k3-subprocess").unwrap();
        session
            .execute(KernelCommandV2::Box {
                id: BodyId("room".into()),
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                width: 4.,
                depth: 3.,
                height: 2.,
            })
            .unwrap();
        let checkpoint = session.export_checkpoint_json().unwrap();
        self.put(PROJECT, &checkpoint);
        json_bytes(checkpoint.as_bytes())
    }
    fn mcp(&self, requests: &[Value]) -> Vec<Value> {
        let mut proc = self
            .command(&["mcp", "--profile", "exact-architecture"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = proc.stdin.take().unwrap();
        // Write from a separate thread so a Windows pipe's smaller capacity
        // cannot deadlock a subsequent request on an unread drawing response.
        let mut wire = Vec::new();
        for r in [rpc(1, "initialize", json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"k3-e2e","version":"1"}})),
                   json!({"jsonrpc":"2.0","method":"notifications/initialized"})].iter().chain(requests) {
            writeln!(wire,"{r}").unwrap();
        }
        let writer = std::thread::spawn(move || input.write_all(&wire));
        let out = proc.wait_with_output().unwrap();
        writer.join().unwrap().unwrap();
        ok(&out);
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|s| json_bytes(s.as_bytes()))
            .collect()
    }
}
impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn ok(o: &Output) {
    assert!(
        o.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}
fn rejected(o: &Output) {
    assert!(
        o.status.code().is_some_and(|c| c != 0),
        "unexpected status {:?}: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(!String::from_utf8_lossy(&o.stderr).contains("panicked at"));
}
fn json_bytes(b: &[u8]) -> Value {
    serde_json::from_slice(b).unwrap()
}
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            assert!(e.file_type().unwrap().is_file());
            (
                e.file_name().into_string().unwrap(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}
fn rpc(id: u32, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn call(id: u32, name: &str, args: Value) -> Value {
    rpc(id, "tools/call", json!({"name":name,"arguments":args}))
}

#[test]
fn audited_dxf_roundtrip_preserves_coordinates_layers_and_cold_repeat_bytes() {
    let s = Site::new();
    s.put("轴网.dxf", LINEWORK);
    for out in ["一次.dxf", "二次.dxf"] {
        let r = s.run(&["convert", "轴网.dxf", out, "--report-json"]);
        ok(&r);
        let status = json_bytes(&r.stdout);
        assert_eq!(status["schema"], "tomo.convert-report/1");
        assert_eq!(status["ok"], true);
        assert_eq!(status["refusals"], json!([]));
        let payload = s.read(out);
        let cad = tomo_cad::inspect_dxf(std::str::from_utf8(&payload).unwrap()).unwrap();
        assert_eq!(cad.units, CadUnits::Meters);
        assert_eq!(cad.entities.len(), 2);
        assert!(cad.entities.iter().any(|e|matches!(e,CadEntity::Line{layer,start,end,..} if layer=="墙线" && *start==[1.,2.,0.] && *end==[5.,3.,0.])));
        assert!(cad.entities.iter().any(|e|matches!(e,CadEntity::Circle{layer,center,radius,..} if layer=="柱子" && *center==[6.,4.,0.] && *radius==0.5)));
    }
    assert_eq!(s.read("一次.dxf"), s.read("二次.dxf"));
    assert_eq!(s.read("轴网.dxf"), LINEWORK.as_bytes());
}

#[test]
fn mesh_cannot_be_promoted_to_step_and_atomic_conversion_has_one_winner() {
    let s = Site::new();
    s.put("测量.obj", TRIANGLE);
    let before = files(&s.0);
    let fail = s.run(&["convert", "测量.obj", "假实体.step", "--report-json"]);
    rejected(&fail);
    let receipt = json_bytes(&fail.stdout);
    assert_eq!(receipt["ok"], false);
    assert!(receipt["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["code"].as_str().is_some_and(|x| !x.is_empty())));
    assert_eq!(files(&s.0), before);
    let args = ["convert", "测量.obj", "抢占.obj", "--report-json"];
    let children = (0..2)
        .map(|_| {
            s.command(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect::<Vec<_>>();
    let results = children
        .into_iter()
        .map(|p| p.wait_with_output().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        results.iter().filter(|o| o.status.success()).count(),
        1,
        "{results:?}"
    );
    for o in results {
        assert_eq!(json_bytes(&o.stdout)["ok"], o.status.success());
    }
    let mesh = s.read("抢占.obj");
    let text = std::str::from_utf8(&mesh).unwrap();
    let mut verts = Vec::<Vec<f64>>::new();
    let mut faces = Vec::<Vec<usize>>::new();
    for line in text.lines() {
        let mut t = line.split_whitespace();
        match t.next() {
            Some("v") => verts.push(t.map(|x| x.parse().unwrap()).collect()),
            Some("f") => faces.push(
                t.map(|x| x.split('/').next().unwrap().parse().unwrap())
                    .collect(),
            ),
            _ => (),
        }
    }
    assert_eq!(faces.len(), 1);
    let face = &faces[0];
    assert_eq!(face.len(), 3);
    let mut seen = BTreeSet::new();
    for &i in face {
        assert!(i > 0 && i <= verts.len(), "invalid OBJ vertex reference");
        let v = &verts[i - 1];
        let point = if v == &[0., 0., 0.] {
            0
        } else if v == &[2., 0., 0.] {
            1
        } else if v == &[0., 3., 0.] {
            2
        } else {
            panic!("unexpected vertex {v:?}")
        };
        seen.insert(point);
    }
    assert_eq!(seen.len(), 3);
    assert_eq!(files(&s.0).len(), 2);
}

// Parse quoted CSV fields (including escaped quotes in the details JSON).
fn csv(input: &[u8]) -> Vec<Vec<String>> {
    let mut t = std::str::from_utf8(input).unwrap().chars().peekable();
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    while let Some(c) = t.next() {
        match c {
            '"' if quoted && t.peek() == Some(&'"') => {
                t.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted => assert_eq!(t.peek(), Some(&'\n')),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    assert!(!quoted);
    if !row.is_empty() || !field.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}
#[test]
fn boq_json_csv_and_layer_totals_match_analytic_room_in_fresh_processes() {
    let s = Site::new();
    s.project();
    let original = s.read(PROJECT);
    for (format, file1, file2) in [
        ("json", "工程量.json", "再次.json"),
        ("csv", "工程量.csv", "再次.csv"),
    ] {
        for file in [file1, file2] {
            ok(&s.run(&[
                "boq",
                PROJECT,
                "--require-complete",
                "--format",
                format,
                "--out",
                file,
            ]));
        }
        assert_eq!(s.read(file1), s.read(file2));
    }
    let report = json_bytes(&s.read("工程量.json"));
    assert_eq!(report["schema"], "tomo.boq/1");
    assert_eq!(report["complete"], true);
    assert_eq!(report["rows"].as_array().unwrap().len(), 1);
    let r = &report["rows"][0];
    assert_eq!(r["entity_id"], "room");
    for (n, expected) in [("net_volume_m3", 24.), ("surface_area_m2", 52.)] {
        assert_eq!(r[n]["value"].as_f64().unwrap(), expected);
        assert_eq!(
            report["layers"][0][n]["analytic_subtotal"]
                .as_f64()
                .unwrap(),
            expected
        );
    }
    let measured = &r["bottom_area_m2"];
    let lo = measured["lower"].as_f64().unwrap();
    let hi = measured["upper"].as_f64().unwrap();
    assert!(lo <= 12. && 12. <= hi && hi - lo < 1e-6, "{measured}");
    let all = csv(&s.read("工程量.csv"));
    let header = &all[0];
    let col = |name: &str| header.iter().position(|c| c == name).unwrap();
    assert!(all.iter().all(|r| r.len() == header.len()));
    for (n, expected) in [
        ("net_volume_m3", 24.),
        ("surface_area_m2", 52.),
        ("bottom_area_m2", 12.),
    ] {
        let row = all[1..]
            .iter()
            .find(|row| {
                row[col("record_kind")] == "entity"
                    && row[col("entity_id")] == "room"
                    && row[col("metric")] == n
            })
            .unwrap();
        if n == "bottom_area_m2" {
            assert_eq!(row[col("lower")].parse::<f64>().unwrap(), lo);
            assert_eq!(row[col("upper")].parse::<f64>().unwrap(), hi);
        } else {
            assert_eq!(row[col("value")].parse::<f64>().unwrap(), expected);
        }
    }
    let bytes = s.read("工程量.csv");
    rejected(&s.run(&["boq", PROJECT, "--format", "csv", "--out", "工程量.csv"]));
    assert_eq!(bytes, s.read("工程量.csv"));
    assert_eq!(original, s.read(PROJECT));
}

#[test]
fn sheet_manifest_points_to_real_metric_dxf_svg_and_rejects_partial_publication() {
    let s = Site::new();
    s.project();
    let run = |dir: &str, levels: &str| {
        s.run(&[
            "make2d-batch",
            PROJECT,
            "--levels-m",
            levels,
            "--section-y-m",
            "1",
            "--out-dir",
            dir,
            "--expect-revision",
            "1",
        ])
    };
    for dir in ["图纸 甲", "图纸 乙"] {
        ok(&run(dir, "0.5,1.5"));
    }
    let sheets = files(&s.0.join("图纸 甲"));
    assert_eq!(sheets, files(&s.0.join("图纸 乙")));
    let manifest = json_bytes(&sheets["index.json"]);
    assert_eq!(manifest["schema"], "tomo.sheet-batch/1");
    let mut kinds = BTreeMap::new();
    let mut elevations = Vec::new();
    let mut linked = BTreeSet::from(["index.json"]);
    for sh in manifest["sheets"].as_array().unwrap() {
        let kind = sh["kind"].as_str().unwrap();
        *kinds.entry(kind).or_insert(0) += 1;
        if kind == "plan" {
            elevations.push(sh["level_m"].as_f64().unwrap());
        }
        assert_eq!(sh["status"], "drawn");
        let dxf = sh["dxf"].as_str().unwrap();
        let svg = sh["svg"].as_str().unwrap();
        assert!(linked.insert(dxf) && linked.insert(svg));
        let doc = tomo_cad::inspect_dxf(std::str::from_utf8(&sheets[dxf]).unwrap()).unwrap();
        let lines = doc
            .entities
            .iter()
            .filter_map(|e| {
                if let CadEntity::Line { start, end, .. } = e {
                    Some((*start, *end))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert!(lines.len() >= 4, "{dxf}: {}", lines.len());
        let mut segments = Vec::new();
        let svg_text = std::str::from_utf8(&sheets[svg]).unwrap();
        assert!(
            svg_text.contains("http://www.w3.org/2000/svg")
                && svg_text.trim_end().ends_with("</svg>")
        );
        for tag in svg_text.split("<line ").skip(1) {
            let attr = |name: &str| {
                tag.split_once("/>")
                    .unwrap()
                    .0
                    .split_once(&format!("{name}=\""))
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            segments.push(([attr("x1"), attr("y1")], [attr("x2"), attr("y2")]));
        }
        assert!(segments.len() >= 4, "{svg}");
        if kind == "plan" {
            let perimeter: f64 = lines
                .iter()
                .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
                .sum();
            let svg_perimeter: f64 = segments
                .iter()
                .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
                .sum();
            assert!(
                (perimeter - 14.).abs() < 1e-6 && (svg_perimeter - 14.).abs() < 1e-6,
                "DXF={perimeter}, SVG={svg_perimeter}"
            );
        }
    }
    assert_eq!(elevations, [0.5, 1.5]);
    assert_eq!(
        kinds,
        BTreeMap::from([("plan", 2), ("elevation", 1), ("section", 1)])
    );
    assert_eq!(linked, sheets.keys().map(String::as_str).collect());
    rejected(&run("不发布", "1.5,0.5"));
    assert!(!s.0.join("不发布").exists());
    rejected(&run("图纸 甲", "0.5,1.5"));
    assert_eq!(sheets, files(&s.0.join("图纸 甲")));
}

#[test]
fn stdio_mcp_matches_cli_boq_and_rejects_paths_bad_arguments_and_uncertified_mesh() {
    let s = Site::new();
    let checkpoint = s.project();
    let before = files(&s.0);
    let cli = s.run(&["boq", PROJECT, "--require-complete"]);
    ok(&cli);
    let reqs = vec![
        rpc(2, "tools/list", json!({})),
        call(
            3,
            "tomo3d_boq",
            json!({"checkpoint":checkpoint,"expected_revision":1,"require_complete":true}),
        ),
        call(
            4,
            "tomo3d_boq",
            json!({"checkpoint":PROJECT,"expected_revision":1}),
        ),
        call(
            5,
            "tomo3d_sheet_batch",
            json!({"checkpoint":checkpoint,"expected_revision":1,"levels_m":[0.5],"section_y_m":1,"out_dir":"no-write"}),
        ),
        call(
            6,
            "tomo3d_audited_convert",
            json!({"from":"obj","to":"step","bytes":TRIANGLE}),
        ),
        call(
            7,
            "tomo3d_audited_convert",
            json!({"from":"obj","to":"obj","bytes":[256]}),
        ),
        call(
            8,
            "tomo3d_boq",
            json!({"checkpoint":checkpoint,"expected_revision":1,"require_complete":true}),
        ),
    ];
    let replies = s.mcp(&reqs);
    assert_eq!(replies.len(), 8);
    for (i, item) in replies.iter().enumerate() {
        assert_eq!(item["id"], (i + 1) as u64);
    }
    let tools = replies[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    for required in [
        "tomo3d_document_lint",
        "tomo3d_boq",
        "tomo3d_sheet_batch",
        "tomo3d_audited_convert",
    ] {
        assert!(tools.contains(required));
    }
    let result = &replies[2]["result"];
    assert_eq!(result["isError"], false);
    let sc = &result["structuredContent"];
    assert_eq!(sc["schema"], "tomo.architecture-tool/1");
    assert_eq!(sc["status"], "ok");
    assert_eq!(sc["data"], json_bytes(&cli.stdout));
    for i in [3, 4, 6] {
        assert_eq!(replies[i]["error"]["code"], -32602, "{}", replies[i]);
    }
    let refusal = &replies[5]["result"];
    assert_eq!(refusal["isError"], true);
    assert!(refusal["structuredContent"]["error"]["code"]
        .as_str()
        .is_some_and(|x| !x.is_empty()));
    assert_eq!(result, &replies[7]["result"]);
    assert_eq!(before, files(&s.0));
}

#[test]
fn native_step_to_obj_has_a_real_box_skin_but_no_claim_of_exact_solid_output() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        primitives::create_box,
        step_io::{write_step, StepSchema},
    };
    let s = Site::new();
    let body = create_box(
        BodyId("room".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap();
    let step = write_step(&body, StepSchema::Ap242).unwrap();
    s.put("实体.step", &step);
    let o = s.run(&["convert", "实体.step", "展示.obj", "--report-json"]);
    ok(&o);
    let report = json_bytes(&o.stdout);
    assert_eq!(report["imported"]["bodies"], 1);
    assert_eq!(report["representation"]["kind"], "derived_display_mesh");
    assert!(report["omissions"].as_array().unwrap().iter().any(
        |v| v["code"] == "display_only" && v["detail"].as_str().is_some_and(|x| !x.is_empty())
    ));
    let mesh = s.read("展示.obj");
    assert_eq!(report["output_bytes"].as_u64().unwrap(), mesh.len() as u64);
    let mut verts = Vec::new();
    let mut tris = 0;
    let mut total_area = 0.;
    for line in std::str::from_utf8(&mesh).unwrap().lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("v") => {
                let nums = fields
                    .map(|x| x.parse::<f64>().unwrap())
                    .collect::<Vec<_>>();
                let [x, y, z] = nums[..] else {
                    panic!("expected three OBJ coordinates");
                };
                assert!(
                    (0.0..=4.).contains(&x) && (0.0..=3.).contains(&y) && (0.0..=2.).contains(&z)
                );
                verts.push(Vec3::new(x, y, z));
            }
            Some("f") => {
                let refs = fields
                    .map(|s| s.split('/').next().unwrap().parse::<usize>().unwrap())
                    .collect::<Vec<_>>();
                let [ia, ib, ic] = refs[..] else {
                    panic!("expected OBJ triangles");
                };
                let (a, b, c) = (verts[ia - 1], verts[ib - 1], verts[ic - 1]);
                let cross = (b - a).cross(c - a);
                let area2 = cross.dot(cross).sqrt();
                assert!(area2 > 0.);
                total_area += 0.5 * area2;
                tris += 1;
            }
            _ => (),
        }
    }
    assert!(tris >= 12);
    assert_eq!(report["representation"]["triangles"], tris);
    assert!(
        (total_area - 52.).abs() < 1e-7,
        "exported area {total_area}"
    );
    assert_eq!(s.read("实体.step"), step.as_bytes());
}

#[test]
fn boq_standalone_survey_line_measures_five_metres_not_a_body() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    let s = Site::new();
    let mut ks = KernelSessionV2::new("k3-survey").unwrap();
    ks.execute(KernelCommandV2::Line {
        id: EntityIdV2("survey".into()),
        start: Vec3::new(2., 1., 7.),
        end: Vec3::new(5., 5., 7.),
    })
    .unwrap();
    s.put(PROJECT, ks.export_checkpoint_json().unwrap());
    let o = s.run(&["boq", PROJECT, "--require-complete"]);
    ok(&o);
    let report = json_bytes(&o.stdout);
    let row = &report["rows"][0];
    assert_eq!(row["entity_id"], "survey");
    let length = &row["curve_length_m"];
    if let Some(v) = length["value"].as_f64() {
        assert!((v - 5.).abs() < 1e-9);
    } else {
        let lo = length["lower"].as_f64().unwrap();
        let hi = length["upper"].as_f64().unwrap();
        assert!(lo <= 5. && 5. <= hi && hi - lo < 1e-7, "{length}");
    }
    assert!(row["net_volume_m3"]["value"].is_null());
    assert!(row["surface_area_m2"]["value"].is_null());
}
