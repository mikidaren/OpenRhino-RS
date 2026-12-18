use super::*;
use crate::brep::v2::{
    primitives::{create_cylinder, create_sphere},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId,
};

fn sheet(id: &str, frame: Plane) -> BrepBodyV2 {
    let vertices = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
    create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame,
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: vertices[i],
                    end: vertices[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap()
}

fn xy(z: f64) -> Plane {
    Plane {
        origin: Vec3::new(0., 0., z),
        ..Plane::xy()
    }
}
fn yz(x: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, 0., 0.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    }
}
fn tube() -> BrepBodyV2 {
    create_cylinder(
        BodyId("cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.,
        10.,
    )
    .unwrap()
}
fn tube_face(c: &BrepBodyV2) -> &FaceId {
    &c.faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap()
        .id
}
fn one(result: SupportIntersection) -> SsiBranch {
    let SupportIntersection::Transverse(mut a) = result else {
        panic!("not transverse: {result:?}");
    };
    assert_eq!(a.len(), 1);
    a.pop().unwrap()
}

#[test]
fn plane_plane_retains_unbounded_direction_and_both_authored_uv_traces() {
    let l = sheet("horizontal", xy(2.));
    let r = sheet("vertical", yz(3.));
    let l_id = &l.faces[0].id;
    let r_id = &r.faces[0].id;
    let trace = one(intersect_supports(&l, l_id, &r, r_id).unwrap());
    // The finite left square ends at x=1, so this specifically demonstrates
    // support intersection, not a fabricated trim overlap.
    assert_eq!(
        trace.curve,
        SsiCurve::Line {
            origin: Vec3::new(3., 0., 2.),
            direction: Vec3::unit_y()
        }
    );
    assert_eq!(
        trace.charts[0].owner,
        TopologyRef {
            body: l.id.clone(),
            entity: TopologyId::Face(l_id.clone())
        }
    );
    assert_eq!(
        trace.charts[1].owner,
        TopologyRef {
            body: r.id.clone(),
            entity: TopologyId::Face(r_id.clone())
        }
    );
    assert_eq!(
        trace.plane_line_map(0).unwrap(),
        SsiAffineUv {
            origin: [3., 0.],
            direction: [0., 1.]
        }
    );
    assert_eq!(
        trace.plane_line_map(1).unwrap(),
        SsiAffineUv {
            origin: [0., 2.],
            direction: [1., 0.]
        }
    );
    let reverse = one(intersect_supports(&r, r_id, &l, l_id).unwrap());
    assert_eq!(
        reverse.curve,
        SsiCurve::Line {
            origin: Vec3::new(3., 0., 2.),
            direction: -Vec3::unit_y()
        }
    );
    assert_eq!(
        reverse.charts,
        [trace.charts[1].clone(), trace.charts[0].clone()]
    );
    assert_eq!(reverse.plane_line_map(0).unwrap().direction, [-1., 0.]);

    let mut forged = trace;
    forged.curve = SsiCurve::Line {
        origin: Vec3::new(3., 0., 2.),
        direction: Vec3::unit_z(),
    };
    assert!(matches!(
        forged.plane_line_map(0),
        Err(BrepV2Error::InvalidParameter {
            field: "direction",
            ..
        })
    ));
}

#[test]
fn exact_parallel_planes_distinguish_antialigned_coincidence_and_one_ulp_gap() {
    let a = sheet("a", xy(2.));
    let b = sheet(
        "b",
        Plane {
            origin: Vec3::new(10., -3., 2.),
            x_axis: -Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: -Vec3::unit_z(),
        },
    );
    let c = sheet("c", xy(2_f64.next_up()));
    assert_eq!(
        intersect_supports(&a, &a.faces[0].id, &b, &b.faces[0].id).unwrap(),
        SupportIntersection::Coincident
    );
    assert_eq!(
        intersect_supports(&a, &a.faces[0].id, &c, &c.faces[0].id).unwrap(),
        SupportIntersection::Disjoint
    );
}

#[test]
fn plane_cylinder_circle_and_ellipse_keep_native_angular_parameterization() {
    let c = tube();
    let cyl = tube_face(&c);
    let cut = sheet("flat", xy(3.));
    let line = one(intersect_supports(&cut, &cut.faces[0].id, &c, cyl).unwrap());
    assert_eq!(
        line.curve,
        SsiCurve::Conic {
            kind: SsiConicKind::Circle,
            center: Vec3::new(0., 0., 3.),
            cosine: Vec3::new(5., 0., 0.),
            sine: Vec3::new(0., 5., 0.),
        }
    );
    assert_eq!(
        line.charts[1].map,
        SsiParameterMap::CylinderAngular {
            axial: [3., 0., 0.]
        }
    );
    let q = std::f64::consts::FRAC_1_SQRT_2;
    // The actual encoded chart gives z=y+1 exactly, even though the
    // binary64 direction (0,q,q) is not exactly unit length.
    let cut = sheet(
        "inclined",
        Plane {
            origin: Vec3::unit_z(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::new(0., q, q),
            normal: Vec3::new(0., -q, q),
        },
    );
    let ell = one(intersect_supports(&cut, &cut.faces[0].id, &c, cyl).unwrap());
    assert_eq!(
        ell.curve,
        SsiCurve::Conic {
            kind: SsiConicKind::Ellipse,
            center: Vec3::new(0., 0., 1.),
            cosine: Vec3::new(5., 0., 0.),
            sine: Vec3::new(0., 5., 5.),
        }
    );
    assert_eq!(
        ell.charts[1].map,
        SsiParameterMap::CylinderAngular {
            axial: [1., 0., 5.]
        }
    );
    let SsiParameterMap::Plane(map) = ell.charts[0].map else {
        panic!("missing plane map")
    };
    assert_eq!(map.exact_uv(Vec3::new(5., 0., 1.)).unwrap(), [5., 0.]);
    // The geometric point is exact, but 5/q is a non-binary rational.
    assert!(matches!(
        map.exact_uv(Vec3::new(0., 5., 6.)),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    assert!(matches!(
        map.exact_uv(Vec3::new(0., 0., 2.)),
        Err(BrepV2Error::InvalidParameter { field: "point", .. })
    ));
    let reversed = one(intersect_supports(&c, cyl, &cut, &cut.faces[0].id).unwrap());
    assert_eq!(reversed.curve, ell.curve);
    assert_eq!(
        reversed.charts,
        [ell.charts[1].clone(), ell.charts[0].clone()]
    );
}

#[test]
fn plane_cylinder_generators_distinguish_secant_tangent_and_disjoint() {
    let c = tube();
    let cyl = tube_face(&c);
    let secant = sheet("secant", yz(3.));
    let SupportIntersection::Transverse(out) =
        intersect_supports(&secant, &secant.faces[0].id, &c, cyl).unwrap()
    else {
        panic!("expected transverse generators");
    };
    assert_eq!(out.len(), 2);
    for (i, y) in [-4., 4.].into_iter().enumerate() {
        assert_eq!(
            out[i].curve,
            SsiCurve::Line {
                origin: Vec3::new(3., y, 0.),
                direction: Vec3::unit_z()
            }
        );
        assert_eq!(
            out[i].charts[1].map,
            SsiParameterMap::CylinderGenerator { radial: [3., y] }
        );
        assert_eq!(
            out[i].plane_line_map(0).unwrap(),
            SsiAffineUv {
                origin: [y, 0.],
                direction: [0., 1.]
            }
        );
    }
    let tangent = sheet("tangent", yz(5.));
    let SupportIntersection::Tangent(out) =
        intersect_supports(&tangent, &tangent.faces[0].id, &c, cyl).unwrap()
    else {
        panic!("tangent must not masquerade as transverse");
    };
    assert_eq!(
        out.curve,
        SsiCurve::Line {
            origin: Vec3::new(5., 0., 0.),
            direction: Vec3::unit_z()
        }
    );
    assert_eq!(
        out.charts[1].map,
        SsiParameterMap::CylinderGenerator { radial: [5., 0.] }
    );
    let disjoint = sheet("disjoint", yz(6.));
    assert_eq!(
        intersect_supports(&disjoint, &disjoint.faces[0].id, &c, cyl).unwrap(),
        SupportIntersection::Disjoint
    );
}

#[test]
fn unfenced_near_tangent_unrepresentable_generators_and_unknown_support_fail_closed() {
    let c = tube();
    let cyl = tube_face(&c);
    // 4.5 produces y²=4.75: a real pair but unrepresentable generator
    // coordinates. The one-ULP inner neighbor also cannot be certified.
    for x in [4.5, 5_f64.next_down()] {
        let a = sheet("near", yz(x));
        assert!(matches!(
            intersect_supports(&a, &a.faces[0].id, &c, cyl),
            Err(BrepV2Error::UnsupportedDegeneracy {
                operation: "analytic_ssi",
                ..
            })
        ));
    }
    let a = sheet("one-ulp-outside", yz(5_f64.next_up()));
    assert_eq!(
        intersect_supports(&a, &a.faces[0].id, &c, cyl).unwrap(),
        SupportIntersection::Disjoint,
    );
    let a = sheet("plane", xy(1.));
    let s = create_sphere(BodyId("sphere".into()), a.placement, 2.).unwrap();
    assert!(matches!(
        intersect_supports(&a, &a.faces[0].id, &s, &s.faces[0].id),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "analytic_ssi",
            ..
        })
    ));
    let mut moved = c.clone();
    moved.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::unit_x(),
        ..Plane::xy()
    })
    .unwrap();
    assert!(matches!(
        intersect_supports(&a, &a.faces[0].id, &moved, cyl),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "analytic_ssi",
            ..
        })
    ));
    assert!(matches!(
        intersect_supports(&a, &FaceId("missing".into()), &c, cyl),
        Err(BrepV2Error::MissingReference(_))
    ));
    let cloned = a.clone();
    assert!(matches!(
        intersect_supports(&a, &a.faces[0].id, &cloned, &cloned.faces[0].id),
        Err(BrepV2Error::InvalidParameter { field: "faces", .. })
    ));
}

#[test]
fn decimal_radius_tangency_and_diameter_do_not_square_a_binary64_radius() {
    let c = create_cylinder(
        BodyId("decimal-cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.3,
        1.,
    )
    .unwrap();
    let tangent = sheet("decimal-tangent", yz(0.3));
    let SupportIntersection::Tangent(trace) =
        intersect_supports(&tangent, &tangent.faces[0].id, &c, tube_face(&c)).unwrap()
    else {
        panic!("exactly equal radial coordinate must be tangent");
    };
    assert_eq!(
        trace.charts[1].map,
        SsiParameterMap::CylinderGenerator { radial: [0.3, 0.] }
    );
    let diameter = sheet("decimal-diameter", yz(0.));
    let SupportIntersection::Transverse(traces) =
        intersect_supports(&diameter, &diameter.faces[0].id, &c, tube_face(&c)).unwrap()
    else {
        panic!("a plane through the cylinder axis must have two generators");
    };
    assert_eq!(traces.len(), 2);
    for (branch, y) in traces.iter().zip([-0.3, 0.3]) {
        assert_eq!(
            branch.charts[1].map,
            SsiParameterMap::CylinderGenerator { radial: [0., y] }
        );
        assert_eq!(
            branch.curve,
            SsiCurve::Line {
                origin: Vec3::new(0., y, 0.),
                direction: Vec3::unit_z()
            }
        );
    }
}
