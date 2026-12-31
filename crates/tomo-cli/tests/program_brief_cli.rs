//! Genuine checked native architecture and command-line traceability integration.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2, KernelTransformAxisV2},
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentGroupV2, DocumentIdV2,
        DocumentLayerV2, DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2,
        DocumentOwnerV2,
    },
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, RigidPlacement,
};

fn uid(n: usize) -> String {
    format!("c5000000-0000-4000-8000-{n:012x}")
}
fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(uid(n))
}
fn plane(x: f64, y: f64, z: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    }
}
fn sheet(name: &str, p: Plane, w: f64, d: f64) -> BrepBodyV2 {
    let corners = [[0., 0.], [w, 0.], [w, d], [0., d]];
    let outer = corners
        .iter()
        .enumerate()
        .map(|(i, &start)| ProfileSegment::Line {
            start,
            end: corners[(i + 1) % 4],
        })
        .collect();
    create_planar_srf(
        BodyId(name.into()),
        &PlanarProfile {
            frame: p,
            outer,
            holes: vec![],
        },
        1e-9,
    )
    .unwrap()
}
fn solid(name: &str, p: Plane, w: f64, d: f64, h: f64) -> BrepBodyV2 {
    create_box(
        BodyId(name.into()),
        RigidPlacement::try_from(p).unwrap(),
        w,
        d,
        h,
    )
    .unwrap()
}
fn native_fixture() -> KernelSessionV2 {
    let layers = [
        (1, "Site"),
        (2, "Floor boundaries"),
        (3, "Usable space volumes"),
        (4, "Unassigned"),
    ]
    .into_iter()
    .map(|(i, name)| DocumentLayerV2 {
        id: id(i),
        name: name.into(),
        parent: None,
        material: None,
        color: [80, 140, 160, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    })
    .collect();
    // Usable volumes and separate plan-area sheets are explicitly bound;
    // their areas are never inferred from the entire envelope surface.
    let rows = [
        (10, 1, sheet("site", plane(0., 0., 0.), 20., 10.)),
        (11, 2, sheet("studio-floor", plane(1., 1., 0.), 6., 5.)),
        (12, 2, sheet("office-floor", plane(8., 1., 0.), 4., 5.)),
        (13, 3, solid("studio-space", plane(1., 1., 0.), 6., 5., 3.)),
        (14, 3, solid("office-space", plane(8., 1., 0.), 4., 5., 3.)),
        (15, 4, solid("orphan-space", plane(14., 1., 0.), 2., 2., 3.)),
    ];
    let mut entities = Vec::new();
    let mut objects = Vec::new();
    for (i, layer, body) in rows {
        let name = body.id.0.clone();
        let entity = KernelEntityV2::Body { body };
        objects.push(DocumentObjectV2 {
            id: id(i),
            name,
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: id(layer),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: entity.id() },
        });
        entities.push(entity);
    }
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers,
        materials: vec![],
        groups: vec![DocumentGroupV2 {
            id: id(20),
            name: "Usable spaces".into(),
            members: vec![id(13), id(14)],
        }],
        definitions: vec![],
        objects,
        instances: vec![],
    };
    let mut s = KernelSessionV2::new("program-brief-fixture").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    s
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        // Windows clock ticks may coincide for two parallel tests in one process.
        let p = std::env::temp_dir().join(format!("tomo-program-brief-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn parallel_program_brief_fixtures_have_distinct_directories() {
    let start = std::sync::Arc::new(std::sync::Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let start = start.clone();
            std::thread::spawn(move || {
                start.wait();
                Temp::new()
            })
        })
        .collect();
    let dirs: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(
        dirs.iter().map(|d| &d.0).collect::<std::collections::HashSet<_>>().len(),
        dirs.len()
    );
    assert!(dirs.iter().all(|d| d.0.is_dir()));
}
fn save(s: &KernelSessionV2, path: &Path) {
    fs::write(path, s.export_checkpoint_json_compact().unwrap()).unwrap();
}
fn run(args: &[&Path], output: Option<&Path>) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
    c.arg("program-brief")
        .arg(args[0])
        .arg("--brief")
        .arg(args[1]);
    if let Some(directory) = output {
        c.arg("--out").arg(directory);
    }
    c.output().unwrap()
}
fn parse(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["schema"], "tomo.program-brief-cli/1");
    assert_eq!(v["report"]["schema"], "tomo.program-report/1");
    v
}
fn native(kind: &str, key: impl Into<String>) -> Value {
    json!({"native":{"kind":kind,"id":key.into()}})
}
fn requirement(key: &str, metric: &str, min: f64, max: f64, bindings: Vec<Value>) -> Value {
    json!({"id":key,"label":key,"metric":metric,"target":{"min":min,"max":max},"bindings":bindings})
}
fn brief() -> Value {
    let mut far = requirement(
        "far",
        "far",
        0.24,
        0.26,
        vec![native("entity", "studio-floor"), native("object", uid(12))],
    );
    far["denominatorBindings"] = json!([native("entity", "site")]);
    json!({"schema":"tomo.program-brief/1","id":"design-brief","title":"Native mixed workplace",
        "requirements":[
            requirement("site-area","floorAreaM2",200.,200.,vec![native("entity","site")]),
            requirement("studio-floor","floorAreaM2",30.,30.,vec![native("entity","studio-floor")]),
            requirement("usable-volume","volumeM3",149.,151.,vec![native("group",uid(20))]),
            requirement("layer-volume","volumeM3",149.,151.,vec![native("layer",uid(3))]),
            requirement("storey-height","heightM",3.,3.,vec![native("group",uid(20))]),
            far,
            requirement("not-landed","volumeM3",1.,10.,vec![]),
            requirement("stale-binding","volumeM3",1.,10.,vec![native("entity","missing-space")]),
        ],
        "spaceRegistry":[
            {"id":"studio","label":"Studio","bindings":[native("entity","studio-space"),native("entity","studio-floor")]},
            {"id":"office","label":"Office","bindings":[native("entity","office-space"),native("entity","office-floor")]},
        ]
    })
}
fn row<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["report"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirementId"] == name)
        .unwrap()
}
fn expect(v: &Value, key: &str, status: &str, measurement: f64) {
    let r = row(v, key);
    assert_eq!(r["status"], status, "{r}");
    for key in ["lower", "upper"] {
        assert!(
            (r["measured"][key].as_f64().unwrap() - measurement).abs() < 1e-9,
            "{r}"
        );
    }
}

#[test]
fn program_traceability_recalculates_from_native_edit_and_cold_reopen() {
    let temp = Temp::new();
    let p = &temp.0;
    let source = p.join("source.json");
    let b = p.join("brief.json");
    let mut s = native_fixture();
    save(&s, &source);
    let original = fs::read(&source).unwrap();
    fs::write(&b, serde_json::to_vec(&brief()).unwrap()).unwrap();
    let original_brief = fs::read(&b).unwrap();
    let published = p.join("report");
    let before = parse(run(&[&source, &b], Some(&published)));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(published.join("report.json")).unwrap()).unwrap(),
        before
    );
    let readable = fs::read_to_string(published.join("report.txt")).unwrap();
    assert!(readable.contains("usable-volume") && readable.contains("not-landed"));
    expect(&before, "site-area", "pass", 200.);
    expect(&before, "studio-floor", "pass", 30.);
    expect(&before, "usable-volume", "pass", 150.);
    expect(&before, "layer-volume", "pass", 150.);
    expect(&before, "storey-height", "pass", 3.);
    expect(&before, "far", "pass", 0.25);
    assert_eq!(row(&before, "not-landed")["status"], "unlanded");
    assert_eq!(row(&before, "stale-binding")["status"], "unverified");
    let unassigned = before["report"]["unassignedNativeRoots"].to_string();
    assert!(
        unassigned.contains(&uid(15)) || unassigned.contains("orphan-space"),
        "{unassigned}"
    );
    assert!(
        !unassigned.contains(&uid(13)) && !unassigned.contains(&uid(14)),
        "{unassigned}"
    );

    // Actual scaled solid edit, not a changed JSON quantity or mesh proxy.
    s.execute(KernelCommandV2::Scale1d {
        body: BodyId("studio-space".into()),
        local_pivot: Vec3::zero(),
        axis: KernelTransformAxisV2::X,
        factor: 2.,
    })
    .unwrap();
    let edited = p.join("edited.json");
    save(&s, &edited);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "program-brief-cold",
        &fs::read_to_string(&edited).unwrap(),
    )
    .unwrap();
    assert_eq!(cold.document_graph(), s.document_graph());
    assert!(cold.entities().eq(s.entities()));
    assert_eq!(cold.history_depths(), (2, 0));
    let after = parse(run(&[&edited, &b], None));
    expect(&after, "usable-volume", "fail", 240.);
    expect(&after, "layer-volume", "fail", 240.);
    expect(&after, "far", "pass", 0.25);
    assert_eq!(after["revision"], 2);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    let undone = p.join("undone.json");
    save(&cold, &undone);
    expect(
        &parse(run(&[&undone, &b], None)),
        "usable-volume",
        "pass",
        150.,
    );
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    let redone = p.join("redone.json");
    save(&cold, &redone);
    expect(
        &parse(run(&[&redone, &b], None)),
        "usable-volume",
        "fail",
        240.,
    );
    // No-clobber publication and source/brief immutability.
    assert!(!run(&[&edited, &b], Some(&published)).status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(published.join("report.json")).unwrap()).unwrap(),
        before
    );
    assert_eq!(fs::read(source).unwrap(), original);
    assert_eq!(fs::read(b).unwrap(), original_brief);
}

// Authored IFC4 source with a genuine spatial aggregation hierarchy. It has
// spatial metadata but deliberately no physical representations: the linked
// native sheets/solids supply every measured quantity. No guessed IFC geometry.
const IFC: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition[DesignTransferView]'),'2;1');
FILE_NAME('generic-workplace.ifc','2026-12-30T00:00:00',('TOMO synthetic benchmark'),(''),'TOMO','TOMO','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'Workplace project',$,$,$,$,(#14),#9);
#2=IFCSITE('0000000000000000000002',$,'Site',$,$,#22,$,$,.ELEMENT.,$,$,$,$,$);
#3=IFCBUILDING('0000000000000000000003',$,'Building',$,$,#27,$,$,.ELEMENT.,$,$,$);
#4=IFCBUILDINGSTOREY('0000000000000000000004',$,'Ground floor',$,$,#32,$,$,.ELEMENT.,0.);
#5=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#6=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#7=IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.);
#8=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);
#9=IFCUNITASSIGNMENT((#8,#6,#7,#5));
#10=IFCCARTESIANPOINT((0.,0.,0.));
#11=IFCDIRECTION((0.,0.,1.));
#12=IFCDIRECTION((1.,0.,0.));
#13=IFCAXIS2PLACEMENT3D(#10,#11,#12);
#14=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-09,#13,$);
#15=IFCRELAGGREGATES('0000000000000000000015',$,$,$,#1,(#2));
#16=IFCRELAGGREGATES('0000000000000000000016',$,$,$,#2,(#3));
#17=IFCRELAGGREGATES('0000000000000000000017',$,$,$,#3,(#4));
#21=IFCAXIS2PLACEMENT3D(#10,#11,#12);
#22=IFCLOCALPLACEMENT($,#21);
#26=IFCAXIS2PLACEMENT3D(#10,#11,#12);
#27=IFCLOCALPLACEMENT(#22,#26);
#31=IFCAXIS2PLACEMENT3D(#10,#11,#12);
#32=IFCLOCALPLACEMENT(#27,#31);
#33=IFCSPACE('0000000000000000000033',$,'Studio',$,$,#32,$,$,.ELEMENT.,.SPACE.,0.);
#34=IFCSPACE('0000000000000000000034',$,'Office',$,$,#32,$,$,.ELEMENT.,.SPACE.,0.);
#35=IFCSPACE('0000000000000000000035',$,'Unassigned space',$,$,#32,$,$,.ELEMENT.,.SPACE.,0.);
#36=IFCRELAGGREGATES('0000000000000000000036',$,$,$,#4,(#33,#34,#35));
ENDSEC;
END-ISO-10303-21;
";

fn digest(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}
fn run_ifc(checkpoint: &Path, brief: &Path, source: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .arg("program-brief")
        .arg(checkpoint)
        .arg("--brief")
        .arg(brief)
        .arg("--ifc-source")
        .arg(source)
        .output()
        .unwrap()
}
fn paired_native(
    native_kind: &str,
    native_id: &str,
    source_sha: &str,
    class: &str,
    gid: &str,
) -> Value {
    json!({"native":{"kind":native_kind,"id":native_id},"ifc":{"sourceSha256":source_sha,"class":class,"globalId":gid}})
}
#[test]
fn program_traceability_binds_verified_ifc_spatial_identities_to_native_geometry() {
    let temp = Temp::new();
    let p = &temp.0;
    let source = p.join("source.json");
    save(&native_fixture(), &source);
    let ifc = p.join("source.ifc");
    fs::write(&ifc, IFC).unwrap();
    let sha = digest(IFC.as_bytes());
    let b = p.join("brief.json");
    let make = |kind: &str, native: &str, class: &str, gid: &str| {
        paired_native(kind, native, &sha, class, gid)
    };
    let mut far = requirement(
        "far",
        "far",
        0.24,
        0.26,
        vec![
            make(
                "entity",
                "studio-floor",
                "IFCSPACE",
                "0000000000000000000033",
            ),
            make(
                "entity",
                "office-floor",
                "IFCSPACE",
                "0000000000000000000034",
            ),
        ],
    );
    far["denominatorBindings"] =
        json!([make("entity", "site", "IFCSITE", "0000000000000000000002")]);
    let brief = json!({"schema":"tomo.program-brief/1","id":"ifc-brief","title":"Verified spatial program",
      "requirements":[
        requirement("site","floorAreaM2",200.,200.,vec![make("entity","site","IFCSITE","0000000000000000000002")]),
        requirement("height","heightM",3.,3.,vec![make("group",&uid(20),"IFCBUILDINGSTOREY","0000000000000000000004")]),
        far,
        requirement("missing-ifc","volumeM3",1.,100.,vec![make("entity","office-space","IFCSPACE","0000000000000000000099")]),
      ],
      "spaceRegistry":[
        {"id":"studio","label":"Studio","bindings":[make("entity","studio-space","IFCSPACE","0000000000000000000033")]},
        {"id":"office","label":"Office","bindings":[make("entity","office-space","IFCSPACE","0000000000000000000034")]},
      ]
    });
    fs::write(&b, serde_json::to_vec(&brief).unwrap()).unwrap();
    let v = parse(run_ifc(&source, &b, &ifc));
    expect(&v, "site", "pass", 200.);
    expect(&v, "height", "pass", 3.);
    expect(&v, "far", "pass", 0.25);
    assert_eq!(row(&v, "missing-ifc")["status"], "unverified");
    let unassigned = v["report"]["unassignedSpatial"].to_string();
    assert!(
        unassigned.contains("0000000000000000000035"),
        "{unassigned}"
    );
    assert!(
        !unassigned.contains("0000000000000000000033")
            && !unassigned.contains("0000000000000000000034"),
        "{unassigned}"
    );
    // Same IDs in source bytes with different hash must not grant a verified pin.
    let modified = p.join("modified.ifc");
    fs::write(&modified, IFC.replace("'Studio'", "'Renamed studio'")).unwrap();
    let output = run_ifc(&source, &b, &modified);
    if output.status.success() {
        let refused = parse(output);
        assert_eq!(row(&refused, "far")["status"], "unverified");
    } else {
        // Rejection is also safe: the command cannot claim any stale binding
        // verified incidentally due to identical source-row text.
        assert!(!String::from_utf8_lossy(&output.stdout).contains("\"status\":\"pass\""));
    }
    assert_eq!(fs::read(ifc).unwrap(), IFC.as_bytes());
}
