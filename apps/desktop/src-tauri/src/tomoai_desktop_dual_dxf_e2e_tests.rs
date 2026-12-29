//! Real embedded host with the pinned native carrier, not a fabricated
//! model-provider result. Synthetic paired drawing authored in the upstream
//! public regression (TOMOAI 73439ab, tests/dxf_reconstruct_case.rs).
use super::*;
use crate::kernel_session_v2_host::{NativeExactProjectId, NativeExactProjectRoot};

fn make_drawing(reference: bool) -> Vec<u8> {
    let mut s=String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n9\n");
    for layer in [
        "GRID",
        "G-SHET-NAME",
        "COLU",
        "LEVEL",
        "A-WALL",
        "A-DOOR",
        "A-WINDOW",
        "TABLE",
        "ELEV",
    ] {
        s.push_str(&format!(
            "0\nLAYER\n2\n{layer}\n70\n0\n62\n7\n6\nCONTINUOUS\n"
        ));
    }
    s.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let mut id = 100;
    let map = |p: [i64; 2], offset: i64| {
        if reference {
            [p[0] + offset, p[1]]
        } else {
            [-p[1] + 25000, p[0] + 18000]
        }
    };
    let offsets: Vec<i64> = if reference { vec![0, 30000] } else { vec![0] };
    for offset in offsets {
        for (a, b, label, lpos) in [
            ([0, -1000], [0, 11000], "1", [0, -1300]),
            ([3000, -1000], [3000, 11000], "2", [3000, -1300]),
            ([7000, -1000], [7000, 11000], "3", [7000, -1300]),
            ([-1000, 0], [8000, 0], "A", [-1300, 0]),
            ([-1000, 4000], [8000, 4000], "B", [-1300, 4000]),
            ([-1000, 10000], [8000, 10000], "C", [-1300, 10000]),
        ] {
            let a = map(a, offset);
            let b = map(b, offset);
            s.push_str(&format!(
                "0\nLINE\n5\n{id:X}\n8\nGRID\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
                a[0], a[1], b[0], b[1]
            ));
            id += 1;
            {
                let p = map(lpos, offset);
                s.push_str(&format!(
                    "0\nTEXT\n5\n{id:X}\n8\nGRID\n10\n{}\n20\n{}\n30\n0\n40\n200\n1\n{label}\n",
                    p[0], p[1]
                ));
                id += 1
            }
        }
        let p = map([3000, -2000], offset);
        let title = if reference && offset == 0 {
            "FIRST FLOOR PLAN"
        } else if reference {
            "SECOND FLOOR PLAN"
        } else {
            "FIRST FLOOR COLUMN PLAN"
        };
        s.push_str(&format!(
            "0\nTEXT\n5\n{id:X}\n8\nG-SHET-NAME\n10\n{}\n20\n{}\n30\n0\n40\n200\n1\n{title}\n",
            p[0], p[1]
        ));
        id += 1;
    }
    if !reference {
        // This is independent native source text, never inferred from body bounds.
        for (raw, x, y) in [
            ("Structural level schedule", 41000, -1500),
            ("Main storey number", 40000, 0),
            ("Elevation (m)", 42000, 0),
            ("Structural datum", 42000, 400),
            ("Storey height (m)", 44000, 0),
            ("-0.20", 41500, 1000),
            ("1", 40000, 1500),
            ("2.70", 43500, 1500),
            ("2.50", 41500, 2000),
            ("2", 40000, 2500),
            ("2.8", 43500, 2500),
            ("5.30", 41500, 3000),
        ] {
            s.push_str(&format!(
                "0\nTEXT\n5\n{id:X}\n8\nLEVEL\n10\n{x}\n20\n{y}\n30\n0\n40\n200\n1\n{raw}\n"
            ));
            id += 1;
        }
        for i in 0..6i64 {
            let x = (i % 8) * 750 + 100;
            let y = (i / 8) * 1300 + 100;
            let size = if i == 40 { 100 } else { 100 + i * 10 };
            s.push_str(&format!(
                "0\nLWPOLYLINE\n5\n{id:X}\n8\nCOLU\n90\n4\n70\n1\n"
            ));
            id += 1;
            if i == 0 {
                s.push_str("43\n20\n");
            }
            for p in [[x, y], [x + size, y], [x + size, y + 100], [x, y + 100]] {
                let p = map(p, 0);
                s.push_str(&format!("10\n{}\n20\n{}\n", p[0], p[1]));
            }
        }
    }
    if reference {
        // Independent two source elevation-marker columns and actual scheduled
        // wall jamb gap. All dimensions are authored drawing evidence.
        for x in [48000, 53000] {
            for (raw, z) in [
                ("0.000 (first floor)", 0),
                ("2.700 (second floor)", 2700),
                ("5.500 (roof)", 5500),
            ] {
                s.push_str(&format!(
                    "0\nTEXT\n5\n{id:X}\n8\nELEV\n10\n{x}\n20\n{}\n30\n0\n40\n120\n1\n{raw}\n",
                    10000 + z
                ));
                id += 1;
            }
        }
        for (a, b, l) in [
            ([500, 1000], [1800, 1000], "A-WALL"),
            ([1800, 1000], [1800, 1200], "A-WALL"),
            ([1800, 1200], [500, 1200], "A-WALL"),
            ([500, 1200], [500, 1000], "A-WALL"),
            ([2700, 1000], [4500, 1000], "A-WALL"),
            ([4500, 1000], [4500, 1200], "A-WALL"),
            ([4500, 1200], [2700, 1200], "A-WALL"),
            ([2700, 1200], [2700, 1000], "A-WALL"),
            // Separate window gap with actual jambs and a scheduled width.
            // Its sill is deliberately not present in the source.
            ([500, 3000], [1800, 3000], "A-WALL"),
            ([1800, 3000], [1800, 3200], "A-WALL"),
            ([1800, 3200], [500, 3200], "A-WALL"),
            ([500, 3200], [500, 3000], "A-WALL"),
            ([3000, 3000], [4500, 3000], "A-WALL"),
            ([4500, 3000], [4500, 3200], "A-WALL"),
            ([4500, 3200], [3000, 3200], "A-WALL"),
            ([3000, 3200], [3000, 3000], "A-WALL"),
            ([1800, 3100], [3000, 3100], "A-WINDOW"),
            ([10700, 6700], [14300, 6700], "TABLE"),
            ([10700, 6000], [14300, 6000], "TABLE"),
            ([10700, 5300], [14300, 5300], "TABLE"),
        ] {
            s.push_str(&format!(
                "0\nLINE\n5\n{id:X}\n8\n{l}\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
                a[0], a[1], b[0], b[1]
            ));
            id += 1;
        }
        for (xy, raw, l) in [
            ([2250, 1100], "D1", "A-DOOR"),
            ([2400, 3100], "W1", "A-WINDOW"),
            ([11000, 7000], "TYPE", "TABLE"),
            ([12000, 7000], "MARK", "TABLE"),
            ([13000, 7000], "OPENING SIZE", "TABLE"),
            ([13500, 7000], "(mm)", "TABLE"),
            ([11000, 6300], "DOOR", "TABLE"),
            ([12000, 6300], "D1", "TABLE"),
            ([13000, 6300], "900x2100", "TABLE"),
            ([11000, 5600], "WINDOW", "TABLE"),
            ([12000, 5600], "W1", "TABLE"),
            ([13000, 5600], "1200x1100", "TABLE"),
        ] {
            s.push_str(&format!(
                "0\nTEXT\n5\n{id:X}\n8\n{l}\n10\n{}\n20\n{}\n30\n0\n40\n100\n1\n{raw}\n",
                xy[0], xy[1]
            ));
            id += 1;
        }
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s.into_bytes()
}

fn live(kernel: &NativeKernelSessionV2, document: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(document);
    run(kernel, req)
}

fn checkpoint(kernel: &NativeKernelSessionV2, document: &str, revision: u64) -> String {
    live(kernel, document, json!({"op":"checkpoint","expectedRevision":revision}))
        ["result"]["archive"].as_str().unwrap().to_owned()
}

fn read(kernel: &NativeKernelSessionV2, document: &str, revision: u64) -> Value {
    live(kernel, document, json!({"op":"read","expectedRevision":revision,"chordTolerance":0.001}))["result"].clone()
}

fn parse_file(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn real_cli(native: &Path, arguments: &[&std::ffi::OsStr]) -> Value {
    let output=std::process::Command::new(native).args(arguments).output().unwrap();
    assert!(output.status.success(),"actual native CLI failed: {}\n{}",String::from_utf8_lossy(&output.stdout),String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn mapped_ifc(native:&Path, root:&Path, formal:&Path, revision:u64, mapping:&Value,
    cutter_batch:Option<&Value>, name:&str)->Value {
    // The original receipt graph/UUIDs remain unchanged. Only the revision
    // changes when using the owner's checkpoint; linked cutters, if any, are
    // applied from the original source-bound cutter command to an isolated
    // exchange copy, not to the formal document.
    let mut manifest=mapping.clone();
    let mut cp=formal.to_path_buf();
    let mut mapped_rev=revision;
    if let Some(original)=cutter_batch {
        let mut batch=original.clone();
        batch["expected_revision"]=json!(revision);
        let batch_path=root.join(format!("{name}-cutter-batch.json"));
        fs::write(&batch_path,serde_json::to_vec_pretty(&batch).unwrap()).unwrap();
        let next=root.join(format!("{name}-exchange.checkpoint.json"));
        let receipt=real_cli(native,&["kernel".as_ref(),"apply".as_ref(),"--checkpoint-in".as_ref(),
            cp.as_os_str(),"--commands".as_ref(),batch_path.as_os_str(),"--checkpoint-out".as_ref(),next.as_os_str()]);
        mapped_rev=revision+batch["commands"].as_array().unwrap().len() as u64;
        assert_eq!(receipt["revision"],mapped_rev);
        cp=next;
    }
    manifest["expected_revision"]=json!(mapped_rev);
    let pinned=root.join(format!("{name}-mapping.json"));
    fs::write(&pinned,serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    let ifc=root.join(format!("{name}.ifc"));
    let receipt=real_cli(native,&["ifc".as_ref(),"export-model".as_ref(),cp.as_os_str(),
        "--mapping".as_ref(),pinned.as_os_str(),"--out".as_ref(),ifc.as_os_str()]);
    assert_eq!(receipt["complete_scene_export"],true,"{receipt}");
    assert_eq!(receipt["logical_openings"],json!(manifest["logical_openings"].as_array().cloned().unwrap_or_default()));
    let bytes=fs::read(&ifc).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("FILE_SCHEMA(('IFC4'))") ||
        String::from_utf8_lossy(&bytes).contains("FILE_SCHEMA (('IFC4'))"));
    fs::write(root.join(format!("{name}-export-receipt.json")),serde_json::to_vec_pretty(&receipt).unwrap()).unwrap();
    let bundle=root.join(format!("{name}-factorized.json"));
    let imported=real_cli(native,&["ifc".as_ref(),"import-factorized".as_ref(),ifc.as_os_str(),"--out".as_ref(),bundle.as_os_str()]);
    assert_eq!(imported["factorized_native_blocks"],true);
    assert_eq!(imported["logical_product_count"],receipt["logical_product_count"]);
    let opening_count=manifest["logical_openings"].as_array().map_or(0,Vec::len);
    assert_eq!(imported["verified_opening_count"],opening_count);
    let cold_checkpoint=root.join(format!("{name}-ifc-cold.checkpoint.json"));
    let cold=real_cli(native,&["ifc".as_ref(),"factorized-checkpoint".as_ref(),bundle.as_os_str(),
        "--out".as_ref(),cold_checkpoint.as_os_str()]);
    assert_eq!(cold["native_checkpoint_cold_verified"],true);
    fs::write(root.join(format!("{name}-factorized-receipt.json")),serde_json::to_vec_pretty(&imported).unwrap()).unwrap();
    json!({"ifc_sha256":digest(&bytes),"ifc_bytes":bytes.len(),"logical_products":imported["logical_product_count"],
        "verified_openings":imported["verified_opening_count"],"native_parts":receipt["native_part_count"],
        "verified_factorized_native_checkpoint":true})
}

// Independent f64 native boundary checks for translated planar members.
// The strict root writer certifies the complete native chart readback, but
// this integration test also checks the actual source/imported B-Rep records
// and their IDs, rather than relying on rounded Three.js display positions.
fn verify_chart_boundary(original:&tomo_nurbs::brep::v2::BrepBodyV2, exported:&tomo_nurbs::brep::v2::BrepBodyV2) {
    use tomo_nurbs::brep::v2::{Curve3D, Surface3D};
    const TOL:f64=1e-9;
    assert_eq!(original.id,exported.id);
    assert_eq!(original.schema,exported.schema);
    assert_eq!(original.shells,exported.shells);
    assert_eq!(original.loops,exported.loops);
    assert_eq!(original.vertices.len(),exported.vertices.len());
    assert_eq!(original.edges.len(),exported.edges.len());
    assert_eq!(original.faces.len(),exported.faces.len());
    assert_eq!(original.coedges.len(),exported.coedges.len());
    for (a,b) in original.vertices.iter().zip(&exported.vertices) {
        assert_eq!(a.id,b.id);
        let ap=original.placement.world_point(a.position).unwrap();
        let bp=exported.placement.world_point(b.position).unwrap();
        assert!(ap.distance(bp)<=TOL,"world vertex changed: {}",a.id.0);
    }
    for (a,b) in original.edges.iter().zip(&exported.edges) {
        assert_eq!((&a.id,&a.start,&a.end),(&b.id,&b.start,&b.end));
        let (Curve3D::Line{start:as_,end:ae},Curve3D::Line{start:bs,end:be})=(&a.curve,&b.curve)
            else {panic!("fixture's certified translated body edge was not linear")};
        // Compare the actual bounded edge points, not untrimmed support
        // endpoints, since an exact UV/parameter chart can be re-expressed.
        for fraction in [0.,0.5,1.] {
            let at=a.domain.min+(a.domain.max-a.domain.min)*fraction;
            let bt=b.domain.min+(b.domain.max-b.domain.min)*fraction;
            let ap=original.placement.world_point(*as_+(*ae-*as_)*at).unwrap();
            let bp=exported.placement.world_point(*bs+(*be-*bs)*bt).unwrap();
            assert!(ap.distance(bp)<=TOL,"world edge changed: {}",a.id.0);
        }
    }
    for (a,b) in original.coedges.iter().zip(&exported.coedges) {
        assert_eq!((&a.id,&a.edge,&a.twin,a.orientation),(&b.id,&b.edge,&b.twin,b.orientation));
    }
    for (a,b) in original.faces.iter().zip(&exported.faces) {
        assert_eq!((&a.id,&a.outer_loop,&a.inner_loops,a.orientation),
            (&b.id,&b.outer_loop,&b.inner_loops,b.orientation));
        let (Surface3D::Plane{frame:af},Surface3D::Plane{frame:bf})=(&a.surface,&b.surface)
            else {panic!("fixture's certified translated body face was not planar")};
        let an=original.placement.world_vector(af.normal).unwrap();
        let bn=exported.placement.world_vector(bf.normal).unwrap();
        let ap=original.placement.world_point(af.origin).unwrap();
        let bp=exported.placement.world_point(bf.origin).unwrap();
        assert!(an.distance(bn)<=TOL);
        assert!((ap-bp).dot(an).abs()<=TOL,"native face supporting plane changed: {}",a.id.0);
    }
}

fn verify_native_3dm_charts(original:&str,readback:&str,normalized:&mut Value,
    imported_graph:&Value,mapping:&[Value]) -> Vec<Value> {
    use tomo_nurbs::brep::v2::{session::KernelSessionV2,session_document::DocumentGeometryV2};
    let source=KernelSessionV2::import_checkpoint_json("source-chart-proof",original).unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("cold-chart-proof",readback).unwrap();
    let source_graph=source.document_graph().unwrap();
    let cold_graph=cold.document_graph().unwrap();
    let mut expected=source_graph.clone();
    // Names and order have already been verified against explicit exchange
    // receipt maps. Apply those exact changes to the native expected graph.
    expected.layers=serde_json::from_value(normalized["layers"].clone()).unwrap();
    expected.groups=serde_json::from_value(normalized["groups"].clone()).unwrap();
    expected.definitions=serde_json::from_value(normalized["definitions"].clone()).unwrap();
    expected.source_omissions=cold_graph.source_omissions.clone();
    let mut mapped=std::collections::BTreeSet::new();
    let mut entity_hashes=Vec::new();
    // The actual native cold geometry, not a hardcoded fixture count, is the
    // independent expected set. Every changed definition must be mapped and
    // every unlisted definition must remain exactly equal.
    let expected_changed=source_graph.objects.iter().filter_map(|original| {
        let DocumentGeometryV2::DefinitionEntity{..}=&original.geometry else {return None;};
        let imported=cold_graph.objects.iter().find(|row|row.id==original.id).expect("cold 3DM definition object identity");
        (original.geometry!=imported.geometry).then_some(original.id.0.as_str())
    }).collect::<std::collections::BTreeSet<_>>();
    assert!(!expected_changed.is_empty());
    assert_eq!(mapping.len(),expected_changed.len());
    for row in mapping {
        let id=row["objectId"].as_str().unwrap();
        assert!(mapped.insert(id));
        let a=source_graph.objects.iter().find(|o|o.id.0==id).unwrap();
        let b=cold_graph.objects.iter().find(|o|o.id.0==id).unwrap();
        let (DocumentGeometryV2::DefinitionEntity{entity:old},DocumentGeometryV2::DefinitionEntity{entity:new})=(&a.geometry,&b.geometry)
            else {panic!("mapped member no longer belongs to its actual definition")};
        assert_eq!(old.id(),new.id());
        assert_eq!(row["entityId"],old.id().0);
        assert_eq!(row["exactNativeRootRoundtripVerified"],true);
        let old_sha=digest(&serde_json::to_vec(old.as_ref()).unwrap());
        let new_sha=digest(&serde_json::to_vec(new.as_ref()).unwrap());
        assert_ne!(old_sha,new_sha);
        entity_hashes.push(json!({"objectId":id,"originalEntitySha256":old_sha,"exportedEntitySha256":new_sha}));
        assert_ne!(old,new);
        let original_body=old.body().unwrap();
        let exported_body=new.body().unwrap();
        assert_eq!(row["originalPlacement"],json!(original_body.placement));
        assert_eq!(row["exportedPlacement"],json!(exported_body.placement));
        verify_chart_boundary(original_body,exported_body);
        expected.objects.iter_mut().find(|o|o.id.0==id).unwrap().geometry=b.geometry.clone();
        // Render chart coordinates can differ; this substitution is only
        // for a member whose actual native boundary and IDs passed above.
        let imported_view=imported_graph["definitionViews"].as_array().unwrap().iter()
            .find(|view|view["objectId"]==id).unwrap();
        let expected_view=normalized["definitionViews"].as_array_mut().unwrap().iter_mut()
            .find(|view|view["objectId"]==id).unwrap();
        assert_eq!(imported_view["definitionId"],expected_view["definitionId"]);
        assert_eq!(imported_view["view"]["entityId"],expected_view["view"]["entityId"]);
        for field in ["indices","triangleFaceIds","edgeSegmentIds"] {
            assert_eq!(imported_view["view"]["display"][field],expected_view["view"]["display"][field]);
        }
        for field in ["positions","normals","edges","topologyVertices"] {
            assert_eq!(imported_view["view"]["display"][field].as_array().unwrap().len(),
                expected_view["view"]["display"][field].as_array().unwrap().len());
        }
        *expected_view=imported_view.clone();
    }
    // This compares actual native geometry values (including every unmapped
    // member) and all document metadata, not just rendering counts.
    assert_eq!(mapped,expected_changed);
    assert_eq!(cold_graph,&expected);
    assert!(source.entities().eq(cold.entities()));
    entity_hashes
}

#[test]
#[ignore = "pinned real native carrier and curl required; explicit offline fallback only"]
fn actual_paired_dxf_desktop_local_fallback_apply_save_exchange() {
    let path = |key| PathBuf::from(std::env::var_os(key).expect(key));
    let native = path("TOMOAI_HOST_TEST_NATIVE");
    let native_pin = std::env::var("TOMOAI_HOST_TEST_NATIVE_SHA").unwrap();
    let curl = path("TOMOAI_HOST_TEST_CURL");
    let curl_pin = std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap();
    let root = path("TOMOAI_DUAL_DXF_TEST_ROOT");
    assert!(root.is_absolute() && !root.exists());
    fs::create_dir(&root).unwrap();
    let host = TomoAiDesktopHost::new(&root).unwrap();
    // Even if a developer machine has provider credentials, the only
    // configured provider address is loopback, and the instruction is offline.
    let config=json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":native_pin,"curl":curl,"curlSha256":curl_pin,
        "builderProvider":"local:1","builderModel":"fixture","supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null});
    private_file(&root.join("tomoai/runtime.json"), &serde_json::to_vec(&config).unwrap()).unwrap();
    assert_eq!(host.config()["configured"],true);
    let architecture = make_drawing(true);
    let structure = make_drawing(false);
    let attach=|name:&str, bytes:&[u8]| host.attach(AttachRequest{
        name:name.into(),kind:AttachmentKind::Dxf,base64:STANDARD.encode(bytes)
    }).unwrap();
    let a=attach("owner-a.dxf", &architecture);
    let b=attach("owner-b.dxf", &structure);
    let kernel=NativeKernelSessionV2::default();
    let doc="paired-owner";
    live(&kernel,doc,json!({"op":"open"}));
    let before=checkpoint(&kernel,doc,0);
    let source=AgentSource {document_id:doc.into(),revision:0,selection_ids:vec![],selection_version:None,plane_version:None};
    let prompt="Offline only. Build an editable architectural model from these two drawings. Architectural DXF origin: (0, 0) mm. Positive X from axis 1 to axis 3, spacing 7 m. Positive Y from axis A to axis C, spacing 10 m. First floor plan. Ground finished floor elevation: 0 m.";
    let launch=host.start_dxf_case(&kernel,serde_json::from_value(json!({
        "architectureId":a["id"],"structureId":b["id"],"sharedUnits":"mm","allowLocalFallback":true,
        "start":{"prompt":prompt,"source":source,
            "settings":{"mode":"quick","scope":"project","builder":"local:1:fixture","supervisor":"","totalTokens":200000,"timeSeconds":180,"iterations":1},
            "grants":{"text":true,"derivedText":true,"images":false,"publicResearch":false,"supervisorReview":false},
            "attachments":[{"id":b["id"],"name":b["name"],"kind":"dxf"},{"id":a["id"],"name":a["name"],"kind":"dxf"}]}
    })).unwrap()).unwrap();
    let run_id=launch["id"].as_str().unwrap();
    let run_root=root.join("tomoai/runs").join(run_id);
    assert_eq!(launch["applyAvailable"],false);
    assert_eq!(launch["dxfCaseProgress"]["state"],"source_case_ready");
    assert_eq!(fs::read(run_root.join("case/input/architecture.dxf")).unwrap(),architecture);
    assert_eq!(fs::read(run_root.join("case/input/structure.dxf")).unwrap(),structure);
    // Read both real source overlays during the independent running worker.
    let references=host.read_dxf_case_reference(a["id"].as_str().unwrap(),b["id"].as_str().unwrap(),Some("mm")).unwrap();
    assert_eq!(references["schema"],"tomoai.native-dxf-case-reference/1");
    assert_eq!(references["references"].as_array().unwrap().len(),2);
    assert_eq!(references["source_unchanged"],true);
    assert_eq!(references["provider_calls"],0);
    assert_eq!(references["project_writes"],0);
    assert_eq!(checkpoint(&kernel,doc,0),before);
    fs::write(root.join("paired-references.json"),serde_json::to_vec_pretty(&references).unwrap()).unwrap();
    let deadline=Instant::now()+Duration::from_secs(240);
    let mut observations=vec![launch.clone()];
    let mut running_stage_read=false;
    let terminal=loop {
        let status=host.status(&kernel,run_id).unwrap();
        if !running_stage_read && status["state"]=="running" {
            if let Some(stage)=status["dxfCaseProgress"]["stages"].as_array().into_iter().flatten()
                .find(|row|row["state"]=="completed" && row["stage"]=="vertical-append") {
                let id=stage["stage"].as_str().unwrap();
                let bytes=host.read_dxf_case_stage_viewport(&kernel,run_id,id).unwrap();
                let actual:Value=serde_json::from_slice(&bytes).unwrap();
                assert_eq!(actual["stageId"],id);
                assert_eq!(actual["projectWriteAuthorized"],false);
                assert_eq!(checkpoint(&kernel,doc,0),before);
                fs::write(root.join("running-stage-native-viewport.json"),&bytes).unwrap();
                running_stage_read=true;
            }
        }
        if observations.last()!=Some(&status){observations.push(status.clone());}
        if status["state"]!="running"{break status;}
        assert!(Instant::now()<deadline,"actual worker deadline: {status}");
        thread::sleep(Duration::from_millis(150));
    };
    fs::write(root.join("actual-case-progress.json"),serde_json::to_vec_pretty(&observations).unwrap()).unwrap();
    assert_eq!(terminal["state"],"preview","{terminal}");
    assert_eq!(terminal["nativeStatus"],"isolated_native_draft_verified");
    assert_eq!(terminal["providerBoundaryAttempts"],0);
    assert_eq!(terminal["actualRemoteModelCalls"],0);
    assert_eq!(terminal["providerMode"],"local_only");
    assert_eq!(terminal["appendEligible"],true);
    assert!(terminal["dxfCaseProgress"]["completedStages"].as_u64().unwrap_or(0)>0);
    assert_eq!(checkpoint(&kernel,doc,0),before);

    let agent_receipt_path=fs::read_dir(&run_root).unwrap().filter_map(Result::ok)
        .map(|e|e.path()).find(|p|p.file_name().unwrap().to_string_lossy().starts_with("case-agent-receipt-"))
        .expect("native case agent receipt");
    let case_receipt=parse_file(&agent_receipt_path);
    assert_eq!(case_receipt["state"],"explicit_local_deterministic_fallback");
    let summary=&case_receipt["case_status"]["case_summary"];
    // Select an actually reported intermediate cumulative native stage.
    // The stage can complete between polls; the recorded stage is still
    // bound to the live run and original formal revision before confirmation.
    let (stage_row, stage_receipt)=summary["stages"].as_array().unwrap().iter()
        .filter(|row|row["state"]=="completed")
        .filter_map(|row|{
            let path=PathBuf::from(row["receipt_path"].as_str()?);
            assert!(path.starts_with(&run_root));
            let payload=parse_file(&path);
            (payload["schema"]=="tomoai.dxf-progressive-component-draft/1").then_some((row,payload))
        }).find(|(row,_)| row["stage"].as_str().is_some_and(|name|
            name=="vertical-append"||name.starts_with("append-envelope-")||name.starts_with("wall-hosts-append")))
        .expect("actual intermediate cumulative component stage");
    let stage_id=stage_row["stage"].as_str().unwrap();
    let stage_view:Value=serde_json::from_slice(&host.read_dxf_case_stage_viewport(&kernel,run_id,stage_id).unwrap()).unwrap();
    assert_eq!(stage_view["schema"],"tomoai.dxf-case-native-viewport/1");
    assert_eq!(stage_view["stageId"],stage_id);
    assert_eq!(stage_view["receiptSha256"],stage_row["receipt_sha256"]);
    assert_eq!(stage_view["checkpointSha256"],stage_receipt["native_checkpoint_sha256"]);
    assert_eq!(stage_view["revision"],stage_receipt["native_revision"]);
    assert_eq!(stage_view["projectWriteAuthorized"],false);
    assert!(stage_view["viewport"].is_object());
    assert_eq!(checkpoint(&kernel,doc,0),before);
    fs::write(root.join("actual-native-stage-preview.json"),serde_json::to_vec_pretty(&stage_view).unwrap()).unwrap();

    let preview=host.preview(&kernel,run_id).unwrap();
    assert!(preview["pngBase64"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(preview["applyAvailable"],false);
    let vp=&preview["viewportPreview"];
    let manifest_objects=vp["addedRootObjectIds"].as_array().unwrap();
    let manifest_instances=vp["addedRootInstanceIds"].as_array().unwrap();
    assert!(!manifest_objects.is_empty()||!manifest_instances.is_empty());
    assert_eq!(vp["read"]["revision"],0);
    let graph=&vp["read"]["result"]["documentGraph"];
    assert_eq!(graph["status"],"ready");
    let display=graph["definitionViews"].as_array().unwrap();
    assert!(!display.is_empty());
    assert!(display.iter().all(|v|v["view"]["display"]["status"]=="ready"));
    let review_id=preview["reviewId"].as_str().unwrap().to_owned();
    assert!(host.apply(&kernel,ConfirmRequest{id:review_id.clone(),source:source.clone()}).is_err());
    assert_eq!(host.preview_review(&kernel,run_id,Some(AppendReviewRequest{
        source:source.clone(),review_id:Some(review_id.clone()),roots:None,painted:true
    })).unwrap()["applyAvailable"],true);
    assert_eq!(checkpoint(&kernel,doc,0),before);
    let applied=host.apply(&kernel,ConfirmRequest{id:review_id.clone(),source:source.clone()}).unwrap();
    assert_eq!(applied["kernelReply"]["revision"],1);
    assert!(host.apply(&kernel,ConfirmRequest{id:review_id,source}).is_err());
    let committed=read(&kernel,doc,1);
    assert_eq!(committed["documentGraph"], *graph);
    assert_eq!(committed["undoDepth"],1);
    let formal=checkpoint(&kernel,doc,1);
    fs::write(root.join("formal-checkpoint.json"),&formal).unwrap();

    // Use the actual independently retained case receipt (not an invented
    // imported IFC mapping). Validate source checkpoint, original mapping and
    // IFC bytes before rebinding that exact mapping to the formal checkpoint.
    let native_head=&summary["native_head"];
    let head_path=PathBuf::from(native_head["checkpoint_path"].as_str().unwrap());
    assert!(head_path.starts_with(&run_root));
    let head_bytes=fs::read(&head_path).unwrap();
    assert_eq!(digest(&head_bytes),native_head["checkpoint_sha256"].as_str().unwrap());
    let head_registry=NativeKernelSessionV2::default();
    let imported_head=live(&head_registry,"case-head",json!({"op":"stage_open","archive":String::from_utf8(head_bytes).unwrap()}));
    let head_revision=imported_head["revision"].as_u64().unwrap();
    let head_graph=read(&head_registry,"case-head",head_revision);
    assert_eq!(head_graph["documentGraph"],committed["documentGraph"]);
    assert_eq!(head_graph["views"],committed["views"]);
    let ifc_summary=&summary["ifc"];
    let receipt_path=PathBuf::from(ifc_summary["receipt_path"].as_str().unwrap());
    assert!(receipt_path.starts_with(&run_root));
    assert_eq!(digest(&fs::read(&receipt_path).unwrap()),ifc_summary["receipt_sha256"].as_str().unwrap());
    let ifc_receipt=parse_file(&receipt_path);
    assert_eq!(ifc_receipt["actual_ifc_exported"],true);
    assert_eq!(ifc_receipt["source_checkpoint_sha256"],native_head["checkpoint_sha256"]);
    let exchange_dir=receipt_path.parent().unwrap();
    let original_ifc=fs::read(exchange_dir.join("model.ifc")).unwrap();
    assert_eq!(digest(&original_ifc),ifc_receipt["ifc_sha256"].as_str().unwrap());
    let original_mapping=fs::read(exchange_dir.join("mapping.json")).unwrap();
    let mapping:Value=serde_json::from_slice(&original_mapping).unwrap();
    assert_eq!(mapping["schema"],"tomo.ifc-exact-model-mapping/1");
    let original_binding=fs::read(exchange_dir.join("source-binding.json")).unwrap();
    let cutter_batch=if mapping["logical_openings"].as_array().is_some_and(|rows|!rows.is_empty()){
        Some(parse_file(&exchange_dir.join("cutter.batch.json")))
    }else{None};
    let mapped_formal=mapped_ifc(&native,&root,&root.join("formal-checkpoint.json"),1,&mapping,cutter_batch.as_ref(),"formal");
    assert_eq!(checkpoint(&kernel,doc,1),formal);
    assert_eq!(fs::read_to_string(root.join("formal-checkpoint.json")).unwrap(),formal);

    // A real native managed project file then a different owner registry.
    let store=NativeExactProjectRoot::from_trusted_app_data_dir(&root).unwrap();
    let metadata=json!({"app":"TOMO3D","schemaVersion":2,"name":"Paired DXF fixture","savedAt":"2000-01-01T00:00:00.000Z","activeLayer":"Default","layers":[],"meshes":[],"curves":[],"blueprint":{"nodes":[],"wires":[]}}).to_string();
    let handle=kernel.create_owned_native_exact(&store,doc,1,&metadata).unwrap();
    let project_id=NativeExactProjectId::parse(handle.project_id()).unwrap();
    drop((handle,host,kernel,store));
    let cold=NativeKernelSessionV2::default();
    let store=NativeExactProjectRoot::from_trusted_app_data_dir(&root).unwrap();
    let cold_doc="paired-cold";
    let _opened=cold.reopen_owned_native_exact(&store,&project_id,cold_doc).unwrap();
    assert_eq!(checkpoint(&cold,cold_doc,1),formal);
    assert_eq!(read(&cold,cold_doc,1)["documentGraph"],committed["documentGraph"]);
    let cold_checkpoint=root.join("cold-formal.checkpoint.json");
    fs::write(&cold_checkpoint,checkpoint(&cold,cold_doc,1)).unwrap();
    let mapped_cold=mapped_ifc(&native,&root,&cold_checkpoint,1,&mapping,cutter_batch.as_ref(),"cold-formal");
    assert_eq!(mapped_formal,mapped_cold,"same pinned native graph and mapping must preserve IFC");
    assert_eq!(checkpoint(&cold,cold_doc,1),formal);
    assert_eq!(fs::read_to_string(&cold_checkpoint).unwrap(),formal);
    assert_eq!(fs::read(exchange_dir.join("mapping.json")).unwrap(),original_mapping);
    assert_eq!(fs::read(exchange_dir.join("source-binding.json")).unwrap(),original_binding);
    live(&cold,cold_doc,json!({"op":"execute","expectedRevision":1,"command":{"type":"undo"}}));
    assert!(read(&cold,cold_doc,2)["documentGraph"].is_null());
    live(&cold,cold_doc,json!({"op":"execute","expectedRevision":2,"command":{"type":"redo"}}));
    let redone=read(&cold,cold_doc,3);
    assert_eq!(redone["documentGraph"],committed["documentGraph"]);
    assert_eq!(redone["views"],committed["views"]);
    assert_eq!(redone["undoDepth"],1);
    let before_3dm=checkpoint(&cold,cold_doc,3);
    let exported=live(&cold,cold_doc,json!({"op":"export_exact","expectedRevision":3,
        "export":{"format":"3dm","version":8}}));
    // 3DM has a unique sibling-layer-name constraint absent from the native
    // document. Only that representational conflict is explicitly adjusted
    // in the detached export; UUIDs and all other properties are retained.
    let layer_mapping=exported["result"]["layerNameMapping"].as_array().expect("actual duplicate sibling layer mapping");
    let original_layers=graph["layers"].as_array().unwrap();
    let duplicate_count=original_layers.iter().filter(|layer|layer["name"]=="Reference concept" && layer["parent"].is_null()).count();
    assert_eq!(duplicate_count,3,"actual source case includes three distinct root siblings");
    assert_eq!(layer_mapping.iter().filter(|row|row["originalName"]=="Reference concept").count(),duplicate_count-1);
    let mut normalized=graph.clone();
    let mut mapped_ids=std::collections::BTreeSet::new();
    for row in layer_mapping {
        let id=row["layerId"].as_str().unwrap();
        assert!(mapped_ids.insert(id),"each changed layer is mapped once");
        let original=original_layers.iter().find(|layer|layer["id"]==id).unwrap();
        let original_name=original["name"].as_str().unwrap();
        assert_eq!(row["originalName"],original_name);
        assert!(original_name.contains("::") || original_layers.iter().any(|other|
            original["id"]!=other["id"] && original["parent"]==other["parent"] &&
            other["name"].as_str().unwrap().eq_ignore_ascii_case(original_name)),
            "a nonconflicting layer may not be renamed");
        let name=row["exportedName"].as_str().unwrap();
        assert_ne!(name,original_name);
        assert!(!name.is_empty() && !name.contains("::"));
        normalized["layers"].as_array_mut().unwrap().iter_mut()
            .find(|layer|layer["id"]==id).unwrap()["name"]=json!(name);
    }
    let mut unique_names=std::collections::BTreeSet::new();
    for layer in normalized["layers"].as_array().unwrap() {
        assert!(unique_names.insert((layer["parent"].to_string(),layer["name"].as_str().unwrap().to_lowercase())),
            "all exported sibling layer names must be unique");
    }
    // Rhino also requires globally unique group and definition names.
    // The fixture has two distinct level-1 groups but unique definitions.
    let group_mapping=exported["result"]["groupNameMapping"].as_array().expect("actual duplicate group mapping");
    let original_groups=graph["groups"].as_array().unwrap();
    assert_eq!(original_groups.iter().filter(|row|row["name"]=="level-1").count(),2);
    assert_eq!(group_mapping.len(),1);
    let row=&group_mapping[0];
    let group_id=row["groupId"].as_str().unwrap();
    let original=original_groups.iter().find(|group|group["id"]==group_id).unwrap();
    assert_eq!(original["name"],"level-1");
    assert_eq!(row["originalName"],original["name"]);
    let exported_name=row["exportedName"].as_str().unwrap();
    assert!(!exported_name.is_empty());
    assert_ne!(exported_name,"level-1");
    normalized["groups"].as_array_mut().unwrap().iter_mut()
        .find(|group|group["id"]==group_id).unwrap()["name"]=json!(exported_name);
    let mut group_names=std::collections::BTreeSet::new();
    for group in normalized["groups"].as_array().unwrap() {
        assert!(group_names.insert(group["name"].as_str().unwrap().to_lowercase()),
            "all exported group names must be unique");
    }
    // Competing group-member sequences cannot all be encoded in a single
    // Rhino object table. The detached export may reorder only those exact
    // groups, never drop members, flatten groups or alter the owning project.
    let group_order_mapping=exported["result"]["groupMemberOrderMapping"].as_array()
        .expect("actual fixture requires a representable group order");
    assert!(!group_order_mapping.is_empty());
    let mut reordered_groups=std::collections::BTreeSet::new();
    for order in group_order_mapping {
        let group_id=order["groupId"].as_str().unwrap();
        assert!(reordered_groups.insert(group_id),"each changed group order is recorded only once");
        let original=original_groups.iter().find(|group|group["id"]==group_id).unwrap();
        assert_eq!(order["originalMemberIds"],original["members"]);
        assert_ne!(order["exportedMemberIds"],original["members"]);
        let old=order["originalMemberIds"].as_array().unwrap();
        let new=order["exportedMemberIds"].as_array().unwrap();
        let old_set:std::collections::BTreeSet<_>=old.iter().map(|id|id.as_str().unwrap()).collect();
        let new_set:std::collections::BTreeSet<_>=new.iter().map(|id|id.as_str().unwrap()).collect();
        assert_eq!(old_set.len(),old.len());
        assert_eq!(new_set.len(),new.len());
        assert_eq!(old_set,new_set,"group membership IDs cannot change");
        normalized["groups"].as_array_mut().unwrap().iter_mut()
            .find(|group|group["id"]==group_id).unwrap()["members"]=order["exportedMemberIds"].clone();
    }
    let definition_mapping=exported["result"]["definitionNameMapping"].as_array().cloned().unwrap_or_default();
    assert!(definition_mapping.is_empty(),"fixture did not require a definition rename");
    let mut definition_names=std::collections::BTreeSet::new();
    for definition in graph["definitions"].as_array().unwrap() {
        assert!(definition_names.insert(definition["name"].as_str().unwrap().to_lowercase()));
    }
    let rhino=STANDARD.decode(exported["result"]["bytesBase64"].as_str().unwrap()).unwrap();
    assert_eq!(checkpoint(&cold,cold_doc,3),before_3dm,"3DM export must not rename the formal document");
    fs::write(root.join("paired-native.3dm"),&rhino).unwrap();
    let roundtrip=NativeKernelSessionV2::default();
    live(&roundtrip,"rhino-cold",json!({"op":"open"}));
    let imported=live(&roundtrip,"rhino-cold",json!({"op":"export_exact","expectedRevision":0,
        "export":{"format":"prepare_import","sourceFormat":"3dm","bytesBase64":STANDARD.encode(&rhino)}}));
    live(&roundtrip,"rhino-cold",json!({"op":"execute","expectedRevision":0,"command":imported["result"]["command"]}));
    let rhino_read=read(&roundtrip,"rhino-cold",1);
    let imported_graph=&rhino_read["documentGraph"];
    let chart_mapping=exported["result"]["definitionGeometryChartMapping"].as_array()
        .expect("actual translated definition chart mapping");
    let normalized_raw=checkpoint(&roundtrip,"rhino-cold",1);
    let chart_entity_hashes=verify_native_3dm_charts(&formal,&normalized_raw,&mut normalized,imported_graph,chart_mapping);
    // The native 3DM archive isn't the managed history file. Its explicit
    // document graph, member geometries and instance placements must still
    // cold-import exactly; source omission wrappers may legitimately differ.
    for name in ["unitSystem","metresPerUnit","layers","materials","groups","objects","instances","definitions","definitionViews"] {
        assert_eq!(imported_graph[name],normalized[name],"native 3DM graph field {name}");
    }
    assert_eq!(rhino_read["views"],committed["views"]);
    let strict_archive=root.join("strict-case-native.3dm");
    let normalized_checkpoint=root.join("normalized-3dm-cold.checkpoint.json");
    fs::write(&normalized_checkpoint,&normalized_raw).unwrap();
    let strict=real_cli(&native,&["kernel".as_ref(),"3dm-export".as_ref(),normalized_checkpoint.as_os_str(),
        "--version".as_ref(),"8".as_ref(),"--expect-revision".as_ref(),"1".as_ref(),"--out".as_ref(),strict_archive.as_os_str()]);
    assert_eq!(strict["approximation"],false);
    assert_eq!(strict["lossless_archive"],false);
    assert_eq!(strict["scope"],"explicit_native_document_geometry_metadata_occurrences");
    assert_eq!(fs::read(&strict_archive).unwrap(),rhino,"desktop export and strict cold-verified CLI file");
    fs::write(root.join("strict-3dm-export-receipt.json"),serde_json::to_vec_pretty(&strict).unwrap()).unwrap();
    // IFC mapping is separately pinned by the real case receipts. It must
    // never be presented as original imported IFC provenance in the .tomo.
    fs::write(root.join("paired-desktop-proof.json"),serde_json::to_vec_pretty(&json!({
        "terminal":terminal,"applied":applied,"formal_revision":1,"undo_revision":2,"redo_revision":3,
        "three_dm_bytes":rhino.len(),"cold_checkpoint_identical":true,"native_model_graph_identical":true,"three_dm_native_boundary_verified":true,"three_dm_definition_geometry_chart_mapping":chart_mapping,"three_dm_chart_entity_hash_evidence":chart_entity_hashes,"three_dm_layer_name_mapping":layer_mapping,"three_dm_group_name_mapping":group_mapping,"three_dm_group_member_order_mapping":group_order_mapping,"three_dm_definition_name_mapping":definition_mapping,"three_dm_full_history":false,
        "source_arch_sha256":digest(&architecture),"source_structure_sha256":digest(&structure),"remote_model_calls":0,"running_native_stage_read":running_stage_read,
        "actual_ifc_formal":mapped_formal,"actual_ifc_cold":mapped_cold,"mapping_sha256":digest(&original_mapping),
        "source_binding_sha256":digest(&original_binding),"native_stage":stage_id,"native_stage_checkpoint_sha256":stage_view["checkpointSha256"],"mapping_location":"upstream run artifact, not imported IFC evidence in the .tomo"
    })).unwrap()).unwrap();
}
