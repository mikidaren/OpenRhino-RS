//! End-to-end CLI meeting, dependency gate and frozen native release tests.
//! The model and each future branch are native KernelSessionV2 histories;
//! proposals, digests, review, export and cold reopen use the actual binary.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BodyId,
    command::{KernelCommandV2, KernelTransformAxisV2},
    session::KernelSessionV2,
};
use uuid::Uuid;

const PROFESSIONS: [&str; 4] = ["planning", "architecture", "landscape", "construction"];

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-review-release-{}", Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn uid(n: usize) -> String {
    format!("c9000000-0000-4000-8000-{n:012x}")
}
fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn raw(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}
fn write(path: &Path, v: &Value) {
    fs::write(path, serde_json::to_vec(v).unwrap()).unwrap();
}
fn parse(path: &Path) -> Value {
    serde_json::from_slice(&raw(path)).unwrap()
}
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap()
}
fn success(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn cli(args: &[&str]) -> Value {
    success(run(args))
}
fn review(store: &Path, verb: &str, args: &[&str]) -> Value {
    let mut argv = vec!["review-release", verb, p(store)];
    argv.extend_from_slice(args);
    let v = cli(&argv);
    assert_eq!(v["ok"], true);
    assert_eq!(v["schema"], "tomo.review-release-cli/1");
    v
}
fn review_failure(store: &Path, verb: &str, args: &[&str]) {
    let mut argv = vec!["review-release", verb, p(store)];
    argv.extend_from_slice(args);
    assert!(!run(&argv).status.success());
}
fn add_box(s: &mut KernelSessionV2, name: &str, min: [i64; 3], max: [i64; 3]) {
    s.execute(KernelCommandV2::BoxBoundsMm {
        id: BodyId(name.into()),
        min_mm: min,
        max_mm: max,
    })
    .unwrap();
}
fn managed(project: usize, s: &KernelSessionV2) -> Value {
    let mut v = json!({
        "app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/3",
        "kernelRevision":s.revision(),"kernelCheckpoint":s.export_checkpoint_json_compact().unwrap(),
        "projectMetadata":{"app":"TOMO3D","schemaVersion":2,"name":PROFESSIONS[project-1],
            "savedAt":"2026-12-30T00:00:00Z","activeLayer":"Default","curves":[],"meshes":[],"layers":[],
            "blueprint":{"nodes":[],"wires":[]}},
        "nativeAi":{"projectId":uid(project),"generation":1,"requests":[]}
    });
    if project == 2 {
        v["projectMetadata"]["options"] = json!({
            "programBrief":{"schema":"tomo.program-brief/1","id":"office","title":"Office",
                "requirements":[{"id":"office-volume","label":"Office volume","metric":"volumeM3",
                   "target":{"min":1.0,"max":3.0},"bindings":[{"native":{"kind":"entity","id":"architecture-body"}}]}]}
        });
    }
    v
}
fn make_bundle(temp: &Temp) -> (PathBuf, Vec<PathBuf>) {
    let mut sources = Vec::new();
    for (i, name) in PROFESSIONS.iter().enumerate() {
        let mut session = KernelSessionV2::new("native-review-baseline").unwrap();
        let x = i as i64 * 10000;
        add_box(
            &mut session,
            &format!("{name}-body"),
            [x, 0, 0],
            [x + 1000, 1000, 1000],
        );
        let path = temp.0.join(format!("{name}.tomo"));
        write(&path, &managed(i + 1, &session));
        sources.push(path);
    }
    let anchors = temp.0.join("anchor.json");
    write(
        &anchors,
        &json!([{"id":uid(20),"sourceProfession":"planning","sourceProjectId":uid(1),
        "targetProfession":"architecture","targetProjectId":uid(2),"targetNativeId":"architecture-body"}]),
    );
    let bundle = temp.0.join("base.tomo");
    cli(&[
        "profession-project",
        "create",
        "--planning",
        p(&sources[0]),
        "--architecture",
        p(&sources[1]),
        "--landscape",
        p(&sources[2]),
        "--construction",
        p(&sources[3]),
        "--anchors",
        p(&anchors),
        "--out",
        p(&bundle),
    ]);
    (bundle, sources)
}
fn edit(source: &Path, output: &Path, edit: impl FnOnce(&mut KernelSessionV2)) {
    let mut envelope = parse(source);
    let mut s = KernelSessionV2::import_checkpoint_json(
        "native-review-branch",
        envelope["kernelCheckpoint"].as_str().unwrap(),
    )
    .unwrap();
    edit(&mut s);
    envelope["kernelRevision"] = json!(s.revision());
    envelope["kernelCheckpoint"] = json!(s.export_checkpoint_json_compact().unwrap());
    write(output, &envelope);
}
fn commit(
    temp: &Temp,
    base: &Path,
    name: &str,
    profession: &str,
    source: &Path,
    deps: &[String],
    refs: &[Value],
) -> (PathBuf, String) {
    let dir = temp.0.join(format!("{name}.commit"));
    let dependencies = temp.0.join(format!("{name}-deps.json"));
    let references = temp.0.join(format!("{name}-refs.json"));
    write(&dependencies, &json!(deps));
    write(&references, &json!(refs));
    let r = cli(&[
        "discipline-merge",
        "commit",
        p(base),
        "--profession",
        profession,
        "--source",
        p(source),
        "--dependencies",
        p(&dependencies),
        "--references",
        p(&references),
        "--out",
        p(&dir),
    ]);
    let hash = r["commitSha256"].as_str().unwrap().to_owned();
    assert_eq!(hash, sha(&raw(&dir.join("commit.json"))));
    assert_eq!(raw(&dir.join("section.tomo")), raw(source));
    (dir, hash)
}
fn preview(store: &Path, head: &str, packets: &[&Path]) -> Value {
    let mut args = vec!["--expect-head-sha256", head];
    for packet in packets {
        args.extend(["--commit", p(packet)]);
    }
    review(store, "preview", &args)
}
fn gate(store: &Path, head: &str, minutes: &Path, packets: &[&Path]) -> Value {
    let mut args = vec!["--expect-head-sha256", head, "--minutes", p(minutes)];
    for packet in packets {
        args.extend(["--commit", p(packet)]);
    }
    review(store, "merge", &args)
}
fn meetings(original: &Value, selected: &Value, approved: &[&str], id: &str) -> Value {
    let nodes = original["preview"]["dependencyDag"].as_array().unwrap();
    let mut decisions = Vec::new();
    let mut excluded = Vec::new();
    for node in nodes {
        let hash = node["sha256"].as_str().unwrap();
        let outcome = if approved.contains(&hash) {
            "approved"
        } else {
            excluded.push(hash);
            "rejected"
        };
        decisions.push(
            json!({"subject":{"kind":"commit","sha256":hash},"disposition":outcome,
            "actor":"Synthetic native review panel","timestampUtc":"2026-12-30T00:00:00Z",
            "reason":"Review the exact native edit scope."}),
        );
    }
    for conflict in original["preview"]["conflicts"].as_array().unwrap() {
        decisions.push(
            json!({"subject":{"kind":"conflict","id":conflict["id"]},"disposition":"approved",
            "actor":"Synthetic native review panel","timestampUtc":"2026-12-30T00:00:00Z",
            "reason":"Only the independently reviewed corrected subset resolves this issue.",
            "correction":{"repreviewSha256":selected["previewSha256"],"excludedCommits":excluded}}),
        );
    }
    json!({"schema":"tomo.review-meeting-minutes/1","id":id,"previewSha256":original["previewSha256"],"decisions":decisions})
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, String> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    sha(&raw(&path)),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
fn assert_release(store: &Path, release: &Value, number: &str, version: &str, checkout: &Path) {
    let verified = review(store, "verify-release", &["--number", number]);
    assert_eq!(&verified, release);
    let manifest = &release["release"];
    assert_eq!(manifest["versionSha256"], version);
    let assets = manifest["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 12);
    for asset in assets {
        let hash = asset["archiveSha256"].as_str().unwrap();
        let source = store.join("objects").join(hash);
        assert_eq!(sha(&raw(&source)), hash);
        assert_eq!(
            fs::metadata(source).unwrap().len(),
            asset["byteLength"].as_u64().unwrap()
        );
        let summary = asset["verificationSha256"].as_str().unwrap();
        assert_eq!(sha(&raw(&store.join("objects").join(summary))), summary);
    }
    let v = review(
        store,
        "checkout-release",
        &["--number", number, "--out", p(checkout)],
    );
    assert_eq!(&v, release);
    assert_eq!(
        sha(&raw(checkout)),
        manifest["bundleSha256"].as_str().unwrap()
    );
    let cold = cli(&["profession-project", "verify", p(checkout)]);
    assert_eq!(cold["manifestSha256"], manifest["professionManifestSha256"]);
    assert_eq!(cold["loadedSections"].as_array().unwrap().len(), 4);
}
fn independent_exchange(store: &Path, release: &Value, output: &Path) {
    let assets = release["release"]["assets"].as_array().unwrap();
    for kind in ["ifc4", "threeDmV8"] {
        let asset = assets
            .iter()
            .find(|a| a["profession"] == "architecture" && a["kind"] == kind)
            .unwrap();
        let digest = asset["archiveSha256"].as_str().unwrap();
        let source = store.join("objects").join(digest);
        let summary = parse(
            &store
                .join("objects")
                .join(asset["verificationSha256"].as_str().unwrap()),
        );
        let file = output.with_extension(if kind == "ifc4" { "ifc" } else { "3dm" });
        fs::copy(&source, &file).unwrap();
        if kind == "ifc4" {
            let cold = cli(&["lint-ifc", p(&file), "--json"]);
            assert_eq!(cold["status"], "verified", "{cold}");
            assert!(cold["issues"].as_array().unwrap().is_empty());
            assert_eq!(
                cold["products"].as_array().unwrap().len(),
                summary["independentlyLintedIfcProducts"].as_u64().unwrap() as usize
            );
        } else {
            let checkpoint = output.with_extension("native.json");
            let cold = cli(&[
                "kernel",
                "3dm-import",
                p(&file),
                "--checkpoint-out",
                p(&checkpoint),
            ]);
            assert_eq!(cold["ok"], true, "{cold}");
            assert_eq!(cold["approximation"], false);
            assert_eq!(cold["document"]["objects"], summary["matchedObjects"]);
            assert_eq!(cold["document"]["layers"], summary["coldLayerCount"]);
        }
        assert_eq!(sha(&raw(&file)), digest);
    }
}
fn copy_tree(source: &Path, dest: &Path) {
    fs::create_dir(dest).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let to = dest.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn expected_volume(store: &Path, release: &Value, volume: f64) {
    let hash = release["release"]["programReports"]["architecture"]
        .as_str()
        .unwrap();
    let report = parse(&store.join("objects").join(hash));
    let row = &report["rows"][0];
    assert_eq!(row["requirementId"], "office-volume");
    assert_eq!(row["status"], "pass", "{row}");
    assert_eq!(row["measured"], json!({"lower":volume,"upper":volume}));
}

#[test]
fn meeting_prerequisite_rejection_native_versions_and_immutable_cold_releases() {
    let temp = Temp::new();
    let (bundle, sections) = make_bundle(&temp);
    let original_bytes = raw(&bundle);
    let store = temp.0.join("review-store");
    let root = review(&store, "init", &["--bundle", p(&bundle)]);
    let h0 = root["headSha256"].as_str().unwrap();
    let v0 = root["versionSha256"].as_str().unwrap();

    let arch = temp.0.join("arch-edit.tomo");
    edit(&sections[1], &arch, |s| {
        s.execute(KernelCommandV2::Scale1d {
            body: BodyId("architecture-body".into()),
            local_pivot: Vec3::new(10., 0., 0.),
            axis: KernelTransformAxisV2::X,
            factor: 2.,
        })
        .map(|_| ())
        .unwrap()
    });
    let (a, a_sha) = commit(&temp, &bundle, "arch", "architecture", &arch, &[], &[]);
    let con = temp.0.join("construction-edit.tomo");
    edit(&sections[3], &con, |s| {
        add_box(s, "extra-column", [32000, 0, 0], [33000, 1000, 1000])
    });
    let (c, c_sha) = commit(
        &temp,
        &bundle,
        "construction",
        "construction",
        &con,
        &[a_sha.clone()],
        &[json!({"profession":"architecture","projectId":uid(2),"nativeId":"architecture-body"})],
    );

    let before = preview(&store, h0, &[&a, &c]);
    assert_eq!(before["preview"]["ready"], true, "{before}");
    let rejected_subset = preview(&store, h0, &[&c]);
    let reject = temp.0.join("rejected.json");
    write(
        &reject,
        &meetings(&before, &rejected_subset, &[&c_sha], "missing-prerequisite"),
    );
    let frozen = snapshot(&store);
    let rejected = gate(&store, h0, &reject, &[&a, &c]);
    assert_eq!(rejected["gate"]["ready"], false, "{rejected}");
    assert!(rejected["publication"].is_null());
    assert!(
        rejected["gate"]["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["kind"] == "missingApprovedPrerequisite")
    );
    assert_eq!(snapshot(&store), frozen);

    // Include a genuine colliding Construction proposal in the original
    // meeting. Approve only the separately re-previewed valid subset, and
    // retain all three proposed packets in immutable decision evidence.
    let bad = temp.0.join("clashing.tomo");
    edit(&sections[3], &bad, |s| {
        add_box(s, "clashing-column", [10500, 250, 250], [11500, 750, 750])
    });
    let (clash, clash_sha) = commit(&temp, &bundle, "clash", "construction", &bad, &[], &[]);
    let original = preview(&store, h0, &[&a, &c, &clash]);
    assert_eq!(original["preview"]["ready"], false, "{original}");
    assert!(
        !original["preview"]["conflicts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let minutes1 = temp.0.join("meeting-1.json");
    write(
        &minutes1,
        &meetings(&original, &before, &[&a_sha, &c_sha], "meeting-1"),
    );
    let merged = gate(&store, h0, &minutes1, &[&a, &c, &clash]);
    assert_eq!(merged["gate"]["ready"], true, "{merged}");
    let first = &merged["publication"];
    let h1 = first["headSha256"].as_str().unwrap();
    let v1 = first["versionSha256"].as_str().unwrap();
    assert_eq!(first["version"]["parentVersionSha256"], v0);
    assert!(
        first["version"]["review"]["candidateSections"]
            .as_object()
            .unwrap()
            .contains_key(&clash_sha)
    );
    assert_eq!(raw(&bundle), original_bytes);

    let r1 = review(
        &store,
        "issue-release",
        &["--number", "R1", "--version-sha256", v1],
    );
    expected_volume(&store, &r1, 2.);
    let checkout1 = temp.0.join("r1.tomo");
    assert_release(&store, &r1, "R1", v1, &checkout1);
    let states = snapshot(&store);
    review_failure(
        &store,
        "issue-release",
        &["--number", "r1", "--version-sha256", v1],
    );
    review_failure(
        &store,
        "checkout-release",
        &["--number", "R1", "--out", p(&checkout1)],
    );
    assert_eq!(snapshot(&store), states);

    // Work only on a fresh checkout of the first published version. The
    // later genuine native edit has the first manifest as its commit parent.
    let working = temp.0.join("version-1-working.tomo");
    let checked = review(
        &store,
        "checkout-version",
        &["--version-sha256", v1, "--out", p(&working)],
    );
    assert_eq!(checked["versionSha256"], v1);
    let old_arch = temp.0.join("version-1-architecture.tomo");
    cli(&[
        "profession-project",
        "extract",
        p(&working),
        "--profession",
        "architecture",
        "--out",
        p(&old_arch),
    ]);
    let next = temp.0.join("version-2-architecture.tomo");
    edit(&old_arch, &next, |s| {
        s.execute(KernelCommandV2::Scale1d {
            body: BodyId("architecture-body".into()),
            local_pivot: Vec3::new(10., 0., 0.),
            axis: KernelTransformAxisV2::X,
            factor: 1.5,
        })
        .map(|_| ())
        .unwrap()
    });
    let (next_commit, next_sha) = commit(
        &temp,
        &working,
        "next-architecture",
        "architecture",
        &next,
        &[],
        &[],
    );
    let plan2 = preview(&store, h1, &[&next_commit]);
    assert_eq!(plan2["preview"]["ready"], true, "{plan2}");
    let minutes2 = temp.0.join("meeting-2.json");
    write(
        &minutes2,
        &meetings(&plan2, &plan2, &[&next_sha], "meeting-2"),
    );
    let second = gate(&store, h1, &minutes2, &[&next_commit]);
    assert_eq!(second["gate"]["ready"], true, "{second}");
    let second = &second["publication"];
    let h2 = second["headSha256"].as_str().unwrap();
    let v2 = second["versionSha256"].as_str().unwrap();
    assert_eq!(second["version"]["parentVersionSha256"], v1);
    let r2 = review(
        &store,
        "issue-release",
        &["--number", "R2", "--version-sha256", v2],
    );
    expected_volume(&store, &r2, 3.);
    let checkout2 = temp.0.join("r2.tomo");
    assert_release(&store, &r2, "R2", v2, &checkout2);

    let prior = snapshot(&store);
    review_failure(
        &store,
        "merge",
        &[
            "--expect-head-sha256",
            h1,
            "--minutes",
            p(&minutes2),
            "--commit",
            p(&next_commit),
        ],
    );
    assert_eq!(snapshot(&store), prior);
    let rollback = review(
        &store,
        "rollback",
        &["--expect-head-sha256", h2, "--version-sha256", v1],
    );
    assert_eq!(rollback["versionSha256"], v1);
    assert_ne!(rollback["headSha256"], h1);
    assert_ne!(rollback["headSha256"], h2);
    assert_release(&store, &r1, "R1", v1, &temp.0.join("r1-rollback.tomo"));
    assert_release(&store, &r2, "R2", v2, &temp.0.join("r2-rollback.tomo"));
    assert_eq!(raw(&checkout1), raw(&temp.0.join("r1-rollback.tomo")));
    assert_eq!(raw(&checkout2), raw(&temp.0.join("r2-rollback.tomo")));
    let chain = r2["release"]["minutesChain"].as_array().unwrap();
    assert_eq!(chain.len(), 2);
    for (hash, file) in chain.iter().zip([&minutes1, &minutes2]) {
        let object = store.join("objects").join(hash.as_str().unwrap());
        assert_eq!(sha(&raw(&object)), hash.as_str().unwrap());
        assert_eq!(parse(&object), parse(file));
    }

    independent_exchange(&store, &r1, &temp.0.join("independent-r1"));
    independent_exchange(&store, &r2, &temp.0.join("independent-r2"));
    // Corruption negative targets an independent fixture copy, never the
    // actual successful historical release. A verify refusal must not repair
    // it or alter its HEAD.
    let preserved = snapshot(&store);
    let damaged = temp.0.join("damaged-review-store");
    copy_tree(&store, &damaged);
    let asset = r2["release"]["assets"][0]["archiveSha256"]
        .as_str()
        .unwrap();
    let object = damaged.join("objects").join(asset);
    let mut bytes = raw(&object);
    bytes[0] ^= 1;
    fs::write(&object, &bytes).unwrap();
    let damaged_before = snapshot(&damaged);
    review_failure(&damaged, "verify-release", &["--number", "R2"]);
    assert_eq!(snapshot(&damaged), damaged_before);
    assert_eq!(snapshot(&store), preserved);
    assert_eq!(raw(&bundle), original_bytes);
}
