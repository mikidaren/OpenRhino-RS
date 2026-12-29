use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};
// Well-formed independently authored DXF with explicit entity subclasses.
fn mini() -> String {
    let (attrib_owner, table_block_handle, y_scale) = ("20", "30", "-1");
    let mut out = String::new();
    let mut row = |kind: &str, fields: &[(i32, &str)]| {
        use std::fmt::Write;
        writeln!(out, "0\n{kind}").unwrap();
        for &(k, v) in fields {
            writeln!(out, "{k}\n{v}").unwrap();
        }
    };
    row(
        "SECTION",
        &[
            (2, "HEADER"),
            (9, "$ACADVER"),
            (1, "AC1032"),
            (9, "$INSUNITS"),
            (70, "4"),
        ],
    );
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "TABLES")]);
    row(
        "TABLE",
        &[
            (2, "BLOCK_RECORD"),
            (5, "9"),
            (330, "0"),
            (100, "AcDbSymbolTable"),
            (70, "2"),
        ],
    );
    row(
        "BLOCK_RECORD",
        &[
            (5, "20"),
            (330, "9"),
            (100, "AcDbSymbolTableRecord"),
            (100, "AcDbBlockTableRecord"),
            (2, "*Model_Space"),
            (70, "0"),
        ],
    );
    row(
        "BLOCK_RECORD",
        &[
            (5, table_block_handle),
            (330, "9"),
            (100, "AcDbSymbolTableRecord"),
            (100, "AcDbBlockTableRecord"),
            (2, "TEST_SYMBOL"),
            (70, "0"),
        ],
    );
    row("ENDTAB", &[]);
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "BLOCKS")]);
    row(
        "BLOCK",
        &[
            (5, "21"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockBegin"),
            (2, "*Model_Space"),
            (70, "0"),
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (3, "*Model_Space"),
            (1, ""),
        ],
    );
    row(
        "ENDBLK",
        &[
            (5, "22"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockEnd"),
        ],
    );
    row(
        "BLOCK",
        &[
            (5, "31"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockBegin"),
            (2, "TEST_SYMBOL"),
            (70, "2"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (3, "TEST_SYMBOL"),
            (1, ""),
        ],
    );
    row(
        "LINE",
        &[
            (5, "32"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbLine"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (11, "2000"),
            (21, "1000"),
            (31, "0"),
        ],
    );
    row(
        "ARC",
        &[
            (5, "33"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbCircle"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (40, "1000"),
            (100, "AcDbArc"),
            (50, "0"),
            (51, "90"),
        ],
    );
    row(
        "ATTDEF",
        &[
            (5, "34"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (40, "100"),
            (1, "DEFAULT"),
            (100, "AcDbAttributeDefinition"),
            (3, "Identifier"),
            (2, "MARK"),
            (70, "0"),
        ],
    );
    row(
        "ENDBLK",
        &[
            (5, "35"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockEnd"),
        ],
    );
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "ENTITIES")]);
    row(
        "LINE",
        &[
            (5, "40"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbLine"),
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (11, "0"),
            (21, "1000"),
            (31, "0"),
        ],
    );
    row(
        "ELLIPSE",
        &[
            (5, "44"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbEllipse"),
            (10, "2000"),
            (20, "3000"),
            (30, "0"),
            (11, "1000"),
            (21, "0"),
            (31, "0"),
            (40, "0.5"),
            (41, "0.1"),
            (42, "1.5"),
        ],
    );
    row(
        "TEXT",
        &[
            (5, "45"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (40, "100"),
            (1, "Plan note"),
        ],
    );
    row(
        "INSERT",
        &[
            (5, "41"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockReference"),
            (66, "1"),
            (2, "TEST_SYMBOL"),
            (10, "6000"),
            (20, "7000"),
            (30, "0"),
            (41, "1"),
            (42, y_scale),
            (43, "1"),
            (50, "0"),
            (70, "1"),
            (71, "1"),
        ],
    );
    row(
        "ATTRIB",
        &[
            (5, "42"),
            (330, attrib_owner),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "6000"),
            (20, "7000"),
            (30, "0"),
            (40, "100"),
            (1, "K-7"),
            (100, "AcDbAttribute"),
            (2, "MARK"),
            (70, "0"),
        ],
    );
    row(
        "SEQEND",
        &[(5, "43"), (330, "41"), (100, "AcDbEntity"), (8, "0")],
    );
    row("ENDSEC", &[]);
    row("EOF", &[]);
    out
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p =
            std::env::temp_dir().join(format!("dxf-attributed-inspect-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(dir: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .current_dir(dir)
        .args(["kernel", command, "drawing.dxf"])
        .args(args)
        .output()
        .unwrap()
}
fn json_ok(o: &Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn key(v: &Value) -> (u64, u64) {
    (
        v["source_record"].as_u64().unwrap(),
        v["segment"].as_u64().unwrap(),
    )
}
fn reconcile(
    source: &[u8],
    old_count: usize,
    curves: usize,
    admitted: usize,
    omitted: usize,
    arcs: usize,
) {
    let d = Scratch::new();
    let path = d.0.join("drawing.dxf");
    fs::write(&path, source).unwrap();
    let i = run(
        &d.0,
        "dxf-inspect-attributed-review",
        &["--units", "declared"],
    );
    let x = json_ok(&i);
    assert!(i.stdout.len() <= 8 * 1024 * 1024);
    assert_eq!(
        i.stdout,
        run(&d.0, "dxf-inspect-attributed-review", &[]).stdout
    );
    assert_eq!(x["schema"], "tomo.dxf-attributed-inspection/1");
    assert_eq!(
        x["native_geometry_profile"],
        "attributed_insert_cardinal_v1"
    );
    assert_eq!(
        (
            x["inspection_only"].as_bool(),
            x["review_candidate_only"].as_bool(),
            x["complete_drawing"].as_bool(),
            x["project_committed"].as_bool()
        ),
        (Some(true), Some(true), Some(false), Some(false))
    );
    assert!(x.get("source_utf8").is_none() && x.get("checkpoint").is_none());
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    let refused = run(
        &d.0,
        "dxf-inspect-attributed-review",
        &["--out", "never.json"],
    );
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(!d.0.join("never.json").exists());
    let old = json_ok(&run(&d.0, "dxf-inspect-exact", &[]));
    let page = json_ok(&run(&d.0, "dxf-inspect-exact",
        &["--record-offset", "0", "--curve-offset", "0", "--limit", "1"]));
    assert_eq!(page["schema"], "tomo.dxf-exact-inspection-page/1");
    assert_eq!(page["source_record_page"]["eligible"].as_u64().unwrap() as usize,
        old["report"]["source_records"].as_array().unwrap().len());
    assert_eq!(page["curve_page"]["eligible"].as_u64().unwrap() as usize,
        old["report"]["curves"].as_array().unwrap().len());
    assert_eq!(page["report"]["source_records"][0], old["report"]["source_records"][0]);
    assert_eq!(page["report"]["curves"][0], old["report"]["curves"][0]);
    assert_eq!(page["report"]["complete"], old["report"]["complete"]);

    assert_eq!(x["diagnostic"]["profile"], old["profile"]);
    assert_eq!(x["diagnostic"]["inspection_only"], true);
    let report = &x["diagnostic"]["report"];
    let all = report["curves"].as_array().unwrap();
    assert_eq!(all.len(), curves);
    assert_eq!(
        &all[..old_count],
        old["report"]["curves"].as_array().unwrap()
    );
    assert_eq!(report["complete"], false);
    assert_eq!(x["source_audit"]["exact_omitted"], omitted);
    let prepared = json_ok(&run(
        &d.0,
        "dxf-prepare-attributed-review",
        &["--out", "candidate.json"],
    ));
    assert_eq!(prepared["admitted_segments"], admitted);
    assert_eq!(prepared["omitted_session_segments"], 1);
    let bundle: Value =
        serde_json::from_slice(&fs::read(d.0.join("candidate.json")).unwrap()).unwrap();
    assert_eq!(x["source_audit"], bundle["source_audit"]);
    assert_eq!(x["excluded_blocks"], bundle["excluded_blocks"]);
    for k in [
        "source_records",
        "source_insunits",
        "resolved_units",
        "metres_per_source_unit",
        "unreferenced_blocks",
    ] {
        assert_eq!(report[k], bundle[k], "{k}");
    }
    assert_eq!(bundle["source_utf8"].as_str().unwrap().as_bytes(), source);
    let cold = KernelSessionV2::import_checkpoint_json(
        "p4-cli-exact-inspect-cold",
        bundle["checkpoint"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(cold.entities().count(), admitted);
    let by_key: BTreeMap<_, _> = all.iter().map(|c| (key(c), c)).collect();
    assert_eq!(by_key.len(), curves);
    let mut seen = BTreeSet::new();
    let mut arc_count = 0;
    for b in bundle["source_bindings"].as_array().unwrap() {
        let k = key(b);
        assert!(seen.insert(k));
        let c = by_key[&k];
        let row = &report["source_records"][usize::try_from(k.0).unwrap() - 1];
        assert_eq!(b["physical_line"], row["line"]);
        assert_eq!(b["handle"], row["handle"]);
        assert_eq!(b["effective_layer"], row["layer"]);
        let expected: Curve3D = serde_json::from_value(c["curve"].clone()).unwrap();
        let id = EntityIdV2(b["entity"].as_str().unwrap().into());
        let Some(KernelEntityV2::Curve { curve, .. }) = cold.entity(&id) else {
            panic!("source binding does not name a native curve")
        };
        assert_eq!(curve, &expected);
        if let Curve3D::Arc { angles, .. } = curve {
            arc_count += 1;
            assert_eq!(c["domain"], json!({"min":angles.min,"max":angles.max}));
        }
    }
    assert_eq!(arc_count, arcs);
    let rejected = bundle["session_omissions"].as_array().unwrap();
    assert_eq!(rejected.len(), 1);
    let k = key(&rejected[0]);
    assert!(seen.insert(k));
    assert_eq!(by_key[&k]["curve"]["kind"], "ellipse");
    assert_eq!(by_key[&k]["domain"], rejected[0]["domain"]);
    assert_eq!(seen.len(), curves);
    assert_eq!(fs::read(&path).unwrap(), source);
}
#[test]
fn inspect_candidate_matches_cold_checkpoint_default_ci() {
    reconcile(mini().as_bytes(), 2, 4, 3, 4, 1);
}
#[test]
#[ignore = "requires original public EXAV_DXF file"]
fn inspect_candidate_matches_cold_checkpoint_exav() {
    let bytes = fs::read(std::env::var_os("EXAV_DXF").expect("original exav source")).unwrap();
    assert_eq!(bytes.len(), 86949);
    reconcile(&bytes, 442, 495, 494, 67, 7);
}

#[test]
fn inspect_rejects_oversize_input_without_writes() {
    let d = Scratch::new();
    let path = d.0.join("drawing.dxf");
    fs::File::create(&path)
        .unwrap()
        .set_len(2 * 1024 * 1024 + 1)
        .unwrap();
    let r = run(&d.0, "dxf-inspect-attributed-review", &[]);
    assert!(!r.status.success() && r.stdout.is_empty());
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    assert_eq!(fs::metadata(path).unwrap().len(), 2 * 1024 * 1024 + 1);
}

#[test]
fn source_page_packet_keeps_every_native_geometry_and_label_page_equal() {
    use sha2::{Digest, Sha256};
    fn digest(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|v| format!("{v:02x}")).collect()
    }
    let d = Scratch::new();
    let source = mini();
    let pin = digest(source.as_bytes());
    fs::write(d.0.join("drawing.dxf"), &source).unwrap();
    let result = json_ok(&run(&d.0, "dxf-prepare-source-pages",
        &["--out", "pages", "--limit", "2", "--expect-source-sha256", &pin]));
    let root = d.0.join("pages");
    let index = fs::read(root.join("index.json")).unwrap();
    assert_eq!(result["index_sha256"], digest(&index));
    let index: Value = serde_json::from_slice(&index).unwrap();
    assert_eq!(index["source_sha256"], pin);
    let mut totals = [0u64; 3];
    for p in index["geometry_pages"].as_array().unwrap() {
        let bytes = fs::read(root.join(p["relative_path"].as_str().unwrap())).unwrap();
        assert_eq!(p["sha256"], digest(&bytes));
        let page: Value = serde_json::from_slice(&bytes).unwrap();
        let legacy = json_ok(&run(&d.0, "dxf-inspect-exact", &["--limit","2",
            "--record-offset", &p["record_offset"].to_string(),
            "--curve-offset", &p["curve_offset"].to_string()]));
        assert_eq!(page, legacy);
        totals[0] += page["source_record_page"]["returned"].as_u64().unwrap();
        totals[1] += page["curve_page"]["returned"].as_u64().unwrap();
    }
    for p in index["label_pages"].as_array().unwrap() {
        let bytes = fs::read(root.join(p["relative_path"].as_str().unwrap())).unwrap();
        assert_eq!(p["sha256"], digest(&bytes));
        let page: Value = serde_json::from_slice(&bytes).unwrap();
        let legacy = json_ok(&run(&d.0, "dxf-label-locators", &["--limit","2",
            "--offset", &p["offset"].to_string()]));
        assert_eq!(page, legacy);
        totals[2] += page["rows"].as_array().unwrap().len() as u64;
    }
    for (count, name) in totals.into_iter().zip(["source_record_count","curve_count","label_count"]) {
        assert_eq!(index[name], count);
        assert!(count > 0);
    }
    assert_eq!(fs::read(d.0.join("drawing.dxf")).unwrap(), source.as_bytes());
    let again=json_ok(&run(&d.0,"dxf-prepare-source-pages",&["--out","repeat","--limit","2","--expect-source-sha256",&pin]));
    assert_eq!(again,result);
    for file in fs::read_dir(&root).unwrap() {
        let file=file.unwrap();
        assert_eq!(fs::read(file.path()).unwrap(),fs::read(d.0.join("repeat").join(file.file_name())).unwrap());
    }
}

#[test]
fn source_only_packet_expands_valid_ordinary_attributed_insert_but_not_strict_profile() {
    let d=Scratch::new();
    let source=mini();
    fs::write(d.0.join("drawing.dxf"),&source).unwrap();
    let strict=json_ok(&run(&d.0,"dxf-inspect-exact",&["--limit","256"]));
    let result=json_ok(&run(&d.0,"dxf-prepare-source-pages",&["--out","source-pages","--include-ordinary-attributed"]));
    let index:Value=serde_json::from_slice(&fs::read(d.0.join("source-pages/index.json")).unwrap()).unwrap();
    assert_eq!(index["source_occurrence_geometry"],true);
    assert_eq!(result["profile"],"source_occurrence_geometry");
    assert!(index["curve_count"].as_u64().unwrap()>strict["curve_page"]["eligible"].as_u64().unwrap());
    let p:&Value=&index["geometry_pages"][0];
    let page:Value=serde_json::from_slice(&fs::read(d.0.join("source-pages").join(p["relative_path"].as_str().unwrap())).unwrap()).unwrap();
    assert_eq!(page["profile"],"source_occurrence_geometry");
    let rows=page["report"]["source_records"].as_array().unwrap();
    assert!(rows.iter().any(|r|r["kind"]=="INSERT" && r["source_only_attributed_occurrence_expanded"]==true));
    assert!(rows.iter().any(|r|r["kind"]=="ATTRIB" && r["disposition"]=="omitted"));
    assert!(rows.iter().any(|r|r["kind"]=="ATTDEF" && r["disposition"]=="omitted"));
    let strict_after=json_ok(&run(&d.0,"dxf-inspect-exact",&["--limit","256"]));
    assert_eq!(strict_after,strict);
    assert_eq!(fs::read(d.0.join("drawing.dxf")).unwrap(),source.as_bytes());
    let again=json_ok(&run(&d.0,"dxf-prepare-source-pages",&["--out","source-repeat","--include-ordinary-attributed"]));
    assert_eq!(again,result);
    for file in fs::read_dir(d.0.join("source-pages")).unwrap() {
        let file=file.unwrap();
        assert_eq!(fs::read(file.path()).unwrap(),fs::read(d.0.join("source-repeat").join(file.file_name())).unwrap());
    }
}

#[test]
fn source_only_seqend_same_verified_container_owner_is_bound() {
    let d=Scratch::new();
    let source=mini();
    let original="0\nSEQEND\n5\n43\n330\n41\n";
    assert!(source.contains(original));
    let source=source.replace(original,"0\nSEQEND\n5\n43\n330\n20\n");
    fs::write(d.0.join("drawing.dxf"),&source).unwrap();
    let out=json_ok(&run(&d.0,"dxf-prepare-source-pages",&["--out","source-pages","--include-ordinary-attributed"]));
    assert_eq!(out["source_occurrence_geometry"],true);
    let page:Value=serde_json::from_slice(&fs::read(d.0.join("source-pages/geometry-000000.json")).unwrap()).unwrap();
    assert!(page["report"]["source_records"].as_array().unwrap().iter().any(|r|
        r["source_only_attributed_occurrence_expanded"]==true &&
        r["source_attribute_sequence_owner_basis"]=="same_verified_block_record_owner"));
    let labels:Value=serde_json::from_slice(&fs::read(d.0.join("source-pages/labels-000000.json")).unwrap()).unwrap();
    assert!(labels["rows"].as_array().unwrap().iter().any(|r| r["kind"]=="ATTRIB"
        && r["source_attribute_sequence_owner_basis"]=="same_verified_block_record_owner"
        && r["attribute_binding"]=="ordered_source_attribute_sequence"));
    let strict=json_ok(&run(&d.0,"dxf-inspect-exact",&["--limit","256"]));
    assert!(strict["report"]["source_records"].as_array().unwrap().iter().any(|r|r["kind"]=="INSERT"&&r["disposition"]=="omitted"));
    // The same physical chain with an unrelated owner is not promoted.
    let wrong=source.replace("0\nSEQEND\n5\n43\n330\n20\n","0\nSEQEND\n5\n43\n330\n30\n");
    fs::write(d.0.join("drawing.dxf"),&wrong).unwrap();
    json_ok(&run(&d.0,"dxf-prepare-source-pages",&["--out","wrong-pages","--include-ordinary-attributed"]));
    let page:Value=serde_json::from_slice(&fs::read(d.0.join("wrong-pages/geometry-000000.json")).unwrap()).unwrap();
    assert!(!page["report"]["source_records"].as_array().unwrap().iter().any(|r|r["source_only_attributed_occurrence_expanded"]==true));
}
