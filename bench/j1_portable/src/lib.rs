mod session_witness;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::curve_2d::*;
use tomo_nurbs::brep::v2::BrepV2Error;
fn curve(c: Curve2D) -> Value {
    match c {
        Curve2D::Line { start, end } => json!({"kind":"line","start":start,"end":end}),
        Curve2D::Arc {
            center,
            radius,
            min,
            max,
            sense,
        } => {
            json!({"kind":"arc","center":center,"radius":radius,"min":min,"max":max,"sense":format!("{sense:?}")})
        }
        Curve2D::Circle {
            center,
            radius,
            sense,
        } => json!({"kind":"circle","center":center,"radius":radius,"sense":format!("{sense:?}")}),
    }
}
fn line(start: [f64; 2], end: [f64; 2]) -> Curve2D {
    Curve2D::Line { start, end }
}
fn circle(center: [f64; 2], radius: f64) -> Curve2D {
    Curve2D::Circle {
        center,
        radius,
        sense: CurveSense2D::Forward,
    }
}
fn value<T>(r: Result<T, BrepV2Error>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(x) => json!({"ok":f(x)}),
        Err(e) => json!({"error":format!("{e:?}")}),
    }
}
fn region(r: CurveRegion2D) -> Value {
    json!({"outer":r.outer.into_iter().map(curve).collect::<Vec<_>>(),"holes":r.holes.into_iter().map(|h|h.into_iter().map(curve).collect::<Vec<_>>()).collect::<Vec<_>>()})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw: &str) -> Vec<u8> {
    let _: Value = serde_json::from_str(raw).unwrap();
    let mut out = serde_json::Map::new();
    use tomo_nurbs::brep::v2::curve_2d::{
        corner_join::*, offset_extensions::*, regions::*, split_extend::*,
    };
    let rect = |w: f64, h: f64| {
        [
            line([0., 0.], [w, 0.]),
            line([w, 0.], [w, h]),
            line([w, h], [0., h]),
            line([0., h], [0., 0.]),
        ]
    };
    let cv = |r: Vec<Curve2D>| json!(r.into_iter().map(curve).collect::<Vec<_>>());
    let r = rect(8., 6.);
    out.insert(
        "offset-both".into(),
        value(
            offset_both_sides_2d(&r, true, 1., OffsetCorner2D::Round),
            |[a, b]| json!([cv(a), cv(b)]),
        ),
    );
    out.insert(
        "offset-sharp".into(),
        value(offset_chain_2d(&r, true, -1., OffsetCorner2D::Sharp), cv),
    );
    out.insert(
        "offset-oblique-miter".into(),
        value(
            offset_chain_2d(
                &[line([0., 0.], [3., 4.]), line([3., 4.], [9., 4.])],
                false,
                5.,
                OffsetCorner2D::Sharp,
            ),
            cv,
        ),
    );
    out.insert(
        "offset-collapse".into(),
        value(offset_chain_2d(&r, true, 3., OffsetCorner2D::Sharp), cv),
    );
    out.insert(
        "offset-through-line".into(),
        value(offset_through_point_2d(r[0], [2., -3.]), curve),
    );
    out.insert(
        "offset-through-circle".into(),
        value(
            offset_through_point_2d(circle([0., 0.], 2.), [3., 4.]),
            curve,
        ),
    );
    out.insert(
        "offset-through-outside".into(),
        value(offset_through_point_2d(r[0], [9., 1.]), curve),
    );
    let corner =
        |x: CornerEdit2D| json!([curve(x.incoming), curve(x.connector), curve(x.outgoing)]);
    let a = line([0., 0.], [3., 0.]);
    let b = line([4., 1.], [4., 5.]);
    out.insert(
        "fillet-extend".into(),
        value(fillet_directed_lines_2d(a, b, 0.5, true), corner),
    );
    out.insert(
        "fillet-no-extend".into(),
        value(fillet_directed_lines_2d(a, b, 0.5, false), corner),
    );
    out.insert(
        "chamfer-extend".into(),
        value(chamfer_directed_lines_2d(a, b, 0.5, 1., true), corner),
    );
    out.insert(
        "fillet-closed".into(),
        value(fillet_corners_2d(&rect(6., 4.), 1., true), cv),
    );
    out.insert(
        "fillet-overlap".into(),
        value(fillet_corners_2d(&rect(6., 4.), 2., true), cv),
    );
    let ex = |a, b| ExactCurve2D::from(line(a, b));
    let to_cv = |r: Vec<ExactCurve2D>| {
        json!(r
            .into_iter()
            .map(|x| match x {
                ExactCurve2D::Primitive(c) => curve(c),
                _ => panic!("expected native primitive"),
            })
            .collect::<Vec<_>>())
    };
    out.insert(
        "join-reverse".into(),
        value(
            join_ordered_exact_2d(
                &[ex([0., 0.], [4., 0.]), ex([4., 3.], [4., 0.])],
                false,
                true,
                0.,
            ),
            to_cv,
        ),
    );
    out.insert(
        "join-gap".into(),
        value(
            join_ordered_exact_2d(
                &[ex([0., 0.], [4., 0.]), ex([4.125, 0.], [4.125, 3.])],
                false,
                true,
                0.25,
            ),
            to_cv,
        ),
    );
    let target = ex([0., 0.], [8., 0.]);
    let cutters = [ex([2., -2.], [2., 2.]), ex([6., -2.], [6., 2.])];
    let pieces = |rs: Vec<SplitPiece2D>| {
        json!(rs
            .into_iter()
            .map(|r| json!({"from":r.from,"to":r.to,"curves":cv(r.curves)}))
            .collect::<Vec<_>>())
    };
    out.insert(
        "split".into(),
        value(split_by_cutters_2d(&target, &cutters), pieces),
    );
    out.insert(
        "trim".into(),
        value(trim_by_cutters_2d(&target, &cutters, 0.5), pieces),
    );
    out.insert(
        "trim-ambiguous".into(),
        value(trim_by_cutters_2d(&target, &cutters, 0.25), pieces),
    );
    let circ = ExactCurve2D::from(circle([0., 0.], 2.));
    let axes = [ex([-3., 0.], [3., 0.]), ex([0., -3.], [0., 3.])];
    out.insert(
        "split-circle".into(),
        value(split_by_cutters_2d(&circ, &axes), pieces),
    );
    out.insert(
        "split-circle-wrap".into(),
        value(split_by_cutters_2d(&circ, &axes[1..]), pieces),
    );
    out.insert(
        "split-circle-tangent".into(),
        value(
            split_by_cutters_2d(&circ, &[ex([-3., 2.], [3., 2.])]),
            pieces,
        ),
    );
    out.insert(
        "extend".into(),
        value(
            extend_2d(&target, ExtendEnd2D::End, ExtendMode2D::Line, 2.),
            curve,
        ),
    );
    out.insert(
        "extend-nearest".into(),
        value(
            extend_to_cutters_2d(
                &target,
                ExtendEnd2D::End,
                ExtendMode2D::Line,
                &[ex([12., -1.], [12., 1.]), ex([10., -1.], [10., 1.])],
            ),
            curve,
        ),
    );
    let room = room_regions_2d(&[vec![circle([0., 0.], 5.)], vec![circle([1., 0.], 2.)]]);
    out.insert(
        "room-area".into(),
        value(room.and_then(|r| region_area_2d(&r[0])), |r| {
            json!([r.lower, r.upper])
        }),
    );

    let a = line([0., 0.], [3., 4.]);
    out.insert("offset-345".into(), value(offset_curve_2d(a, 5.), curve));
    out.insert(
        "offset-irrational".into(),
        value(offset_curve_2d(line([0., 0.], [1., 1.]), 1.), curve),
    );
    let a = line([0., 0.], [4., 0.]);
    let b = line([4., 0.], [4., 5.]);
    out.insert(
        "fillet".into(),
        value(fillet_curve_2d(a, b, 1.), |x| {
            json!([curve(x.incoming), curve(x.connector), curve(x.outgoing)])
        }),
    );
    out.insert(
        "chamfer".into(),
        value(chamfer_curve_2d(a, b, 1., 2.), |x| {
            json!([curve(x.incoming), curve(x.connector), curve(x.outgoing)])
        }),
    );
    out.insert(
        "fillet-consumes".into(),
        value(fillet_curve_2d(a, b, 4.), |x| {
            json!([curve(x.incoming), curve(x.connector), curve(x.outgoing)])
        }),
    );
    let a = [circle([0., 0.], 5.)];
    let b = [circle([1., 0.], 2.)];
    out.insert(
        "nested-ring".into(),
        value(curve_boolean_2d(&a, &b, CurveBoolean2D::Difference), |r| {
            json!(r.into_iter().map(region).collect::<Vec<_>>())
        }),
    );
    // Actual public polygon Boolean used by the evaluator, not a reconstructed ring.
    use tomo_geom::{curve_boolean_2d as polygon_boolean, Curve, CurveBool2DOp, Vec3};
    let rect = |x: f64, y: f64, u: f64, v: f64| {
        Curve::from_polyline(
            vec![
                Vec3::new(x, y, 0.),
                Vec3::new(u, y, 0.),
                Vec3::new(u, v, 0.),
                Vec3::new(x, v, 0.),
            ],
            true,
        )
    };
    let a = rect(0., 0., 4., 4.);
    let b = rect(2., 2., 6., 6.);
    for (n, op) in [
        ("union", CurveBool2DOp::Union),
        ("intersection", CurveBool2DOp::Intersection),
        ("difference", CurveBool2DOp::Difference),
        ("xor", CurveBool2DOp::Xor),
    ] {
        out.insert(format!("polygon-{n}"), json!(polygon_boolean(&a, &b, op)));
    }
    let mut rotated = a.clone();
    rotated.points.rotate_left(1);
    rotated.points.reverse();
    out.insert(
        "polygon-reorder".into(),
        json!(polygon_boolean(&b, &rotated, CurveBool2DOp::Union)),
    );
    out.insert(
        "polygon-hole".into(),
        json!(polygon_boolean(
            &rect(0., 0., 10., 10.),
            &rect(4., 4., 6., 6.),
            CurveBool2DOp::Difference
        )),
    );
    // Same public path kernel and exact fallback source as the native Blueprint node.
    let m = tomo_geom::make_box(2., 2., 2., Vec3::zero());
    out.insert(
        "mesh-default-source".into(),
        json!(tomo_geom::shortest_path_on_mesh(&m, 0, 1)),
    );
    let mut m = tomo_geom::TriMesh::new("two equal routes");
    m.positions = vec![[0., 0., 0.], [1., 1., 0.], [1., -1., 0.], [2., 0., 0.]];
    m.indices = vec![0, 2, 1, 1, 2, 3];
    out.insert(
        "mesh-tie".into(),
        json!(tomo_geom::shortest_path_on_mesh(&m, 0, 3)),
    );
    m.indices = vec![1, 2, 3, 0, 2, 1];
    out.insert(
        "mesh-tie-reordered".into(),
        json!(tomo_geom::shortest_path_on_mesh(&m, 0, 3)),
    );
    for p in &mut m.positions {
        for x in p {
            *x *= 1e-15;
        }
    }
    out.insert(
        "mesh-tiny".into(),
        json!(tomo_geom::shortest_path_on_mesh(&m, 0, 3)),
    );
    m.indices = vec![0, 1, 99];
    out.insert(
        "mesh-invalid".into(),
        json!(tomo_geom::shortest_path_on_mesh(&m, 0, 3)),
    );
    out.insert("session".into(), session_witness::run());
    serde_json::to_vec(&out).unwrap()
}
