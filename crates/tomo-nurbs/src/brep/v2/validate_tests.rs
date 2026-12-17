use super::*;

const T: f64 = 1.0e-8;
fn interval(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn fixture(open: bool) -> BrepBodyV2 {
    let xyz = [Vec3::zero(), Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId("fixture".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: xyz[..if open { 3 } else { 4 }]
            .iter()
            .enumerate()
            .map(|(i, p)| Vertex {
                id: VertexId(i.to_string()),
                position: *p,
            })
            .collect(),
    };
    let mut edge_index = BTreeMap::new();
    let mut first = BTreeMap::<usize, usize>::new();
    let faces = &[[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]][..if open { 1 } else { 4 }];
    for (i, &[a, c, d]) in faces.iter().enumerate() {
        let origin = xyz[a];
        let x = (xyz[c] - origin).normalize();
        let n = x.cross(xyz[d] - origin).normalize();
        let y = n.cross(x);
        let fr = Plane {
            origin,
            x_axis: x,
            y_axis: y,
            normal: n,
        };
        let uv = |j: usize| {
            let p = xyz[j] - origin;
            [p.dot(x), p.dot(y)]
        };
        let l = LoopId(i.to_string());
        let mut ring = vec![];
        for (s, z) in [(a, c), (c, d), (d, a)] {
            let key = (s.min(z), s.max(z));
            let ei = *edge_index.entry(key).or_insert_with(|| {
                let j = b.edges.len();
                b.edges.push(Edge {
                    id: EdgeId(j.to_string()),
                    start: b.vertices[key.0].id.clone(),
                    end: b.vertices[key.1].id.clone(),
                    curve: Curve3D::Line {
                        start: xyz[key.0],
                        end: xyz[key.1],
                    },
                    domain: interval(0., 1.),
                });
                j
            });
            let ci = b.coedges.len();
            let id = CoedgeId(ci.to_string());
            let twin = first.insert(ei, ci).map(|j| {
                b.coedges[j].twin = Some(id.clone());
                b.coedges[j].id.clone()
            });
            b.coedges.push(Coedge {
                id: id.clone(),
                edge: b.edges[ei].id.clone(),
                orientation: if s < z {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                twin,
                pcurve: PCurve2D::Line {
                    start: uv(s),
                    end: uv(z),
                    domain: interval(0., 1.),
                },
            });
            ring.push(id);
        }
        b.loops.push(Loop {
            id: l.clone(),
            coedges: ring,
        });
        b.faces.push(Face {
            id: FaceId(i.to_string()),
            surface: Surface3D::Plane { frame: fr },
            domain: SurfaceDomain {
                u: interval(-2., 2.),
                v: interval(-2., 2.),
            },
            orientation: Orientation::Forward,
            outer_loop: Some(l),
            inner_loops: vec![],
        });
    }
    b.shells.push(Shell {
        id: ShellId("s".into()),
        kind: if open {
            ShellKind::Open
        } else {
            ShellKind::Outer
        },
        faces: b.faces.iter().map(|f| f.id.clone()).collect(),
    });
    b
}
#[test]
fn independently_built_open_triangle_and_closed_tetrahedron() {
    for open in [true, false] {
        let b = fixture(open);
        validate(&b, T).unwrap();
        let mut perm = b;
        perm.faces.reverse();
        perm.shells[0].faces.reverse();
        perm.coedges.reverse();
        perm.vertices.reverse();
        perm.edges.reverse();
        perm.loops.reverse();
        validate(&perm, T).unwrap();
    }
}
#[test]
fn exact_ids_owners_and_nonmanifold_incidence() {
    for k in 0..7 {
        let mut b = fixture(false);
        match k {
            0 => b.faces[0].id = b.faces[1].id.clone(),
            1 => b.coedges[0].edge = EdgeId("missing".into()),
            2 => {
                b.shells[0].faces.pop();
            }
            3 => b.shells[0].faces.push(b.faces[0].id.clone()),
            4 => {
                b.coedges[0].twin = None;
            }
            5 => {
                b.loops[0].coedges.swap(1, 2);
            }
            _ => {
                let mut c = b.coedges[0].clone();
                c.id = CoedgeId("3rd".into());
                b.loops[0].coedges.push(c.id.clone());
                b.coedges.push(c);
            }
        }
        assert!(validate(&b, T).is_err(), "case {k}");
    }
}
#[test]
fn no_welding_or_geometric_repair() {
    for k in 0..8 {
        let mut b = fixture(false);
        match k {
            0 => b.vertices[0].position.x += 2. * T,
            1 => {
                if let PCurve2D::Line { start, .. } = &mut b.coedges[1].pcurve {
                    start[0] += 2. * T;
                }
            }
            2 => b.edges[0].domain.min = b.edges[0].domain.max,
            3 => b.faces[0].orientation = Orientation::Reversed,
            4 => b.faces[0].domain.u.max = 0.1,
            5 => b.vertices[0].position.z = f64::NAN,
            6 => {
                if let Surface3D::Plane { frame } = &mut b.faces[0].surface {
                    frame.x_axis = frame.y_axis;
                }
            }
            _ => b.shells[0].kind = ShellKind::Open,
        }
        assert!(validate(&b, T).is_err(), "case {k}");
    }
    let b = fixture(false);
    for t in [0., -1., f64::NAN, f64::INFINITY] {
        assert!(matches!(
            validate(&b, t),
            Err(BrepV2Error::InvalidParameter { .. })
        ))
    }
}
#[test]
fn explicit_error_for_uncertified_surfaces() {
    let mut b = fixture(false);
    b.faces[0].surface = Surface3D::ExtrudedSurface {
        profile: b.edges[0].curve.clone(),
        displacement: Vec3::unit_z(),
    };
    assert!(matches!(
        validate(&b, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
#[test]
fn rejects_self_crossing_and_misnested_uv_holes() {
    let outer = vec![[0., 0.], [9., 0.], [9., 9.], [0., 9.]];
    let hole = vec![[1., 1.], [1., 4.], [4., 4.], [4., 1.]];
    let h2 = vec![[6., 6.], [6., 7.], [7., 7.], [7., 6.]];
    assert_eq!(
        region(&[outer.clone(), hole.clone(), h2], Orientation::Forward, T),
        Some(71.)
    );
    let nested = vec![[2., 2.], [2., 3.], [3., 3.], [3., 2.]];
    assert!(region(&[outer, hole, nested], Orientation::Forward, T).is_none());
    assert!(region(
        &[vec![[0., 0.], [4., 4.], [0., 4.], [4., 0.], [10., 1.]]],
        Orientation::Forward,
        T
    )
    .is_none());
}

fn profile_fixture(curved: bool) -> super::super::sweep_extrude::PlanarProfile {
    use super::super::sweep_extrude::{PlanarProfile, ProfileSegment};
    let box_ring = |x: f64, y: f64, w: f64, h: f64| {
        let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect::<Vec<_>>()
    };
    let mut holes = vec![];
    for x in [2., 5., 8., 11.] {
        holes.push(if curved {
            [0., PI]
                .into_iter()
                .map(|start_angle| ProfileSegment::Arc {
                    center: [x, 3.],
                    radius: 0.5,
                    start_angle,
                    sweep_angle: PI,
                })
                .collect()
        } else {
            box_ring(x, 3., 1., 1.)
        });
    }
    PlanarProfile {
        frame: Plane::xz(),
        outer: box_ring(0., 0., 14., 8.),
        holes,
    }
}
#[test]
fn four_through_holes_tilted_oblique_and_reverse() {
    use super::super::sweep_extrude::{create_extrude_profile, create_planar_srf};
    for curved in [false, true] {
        let profile = profile_fixture(curved);
        let patch = create_planar_srf(BodyId("P".into()), &profile, T).unwrap();
        validate(&patch, T).unwrap();
        for y in [-2., 2.] {
            let b = create_extrude_profile(BodyId("S".into()), &profile, Vec3::new(1., y, 0.25), T)
                .unwrap();
            validate(&b, T).unwrap();
        }
    }
}
#[test]
fn altered_curve_support_trim_or_swept_rail_is_not_certified() {
    use super::super::sweep_extrude::create_extrude_profile;
    let source = create_extrude_profile(
        BodyId("S".into()),
        &profile_fixture(true),
        Vec3::new(1., 2., 0.25),
        T,
    )
    .unwrap();
    for i in 0..4 {
        let mut b = source.clone();
        match i {
            0 => {
                let f = b
                    .faces
                    .iter_mut()
                    .find_map(|f| {
                        if let Surface3D::ExtrudedSurface { displacement, .. } = &mut f.surface {
                            Some(displacement)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                f.x += 1.;
            }
            1 => {
                let r = b
                    .coedges
                    .iter_mut()
                    .find_map(|c| {
                        if let PCurve2D::Arc { reversed, .. } = &mut c.pcurve {
                            Some(reversed)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                *r = !*r;
            }
            2 => {
                let e = b
                    .edges
                    .iter_mut()
                    .find(|e| matches!(e.curve, Curve3D::Arc { .. }))
                    .unwrap();
                if let Curve3D::Arc { frame, .. } = &mut e.curve {
                    frame.origin.x += 1.;
                }
            }
            _ => {
                let f = b
                    .faces
                    .iter_mut()
                    .find(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
                    .unwrap();
                f.orientation = if f.orientation == Orientation::Forward {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                };
            }
        }
        assert!(validate(&b, T).is_err(), "mutation {i} was certified");
    }
}

#[test]
fn natural_sphere_and_torus_require_complete_domains_and_outward_no_orphans() {
    for torus in [false, true] {
        let mut b = fixture(true);
        b.vertices.clear();
        b.edges.clear();
        b.coedges.clear();
        b.loops.clear();
        b.shells[0].kind = ShellKind::Outer;
        let f = &mut b.faces[0];
        f.outer_loop = None;
        f.surface = if torus {
            Surface3D::Torus {
                frame: Plane::xy(),
                major_radius: 3.,
                minor_radius: 0.5,
            }
        } else {
            Surface3D::Sphere {
                frame: Plane::xy(),
                radius: 2.,
            }
        };
        f.domain = SurfaceDomain {
            u: interval(0., TAU),
            v: if torus {
                interval(0., TAU)
            } else {
                interval(-FRAC_PI_2, FRAC_PI_2)
            },
        };
        validate(&b, T).unwrap();
        for k in 0..4 {
            let mut q = b.clone();
            match k {
                0 => q.faces[0].domain.v.max *= 0.9,
                1 => q.faces[0].orientation = Orientation::Reversed,
                2 => q.vertices.push(Vertex {
                    id: VertexId("unused".into()),
                    position: Vec3::zero(),
                }),
                _ => q.shells[0].kind = ShellKind::Open,
            }
            assert!(validate(&q, T).is_err());
        }
    }
}
