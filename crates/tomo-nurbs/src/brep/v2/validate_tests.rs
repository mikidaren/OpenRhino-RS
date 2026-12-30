use super::*;

const T: f64 = 1.0e-8;
fn interval(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn fixture(open: bool) -> BrepBodyV2 {
    let xyz = [Vec3::zero(), Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let faces = [vec![0, 2, 1], vec![0, 1, 3], vec![1, 2, 3], vec![0, 3, 2]];
    polyhedron(
        &xyz[..if open { 3 } else { 4 }],
        &faces[..if open { 1 } else { 4 }],
        open,
    )
}
fn polyhedron(xyz: &[Vec3], faces: &[Vec<usize>], open: bool) -> BrepBodyV2 {
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId("fixture".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: xyz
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
    for (i, face) in faces.iter().enumerate() {
        let (a, c, d) = (face[0], face[1], face[2]);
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
        for (&s, &z) in face.iter().zip(face.iter().cycle().skip(1)) {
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
                u: interval(-20., 20.),
                v: interval(-20., 20.),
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
fn clamped_rational_saddle_exact_natural_sides_and_control_weights() {
    use super::super::migrate::migrate_solid;
    use crate::{brep::BrepSolid, NurbsSurface};
    let mut s = NurbsSurface::plane(Plane::xy(), 5., 7.);
    s.control_points[3].pos.z = 2.5;
    s.control_points[3].weight = 0.375;
    let mut old = BrepSolid::from_surface(s, "rational saddle");
    old.faces[0].reversed = true;
    let b = migrate_solid(BodyId("warped".into()), &old).unwrap().body;
    validate(&b, T).unwrap();
    let mut broken = b.clone();
    let Curve3D::NurbsCurve { curve } = &mut broken.edges[0].curve else {
        panic!("real NURBS trim required")
    };
    curve.control_points[0].weight *= 0.25;
    assert!(
        validate(&broken, T).is_err(),
        "same endpoints cannot certify a rational trim"
    );
    let mut singular = b;
    let Surface3D::NurbsSurface { surface } = &mut singular.faces[0].surface else {
        panic!("real NURBS support required")
    };
    for p in &mut surface.control_points {
        p.pos.y = 0.;
        p.pos.z = 0.;
    }
    assert!(matches!(
        validate(&singular, T),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
#[test]
fn migrated_all_nurbs_box_uses_analytic_volume_without_rewriting_controls() {
    use super::super::migrate::migrate_solid;
    use crate::brep::BrepSolid;
    let b = migrate_solid(
        BodyId("legacy exact".into()),
        &BrepSolid::box_solid(Vec3::new(1., 3., -2.), 2., 4., 8.),
    )
    .unwrap()
    .body;
    let bytes = serde_json::to_vec(&b).unwrap();
    validate(&b, T).unwrap();
    assert_eq!(bytes, serde_json::to_vec(&b).unwrap());
    let mut ill = b.clone();
    let Surface3D::NurbsSurface { surface } = &mut ill.faces[0].surface else {
        unreachable!()
    };
    for p in &mut surface.control_points {
        p.weight = 1e-310;
    }
    assert_eq!(surface.evaluate(0.5, 0.5), Vec3::zero());
    assert!(matches!(
        validate(&ill, T),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut bad = b;
    let Surface3D::NurbsSurface { surface } = &mut bad.faces[0].surface else {
        panic!("expected original rational plane")
    };
    surface.control_points[3].pos.z += 1.;
    assert!(validate(&bad, T).is_err());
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

#[test]
fn genuine_cubic_ruled_loft_control_bound_not_just_corner_agreement() {
    use super::super::sweep_extrude::create_loft;
    use crate::NurbsCurve;
    let p = Vec3::zero();
    let q = Vec3::new(3., 0., 0.);
    let low = NurbsCurve::from_points(
        &[p, Vec3::new(1., 2., 0.), Vec3::new(2., -1., 0.), q],
        3,
        false,
    )
    .unwrap();
    let mut high = low.clone();
    for pt in &mut high.control_points {
        pt.pos = pt.pos + Vec3::new(0.5, 0.3, 2. + 0.5 * pt.pos.x);
    }
    let b = create_loft(BodyId("curved loft".into()), &[low, high], T).unwrap();
    validate(&b, T).unwrap();
    let mut damaged = b;
    let curve = damaged
        .edges
        .iter_mut()
        .find_map(|e| match &mut e.curve {
            Curve3D::NurbsCurve { curve } if curve.degree == 3 => Some(curve),
            _ => None,
        })
        .unwrap();
    curve.control_points[1].pos.z += 0.5;
    assert!(
        validate(&damaged, T).is_err(),
        "wrong interior control with fixed endpoints must fail"
    );
}

fn second_shell(b: &mut BrepBodyV2, mut s: BrepBodyV2, scale: f64, shift: Vec3, void: bool) {
    let name = |id: &mut String| id.push_str("/2");
    let p = |v: Vec3| v * scale + shift;
    let flip = |o: Orientation| {
        if o == Orientation::Forward {
            Orientation::Reversed
        } else {
            Orientation::Forward
        }
    };
    for v in &mut s.vertices {
        v.position = p(v.position);
        name(&mut v.id.0);
    }
    for e in &mut s.edges {
        name(&mut e.id.0);
        name(&mut e.start.0);
        name(&mut e.end.0);
        let Curve3D::Line { start, end } = &mut e.curve else {
            unreachable!()
        };
        *start = p(*start);
        *end = p(*end);
    }
    for c in &mut s.coedges {
        name(&mut c.id.0);
        name(&mut c.edge.0);
        if let Some(tw) = &mut c.twin {
            name(&mut tw.0)
        }
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            unreachable!()
        };
        start
            .iter_mut()
            .chain(end.iter_mut())
            .for_each(|u| *u *= scale);
        if void {
            c.orientation = flip(c.orientation);
            std::mem::swap(start, end)
        }
    }
    for l in &mut s.loops {
        name(&mut l.id.0);
        for c in &mut l.coedges {
            name(&mut c.0)
        }
        if void {
            l.coedges.reverse()
        }
    }
    for f in &mut s.faces {
        name(&mut f.id.0);
        name(&mut f.outer_loop.as_mut().unwrap().0);
        let Surface3D::Plane { frame } = &mut f.surface else {
            unreachable!()
        };
        frame.origin = p(frame.origin);
        f.domain.u.min *= scale;
        f.domain.u.max *= scale;
        f.domain.v.min *= scale;
        f.domain.v.max *= scale;
        if void {
            f.orientation = flip(f.orientation)
        }
    }
    name(&mut s.shells[0].id.0);
    for id in &mut s.shells[0].faces {
        name(&mut id.0)
    }
    if void {
        s.shells[0].kind = ShellKind::Void
    }
    b.shells.extend(s.shells);
    b.faces.extend(s.faces);
    b.vertices.extend(s.vertices);
    b.loops.extend(s.loops);
    b.coedges.extend(s.coedges);
    b.edges.extend(s.edges);
}
#[test]
fn convex_shell_nesting_requires_correct_geometry_and_signed_orientation() {
    let base = fixture(false);
    for (d, scale, void, valid) in [
        (Vec3::new(0.1, 0.1, 0.1), 0.1, true, true),
        (Vec3::new(2., 0., 0.), 1., false, true),
        (Vec3::new(2., 0., 0.), 0.1, true, false),
        (Vec3::new(0.1, 0.1, 0.1), 0.1, false, false),
        (Vec3::new(0.1, 0.1, 0.1), 1., true, false),
        (Vec3::new(1., 0., 0.), 0.1, false, false),
    ] {
        let mut b = base.clone();
        second_shell(&mut b, base.clone(), scale, d, void);
        assert_eq!(validate(&b, T).is_ok(), valid, "offset {d:?}");
    }
    let mut wrong = base.clone();
    second_shell(&mut wrong, base, 0.1, Vec3::new(0.1, 0.1, 0.1), false);
    wrong.shells[1].kind = ShellKind::Void;
    assert!(
        validate(&wrong, T).is_err(),
        "inward void cannot be replaced with outward geometry"
    );
}

#[test]
fn convex_cross_edge_axis_certifies_skew_beams_without_admitting_touch() {
    use super::super::migrate::decode_v2_json;
    use super::super::primitives::create_box;
    let base = create_box(
        BodyId("skew beams".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        0.5,
        0.5,
    )
    .unwrap();
    let origin = Vec3::new(-4., -0.25, -0.25);
    let ex = Vec3::new(1., 8., -4.) * (1. / 9.);
    let ey = Vec3::new(8., 1., 4.) * (1. / 9.);
    let ez = Vec3::new(4., -4., -7.) * (1. / 9.);
    let rotation = |v: Vec3| ex * v.x + ey * v.y + ez * v.z;
    let transform = |b: &mut BrepBodyV2, center: Vec3, is_rotated: bool| {
        let r = |v| if is_rotated { rotation(v) } else { v };
        let local = |v| r(v + origin) + center;
        for v in &mut b.vertices {
            v.position = local(v.position);
        }
        for e in &mut b.edges {
            let Curve3D::Line { start, end } = &mut e.curve else {
                unreachable!()
            };
            *start = local(*start);
            *end = local(*end);
        }
        for f in &mut b.faces {
            let Surface3D::Plane { frame } = &mut f.surface else {
                unreachable!()
            };
            frame.origin = local(frame.origin);
            frame.x_axis = r(frame.x_axis);
            frame.y_axis = r(frame.y_axis);
            frame.normal = r(frame.normal);
        }
    };
    // All face-axis intervals overlap. Along the cross axis (0,1,2),
    // A projects to [-.75,.75] and the first B to [4.25,5.75].
    // For shift (.3,.6) in y/z the closest physical edges meet.
    for (center, ok) in [
        (Vec3::new(0., 1., 2.), true),
        (Vec3::new(0., 0.5, 0.5), false),
        (Vec3::new(0., 0.3, 0.6), false),
        (Vec3::new(0., 0.3 + 1e-10, 0.6 + 2e-10), false),
        (Vec3::new(0., 0.3 + 2. * T, 0.6 + 4. * T), false),
        (Vec3::new(0., 0.3 + 4. * T, 0.6 + 8. * T), true),
        (Vec3::zero(), false),
    ] {
        let mut a = base.clone();
        let mut b = base.clone();
        transform(&mut a, Vec3::zero(), false);
        transform(&mut b, center, true);
        for beam in [&a, &b] {
            let v = super::super::measure::volume_centroid(beam, T)
                .unwrap()
                .volume;
            assert!((v - 2.).abs() < T);
        }
        if ok {
            for axis in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z(), ex, ey, ez] {
                let limits = |body: &BrepBodyV2| {
                    body.vertices
                        .iter()
                        .map(|v| v.position.dot(axis))
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| {
                            (lo.min(q), hi.max(q))
                        })
                };
                let (alo, ahi) = limits(&a);
                let (blo, bhi) = limits(&b);
                assert!(alo < bhi && blo < ahi, "face axis unexpectedly separates");
            }
        }
        second_shell(&mut a, b, 1., Vec3::zero(), false);
        assert_eq!(
            (
                a.shells.len(),
                a.vertices.len(),
                a.edges.len(),
                a.faces.len(),
                a.loops.len(),
                a.coedges.len()
            ),
            (2, 16, 24, 12, 12, 48)
        );
        let encoded = serde_json::to_string(&a).unwrap();
        let reopened = decode_v2_json(&encoded).unwrap();
        assert_eq!(a, reopened);
        let check = validate(&reopened, T);
        if ok {
            check.unwrap();
            let area = super::super::measure::spline_area_bounds(&reopened, T, 1e-5).unwrap();
            assert!(area.lower <= 33. && 33. <= area.upper);
        } else {
            assert!(
                matches!(check, Err(BrepV2Error::UnsupportedDegeneracy { operation: "validate", reason }) if reason.contains("strict separating axis"))
            );
        }
    }
}

#[test]
fn convex_face_and_void_certificates_reserve_edge_trim_uncertainty() {
    use super::super::primitives::create_box;
    let t = 2.0f64.powi(-30);
    let outer = create_box(
        BodyId("dyadic near-contact".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        0.5,
        0.5,
    )
    .unwrap();
    let perturb = |b: &mut BrepBodyV2, split: usize, signed: f64| {
        for v in &mut b.vertices[split..] {
            v.position.y += 1.5 * t * signed;
        }
        for e in &mut b.edges[12..] {
            let Curve3D::Line { start, end } = &mut e.curve else {
                unreachable!()
            };
            start.y += 0.75 * t * signed;
            end.y += 0.75 * t * signed;
        }
    };
    let mut overlap = outer.clone();
    second_shell(
        &mut overlap,
        outer.clone(),
        1.,
        Vec3::new(0., 0.5 - 0.25 * t, 0.),
        false,
    );
    // The lifted trim surfaces intersect, though stored vertex boxes no
    // longer do. Both per-link errors individually fit the tolerance.
    perturb(&mut overlap, 8, 1.);
    let mut protruding_void = outer.clone();
    second_shell(
        &mut protruding_void,
        outer.clone(),
        0.25,
        Vec3::new(2., 0.375 + 0.25 * t, 0.125),
        true,
    );
    perturb(&mut protruding_void, 8, -1.);
    for b in [overlap, protruding_void] {
        assert!(
            matches!(validate(&b, t), Err(BrepV2Error::UnsupportedDegeneracy { operation: "validate", reason }) if reason.contains("strict separating axis"))
        );
    }
}

#[test]
fn actual_closed_biquadratic_roof_preserves_its_curved_interior() {
    use super::super::primitives::create_box;
    use crate::{ControlPoint, NurbsSurface};
    let mut b = create_box(
        BodyId("roofed".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        4.,
        3.,
    )
    .unwrap();
    let fi = b
        .faces
        .iter()
        .position(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z()))
        .unwrap();
    let f = &mut b.faces[fi];
    let Surface3D::Plane { frame } = f.surface else {
        unreachable!()
    };
    let net = (0..3)
        .flat_map(|u| {
            (0..3).map(move |v| {
                ControlPoint::unweighted(
                    frame_p(frame, [2. * f64::from(u), 2. * f64::from(v)])
                        + frame.normal * if u == 1 && v == 1 { 3. } else { 0. },
                )
            })
        })
        .collect();
    let knots = vec![0., 0., 0., 4., 4., 4.];
    let roof = NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, net).unwrap();
    assert_eq!(roof.evaluate(2., 2.).z, 3.75);
    f.surface = Surface3D::NurbsSurface { surface: roof };
    validate(&b, T).unwrap();
    for k in 0..4 {
        let mut bad = b.clone();
        let Surface3D::NurbsSurface { surface } = &mut bad.faces[fi].surface else {
            unreachable!()
        };
        match k {
            0 => surface.control_points[4].pos.z = -1.,
            1 => surface.control_points[4].pos.x += 0.25,
            2 => surface.control_points[1].pos.z += 0.1,
            _ => surface.knots_v[2] = 2.,
        }
        assert!(
            validate(&bad, T).is_err(),
            "unproven roof mutation {k} was certified"
        );
    }
}

#[test]
fn full_two_parameter_loft_uses_actual_four_iso_boundaries() {
    use super::super::sweep_extrude::create_loft;
    use crate::NurbsCurve;
    let sections = (0..4)
        .map(|j| {
            let y = j as f64;
            NurbsCurve::from_points(
                &[
                    Vec3::new(0., y, 0.1 * y * y),
                    Vec3::new(1., y + 0.05, 1. + 0.2 * y * y),
                    Vec3::new(2., y, 0.1 * y * y),
                ],
                2,
                false,
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let body = create_loft(BodyId("full tensor".into()), &sections, T).unwrap();
    validate(&body, T).unwrap();
    let mut damaged = body;
    let spline = damaged
        .edges
        .iter_mut()
        .find_map(|e| match &mut e.curve {
            Curve3D::NurbsCurve { curve } if curve.degree == 3 => Some(curve),
            _ => None,
        })
        .unwrap();
    spline.control_points[2].pos.y += 0.2;
    assert!(validate(&damaged, T).is_err());
}

#[test]
fn rotated_meridians_and_partial_or_full_circle_seams_are_certified() {
    use super::super::sweep_extrude::create_revolve;
    use crate::NurbsCurve;
    let p = NurbsCurve::from_points(
        &[
            Vec3::new(1., 0., 0.),
            Vec3::new(1.5, 0., 1.),
            Vec3::new(2., 0., 3.),
        ],
        2,
        false,
    )
    .unwrap();
    for angle in [1.5, -TAU] {
        let b = create_revolve(
            BodyId("spindle-skin".into()),
            &p,
            Vec3::zero(),
            Vec3::unit_z(),
            angle,
            T,
        )
        .unwrap();
        validate(&b, T).unwrap();
        let mut broken = b.clone();
        let f = &mut broken.faces[0];
        let Surface3D::RevolvedSurface { axis_origin, .. } = &mut f.surface else {
            unreachable!()
        };
        axis_origin.x += 0.1;
        assert!(validate(&broken, T).is_err());
        let mut broken = b;
        let curve = broken
            .edges
            .iter_mut()
            .find_map(|e| match &mut e.curve {
                Curve3D::NurbsCurve { curve } => Some(curve),
                _ => None,
            })
            .unwrap();
        curve.control_points[1].weight *= 0.75;
        assert!(validate(&broken, T).is_err());
    }
}

#[test]
fn genuine_degree_elevated_uv_and_cartesian_lines_not_just_endpoints() {
    use crate::{ControlPoint, NurbsCurve};
    let mut b = fixture(true);
    let knots = vec![2., 2., 2., 6., 6., 6.];
    let c = b
        .coedges
        .iter_mut()
        .find(|c| {
            matches!(
                c.pcurve,
                PCurve2D::Line {
                    start: [0., 0.],
                    ..
                }
            )
        })
        .unwrap();
    let PCurve2D::Line {
        start: a, end: z, ..
    } = c.pcurve
    else {
        unreachable!()
    };
    c.pcurve = PCurve2D::NurbsCurve {
        degree: 2,
        knots: knots.clone(),
        control_points: [0., 0.5, 1.]
            .map(|u| WeightedUv {
                position: [a[0] + (z[0] - a[0]) * u, a[1] + (z[1] - a[1]) * u],
                weight: 1.,
            })
            .to_vec(),
        domain: interval(2., 6.),
    };
    let e = &mut b.edges[0];
    let Curve3D::Line { start, end } = e.curve else {
        unreachable!()
    };
    e.curve = Curve3D::NurbsCurve {
        curve: NurbsCurve::new(
            2,
            knots,
            [0., 0.5, 1.]
                .map(|u| ControlPoint::unweighted(start.lerp(end, u)))
                .to_vec(),
            false,
        )
        .unwrap(),
    };
    e.domain = interval(2., 6.);
    validate(&b, T).unwrap();
    // A formal cancellation of common weights must not certify a curve
    // for which the actual stored evaluator returns a collapsed point.
    let mut collapsed = b.clone();
    let Curve3D::NurbsCurve { curve } = &mut collapsed.edges[0].curve else {
        unreachable!()
    };
    for p in &mut curve.control_points {
        p.weight = 1e-310;
    }
    assert_eq!(curve.evaluate(6.), Vec3::zero());
    assert!(validate(&collapsed, T).is_err());
    let mut broken = b.clone();
    let PCurve2D::NurbsCurve { control_points, .. } = &mut broken.coedges[0].pcurve else {
        unreachable!()
    };
    control_points[1].weight = 2.;
    assert!(validate(&broken, T).is_err());
    let Curve3D::NurbsCurve { curve } = &mut b.edges[0].curve else {
        unreachable!()
    };
    curve.control_points[1].pos.z = 0.125;
    assert!(validate(&b, T).is_err());
}

#[test]
fn ordinary_nonconvex_shell_accepts_real_indent_but_refuses_floor_penetration() {
    let mk = |z: f64| {
        let p = [
            Vec3::zero(),
            Vec3::new(2., 0., 0.),
            Vec3::new(2., 2., 0.),
            Vec3::new(0., 2., 0.),
            Vec3::new(0., 0., 2.),
            Vec3::new(2., 0., 2.),
            Vec3::new(2., 2., 2.),
            Vec3::new(0., 2., 2.),
            Vec3::new(1., 1., z),
        ];
        polyhedron(
            &p,
            &[
                vec![3, 2, 1, 0],
                vec![0, 1, 5, 4],
                vec![1, 2, 6, 5],
                vec![2, 3, 7, 6],
                vec![3, 0, 4, 7],
                vec![4, 5, 8],
                vec![5, 6, 8],
                vec![6, 7, 8],
                vec![7, 4, 8],
            ],
            false,
        )
    };
    validate(&mk(1.2), T).unwrap();
    assert!(validate(&mk(-0.2), T).is_err());
    assert!(
        validate(&mk(0.), T).is_err(),
        "pinched floor contact is not an uncut solid"
    );
}
#[test]
fn folded_open_sheets_and_coplanar_shared_edges() {
    let p = [
        Vec3::zero(),
        Vec3::unit_x(),
        Vec3::unit_y(),
        Vec3::new(1., 1., 1.),
    ];
    let faces = [vec![0, 1, 2], vec![2, 1, 3]];
    validate(&polyhedron(&p, &faces, true), T).unwrap();
    let mut q = p;
    q[3].z = 5e-6;
    validate(&polyhedron(&q, &faces, true), T).unwrap();
    q[3].z = 0.;
    validate(&polyhedron(&q, &faces, true), T).unwrap();
    q[3] = Vec3::new(0.25, 0.25, 0.);
    assert!(validate(&polyhedron(&q, &faces, true), T).is_err());
}

#[test]
fn one_physical_periodic_edge_open_disk_has_no_artificial_topology_split() {
    let mut b = fixture(true);
    b.vertices.truncate(1);
    b.edges.truncate(1);
    b.coedges.truncate(1);
    b.vertices[0].position = Vec3::unit_x();
    b.edges[0].start = b.vertices[0].id.clone();
    b.edges[0].end = b.vertices[0].id.clone();
    b.edges[0].curve = Curve3D::Circle {
        frame: Plane::xy(),
        radius: 1.,
    };
    b.edges[0].domain = interval(0., TAU);
    b.coedges[0].edge = b.edges[0].id.clone();
    b.coedges[0].orientation = Orientation::Forward;
    b.coedges[0].pcurve = PCurve2D::Arc {
        center: [0., 0.],
        radius: 1.,
        angles: interval(0., TAU),
        reversed: false,
    };
    b.faces[0].surface = Surface3D::Plane { frame: Plane::xy() };
    b.loops[0].coedges = vec![b.coedges[0].id.clone()];
    validate(&b, T).unwrap();
    assert_eq!(b.edges.len(), 1);
    let PCurve2D::Arc { radius, .. } = &mut b.coedges[0].pcurve else {
        unreachable!()
    };
    *radius = 1.2;
    assert!(validate(&b, T).is_err());
}

// Real loft surface plus explicitly authored planar trimming records. Do
// not generate the cap pcurves in the validator or replace them with arcs.
pub(in super::super) fn polar_solid(w: f64) -> BrepBodyV2 {
    use super::super::sweep_extrude::create_loft;
    use crate::{ControlPoint, NurbsCurve};
    let section = |y| {
        NurbsCurve::new(
            2,
            vec![2., 2., 2., 5., 5., 5.],
            vec![
                ControlPoint::new(Vec3::new(0., y, 3.), 1.),
                ControlPoint::new(Vec3::new(3., y, 3.), w),
                ControlPoint::new(Vec3::new(3., y, 0.), 1.),
            ],
            false,
        )
        .unwrap()
    };
    let mut b = create_loft(
        BodyId("polar prism".into()),
        &[section(0.), section(7.25)],
        T,
    )
    .unwrap();
    for (i, y) in [0., 7.25].into_iter().enumerate() {
        b.vertices.push(Vertex {
            id: VertexId(format!("center{i}")),
            position: Vec3::new(0., y, 0.),
        });
    }
    for (j, k) in [(0, 4), (4, 1), (3, 5), (5, 2), (4, 5)] {
        b.edges.push(Edge {
            id: EdgeId(format!("line{}", b.edges.len())),
            start: b.vertices[j].id.clone(),
            end: b.vertices[k].id.clone(),
            curve: Curve3D::Line {
                start: b.vertices[j].position,
                end: b.vertices[k].position,
            },
            domain: interval(0., 1.),
        });
    }
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    let z = Vec3::unit_z();
    let fs = [
        (Vec3::zero(), x, z, vec![(0, false), (4, true), (5, true)]),
        (y * 7.25, z, x, vec![(2, true), (7, false), (6, false)]),
        (
            z * 3.,
            y,
            -z,
            vec![(3, true), (6, true), (8, false), (4, false)],
        ),
        (
            Vec3::zero(),
            y,
            x,
            vec![(8, true), (7, true), (1, false), (5, false)],
        ),
    ];
    for (origin, x_axis, y_axis, uses) in fs {
        let f = Plane {
            origin,
            x_axis,
            y_axis,
            normal: x_axis.cross(y_axis),
        };
        let lid = LoopId(format!("bound{}", b.faces.len()));
        let fid = FaceId(format!("plane{}", b.faces.len()));
        let mut cs = vec![];
        for (ei, forward) in uses {
            let e = &b.edges[ei];
            let lob = |p| uv_on(f, p);
            let pcurve = match &e.curve {
                Curve3D::Line { start, end } => {
                    let (a, z) = if forward {
                        (*start, *end)
                    } else {
                        (*end, *start)
                    };
                    PCurve2D::Line {
                        start: lob(a),
                        end: lob(z),
                        domain: interval(0., 1.),
                    }
                }
                Curve3D::NurbsCurve { curve } => {
                    let cp = if forward {
                        curve.clone()
                    } else {
                        curve.reverse()
                    };
                    PCurve2D::NurbsCurve {
                        degree: cp.degree,
                        knots: cp.knots,
                        control_points: cp
                            .control_points
                            .iter()
                            .map(|p| WeightedUv {
                                position: lob(p.pos),
                                weight: p.weight,
                            })
                            .collect(),
                        domain: e.domain,
                    }
                }
                _ => unreachable!(),
            };
            let id = CoedgeId(format!("use{}", b.coedges.len()));
            cs.push(id.clone());
            b.coedges.push(Coedge {
                id,
                edge: e.id.clone(),
                twin: None,
                orientation: if forward {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve,
            });
        }
        b.loops.push(Loop {
            id: lid.clone(),
            coedges: cs,
        });
        b.faces.push(Face {
            id: fid.clone(),
            surface: Surface3D::Plane { frame: f },
            domain: SurfaceDomain {
                u: interval(-8., 8.),
                v: interval(-8., 8.),
            },
            orientation: Orientation::Forward,
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
        b.shells[0].faces.push(fid);
    }
    for edge in &b.edges {
        let uses = b
            .coedges
            .iter()
            .enumerate()
            .filter(|(_, c)| c.edge == edge.id)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        let (x, z) = (uses[0], uses[1]);
        b.coedges[x].twin = Some(b.coedges[z].id.clone());
        b.coedges[z].twin = Some(b.coedges[x].id.clone());
    }
    b.shells[0].kind = ShellKind::Outer;
    b
}
#[test]
fn genuine_closed_rational_polar_prism_is_not_an_assumed_circle() {
    use std::f64::consts::FRAC_1_SQRT_2;
    let b = polar_solid(FRAC_1_SQRT_2);
    validate(&b, T).unwrap();
    // Same endpoints, topology and control positions. The different *actual*
    // rational skin is also regular, but does not have the circle's volume.
    let c = polar_solid(0.45);
    validate(&c, T).unwrap();
    let pos = |b: &BrepBodyV2| match &b.faces[0].surface {
        Surface3D::NurbsSurface { surface } => surface.evaluate(3.5, 0.5),
        _ => unreachable!(),
    };
    assert!(pos(&b).distance(pos(&c)) > 0.1);
    let mut flipped = b.clone();
    let rail = &mut flipped.edges[8];
    let Curve3D::Line { start, end } = &mut rail.curve else {
        unreachable!()
    };
    std::mem::swap(start, end);
    rail.domain = interval(1., 0.); // Still hits the correct vertices on both walls.
    assert!(matches!(
        validate(&flipped, T),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
    for k in 0..5 {
        let mut q = b.clone();
        match k {
            0 => {
                let f = &mut q.faces[0];
                let Surface3D::NurbsSurface { surface } = &mut f.surface else {
                    unreachable!()
                };
                for j in [2, 3] {
                    surface.control_points[j].weight = 0.45
                }
            }
            1 => {
                let cs = q
                    .coedges
                    .iter_mut()
                    .find_map(|c| match &mut c.pcurve {
                        PCurve2D::NurbsCurve { control_points, .. } => Some(control_points),
                        _ => None,
                    })
                    .unwrap();
                cs[1].position[0] -= 0.2;
            }
            2 => {
                let cs = q
                    .coedges
                    .iter_mut()
                    .find_map(|c| match &mut c.pcurve {
                        PCurve2D::NurbsCurve { control_points, .. } => Some(control_points),
                        _ => None,
                    })
                    .unwrap();
                cs[1].weight = 0.45;
            }
            3 => {
                let f = &mut q.faces[0];
                let Surface3D::NurbsSurface { surface } = &mut f.surface else {
                    unreachable!()
                };
                surface.control_points[3].pos.y += 0.25;
            }
            _ => {
                let c = q
                    .coedges
                    .iter_mut()
                    .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
                    .unwrap();
                let PCurve2D::NurbsCurve { domain, .. } = &mut c.pcurve else {
                    unreachable!()
                };
                domain.max = 4.;
            }
        }
        assert!(
            validate(&q, T).is_err(),
            "same vertices but stale or corrupted rational interior {k}"
        );
    }
}

pub(in crate::brep::v2) fn u_void_prism_fixture(
    dim: Vec3,
    shift: Vec3,
    inward: bool,
) -> BrepBodyV2 {
    use crate::brep::v2::{
        primitives::create_box,
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };
    let outline = [
        [0., 0.],
        [8., 0.],
        [8., 8.],
        [5., 8.],
        [5., 2.],
        [3., 2.],
        [3., 8.],
        [0., 8.],
    ];
    let mut b = create_extrude_profile(
        BodyId("U host".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..8)
                .map(|i| ProfileSegment::Line {
                    start: outline[i],
                    end: outline[(i + 1) % 8],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        1e-9,
    )
    .unwrap();
    validate(&b, 1e-9).unwrap();
    let c = create_box(
        BodyId("separate box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        dim.x,
        dim.y,
        dim.z,
    )
    .unwrap();
    validate(&c, 1e-9).unwrap();
    second_shell(&mut b, c, 1., shift, inward);
    b
}

#[test]
fn u_void_prism_certifies_true_sealed_cavity_and_signed_material_moments() {
    let b = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
    validate(&b, 1e-9).unwrap();
    assert!(verified_orthogonal_box_void(&b, 1e-9));
    let wire = serde_json::to_string(&b).unwrap();
    let restored = crate::brep::v2::migrate::decode_v2_json(&wire).unwrap();
    assert_eq!(restored, b);
    assert_eq!(
        (
            restored.shells.len(),
            restored.faces.len(),
            restored.edges.len(),
            restored.vertices.len()
        ),
        (2, 16, 36, 24)
    );
    validate(&restored, 1e-9).unwrap();
    let m = crate::brep::v2::measure::measure(&restored).unwrap();
    assert!(
        (m.volume - 204.).abs() < 1e-10 && (m.area - 296.).abs() < 1e-10,
        "{m:?}"
    );
    assert!(m.centroid.distance(Vec3::new(413. / 102., 191. / 51., 2.)) < 1e-10);
    assert_eq!(
        (m.bounds.min, m.bounds.max),
        (Vec3::zero(), Vec3::new(8., 8., 4.))
    );
    use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let bytes = write_step(&b, schema).unwrap();
        assert_eq!(read_step(&bytes).unwrap(), b);
    }
}

#[test]
fn u_void_prism_rejects_notch_intersection_despite_legal_corners_and_center() {
    for (dim, shift) in [
        (Vec3::new(4.75, 1., 1.), Vec3::new(0.5, 4., 1.)), // Center x=2.875; both end x slabs also in material.
        (Vec3::new(2., 1., 1.), Vec3::new(1., 4., 1.)),    // Meets the notch wall x=3.
        (Vec3::new(1., 1., 1.), Vec3::new(3.5, 4., 1.)),   // Box is outside material entirely.
        (Vec3::new(1., 1., 1.), Vec3::new(1., 1., 0.)),    // Touches the external underside.
    ] {
        let b = u_void_prism_fixture(dim, shift, true);
        let persisted =
            crate::brep::v2::migrate::decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(persisted, b); // Structural wire decoding does not certify containment.
        assert!(
            matches!(validate(&persisted,1e-9),Err(BrepV2Error::InvalidGeometry{entity:TopologyId::Shell(_),reason}) if reason.contains("crosses or touches"))
        );
        assert!(crate::brep::v2::measure::measure(&persisted).is_err());
    }
    let mut reversed = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), false);
    reversed.shells[1].kind = ShellKind::Void;
    assert!(
        matches!(validate(&reversed,1e-9),Err(BrepV2Error::UnsupportedGeometry{operation:"orthogonal_box_void",reason}) if reason.contains("inward"))
    );
}

#[test]
fn u_void_prism_rigid_placement_and_bilateral_clearance() {
    let mut b = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -2., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    b.shells.reverse();
    validate(&b, 1e-9).unwrap();
    let m = crate::brep::v2::measure::measure(&b).unwrap();
    assert!((m.volume - 204.).abs() < 1e-10 && (m.area - 296.).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(12., 209. / 102., 344. / 51.)) < 1e-10);
    assert_eq!(
        (m.bounds.min, m.bounds.max),
        (Vec3::new(10., -2., 3.), Vec3::new(14., 6., 11.))
    );
    for (x, good) in [(5., false), (5. + 4e-9, false), (5. + 6e-9, true)] {
        let q = u_void_prism_fixture(Vec3::new(1., 1., 1.), Vec3::new(x, 4., 1.), true);
        if good {
            validate(&q, 1e-9).unwrap();
        } else {
            assert!(
                matches!(validate(&q,1e-9),Err(BrepV2Error::InvalidGeometry{entity:TopologyId::Shell(_),reason}) if reason.contains("crosses or touches"))
            );
        }
    }
}

#[test]
fn u_void_prism_rejects_roundoff_disguising_rail_trim_displacement() {
    let mut b = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
    let f = b.faces.iter().find(|f| f.id.0 == "side:0:2").unwrap();
    let Surface3D::Plane { frame } = f.surface else {
        panic!("expected cardinal frame");
    };
    let ids = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .unwrap()
        .coedges
        .clone();
    let mut changed = 0;
    for c in &mut b.coedges {
        if ids.contains(&c.id) {
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                panic!("expected linear chart");
            };
            for p in [start, end] {
                if p[0] == 3. {
                    let new = p[0].next_up();
                    assert_eq!(frame.point_at(p[0], p[1]), frame.point_at(new, p[1]));
                    p[0] = new;
                    changed += 1;
                }
            }
        }
    }
    assert_eq!(changed, 4);
    assert!(matches!(
        validate(&b, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "orthogonal_box_void",
            ..
        })
    ));
}

#[test]
fn u_void_prism_tangential_uv_origin_does_not_change_material_centroid() {
    use crate::brep::v2::measure::measure;
    let b = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
    let reference = measure(&b).unwrap();
    let mut shifted = b;
    let fi = shifted
        .faces
        .iter()
        .position(|f| {
            matches!(f.surface,Surface3D::Plane{frame} if f.orientation==Orientation::Forward
            && frame.origin.z==4. && frame.normal==Vec3::unit_z())
        })
        .unwrap();
    let f = &mut shifted.faces[fi];
    let Surface3D::Plane { frame } = &mut f.surface else {
        panic!("expected cap");
    };
    let delta = (1_u64 << 52) as f64;
    frame.origin = frame.origin + frame.y_axis * delta;
    f.domain.v.min -= delta;
    f.domain.v.max -= delta;
    let ids = shifted
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .unwrap()
        .coedges
        .clone();
    for c in &mut shifted.coedges {
        if ids.contains(&c.id) {
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                panic!("expected linear cap chart");
            };
            start[1] -= delta;
            end[1] -= delta;
        }
    }
    validate(&shifted, 1e-9).unwrap();
    assert_eq!(measure(&shifted).unwrap(), reference);
    assert!((reference.centroid.y - 191. / 51.).abs() < 1e-12);
}

#[test]
fn u_void_prism_rejects_double_ownership_before_geometric_certification() {
    let mut b = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
    let stolen = b.shells[0].faces[0].clone();
    b.shells[1].faces[0] = stolen.clone();
    let wire = serde_json::to_string(&b).unwrap();
    let structurally = crate::brep::v2::migrate::decode_v2_json(&wire).unwrap();
    assert_eq!(b, structurally);
    assert!(
        matches!(validate(&structurally,1e-9),Err(BrepV2Error::InvalidTopology{entity:TopologyId::Face(id),reason}) if id==stolen && reason=="more than one owner or repeated child")
    );
}

#[path = "sealed_cardinal_box_void_native_tests.rs"]
mod sealed_cardinal_box_void_native_tests;
