use super::*;
use crate::brep::v2::{
    measure::{spline_area_bounds, volume_centroid},
    step_io::read_step,
};
use std::collections::{BTreeMap, BTreeSet};

const TOL: f64 = 1e-9;
const SOURCE: &str = include_str!("fixtures/ruled-strip-214-mm.stp");

#[test]
fn ruled_roof_shared_display_has_identical_positions_and_independent_face_normals() {
    let b = read_step(SOURCE).unwrap();
    let coarse = tessellate(&b, 0.08).unwrap();
    let fine = tessellate(&b, 0.02).unwrap();
    assert!(fine.mesh.triangle_count() > coarse.mesh.triangle_count());
    assert_eq!(fine.triangle_face_ids.len(), fine.mesh.triangle_count());
    assert_eq!(fine.mesh.positions.len(), fine.mesh.normals.len());
    assert_eq!(fine.mesh.edges.len(), 2 * fine.edge_segment_ids.len());
    assert_eq!(
        fine.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
        b.faces.iter().map(|f| &f.id).collect()
    );
    assert_eq!(
        fine.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
        b.edges.iter().map(|e| &e.id).collect()
    );
    let ridge = &b.coedges.iter().find(|c| c.twin.is_some()).unwrap().edge;
    let as_bits = |p: [f32; 3]| p.map(f32::to_bits);
    let undirected = |a, z| if a < z { (a, z) } else { (z, a) };
    let mut wires = BTreeSet::new();
    for (w, e) in fine.mesh.edges.chunks_exact(2).zip(&fine.edge_segment_ids) {
        if e == ridge {
            assert_eq!([w[0][1], w[1][1]], [3.; 2]);
            assert!(wires.insert(undirected(as_bits(w[0]), as_bits(w[1]))));
        }
    }
    assert!(wires.len() > 8);
    // One polyline shared by both triangulations, with opposite boundary
    // traversal. Do not weld the distinct normals at the physical crease.
    type Key = ([u32; 3], [u32; 3]);
    let mut uses: BTreeMap<Key, Vec<(&FaceId, bool)>> = BTreeMap::new();
    let mut normals: BTreeMap<[u32; 3], BTreeMap<&FaceId, [u32; 3]>> = BTreeMap::new();
    let mut projected = BTreeMap::<&FaceId, f64>::new();
    for (tri, face) in fine
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&fine.triangle_face_ids)
    {
        let [a, c, d] =
            [tri[0], tri[1], tri[2]].map(|i| Vec3::from_f32(fine.mesh.positions[i as usize]));
        let area = (c - a).cross(d - a).z / 2.;
        assert!(area > 0.);
        *projected.entry(face).or_default() += area;
        for j in 0..3 {
            let (u, v) = (tri[j] as usize, tri[(j + 1) % 3] as usize);
            let (p, q) = (fine.mesh.positions[u], fine.mesh.positions[v]);
            if p[1] == 3. && q[1] == 3. {
                let (a, z) = (as_bits(p), as_bits(q));
                uses.entry(undirected(a, z))
                    .or_default()
                    .push((face, a < z));
                normals
                    .entry(a)
                    .or_default()
                    .insert(face, as_bits(fine.mesh.normals[u]));
                normals
                    .entry(z)
                    .or_default()
                    .insert(face, as_bits(fine.mesh.normals[v]));
            }
        }
    }
    assert_eq!(uses.keys().copied().collect::<BTreeSet<_>>(), wires);
    assert!(uses
        .values()
        .all(|a| a.len() == 2 && a[0].0 != a[1].0 && a[0].1 != a[1].1));
    for (point, normal) in normals {
        assert_eq!(normal.len(), 2);
        let x = f64::from(f32::from_bits(point[0]));
        let s = 14. * x / (24. + (576. - 28. * x * x).sqrt());
        let b0 = (7. + s * s).powi(2);
        let c_x = 8. * (7. - s * s) / b0;
        let c_z = -48. * s / b0;
        let j = 16. * (s * s + 5.) / b0;
        for (i, f) in b.faces.iter().enumerate() {
            let dy = if i == 0 { 1. / 3. } else { -1. / 6. };
            let expected = Vec3::new(-c_z, -dy * j, c_x).normalize();
            let actual = Vec3::from_f32(normal[&f.id].map(f32::from_bits));
            assert!(actual.distance(expected) < 1e-6);
        }
    }
    assert!((projected[&b.faces[0].id] - 15.).abs() < 1e-5);
    assert!((projected[&b.faces[1].id] - 16.5).abs() < 1e-5);
}

#[test]
fn ruled_roof_area_encloses_independent_exact_integral_without_display() {
    let b = read_step(SOURCE).unwrap();
    let area = spline_area_bounds(&b, TOL, 0.005).unwrap();
    // Independent positive rational one-dimensional reduction and outward
    // sqrt + midpoint quadrature remainder (32,768 panels):
    // [37.47134074170294436,37.47134075148183140] m².
    assert!(area.lower <= 37.471340741702944 && area.upper >= 37.471340751481832);
    assert!(area.upper - area.lower <= 0.005);
    let mut world = b.clone();
    world.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(11., -5., 6.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    assert_eq!(spline_area_bounds(&world, TOL, 0.005).unwrap(), area);
    assert!(matches!(
        spline_area_bounds(&b, TOL, 1e-18),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "spline_area",
            ..
        })
    ));
    assert!(volume_centroid(&b, TOL).is_err());
    // A second analytic reference has X=4u, Z=u² after the rational
    // substitution u=2s/(1+s). Its length is sqrt(5)+4 asinh(1/2).
    let profile = |y| {
        crate::NurbsCurve::new(
            2,
            vec![10., 10., 10., 18., 18., 18.],
            [
                crate::ControlPoint::new(Vec3::new(0., y, 0.), 1.),
                crate::ControlPoint::new(Vec3::new(2., y, 0.), 2.),
                crate::ControlPoint::new(Vec3::new(4., y, 1.), 4.),
            ]
            .to_vec(),
            false,
        )
        .unwrap()
    };
    let second = crate::brep::v2::sweep_extrude::create_ruled_strip(
        BodyId("parabolic rational witness".into()),
        &[profile(0.), profile(2.), profile(5.)],
        TOL,
    )
    .unwrap();
    let expected = 5. * (5_f64.sqrt() + 4. * 0.5_f64.asinh());
    let area = spline_area_bounds(&second, TOL, 0.003).unwrap();
    assert!(area.lower <= expected && expected <= area.upper && area.upper - area.lower <= 0.003);
}

#[test]
fn ruled_roof_display_rejects_two_y_bands_that_f32_would_overlap() {
    let s = |y, z| {
        crate::NurbsCurve::new(
            2,
            vec![2., 2., 2., 6., 6., 6.],
            [(-1., 1.), (0., 0.75), (1., 1.)]
                .map(|(x, w)| crate::ControlPoint::new(Vec3::new(x, y, z), w))
                .to_vec(),
            false,
        )
        .unwrap()
    };
    let b = crate::brep::v2::sweep_extrude::create_ruled_strip(
        BodyId("thin overlapping packed roof".into()),
        &[
            s(8192., 0.),
            s(8192. + 2_f64.powi(-14), 1.),
            s(8192. + 2_f64.powi(-13), 0.),
        ],
        TOL,
    )
    .unwrap();
    crate::brep::v2::validate::validate(&b, TOL).unwrap();
    assert!(
        matches!(tessellate(&b,0.02),Err(BrepV2Error::UnsupportedDegeneracy{operation:"tessellate",reason}) if reason.contains("Y band"))
    );
}

#[test]
fn ruled_roof_display_normalizes_adjacent_float_knots_and_preflights_combined_budget() {
    let native = |lo, hi| {
        let profile = |y: f64, r: f64| {
            crate::NurbsCurve::new(
                2,
                vec![lo, lo, lo, hi, hi, hi],
                [
                    crate::ControlPoint::new(Vec3::new(-r, y, r), 1.),
                    crate::ControlPoint::new(Vec3::new(0., y, 2. * r), 0.75),
                    crate::ControlPoint::new(Vec3::new(r, y, r), 1.),
                ]
                .to_vec(),
                false,
            )
            .unwrap()
        };
        crate::brep::v2::sweep_extrude::create_ruled_strip(
            BodyId("normalized strip".into()),
            &[profile(0., 2.), profile(3., 3.), profile(6., 2.5)],
            TOL,
        )
        .unwrap()
    };
    let near = 1_u64 << 52;
    let a = tessellate(&native(2., 6.), 0.025).unwrap();
    let b = tessellate(&native(near as f64, (near + 1) as f64), 0.025).unwrap();
    assert_eq!(a.mesh.positions, b.mesh.positions);
    assert_eq!(a.mesh.normals, b.mesh.normals);
    assert_eq!(a.mesh.indices, b.mesh.indices);
    assert_eq!(a.mesh.edges, b.mesh.edges);
    assert_eq!(a.edge_segment_ids, b.edge_segment_ids);
    assert_eq!(a.triangle_face_ids, b.triangle_face_ids);
    assert!(budget(87_380, 2).is_ok());
    assert!(budget(87_381, 2).is_err()); // Only wire budget exceeded.
    assert!(budget(1024, 256).is_ok());
    assert!(budget(1024, 257).is_err()); // Only triangle budget exceeded.
}
