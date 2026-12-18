use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, PCurve2D, Surface3D,
};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};

fn round_slab() -> BrepBodyV2 {
    slab_with_holes(&[[2., 2.]])
}

fn slab_with_holes(centres: &[[f64; 2]]) -> BrepBodyV2 {
    let p = [[0., 0.], [8., 0.], [8., 6.], [0., 6.]];
    let outer = (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect();
    let holes = centres
        .iter()
        .map(|&center| {
            vec![ProfileSegment::Arc {
                center,
                radius: 1.,
                start_angle: 0.,
                sweep_angle: TAU,
            }]
        })
        .collect();
    create_extrude_profile(
        BodyId("offset round penetration".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes,
        },
        Vec3::new(0., 0., 3.),
        1e-8,
    )
    .unwrap()
}

#[test]
fn round_void_keeps_exact_hole_and_ids_in_both_schemas() {
    let b = round_slab();
    validate(&b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (12, 18, 8, 10, 36)
    );
    let archive = serde_json::to_string(&b).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), b);
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&b, ap).unwrap();
        assert_eq!(text.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 2);
        assert_eq!(text.matches("=CLOSED_SHELL(").count(), 1);
        assert!(!text.contains("FACETED_BREP("));
        let c = read_step(&text).unwrap();
        assert_eq!(c, b);
        validate(&c, 1e-8).unwrap();
        let m = measure(&c).unwrap();
        assert!((m.volume - 3. * (48. - PI)).abs() < 1e-10);
        assert!((m.area - (180. + 4. * PI)).abs() < 1e-10);
        assert!((m.centroid.x - (192. - 2. * PI) / (48. - PI)).abs() < 1e-10);
        assert!((m.centroid.y - (144. - 2. * PI) / (48. - PI)).abs() < 1e-10);
        assert!((m.centroid.z - 1.5).abs() < 1e-10);
    }
}

fn must_refuse(b: &BrepBodyV2) {
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        assert!(
            write_step(b, ap).is_err(),
            "{ap:?} wrote inconsistent topology or chart"
        );
    }
}
#[test]
fn round_void_wrong_half_keeps_endpoints_but_not_midpoint() {
    let mut b = round_slab();
    let arc = b
        .edges
        .iter_mut()
        .find_map(|e| match &mut e.curve {
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => Some((frame, *radius, *angles)),
            _ => None,
        })
        .unwrap();
    let (f, r, a) = arc;
    let eval = |f: &Plane, t: f64| f.origin + f.x_axis * (r * t.cos()) + f.y_axis * (r * t.sin());
    let t = [a.min, (a.min + a.max) * 0.5, a.max];
    let old = t.map(|t| eval(f, t));
    f.y_axis = f.y_axis * (-1.);
    f.normal = f.normal * (-1.);
    let new = t.map(|t| eval(f, t));
    let d = |i: usize| (old[i] - new[i]).length();
    assert!(d(0) < 1e-12 && d(2) < 1e-12 && (d(1) - 2.).abs() < 1e-12);
    must_refuse(&b);
}
#[test]
fn round_void_rejects_one_wrapped_rail_in_an_unclosed_uv_loop() {
    let mut b = round_slab();
    let mut changed = false;
    for f in &b.faces {
        if !matches!(f.surface, Surface3D::ExtrudedSurface { .. }) {
            continue;
        }
        let l = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .unwrap();
        for id in &l.coedges {
            let c = b.coedges.iter_mut().find(|c| &c.id == id).unwrap();
            if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
                if start[0] == 0. && end[0] == 0. && start[1] != end[1] {
                    start[0] += TAU;
                    end[0] += TAU;
                    changed = true;
                    break;
                }
            }
        }
        if changed {
            break;
        }
    }
    assert!(changed, "fixture must expose the shared rail at U=0");
    must_refuse(&b);
}
#[test]
fn round_void_rejects_nonreciprocal_twin() {
    let mut b = round_slab();
    let id = b.coedges[0].id.clone();
    b.coedges[0].twin = Some(id);
    must_refuse(&b);
}

#[test]
fn round_void_keeps_three_independent_round_holes() {
    let b = slab_with_holes(&[[2., 2.], [6., 4.], [6., 1.5]]);
    validate(&b, 1e-8).unwrap();
    let mass = measure(&b).unwrap();
    assert!((mass.volume - 3. * (48. - 3. * PI)).abs() < 1e-10);
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let disk = write_step(&b, ap).unwrap();
        let restored = read_step(&disk).unwrap();
        assert_eq!(restored, b);
        assert_eq!(write_step(&restored, ap).unwrap(), disk);
    }
}

// Readers may reject at the interchange, topology, or geometric consistency stage.
fn malformed_geometry_result(result: Result<BrepBodyV2, BrepV2Error>) -> bool {
    matches!(
        result,
        Err(BrepV2Error::UnsupportedInterchange(_)
            | BrepV2Error::InvalidTopology { .. }
            | BrepV2Error::InvalidGeometry { .. })
    )
}

#[test]
fn round_void_external_mm_fixture_accepts_both_schemas_and_rejects_false_half_and_uv_gap() {
    // Authored without the TOMO encoder: 8400 x 6100 x 260 mm, R575 hole.
    // The two AP fixtures share an identical data section.
    let raw = include_str!("fixtures/round_void_mm.stp");
    let ap242 = raw.replace(
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));",
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    assert_ne!(ap242, raw);
    for source in [raw, ap242.as_str()] {
        let body = read_step(source)
            .expect("independent STEP slab must be admitted before testing corruptions");
        validate(&body, 1e-8).unwrap();
        assert_eq!(
            (
                body.vertices.len(),
                body.edges.len(),
                body.faces.len(),
                body.loops.len(),
                body.coedges.len()
            ),
            (12, 18, 8, 10, 36)
        );
        let m = measure(&body).unwrap();
        assert!((m.volume - 0.26 * (8.4 * 6.1 - PI * 0.575 * 0.575)).abs() < 1e-10);
        assert!(
            (m.area
                - (2. * (8.4 * 6.1 - PI * 0.575 * 0.575)
                    + 0.26 * (2. * (8.4 + 6.1) + TAU * 0.575)))
                .abs()
                < 1e-9
        );
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            assert_eq!(body, read_step(&write_step(&body, ap).unwrap()).unwrap());
        }
        // These straight outer rails have no pcurves. An infinite LINE may
        // be anchored far from its boundary vertices as long as it is on the
        // same line. A 10 mm sideways shift must never be hidden by the
        // unrelated along-axis distance (10^15 mm), even for parallel lines.
        let outer_rail = "#157=LINE('',#9,#156);";
        assert_eq!(source.matches(outer_rail).count(), 1);
        assert!(!source.contains("#6000="));
        let anchored = |x: &str, z: &str| {
            source.replace(
                outer_rail,
                &format!("#6000=CARTESIAN_POINT('',({x},0.,{z}));\n#157=LINE('',#6000,#156);"),
            )
        };
        assert_eq!(read_step(&anchored("0.", "520.")).unwrap(), body);
        assert_eq!(
            read_step(&anchored("0.", "1000000000000000.")).unwrap(),
            body
        );
        assert!(malformed_geometry_result(read_step(&anchored(
            "10.",
            "1000000000000000."
        ))));
        // Reflect only the 3D half-circle support across its X axis; #55
        // still supports the unmodified wall. Endpoints and arc length are
        // identical, whereas the centre of the trim is on the opposite side.
        let from = "#83=TRIMMED_CURVE('',#55,";
        assert_eq!(source.matches(from).count(), 1);
        let wrong = source.replace(
            from,
            concat!(
                "#10001=DIRECTION('',(0.,0.,-1.));\n",
                "#10002=AXIS2_PLACEMENT_3D('',#53,#10001,#8);\n",
                "#10003=CIRCLE('',#10002,575.);\n",
                "#83=TRIMMED_CURVE('',#10003,"
            ),
        );
        assert!(malformed_geometry_result(read_step(&wrong)));
        // Shift one authored U rail by precisely one turn; its start/end
        // and line basis still agree in 3D, but its incident UV loop gapes.
        let mut gap = source.to_owned();
        for (id, v) in [(174, 0), (175, 1)] {
            let from = format!("#{id}=CARTESIAN_POINT('',(0.,{v}.));");
            assert_eq!(gap.matches(&from).count(), 1);
            gap = gap.replace(&from, &format!("#{id}=CARTESIAN_POINT('',({TAU},{v}.));"));
        }
        assert!(malformed_geometry_result(read_step(&gap)));
        // Changing only the rail's LINE basis leaves exact endpoints, pcurves,
        // topology and vector magnitude unchanged, but the support is transverse.
        let axis = "#171=DIRECTION('',(0.,0.,1.));";
        assert_eq!(source.matches(axis).count(), 1);
        let off_axis = source.replace(axis, "#171=DIRECTION('',(1.,0.,0.));");
        assert!(malformed_geometry_result(read_step(&off_axis)));
        // Ordinary EDGE_CURVE uses vertices to bound an untrimmed LINE. Here
        // SURFACE_CURVE's associated PCURVEs are explicitly finite, so each
        // rail's model curve must have the same finite extent (ISO 10303-42 IP1).
        for (entity, bounded, unbounded) in [(190, 288, 173), (211, 289, 194)] {
            let from = format!("#{entity}=SURFACE_CURVE('',#{bounded},");
            assert_eq!(source.matches(&from).count(), 1);
            let bad = source.replace(&from, &format!("#{entity}=SURFACE_CURVE('',#{unbounded},"));
            assert!(malformed_geometry_result(read_step(&bad)));
        }
    }
}
