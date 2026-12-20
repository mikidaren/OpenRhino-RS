use super::*;

fn owner(id: &str) -> TopologyRef {
    qualified(
        &BodyId("authored-planar".into()),
        TopologyId::Face(FaceId(id.into())),
    )
}

fn trace(x: f64) -> PlanarLineTrace {
    let face = owner("floor");
    PlanarLineTrace {
        key: SectionKey {
            first: face.clone(),
            second: owner("transverse"),
            branch: 0,
        },
        owner: face,
        origin: Vec3::new(x, 0., 0.),
        direction: Vec3::new(0., 1., 0.),
        uv_origin: [x, 0.],
        uv_direction: [0., 1.],
    }
}

fn edge(
    a: f64,
    z: f64,
    master_start: f64,
    master_end: f64,
    start_t: f64,
    end_t: f64,
    uv_end: f64,
) -> TrimUse {
    let point = |x| Vec3::new(x, 0.25, 0.);
    let rail = RailKey::Authored(qualified(
        &BodyId("authored-planar".into()),
        TopologyId::Edge(EdgeId("floor-edge".into())),
    ));
    let entire = LineMaster::Interpolate {
        start: point(master_start),
        end: point(master_end),
    };
    let v = |x, t| TrimVertex {
        point: point(x),
        origin: VertexOrigin::OnRail {
            rail: rail.clone(),
            parameter: t,
        },
    };
    TrimUse {
        rail: rail.clone(),
        authored_use: None,
        master: entire,
        interval: DirectedInterval {
            start: start_t,
            end: end_t,
        },
        pcurve: PCurve2D::Line {
            start: [a, 0.25],
            end: [z, 0.25],
            domain: ParameterRange {
                min: 0.,
                max: uv_end,
            },
        },
        start: v(a, start_t),
        end: v(z, end_t),
    }
}

#[test]
fn wave_d_local_trim_fraction_preserves_exact_authored_parameters_after_prior_split() {
    // The remaining rail from x=0 to 5/2 is restricted from the actual
    // 8-to-0 edge. At x=1 its local ratio is 2/5, yet its *stored*
    // authored master time 7/8 and UV time 1/8 are exactly binary64.
    let c = edge(0., 2.5, 8., 0., 1., 11. / 16., 5. / 16.);
    assert!(!affine_eq(1., 0., 2.5, 2. / 5., true));
    for (c, uv_t) in [(c.clone(), 1. / 8.), (c.reverse(), 3. / 16.)] {
        let result = hit(&trace(1.), &c, 0).unwrap();
        assert_eq!(result.master_t, 7. / 8.);
        assert_eq!(result.uv_t, uv_t);
        assert_eq!(result.ssi_t, 0.25);
        assert_eq!(result.uv, [1., 0.25]);
        assert_eq!(result.vertex.point, Vec3::new(1., 0.25, 0.));
        assert_eq!(
            result.vertex.origin,
            VertexOrigin::OnRail {
                rail: c.rail,
                parameter: 7. / 8.,
            }
        );
    }
}

#[test]
fn wave_d_local_trim_fraction_restricts_exact_uv_but_rejects_nonrepresentable_geometry() {
    let source = PCurve2D::Line {
        start: [0., 0.25],
        end: [2.5, 0.25],
        domain: ParameterRange {
            min: 0.,
            max: 5. / 16.,
        },
    };
    let interval = DirectedInterval {
        start: 1. / 4.,
        end: 1. / 8.,
    };
    assert_eq!(
        restrict_authored_parameter_trim(&source, interval).unwrap(),
        PCurve2D::Line {
            start: [2., 0.25],
            end: [1., 0.25],
            domain: interval.increasing(),
        }
    );
    let inexact = PCurve2D::Line {
        start: [0., 0.25],
        end: [1., 0.25],
        domain: ParameterRange { min: 0., max: 3. },
    };
    assert!(matches!(
        restrict_authored_parameter_trim(&inexact, DirectedInterval { start: 1., end: 2. }),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let c = edge(0., 3., 0., 3., 0., 1., 1.);
    assert!(matches!(
        hit(&trace(1.), &c, 0),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
