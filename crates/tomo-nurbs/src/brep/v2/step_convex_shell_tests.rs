use super::*;
use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use crate::brep::v2::transform::copy_body;
const T: f64 = 1e-9;
fn prism(id: &str, a: f64, b: f64, z: f64, h: f64) -> BrepBodyV2 {
    let xy = [[a, a], [b, a], [a, b]];
    polygon(id, &xy, z, h)
}
fn polygon(id: &str, xy: &[[f64; 2]], z: f64, h: f64) -> BrepBodyV2 {
    let outer = xy
        .iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., z),
                ..Plane::xy()
            },
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., h),
        T,
    )
    .unwrap()
}
// Author the sloping wall chart explicitly (45-degree line + vertical).
// Generic Extrude legitimately uses a tangent that can differ by one ULP
// from STEP's unit-direction convention; exchanging that *different* input
// is tested separately, never fixed up in the writer.
fn diagonal_chart(b: &mut BrepBodyV2) {
    let q = std::f64::consts::FRAC_1_SQRT_2;
    for face in &mut b.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            panic!("planar fixture")
        };
        if frame.normal.x == 0. || frame.normal.y == 0. {
            continue;
        }
        let nx = q.copysign(frame.normal.x);
        let ny = q.copysign(frame.normal.y);
        frame.x_axis = Vec3::new(-ny, nx, 0.);
        frame.y_axis = Vec3::unit_z();
        frame.normal = Vec3::new(nx, ny, 0.);
        let ring = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == face.outer_loop.as_ref())
            .unwrap();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for cid in &ring.coedges {
            let c = b.coedges.iter_mut().find(|c| &c.id == cid).unwrap();
            let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
            let Curve3D::Line { start, end } = e.curve else {
                panic!("line fixture")
            };
            let project = |p: Vec3| {
                let d = p - frame.origin;
                [d.dot(frame.x_axis), d.z]
            };
            let (a, z) = if c.orientation == Orientation::Forward {
                (project(start), project(end))
            } else {
                (project(end), project(start))
            };
            c.pcurve = PCurve2D::Line {
                start: a,
                end: z,
                domain: UNIT,
            };
            for uv in [a, z] {
                for k in 0..2 {
                    lo[k] = lo[k].min(uv[k]);
                    hi[k] = hi[k].max(uv[k]);
                }
            }
        }
        face.domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
    }
}
fn pair(canonical: bool) -> BrepBodyV2 {
    let mut outer = prism("outer", 0., 8., 0., 4.);
    let mut inner = copy_body(&prism("input", 1., 4., 1., 2.), BodyId("inner".into()), T)
        .unwrap()
        .body;
    if canonical {
        diagonal_chart(&mut outer);
        diagonal_chart(&mut inner);
    }
    assemble(outer, inner)
}
fn assemble(mut outer: BrepBodyV2, mut inner: BrepBodyV2) -> BrepBodyV2 {
    inner.shells[0].kind = ShellKind::Void;
    let id = inner.shells[0].id.clone();
    void_orientation::orient_planar_void(&mut inner, &id, true).unwrap();
    outer.shells.extend(inner.shells);
    outer.faces.extend(inner.faces);
    outer.loops.extend(inner.loops);
    outer.coedges.extend(inner.coedges);
    outer.edges.extend(inner.edges);
    outer.vertices.extend(inner.vertices);
    outer
}
// Optional test-only artifact delivery for independent CAD readback. No
// file is written unless the tester explicitly supplies an output folder.
fn external_artifact(tag: &str, schema: StepSchema, text: &str) {
    if let Some(dir) = std::env::var_os("TOMO_FREECAD_WITNESS_DIR") {
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.is_dir());
        std::fs::write(dir.join(format!("{tag}-{schema:?}.step")), text).unwrap();
    }
}
#[test]
fn step_convex_shell_box_command_exchanges_actual_material_volume() {
    use crate::brep::v2::{fillet::shell_offset::shell_solid, primitives::create_box};
    let p = create_box(
        BodyId("external-box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        6.,
        4.,
        2.,
    )
    .unwrap();
    let shell = shell_solid(&p, ShellId("void".into()), 0.25, T).unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&shell.body, schema).unwrap();
        assert_eq!(read_step(&s).unwrap(), shell.body);
        external_artifact("shell-command-box", schema, &s);
    }
}
#[test]
fn step_convex_shell_real_ap214_ap242_nested_triangular_shell_roundtrip() {
    let b = pair(true);
    assert_eq!(certify_native(&b).unwrap(), (0, 1));
    let m = crate::brep::v2::measure::measure(&b).unwrap();
    assert!((m.volume - (8. * 8. * 0.5 * 4. - 3. * 3. * 0.5 * 2.)).abs() < 1e-9);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, schema).unwrap();
        assert!(s.contains("BREP_WITH_VOIDS"));
        assert_eq!(read_step(&s).unwrap(), b);
        external_artifact("oblique-shell-pair", schema, &s);
    }
}
fn changed_row(text: &str, id: u64, replacement: String) -> String {
    let name = format!("#{id}=");
    let begin = text.find(&name).unwrap();
    let end = begin + text[begin..].find(';').unwrap() + 1;
    format!("{}{name}{replacement};{}", &text[..begin], &text[end..])
}
#[test]
fn step_convex_shell_raw_line_drift_and_swapped_roles_fail_closed() {
    let s = write_step(&pair(true), StepSchema::Ap242).unwrap();
    let d = parse(&s).unwrap();
    let solid = d.unique("BREP_WITH_VOIDS").unwrap();
    let plan = sealed_box_void_plan::certify_source_plan(&d, solid, 1.).unwrap();
    let ei = *plan.outer.edges.keys().next().unwrap();
    let e = d.args(ei, "EDGE_CURVE", 5).unwrap();
    let l = d.args(e[3].id().unwrap(), "LINE", 3).unwrap();
    let v = d.args(l[2].id().unwrap(), "VECTOR", 3).unwrap();
    let di = v[1].id().unwrap();
    let mut direction = d.triple(di, "DIRECTION").unwrap();
    if direction.z == 0. {
        direction.z = 1e-13
    } else {
        direction.x = 1e-13
    }
    let s1 = changed_row(
        &s,
        di,
        format!(
            "DIRECTION('',({},{},{}))",
            direction.x, direction.y, direction.z
        ),
    );
    assert!(
        read_step(&s1).is_err(),
        "sub-tolerance skewed line accepted"
    );
    let s2 = changed_row(
        &s,
        plan.wrapper,
        format!(
            "ORIENTED_CLOSED_SHELL('',*,#{},.T.)",
            plan.void_element.shell
        ),
    );
    assert!(
        read_step(&s2).is_err(),
        "forward void wrapper silently accepted"
    );
    let s3 = changed_row(
        &s,
        plan.wrapper,
        format!("ORIENTED_CLOSED_SHELL('',*,#{},.F.)", plan.outer.shell),
    );
    let s3 = changed_row(
        &s3,
        solid,
        format!(
            "BREP_WITH_VOIDS('outer',#{},(#{}))",
            plan.void_element.shell, plan.wrapper
        ),
    );
    assert!(
        read_step(&s3).is_err(),
        "larger shell accepted as contained"
    );
}
#[test]
fn step_convex_shell_nonrectangular_command_builds_a_valid_material_void() {
    use crate::brep::v2::fillet::shell_offset::shell_solid;
    let p = prism("tool-profile", 0., 8., 0., 4.);
    let h = 0.25;
    let shell = shell_solid(&p, ShellId("new-cavity".into()), h, T).unwrap();
    crate::brep::v2::validate::validate(&shell.body, T).unwrap();
    let side = 8. - (2. + 2.0_f64.sqrt()) * h;
    let vol = 128. - (0.5 * side * side * (4. - 2. * h));
    assert!(
        (crate::brep::v2::measure::measure(&shell.body)
            .unwrap()
            .volume
            - vol)
            .abs()
            < 1e-8
    );
}

#[test]
fn step_convex_shell_does_not_rewrite_an_unrepresentable_authored_chart() {
    let b = pair(false);
    // Even when its exact source LINE/PLANE topology reopens legally, this
    // particular authored chart is not bit-preserved by STEP normalization.
    assert!(matches!(
        write_step(&b, StepSchema::Ap242),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
}

#[test]
fn step_convex_shell_rejects_discarded_decimal_digits_on_real_source_support() {
    let s = write_step(&pair(true), StepSchema::Ap242).unwrap();
    let d = parse(&s).unwrap();
    let plan =
        sealed_box_void_plan::certify_source_plan(&d, d.unique("BREP_WITH_VOIDS").unwrap(), 1.)
            .unwrap();
    let args = plan
        .outer
        .vertices
        .iter()
        .map(|vid| {
            let pt = d.args(*vid, "VERTEX_POINT", 2).unwrap()[1].id().unwrap();
            (pt, d.triple(pt, "CARTESIAN_POINT").unwrap())
        })
        .find(|(_, v)| v.x == 8.)
        .unwrap();
    let (pt, v) = args;
    for (x, kept) in [("80.00E-1", true), ("8.00000000000000000000001", false)] {
        assert_eq!(x.parse::<f64>().unwrap(), 8.);
        let changed = changed_row(
            &s,
            pt,
            format!("CARTESIAN_POINT('',({x},{},{}))", real(v.y), real(v.z)),
        );
        assert_eq!(read_step(&changed).is_ok(), kept);
    }
}

// Equal vertex/edge/face counts alone cannot identify geometric support.
// Build both operands with the public generic profile extrusion.
#[test]
fn step_convex_shell_legacy_counts_do_not_override_oblique_supports() {
    let mut outer = polygon(
        "outer",
        &[
            [1., 0.],
            [7., 0.],
            [8., 1.],
            [8., 7.],
            [7., 8.],
            [1., 8.],
            [0., 7.],
            [0., 1.],
        ],
        0.,
        4.,
    );
    diagonal_chart(&mut outer);
    let inner = copy_body(
        &polygon("source", &[[2., 2.], [6., 2.], [6., 6.], [2., 6.]], 1., 2.),
        BodyId("inner".into()),
        T,
    )
    .unwrap()
    .body;
    let b = assemble(outer, inner);
    assert!(sealed_u_void_writer::candidate(&b)); // the historical count-only discriminator
    assert!(candidate(&b));
    let m = crate::brep::v2::measure::measure(&b).unwrap();
    assert!((m.volume - 216.).abs() < 1e-9);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(read_step(&write_step(&b, schema).unwrap()).unwrap(), b);
    }
}
