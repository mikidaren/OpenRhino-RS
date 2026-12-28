use super::{
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_loft, create_loft_chord_length},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, PCurve2D, ShellKind, Surface3D,
};
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::Vec3;
const K: [f64; 6] = [0., 0., 0., 1., 1., 1.];
fn stations() -> Vec<NurbsCurve> {
    let zs = [[4., 3., 4.], [3., 2., 3.], [4., 3., 4.]];
    zs.into_iter()
        .enumerate()
        .map(|(j, z)| {
            NurbsCurve::new(
                2,
                K.to_vec(),
                (0..3)
                    .map(|i| {
                        ControlPoint::new(
                            Vec3::new(2. * i as f64, 2. * j as f64, z[i]),
                            [1., 0.75, 1.][i],
                        )
                    })
                    .collect(),
                false,
            )
            .unwrap()
        })
        .collect()
}
fn make(cs: &[NurbsCurve]) -> Result<BrepBodyV2, BrepV2Error> {
    create_loft(
        BodyId("three interpolated weighted stations".into()),
        cs,
        1e-8,
    )
}
fn witness(model: &BrepBodyV2, input: &[NurbsCurve]) {
    validate(model, 1e-8).unwrap();
    assert_eq!(
        (
            model.vertices.len(),
            model.edges.len(),
            model.faces.len(),
            model.loops.len(),
            model.coedges.len()
        ),
        (4, 4, 1, 1, 4)
    );
    assert_eq!(model.shells.len(), 1);
    assert_eq!(model.shells[0].kind, ShellKind::Open);
    assert!(model.coedges.iter().all(|e| e.twin.is_none()
        && matches!(e.pcurve,PCurve2D::Line{domain,..} if (domain.min,domain.max)==(0.,1.))));
    let Surface3D::NurbsSurface { surface } = &model.faces[0].surface else {
        panic!("expected true rational tensor")
    };
    assert_eq!(
        (
            surface.degree_u,
            surface.degree_v,
            surface.num_u,
            surface.num_v
        ),
        (2, 2, 3, 3)
    );
    assert_eq!(surface.knots_u, K);
    assert_eq!(surface.knots_v, K);
    for i in 0..3 {
        let [a, b, c] = [0, 1, 2].map(|j| input[j].control_points[i]);
        let want = [a.pos, b.pos * 2. - (a.pos + c.pos) * 0.5, c.pos];
        for (j, p) in want.into_iter().enumerate() {
            let q = surface.control_points[3 * i + j];
            assert_eq!(q.weight, a.weight);
            assert_eq!(q.pos, p);
        }
    }
    for (j, section) in input.iter().enumerate() {
        for u in [0., 0.07, 0.24, 0.5, 0.72, 0.89, 1.] {
            assert!(
                surface
                    .evaluate(u, 0.5 * j as f64)
                    .distance(section.evaluate(u))
                    < 1e-10
            );
        }
    }
    assert!(
        surface
            .evaluate(0.5, 0.5)
            .distance(Vec3::new(2., 2., 18. / 7.))
            < 1e-12
    );
    assert!(
        surface
            .evaluate(0.25, 0.25)
            .distance(Vec3::new(26. / 29., 1., 341. / 116.))
            < 1e-12
    );
    let archive = serde_json::to_string(model).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(),
        archive
    );
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(model, ap).unwrap();
        assert!(
            text.contains("=OPEN_SHELL(")
                && text.contains("RATIONAL_B_SPLINE_SURFACE(")
                && !text.contains("FACETED_BREP(")
        );
        let back = read_step(&text).unwrap();
        assert_eq!(&back, model);
        assert_eq!(write_step(&back, ap).unwrap(), text);
    }
}

#[test]
fn rational_loft_three_stations_exact_open_and_nonfolding() {
    let base = stations();
    let loft = make(&base).unwrap();
    witness(&loft, &base);
    // Same edge endpoints and weights, but the requested middle section
    // bulges past the final section and must fold back along the same X.
    let mut folded = base.clone();
    folded[1].control_points[1].pos.y = 8.;
    for (a, b) in base.iter().zip(&folded) {
        assert_eq!(
            (a.start_point(), a.end_point()),
            (b.start_point(), b.end_point())
        );
    }
    assert!((folded[1].evaluate(0.5).y - 32. / 7.).abs() < 1e-12);
    assert!(matches!(
        make(&folded),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut rows = base;
    rows[1].control_points[1].weight = 0.625;
    assert!(matches!(
        make(&rows),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn rational_loft_independent_step_preserves_all_three_sections() {
    let raw = include_str!("fixtures/rational-loft-214.stp");
    let decl = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(decl).count(), 1);
    let other = raw.replace(
        decl,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    for text in [raw, &other] {
        let b = read_step(text).unwrap();
        witness(&b, &stations());
        let from = "CARTESIAN_POINT('',(2000.,2000.,1000.));";
        assert_eq!(text.matches(from).count(), 1);
        // Alter only the surface's internal station ordinate, not any of
        // the four authored model curves, their controls, or endpoints.
        let bad = text.replace(from, "CARTESIAN_POINT('',(2000.,10000.,1000.));");
        assert!(matches!(
            read_step(&bad),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::UnsupportedGeometry { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

#[test]
fn rational_loft_area_has_certified_interval_without_mesh() {
    use super::measure::spline_area_bounds;
    let expected = 18.811947632472745;
    let analytic = make(&stations()).unwrap();
    let raw = read_step(include_str!("fixtures/rational-loft-214.stp")).unwrap();
    for b in [&analytic, &raw] {
        let coarse = spline_area_bounds(b, 1e-8, 0.12).unwrap();
        let tight = spline_area_bounds(b, 1e-8, 0.025).unwrap();
        assert!(tight.lower <= expected && tight.upper >= expected);
        assert!(
            tight.upper - tight.lower <= 0.025
                && tight.upper - tight.lower < coarse.upper - coarse.lower
        );
        assert!(matches!(
            spline_area_bounds(b, 1e-8, 1e-18),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "spline_area",
                ..
            })
        ));
    }
}

fn rational_section(points: [Vec3; 3], weights: [f64; 3], u: [f64; 2]) -> NurbsCurve {
    let [a, b] = u;
    NurbsCurve::new(
        2,
        vec![a, a, a, b, b, b],
        points.into_iter().zip(weights).map(|(p, w)| ControlPoint::new(p, w)).collect(),
        false,
    ).unwrap()
}

fn mean_chord_params(sections: &[NurbsCurve]) -> Vec<f64> {
    let chord = |a: &NurbsCurve, b: &NurbsCurve| {
        a.control_points.iter().zip(&b.control_points)
            .map(|(p, q)| p.pos.distance(q.pos))
            .sum::<f64>() / a.control_points.len() as f64
    };
    let lengths: Vec<_> = sections.windows(2).map(|x| chord(&x[0], &x[1])).collect();
    let total: f64 = lengths.iter().sum();
    (0..sections.len()).map(|i| lengths[..i].iter().sum::<f64>() / total).collect()
}

fn chord_witness(b: &BrepBodyV2, sections: &[NurbsCurve], stations: &[f64]) {
    validate(b, 1e-8).unwrap();
    assert_eq!((b.faces.len(), b.edges.len(), b.vertices.len(), b.coedges.len()), (1, 4, 4, 4));
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    assert!(b.coedges.iter().all(|c| c.twin.is_none() && matches!(c.pcurve, PCurve2D::Line { .. })));
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("expected exact rational face");
    };
    assert_eq!(surface.knots_u, sections[0].knots);
    assert_eq!(surface.num_v, sections.len());
    for (i, column) in surface.control_points.chunks_exact(surface.num_v).enumerate() {
        assert!(column.iter().all(|p| p.weight == sections[0].control_points[i].weight));
        assert_eq!(column.first().unwrap(), &sections[0].control_points[i]);
        assert_eq!(column.last().unwrap(), &sections.last().unwrap().control_points[i]);
    }
    let same_sections = |surface: &crate::NurbsSurface| {
        let (a, z) = sections[0].domain();
        for (section, &v) in sections.iter().zip(stations) {
            for t in [0., 0.12, 0.37, 0.68, 0.82, 1.] {
                let u = a + t * (z - a);
                assert!(surface.evaluate(u, v).distance(section.evaluate(u)) < 1e-9);
            }
        }
    };
    same_sections(surface);
    let display = super::tessellate::tessellate(b, 0.01).unwrap();
    assert!(!display.mesh.indices.is_empty() && !display.edge_segment_ids.is_empty());
    let archive = serde_json::to_string(b).unwrap();
    assert_eq!(serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(), archive);
    let text = write_step(b, StepSchema::Ap242).unwrap();
    assert!(text.contains("=OPEN_SHELL(") && text.contains("RATIONAL_B_SPLINE_SURFACE("));
    assert!(!text.contains("FACETED_BREP("));
    let back = read_step(&text).unwrap();
    assert_eq!(back.edges.len(), 4);
    let Surface3D::NurbsSurface { surface } = &back.faces[0].surface else {
        panic!("STEP must retain exact rational geometry");
    };
    same_sections(surface);
}

#[test]
fn rational_loft_unequal_chords_preserve_sections_and_certified_area() {
    let section = |y| rational_section(
        [Vec3::new(0., y, 0.), Vec3::new(2., y, 0.), Vec3::new(4., y, 0.)],
        [1., 0.75, 1.],
        [0., 1.],
    );
    let input = [0., 3., 11.].map(section);
    let id = BodyId("nonuniform rational translation".into());
    let chord = create_loft_chord_length(id.clone(), &input, 1e-8).unwrap();
    chord_witness(&chord, &input, &[0., 3. / 11., 1.]);
    let uniform = create_loft(id, &input, 1e-8).unwrap();
    chord_witness(&uniform, &input, &[0., 0.5, 1.]);
    let area = super::measure::spline_area_bounds(&chord, 1e-8, 0.025).unwrap();
    assert!(area.lower <= 44. && area.upper >= 44. && area.upper - area.lower <= 0.025);
}

#[test]
fn rational_loft_tilted_scaled_sections_use_their_mean_chord() {
    let axis = Vec3::new(1., 2., 3.).normalize();
    let rotate = |p: Vec3| p.rotate_axis(axis, 0.43);
    let input = [
        [
            Vec3::zero(),
            Vec3::new(2., 0., 0.5),
            Vec3::new(4., 0., 0.),
        ],
        [
            Vec3::new(-0.5, 4., 0.5),
            Vec3::new(2.5, 4., 1.25),
            Vec3::new(5.5, 4., 1.5),
        ],
        [
            Vec3::new(1., 12., -0.5),
            Vec3::new(2.625, 12., 0.75),
            Vec3::new(4.25, 12., 0.),
        ],
    ].map(|p| rational_section(p.map(rotate), [1., 0.75, 1.], [0., 1.]));
    let params = mean_chord_params(&input);
    assert!((params[1] - 0.5).abs() > 0.1);
    let id = BodyId("tilted and scaled rational sections".into());
    let b = create_loft_chord_length(id.clone(), &input, 1e-8).unwrap();
    chord_witness(&b, &input, &params);
    let mut folded = input;
    let middle = &mut folded[1].control_points[1].pos;
    *middle = *middle + rotate(Vec3::new(0., 26., 0.));
    assert!(create_loft_chord_length(id, &folded, 1e-8).is_err());
}

#[test]
fn rational_loft_five_sections_retain_interior_knots_and_authored_u_domain() {
    let input = [0., 2., 6., 9., 13.].map(|y| {
        let points = [
            Vec3::new(-y / 32., y, y / 18.),
            Vec3::new(2. + y / 12., y, 0.6 - y / 21. + y * y / 500.),
            Vec3::new(4. + y / 10., y, -y / 25.),
        ];
        rational_section(points, [0.71, 1.27, 1.63], [2., 5.])
    });
    let params = mean_chord_params(&input);
    let b = create_loft_chord_length(BodyId("five rational sections".into()), &input, 1e-8).unwrap();
    chord_witness(&b, &input, &params);
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else { unreachable!() };
    assert_eq!(surface.degree_v, 3);
    assert!((surface.knots_v[4] - params[1..4].iter().sum::<f64>() / 3.).abs() < 1e-14);
}
