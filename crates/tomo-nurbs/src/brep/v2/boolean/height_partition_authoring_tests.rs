//! Actual surface-authoring entry points to native solid Boolean and cold history.
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    extra_surface_ops::{evaluate_extra_surface_op, ExtraSurfaceOpV2},
    measure::{spline_area_bounds, volume_centroid, SolidMoments},
    primitives::create_box,
    session::KernelSessionV2,
    sweep_extrude::{create_heightfield_solid, create_loft, create_sweep2},
    tessellate::tessellate,
    validate::validate,
};
use crate::NurbsCurve;

const TOL: f64 = 1e-9;
const W: f64 = 8.;
const D: f64 = 4.;

fn saddle_roofs() -> Vec<BrepBodyV2> {
    // z=4+2uv, x=8u, y=4v. Neither this roof nor its cropped section is planar.
    let (a, b, c, d) = (
        Vec3::new(0., 0., 4.),
        Vec3::new(W, 0., 4.),
        Vec3::new(W, D, 6.),
        Vec3::new(0., D, 4.),
    );
    let line = NurbsCurve::line;
    let sweep = create_sweep2(
        BodyId("sweep-two-rails".into()),
        &line(a, d),
        &line(b, c),
        &line(a, b),
        TOL,
    )
    .unwrap();
    let loft = create_loft(
        BodyId("loft-two-sections".into()),
        &[line(a, b), line(d, c)],
        TOL,
    )
    .unwrap();
    let network = evaluate_extra_surface_op(
        &ExtraSurfaceOpV2::NetworkSrf {
            u_curves: ["bottom", "top"].map(|s| EntityIdV2(s.into())).to_vec(),
            v_curves: ["left", "right"].map(|s| EntityIdV2(s.into())).to_vec(),
        },
        "network-four-boundaries",
        |id| {
            let (start, end) = match id.0.as_str() {
                "bottom" => (a, b),
                "top" => (d, c),
                "left" => (a, d),
                "right" => (b, c),
                _ => return Err(err("unknown test section")),
            };
            Ok(Curve3D::Line { start, end })
        },
        |_| Err(err("unexpected test body lookup")),
    )
    .unwrap()
    .created
    .remove(0);
    vec![sweep, loft, network]
}

fn moments(volume: f64, numerator: Vec3) -> SolidMoments {
    SolidMoments {
        volume,
        centroid: numerator * (1. / volume),
    }
}

// Direct monomial antiderivatives, independent of source/target Bézier
// poles, Boolean cell classifications or the production Bernstein rules.
fn saddle_oracle(u: [f64; 2], v: [f64; 2]) -> (f64, Vec3) {
    let ints = |[a, b]: [f64; 2]| [b - a, (b * b - a * a) / 2., (b * b * b - a * a * a) / 3.];
    let [u0, u1, u2] = ints(u);
    let [v0, v1, v2] = ints(v);
    (
        W * D * (4. * u0 * v0 + 2. * u1 * v1),
        Vec3::new(
            W * W * D * (4. * u1 * v0 + 2. * u2 * v1),
            W * D * D * (4. * u0 * v1 + 2. * u1 * v2),
            W * D * (8. * u0 * v0 + 8. * u1 * v1 + 2. * u2 * v2),
        ),
    )
}

fn verify_saddle_faces(out: &BrepBodyV2, footprint: [f64; 4], one: bool) {
    let mut count = 0;
    for f in &out.faces {
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            continue;
        };
        count += 1;
        assert_eq!((surface.degree_u, surface.degree_v), (1, 1));
        assert_eq!(surface.control_points.len(), 4);
        for p in &surface.control_points {
            let z = 4. + 2. * (p.pos.x / W) * (p.pos.y / D);
            assert_eq!(p.pos.z, z, "actual cropped source master");
            assert_eq!(p.weight, 1.);
        }
        if one {
            let cp = &surface.control_points;
            assert_eq!(
                [cp[0].pos.x, cp[3].pos.x, cp[0].pos.y, cp[3].pos.y],
                footprint
            );
            // Opposite-pole sums are unequal, so this cannot be a flat cap.
            assert_ne!(cp[0].pos.z + cp[3].pos.z, cp[1].pos.z + cp[2].pos.z);
        }
    }
    assert_eq!(count, if one { 1 } else { 8 });
}

#[test]
fn native_sweep2_loft_network_saddles_retain_material_partitions_and_cold_history() {
    let [x0, x1, y0, y1] = [2., 6., 1., 3.];
    let (total, total_m) = saddle_oracle([0., 1.], [0., 1.]);
    let (common, common_m) = saddle_oracle([0.25, 0.75], [0.25, 0.75]);
    let box_v = 4. * 2. * 8.;
    let box_m = Vec3::new(4., 2., 4.) * box_v;
    for sheet in saddle_roofs() {
        let [face] = sheet.faces.as_slice() else {
            panic!("single actual authored surface")
        };
        let Surface3D::NurbsSurface { surface } = &face.surface else {
            panic!("expected native NURBS from {}", sheet.id.0);
        };
        let plane = sheet.placement.frame();
        // Network owns a shifted local datum. Carry the actual Bézier
        // coefficients back to the construction base, not sampled vertices.
        assert_eq!(
            (plane.x_axis, plane.y_axis, plane.normal),
            (Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z())
        );
        let mut roof = surface.clone();
        for p in &mut roof.control_points {
            p.pos = shift(p.pos, plane.origin).unwrap();
        }
        let stock = create_heightfield_solid(
            BodyId(format!("{}-closed-roof", sheet.id.0)),
            Plane::xy(),
            W,
            D,
            &roof,
            TOL,
        )
        .unwrap_or_else(|e| panic!("{} close: {e}", sheet.id.0));
        let cutter = create_box(
            BodyId("over-height-prism".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x0, y0, 0.),
                ..Plane::xy()
            })
            .unwrap(),
            x1 - x0,
            y1 - y0,
            8.,
        )
        .unwrap();
        for (op, expected) in [
            (
                BooleanOpV2::Difference,
                moments(total - common, total_m - common_m),
            ),
            (
                BooleanOpV2::Union,
                moments(total + box_v - common, total_m + box_m - common_m),
            ),
            (BooleanOpV2::Intersection, moments(common, common_m)),
        ] {
            let mut session = KernelSessionV2::new("saddle-native").unwrap();
            session
                .import_bodies_atomic_at(0, vec![stock.clone(), cutter.clone()])
                .unwrap();
            session
                .execute(KernelCommandV2::Boolean {
                    left: stock.id.clone(),
                    right: cutter.id.clone(),
                    operation: op,
                })
                .unwrap_or_else(|e| panic!("{} {op:?}: {e}", sheet.id.0));
            let id = EntityIdV2::from(&stock.id);
            let result = session.body(&id).unwrap().clone();
            assert_ne!(result, stock);
            assert_ne!(result, cutter);
            assert!(session.body(&EntityIdV2::from(&cutter.id)).is_err());
            validate(&result, TOL).unwrap();
            assert!(matches!(result.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
            assert!(result.coedges.iter().all(|c| c.twin.is_some()));
            verify_saddle_faces(&result, [x0, x1, y0, y1], op == BooleanOpV2::Intersection);
            let display = tessellate(&result, 1e-3).unwrap();
            assert!(result
                .faces
                .iter()
                .all(|f| display.triangle_face_ids.contains(&f.id)));
            assert!(result
                .edges
                .iter()
                .all(|e| display.edge_segment_ids.contains(&e.id)));
            let got = volume_centroid(&result, TOL).unwrap();
            assert!(
                (got.volume - expected.volume).abs() < 1e-10,
                "{op:?}: {got:?}"
            );
            assert!(
                got.centroid.distance(expected.centroid) < 1e-10,
                "{op:?}: {got:?}"
            );
            if op == BooleanOpV2::Intersection {
                verify_saddle_area(&result);
            }
            let archive = session.export_checkpoint_json().unwrap();
            let mut cold =
                KernelSessionV2::import_checkpoint_json("saddle-cold", &archive).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &result);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &stock);
            assert_eq!(cold.body(&EntityIdV2::from(&cutter.id)).unwrap(), &cutter);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &result);
            eprintln!(
                "native {} {op:?} V={} C={:?} V/E/F={}/{}/{} cold+undo+redo=ok",
                sheet.id.0,
                got.volume,
                got.centroid,
                result.vertices.len(),
                result.edges.len(),
                result.faces.len()
            );
        }
    }
}

fn verify_saddle_area(result: &BrepBodyV2) {
    // Four exact vertical trapezoids have sum 54; the floor is area 8.
    // Independently integrate the roof's analytic sqrt(1+u²/4+v²/16)
    // with composite tensor Simpson quadrature.
    let n = 32;
    let w = |i| {
        if i == 0 || i == n {
            1.
        } else if i % 2 == 0 {
            2.
        } else {
            4.
        }
    };
    let mut sum = 0.;
    let h = 0.5 / n as f64;
    for i in 0..=n {
        for j in 0..=n {
            let (u, v) = (0.25 + i as f64 * h, 0.25 + j as f64 * h);
            sum += w(i) * w(j) * (1. + u * u / 4. + v * v / 16.).sqrt();
        }
    }
    // h(u,v)=4+2uv; two x sides contribute 18 and the y sides 36.
    let oracle = 62. + W * D * sum * (h / 3.).powi(2);
    let bounds = spline_area_bounds(result, TOL, 0.01).unwrap();
    assert!(
        bounds.lower <= oracle && oracle <= bounds.upper,
        "{bounds:?} misses {oracle}"
    );
    assert!(bounds.upper - bounds.lower <= 0.01);
}

fn blend_transaction(
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    operation: BooleanOpV2,
) -> (KernelSessionV2, BrepBodyV2) {
    let mut session = KernelSessionV2::new("blend-native").unwrap();
    session
        .import_bodies_atomic_at(0, vec![stock.clone(), cutter.clone()])
        .unwrap();
    let original = session.export_checkpoint_json().unwrap();
    let id = EntityIdV2::from(&stock.id);
    let tool = EntityIdV2::from(&cutter.id);
    let edit = KernelCommandV2::Boolean {
        left: stock.id.clone(),
        right: cutter.id.clone(),
        operation,
    };
    let preview = |s: &mut KernelSessionV2| {
        let KernelOutputV2::Preview { lease, change } = s
            .execute(KernelCommandV2::Preview {
                owner: "blend-trim".into(),
                base_revision: s.revision(),
                edit: Box::new(edit.clone()),
            })
            .unwrap()
            .output
        else {
            panic!("missing native Boolean preview")
        };
        assert_eq!(change.upserted, [id.clone()]);
        assert_eq!(change.removed, [tool.clone()]);
        let body = s
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        assert_eq!(s.body(&id).unwrap(), stock);
        assert_eq!(s.body(&tool).unwrap(), cutter);
        assert!(s.preview_entity(&lease, &tool).unwrap().is_none());
        (lease, body)
    };
    let (lease, body) = preview(&mut session);
    let display = tessellate(&body, 1e-3).unwrap();
    assert!(body
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
    assert!(body
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
    session
        .execute(KernelCommandV2::CancelPreview { lease })
        .unwrap();
    assert_eq!(session.export_checkpoint_json().unwrap(), original);
    let (lease, again) = preview(&mut session);
    assert_eq!(body, again);
    session
        .execute(KernelCommandV2::CommitPreview { lease })
        .unwrap();
    assert_eq!(session.body(&id).unwrap(), &body);
    assert!(session.body(&tool).is_err());
    (session, body)
}

#[test]
fn native_blend_keeps_its_irreducible_cubic_roof_and_curved_cut_masters() {
    use crate::brep::v2::extra_surface_ops::build_exact_nurbs_sheet_body;
    let patch = |name: &str, y: [f64; 2], middle: [f64; 2]| {
        let p = (0..3)
            .flat_map(|i| {
                (0..2).map(move |j| {
                    ControlPoint::new(
                        Vec3::new(4. * i as f64, y[j], if i == 1 { middle[j] } else { 3. }),
                        1.,
                    )
                })
            })
            .collect();
        let net = NurbsSurface::new(2, 1, K.to_vec(), vec![0., 0., 1., 1.], 3, 2, p).unwrap();
        build_exact_nurbs_sheet_body(BodyId(name.into()), net, false).unwrap()
    };
    let (a, b) = (
        patch("south-eave", [-6., 0.], [0., 3.]),
        patch("north-eave", [6., 12.], [3., 1.5]),
    );
    let op = ExtraSurfaceOpV2::BlendSrf {
        a: a.id.clone(),
        b: b.id.clone(),
        g2: false,
        bulge: 1.,
    };
    let blend = evaluate_extra_surface_op(
        &op,
        "blend-actual-hermite",
        |_| Err(err("unexpected test curve lookup")),
        |id| {
            if id == &a.id {
                Ok(a.clone())
            } else if id == &b.id {
                Ok(b.clone())
            } else {
                Err(err("unexpected test body lookup"))
            }
        },
    )
    .unwrap()
    .created
    .remove(0);
    let [face] = blend.faces.as_slice() else {
        panic!("actual blend sheet")
    };
    let Surface3D::NurbsSurface { surface } = &face.surface else {
        panic!("actual native Hermite support");
    };
    // A/B endpoint derivatives require unequal interior shoulder heights.
    // The difference b3-3b2+3b1-b0 on x's middle row is nonzero.
    assert_eq!((surface.degree_u, surface.degree_v), (2, 3));
    let h = surface.control_points[4..8]
        .iter()
        .map(|p| p.pos.z)
        .collect::<Vec<_>>();
    assert_ne!(h[3] - 3. * h[2] + 3. * h[1] - h[0], 0.);
    let stock = create_heightfield_solid(
        BodyId("blend-closed-material".into()),
        Plane::xy(),
        8.,
        6.,
        surface,
        TOL,
    )
    .unwrap();
    let cutter = create_box(
        BodyId("blend-through-prism".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(2., 1.5, 0.),
            ..Plane::xy()
        })
        .unwrap(),
        4.,
        3.,
        8.,
    )
    .unwrap();
    let id = EntityIdV2::from(&stock.id);
    let (s, out) = blend_transaction(&stock, &cutter, BooleanOpV2::Intersection);
    let out = &out;
    validate(out, TOL).unwrap();
    assert!(out.coedges.iter().all(|c| c.twin.is_some()));
    let mut counterfeit = out.clone();
    let edge = counterfeit
        .edges
        .iter_mut()
        .find_map(|e| match &mut e.curve {
            Curve3D::NurbsCurve { curve } if curve.degree == 3 => Some(curve),
            _ => None,
        })
        .expect("the result must retain an actual cubic wall trim");
    // Keep endpoints, IDs and adjacencies intact; changing only an
    // interior master coefficient must invalidate its twin ownership.
    edge.control_points[1].pos.z += 0.125;
    assert!(validate(&counterfeit, TOL).is_err());
    let roof = out
        .faces
        .iter()
        .find_map(|f| {
            if let Surface3D::NurbsSurface { surface } = &f.surface {
                Some(surface)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!((roof.degree_u, roof.degree_v), (2, 3));
    for (u, v) in [(0., 0.), (0.25, 0.75), (0.5, 0.25), (1., 1.)] {
        let p = roof.evaluate(u, v);
        let (u, v) = (0.25 + u * 0.5, 0.25 + v * 0.5);
        let ref_h = 3. + u * (1. - u) * (6. * v - 9. * v * v + 3. * v * v * v);
        assert!(p.distance(Vec3::new(8. * u, 6. * v, ref_h)) < 1e-12);
    }
    // Monomials for z=3+f(u)g(v), f=u-u² and g=6v−9v²+3v³.
    let monomial = |k: i32| (0.75_f64.powi(k + 1) - 0.25_f64.powi(k + 1)) / (k + 1) as f64;
    let f = monomial(1) - monomial(2);
    let f2 = monomial(2) - 2. * monomial(3) + monomial(4);
    let g = 6. * monomial(1) - 9. * monomial(2) + 3. * monomial(3);
    let vg = 6. * monomial(2) - 9. * monomial(3) + 3. * monomial(4);
    let g2 = 36. * monomial(2) - 108. * monomial(3) + 117. * monomial(4) - 54. * monomial(5)
        + 9. * monomial(6);
    let height_mean = 3. * 0.25 + f * g;
    let oracle = SolidMoments {
        volume: 48. * height_mean,
        centroid: Vec3::new(
            4.,
            6. * (3. * 0.5 * monomial(1) + f * vg) / height_mean,
            (9. * 0.25 + 6. * f * g + f2 * g2) / (2. * height_mean),
        ),
    };
    // Independent analytic vertical-wall Green integrals and Simpson
    // quadrature of the explicit graph derivative. Compare against the
    // certified native bounds, not the viewport triangles.
    let g_at = |v| 6. * v - 9. * v * v + 3. * v * v * v;
    let mut sum = 0.;
    const N: usize = 32;
    let weight = |i| {
        if i == 0 || i == N {
            1.
        } else if i % 2 == 0 {
            2.
        } else {
            4.
        }
    };
    let step = 0.5 / N as f64;
    for i in 0..=N {
        for j in 0..=N {
            let u = 0.25 + i as f64 * step;
            let v = 0.25 + j as f64 * step;
            let dzdx = (1. - 2. * u) * g_at(v) / 8.;
            let dzdy = u * (1. - u) * (6. - 18. * v + 9. * v * v) / 6.;
            sum += weight(i) * weight(j) * (1. + dzdx * dzdx + dzdy * dzdy).sqrt();
        }
    }
    let walls = 12. * (1.5 + 0.1875 * g) + 8. * (3. + (g_at(0.25) + g_at(0.75)) * f);
    let area = 12. + walls + 48. * sum * (step / 3.).powi(2);
    let bounds = spline_area_bounds(out, TOL, 0.01).unwrap();
    assert!(
        bounds.lower <= area && area <= bounds.upper,
        "{bounds:?} misses {area}"
    );
    let got = volume_centroid(out, TOL).unwrap();
    assert!(
        (got.volume - oracle.volume).abs() < 1e-10,
        "{got:?} vs {oracle:?}"
    );
    assert!(
        got.centroid.distance(oracle.centroid) < 1e-10,
        "{got:?} vs {oracle:?}"
    );
    let archive = s.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("blend-cold", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), out);
    eprintln!(
        "native BlendSrf Intersection V={} C={:?} V/E/F={}/{}/{} cold=ok",
        got.volume,
        got.centroid,
        out.vertices.len(),
        out.edges.len(),
        out.faces.len()
    );
    for (op, volume, centroid) in [
        (
            BooleanOpV2::Difference,
            14229. / 128.,
            Vec3::new(4., 1017. / 340., 583459503. / 377753600.),
        ),
        (
            BooleanOpV2::Union,
            26517. / 128.,
            Vec3::new(4., 529503. / 176780., 16995186727. / 6335795200.),
        ),
    ] {
        // Multi-patch bodies have cubic wall seams and segmented vertical
        // rails. The shared master display must really close every seam.
        let (session, body) = blend_transaction(&stock, &cutter, op);
        assert!(body.faces.len() > 6);
        assert!(body
            .edges
            .iter()
            .any(|e| matches!(&e.curve, Curve3D::NurbsCurve {curve} if curve.degree == 3)));
        let measured = volume_centroid(&body, TOL).unwrap();
        assert!((volume - measured.volume).abs() < 1e-10);
        assert!(measured.centroid.distance(centroid) < 1e-10);
        let checkpoint = session.export_checkpoint_json().unwrap();
        let mut reopened =
            KernelSessionV2::import_checkpoint_json("blend-partition-reopen", &checkpoint).unwrap();
        assert_eq!(reopened.body(&id).unwrap(), &body);
        reopened.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(reopened.body(&id).unwrap(), &stock);
        reopened.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(reopened.body(&id).unwrap(), &body);
        eprintln!(
            "native BlendSrf {op:?} V={} C={:?} V/E/F={}/{}/{} closed-master-display+cold=ok",
            measured.volume,
            measured.centroid,
            body.vertices.len(),
            body.edges.len(),
            body.faces.len()
        );
    }
}
