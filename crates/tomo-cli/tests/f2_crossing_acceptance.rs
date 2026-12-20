//! F2 end-to-end admission gates. Tests intentionally fail until the actual
//! exact kernel/CLI feature is implemented. No production fixture special case.
//! Optional TOMO_F2_FIXTURE_OUT=<new-dir> captures real command, checkpoint,
//! takeoff, STEP and Make2D artifacts for an independent FreeCAD/file reader.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        boolean::ops::BooleanOpV2,
        command::{KernelCommandV2, KernelEntityV2, KernelOutputV2},
        measure::volume_centroid,
        primitives::{create_box, create_cylinder, create_sphere},
        session::KernelSessionV2,
        step_io::{read_step, write_step, StepSchema},
        sweep_extrude::{
            create_heightfield_solid, create_planar_srf, PlanarProfile, ProfileSegment,
        },
        validate::validate,
        BodyId, BrepBodyV2, RigidPlacement, ShellKind, Surface3D, TopologyEvolution, TopologyId,
        TopologyRef,
    },
    ControlPoint, NurbsSurface,
};

const T: f64 = 1e-9;
const ROOF_V: f64 = 704. / 9.;
const I_PRISM: f64 = 409. / 18.;

struct Work(PathBuf);
impl Work {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tomo-f2-{label}-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn good(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "CLI {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.0.join(name))
            .unwrap();
        f.write_all(bytes.as_ref()).unwrap();
    }
    fn publish(&self, label: &str) {
        if let Some(root) = std::env::var_os("TOMO_F2_FIXTURE_OUT") {
            let root = PathBuf::from(root);
            fs::create_dir_all(&root).unwrap();
            let target = root.join(label);
            fs::create_dir(&target).unwrap();
            for entry in fs::read_dir(&self.0).unwrap() {
                let entry = entry.unwrap();
                assert!(entry.file_type().unwrap().is_file());
                fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
            }
        }
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn bp(id: &str) -> BodyId {
    BodyId(id.into())
}
fn plane(x: f64, y: f64, z: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    }
}
fn placement(x: f64, y: f64, z: f64) -> RigidPlacement {
    RigidPlacement::try_from(plane(x, y, z)).unwrap()
}
fn roof() -> BrepBodyV2 {
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        2. * j as f64,
                        if i == 1 && j == 1 { 6. } else { 2. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    create_heightfield_solid(bp("roof"), Plane::xy(), 8., 4., &s, T).unwrap()
}
fn prism(bottom: f64, height: f64) -> BrepBodyV2 {
    create_box(bp("prism"), placement(2., 1., bottom), 4., 2., height).unwrap()
}
fn cylinder(bottom: f64, height: f64) -> BrepBodyV2 {
    create_cylinder(bp("column"), placement(4., 2., bottom), 1., height).unwrap()
}
fn bodies(s: &KernelSessionV2) -> Vec<BrepBodyV2> {
    s.entities()
        .map(|(_, e)| match e {
            KernelEntityV2::Body { body } => body.clone(),
            _ => panic!("expected exact solids"),
        })
        .collect()
}
fn keys(b: &BrepBodyV2) -> BTreeSet<(String, String, String)> {
    let mut r = BTreeSet::new();
    let id = b.id.0.clone();
    r.insert((id.clone(), "body".into(), id.clone()));
    macro_rules! rows {
        ($rows:expr,$kind:literal) => {
            for e in &$rows {
                assert!(r.insert((id.clone(), $kind.into(), e.id.0.clone())));
            }
        };
    }
    rows!(b.shells, "shell");
    rows!(b.faces, "face");
    rows!(b.loops, "loop");
    rows!(b.coedges, "coedge");
    rows!(b.edges, "edge");
    rows!(b.vertices, "vertex");
    r
}
type Key = (String, String, String);
fn key(r: &TopologyRef) -> Key {
    let (kind, id) = match &r.entity {
        TopologyId::Body(x) => ("body", &x.0),
        TopologyId::Shell(x) => ("shell", &x.0),
        TopologyId::Face(x) => ("face", &x.0),
        TopologyId::Loop(x) => ("loop", &x.0),
        TopologyId::Coedge(x) => ("coedge", &x.0),
        TopologyId::Edge(x) => ("edge", &x.0),
        TopologyId::Vertex(x) => ("vertex", &x.0),
    };
    (r.body.0.clone(), kind.into(), id.clone())
}
fn lineage(e: &TopologyEvolution, before: &[BrepBodyV2], after: &[BrepBodyV2]) {
    let original: BTreeSet<_> = before.iter().flat_map(keys).collect();
    let output: BTreeSet<_> = after.iter().flat_map(keys).collect();
    let mut seen_before = BTreeSet::new();
    let mut seen_after = BTreeSet::new();
    let mut surviving_support_owners = BTreeSet::new();
    let mut row = |source: &[TopologyRef], target: &[TopologyRef]| {
        for s in source {
            let k = key(s);
            assert!(
                original.contains(&k) && seen_before.insert(k),
                "stale/duplicate source {s:?}"
            );
        }
        for t in target {
            let k = key(t);
            assert!(
                output.contains(&k) && seen_after.insert(k),
                "stale/duplicate result {t:?}"
            );
        }
        if !source.is_empty() && !target.is_empty() {
            for s in source {
                for t in target {
                    assert_eq!(key(s).1, key(t).1);
                }
            }
            if matches!(target[0].entity, TopologyId::Face(_)) {
                surviving_support_owners.extend(source.iter().map(|s| s.body.0.clone()));
            }
        } else if source.is_empty() {
            assert!(
                target
                    .iter()
                    .all(|t| !matches!(t.entity, TopologyId::Face(_))),
                "boundary support face lacks source ancestry: {target:?}"
            );
        }
    };
    for p in &e.preserved {
        row(std::slice::from_ref(&p.from), std::slice::from_ref(&p.to));
    }
    for p in &e.split {
        assert!(p.into.len() >= 2);
        row(std::slice::from_ref(&p.from), &p.into);
    }
    for p in &e.merged {
        assert!(p.from.len() >= 2);
        row(&p.from, std::slice::from_ref(&p.into));
    }
    for p in &e.created {
        row(&[], std::slice::from_ref(p));
    }
    for p in &e.deleted {
        row(std::slice::from_ref(p), &[]);
    }
    assert_eq!(seen_before, original);
    assert_eq!(seen_after, output);
    assert_eq!(
        surviving_support_owners,
        before.iter().map(|b| b.id.0.clone()).collect(),
        "result support must retain lineage from both crossing operands"
    );
}
fn topology(b: &BrepBodyV2, chi: i64) {
    validate(b, T).unwrap();
    assert!(matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer));
    assert!(b
        .coedges
        .iter()
        .all(|c| c
            .twin
            .as_ref()
            .is_some_and(|t| b.coedges.iter().any(|d| &d.id == t
                && d.twin.as_ref() == Some(&c.id)
                && d.edge == c.edge
                && d.orientation != c.orientation))));
    let n = b.vertices.len() as i64 - b.edges.len() as i64
        + b.faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as i64)
            .sum::<i64>();
    assert_eq!(n, chi, "Euler with inner loops");
    assert!(!b.faces.is_empty());
}
fn volume(b: &BrepBodyV2, expected: f64) {
    let m = volume_centroid(b, T).unwrap();
    assert!(
        (m.volume - expected).abs() <= 1e-9,
        "actual {} != expected {expected}",
        m.volume
    );
}
fn exact_result(label: &str, tool: BrepBodyV2, op: BooleanOpV2, expected: f64, chi: i64) {
    exact_result_ordered(label, tool, op, expected, chi, false)
}
fn exact_result_ordered(
    label: &str,
    tool: BrepBodyV2,
    op: BooleanOpV2,
    expected: f64,
    chi: i64,
    reverse: bool,
) {
    let w = Work::new(label);
    let r = roof();
    volume(&r, ROOF_V);
    let before = vec![r.clone(), tool.clone()];
    let mut s = KernelSessionV2::new("f2-crossing-source").unwrap();
    s.import_bodies_atomic_at(0, before.clone()).unwrap();
    let before_text = s.export_checkpoint_json().unwrap();
    let (left, right) = if reverse {
        (tool.id.clone(), r.id.clone())
    } else {
        (r.id.clone(), tool.id.clone())
    };
    let expected_id = left.clone();
    let cmd = KernelCommandV2::Boolean {
        operation: op,
        left,
        right,
    };
    w.put("source.checkpoint.json", before_text.as_bytes());
    w.put("boolean.commands.json",serde_json::to_vec_pretty(&json!({
        "schema":"tomo.cli.kernel-batch/1","expected_revision":s.revision(),"commands":[cmd.clone()]
    })).unwrap());
    let reply = s
        .execute(cmd)
        .expect("real crossing Boolean must be admitted; unsupported is not a pass");
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("crossing was not a committed edit")
    };
    let result = bodies(&s);
    assert_eq!(result.len(), 1);
    lineage(&change.topology, &before, &result);
    let body = &result[0];
    assert_eq!(body.id, expected_id, "left operand identity convention");
    topology(body, chi);
    volume(body, expected);
    assert!(body
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. })));
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("f2-cold", &checkpoint).unwrap();
    assert!(cold.entities().eq(s.entities()));
    assert_eq!(cold.history_depths(), s.history_depths());
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    let restored = bodies(&cold);
    assert!(before.iter().all(|b| restored.contains(b)) && restored.len() == 2);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(bodies(&cold), result);
    // Real released CLI, not merely internal kernel call.
    let receipt = w.good(&[
        "kernel",
        "apply",
        "--commands",
        "boolean.commands.json",
        "--checkpoint-in",
        "source.checkpoint.json",
        "--checkpoint-out",
        "result.checkpoint.json",
    ]);
    assert_eq!(receipt["body_count"], 1);
    let cli_path = w.0.join("result.checkpoint.json");
    let cli = KernelSessionV2::import_checkpoint_json(
        "f2-cli-cold",
        &fs::read_to_string(&cli_path).unwrap(),
    )
    .unwrap();
    assert_eq!(bodies(&cli), result);
    let vs = w.run(&["takeoff", "result.checkpoint.json"]);
    assert!(
        vs.status.code() == Some(0) || vs.status.code() == Some(2),
        "takeoff error: {}",
        String::from_utf8_lossy(&vs.stderr)
    );
    let v: Value = serde_json::from_slice(&vs.stdout).unwrap();
    assert_eq!(v["schema"], "tomo.takeoff/1");
    assert_eq!(v["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v["rows"][0]["is_solid"], true);
    assert!((v["rows"][0]["volume_m3"].as_f64().unwrap() - expected).abs() <= 1e-9);
    w.put("takeoff.json", &vs.stdout);
    for (schema, wire, name) in [
        ("ap214", StepSchema::Ap214, "result-214.step"),
        ("ap242", StepSchema::Ap242, "result-242.step"),
    ] {
        w.good(&[
            "kernel",
            "step",
            "result.checkpoint.json",
            "--schema",
            schema,
            "--out",
            name,
        ]);
        let bytes = fs::read_to_string(w.0.join(name)).unwrap();
        assert!(bytes.contains("MANIFOLD_SOLID_BREP"));
        assert!(
            !bytes.contains("FACETED_BREP")
                && !bytes.contains("TRIANGULATED_")
                && !bytes.contains("TESSELLATED_")
        );
        let recovered = read_step(&bytes).unwrap();
        topology(&recovered, chi);
        volume(&recovered, expected);
        assert_eq!(&recovered, body);
        assert_eq!(
            bytes,
            write_step(body, wire).unwrap(),
            "CLI and native STEP differ"
        );
    }
    assert_eq!(
        fs::read_to_string(w.0.join("source.checkpoint.json")).unwrap(),
        before_text
    );
    w.publish(label);
}

#[test]
fn f2_common_base_prism_intersection() {
    exact_result(
        "common-prism-i",
        prism(0., 8.),
        BooleanOpV2::Intersection,
        I_PRISM,
        2,
    )
}
#[test]
fn f2_common_base_prism_difference() {
    exact_result(
        "common-prism-d",
        prism(0., 8.),
        BooleanOpV2::Difference,
        ROOF_V - I_PRISM,
        0,
    )
}
#[test]
fn f2_common_base_prism_union() {
    exact_result(
        "common-prism-u",
        prism(0., 8.),
        BooleanOpV2::Union,
        ROOF_V + 64. - I_PRISM,
        2,
    )
}
#[test]
fn f2_common_base_prism_intersection_reverse() {
    exact_result_ordered(
        "common-prism-i-reverse",
        prism(0., 8.),
        BooleanOpV2::Intersection,
        I_PRISM,
        2,
        true,
    );
}
#[test]
fn f2_common_base_prism_union_reverse() {
    exact_result_ordered(
        "common-prism-u-reverse",
        prism(0., 8.),
        BooleanOpV2::Union,
        ROOF_V + 64. - I_PRISM,
        2,
        true,
    );
}
// A real non-coaxial crossing remains outside the bounded common-base
// prism producer. This is a negative gate only, NOT a cylinder capability
// pass. Separately retain the independent positive target oracle.
#[test]
fn f2_boundary_roof_cylinder_crossing_refuses_atomically() {
    use tomo_nurbs::brep::v2::{session::KernelSessionErrorV2, BrepV2Error};
    let w = Work::new("cylinder-unadmitted");
    let mut s = KernelSessionV2::new("f2-cylinder-boundary").unwrap();
    s.import_bodies_atomic_at(0, vec![roof(), cylinder(-1., 5.)])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    w.put("source.checkpoint.json", before.as_bytes());
    for (label, operation) in [
        ("i", BooleanOpV2::Intersection),
        ("d", BooleanOpV2::Difference),
        ("u", BooleanOpV2::Union),
    ] {
        let command = KernelCommandV2::Boolean {
            operation,
            left: bp("roof"),
            right: bp("column"),
        };
        let reply = s.execute(command.clone()).unwrap_err();
        assert!(matches!(
            reply,
            KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }
            )
        ));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let file = format!("cylinder-{label}.commands.json");
        let out = format!("cylinder-{label}.checkpoint.json");
        w.put(
            &file,
            serde_json::to_vec(&json!({"schema":"tomo.cli.kernel-batch/1",
           "expected_revision":s.revision(),"commands":[command]}))
            .unwrap(),
        );
        let result = w.run(&[
            "kernel",
            "apply",
            "--commands",
            &file,
            "--checkpoint-in",
            "source.checkpoint.json",
            "--checkpoint-out",
            &out,
        ]);
        assert!(
            !result.status.success(),
            "unadmitted cylinder crossing succeeded unexpectedly"
        );
        assert!(
            !w.0.join(&out).exists(),
            "failed cylinder crossing published a result"
        );
        assert_eq!(
            fs::read_to_string(w.0.join("source.checkpoint.json")).unwrap(),
            before
        );
    }
}

fn sheet(id: &str, pts: [[f64; 2]; 4], z: f64) -> BrepBodyV2 {
    create_planar_srf(
        bp(id),
        &PlanarProfile {
            frame: plane(0., 0., z),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: pts[i],
                    end: pts[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        T,
    )
    .unwrap()
}
fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
type Stroke = (String, [u64; 4]);
fn stroke(vis: &str, mut a: [f64; 2], mut b: [f64; 2]) -> Stroke {
    let clean = |v: f64| if v == 0. { 0. } else { v };
    let bits = |v: [f64; 2]| [clean(v[0]).to_bits(), clean(v[1]).to_bits()];
    if a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).is_gt() {
        std::mem::swap(&mut a, &mut b);
    }
    let p = bits(a);
    let q = bits(b);
    (vis.to_owned(), [p[0], p[1], q[0], q[1]])
}
fn attr<'a>(s: &'a str, key: &str) -> &'a str {
    s.split_once(&format!("{key}=\""))
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}
fn svg_lines(s: &str) -> Vec<Stroke> {
    assert!(
        s.contains("http://www.w3.org/2000/svg") && !s.contains("<path") && !s.contains("<image")
    );
    let mut vis = "";
    let mut out = vec![];
    for line in s.lines() {
        if line.contains("<g id=\"Make2D_Visible\"") {
            vis = "visible";
            assert!(!line.contains("stroke-dasharray"));
        }
        if line.contains("<g id=\"Make2D_Hidden\"") {
            vis = "hidden";
            assert!(line.contains("stroke-dasharray"));
        }
        if line.trim_start().starts_with("<line ") {
            assert!(!vis.is_empty());
            let get = |k| attr(line, k).parse::<f64>().unwrap();
            out.push(stroke(vis, [get("x1"), get("y1")], [get("x2"), get("y2")]));
        }
    }
    out.sort();
    out
}
fn dxf_lines(s: &str) -> Vec<Stroke> {
    let raw: Vec<_> = s.lines().collect();
    assert_eq!(raw.len() % 2, 0);
    let entries: Vec<_> = raw
        .chunks_exact(2)
        .map(|x| (x[0].trim().parse::<i32>().unwrap(), x[1].trim()))
        .collect();
    let units = entries.iter().position(|x| *x == (9, "$INSUNITS")).unwrap();
    assert_eq!(entries[units + 1], (70, "6"));
    let mut index = entries.iter().position(|x| *x == (2, "ENTITIES")).unwrap() + 1;
    let mut out = vec![];
    while entries[index] != (0, "ENDSEC") {
        assert_eq!(entries[index], (0, "LINE"));
        let start = index + 1;
        index = start;
        while entries[index].0 != 0 {
            index += 1;
        }
        let find = |code| {
            entries[start..index]
                .iter()
                .find(|x| x.0 == code)
                .unwrap()
                .1
        };
        let vis = match find(8) {
            "Make2D_Visible" => "visible",
            "Make2D_Hidden" => "hidden",
            x => panic!("unknown layer {x}"),
        };
        let f = |code| find(code).parse::<f64>().unwrap();
        assert_eq!(f(30), 0.);
        assert_eq!(f(31), 0.);
        out.push(stroke(vis, [f(10), f(20)], [f(11), f(21)]));
    }
    out.sort();
    out
}
fn hlr_case(
    label: &str,
    mask: BrepBodyV2,
    trace: [[f64; 2]; 4],
    z: f64,
    panel: [[f64; 2]; 4],
    cuts: [f64; 6],
) {
    hlr_case_general(label, mask, trace, z, panel, 4., &cuts, &[0, 1, 3, 2, 0])
}
fn hlr_case_general(
    label: &str,
    mask: BrepBodyV2,
    trace: [[f64; 2]; 4],
    z: f64,
    panel: [[f64; 2]; 4],
    panel_z: f64,
    cuts: &[f64],
    owner_codes: &[u8],
) {
    assert_eq!(cuts.len(), owner_codes.len() + 1);
    let w = Work::new(label);
    let sphere = mask.id.0 == "sphere";
    let mask_id = mask.id.0.clone();
    let mut s = KernelSessionV2::new("f2-hlr").unwrap();
    let t = sheet("trace", trace, z);
    let p = sheet("plane", panel, panel_z);
    let kind = if sphere { "sphere" } else { "nurbs_surface" };
    // Select a real authored straight edge and its persistent IDs.
    s.import_bodies_atomic_at(0, vec![mask.clone(), t.clone(), p.clone()])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    w.put("source.checkpoint.json", before.as_bytes());
    let args = [
        "make2d-exact",
        "source.checkpoint.json",
        "--view",
        "top",
        "--body-id",
        "trace",
    ];
    let packet = w.good(&args);
    w.put("packet.json", serde_json::to_vec_pretty(&packet).unwrap());
    assert_eq!(packet["view"], "top");
    assert_eq!(packet["model_length_unit"], "metre");
    assert_eq!(packet["profile"], "mixed_curved_hlr");
    let owners: BTreeSet<_> = packet["occluder_bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(
        owners,
        [mask_id.as_str(), "plane", "trace"].into_iter().collect()
    );
    let edges = packet["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 4);
    let [a, b] = [trace[0], trace[1]];
    let point = |xy: [f64; 2]| json!([xy[0], xy[1], z]);
    let master = edges
        .iter()
        .find(|e| {
            (e["curve"]["start"] == point(a) && e["curve"]["end"] == point(b))
                || (e["curve"]["start"] == point(b) && e["curve"]["end"] == point(a))
        })
        .unwrap();
    assert_eq!(master["source"]["body_id"], "trace");
    let eid = master["source"]["edge_id"].as_str().unwrap();
    assert!(t.edges.iter().any(|e| e.id.0 == eid));
    let forward = master["curve"]["start"] == point(a);
    let mut parameters: Vec<_> = cuts.iter().map(|x| (x - a[0]) / (b[0] - a[0])).collect();
    let mut owners: Vec<Vec<&str>> = owner_codes
        .iter()
        .map(|bits| {
            let mut o = vec![];
            if bits & 1 != 0 {
                o.push(mask_id.as_str());
            }
            if bits & 2 != 0 {
                o.push("plane");
            }
            o
        })
        .collect();
    if !forward {
        parameters = parameters.into_iter().rev().map(|t| 1. - t).collect();
        owners.reverse();
    }
    let spans = master["spans"].as_array().unwrap();
    assert_eq!(spans.len(), owner_codes.len());
    for ((span, ab), own) in spans.iter().zip(parameters.windows(2)).zip(owners.iter()) {
        assert_eq!(span["domain"], json!({"min":ab[0],"max":ab[1]}));
        assert_eq!(
            span["visibility"],
            if own.is_empty() { "visible" } else { "hidden" }
        );
        let refs = span["occluders"].as_array().unwrap();
        let actual: BTreeSet<_> = refs
            .iter()
            .map(|o| o["body_id"].as_str().unwrap())
            .collect();
        assert_eq!(actual, own.iter().copied().collect());
        assert_eq!(refs.len(), own.len());
        for ref_ in refs {
            let body = ref_["body_id"].as_str().unwrap();
            let fid = ref_["face_id"].as_str().unwrap();
            let support = if body == mask_id { &mask } else { &p };
            let f = support.faces.iter().find(|f| f.id.0 == fid).unwrap();
            let serde = serde_json::to_value(&f.surface).unwrap();
            assert_eq!(serde["kind"], if body == mask_id { kind } else { "plane" });
        }
    }
    let mut wanted = vec![];
    for (i, ab) in cuts.windows(2).enumerate() {
        let xy = |x: f64| [x, a[1] + (x - a[0]) * (b[1] - a[1]) / (b[0] - a[0])];
        wanted.push(stroke(
            if owner_codes[i] == 0 {
                "visible"
            } else {
                "hidden"
            },
            xy(ab[0]),
            xy(ab[1]),
        ));
    }
    for i in 1..4 {
        wanted.push(stroke("visible", trace[i], trace[(i + 1) % 4]));
    }
    wanted.sort();
    for (ext, name) in [("svg", "actual.svg"), ("dxf", "actual.dxf")] {
        let mut a = args.to_vec();
        a.extend(["--out", name]);
        let receipt = w.good(&a);
        assert_eq!(receipt["format"], ext);
        let visible = owner_codes.iter().filter(|x| **x == 0).count();
        assert_eq!(receipt["visible_spans"], visible + 3);
        assert_eq!(receipt["hidden_spans"], owner_codes.len() - visible);
        let file = fs::read_to_string(w.0.join(name)).unwrap();
        let actual = if ext == "svg" {
            svg_lines(&file)
        } else {
            dxf_lines(&file)
        };
        assert_eq!(
            actual, wanted,
            "exact world endpoints and proper visible/hidden layers"
        );
        // No overwrite, even if repeated projection is valid.
        assert!(!w.run(&a).status.success());
        assert_eq!(fs::read_to_string(w.0.join(name)).unwrap(), file);
    }
    assert_eq!(
        fs::read_to_string(w.0.join("source.checkpoint.json")).unwrap(),
        before
    );
    w.put("trace-edge.txt", eid);
    w.publish(label);
}
#[test]
fn f2_graph_hlr_horizontal_actual_vectors() {
    hlr_case(
        "roof-hlr",
        roof(),
        rect(-4., 12., 2., 6.),
        2.75,
        rect(4., 8., 1., 3.),
        [-4., 2., 4., 6., 8., 12.],
    );
}
#[test]
fn f2_graph_hlr_quartic_diagonal_actual_vectors() {
    hlr_case(
        "roof-diagonal-hlr",
        roof(),
        [[-4., -2.], [12., 6.], [12., 14.], [-4., 6.]],
        41. / 16.,
        rect(4., 8., 1., 5.),
        [-4., 2., 4., 6., 8., 12.],
    );
}
#[test]
fn f2_graph_hlr_four_exact_depth_roots_actual_vectors() {
    // Unit-weight quadratic tensor roof, h=10+5.5*u*(1-v)-16*u*(1-u)*v*(1-v).
    // At u=v=t, q=t*(1-t), h=10+5.5q-16q². z=10+105/256 yields
    // q=7/64 and 15/64, hence four distinct exact roots t=1/8,3/8,5/8,7/8.
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                let h = 10. + 5.5 * (i as f64 / 2.) * (1. - j as f64 / 2.)
                    - if i == 1 && j == 1 { 4. } else { 0. };
                ControlPoint::new(Vec3::new(4. * i as f64, 2. * j as f64, h), 1.)
            })
        })
        .collect();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    let b = create_heightfield_solid(bp("roof"), Plane::xy(), 8., 4., &s, T).unwrap();
    hlr_case_general(
        "roof-four-hlr",
        b,
        [[-4., -2.], [12., 6.], [12., 14.], [-4., 6.]],
        10. + 105. / 256.,
        rect(2., 6., 0., 4.),
        12.,
        &[-4., 1., 2., 3., 5., 6., 7., 12.],
        &[0, 1, 3, 2, 3, 1, 0],
    );
}
#[test]
fn f2_sphere_hlr_actual_vectors() {
    hlr_case(
        "sphere-hlr",
        create_sphere(bp("sphere"), placement(0., 0., 0.), 5.).unwrap(),
        rect(-8., 8., 0., 6.),
        3.,
        rect(2., 6., -1., 1.),
        [-8., -4., 2., 4., 6., 8.],
    );
}

#[test]
fn f2_common_base_scope_refuses_unadmitted_through_all_prism_atomically() {
    // Separate future target. It crosses the real roof and floor, but the
    // current bounded common-base producer has no admitted lower extension.
    // Update this test to an affirmative exact witness if scope expands.
    use tomo_nurbs::brep::v2::{session::KernelSessionErrorV2, BrepV2Error};
    let mut s = KernelSessionV2::new("f2-outside-common-base").unwrap();
    s.import_bodies_atomic_at(0, vec![roof(), prism(-1., 5.)])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let error = s
        .execute(KernelCommandV2::Boolean {
            operation: BooleanOpV2::Difference,
            left: bp("roof"),
            right: bp("prism"),
        })
        .unwrap_err();
    assert!(matches!(
        error,
        KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }
        )
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn f2_common_base_scope_refuses_reverse_difference_atomically() {
    // A varying lower cap is outside this roof-minus-prism graph family.
    use tomo_nurbs::brep::v2::{session::KernelSessionErrorV2, BrepV2Error};
    let mut s = KernelSessionV2::new("f2-reverse-difference").unwrap();
    s.import_bodies_atomic_at(0, vec![roof(), prism(0., 8.)])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let e = s
        .execute(KernelCommandV2::Boolean {
            operation: BooleanOpV2::Difference,
            left: bp("prism"),
            right: bp("roof"),
        })
        .unwrap_err();
    assert!(matches!(
        e,
        KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }
        )
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
