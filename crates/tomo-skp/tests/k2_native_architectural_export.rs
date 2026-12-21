//! A kernel-authored body; the test fixture is not created by the SKP writer.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2,
};
use tomo_skp::{
    export_skp_exact_body, export_skp_exact_body_seeded, inspect_skp_exact_vff,
    prepare_skp_architectural_vff_batch, SkpImportOptions, METRES_PER_INCH as I,
};

fn ring(points: &[[i32; 2]]) -> Vec<ProfileSegment> {
    (0..points.len())
        .map(|i| ProfileSegment::Line {
            start: points[i].map(|v| f64::from(v) * I),
            end: points[(i + 1) % points.len()].map(|v| f64::from(v) * I),
        })
        .collect()
}
fn plate() -> BrepBodyV2 {
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: ring(&[[0, 0], [16, 0], [16, 8], [12, 8], [12, 12], [0, 12]]),
        holes: vec![
            ring(&[[2, 2], [4, 2], [4, 4], [2, 4]]),
            ring(&[[6, 2], [8, 2], [8, 6], [6, 6]]),
        ],
    };
    create_extrude_profile(
        BodyId("L-shaped floor with two shafts".into()),
        &profile,
        Vec3::new(0., 0., 4. * I),
        1e-9,
    )
    .unwrap()
}

#[test]
fn native_two_shaft_floor_preserves_directed_rings_and_exact_volume() {
    let body = plate();
    let bytes = export_skp_exact_body(&body).unwrap();
    let opts = SkpImportOptions::default();
    let native = inspect_skp_exact_vff(&bytes, &opts).unwrap();
    assert!(native.diagnostics.is_empty());
    let d = &native.definitions[&native.root.instances[0].definition];
    assert_eq!(
        (d.vertices_in.len(), d.edges.len(), d.faces.len()),
        (28, 42, 16)
    );
    let mut caps = Vec::new();
    for face in d.faces.values().filter(|f| f.loops.len() > 1) {
        let mut areas = Vec::new();
        let mut elevation = None;
        for ring in &face.loops {
            let points: Vec<_> = ring
                .iter()
                .map(|ce| {
                    let e = d.edges[&ce.edge];
                    d.vertices_in[&e.vertices[usize::from(!ce.forward)]]
                })
                .collect();
            let area = points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(p, q)| {
                    assert_eq!(p[2], q[2]);
                    assert_eq!(*elevation.get_or_insert(p[2]), q[2]);
                    p[0] * q[1] - p[1] * q[0]
                })
                .sum::<f64>()
                / 2.;
            areas.push(area);
        }
        caps.push((elevation.unwrap() as i32, areas));
    }
    caps.sort_by_key(|row| row.0);
    assert_eq!(
        caps,
        vec![(0, vec![-176., 4., 8.]), (4, vec![176., -4., -8.])]
    );
    let restored = prepare_skp_architectural_vff_batch("cold-floor", &bytes, &opts).unwrap();
    assert_eq!(restored.bodies.len(), 1);
    let round = &restored.bodies[0];
    validate(round, 1e-9).unwrap();
    let measure = measure(round).unwrap();
    assert!((measure.volume - 656. * I.powi(3)).abs() < 1e-14);
}

#[test]
fn seeded_writer_replays_all_native_bytes_without_reusing_source_ids() {
    let body = plate();
    let first = export_skp_exact_body_seeded(&body, 2021).unwrap();
    assert_eq!(first, export_skp_exact_body_seeded(&body, 2021).unwrap());
    assert_ne!(first, export_skp_exact_body_seeded(&body, 2022).unwrap());
}

#[test]
fn missing_or_repeated_hole_boundary_is_not_a_solid_export() {
    let mut missing = plate();
    let face = missing
        .faces
        .iter_mut()
        .find(|f| !f.inner_loops.is_empty())
        .unwrap();
    face.inner_loops.pop();
    assert!(export_skp_exact_body(&missing).is_err());
    let mut repeated = plate();
    let face = repeated
        .faces
        .iter_mut()
        .find(|f| !f.inner_loops.is_empty())
        .unwrap();
    face.inner_loops[1] = face.inner_loops[0].clone();
    assert!(export_skp_exact_body(&repeated).is_err());
}
