use super::*;
use crate::brep::{BrepFace, BrepSolid};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;

fn fixture() -> BrepSolid {
    let p = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| ControlPoint::new(Vec3::new(4. * i as f64, 2. * j as f64, 3.), 1.))
        })
        .collect();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, p).unwrap();
    let loops = vec![
        vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        vec![[0.375, 0.25], [0.375, 0.75], [0.625, 0.75], [0.625, 0.25]],
    ];
    BrepSolid {
        name: "perforated elevated eave".into(),
        faces: vec![BrepFace::from_uv_loops(s, loops, false).unwrap()],
        closed: false,
    }
}

fn to_v2(s: &BrepSolid) -> Result<BrepBodyV2, BrepV2Error> {
    migrate::migrate_solid(BodyId("eave".into()), s).map(|r| r.body)
}

fn area(p: &[[f64; 2]]) -> f64 {
    0.5 * p
        .iter()
        .zip(p.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f64>()
        .abs()
}

fn cut(mut p: Vec<[f64; 2]>, axis: usize, limit: f64, high: bool) -> Vec<[f64; 2]> {
    let mut out = vec![];
    if p.is_empty() {
        return p;
    }
    let accept = |q: [f64; 2]| {
        if high {
            q[axis] <= limit
        } else {
            q[axis] >= limit
        }
    };
    let mut a = *p.last().unwrap();
    for b in p.drain(..) {
        if accept(a) != accept(b) {
            let t = (limit - a[axis]) / (b[axis] - a[axis]);
            let mut q = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            q[axis] = limit;
            out.push(q);
        }
        if accept(b) {
            out.push(b);
        }
        a = b;
    }
    out
}

fn left(a: [f64; 2], b: [f64; 2], q: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
}

fn intersection(mut pts: Vec<[f64; 2]>, border: &[[f64; 2]]) -> f64 {
    for (&a, &b) in border.iter().zip(border.iter().cycle().skip(1)) {
        let Some(mut p) = pts.last().copied() else {
            return 0.;
        };
        let mut next = Vec::new();
        for q in pts {
            let (p_in, q_in) = (left(a, b, p), left(a, b, q));
            if (p_in >= 0.) != (q_in >= 0.) {
                let t = p_in / (p_in - q_in);
                next.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
            if q_in >= 0. {
                next.push(q);
            }
            p = q;
        }
        pts = next;
    }
    area(&pts)
}

#[test]
fn exact_affine_legacy_hole_remains_native_and_is_not_drawn_over() {
    let old = fixture();
    let b = to_v2(&old).unwrap();
    validate::validate(&b, 1e-9).unwrap();
    assert_eq!(
        (
            b.shells.len(),
            b.faces.len(),
            b.loops.len(),
            b.edges.len(),
            b.vertices.len(),
            b.coedges.len()
        ),
        (1, 1, 2, 8, 8, 8)
    );
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    assert_eq!(
        b.faces[0].surface,
        Surface3D::NurbsSurface {
            surface: old.faces[0].surface.clone()
        }
    );
    let src = old.faces[0].loops.iter().flat_map(|l| &l.edges);
    for (a, b) in b.edges.iter().zip(src) {
        assert_eq!(
            a.curve,
            Curve3D::NurbsCurve {
                curve: b.curve.clone()
            }
        );
    }
    let archive = serde_json::to_string(&b).unwrap();
    let b = migrate::decode_v2_json(&archive).unwrap();
    assert_eq!(serde_json::to_string(&b).unwrap(), archive);

    let t = tessellate::tessellate(&b, 0.001).unwrap();
    assert_eq!(t.mesh.triangle_count(), 8);
    assert_eq!(t.triangle_face_ids, vec![b.faces[0].id.clone(); 8]);
    let mut a = 0.;
    let mut all = Vec::<Vec<[f64; 2]>>::new();
    for tri in t.mesh.indices.chunks_exact(3) {
        let p: Vec<_> = tri
            .iter()
            .map(|&i| {
                let q = t.mesh.positions[i as usize];
                assert_eq!(q[2], 3.);
                assert!((0. ..=8.).contains(&q[0]) && (0. ..=4.).contains(&q[1]));
                [q[0] as f64, q[1] as f64]
            })
            .collect();
        assert!(left(p[0], p[1], p[2]) > 0.);
        for prior in &all {
            assert!(intersection(p.clone(), prior) <= 1e-12, "triangles overlap");
        }
        all.push(p.clone());
        a += area(&p);
        let p = cut(
            cut(cut(cut(p, 0, 3., false), 0, 5., true), 1, 1., false),
            1,
            3.,
            true,
        );
        assert_eq!(area(&p), 0., "display triangle intrudes into the hole");
    }
    assert_eq!(a, 28.);
    let picked = |q| {
        all.iter().position(|t| {
            t.iter()
                .zip(t.iter().cycle().skip(1))
                .all(|(&a, &b)| left(a, b, q) >= 0.)
        })
    };
    assert_eq!(picked([4., 2.]), None);
    assert_eq!(
        t.triangle_face_ids[picked([1., 2.]).unwrap()],
        b.faces[0].id
    );
    assert_eq!(t.edge_segment_ids.len(), 8);
    assert_eq!(t.mesh.edges.len(), 16);
    for (p, id) in t.mesh.edges.chunks_exact(2).zip(&t.edge_segment_ids) {
        let e = b.edges.iter().find(|e| &e.id == id).unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            unreachable!()
        };
        let (a, z) = (curve.start_point().to_f32(), curve.end_point().to_f32());
        assert!(p == [a, z] || p == [z, a]);
    }
    assert!(b.edges.iter().all(|e| t.edge_segment_ids.contains(&e.id)));
    // Exact binary inputs need not have short decimal expansions in the
    // chart. A high-order evaluator can round these authored endpoints in
    // a different order, but the exact chart lift is still representable.
    let mut narrow = old.clone();
    let f = &mut narrow.faces[0];
    let uv = [[0.1, 0.25], [0.1, 0.75], [0.625, 0.75], [0.625, 0.25]];
    let exact = |q: [f64; 2]| Vec3::new(8. * q[0], 4. * q[1], 3.);
    for i in 0..4 {
        f.loops[1].edges[i].reversed = false;
        f.loops[1].edges[i].curve = NurbsCurve::line(exact(uv[i]), exact(uv[(i + 1) % 4]));
    }
    f.uv_loops[1] = uv.to_vec();
    assert!(to_v2(&narrow).is_ok());
    let f = &mut narrow.faces[0];
    let mut shifted = exact(uv[0]);
    shifted.x = shifted.x.next_up();
    f.loops[1].edges[0].curve = NurbsCurve::line(shifted, exact(uv[1]));
    assert!(matches!(
        to_v2(&narrow),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "migrate_solid",
            ..
        })
    ));
}

#[test]
fn exact_affine_legacy_hole_rejects_tiny_warp_weight_shift_touch_and_crossing() {
    let old = fixture();
    // The coefficients can define the same mathematical plane while the
    // persisted arithmetic is unusable. Do not certify a collapsed evaluator.
    let valid = to_v2(&old).unwrap();
    for w in [1e-310, f64::MAX] {
        let mut unusable = valid.clone();
        let Surface3D::NurbsSurface { surface } = &mut unusable.faces[0].surface else {
            unreachable!()
        };
        for p in &mut surface.control_points {
            p.weight = w;
        }
        assert!(matches!(
            validate::validate(&unusable, 1e-9),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "validate",
                ..
            })
        ));
    }
    let mut cases = vec![];
    let mut weight = old.clone();
    weight.faces[0].surface.control_points[4].weight = 0.75;
    cases.push(weight);
    let mut warp = old.clone();
    for (j, k) in [3. / 16., -5. / 16., 3. / 16.].into_iter().enumerate() {
        warp.faces[0].surface.control_points[3 + j].pos.z += k * 2.0f64.powi(-28);
    }
    cases.push(warp);
    let mut mismatch = old.clone();
    mismatch.faces[0].uv_loops[1][0][0] += 2.0f64.powi(-40);
    cases.push(mismatch);
    for uv in [
        vec![[0., 0.25], [0., 0.75], [0.625, 0.75], [0.625, 0.25]],
        vec![[0.375, 0.25], [0.625, 0.25], [0.625, 0.75], [0.375, 0.75]],
        vec![[0.25, 0.25], [0.625, 0.25], [0.25, 0.75], [0.75, 0.75]],
    ] {
        let mut s = old.clone();
        let face = &mut s.faces[0];
        for (i, (a, b)) in uv.iter().zip(uv.iter().cycle().skip(1)).enumerate() {
            face.loops[1].edges[i].reversed = false;
            face.loops[1].edges[i].curve = NurbsCurve::line(
                face.surface.evaluate(a[0], a[1]),
                face.surface.evaluate(b[0], b[1]),
            );
        }
        for (i, (a, b)) in uv.iter().zip(uv.iter().cycle().skip(1)).enumerate() {
            assert_eq!(
                face.loops[1].edges[i].start(),
                face.surface.evaluate(a[0], a[1])
            );
            assert_eq!(
                face.loops[1].edges[i].end(),
                face.surface.evaluate(b[0], b[1])
            );
        }
        face.uv_loops[1] = uv;
        cases.push(s);
    }
    let mut swapped = old.clone();
    swapped.faces[0].loops.swap(0, 1);
    swapped.faces[0].uv_loops.swap(0, 1);
    cases.push(swapped);
    for (i, bad) in cases.iter().enumerate() {
        let outcome = to_v2(bad);
        if i < 3 {
            assert!(
                matches!(
                    outcome,
                    Err(BrepV2Error::UnsupportedGeometry {
                        operation: "migrate_solid",
                        ..
                    })
                ),
                "malformed affine migration {i}: {outcome:?}"
            );
        } else {
            assert!(
                matches!(&outcome, Err(BrepV2Error::InvalidGeometry { entity:TopologyId::Face(_),reason }) if reason.contains("invalid region")),
                "malformed affine region {i}: {outcome:?}"
            );
        }
    }
}
