use super::super::super::sweep_extrude::create_revolve;
use super::*;
use crate::{ControlPoint, NurbsCurve};

fn solid(z: f64, turn: f64) -> BrepBodyV2 {
    let p = [(2., z), (3., z + 1.), (2.5, z + 2.)]
        .map(|(r, z)| ControlPoint::new(Vec3::new(r, 0., z), 1.));
    let c = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p.to_vec(), false).unwrap();
    create_revolve(
        BodyId("analytic eave".into()),
        &c,
        Vec3::zero(),
        Vec3::unit_z(),
        turn,
        1e-9,
    )
    .unwrap()
}

fn check(b: &BrepBodyV2, a: &BodyDisplay, tol: f64, weighted: bool) {
    use std::collections::BTreeMap;
    let q = |j| Vec3::from_f32(a.mesh.positions[j as usize]);
    let (z_max, r_max, curvature) = if weighted {
        (3.5, 25. / 8., 1328. / 1125.)
    } else {
        (2., 8. / 3., 0.75)
    };
    let meridian = |z: f64| -> (f64, f64) {
        if !weighted {
            return (2. + z - (3. / 8.) * z * z, 1. - 0.75 * z);
        }
        // Independent closed rational form of the fixed STEP sample.
        let d = |t: f64| 1. - t / 2. + t * t / 2.;
        let h = |t: f64| (15. * t / 8. + 13. * t * t / 8.) / d(t);
        let (mut u, mut v) = (0., 1.);
        for _ in 0..52 {
            let m = (u + v) * 0.5;
            if h(m) < z {
                u = m;
            } else {
                v = m;
            }
        }
        let t = (u + v) * 0.5;
        (
            (9. / 4. + 3. * t / 16. + 3. * t * t / 16.) / d(t),
            (21. / 16. - 15. * t / 8. - 3. * t * t / 16.)
                / (15. / 8. + 13. * t / 4. - 7. * t * t / 4.),
        )
    };
    let point_bits = |p: [f32; 3]| p.map(|v| if v == 0. { 0 } else { v.to_bits() });
    let mut use_of = BTreeMap::<([u32; 3], [u32; 3]), i8>::new();
    assert_eq!(a.mesh.positions.len(), a.mesh.normals.len());
    assert_eq!(a.mesh.edges.len(), a.edge_segment_ids.len() * 2);
    for t in a.mesh.indices.chunks_exact(3) {
        let ps = [q(t[0]), q(t[1]), q(t[2])];
        let z0 = ps.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        let z1 = ps.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        assert!(
            z0 >= 0. && z1 <= z_max && z0 < z1,
            "end cap or collapsed row"
        );
        let rho = ps.map(|p| p.x.hypot(p.y));
        let mut e: f64 = 0.;
        let mut c: f64 = 1.;
        for i in 0..3 {
            e = e.max((rho[i] - meridian(ps[i].z).0).abs());
            for j in i + 1..3 {
                c = c.min((ps[i].x * ps[j].x + ps[i].y * ps[j].y) / (rho[i] * rho[j]));
            }
        }
        assert!(c > 0.);
        // Analytic Jensen gap of a quadratic radius law, plus the maximum
        // sector support deficit, bounds the entire packed triangle.
        let max_err = e
            + curvature * (z1 - z0) * (z1 - z0) / 8.
            + (r_max + e) * (1. - ((1. + c) * 0.5).sqrt());
        assert!(max_err <= tol, "triangle error {max_err} > {tol}");
        let middle = (ps[0] + ps[1] + ps[2]) * (1. / 3.);
        let rho = middle.x.hypot(middle.y);
        let normal = Vec3::new(-middle.x / rho, -middle.y / rho, meridian(middle.z).1);
        assert!((ps[1] - ps[0]).cross(ps[2] - ps[0]).dot(normal) > 0.);
        for e in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            let [u, v] = e.map(|i| point_bits(a.mesh.positions[i as usize]));
            assert_ne!(u, v);
            assert_eq!(
                use_of.insert((u, v), 1),
                None,
                "duplicate packed directed edge"
            );
        }
    }
    assert_eq!(
        a.triangle_face_ids,
        vec![b.faces[0].id.clone(); a.mesh.triangle_count()]
    );
    let segment = |a: [f32; 3], b: [f32; 3]| {
        let a = point_bits(a);
        let b = point_bits(b);
        (a.min(b), a.max(b))
    };
    let boundary = use_of
        .keys()
        .filter(|&&(a, b)| !use_of.contains_key(&(b, a)))
        .map(|&(i, j)| (i.min(j), i.max(j)))
        .collect::<std::collections::BTreeSet<_>>();
    let mut circles = std::collections::BTreeSet::new();
    let mut seam = std::collections::BTreeSet::new();
    for (w, id) in a.mesh.edges.chunks_exact(2).zip(&a.edge_segment_ids) {
        let e = b.edges.iter().find(|e| &e.id == id).unwrap();
        let s = segment(w[0], w[1]);
        if let Curve3D::Circle { frame, .. } = e.curve {
            assert_eq!(w[0][2] as f64, frame.origin.z);
            assert_eq!(w[1][2] as f64, frame.origin.z);
            assert!(circles.insert(s));
        } else {
            assert_eq!(w[0][1], 0.);
            assert_eq!(w[1][1], 0.);
            assert!(w[0][0] > 0. && w[1][0] > 0.);
            assert!(seam.insert(s));
            assert!(use_of.contains_key(&s) && use_of.contains_key(&(s.1, s.0)));
        }
    }
    assert_eq!(
        circles, boundary,
        "rim wires must be exactly the packed mesh boundary"
    );
    let (r0, r1) = if weighted { (2.25, 2.625) } else { (2., 2.5) };
    for (z, r) in [(0., r0), (z_max as f32, r1)] {
        for p in [[r, 0., z], [0., r, z], [-r, 0., z], [0., -r, z]] {
            assert!(
                a.mesh.positions.contains(&p),
                "missing exact cardinal point"
            );
        }
    }
    assert_eq!(a.edge_segment_ids.len(), circles.len() + seam.len());
    assert!(b.edges.iter().all(|e| a.edge_segment_ids.contains(&e.id)));
    for (p, n) in a.mesh.positions.iter().zip(&a.mesh.normals) {
        let p = Vec3::from_f32(*p);
        let c = Vec3::from_f32(*n);
        let d = p.x.hypot(p.y);
        let n = Vec3::new(-p.x / d, -p.y / d, meridian(p.z).1).normalize();
        assert!(c.dot(n) > 0.95 && (c.length() - 1.).abs() < 1e-6);
    }
}

#[test]
fn revolution_display_proves_full_triangle_distance_and_shares_rim_wire() {
    let b = solid(0., TAU);
    let coarse = tessellate(&b, 0.04).unwrap();
    let fine = tessellate(&b, 0.004).unwrap();
    check(&b, &coarse, 0.04, false);
    check(&b, &fine, 0.004, false);
    assert!(fine.mesh.triangle_count() > coarse.mesh.triangle_count());
    assert!(fine.edge_segment_ids.len() > coarse.edge_segment_ids.len());
    // Confirm the independent millimetre CAD carrier is displayable too.
    let raw = include_str!("fixtures/revolved_belt_mm.stp");
    for raw in [
        raw.to_string(),
        raw.replace(
            "AUTOMOTIVE_DESIGN",
            "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
        ),
    ] {
        let b = super::super::super::step_io::read_step(&raw).unwrap();
        let t = tessellate(&b, 0.005).unwrap();
        assert!(!t.mesh.indices.is_empty());
        check(&b, &t, 0.005, true);
    }
}

#[test]
fn revolution_display_preserves_rigid_pose_and_refuses_local_precision_loss() {
    let original = solid(0., TAU);
    let t = tessellate(&original, 0.0005).unwrap();
    let mut world = original.clone();
    world.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 0., 2f64.powi(26)),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let p = tessellate(&world, 0.0005).unwrap();
    assert_eq!(p.placement, world.placement);
    assert_eq!(p.mesh.positions, t.mesh.positions);
    assert_eq!(p.mesh.indices, t.mesh.indices);
    assert_eq!(p.edge_segment_ids, t.edge_segment_ids);
    assert_eq!(p.mesh.normals, t.mesh.normals);
    assert_eq!(p.mesh.edges, t.mesh.edges);
    assert_eq!(p.triangle_face_ids, t.triangle_face_ids);
    let mut trimmed = original.clone();
    for e in &mut trimmed.edges {
        if matches!(e.curve, Curve3D::Circle { .. }) {
            e.domain.max = e.domain.max.next_down();
            break;
        }
    }
    super::super::super::validate::validate(&trimmed, 1e-9).unwrap();
    assert!(
        matches!(tessellate(&trimmed,0.01),Err(BrepV2Error::UnsupportedDegeneracy{operation:"tessellate",reason}) if reason.contains("exact displayed orbit"))
    );
    let thin = |z| {
        let cp = [(2., 0.), (2.25, 2f64.powi(-11)), (4., 2f64.powi(-10))]
            .map(|(r, d)| ControlPoint::new(Vec3::new(r, 0., z + d), 1.));
        let c = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], cp.to_vec(), false).unwrap();
        create_revolve(
            BodyId("thin axial flange".into()),
            &c,
            Vec3::zero(),
            Vec3::unit_z(),
            TAU,
            1e-9,
        )
        .unwrap()
    };
    tessellate(&thin(0.), 0.004).unwrap();
    assert!(
        matches!(tessellate(&thin(8192.),0.004),Err(BrepV2Error::UnsupportedDegeneracy{operation:"tessellate",reason}) if reason.contains("collapsed revolution layers"))
    );
    let large = solid(8192. + 2f64.powi(-12), TAU);
    super::super::super::validate::validate(&large, 1e-9).unwrap();
    assert!(
        matches!(tessellate(&large,0.0005), Err(BrepV2Error::UnsupportedDegeneracy {operation:"tessellate",reason}) if reason.contains("f32 display rounding"))
    );
    assert!(matches!(
        tessellate(&solid(0., PI), 0.01),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "tessellate",
            ..
        })
    ));
}
