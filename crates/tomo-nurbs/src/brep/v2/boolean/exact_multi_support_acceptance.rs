//! Opt-in tests for certified multi-support I/U/D only. Do not register this
//! module while the native Boolean intentionally refuses multiple active cuts.
//! Install as child of golden_tests.rs using a #[path] module; no ignored tests.
use super::*;

fn axes() -> [(Vec3, &'static str); 3] {
    [
        (Vec3::unit_x(), "x"),
        (Vec3::unit_y(), "y"),
        (Vec3::unit_z(), "z"),
    ]
}

fn boundary_normal(body: &BrepBodyV2, f: &crate::brep::v2::Face) -> Vec3 {
    let Surface3D::Plane { frame } = f.surface else {
        panic!("a planar Boolean region gained an unrelated curved face");
    };
    let normal = world_vector(body.placement, frame.normal);
    if f.orientation == Orientation::Forward {
        normal
    } else {
        -normal
    }
}

fn assert_signed_support_lineage(
    result: &BrepBodyV2,
    history: &TopologyEvolution,
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    operation: BooleanOpV2,
) {
    // Independent physical plane correspondence. These fixtures have no
    // coincident supports between operands, so a result face cannot plausibly
    // have multiple source owners. Match by analytic plane and all physical
    // boundary vertices, not by generated name or production lineage.
    for face in &result.faces {
        let n = boundary_normal(result, face);
        let vertices: Vec<_> = face
            .outer_loop
            .iter()
            .chain(&face.inner_loops)
            .flat_map(|r| ring_points(result, r))
            .collect();
        let mut possible = vec![];
        for source in [a, b] {
            for authored in &source.faces {
                let Surface3D::Plane { frame } = authored.surface else {
                    panic!("invalid input fixture");
                };
                let authored_n = boundary_normal(source, authored);
                let anchor = world_point(source.placement, frame.origin);
                if n.cross(authored_n).length() <= CHECK
                    && vertices
                        .iter()
                        .all(|p| authored_n.dot(*p - anchor).abs() <= CHECK)
                {
                    possible.push((source, authored, authored_n));
                }
            }
        }
        let [(source, authored, authored_n)] = possible.as_slice() else {
            panic!(
                "face {:?} has {} independent source-plane candidates",
                face.id,
                possible.len()
            );
        };
        let expected_sign = if operation == BooleanOpV2::Difference && source.id == b.id {
            -1.
        } else {
            1.
        };
        near(n.dot(*authored_n).signum(), expected_sign);
        assert!(
            links_cap(
                history,
                &support_owner(source, &authored.id),
                &support_owner(result, &face.id)
            ),
            "Boolean face {:?} must map to the geometrically unique source {:?} of {:?}",
            face.id,
            authored.id,
            source.id
        );
    }
}

fn assert_scope_body(
    result: &BooleanResultV2,
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    operation: BooleanOpV2,
    volume: f64,
    area: f64,
    centroid: [f64; 3],
) {
    let [body] = result.bodies.as_slice() else {
        panic!("overlapping solids must produce a single connected result");
    };
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    let euler = body.vertices.len() as isize - body.edges.len() as isize
        + body
            .faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    assert_eq!(euler, 2, "no extra connected component, cavity or handle");
    moments(body, volume, centroid);
    near(measure(body).unwrap().area, area);
    assert_signed_support_lineage(body, &result.evolution, a, b, operation);
}

fn one(result: &BooleanResultV2) -> &BrepBodyV2 {
    assert_eq!(result.bodies.len(), 1);
    &result.bodies[0]
}

#[test]
fn golden_boolean_multi_support_three_axis_staggered_boxes_all_operations() {
    // Four-unit master rails, half-way cuts only. Six independent supports
    // contribute to the clipped intersection, and none is coincident.
    let a = rect("multi-orthogonal:left", [0., 0., 0.], [4., 4., 4.]);
    let b = rect("multi-orthogonal:right", [2., 2., 2.], [6., 6., 6.]);
    let i = run(&a, &b, BooleanOpV2::Intersection);
    let u = run(&a, &b, BooleanOpV2::Union);
    let d = run(&a, &b, BooleanOpV2::Difference);
    let d_reverse = run(&b, &a, BooleanOpV2::Difference);
    assert_scope_body(&i, &a, &b, BooleanOpV2::Intersection, 8., 24., [3.; 3]);
    assert_scope_body(&u, &a, &b, BooleanOpV2::Union, 120., 168., [3.; 3]);
    assert_scope_body(&d, &a, &b, BooleanOpV2::Difference, 56., 96., [13. / 7.; 3]);
    assert_scope_body(
        &d_reverse,
        &b,
        &a,
        BooleanOpV2::Difference,
        56.,
        96.,
        [29. / 7.; 3],
    );

    for ((axis, _), origin) in axes().into_iter().zip([
        Vec3::new(0., 2.625, 3.125),
        Vec3::new(2.625, 0., 3.125),
        Vec3::new(2.625, 3.125, 0.),
    ]) {
        for (result, expected) in [
            (&i, [[2., 4.]]),
            (&u, [[0., 6.]]),
            (&d, [[0., 2.]]),
            (&d_reverse, [[4., 6.]]),
        ] {
            intervals(&material_intervals(one(result), origin, axis), &expected);
        }
    }
    let a_only = Vec3::new(0., 1.125, 3.125);
    let b_only = Vec3::new(0., 5.125, 3.125);
    intervals(
        &material_intervals(one(&u), a_only, Vec3::unit_x()),
        &[[0., 4.]],
    );
    intervals(
        &material_intervals(one(&u), b_only, Vec3::unit_x()),
        &[[2., 6.]],
    );
    intervals(&material_intervals(one(&i), a_only, Vec3::unit_x()), &[]);
    intervals(&material_intervals(one(&i), b_only, Vec3::unit_x()), &[]);
}

fn chamfered_tool() -> BrepBodyV2 {
    let d = 8. * FRAC_1_SQRT_2;
    // A nonbox with one independent, analytically authored oblique support.
    // Its authored oblique facet is strictly outside the host x+y<=8. The
    // only finite clipping events on tool master rails occur on the two
    // eight-unit active cardinal edges or the eight-unit vertical rails.
    exact_ruled_oblique_chart(
        prism(
            "multi-chamfer:tool",
            &[
                [2., 2.],
                [10., 2.],
                [10., 10. - d],
                [10. - d, 10.],
                [2., 10.],
            ],
            -2.,
            6.,
        ),
        8.,
    )
}

#[test]
fn golden_boolean_multi_support_nonbox_chamfer_refuses_uncertified_ssi() {
    let a = rect("multi-chamfer:host", [0., 0., 0.], [4., 4., 4.]);
    let b = chamfered_tool();
    let d = 8. * FRAC_1_SQRT_2;
    let triangle_area = d * d * 0.5;
    let b_footprint = 64. - triangle_area;
    let b_center = (64. * 6. - triangle_area * (10. - d / 3.)) / b_footprint;
    // Authored actual nonbox fixture is valid and measurable. A mathematically
    // valid intersection is not a certificate for this native binary64 SSI.
    // Do not substitute the input's AABB, widen a tolerance, or silently
    // skip a support just so this particular fixture appears successful.
    moments(&b, 8. * b_footprint, [b_center, b_center, 2.]);
    let a_bytes = archive(&a);
    let b_bytes = archive(&b);
    for op in [
        BooleanOpV2::Intersection,
        BooleanOpV2::Union,
        BooleanOpV2::Difference,
    ] {
        assert!(
            matches!(boolean_op(&a, &b, op, TOL),
                Err(BrepV2Error::UnsupportedDegeneracy { operation: "analytic_ssi", reason }) if reason.contains("not certified in binary64")
            ),
            "{op:?}"
        );
    }
    assert_eq!(archive(&a), a_bytes);
    assert_eq!(archive(&b), b_bytes);
}
