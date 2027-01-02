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
        tessellate(&solid(0., PI * 0.3), 0.01),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "tessellate",
            ..
        })
    ));
}

fn partial_ray(mesh: &TriMesh, theta: [f64; 2], z: f64) -> Vec<f64> {
    let h = theta[0].hypot(theta[1]);
    let d = [theta[0] / h, theta[1] / h];
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let mut radii = Vec::new();
    for t in mesh.indices.chunks_exact(3) {
        let tri = [t[0], t[1], t[2]].map(|i| Vec3::from_f32(mesh.positions[i as usize]));
        let mut cuts = Vec::new();
        for (&p, &q) in tri.iter().zip(tri.iter().cycle().skip(1)) {
            if (p.z <= z) == (q.z <= z) {
                continue;
            }
            let f = (z - p.z) / (q.z - p.z);
            let hit = [p.x + f * (q.x - p.x), p.y + f * (q.y - p.y)];
            if !cuts.contains(&hit) {
                cuts.push(hit);
            }
        }
        let [a, b] = cuts.as_slice() else {
            continue;
        };
        let q = [b[0] - a[0], b[1] - a[1]];
        let det = cross(q, d);
        if det == 0. {
            if cross(*a, d) == 0. {
                let dot = |q: [f64; 2]| q[0] * d[0] + q[1] * d[1];
                let (m, n) = (dot(*a), dot(*b));
                let lo = m.min(n).max(0.);
                let hi = m.max(n).min(6.);
                if lo <= hi {
                    radii.push((lo + hi) * 0.5);
                }
            }
            continue;
        }
        let t = -cross(*a, d) / det;
        if (0. ..=1.).contains(&t) {
            let radius = (a[0] + t * q[0]) * d[0] + (a[1] + t * q[1]) * d[1];
            if (0. ..=6.).contains(&radius)
                && !radii.iter().any(|x: &f64| (*x - radius).abs() < 1e-10)
            {
                radii.push(radius);
            }
        }
    }
    radii
}

#[test]
fn partial_revolution_display_leaves_each_cardinal_wedge_open_and_pickable() {
    use super::super::super::step_io::{write_step, StepSchema};
    use std::collections::{BTreeMap, BTreeSet};
    let tol = 0.004;
    let bits = |p: [f32; 3]| p.map(|x| if x == 0. { 0 } else { x.to_bits() });
    let segment = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (bits(a), bits(b));
        (a.min(b), a.max(b))
    };
    for (j, angle) in [FRAC_PI_2, PI, PI + FRAC_PI_2].into_iter().enumerate() {
        let b = solid(0., angle);
        assert_eq!(
            (
                b.shells.len(),
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len()
            ),
            (1, 4, 4, 1, 1, 4)
        );
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let data = write_step(&b, schema).unwrap();
            assert_eq!(super::super::super::step_io::read_step(&data).unwrap(), b);
        }
        let a = tessellate(&b, tol).unwrap();
        let dirs = [[2., 1.], [-2., 1.], [-2., -1.], [2., -1.]];
        for (k, d) in dirs.into_iter().enumerate() {
            let hit = partial_ray(&a.mesh, d, 13. / 16.);
            if k <= j {
                assert_eq!(hit.len(), 1);
                assert!((hit[0] - 5253. / 2048.).abs() < tol);
            } else {
                assert!(hit.is_empty(), "partial revolution drew across its gap");
            }
        }
        let mut triangle_edges = BTreeMap::new();
        for t in a.mesh.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| a.mesh.positions[i as usize]);
            assert!(
                p[0][2] != p[1][2] || p[1][2] != p[2][2],
                "unwanted partial cap"
            );
            assert!(p.iter().all(|v| v[0].hypot(v[1]) > 1.99));
            let r0 = p[0][0].hypot(p[0][1]);
            assert!(p
                .iter()
                .all(|v| (p[0][0] * v[0] + p[0][1] * v[1]) / r0 > 1.4));
            assert!(p.iter().all(|v| match j {
                0 => v[0] >= -1e-8 && v[1] >= -1e-8,
                1 => v[1] >= -1e-8,
                _ => !(v[0] > 1e-8 && v[1] < -1e-8),
            }));

            for (a, b) in p.into_iter().zip(p.into_iter().cycle().skip(1)) {
                let n = triangle_edges.entry(segment(a, b)).or_insert(0);
                *n += 1;
                assert!(*n <= 2);
            }
        }
        let boundary = triangle_edges
            .into_iter()
            .filter_map(|(k, n)| (n == 1).then_some(k))
            .collect::<BTreeSet<_>>();
        let mut wires = BTreeSet::new();
        let mut arcs = BTreeMap::<EdgeId, f64>::new();
        let mut meridian = BTreeSet::new();
        assert_eq!(a.mesh.edges.len(), 2 * a.edge_segment_ids.len());
        for (r, id) in a.mesh.edges.chunks_exact(2).zip(&a.edge_segment_ids) {
            assert!(wires.insert(segment(r[0], r[1])));
            let e = b.edges.iter().find(|e| &e.id == id).unwrap();
            let (x, y) = (Vec3::from_f32(r[0]), Vec3::from_f32(r[1]));
            match &e.curve {
                Curve3D::Arc {
                    frame,
                    radius,
                    angles,
                } => {
                    for q in [x, y] {
                        assert_eq!(q.z, frame.origin.z);
                        assert!((q.x.hypot(q.y) - radius).abs() < tol);
                    }
                    let step = (x.x * y.y - x.y * y.x).atan2(x.x * y.x + x.y * y.y);
                    assert!(step > 0. && step < FRAC_PI_2 && angles.max == angle);
                    *arcs.entry(id.clone()).or_default() += step;
                }
                Curve3D::NurbsCurve { .. } => {
                    meridian.insert(id.clone());
                    assert!(x.z < y.z);
                    let origin = b
                        .vertices
                        .iter()
                        .find(|v| v.id == e.start)
                        .unwrap()
                        .position;
                    for p in [x, y] {
                        assert!((origin.x * p.y - origin.y * p.x).abs() < 1e-6);
                        assert!(origin.x * p.x + origin.y * p.y > 0.);
                        assert!((p.x.hypot(p.y) - (2. + p.z - 3. * p.z * p.z / 8.)).abs() < tol);
                    }
                }
                _ => panic!("unsupported partial wire"),
            }
        }
        assert_eq!(wires, boundary);
        assert_eq!((arcs.len(), meridian.len()), (2, 2));
        assert!(arcs.values().all(|v| (v - angle).abs() < 1e-10));
        assert_eq!(
            a.triangle_face_ids,
            vec![b.faces[0].id.clone(); a.mesh.triangle_count()]
        );
        let mut reordered = b.clone();
        reordered.edges.reverse();
        reordered.coedges.reverse();
        let other = tessellate(&reordered, tol).unwrap();
        let wire_map = |t: &BodyDisplay| {
            t.mesh
                .edges
                .chunks_exact(2)
                .zip(&t.edge_segment_ids)
                .map(|(p, e)| (e.clone(), segment(p[0], p[1])))
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(wire_map(&a), wire_map(&other));
        assert_eq!(a.mesh.indices, other.mesh.indices);
    }
    let p = [(2.25, 0., 1.), (3.125, 1.25, 0.75), (2.625, 3.5, 1.)]
        .map(|(r, z, w)| ControlPoint::new(Vec3::new(r, 0., z), w));
    let c = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p.to_vec(), false).unwrap();
    let b = create_revolve(
        BodyId("weighted partial skirt".into()),
        &c,
        Vec3::zero(),
        Vec3::unit_z(),
        FRAC_PI_2,
        1e-9,
    )
    .unwrap();
    let t = tessellate(&b, tol).unwrap();
    let near = partial_ray(&t.mesh, [2., 1.], 43. / 28.);
    assert_eq!(near.len(), 1);
    assert!((near[0] - 153. / 56.).abs() < tol);
    assert!(partial_ray(&t.mesh, [2., -1.], 43. / 28.).is_empty());

    let mut collinear = display_mesh(&BodyId("probe overlapping its ray".into()));
    collinear.positions = vec![[2., -1., 0.], [2., -1., 2.], [6., -3., 0.]];
    collinear.indices = vec![0, 1, 2];
    assert!(!partial_ray(&collinear, [2., -1.], 13. / 16.).is_empty());
}

#[test]
fn partial_revolution_display_rejects_axis_fold_and_out_of_scope_angle() {
    let c = |center: f64| {
        let r = 2f64.powi(-12);
        let p = [0., 1., 2.].map(|z| ControlPoint::new(Vec3::new(center + r, center, z), 1.));
        let profile = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p.to_vec(), false).unwrap();
        create_revolve(
            BodyId("partial small orbit".into()),
            &profile,
            Vec3::new(center, center, 0.),
            Vec3::unit_z(),
            FRAC_PI_2,
            1e-9,
        )
        .unwrap()
    };
    let local = c(8192.);
    super::super::super::validate::validate(&local, 1e-9).unwrap();
    assert!(
        matches!(tessellate(&local,0.004),Err(BrepV2Error::UnsupportedDegeneracy{operation:"tessellate",reason})
        if reason.contains("longitude lost its phase"))
    );
    let good = c(0.);
    let a = tessellate(&good, 0.004).unwrap();
    let mut placed = good;
    placed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(8192., 8192., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let b = tessellate(&placed, 0.004).unwrap();
    assert_eq!(a.mesh.positions, b.mesh.positions);
    assert_eq!(a.edge_segment_ids, b.edge_segment_ids);
    for angle in [1.5, -FRAC_PI_2] {
        let unsupported = solid(0., angle);
        assert!(matches!(
            tessellate(&unsupported, 0.01),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "tessellate",
                ..
            })
        ));
    }
}

#[test]
fn native_axial_quarter_revolution_displays_both_oriented_meridians() {
    use std::collections::{BTreeMap, BTreeSet};
    let tol = 0.001;
    for (z, sign) in [([0., 3.], -1.), ([3., 0.], 1.)] {
        // Both generators are real degree-one open NURBS. A non-unit
        // positive weight changes parameterization, not the straight locus.
        for weights in [[1., 1.], [1., 2.]] {
            let cp = [
                ControlPoint::new(Vec3::new(5., 0., z[0]), weights[0]),
                ControlPoint::new(Vec3::new(5., 0., z[1]), weights[1]),
            ];
            let curve = NurbsCurve::new(1, vec![0., 0., 1., 1.], cp.to_vec(), false).unwrap();
            let b = create_revolve(
                BodyId("axial quarter sheet".into()),
                &curve,
                Vec3::zero(),
                Vec3::unit_z(),
                FRAC_PI_2,
                1e-9,
            )
            .unwrap();
            assert_eq!((b.faces.len(), b.edges.len(), b.vertices.len()), (1, 4, 4));
            assert!(b.coedges.iter().all(|c| c.twin.is_none()));
            let d = tessellate(&b, tol).unwrap();
            assert!(!d.mesh.indices.is_empty());
            let point = |j: u32| Vec3::from_f32(d.mesh.positions[j as usize]);
            let edge = |a: u32, b: u32| (a.min(b), a.max(b));
            let mut incidences = BTreeMap::new();
            for t in d.mesh.indices.chunks_exact(3) {
                let ps = [point(t[0]), point(t[1]), point(t[2])];
                assert!(ps.iter().any(|p| p.z == 0.) && ps.iter().any(|p| p.z == 3.));
                for p in ps {
                    assert!(p.x >= 0. && p.y >= 0.);
                    assert!((p.x.hypot(p.y) - 5.).abs() < tol);
                }
                let m = (ps[0] + ps[1] + ps[2]) * (1. / 3.);
                let n = Vec3::new(m.x * sign, m.y * sign, 0.);
                assert!((ps[1]-ps[0]).cross(ps[2]-ps[0]).dot(n) > 0.);
                // Whole triangle stays within the true radial chord budget.
                let a = ps[0].x.hypot(ps[0].y);
                let error = ps.iter().map(|q| {
                    let rho = q.x.hypot(q.y);
                    let dot = (ps[0].x*q.x + ps[0].y*q.y)/(a*rho);
                    (rho-5.).abs() + 5. * (1. - ((1.+dot)*0.5).sqrt())
                }).fold(0., f64::max);
                assert!(error < tol);
                for (a,b) in [(t[0],t[1]),(t[1],t[2]),(t[2],t[0])] {
                    *incidences.entry(edge(a,b)).or_insert(0) += 1;
                }
            }
            let boundary = incidences.into_iter().filter_map(|(k,n)| {
                assert!(n == 1 || n == 2);
                (n == 1).then_some(k)
            }).collect::<BTreeSet<_>>();
            let index = |p| d.mesh.positions.iter().position(|x| x == p).unwrap() as u32;
            let mut wires = BTreeSet::new();
            assert_eq!(d.mesh.edges.len(), 2*d.edge_segment_ids.len());
            for (p,id) in d.mesh.edges.chunks_exact(2).zip(&d.edge_segment_ids) {
                let actual = b.edges.iter().find(|e| &e.id == id).unwrap();
                assert!(wires.insert(edge(index(&p[0]),index(&p[1]))));
                match &actual.curve {
                    Curve3D::Arc { frame, radius, .. } => {
                        assert_eq!(*radius, 5.);
                        assert!(p.iter().all(|q| q[2] as f64 == frame.origin.z));
                    }
                    Curve3D::NurbsCurve { .. } => {
                        assert_eq!(p[0][2] as f64, z[0]);
                        assert_eq!(p[1][2] as f64, z[1]);
                    }
                    _ => panic!("unexpected native edge"),
                }
            }
            assert_eq!(wires,boundary);
            assert!(b.edges.iter().all(|e| d.edge_segment_ids.contains(&e.id)));
            assert_eq!(d.triangle_face_ids, vec![b.faces[0].id.clone(); d.mesh.triangle_count()]);
            for (p,n) in d.mesh.positions.iter().zip(&d.mesh.normals) {
                let n = Vec3::from_f32(*n);
                let radial = Vec3::new(p[0] as f64,p[1] as f64,0.).normalize();
                assert!(n.dot(radial)*sign > 0.999999);
            }
            let hit = partial_ray(&d.mesh, [2.,1.], 1.25);
            assert_eq!(hit.len(),1);
            assert!((hit[0]-5.).abs() < tol);
            assert!(partial_ray(&d.mesh,[2.,-1.],1.25).is_empty());

            let angle = FRAC_PI_2 / 3.;
            let (s,c) = angle.sin_cos();
            let mut placed = b.clone();
            placed.placement = RigidPlacement::try_from(Plane {
                origin: Vec3::new(12.15,-4.23,7.75),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::new(0.,c,s),
                normal: Vec3::new(0.,-s,c),
            }).unwrap();
            let world = tessellate(&placed, tol).unwrap();
            assert_eq!(world.placement,placed.placement);
            assert_eq!(world.mesh.positions,d.mesh.positions);
            assert_eq!(world.mesh.normals,d.mesh.normals);
            assert_eq!(world.mesh.indices,d.mesh.indices);
            assert_eq!(world.mesh.edges,d.mesh.edges);
            assert_eq!(world.edge_segment_ids,d.edge_segment_ids);
            assert_eq!(world.triangle_face_ids,d.triangle_face_ids);
        }
    }
}
