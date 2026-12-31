use tomo_blueprint::physics::{solve, PhysicsGoal as G, SolveError, SolveSettings, SolveStatus};
use tomo_geom::Vec3;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn anchor(i: usize) -> G {
    G::Anchor {
        particle: i,
        target: None,
    }
}

fn run(points: &[Vec3], goals: &[G]) -> tomo_blueprint::physics::Solution {
    let settings = SolveSettings {
        max_iterations: 1500,
        force_tolerance: 1e-6,
    };
    let result = solve(points, goals, settings).unwrap();
    assert_eq!(result.status, SolveStatus::Equilibrium, "{result:?}");
    assert_eq!(result, solve(points, goals, settings).unwrap());
    result
}

#[test]
fn a_loaded_membrane_relaxes_an_architectural_roof_with_fixed_boundary() {
    let n = 9;
    let mut points = vec![];
    let mut triangles = vec![];
    let mut goals = vec![];
    for y in 0..n {
        for x in 0..n {
            let index = y * n + x;
            points.push(p(x as f64, y as f64, 10.));
            if x == 0 || y == 0 || x == n - 1 || y == n - 1 {
                goals.push(anchor(index));
            } else {
                goals.push(G::Load {
                    particle: index,
                    force: p(0., 0., -0.1),
                });
            }
            if x + 1 < n && y + 1 < n {
                triangles.push([index, index + 1, index + n + 1]);
                triangles.push([index, index + n + 1, index + n]);
            }
        }
    }
    // Stabilize in-plane sampling against the natural tangential null space
    // of a membrane area objective, while keeping its out-of-plane movement.
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if x + 1 < n {
                goals.push(G::Spring {
                    particles: [i, i + 1],
                    rest_length: None,
                    stiffness: 2.,
                });
            }
            if y + 1 < n {
                goals.push(G::Spring {
                    particles: [i, i + n],
                    rest_length: None,
                    stiffness: 2.,
                });
            }
        }
    }
    goals.push(G::AreaTension {
        triangles: triangles.clone(),
        tension: 3.,
    });
    let result = run(&points, &goals);
    assert!(result.positions[40].z < 9.9 && result.positions[40].z > 9.0);
    for goal in &goals {
        if let G::Anchor { particle, .. } = goal {
            assert_eq!(result.positions[*particle], points[*particle]);
        }
    }
    assert!(
        (result.positions[40].x - 4.).abs() < 1e-6 && (result.positions[40].y - 4.).abs() < 1e-6
    );
    let area = |ps: &[Vec3]| {
        triangles
            .iter()
            .map(|&[a, b, c]| 0.5 * (ps[b] - ps[a]).cross(ps[c] - ps[a]).length())
            .sum::<f64>()
    };
    assert!(area(&result.positions) > area(&points));
    println!(
        "membrane: iterations={}, residual={:.9}, center={:.9}, area={:.9}",
        result.iterations,
        result.max_free_force,
        result.positions[40].z,
        area(&result.positions)
    );
}

fn tetra() -> (Vec<Vec3>, Vec<[usize; 3]>) {
    (
        vec![
            p(10., 20., 30.),
            p(12., 20., 30.),
            p(10., 22., 30.),
            p(10., 20., 32.),
        ],
        vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
    )
}

#[test]
fn closed_shell_pressure_expands_and_contracts_against_elastic_edges() {
    let (points, triangles) = tetra();
    // All base vertices fixed; apex free. Exact volume V=2/3*h, while the
    // spring to the lower apex position and sloping springs stabilize it.
    let base_goals = vec![
        anchor(0),
        anchor(1),
        anchor(2),
        G::Spring {
            particles: [0, 3],
            rest_length: None,
            stiffness: 12.,
        },
        G::Spring {
            particles: [1, 3],
            rest_length: None,
            stiffness: 12.,
        },
        G::Spring {
            particles: [2, 3],
            rest_length: None,
            stiffness: 12.,
        },
    ];
    for pressure in [-0.5, 0.5] {
        let mut goals = base_goals.clone();
        goals.push(G::Pressure {
            triangles: triangles.clone(),
            pressure,
        });
        let result = run(&points, &goals);
        assert_eq!(result.positions[..3], points[..3]);
        let displacement = result.positions[3].z - points[3].z;
        assert!(displacement * pressure > 0. && displacement.abs() < 0.2);
        // Orienting the entire shell inward must give the same result.
        let inward = triangles.iter().map(|&[a, b, c]| [a, c, b]).collect();
        goals.pop();
        goals.push(G::Pressure {
            triangles: inward,
            pressure,
        });
        let reverse = run(&points, &goals);
        assert!(result.positions[3].distance(reverse.positions[3]) < 1e-8);
        let force = (0..3).fold(Vec3::zero(), |sum, i| {
            let delta = result.positions[i] - result.positions[3];
            let len = delta.length();
            sum + delta * (12. * (len - points[i].distance(points[3])) / len)
        });
        assert!((force + p(0., 0., pressure * 2. / 3.)).length() < 1e-6);
        println!(
            "pressure {pressure}: iterations={}, residual={:.9}, apex movement={:.9}",
            result.iterations, result.max_free_force, displacement
        );
    }
}

#[test]
fn open_or_inconsistent_shells_are_not_pressure_vessels() {
    let (points, triangles) = tetra();
    for faces in [
        triangles[..3].to_vec(),
        vec![[0, 1, 2], triangles[1], triangles[2], triangles[3]],
    ] {
        assert_eq!(
            solve(
                &points,
                &[G::Pressure {
                    triangles: faces,
                    pressure: 1.
                }],
                SolveSettings::default()
            ),
            Err(SolveError::InvalidPressureShell(0))
        );
    }
}

#[test]
fn two_translated_shells_with_opposite_winding_use_their_own_outward_sign() {
    let (mut points, triangles) = tetra();
    let offset = p(10000., -5000., 50.);
    points.extend_from_within(..);
    for q in &mut points[4..] {
        *q = *q + offset;
    }
    let mut goals = vec![];
    let mut both = triangles.clone();
    both.extend(triangles.iter().map(|&[a, b, c]| [a + 4, c + 4, b + 4]));
    for shift in [0, 4] {
        for i in 0..3 {
            goals.push(anchor(i + shift));
            goals.push(G::Spring {
                particles: [i + shift, 3 + shift],
                rest_length: None,
                stiffness: 12.,
            });
        }
    }
    goals.push(G::Pressure {
        triangles: both,
        pressure: 0.5,
    });
    let result = run(&points, &goals);
    let q = result.positions[3];
    let r = result.positions[7] - offset;
    assert!(q.distance(r) < 1e-8);
    assert!(q.z > 32.);
}

#[test]
fn saved_quad_membrane_graph_feeds_native_marker_preview() {
    use tomo_blueprint::evaluator::brep_v2_bridge::{evaluate_exact_preview_batch, ExactOutputPin};
    use tomo_blueprint::types::TreeBranch;
    use tomo_blueprint::{BlueprintGraph, NodeInstance, PinValue as V, Wire};
    use tomo_nurbs::brep::v2::BodyId;
    let make = |id: &str, kind: &str, params: Vec<(&str, V)>| NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        params: params.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        label: None,
    };
    let link = |a: &str, from: &str, b: &str, to: &str| Wire {
        id: format!("{a}:{from}-{b}:{to}"),
        from_node: a.into(),
        from_pin: from.into(),
        to_node: b.into(),
        to_pin: to.into(),
    };
    let points: Vec<_> = (0..9)
        .map(|i| p((i % 3) as f64, (i / 3) as f64, 3.))
        .collect();
    let original_faces: Vec<_> = [0, 1, 3, 4]
        .into_iter()
        .enumerate()
        .map(|(i, a)| TreeBranch {
            path: vec![4, i as i32],
            items: vec![a as f64, (a + 1) as f64, (a + 4) as f64, (a + 3) as f64],
        })
        .collect();
    let edges: Vec<_> = (0..9)
        .flat_map(|i| {
            [
                (i % 3 != 2).then_some([i, i + 1]),
                (i / 3 != 2).then_some([i, i + 3]),
            ]
        })
        .flatten()
        .collect();
    let mut graph = BlueprintGraph {
        version: "1".into(),
        name: "Quad membrane".into(),
        description: String::new(),
        nodes: vec![
            make(
                "anchor",
                "physics.anchor",
                vec![(
                    "indices",
                    V::FloatList(vec![0., 1., 2., 3., 5., 6., 7., 8.]),
                )],
            ),
            make(
                "area",
                "physics.area_tension",
                vec![
                    ("faces", V::FloatTree(original_faces.clone())),
                    ("tension", V::Float(3.)),
                ],
            ),
            make(
                "springs",
                "physics.spring",
                vec![
                    (
                        "a",
                        V::FloatList(edges.iter().map(|e| e[0] as f64).collect()),
                    ),
                    (
                        "b",
                        V::FloatList(edges.iter().map(|e| e[1] as f64).collect()),
                    ),
                    ("stiffness", V::Float(2.)),
                ],
            ),
            make(
                "load",
                "physics.load",
                vec![
                    ("indices", V::FloatList(vec![4.])),
                    ("force", V::Vec3(p(0., 0., -0.2))),
                ],
            ),
            make("merge", "physics.merge_goals", vec![]),
            make(
                "solve",
                "physics.solve",
                vec![("points", V::Vec3List(points.clone()))],
            ),
            make("markers", "solid.sphere", vec![("radius", V::Float(0.05))]),
        ],
        wires: vec![
            link("anchor", "goals", "merge", "a"),
            link("area", "goals", "merge", "b"),
            link("springs", "goals", "merge", "c"),
            link("load", "goals", "merge", "d"),
            link("merge", "goals", "solve", "goals"),
            link("solve", "points", "markers", "center"),
        ],
    };
    graph = serde_json::from_str(&serde_json::to_string(&graph).unwrap()).unwrap();
    let preview = evaluate_exact_preview_batch(
        &graph,
        &[ExactOutputPin {
            node: "markers".into(),
            port: "geometry".into(),
            body: BodyId("markers".into()),
        }],
    )
    .unwrap();
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert_eq!(preview.bodies.len(), 9);
    for i in 0..9 {
        let q = preview.bodies[i].placement.frame().origin;
        if i == 4 {
            assert!(q.z < 3. && q.z > 2.8);
        } else {
            assert_eq!(q, points[i]);
        }
    }
    let V::FloatTree(faces) = &graph.nodes[1].params["faces"] else {
        panic!("face tree lost");
    };
    assert_eq!(*faces, original_faces);
    // Substitute a closed triangulated shell using the pressure node; use
    // actual native point-marker preview through a saved graph as well.
    let (tetra_points, triangles) = tetra();
    let pressure_faces = triangles
        .iter()
        .enumerate()
        .map(|(i, ids)| TreeBranch {
            path: vec![i as i32],
            items: ids.iter().map(|&j| j as f64).collect(),
        })
        .collect();
    graph.nodes[0]
        .params
        .insert("indices".into(), V::FloatList(vec![0., 1., 2.]));
    graph.nodes[1].kind = "physics.pressure".into();
    graph.nodes[1].params = make(
        "area",
        "physics.pressure",
        vec![
            ("faces", V::FloatTree(pressure_faces)),
            ("pressure", V::Float(0.5)),
        ],
    )
    .params;
    graph.nodes[2].params = make(
        "springs",
        "physics.spring",
        vec![
            ("a", V::FloatList(vec![0., 1., 2.])),
            ("b", V::FloatList(vec![3., 3., 3.])),
            ("stiffness", V::Float(12.)),
        ],
    )
    .params;
    graph.nodes[3]
        .params
        .insert("indices".into(), V::FloatList(vec![]));
    graph.nodes[5]
        .params
        .insert("points".into(), V::Vec3List(tetra_points.clone()));
    let preview = evaluate_exact_preview_batch(
        &graph,
        &[ExactOutputPin {
            node: "markers".into(),
            port: "geometry".into(),
            body: BodyId("markers".into()),
        }],
    )
    .unwrap();
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert_eq!(preview.bodies.len(), 4);
    assert!(preview.bodies[3].placement.frame().origin.z > tetra_points[3].z);
}

#[test]
fn closed_quad_box_pressure_graph_expands_and_contracts_without_manual_triangulation() {
    use tomo_blueprint::evaluator::brep_v2_bridge::{evaluate_exact_preview_batch, ExactOutputPin};
    use tomo_blueprint::types::TreeBranch;
    use tomo_blueprint::{BlueprintGraph, NodeInstance, PinValue as V, Wire};
    use tomo_nurbs::brep::v2::BodyId;

    let points = vec![
        p(0., 0., 0.),
        p(1., 0., 0.),
        p(1., 1., 0.),
        p(0., 1., 0.),
        p(0., 0., 1.),
        p(1., 0., 1.),
        p(1., 1., 1.),
        p(0., 1., 1.),
    ];
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let faces: Vec<_> = quads
        .iter()
        .enumerate()
        .map(|(i, q)| TreeBranch {
            path: vec![9, i as i32],
            items: q.iter().map(|&j| j as f64).collect(),
        })
        .collect();
    // Brace the four-sided frames against shear: an unbraced edge-only
    // cube is a folding mechanism, not a pressure-stable elastic shell.
    let edges = [
        [0, 1],
        [1, 2],
        [2, 3],
        [3, 0],
        [4, 5],
        [5, 6],
        [6, 7],
        [7, 4],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
        [0, 2],
        [4, 6],
        [0, 5],
        [1, 6],
        [2, 7],
        [3, 4],
    ];
    let make = |id: &str, kind: &str, params: Vec<(&str, V)>| NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        label: None,
        params: params.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    };
    let link = |a: &str, from: &str, b: &str, to: &str| Wire {
        id: format!("{a}:{from}-{b}:{to}"),
        from_node: a.into(),
        from_pin: from.into(),
        to_node: b.into(),
        to_pin: to.into(),
    };
    let mut graph = BlueprintGraph {
        version: "1".into(),
        name: "Quad box pressure".into(),
        description: String::new(),
        nodes: vec![
            make(
                "anchors",
                "physics.anchor",
                vec![("indices", V::FloatList(vec![0., 1., 2., 3.]))],
            ),
            make(
                "springs",
                "physics.spring",
                vec![
                    (
                        "a",
                        V::FloatList(edges.iter().map(|e| e[0] as f64).collect()),
                    ),
                    (
                        "b",
                        V::FloatList(edges.iter().map(|e| e[1] as f64).collect()),
                    ),
                    ("stiffness", V::Float(30.)),
                ],
            ),
            make(
                "pressure",
                "physics.pressure",
                vec![
                    ("faces", V::FloatTree(faces.clone())),
                    ("pressure", V::Float(0.5)),
                ],
            ),
            make("merge", "physics.merge_goals", vec![]),
            make(
                "solve",
                "physics.solve",
                vec![
                    ("points", V::Vec3List(points.clone())),
                    ("max_iterations", V::Int(1500)),
                ],
            ),
            make("markers", "solid.sphere", vec![("radius", V::Float(0.05))]),
        ],
        wires: vec![
            link("anchors", "goals", "merge", "a"),
            link("springs", "goals", "merge", "b"),
            link("pressure", "goals", "merge", "c"),
            link("merge", "goals", "solve", "goals"),
            link("solve", "points", "markers", "center"),
        ],
    };
    let pins = [ExactOutputPin {
        node: "markers".into(),
        port: "geometry".into(),
        body: BodyId("markers".into()),
    }];
    let volume = |ps: &[Vec3]| {
        quads
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .map(|[a, b, c]| ps[a].dot(ps[b].cross(ps[c])) / 6.)
            .sum::<f64>()
    };
    assert!((volume(&points) - 1.).abs() < 1e-12);
    for pressure in [-0.5, 0.5] {
        graph.nodes[2]
            .params
            .insert("pressure".into(), V::Float(pressure));
        let saved = serde_json::from_str(&serde_json::to_string(&graph).unwrap()).unwrap();
        let preview = evaluate_exact_preview_batch(&saved, &pins).unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        let solved: Vec<_> = preview
            .bodies
            .iter()
            .map(|body| body.placement.frame().origin)
            .collect();
        assert_eq!(solved.len(), 8);
        assert_eq!(solved[..4], points[..4]);
        // Independent native solve uses the explicit reference splitting.
        // Graph output must reproduce it, including equilibrium, rather than
        // merely displaying a finite intermediate geometry.
        let mut reference: Vec<_> = (0..4).map(anchor).collect();
        reference.extend(edges.iter().map(|&particles| G::Spring {
            particles,
            rest_length: None,
            stiffness: 30.,
        }));
        reference.push(G::Pressure {
            triangles: quads
                .iter()
                .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect(),
            pressure,
        });
        let equilibrium = run(&points, &reference);
        assert_eq!(solved, equilibrium.positions);
        let v = volume(&solved);
        assert!(
            (v - 1.) * pressure > 0. && (v - 1.).abs() < 0.2,
            "pressure={pressure}: volume={v}"
        );
        println!(
            "quad shell pressure={pressure}: volume={v:.9}, iterations={}, residual={:.9}",
            equilibrium.iterations, equilibrium.max_free_force
        );
    }
    let mut open = faces;
    open.pop();
    graph.nodes[2]
        .params
        .insert("faces".into(), V::FloatTree(open));
    let preview = evaluate_exact_preview_batch(&graph, &pins).unwrap();
    assert!(preview.bodies.is_empty());
    assert!(preview
        .diagnostics
        .iter()
        .any(|d| d.message.contains("closed mesh shell")));
}
