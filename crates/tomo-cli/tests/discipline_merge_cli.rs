//! Four independently cold-written, native discipline histories. All
//! assertions are over actual binary CLI observations, not source strings.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_cad::reference_lineage::{LineageEdge, LineageGeometry, LineageKind, LineageLedger};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId, FaceId,
    command::{EntityIdV2, KernelCommandV2, KernelLocalPlaneV2, KernelTransformAxisV2},
    measure::measure,
    session::KernelSessionV2,
    sweep_extrude::{PlanarProfile, ProfileSegment, create_extrude_profile},
};
use uuid::Uuid;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-discipline-merge-{}", Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PROFESSIONS: [&str; 4] = ["planning", "architecture", "landscape", "construction"];

fn pid(n: usize) -> String {
    format!("c8000000-0000-4000-8000-{n:012x}")
}
fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}
fn command(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap()
}
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn cli(args: &[&str]) -> Value {
    success(command(args))
}
fn write(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}
fn managed(n: usize, s: &KernelSessionV2) -> Value {
    json!({
       "app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/3",
       "kernelRevision":s.revision(),"kernelCheckpoint":s.export_checkpoint_json_compact().unwrap(),
       "projectMetadata":{"app":"TOMO3D","schemaVersion":2,"name":PROFESSIONS[n-1],
          "savedAt":"2026-12-30T00:00:00.000Z","activeLayer":"Default","curves":[],"meshes":[],"layers":[],
          "blueprint":{"nodes":[],"wires":[]}},
       "nativeAi":{"projectId":pid(n),"generation":1,"requests":[]}
    })
}
fn add_box(s: &mut KernelSessionV2, name: &str, min: [i64; 3], max: [i64; 3]) {
    s.execute(KernelCommandV2::BoxBoundsMm {
        id: BodyId(name.into()),
        min_mm: min,
        max_mm: max,
    })
    .unwrap();
}
struct Fixture {
    temp: Temp,
    bundle: PathBuf,
    base: Vec<PathBuf>,
}
impl Fixture {
    fn new() -> Self {
        let temp = Temp::new();
        let bundle = temp.0.join("project.tomo");
        let mut base = Vec::new();
        for (i, name) in PROFESSIONS.iter().enumerate() {
            let mut s = KernelSessionV2::new("native-original").unwrap();
            let x = (i as i64) * 10000;
            add_box(
                &mut s,
                &format!("{name}-body"),
                [x, 0, 0],
                [x + 1000, 1000, 1000],
            );
            let p = temp.0.join(format!("{name}.tomo"));
            write(&p, &managed(i + 1, &s));
            base.push(p);
        }
        let anchors = temp.0.join("anchors.json");
        write(
            &anchors,
            &json!([{
                "id":pid(10),"sourceProfession":"planning","sourceProjectId":pid(1),
                "targetProfession":"architecture","targetProjectId":pid(2),
                "targetNativeId":"architecture-body"
            }]),
        );
        cli(&[
            "profession-project",
            "create",
            "--planning",
            path(&base[0]),
            "--architecture",
            path(&base[1]),
            "--landscape",
            path(&base[2]),
            "--construction",
            path(&base[3]),
            "--anchors",
            path(&anchors),
            "--out",
            path(&bundle),
        ]);
        Self { temp, bundle, base }
    }
    fn edit(&self, index: usize, name: &str, edit: impl FnOnce(&mut KernelSessionV2)) -> PathBuf {
        let v: Value = serde_json::from_slice(&fs::read(&self.base[index]).unwrap()).unwrap();
        let mut s = KernelSessionV2::import_checkpoint_json(
            "native-independent",
            v["kernelCheckpoint"].as_str().unwrap(),
        )
        .unwrap();
        edit(&mut s);
        let p = self.temp.0.join(format!("{name}.tomo"));
        write(&p, &managed(index + 1, &s));
        p
    }
    fn commit(
        &self,
        name: &str,
        profession: &str,
        source: &Path,
        dependencies: &[String],
        references: &[Value],
    ) -> (PathBuf, Value) {
        let dir = self.temp.0.join(format!("{name}.commit"));
        let deps = self.temp.0.join(format!("{name}-deps.json"));
        let refs = self.temp.0.join(format!("{name}-refs.json"));
        write(&deps, &json!(dependencies));
        write(&refs, &json!(references));
        let r = cli(&[
            "discipline-merge",
            "commit",
            path(&self.bundle),
            "--profession",
            profession,
            "--source",
            path(source),
            "--dependencies",
            path(&deps),
            "--references",
            path(&refs),
            "--out",
            path(&dir),
        ]);
        assert_eq!(r["schema"], "tomo.discipline-commit-cli/1");
        assert_eq!(
            fs::read(dir.join("section.tomo")).unwrap(),
            fs::read(source).unwrap()
        );
        assert_eq!(
            r["commitSha256"],
            serde_json::from_slice::<Value>(&fs::read(dir.join("index.json")).unwrap()).unwrap()["commitSha256"]
        );
        (dir, r)
    }
    fn preview(&self, commits: &[&Path]) -> Value {
        let mut args = vec!["discipline-merge", "preview-merge", path(&self.bundle)];
        for p in commits {
            args.extend(["--commit", path(p)]);
        }
        let r = cli(&args);
        assert_eq!(r["schema"], "tomo.discipline-merge-preview-cli/1");
        r
    }
}

#[test]
fn independent_native_commits_dependencies_and_zero_side_effects() {
    let f = Fixture::new();
    let raw = fs::read(&f.bundle).unwrap();
    let arch = f.edit(1, "a", |s| {
        add_box(s, "second-wall", [12000, 0, 0], [13000, 1000, 1000])
    });
    let (a, a_receipt) = f.commit("a", "architecture", &arch, &[], &[]);
    let cons = f.edit(3, "c", |s| {
        add_box(s, "second-column", [32000, 0, 0], [33000, 1000, 1000])
    });
    let deps = [a_receipt["commitSha256"].as_str().unwrap().to_owned()];
    let refs = [json!({"profession":"architecture","projectId":pid(2),"nativeId":"second-wall"})];
    let (c, c_receipt) = f.commit("c", "construction", &cons, &deps, &refs);
    let plan = f.edit(0, "p", |s| {
        add_box(s, "second-plot", [2000, 0, 0], [3000, 1000, 1000])
    });
    let landscape = f.edit(2, "l", |s| {
        add_box(s, "second-tree-pit", [22000, 0, 0], [23000, 1000, 1000])
    });
    let (p, p_receipt) = f.commit("p", "planning", &plan, &[], &[]);
    let (l, l_receipt) = f.commit("l", "landscape", &landscape, &[], &[]);
    assert_eq!(fs::read(&f.bundle).unwrap(), raw);
    let all = f.preview(&[&p, &a, &l, &c]);
    assert_eq!(all["preview"]["ready"], true, "{all}");
    let order = all["preview"]["mergeOrder"].as_array().unwrap();
    assert_eq!(order.len(), 4);
    for receipt in [&p_receipt, &a_receipt, &l_receipt, &c_receipt] {
        assert!(order.contains(&receipt["commitSha256"]));
    }
    let position = |receipt: &Value| {
        order
            .iter()
            .position(|h| h == &receipt["commitSha256"])
            .unwrap()
    };
    assert!(position(&a_receipt) < position(&c_receipt));
    let repeat = f.preview(&[&c, &l, &a, &p]);
    assert_eq!(all, repeat);
    let missing = f.preview(&[&c]);
    assert_eq!(missing["preview"]["ready"], false, "{missing}");
    assert!(
        missing["preview"]["dependencyDag"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| {
                node["missing"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|id| id == &a_receipt["commitSha256"])
            })
    );
    assert!(
        missing["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["kind"] == "missingDependency")
    );
    assert_eq!(fs::read(&f.bundle).unwrap(), raw);
    assert_eq!(
        fs::read(a.join("section.tomo")).unwrap(),
        fs::read(&arch).unwrap()
    );
    assert_eq!(
        fs::read(c.join("section.tomo")).unwrap(),
        fs::read(&cons).unwrap()
    );

    // A packet cannot be reissued at the same path.
    let failed = command(&[
        "discipline-merge",
        "commit",
        path(&f.bundle),
        "--profession",
        "architecture",
        "--source",
        path(&arch),
        "--out",
        path(&a),
    ]);
    assert!(!failed.status.success());
    assert_eq!(
        fs::read(a.join("section.tomo")).unwrap(),
        fs::read(&arch).unwrap()
    );
    // Rewriting the manifest and its index to self-consistent but fictional
    // changes still must fail: preview rederives native diff from both archives.
    let canonical = fs::read(a.join("commit.json")).unwrap();
    let old_index = fs::read(a.join("index.json")).unwrap();
    let mut forged: Value = serde_json::from_slice(&canonical).unwrap();
    forged["changes"] = json!([{"namespace":"entity","nativeId":"invented","action":"updated"}]);
    // Serialize in typed declaration order exactly like the production
    // canonical writer (serde_json::Value sorts object keys).
    let typed: tomo_cad::discipline_merge::DisciplineCommit =
        serde_json::from_value(forged).unwrap();
    let forged = serde_json::to_vec(&typed).unwrap();
    use sha2::{Digest, Sha256};
    let hash: String = Sha256::digest(&forged)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut index: Value = serde_json::from_slice(&old_index).unwrap();
    index["commitSha256"] = json!(hash);
    index["commitBytes"] = json!(forged.len());
    fs::write(a.join("commit.json"), &forged).unwrap();
    write(&a.join("index.json"), &index);
    let failed = command(&[
        "discipline-merge",
        "preview-merge",
        path(&f.bundle),
        "--commit",
        path(&a),
    ]);
    assert!(!failed.status.success(), "fake diff accepted");
    assert!(
        String::from_utf8_lossy(&failed.stderr)
            .contains("differs from actual native baseline/edited state"),
        "{}",
        String::from_utf8_lossy(&failed.stderr)
    );
    fs::write(a.join("commit.json"), canonical).unwrap();
    fs::write(a.join("index.json"), old_index).unwrap();
    // Corrupting a candidate payload invalidates the actual hash before
    // accepting any caller-provided diff.
    let mut broken = fs::read(c.join("section.tomo")).unwrap();
    broken.push(b' ');
    fs::write(c.join("section.tomo"), broken).unwrap();
    let failed = command(&[
        "discipline-merge",
        "preview-merge",
        path(&f.bundle),
        "--commit",
        path(&a),
        "--commit",
        path(&c),
    ]);
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("candidate native archive bytes differ"),
        "{}",
        String::from_utf8_lossy(&failed.stderr)
    );
    assert_eq!(fs::read(&f.bundle).unwrap(), raw);
}

#[test]
fn concurrent_entity_change_and_cross_discipline_hard_overlap_are_reported() {
    let f = Fixture::new();
    let baseline = fs::read(&f.bundle).unwrap();
    let edit = |s: &mut KernelSessionV2, factor: f64| {
        s.execute(KernelCommandV2::Scale1d {
            body: BodyId("architecture-body".into()),
            local_pivot: Vec3::zero(),
            axis: KernelTransformAxisV2::X,
            factor,
        })
        .unwrap();
    };
    let one = f.edit(1, "a1", |s| edit(s, 2.0));
    let two = f.edit(1, "a2", |s| edit(s, 3.0));
    let (a, _) = f.commit("a1", "architecture", &one, &[], &[]);
    let (b, _) = f.commit("a2", "architecture", &two, &[], &[]);
    let conflict = f.preview(&[&a, &b]);
    assert_eq!(conflict["preview"]["ready"], false, "{conflict}");
    assert!(
        conflict["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["kind"] == "sameEntity"),
        "{conflict}"
    );
    let overlap = f.edit(3, "overlap", |s| {
        add_box(s, "column-overlap", [10500, 250, 250], [11500, 750, 750])
    });
    let (c, _) = f.commit("overlap", "construction", &overlap, &[], &[]);
    let collision = f.preview(&[&c]);
    assert_eq!(collision["preview"]["ready"], false, "{collision}");
    assert!(
        collision["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["kind"] == "spatialCollision"),
        "{collision}"
    );
    let hard = collision["preview"]["spatial"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|scenario| scenario["report"]["pairs"].as_array().unwrap().iter())
        .filter(|pair| pair["proof"]["kind"] == "hardClash")
        .collect::<Vec<_>>();
    assert_eq!(hard.len(), 1, "{collision}");
    assert!((hard[0]["proof"]["intersectionVolumeM3"].as_f64().unwrap() - 0.125).abs() < 1e-9);
    // A genuinely triangular extruded construction member wholly within
    // Architecture's native solid cannot pass via an AABB-only test. The
    // native Boolean narrow phase must certify positive closed material.
    let triangle = f.edit(3, "native-triangle", |session| {
        let points = [[10.25, 0.25], [10.75, 0.25], [10.25, 0.75]];
        let solid = create_extrude_profile(
            BodyId("triangular-column".into()),
            &PlanarProfile {
                frame: Plane {
                    origin: Vec3::new(0., 0., 0.25),
                    ..Plane::xy()
                },
                outer: points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 0.5),
            1e-9,
        )
        .unwrap();
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(&solid).unwrap(),
            })
            .unwrap();
    });
    let (tri, _) = f.commit("native-triangle", "construction", &triangle, &[], &[]);
    let native = f.preview(&[&tri]);
    assert_eq!(native["preview"]["ready"], false, "{native}");
    assert!(
        native["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["kind"] == "spatialCollision")
    );
    let intersections = native["preview"]["spatial"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["report"]["pairs"].as_array().unwrap().iter())
        .filter(|pair| pair["proof"]["kind"] == "hardClash")
        .collect::<Vec<_>>();
    assert_eq!(intersections.len(), 1, "{native}");
    let proof = &intersections[0]["proof"];
    assert_eq!(
        proof["witness"], "native_brep_intersection_solid",
        "{native}"
    );
    assert!((proof["intersectionVolumeM3"].as_f64().unwrap() - 0.0625).abs() < 1e-9);
    assert_eq!(fs::read(&f.bundle).unwrap(), baseline);
}

#[test]
fn actual_split_with_undecided_lineage_blocks_stable_cross_discipline_anchor() {
    let f = Fixture::new();
    let before = fs::read(&f.bundle).unwrap();
    let original: Value = serde_json::from_slice(&fs::read(&f.base[1]).unwrap()).unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json(
        "native-split",
        original["kernelCheckpoint"].as_str().unwrap(),
    )
    .unwrap();
    let capture = |s: &KernelSessionV2, id: &str| {
        let body = s.body(&EntityIdV2(id.into())).unwrap();
        let m = measure(body).unwrap();
        LineageGeometry {
            entity_id: id.into(),
            body_id: Some(body.id.0.clone()),
            object_id: None,
            area_m2: Some(m.area),
            volume_m3: Some(m.volume),
            ifc_assignment: None,
        }
    };
    let src = capture(&s, "architecture-body");
    let prior = s.history_depths().0;
    s.execute(KernelCommandV2::SplitPlane {
        body: BodyId("architecture-body".into()),
        local_plane: KernelLocalPlaneV2 {
            origin: Vec3::new(10.5, 0., 0.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        },
        negative_body: BodyId("office-west".into()),
        positive_body: BodyId("office-east".into()),
        section_face: FaceId("office-cut".into()),
    })
    .unwrap();
    let mut ledger = LineageLedger::default();
    ledger
        .record_edit(
            prior,
            Some(LineageEdge {
                revision: s.revision(),
                component: 0,
                undo_depth: s.history_depths().0,
                kind: LineageKind::Split,
                sources: vec![src],
                targets: ["office-west", "office-east"]
                    .into_iter()
                    .map(|id| capture(&s, id))
                    .collect(),
                face_links: vec![],
            }),
        )
        .unwrap();
    let mut v = managed(2, &s);
    v["projectMetadata"]["options"] = json!({"referenceLineage":ledger,
        "programBrief":{"schema":"tomo.program-brief/1","id":"office","title":"Office",
            "requirements":[{"id":"space","label":"Office volume","metric":"volumeM3","target":{"min":1.,"max":1.},
               "bindings":[{"native":{"kind":"entity","id":"architecture-body"}}]}]}
    });
    let candidate = f.temp.0.join("split.tomo");
    write(&candidate, &v);
    let (packet, _) = f.commit("split", "architecture", &candidate, &[], &[]);
    let preview = f.preview(&[&packet]);
    assert_eq!(preview["preview"]["ready"], false, "{preview}");
    assert!(
        preview["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["kind"] == "reference"),
        "{preview}"
    );
    assert_eq!(fs::read(&f.bundle).unwrap(), before);
}
