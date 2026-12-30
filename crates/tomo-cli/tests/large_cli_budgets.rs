//! Exercise the real local CLI against a cold native archive and an explicit
//! OBJ line conversion. Exact pair work remains bounded independently.
use serde_json::Value;
use std::{
    fmt::Write as _,
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2, DocumentLayerV2,
        DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
    BodyId,
};
use uuid::Uuid;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-large-cli-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn read(&self, path: &str) -> Vec<u8> {
        fs::read(self.0.join(path)).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn document_id(i: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("b4000000-0000-4000-8000-{i:012x}"))
}

fn layer(id: usize) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: document_id(id),
        name: format!("Building layer {id}"),
        parent: None,
        material: None,
        color: [100, 180, 200, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}

fn native_archive(count: usize, layers: usize) -> String {
    let bodies: Vec<_> = (1..=count)
        .map(|i| {
            let frame = Plane {
                origin: Vec3::new((i as f64) * 2., 0., 0.),
                ..Plane::xy()
            };
            let body = create_box(
                BodyId(format!("member-{i:05}")),
                frame.try_into().unwrap(),
                1.,
                2.,
                3.,
            )
            .unwrap();
            KernelEntityV2::Body { body }
        })
        .collect();
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: (0..layers).map(layer).collect(),
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: bodies
            .iter()
            .enumerate()
            .map(|(i, body)| DocumentObjectV2 {
                id: document_id(i + layers),
                name: format!("Member {i}"),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: document_id(0),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: body.id() },
            })
            .collect(),
        instances: vec![],
    };
    let mut session = KernelSessionV2::new("quantity-large-cli").unwrap();
    session.import_document_atomic_at(0, graph, bodies).unwrap();
    session.export_checkpoint_json_compact().unwrap()
}

fn json(data: &[u8]) -> Value {
    serde_json::from_slice(data).unwrap()
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    json(&output.stdout)
}

#[test]
fn cold_native_reports_expand_inventory_without_expanding_pair_proofs() {
    let dir = Scratch::new();
    let n = 300;
    // Document metadata independently crosses the stale 8,192-row gate.
    let archive = native_archive(n, 8_193);
    fs::write(dir.0.join("native.json"), &archive).unwrap();

    let receipt = ok(dir.run(&[
        "boq",
        "native.json",
        "--require-complete",
        "--out",
        "boq.json",
    ]));
    assert_eq!(receipt["entities"], n);
    let boq = json(&dir.read("boq.json"));
    assert_eq!(boq["complete"], true);
    assert_eq!(boq["rows"].as_array().unwrap().len(), n);
    assert_eq!(
        boq["layers"][0]["net_volume_m3"]["analytic_subtotal"],
        (n * 6) as f64
    );
    assert_eq!(
        boq["layers"][0]["surface_area_m2"]["analytic_subtotal"],
        (n * 22) as f64
    );

    let receipt = ok(dir.run(&[
        "takeoff",
        "native.json",
        "--require-complete",
        "--out",
        "quantities.json",
    ]));
    assert_eq!(receipt["entities"], n);
    let takeoff = json(&dir.read("quantities.json"));
    assert_eq!(takeoff["complete"], true);
    assert_eq!(takeoff["groups"][0]["volume_m3"], (n * 6) as f64);
    assert_eq!(
        takeoff["groups"][0]["surface_area_analytic_m2"],
        (n * 22) as f64
    );
    assert_eq!(takeoff["rows"][n - 1]["entity_id"], "member-00300");

    let lint = ok(dir.run(&["lint", "native.json", "--require-closed"]));
    assert_eq!(lint["status"], "verified");
    assert_eq!(lint["bodies"].as_array().unwrap().len(), n);
    assert!(lint["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b["watertight"] == true));

    let pair = dir.run(&[
        "lint",
        "native.json",
        "--check-intersections",
        "--pair-budget",
        "128",
    ]);
    assert_eq!(pair.status.code(), Some(2));
    let pair = json(&pair.stdout);
    assert_eq!(pair["status"], "unverified");
    assert_eq!(pair["diagnostics"][0]["code"], "pair_budget");
    assert_eq!(pair["pair_scope"]["enumerated_pairs"], 0);
    assert_eq!(dir.read("native.json"), archive.into_bytes());
}

#[test]
fn large_obj_to_dxf_preserves_all_10k_explicit_line_endpoints() {
    let dir = Scratch::new();
    let mut obj = String::new();
    for i in 0..10_000 {
        let j = 2 * i;
        writeln!(obj, "v {i} 0 0\nv {i} 1 0\nl {} {}", j + 1, j + 2).unwrap();
    }
    fs::write(dir.0.join("lines.obj"), &obj).unwrap();
    let receipt = ok(dir.run(&["convert", "lines.obj", "lines.dxf", "--report-json"]));
    assert_eq!(receipt["ok"], true);
    let result = dir.read("lines.dxf");
    let drawing = tomo_cad::parse_dxf_str(std::str::from_utf8(&result).unwrap()).unwrap();
    assert_eq!(drawing.units, tomo_cad::CadUnits::Unitless);
    assert_eq!(drawing.entities.len(), 10_000);
    for (i, row) in drawing.entities.into_iter().enumerate() {
        let tomo_cad::CadEntity::Line { start, end, .. } = row else {
            panic!("line geometry was changed");
        };
        assert_eq!(start, [i as f64, 0., 0.]);
        assert_eq!(end, [i as f64, 1., 0.]);
    }
}
