//! Generic large building witness. All geometry comes from native analytic
//! B-Reps before standard IFC export. No external challenge data or SPF mock.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use tomo_cad::ifc4::{
    compose_factorized_logical_exchange_with_openings, ifc_guid, verify_logical_net_openings,
    write_ifc4_mixed, Ifc4ElementClass, Ifc4FactorManifest, Ifc4LogicalOpening, Ifc4LogicalProduct,
    Ifc4Model, Ifc4Occurrence, Ifc4OccurrenceProfile, Ifc4ProfileBinding, Ifc4Project, Ifc4Spatial,
    Ifc4SpatialKind,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    primitives::create_box,
    session::KernelSessionV2,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, RigidPlacement,
};
const WALLS: usize = 705;
const MULTI: usize = 30;
const EPS: f64 = 1e-9;

fn uuid(n: u64) -> String {
    format!("6cda6de3-0000-4000-8000-{n:012x}")
}
fn plane(x: f64, y: f64, z: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    }
}
fn box_body(id: &str, frame: Plane, dx: f64, dy: f64, dz: f64) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(frame).unwrap(),
        dx,
        dy,
        dz,
    )
    .unwrap()
}
fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}
fn wall(id: &str) -> BrepBodyV2 {
    // 5 m x 3 m wall, 250 mm thick, already-cut 1 m² window.
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::zero(),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_z(),
                normal: -Vec3::unit_y(),
            },
            outer: ring(&[[0., 0.], [5., 0.], [5., 3.], [0., 3.]]),
            holes: vec![ring(&[[1., 1.], [1., 2.], [2., 2.], [2., 1.]])],
        },
        Vec3::new(0., 0.25, 0.),
        EPS,
    )
    .unwrap()
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}")
}
#[derive(Debug)]
struct Expected {
    volume: f64,
    bounds: [[f64; 3]; 2],
    basis: &'static str,
    parts: usize,
}
fn union_box(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> [[f64; 3]; 2] {
    [
        std::array::from_fn(|i| a[0][i].min(b[0][i])),
        std::array::from_fn(|i| a[1][i].max(b[1][i])),
    ]
}
fn native_bounds(b: &BrepBodyV2) -> [[f64; 3]; 2] {
    let m = measure(b).unwrap();
    let xyz = |v: Vec3| [v.x, v.y, v.z];
    [xyz(m.bounds.min), xyz(m.bounds.max)]
}
struct Fixture {
    source: String,
    material: BTreeMap<String, Expected>,
    openings: BTreeMap<String, Expected>,
}
fn fixture() -> Fixture {
    let mut native_bodies = Vec::new();
    let mut factors = Ifc4FactorManifest::new();
    let mut occurrences = Vec::new();
    let mut groups = Vec::new();
    let mut openings = Vec::new();
    let mut expected_material = BTreeMap::new();
    let mut expected_openings = BTreeMap::new();
    let mut i = 100_u64;
    let mut add = |mut body: BrepBodyV2, translation: Plane, class: Ifc4ElementClass| {
        let id = body.id.clone();
        let local_pose = body.placement.frame();
        // Make each actual native material part exist at its world pose.
        // The standard exchange retains the independent original rigid
        // translation + local geometry factors, not a guessed bounding box.
        body.placement = RigidPlacement::try_from(Plane {
            origin: translation.origin + local_pose.origin,
            ..local_pose
        })
        .unwrap();
        factors.insert(id.clone(), vec![translation, local_pose]);
        occurrences.push(Ifc4Occurrence {
            body_id: id.clone(),
            uuid: uuid(i),
            name: id.0.clone(),
            storey_id: "level".into(),
            containment_uuid: uuid(i + 1),
            class,
            predefined_type: None,
            object_type: None,
            layer: None,
            material: None,
            quantity: None,
        });
        i += 2;
        let dimensions = native_bounds(&body);
        let volume = measure(&body).unwrap().volume;
        native_bodies.push(body);
        (id, volume, dimensions)
    };
    for n in 0..WALLS {
        let translation = plane(6. * n as f64, 0., 0.);
        let (host, v, bounds) = add(
            wall(&format!("wall-{n}")),
            translation,
            Ifc4ElementClass::Wall,
        );
        let (cutter, cutter_v, cutter_bounds) = add(
            box_body(&format!("cut-{n}"), plane(1., 0., 1.), 1., 0.25, 1.),
            translation,
            Ifc4ElementClass::BuildingElementProxy,
        );
        near(v, 3.5);
        near(cutter_v, 0.25);
        let host_uuid = uuid(100_000 + n as u64);
        let cut_uuid = uuid(200_000 + n as u64);
        groups.push(Ifc4LogicalProduct {
            uuid: host_uuid.clone(),
            body_ids: vec![host],
        });
        openings.push(Ifc4LogicalOpening {
            uuid: cut_uuid.clone(),
            cutter_body_id: cutter,
            host_product_uuid: host_uuid.clone(),
            void_relation_uuid: uuid(300_000 + n as u64),
            filling_product_uuid: None,
            fill_relation_uuid: None,
        });
        expected_material.insert(
            ifc_guid(&host_uuid).unwrap(),
            Expected {
                volume: v,
                bounds,
                basis: "native_material_after_openings",
                parts: 1,
            },
        );
        expected_openings.insert(
            ifc_guid(&cut_uuid).unwrap(),
            Expected {
                volume: cutter_v,
                bounds: cutter_bounds,
                basis: "represented_body_before_separate_openings",
                parts: 1,
            },
        );
    }
    for n in 0..MULTI {
        let offset = plane(6. * n as f64, 20., 0.);
        let (a, va, ba) = add(
            box_body(&format!("beam-{n}-a"), Plane::xy(), 1., 0.25, 0.25),
            offset,
            Ifc4ElementClass::Beam,
        );
        // Deliberately separate constituents, preserve independent mapped pose.
        let (b, vb, bb) = add(
            box_body(&format!("beam-{n}-b"), plane(1.5, 0., 0.), 1., 0.25, 0.25),
            offset,
            Ifc4ElementClass::Beam,
        );
        near(va + vb, 0.125);
        let group = uuid(400_000 + n as u64);
        groups.push(Ifc4LogicalProduct {
            uuid: group.clone(),
            body_ids: vec![a, b],
        });
        expected_material.insert(
            ifc_guid(&group).unwrap(),
            Expected {
                volume: va + vb,
                bounds: union_box(ba, bb),
                basis: "native_factorized_material_part_sum",
                parts: 2,
            },
        );
    }
    // Verify actual authored native B-Reps in an independent native session.
    let mut session = KernelSessionV2::new("public-synthetic-705-opening-model").unwrap();
    session.import_bodies_atomic_at(0, native_bodies).unwrap();
    let bodies = session
        .entities()
        .map(|(_, e)| e.body().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(bodies.len(), 2 * WALLS + 2 * MULTI);
    let proofs = verify_logical_net_openings(&bodies, &factors, &groups, &openings).unwrap();
    assert_eq!(proofs.len(), WALLS);
    assert!(proofs.iter().all(|p| p.actual_host_parts == 1
        && p.actual_cutters == 1
        && p.raw_pair_overlap_m3.abs() < EPS
        && p.raw_gross_partition_residual_m3.abs() < EPS));
    let spatial = [
        ("site", "p", Ifc4SpatialKind::Site),
        ("building", "site", Ifc4SpatialKind::Building),
        ("level", "building", Ifc4SpatialKind::Storey),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, parent, kind))| Ifc4Spatial {
        id: id.into(),
        uuid: uuid(2 + 2 * i as u64),
        name: id.into(),
        parent_id: parent.into(),
        aggregation_uuid: uuid(3 + 2 * i as u64),
        kind,
        world_frame: Plane::xy(),
    })
    .collect();
    let model = Ifc4Model {
        project: Ifc4Project {
            id: "p".into(),
            uuid: uuid(1),
            name: "Generic repeated wall openings".into(),
        },
        spatial,
        materials: vec![],
        occurrences,
        assemblies: vec![],
    };
    // The native IFC writer first verifies real local exact body representation;
    // the actual factorized composer emits standard mapped parts/opening relations.
    let local = bodies
        .iter()
        .map(|b| {
            let mut b = (*b).clone();
            b.placement = RigidPlacement::try_from(Plane::xy()).unwrap();
            b
        })
        .collect::<Vec<_>>();
    let profiles = local
        .iter()
        .map(|b| Ifc4ProfileBinding {
            body_id: b.id.clone(),
            profile: Ifc4OccurrenceProfile::PlanarFacets,
        })
        .collect::<Vec<_>>();
    let local_ifc =
        write_ifc4_mixed(&model, &local.iter().collect::<Vec<_>>(), &profiles, &[]).unwrap();
    let (source, count) = compose_factorized_logical_exchange_with_openings(
        &local_ifc, &model, &factors, &groups, &openings,
    )
    .unwrap();
    assert_eq!(count, WALLS + MULTI);
    assert_eq!(source.matches("=IFCRELVOIDSELEMENT(").count(), WALLS);
    Fixture {
        source,
        material: expected_material,
        openings: expected_openings,
    }
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-pack10-large-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn lint(dir: &Path, filename: &str, source: &str) -> Value {
    let path = dir.join(filename);
    fs::write(&path, source).unwrap();
    let before = fs::read(&path).unwrap();
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .arg("lint-ifc")
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "{filename}: {e}: {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    assert_eq!(fs::read(&path).unwrap(), before, "lint mutated {filename}");
    eprintln!(
        "PACK10 {filename} status={} rows={} sha={} bytes={} elapsed_ms={}",
        report["status"],
        report["rows"],
        digest(&before),
        before.len(),
        started.elapsed().as_millis()
    );
    // Opt-in evidence retention is independent of pass/fail: keep the
    // actual witness and actual report even when the strict assertion below
    // finds a regression (never bypass it).
    if let Some(out) = std::env::var_os("TOMO_PACK10_WITNESS_DIR") {
        let dir = PathBuf::from(out);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(filename), &before).unwrap();
        let stem = Path::new(filename).file_stem().unwrap().to_string_lossy();
        fs::write(
            dir.join(format!("{stem}-lint.json")),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    // Invalid/unverified CLI exits are legitimately nonzero; report must still be present.
    if report["status"] == "verified" {
        assert!(output.status.success());
    }
    report
}
fn compare_geometry(p: &Value, expected: &Expected) {
    let g = &p["geometry"];
    near(
        g["volume_m3"]
            .as_f64()
            .unwrap_or_else(|| panic!("missing volume {p}")),
        expected.volume,
    );
    for k in 0..2 {
        for i in 0..3 {
            near(g["bbox_m"][k][i].as_f64().unwrap(), expected.bounds[k][i]);
        }
    }
    if !expected.basis.is_empty() {
        assert_eq!(g["volume_basis"], expected.basis, "{p}");
    }
    // Require the actual native part count, not a nullable report field or
    // a guessed one-per-logical-product convenience total.
    assert_eq!(g["native_part_count"], expected.parts, "{p}");
}
/// Preserve IFC syntax and all referenced entity IDs. Reassign one void to a
/// different actual wall: geometry/relationship proof must refuse this.
fn wrong_void_host(source: &str) -> String {
    let rows = source
        .lines()
        .filter(|line| line.contains("=IFCRELVOIDSELEMENT("))
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    let a = rows[0]
        .strip_suffix(");")
        .unwrap()
        .rsplit_once(',')
        .unwrap();
    let (prefix, first_host) = a.0.rsplit_once(',').unwrap();
    let (_, second_host) = rows[1]
        .strip_suffix(");")
        .unwrap()
        .rsplit_once(',')
        .unwrap()
        .0
        .rsplit_once(',')
        .unwrap();
    assert_ne!(first_host, second_host);
    source.replacen(rows[0], &format!("{prefix},{second_host},{});", a.1), 1)
}
/// Add an extra reference to an already represented mapped part while
/// keeping the IFC record and all referenced IDs otherwise valid.
fn repeated_mapped_part(source: &str) -> String {
    let row = source
        .lines()
        .find(|line| {
            line.contains("=IFCSHAPEREPRESENTATION(")
                && line.contains("'Body','MappedRepresentation',(")
                && line
                    .rsplit_once(",(")
                    .is_some_and(|(_, tail)| tail.contains(','))
        })
        .expect("actual two-part Body representation");
    let (prefix, items) = row.rsplit_once(",(").unwrap();
    let items = items.strip_suffix("));").unwrap();
    let first = items.split(',').next().unwrap();
    assert!(first.starts_with('#'));
    source.replacen(row, &format!("{prefix},({items},{first}));"), 1)
}
#[test]
fn native_large_logical_ifc_lint_and_corrupt_ownership() {
    let fixture = fixture();
    let scratch = Scratch::new();
    let good = lint(&scratch.0, "large.ifc", &fixture.source);
    let issue_rows = good["issues"].as_array().unwrap();
    assert_eq!(
        good["status"],
        "verified",
        "{} issues, first five: {:?}",
        issue_rows.len(),
        issue_rows.iter().take(5).collect::<Vec<_>>()
    );
    assert_eq!(good["schema"], "IFC4");
    assert!(good["issues"].as_array().unwrap().is_empty());
    let rows = good["products"].as_array().unwrap();
    let products = rows
        .iter()
        .filter_map(|p| p["guid"].as_str().map(|guid| (guid, p)))
        .collect::<BTreeMap<_, _>>();
    for (guid, expected) in &fixture.material {
        compare_geometry(products[guid.as_str()], expected);
    }
    for (guid, expected) in &fixture.openings {
        compare_geometry(products[guid.as_str()], expected);
    }
    assert_eq!(good["class_counts"]["IFCWALL"], WALLS);
    assert_eq!(good["class_counts"]["IFCBEAM"], MULTI);
    assert_eq!(good["class_counts"]["IFCOPENINGELEMENT"], WALLS);
    assert_eq!(
        good["levels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["physical_body_count"].as_u64().unwrap())
            .sum::<u64>(),
        (WALLS + 2 * MULTI) as u64
    );

    let total = fixture.material.values().map(|v| v.volume).sum::<f64>();
    let inspected = fixture
        .material
        .keys()
        .map(|g| {
            products[g.as_str()]["geometry"]["volume_m3"]
                .as_f64()
                .unwrap()
        })
        .sum::<f64>();
    near(inspected, total);
    near(total, 705. * 3.5 + 30. * 0.125);
    // Preserve byte determinism of the observed read-only CLI report itself.
    let repeat = lint(&scratch.0, "repeat.ifc", &fixture.source);
    assert_eq!(
        digest(&serde_json::to_vec(&good).unwrap()),
        digest(&serde_json::to_vec(&repeat).unwrap()),
        "deterministic CLI report changed"
    );
    let wrong = lint(
        &scratch.0,
        "wrong-host.ifc",
        &wrong_void_host(&fixture.source),
    );
    assert_ne!(
        wrong["status"], "verified",
        "wrong valid host relationship cannot pass"
    );
    assert!(!wrong["issues"].as_array().unwrap().is_empty());
    let dup = lint(
        &scratch.0,
        "repeat-part.ifc",
        &repeated_mapped_part(&fixture.source),
    );
    assert_ne!(
        dup["status"], "verified",
        "duplicate mapped material part cannot pass"
    );
    assert!(!dup["issues"].as_array().unwrap().is_empty());
}
