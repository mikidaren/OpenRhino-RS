use super::*;
use crate::brep::v2::primitives::create_box;
use crate::brep::v2::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};

fn line_info(s: &str) -> (u64, u64, u64, u64, u64, f64) {
    let d = parse(s).unwrap();
    for e in d.0.values().filter(|e| e.is("EDGE_CURVE")) {
        let e = e.args("EDGE_CURVE", 5).unwrap();
        let lin = e[3].id().unwrap();
        let l = d.args(lin, "LINE", 3).unwrap();
        let p = l[1].id().unwrap();
        let vector = l[2].id().unwrap();
        let args = d.args(vector, "VECTOR", 3).unwrap();
        let direction = args[1].id().unwrap();
        let a = d.args(e[1].id().unwrap(), "VERTEX_POINT", 2).unwrap()[1]
            .id()
            .unwrap();
        let z = d.args(e[2].id().unwrap(), "VERTEX_POINT", 2).unwrap()[1]
            .id()
            .unwrap();
        let start = d.triple(a, "CARTESIAN_POINT").unwrap();
        let end = d.triple(z, "CARTESIAN_POINT").unwrap();
        let dir = d.triple(direction, "DIRECTION").unwrap().normalize();
        if start == Vec3::zero() && dir == Vec3::unit_x() && end.y == 0. && end.z == 0. {
            return (lin, p, vector, direction, a, end.x);
        }
    }
    panic!("no directed X edge from origin");
}

fn box_body(x: f64) -> BrepBodyV2 {
    create_box(
        BodyId("large exact planar LINE".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        x,
        3.,
        2.,
    )
    .unwrap()
}
fn replace(s: &str, old: &str, new: &str) -> String {
    assert_eq!(s.matches(old).count(), 1, "{old}");
    s.replacen(old, new, 1)
}
fn anchor(s: &str, info: (u64, u64, u64, u64, u64, f64), x: f64, y: f64) -> String {
    let (l, p, v, _, _, _) = info;
    let d = parse(s).unwrap();
    let extra = d.0.keys().next_back().unwrap() + 1;
    replace(
        s,
        &format!("#{l}=LINE('',#{p},#{v});"),
        &format!(
            "#{extra}=CARTESIAN_POINT('',({},{},0.));\n#{l}=LINE('',#{extra},#{v});",
            real(x),
            real(y)
        ),
    )
}

#[test]
fn planar_step_line_fence_accepts_exact_far_anchor_and_refuses_real_offset() {
    let open = create_planar_srf(
        BodyId("open planar LINE".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: [
                ([0., 0.], [4., 0.]),
                ([4., 0.], [4., 3.]),
                ([4., 3.], [0., 3.]),
                ([0., 3.], [0., 0.]),
            ]
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .to_vec(),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();
    for model in [box_body(4.), open] {
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let raw = write_step(&model, schema).unwrap();
            let info = line_info(&raw);
            let good = anchor(&raw, info, 1e12, 0.);
            assert_eq!(read_step(&good).unwrap(), model);
            let bad = anchor(&raw, info, 1e12, 0.01);
            assert!(parse(&bad).is_ok());
            // 10 mm below the old relative budget 128 eps × 10^12 m;
            // both nominal vertices nevertheless lie 10 mm off the LINE.
            assert!(
                matches!(read_step(&bad),Err(BrepV2Error::UnsupportedInterchange(e)) if e.contains("both rail vertices on the STEP line within 1 nm"))
            );
        }
    }
}
#[test]
fn planar_step_line_fence_checks_the_far_endpoint_after_start_matches() {
    let long = box_body(10_000.);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = write_step(&long, schema).unwrap();
        let (_, _, _, dir, _, length) = line_info(&raw);
        assert_eq!(length, 10_000.);
        let line = raw
            .lines()
            .find(|s| s.starts_with(&format!("#{dir}=DIRECTION(")))
            .unwrap();
        let altered = replace(&raw, line, &format!("#{dir}=DIRECTION('',(1.,5.E-13,0.));"));
        assert!(parse(&altered).is_ok());
        assert!(
            matches!(read_step(&altered),Err(BrepV2Error::UnsupportedInterchange(e)) if e.contains("both rail vertices on the STEP line within 1 nm"))
        );
    }
}

#[test]
fn planar_step_line_fence_measures_one_raw_offset_in_actual_length_units_and_norm() {
    let mm = include_str!("fixtures/planar-far-line-mm.stp");
    let cm = include_str!("fixtures/planar-far-line-cm.stp");
    for (source, decimal, allowed) in [
        (mm, "1000000000000000.", true),
        (cm, "100000000000000.", false),
    ] {
        let b = read_step(source).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        let record = source
            .lines()
            .find(|l| l.contains(&format!("({decimal},0.,0.)")))
            .unwrap();
        let old = format!("({decimal},0.,0.)");
        let changed = replace(
            source,
            record,
            &record.replace(&old, &format!("({decimal},5.E-7,0.)")),
        );
        assert!(parse(&changed).is_ok());
        let r = read_step(&changed);
        if allowed {
            assert_eq!(r.unwrap(), b);
        } else {
            assert!(
                matches!(r,Err(BrepV2Error::UnsupportedInterchange(e)) if e.contains("within 1 nm"))
            );
        }
        if allowed {
            let threshold = |raw: &str| {
                let changed = replace(
                    source,
                    record,
                    &record.replace(&old, &format!("({decimal},{raw},{raw})")),
                );
                read_step(&changed)
            };
            assert_eq!(threshold("6.E-7").unwrap(), b);
            assert!(
                matches!(threshold("8.E-7"),Err(BrepV2Error::UnsupportedInterchange(e)) if e.contains("within 1 nm"))
            );
        }
    }
}

#[test]
fn planar_step_line_fence_preserves_far_exact_diagonal_in_decoded_raw_coordinates() {
    let points = [[0., 0.], [4., 4.], [3., 5.], [-1., 1.]];
    let b = create_planar_srf(
        BodyId("authored diagonal".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = write_step(&b, schema).unwrap();
        let d = parse(&raw).unwrap();
        let (line, pt, vector) =
            d.0.iter()
                .find_map(|(&id, row)| {
                    if !row.is("LINE") {
                        return None;
                    }
                    let a = row.args("LINE", 3).unwrap();
                    let pt = a[1].id().unwrap();
                    let vector = a[2].id().unwrap();
                    let dir = d.args(vector, "VECTOR", 3).unwrap()[1].id().unwrap();
                    let dir = d.triple(dir, "DIRECTION").unwrap();
                    if dir.x > 0. && dir.x == dir.y && dir.z == 0. {
                        Some((id, pt, vector))
                    } else {
                        None
                    }
                })
                .unwrap();
        let n = d.0.keys().next_back().unwrap() + 1;
        let retarget = |y| {
            replace(
                &raw,
                &format!("#{line}=LINE('',#{pt},#{vector});"),
                &format!(
                    "#{n}=CARTESIAN_POINT('',(1000000.,{y},0.));\n#{line}=LINE('',#{n},#{vector});"
                ),
            )
        };
        assert_eq!(read_step(&retarget("1000000.")).unwrap(), b);
        assert!(read_step(&retarget("1000000.000000005")).is_err());
    }
    let y0 = 16_777_216_000.000_002;
    let y1 = 16_777_216_000.000_004;
    assert_eq!(y0 * 0.001, y1 * 0.001);
    assert!((y1 - y0) * 0.001 > 1e-9);
    let dir = Vec3::unit_x();
    let start = Vec3::new(0., y0, 0.);
    assert!(!planar_source_vertex_on_line(
        start,
        Vec3::new(0., y1, 0.),
        dir,
        dir,
        0.001
    ));
}
