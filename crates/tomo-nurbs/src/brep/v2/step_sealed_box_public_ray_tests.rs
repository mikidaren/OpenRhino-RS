// Future product gate. Add to step_io.rs as a #[cfg(test)] child only when
// its bounded BREP_WITH_VOIDS importer is wired to public read_step.
// Place the two independent authored .stp files under fixtures/.
use super::*;
use crate::brep::v2::{
    measure::measure,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
};

const RAW: [(StepSchema, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/sealed-box-with-void-214-mm.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/sealed-box-with-void-242-mm.stp"),
    ),
];

#[derive(Debug, PartialEq)]
struct Hit {
    z: f64,
    nz: f64,
    kind: ShellKind,
    shell: Option<String>,
    face: String,
}

fn inside_linear_ring(body: &BrepBodyV2, id: &LoopId, p: [f64; 2]) -> bool {
    let ring = body.loops.iter().find(|r| &r.id == id).unwrap();
    let mut inside = false;
    for key in &ring.coedges {
        let side = body.coedges.iter().find(|c| &c.id == key).unwrap();
        let PCurve2D::Line {
            start: [x0, y0],
            end: [x1, y1],
            ..
        } = side.pcurve
        else {
            panic!("ray witness only admits the authored planar straight-line charts");
        };
        let [x, y] = p;
        let cross = (x1 - x0) * (y - y0) - (y1 - y0) * (x - x0);
        let endpoints_box =
            x0.min(x1) <= x && x <= x0.max(x1) && y0.min(y1) <= y && y <= y0.max(y1);
        assert!(
            !endpoints_box || cross != 0.,
            "choose a strict interior/exterior ray"
        );
        if (y0 > y) != (y1 > y) {
            let x_at_y = x0 + (y - y0) * (x1 - x0) / (y1 - y0);
            inside ^= x < x_at_y;
        }
    }
    inside
}

/// Independent ray oracle from the actual public body records. Ray is vertical
/// in the fixture's unplaced metric frame. It does not infer a face or a void
/// from its AABB, or use a mesh, face-name prefix, or signed-volume conclusion.
fn vertical_hits(body: &BrepBodyV2, [x, y]: [f64; 2], check_source_shell_ids: bool) -> Vec<Hit> {
    assert_eq!(body.placement.frame(), Plane::xy());
    let mut hits = Vec::new();
    for face in &body.faces {
        let Surface3D::Plane { frame } = face.surface else {
            panic!("rectangular sealed witness must have only planar faces");
        };
        if frame.normal.z == 0. {
            continue; // vertical ray is parallel to the four exterior walls
        }
        assert_eq!(frame.normal.z.abs(), 1.);
        let z = frame.origin.z;
        let q = Vec3::new(x, y, z) - frame.origin;
        let uv = [q.dot(frame.x_axis), q.dot(frame.y_axis)];
        if !inside_linear_ring(body, face.outer_loop.as_ref().unwrap(), uv)
            || face
                .inner_loops
                .iter()
                .any(|l| inside_linear_ring(body, l, uv))
        {
            continue;
        }
        let mut owned = body
            .shells
            .iter()
            .filter(|shell| shell.faces.contains(&face.id));
        let shell = owned.next().expect("unowned face");
        assert!(owned.next().is_none(), "multiple owners for {}", face.id.0);
        hits.push(Hit {
            z,
            nz: if face.orientation == Orientation::Forward {
                frame.normal.z
            } else {
                -frame.normal.z
            },
            kind: shell.kind,
            shell: check_source_shell_ids.then(|| shell.id.0.clone()),
            face: face.id.0.clone(),
        });
    }
    hits.sort_by(|a, b| a.z.total_cmp(&b.z));
    hits
}

fn material_intervals(hits: &[Hit]) -> Vec<[f64; 2]> {
    assert_eq!(hits.len() % 2, 0);
    hits.chunks_exact(2)
        .map(|p| {
            assert_eq!(
                (p[0].nz, p[1].nz),
                (-1., 1.),
                "material crossing did not alternate"
            );
            assert!(p[0].z < p[1].z);
            [p[0].z, p[1].z]
        })
        .collect()
}

fn through_comparison() -> BrepBodyV2 {
    let rect = |q: [[f64; 2]; 4]| {
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: q[i],
                end: q[(i + 1) % 4],
            })
            .collect()
    };
    create_extrude_profile(
        BodyId("identical footprint through-hole control".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: rect([[0., 0.], [8., 0.], [8., 6.], [0., 6.]]),
            holes: vec![rect([[1., 2.], [1., 5.], [3., 5.], [3., 2.]])],
        },
        Vec3::new(0., 0., 4.),
        1e-9,
    )
    .unwrap()
}

#[test]
fn sealed_box_public_read_keeps_four_ray_roles_and_cannot_be_a_through_hole() {
    let through = through_comparison();
    validate(&through, 1e-9).unwrap();
    assert_eq!(through.shells.len(), 1);
    assert_eq!(through.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        through
            .faces
            .iter()
            .filter(|f| !f.inner_loops.is_empty())
            .count(),
        2
    );
    assert!(vertical_hits(&through, [2., 3.], false).is_empty());
    assert_eq!(
        material_intervals(&vertical_hits(&through, [7., 5.5], false)),
        [[0., 4.]]
    );
    let tm = measure(&through).unwrap();
    assert!((tm.volume - 168.).abs() < 1e-10);
    assert!((tm.area - 236.).abs() < 1e-10);
    assert!(tm.centroid.distance(Vec3::new(30. / 7., 41. / 14., 2.)) < 1e-10);

    let expected = [
        Hit {
            z: 0.,
            nz: -1.,
            kind: ShellKind::Outer,
            shell: Some("outer closed shell".into()),
            face: "outer:bottom".into(),
        },
        Hit {
            z: 1.,
            nz: 1.,
            kind: ShellKind::Void,
            shell: Some("cavity closed shell".into()),
            face: "cavity:bottom".into(),
        },
        Hit {
            z: 3.,
            nz: -1.,
            kind: ShellKind::Void,
            shell: Some("cavity closed shell".into()),
            face: "cavity:top".into(),
        },
        Hit {
            z: 4.,
            nz: 1.,
            kind: ShellKind::Outer,
            shell: Some("outer closed shell".into()),
            face: "outer:top".into(),
        },
    ];
    for (schema, raw) in RAW {
        let d = parse(raw).unwrap();
        let outer = d.args(136, "CLOSED_SHELL", 2).unwrap();
        let cavity = d.args(267, "CLOSED_SHELL", 2).unwrap();
        assert!(outer[1].refs().unwrap().starts_with(&[80, 91]));
        assert!(cavity[1].refs().unwrap().starts_with(&[211, 222]));
        let void = d.args(268, "ORIENTED_CLOSED_SHELL", 4).unwrap();
        assert_eq!(void[2].id().unwrap(), 267);
        assert_eq!(void[3].sense().unwrap(), Orientation::Reversed);
        let solid = d.args(269, "BREP_WITH_VOIDS", 3).unwrap();
        assert_eq!(solid[1].id().unwrap(), 136);
        assert_eq!(solid[2].refs().unwrap(), [268]);

        let body = read_step(raw).unwrap();
        validate(&body, 1e-9).unwrap();
        assert_eq!(
            (
                body.shells.len(),
                body.faces.len(),
                body.edges.len(),
                body.vertices.len()
            ),
            (2, 12, 24, 16)
        );
        assert!(body.faces.iter().all(|f| f.inner_loops.is_empty()));
        assert_eq!(
            body.shells
                .iter()
                .filter(|s| s.kind == ShellKind::Outer)
                .count(),
            1
        );
        assert_eq!(
            body.shells
                .iter()
                .filter(|s| s.kind == ShellKind::Void)
                .count(),
            1
        );

        let hits = vertical_hits(&body, [2., 3.], true);
        assert_eq!(hits, expected, "{schema:?}");
        assert_eq!(material_intervals(&hits), [[0., 1.], [3., 4.]]);
        assert_eq!(
            material_intervals(&vertical_hits(&body, [7., 5.5], false)),
            [[0., 4.]]
        );

        let m = measure(&body).unwrap();
        assert!((m.volume - 180.).abs() < 1e-10);
        assert!((m.area - 240.).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(62. / 15., 89. / 30., 2.)) < 1e-10);
        assert_eq!(m.bounds.min, Vec3::zero());
        assert_eq!(m.bounds.max, Vec3::new(8., 6., 4.));
    }
}

#[test]
fn sealed_box_public_step_preserves_shell_order_and_one_rigid_placement() {
    for (_, raw) in RAW {
        let mut b = read_step(raw).unwrap();
        b.shells.reverse();
        b.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(12., -5., 8.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        })
        .unwrap();
        let expected = measure(&b).unwrap();
        assert!((expected.volume - 180.).abs() < 1e-10 && (expected.area - 240.).abs() < 1e-10);
        assert_eq!(expected.bounds.min, Vec3::new(12., -5., 8.));
        assert_eq!(expected.bounds.max, Vec3::new(16., 3., 14.));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(&b, schema).unwrap();
            assert_eq!(text.matches("=BREP_WITH_VOIDS(").count(), 1);
            assert_eq!(text.matches("=ORIENTED_CLOSED_SHELL(").count(), 1);
            assert_eq!(text.matches("=MAPPED_ITEM(").count(), 1);
            let reopened = read_step(&text).unwrap();
            assert_eq!(reopened, b);
            assert_eq!(reopened.shells[0].kind, ShellKind::Void);
            assert_eq!(write_step(&reopened, schema).unwrap(), text);
        }
    }
}
