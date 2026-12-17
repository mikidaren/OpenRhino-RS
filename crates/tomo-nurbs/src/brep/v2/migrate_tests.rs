use super::*;
use serde_json::{json, Value};

fn raw(mut req: Value) -> Value {
    req["protocolVersion"] = json!(1);
    req["unit"] = json!("m");
    req["shellId"] = json!("arch-A");
    let res: Value =
        serde_json::from_str(&crate::brep::body_command_json(&req.to_string())).unwrap();
    assert_eq!(res["ok"], true, "{res}");
    res["body"].clone()
}

#[test]
fn migrates_original_v1_handles_local_geometry_and_placement() {
    let mut v = raw(
        json!({"op":"createBox","dims":[3,4,2],"placement":Plane{origin:Vec3::new(100000000.,50.,0.),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_z(),normal:Vec3::unit_x()}}),
    );
    for name in ["vertices", "edges", "coedges", "loops", "faces"] {
        v[name].as_array_mut().unwrap().reverse();
    }
    let m = migrate_v1_json(BodyId("destination".into()), &v.to_string()).unwrap();
    let b = m.body;
    assert_eq!(b.vertices.len(), 8);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.coedges.len(), 24);
    assert_eq!(b.shells[0].id.0, "arch-A");
    assert_eq!(b.placement.frame().origin.x, 1e8);
    assert_eq!(json!(m.top_face_id), v["shell"]["topFace"]);
    for c in &b.coedges {
        let old = v["coedges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == c.id.0)
            .unwrap();
        assert_eq!(json!(c.edge), old["edge"]);
        assert_eq!(json!(c.twin), old["twin"]);
        assert_eq!(c.orientation == Orientation::Reversed, old["reversed"]);
    }
    for face in &b.faces {
        let Surface3D::Plane { frame } = face.surface else {
            panic!("legacy planar face was changed")
        };
        let rim = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == face.outer_loop.as_ref())
            .unwrap();
        for id in &rim.coedges {
            let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                panic!("legacy line was changed")
            };
            let edge = b.edges.iter().find(|e| e.id == c.edge).unwrap();
            let Curve3D::Line { start: a, end: z } = edge.curve else {
                panic!("legacy line was changed")
            };
            let (p, q) = if c.orientation == Orientation::Reversed {
                (z, a)
            } else {
                (a, z)
            };
            assert!(frame.point_at(start[0], start[1]).distance(p) < 1e-12);
            assert!(frame.point_at(end[0], end[1]).distance(q) < 1e-12);
        }
    }
    assert_eq!(
        decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap(),
        b
    );
}

#[test]
fn preserves_v1_hole_and_rejects_broken_or_unknown_fields() {
    let mut v = raw(
        json!({"op":"createProfile","outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.2}),
    );
    for f in v["faces"].as_array_mut().unwrap() {
        f["loops"].as_array_mut().unwrap().reverse();
    }
    let m = migrate_v1_json(BodyId("p".into()), &v.to_string()).unwrap();
    assert_eq!(
        m.body
            .faces
            .iter()
            .filter(|f| f.inner_loops.len() == 1)
            .count(),
        2
    );
    let mut corrupt = v.clone();
    corrupt["coedges"][0]["twin"] = json!("bogus");
    assert!(migrate_v1_json(BodyId("p".into()), &corrupt.to_string()).is_err());
    v["vertices"][0]["unknown"] = json!(false);
    assert!(migrate_v1_json(BodyId("p".into()), &v.to_string()).is_err());
    let mut wire = json!(m.body);
    wire["faces"][0]["surface"]["frame"]["origin"]["bogus"] = json!(false);
    assert!(decode_v2_json(&wire.to_string()).is_err());
    let wire = serde_json::to_string(&m.body)
        .unwrap()
        .replacen("\"x\":", "\"x\":0,\"x\":", 1);
    assert!(decode_v2_json(&wire).is_err());
}

#[test]
fn legacy_box_reuses_exact_rational_nets_and_builds_twins() {
    let src = BrepSolid::box_solid(Vec3::new(0., 2., -10.), 2., 4., 8.);
    let m =
        migrate_solid_json(BodyId("box".into()), &serde_json::to_string(&src).unwrap()).unwrap();
    assert_eq!(m.name, src.name);
    let b = m.body;
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.coedges.len(),
            b.faces.len()
        ),
        (8, 12, 24, 6)
    );
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert!(b.coedges.iter().all(|c| c.twin.is_some()));
    for (f, old) in b.faces.iter().zip(&src.faces) {
        assert_eq!(
            f.surface,
            Surface3D::NurbsSurface {
                surface: old.surface.clone()
            }
        );
    }
    assert_eq!(
        decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap(),
        b
    );
}

#[test]
fn legacy_open_face_retains_rational_freeform_and_reversed_orientation() {
    let mut s = NurbsSurface::plane(Plane::xy(), 4., 4.);
    s.control_points[3].weight = 0.625;
    s.control_points[3].pos.z = 3.5;
    let mut src = BrepSolid::from_surface(s.clone(), "saddle");
    src.faces[0].reversed = true;
    let m = migrate_solid(BodyId("surface".into()), &src).unwrap();
    assert_eq!(
        m.body.faces[0].surface,
        Surface3D::NurbsSurface { surface: s }
    );
    assert_eq!(m.body.faces[0].orientation, Orientation::Reversed);
    assert_eq!(m.body.shells[0].kind, ShellKind::Open);
    assert!(m.body.coedges.iter().all(|c| c.twin.is_none()));
}

#[test]
fn planar_trim_hole_and_strict_non_affine_refusal() {
    let s = NurbsSurface::plane(Plane::xy(), 2., 3.);
    let polys = vec![
        vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        vec![[0.25, 0.25], [0.25, 0.5], [0.5, 0.5], [0.5, 0.25]],
    ];
    let f = BrepFace::from_uv_loops(s, polys, false);
    let mut src = BrepSolid {
        name: "perforated".into(),
        faces: vec![f.unwrap()],
        closed: false,
    };
    let m = migrate_solid(BodyId("p".into()), &src).unwrap();
    assert_eq!(m.body.faces[0].inner_loops.len(), 1);
    src.faces[0].surface.control_points[3].pos.z += 1.;
    assert!(matches!(
        migrate_solid(BodyId("p".into()), &src),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn malformed_solid_refuses_unknown_fields_broken_knots_and_unmatched_faces() {
    let src = BrepSolid::box_solid(Vec3::zero(), 2., 2., 2.);
    let mut w = json!(src);
    w["faces"][0]["surface"]["control_points"][0]["pos"]["intruder"] = json!(0);
    assert!(migrate_solid_json(BodyId("b".into()), &w.to_string()).is_err());
    let mut t = src.clone();
    t.faces.pop();
    assert!(matches!(
        migrate_solid(BodyId("b".into()), &t),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut t = src;
    t.faces[0].surface.num_u = usize::MAX;
    assert!(migrate_solid(BodyId("b".into()), &t).is_err());
}

#[test]
fn legacy_rotational_solids_preserve_every_surface_pole_and_periodic_seam() {
    for (old, vef) in [
        (BrepSolid::cylinder(Vec3::zero(), 2., 3.), (4, 5, 3)),
        (BrepSolid::cone(Vec3::zero(), 2., 3.), (3, 3, 2)),
        (BrepSolid::sphere(Vec3::zero(), 2.), (2, 1, 1)),
        (BrepSolid::torus(Vec3::zero(), 3., 1.), (1, 2, 1)),
    ] {
        let m = migrate_solid(BodyId("part".into()), &old).unwrap();
        assert!(
            m.seam_deviation_bound > 0. && m.seam_deviation_bound < 1e-13,
            "{}",
            old.name
        );
        assert_eq!(
            (
                m.body.vertices.len(),
                m.body.edges.len(),
                m.body.faces.len()
            ),
            vef
        );
        for (face, f) in m.body.faces.iter().zip(&old.faces) {
            let Surface3D::NurbsSurface { surface } = &face.surface else {
                panic!("surface was not retained")
            };
            assert_eq!(surface, &f.surface);
            // Canonical legacy natural-boundary builder recovers every input
            // trim, including each side of a nearly coincident periodic seam.
            assert_eq!(BrepFace::new(surface.clone()).loops, f.loops);
        }
        let b = &m.body;
        for c in &b.coedges {
            let twin = b
                .coedges
                .iter()
                .find(|x| Some(&x.id) == c.twin.as_ref())
                .unwrap();
            assert_eq!(Some(&c.id), twin.twin.as_ref());
            assert_eq!(c.edge, twin.edge);
            assert_ne!(c.orientation, twin.orientation);
        }
        assert_eq!(
            decode_v2_json(&serde_json::to_string(b).unwrap()).unwrap(),
            *b
        );
    }
}

#[test]
fn near_corners_do_not_weld_an_edge_with_different_interior() {
    let mut old = BrepSolid::sphere(Vec3::zero(), 2.);
    let s = &mut old.faces[0].surface;
    // Both seam endpoints remain the same poles; bend one interior control
    // point on one side only. Endpoint or finite sampling must not certify it.
    let cp = &mut s.control_points[s.num_v];
    cp.pos.y += 1e-10;
    old.faces[0] = BrepFace::new(s.clone());
    assert!(matches!(
        migrate_solid(BodyId("part".into()), &old),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
