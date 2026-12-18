use super::*;
use crate::brep::v2::measure::measure;

const POSITIVE: [(StepSchema, &str, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/blind-well-214-mm.stp"),
        include_str!("fixtures/blind-well-mapped-214.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/blind-well-242-mm.stp"),
        include_str!("fixtures/blind-well-mapped-242.stp"),
    ),
];

// The external mm operator maps (x,y,z) to (q-z,-q+x,q-y) in metres;
// this is a signed permutation with determinant +1, not baked geometry.
const Q: f64 = (1_u64 << 30) as f64;

fn survey_frame() -> Plane {
    Plane {
        origin: Vec3::new(Q, -Q, Q),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z() * -1.,
        normal: Vec3::unit_x() * -1.,
    }
}

// Independent ray parity on straight UV edges; it does not assume a convex,
// rectangular or untrimmed face. All probes deliberately avoid loop boundaries.
fn inside(b: &BrepBodyV2, lid: &LoopId, [u, v]: [f64; 2]) -> bool {
    let ring = b.loops.iter().find(|ring| &ring.id == lid).unwrap();
    ring.coedges.iter().fold(false, |inside, id| {
        let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
        let PCurve2D::Line {
            start: [a, y],
            end: [z, w],
            ..
        } = c.pcurve
        else {
            panic!("fixture expects straight directed trims");
        };
        if (y > v) != (w > v) && u < a + (z - a) * (v - y) / (w - y) {
            !inside
        } else {
            inside
        }
    })
}

fn world_x_hits(b: &BrepBodyV2, y: f64, z: f64) -> Vec<(f64, &str, f64)> {
    let ray = Vec3::new(0., y, z);
    let mut hits = vec![];
    for f in &b.faces {
        let Surface3D::Plane { frame } = f.surface else {
            panic!("all fixture faces should be analytic planes");
        };
        let n = b.placement.world_vector(frame.normal).unwrap();
        if n.x == 0. {
            continue;
        }
        let o = b.placement.world_point(frame.origin).unwrap();
        let distance = (o - ray).dot(n) / n.x;
        if distance < 0. {
            continue;
        }
        let p = (ray + Vec3::unit_x() * distance) - o;
        let u = b.placement.world_vector(frame.x_axis).unwrap();
        let v = b.placement.world_vector(frame.y_axis).unwrap();
        let uv = [p.dot(u), p.dot(v)];
        if inside(b, f.outer_loop.as_ref().unwrap(), uv)
            && f.inner_loops.iter().all(|lid| !inside(b, lid, uv))
        {
            let sign = if f.orientation == Orientation::Forward {
                1.
            } else {
                -1.
            };
            hits.push((distance, f.id.0.as_str(), n.x * sign));
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits
}

#[test]
fn blind_well_mapped_raw_keeps_all_local_keys_and_dual_step_placement() {
    let expected_placement = RigidPlacement::try_from(survey_frame()).unwrap();
    for (input_schema, local_raw, mapped_raw) in POSITIVE {
        let local = read_step(local_raw).unwrap();
        let mapped = read_step(mapped_raw).unwrap();
        assert_eq!(mapped.placement, expected_placement, "{input_schema:?}");
        assert_ne!(mapped.placement, local.placement);
        let mut removed_placement = mapped.clone();
        removed_placement.placement = local.placement;
        assert_eq!(removed_placement, local, "{input_schema:?}");
        assert_eq!(
            (
                mapped.shells.len(),
                mapped.faces.len(),
                mapped.loops.len(),
                mapped.coedges.len(),
                mapped.edges.len(),
                mapped.vertices.len()
            ),
            (1, 16, 18, 72, 36, 24)
        );

        let mass = measure(&mapped).unwrap();
        assert!((mass.volume - 62.).abs() < 1e-10);
        assert!((mass.area - 209.5).abs() < 1e-10);
        assert_eq!(mass.bounds.min, Vec3::new(Q - 1.75, -Q, Q - 8.));
        assert_eq!(mass.bounds.max, Vec3::new(Q, -Q + 10., Q));
        let centroid = Vec3::new(Q - 281. / 496., -Q + 645. / 124., Q - 499. / 124.);
        // The exact rational world centroid is rounded at this coordinate
        // magnitude; a 1 µm bound is a handful of binary64 ULPs here.
        assert!(mass.centroid.distance(centroid) <= 1e-6, "{input_schema:?}");
        let probe = |body: &BrepBodyV2| {
            // A ray through the well mouth must advance to its true floor,
            // not stop at the upper roof or pass through as a shaft.
            assert_eq!(
                world_x_hits(body, -Q + 5., Q - 3.5),
                [(Q - 0.25, "well-floor", -1.), (Q, "underside", 1.)]
            );
            assert_eq!(
                world_x_hits(body, -Q + 6.5, Q - 5.5),
                [(Q - 1.75, "roof", -1.), (Q, "underside", 1.)]
            );
            assert!(world_x_hits(body, -Q - 1., Q - 3.).is_empty());
        };
        probe(&mapped);

        for output_schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let written = write_step(&mapped, output_schema).unwrap();
            assert_eq!(written.matches("=MAPPED_ITEM(").count(), 1);
            assert_eq!(written.matches("=REPRESENTATION_MAP(").count(), 1);
            let reopened = read_step(&written).unwrap();
            assert_eq!(reopened, mapped, "{input_schema:?} -> {output_schema:?}");
            probe(&reopened);
        }
    }
}

fn replace_exactly_one(raw: &str, original: &str, changed: &str) -> String {
    assert_eq!(raw.matches(original).count(), 1, "{original}");
    assert_ne!(original, changed);
    raw.replacen(original, changed, 1)
}

#[test]
fn blind_well_mapped_raw_refuses_second_occurrence_mirror_scale_and_wrong_link() {
    let mut left_handed = survey_frame();
    left_handed.normal = Vec3::unit_x();
    let expected_placement_error = RigidPlacement::try_from(left_handed).unwrap_err();

    for (schema, _, raw) in POSITIVE {
        assert!(read_step(raw).is_ok(), "{schema:?} unmodified input");
        let duplicate = replace_exactly_one(
            raw,
            "#404=SHAPE_REPRESENTATION('survey blind well',(#403),#6);",
            "#404=SHAPE_REPRESENTATION('survey blind well',(#403,#405),#6);\n#405=MAPPED_ITEM('',#402,#401);",
        );
        let mirror = replace_exactly_one(
            raw,
            "#400=DIRECTION('',(-1.,0.,0.));",
            "#400=DIRECTION('',(1.,0.,0.));",
        );
        let scaled = replace_exactly_one(
            raw,
            "#401=CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',#398,#399,#397,1.,#400);",
            "#401=CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',#398,#399,#397,1.001,#400);",
        );
        let detached = replace_exactly_one(
            raw,
            "#395=SHAPE_DEFINITION_REPRESENTATION(#394,#404);",
            "#395=SHAPE_DEFINITION_REPRESENTATION(#394,#387);",
        );
        for (input, diagnostic) in [
            (&duplicate, "nested/multiple mapping instances"),
            (&scaled, "scaled instance is not a rigid placement"),
            (&detached, "ambiguous or detached product shape link"),
        ] {
            assert!(parse(input).is_ok(), "{schema:?} {diagnostic} grammar");
            let rejection = read_step(input);
            assert!(
                matches!(&rejection, Err(BrepV2Error::UnsupportedInterchange(reason))
                    if reason == diagnostic),
                "{schema:?} {diagnostic}: {rejection:?}"
            );
        }
        assert!(parse(&mirror).is_ok(), "{schema:?} mirror grammar");
        let rejection = read_step(&mirror);
        assert!(
            matches!(&rejection, Err(BrepV2Error::Placement(reason))
                if std::mem::discriminant(reason) == std::mem::discriminant(&expected_placement_error)
                    && reason.to_string() == expected_placement_error.to_string()),
            "{schema:?} mirror: {rejection:?}"
        );
    }
}

#[test]
fn blind_well_mapped_raw_checks_source_line_before_world_translation_can_hide_offset() {
    for (_, _, raw) in POSITIVE {
        let mapped = read_step(raw).unwrap();
        let anchor = |y_mm: &str| {
            assert!(!raw.contains("#405="));
            // A far but tangent point lies on the same infinite line.
            // Change its transverse coordinate without moving a topological vertex.
            replace_exactly_one(raw, "#27=LINE('',#9,#26);",
                &format!("#405=CARTESIAN_POINT('',(1000000000000000.,{y_mm},0.));\n#27=LINE('',#405,#26);"))
        };
        // Both transverse offsets disappear on the survey Z lattice. The
        // source-line check must not be performed against those rounded points.
        for y_mm in [0.0000005_f64, 0.000005] {
            assert_eq!(
                mapped
                    .placement
                    .world_point(Vec3::new(1e12, y_mm * 0.001, 0.))
                    .unwrap()
                    .z,
                Q
            );
        }
        let good = anchor("0.0000005");
        let bad = anchor("0.000005");
        assert_eq!(read_step(&good).unwrap(), mapped);
        parse(&bad).unwrap();
        assert!(matches!(read_step(&bad),
            Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("STEP line within 1 nm")));
    }
}
