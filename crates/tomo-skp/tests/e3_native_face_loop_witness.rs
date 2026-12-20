//! Independent native VFF witness, not a new public SKP exporter.
//! Exact B-Rep face loops go directly to native polygon faces. Neither display
//! triangulation nor `SkpMeshOut` participates. CLI exact SKP stays unclaimed.
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{check_integrity, create_vff, VffCreateOptions};
use std::collections::BTreeMap;
use std::io::Write;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, Orientation, RigidPlacement, ShellKind, Surface3D,
};
use tomo_skp::{
    import_skp_exact_bytes, prepare_skp_exact_batch, promote_skp_exact_convex_planar,
    SkpImportOptions, METRES_PER_INCH,
};

const T: f64 = 1e-9;

fn inches(m: f64) -> Result<f64, String> {
    let inch = m / METRES_PER_INCH;
    if !inch.is_finite() || inch * METRES_PER_INCH != m {
        return Err("metre coordinate is not exactly reversible through native inches".into());
    }
    Ok(inch)
}

/// Narrow witness encoder: one closed planar shell, simple straight-edged
/// polygon per face, no holes or material/graph claim. No recovery/tessellation.
fn native_face_loops(body: &BrepBodyV2) -> Result<Vec<u8>, String> {
    validate(body, T).map_err(|e| e.to_string())?;
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body.coedges.iter().any(|c| c.twin.is_none())
    {
        return Err("witness requires one closed outer shell".into());
    }
    // Finish admission before creating any native records.
    let mut polygons = Vec::new();
    for face in &body.faces {
        if !matches!(face.surface, Surface3D::Plane { .. }) || !face.inner_loops.is_empty() {
            return Err(
                "witness supports planar simple faces only; no curve or hole approximation".into(),
            );
        }
        let outer = face.outer_loop.as_ref().ok_or("missing outer loop")?;
        let boundary = body
            .loops
            .iter()
            .find(|l| &l.id == outer)
            .ok_or("missing loop")?;
        let mut points = Vec::new();
        for id in &boundary.coedges {
            let c = body
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or("missing coedge")?;
            let e = body
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or("missing edge")?;
            if !matches!(e.curve, Curve3D::Line { .. }) {
                return Err("witness does not approximate analytic or NURBS edges".into());
            }
            let vertex = if c.orientation == Orientation::Forward {
                &e.start
            } else {
                &e.end
            };
            let p = body
                .vertices
                .iter()
                .find(|v| &v.id == vertex)
                .ok_or("missing vertex")?
                .position;
            points.push([inches(p.x)?, inches(p.y)?, inches(p.z)?]);
        }
        if face.orientation == Orientation::Reversed {
            points.reverse();
        }
        polygons.push(points);
    }
    let frame = body.placement.frame();
    let mut writer = create_vff(VffCreateOptions::default()).map_err(|e| e.to_string())?;
    let mut definition = writer
        .add_component_definition("exact face-loop witness", &DefinitionOptions::default())
        .map_err(|e| e.to_string())?;
    for face in polygons {
        definition
            .add_face(&face, &FaceOptions::default())
            .map_err(|e| e.to_string())?;
    }
    let handle = definition.close().map_err(|e| e.to_string())?;
    writer
        .add_instance(
            &handle,
            &InstanceOptions {
                translation: [
                    inches(frame.origin.x)?,
                    inches(frame.origin.y)?,
                    inches(frame.origin.z)?,
                ],
                matrix3x3: Some([
                    frame.x_axis.x,
                    frame.y_axis.x,
                    frame.normal.x,
                    frame.x_axis.y,
                    frame.y_axis.y,
                    frame.normal.y,
                    frame.x_axis.z,
                    frame.y_axis.z,
                    frame.normal.z,
                ]),
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
    writer.to_bytes().map_err(|e| e.to_string())
}

fn sorted_vertices(b: &BrepBodyV2) -> Vec<[u64; 3]> {
    let mut p: Vec<_> = b
        .vertices
        .iter()
        .map(|v| {
            [
                v.position.x.to_bits(),
                v.position.y.to_bits(),
                v.position.z.to_bits(),
            ]
        })
        .collect();
    p.sort();
    p
}
fn publish(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("TOMO_E3_FIXTURE_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Native container may contain writer-generated GUIDs. Never overwrite
        // an existing benchmark input or claim byte-identical regenerated SKP.
        let mut out = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join(name))
            .unwrap();
        out.write_all(bytes).unwrap();
        out.sync_all().unwrap();
    }
}

#[test]
fn e3_native_face_loop_roundtrip_preserves_source_polyhedron_without_mesh() {
    let dimensions = [4., 7., 5.].map(|x| x * METRES_PER_INCH);
    let local = create_box(
        BodyId("native-witness".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        dimensions[0],
        dimensions[1],
        dimensions[2],
    )
    .unwrap();
    let mut placed = local.clone();
    placed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(
            10. * METRES_PER_INCH,
            20. * METRES_PER_INCH,
            30. * METRES_PER_INCH,
        ),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let bytes = native_face_loops(&placed).unwrap();
    assert!(check_integrity(&bytes).unwrap());
    let source = import_skp_exact_bytes(&bytes, &SkpImportOptions::default()).unwrap();
    assert!(source.diagnostics.is_empty(), "{:?}", source.diagnostics);
    assert_eq!(source.root.instances.len(), 1);
    let instance = &source.root.instances[0];
    assert_eq!(instance.matrix_z_up_in.unwrap()[9..12], [10., 20., 30.]);
    assert_eq!(
        instance.matrix_z_up_in.unwrap()[..9],
        [0., -1., 0., 1., 0., 0., 0., 0., 1.]
    );
    let def = &source.definitions[&instance.definition];
    assert!(def.complete_source_geometry);
    assert_eq!(
        (def.vertices_in.len(), def.edges.len(), def.faces.len()),
        (8, 12, 6)
    );
    assert!(def
        .faces
        .values()
        .all(|f| f.loops.len() == 1 && f.loops[0].len() == 4));
    let mut uses = BTreeMap::new();
    for face in def.faces.values() {
        for c in &face.loops[0] {
            uses.entry(c.edge).or_insert_with(Vec::new).push(c.forward);
        }
    }
    assert!(uses.values().all(|u| u.len() == 2 && u[0] != u[1]));
    let promoted =
        promote_skp_exact_convex_planar(def, BodyId("reopened-native".into()), T).unwrap();
    assert_eq!(sorted_vertices(&promoted.body), sorted_vertices(&local));
    assert_eq!(
        (
            promoted.vertices.len(),
            promoted.edges.len(),
            promoted.faces.len()
        ),
        (8, 12, 6)
    );
    let mass = measure(&promoted.body).unwrap();
    let expected_v = 140. * METRES_PER_INCH.powi(3);
    let expected_a = 166. * METRES_PER_INCH.powi(2);
    assert!((mass.volume - expected_v).abs() < 1e-14);
    assert!((mass.area - expected_a).abs() < 1e-14);
    let plan = prepare_skp_exact_batch(
        "public-native-witness",
        &bytes,
        &SkpImportOptions::default(),
    )
    .unwrap();
    assert_eq!(plan.bodies.len(), 1);
    let actual = measure(&plan.bodies[0]).unwrap();
    let f = placed.placement.frame();
    let local_c = Vec3::new(dimensions[0] / 2., dimensions[1] / 2., dimensions[2] / 2.);
    let expected_c = f.origin + f.x_axis * local_c.x + f.y_axis * local_c.y + f.normal * local_c.z;
    assert!(actual.centroid.distance(expected_c) < 1e-14);
    assert!((actual.volume - expected_v).abs() < 1e-14);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&promoted.body, schema).unwrap();
        let reopened = read_step(&text).unwrap();
        assert_eq!(sorted_vertices(&reopened), sorted_vertices(&promoted.body));
        let m = measure(&reopened).unwrap();
        assert!((m.volume - expected_v).abs() < 1e-14);
    }
    publish("native-face-loop-witness.skp", &bytes);
    publish("native-face-loop-witness.json", &serde_json::to_vec_pretty(&serde_json::json!({
        "schema":"tomo.bench.skp-face-loop-witness/1", "scope":"native VFF planar quad topology via existing openskp API",
        "cli_exact_skp":false, "native_byte_determinism_claimed":false,
        "vertices":8,"edges":12,"faces":6,"volume_m3":expected_v,"area_m2":expected_a,
        "definition_local_inches":[4,7,5],"instance_translation_inches":[10,20,30],"rotation":"+90deg Z"
    })).unwrap());
}

#[test]
fn e3_native_face_loop_witness_rejects_curved_geometry_without_fallback() {
    let cylinder = create_cylinder(
        BodyId("not-planar".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    assert!(native_face_loops(&cylinder).unwrap_err().contains("planar"));
}
