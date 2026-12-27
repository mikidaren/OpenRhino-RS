//! Independent architectural oracle for a floor-open, through-wall Boolean.
//! The test constructs ordinary closed prisms through the generic API. It
//! checks the returned B-Rep, not a second run of the production classifier,
//! cutter displacement, stitcher, or tessellator.
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelStepSchemaV2},
    measure::measure,
    session::{KernelSessionErrorV2, KernelSessionV2},
    step_io::read_step,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, Edge, Face, Orientation, PCurve2D, ShellKind,
    Surface3D, TopologyEvolution, TopologyId, TopologyRef,
};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};

const WALL: &str = "doorway-wall";
const TOOL: &str = "doorway-tool";
const TOL: f64 = 1e-9;

type Point = [f64; 3];
type Support = (usize, i8, u64);

fn prism(id: &str, [x0, y0, z0]: Point, [x1, y1, z1]: Point) -> BrepBodyV2 {
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    create_extrude_profile(
        BodyId(id.to_owned()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., z0),
                ..Plane::xy()
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., z1 - z0),
        TOL,
    )
    .unwrap()
}

// Values are powers of two or exact dyadic fractions, including all section
// parameters (no incidental 1/3 via cutter penetration through the wall).
fn stock() -> BrepBodyV2 {
    prism(WALL, [0., 0., 0.], [8., 1., 4.])
}
fn matched_tool() -> BrepBodyV2 {
    prism(TOOL, [2., -1., 0.], [5., 3., 3.])
}
fn start(a: &BrepBodyV2, b: &BrepBodyV2) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("floor-doorway-architectural-workflow").unwrap();
    s.import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
        .unwrap();
    assert_eq!(s.history_depths(), (1, 0));
    assert_eq!(s.revision(), 1);
    s
}
fn difference() -> KernelCommandV2 {
    let wire = serde_json::json!({
        "type": "boolean",
        "operation": "difference",
        "left": WALL,
        "right": TOOL
    });
    let cmd: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
    cmd
}
fn entity(id: &str) -> EntityIdV2 {
    EntityIdV2(id.to_owned())
}

fn coordinates(p: Vec3) -> Point {
    [p.x, p.y, p.z].map(|v| if v == 0. { 0. } else { v })
}
fn world(b: &BrepBodyV2, p: Vec3) -> Point {
    let f = b.placement.frame();
    coordinates(f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z)
}
fn local_vertex(b: &BrepBodyV2, id: &crate::brep::v2::VertexId) -> Vec3 {
    b.vertices
        .iter()
        .find(|v| &v.id == id)
        .expect("edge endpoint belongs to the same body")
        .position
}
fn edge_ends(b: &BrepBodyV2, e: &Edge) -> [Point; 2] {
    let a = local_vertex(b, &e.start);
    let z = local_vertex(b, &e.end);
    assert_eq!(e.curve, Curve3D::Line { start: a, end: z });
    [world(b, a), world(b, z)]
}
fn support_key(axis: usize, sign: i8, position: f64) -> Support {
    (
        axis,
        sign,
        if position == 0. {
            0
        } else {
            position.to_bits()
        },
    )
}
fn support(b: &BrepBodyV2, face: &Face) -> Support {
    let Surface3D::Plane { frame } = face.surface else {
        panic!("doorway face needs its true plane, not approximation");
    };
    let rigid = b.placement.frame();
    let n = frame.normal
        * match face.orientation {
            Orientation::Forward => 1.,
            Orientation::Reversed => -1.,
        };
    let n = coordinates(rigid.x_axis * n.x + rigid.y_axis * n.y + rigid.normal * n.z);
    let axis = n.iter().position(|v| *v != 0.).unwrap();
    assert_eq!(n.iter().filter(|&&v| v != 0.).count(), 1);
    assert!(n[axis] == 1. || n[axis] == -1.);
    support_key(axis, n[axis] as i8, world(b, frame.origin)[axis])
}
fn loop_points(b: &BrepBodyV2, f: &Face) -> Vec<Point> {
    assert!(
        f.inner_loops.is_empty(),
        "a floor doorway is an exterior notch, never a tunnel with a sill"
    );
    let ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .expect("owned outer face ring");
    ring.coedges
        .iter()
        .map(|id| {
            let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
            let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
            let p = edge_ends(b, e);
            p[usize::from(c.orientation == Orientation::Reversed)]
        })
        .collect()
}

fn project(p: Point, axis: usize) -> [f64; 2] {
    [p[(axis + 1) % 3], p[(axis + 2) % 3]]
}
fn twice_area(b: &BrepBodyV2, face: &Face) -> f64 {
    let (axis, sign, bits) = support(b, face);
    let mut ring = Vec::new();
    for p in loop_points(b, face) {
        assert_eq!(p[axis], f64::from_bits(bits));
        ring.push(project(p, axis));
    }
    let area2 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, z)| a[0] * z[1] - a[1] * z[0])
        .sum::<f64>();
    assert_eq!(area2.signum(), f64::from(sign));
    area2.abs()
}
fn has_plane_point(b: &BrepBodyV2, face: &Face, p: Point) -> bool {
    let (axis, _, bits) = support(b, face);
    if p[axis] != f64::from_bits(bits) {
        return false;
    }
    // Winding parity on independent 2D projections, called only for
    // dyadic probes off every edge; horizontal spans cannot divide by zero.
    let p = project(p, axis);
    let ring = loop_points(b, face)
        .into_iter()
        .map(|r| project(r, axis))
        .collect::<Vec<_>>();
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|(a, z)| {
            (a[1] > p[1]) != (z[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) * (z[0] - a[0]) / (z[1] - a[1])
        })
        .count()
        % 2
        == 1
}
fn ray_has_material(b: &BrepBodyV2, p: Point) -> bool {
    b.faces
        .iter()
        .filter(|&f| {
            let (axis, _, bits) = support(b, f);
            let y = f64::from_bits(bits);
            axis == 1 && y > p[1] && has_plane_point(b, f, [p[0], y, p[2]])
        })
        .count()
        % 2
        == 1
}

fn check_geometry(b: &BrepBodyV2) {
    validate(b, TOL).unwrap();
    let [shell] = b.shells.as_slice() else {
        panic!("the two legs and head form one watertight wall");
    };
    assert_eq!(shell.kind, ShellKind::Outer);
    assert_eq!(
        b.vertices.len() as isize - b.edges.len() as isize + b.faces.len() as isize,
        2,
        "notch has genus zero even if a planar support is partitioned"
    );
    let mut areas = BTreeMap::<Support, f64>::new();
    for face in &b.faces {
        *areas.entry(support(b, face)).or_default() += twice_area(b, face) / 2.;
    }
    let expected = BTreeMap::from([
        (support_key(0, -1, 0.), 4.),
        (support_key(0, 1, 8.), 4.),
        (support_key(1, -1, 0.), 23.),
        (support_key(1, 1, 1.), 23.),
        (support_key(2, -1, 0.), 5.), // two legs only, never a sill in the opening
        (support_key(2, 1, 4.), 8.),
        (support_key(0, 1, 2.), 3.),  // west jamb faces into opening
        (support_key(0, -1, 5.), 3.), // east jamb faces into opening
        (support_key(2, -1, 3.), 3.), // lintel faces down into opening
    ]);
    assert_eq!(areas, expected);
    for e in &b.edges {
        edge_ends(b, e);
        let uses = b
            .coedges
            .iter()
            .filter(|c| c.edge == e.id)
            .collect::<Vec<_>>();
        let [a, z] = uses.as_slice() else {
            panic!("each exact master rail must have exactly two uses");
        };
        assert_eq!(a.twin.as_ref(), Some(&z.id));
        assert_eq!(z.twin.as_ref(), Some(&a.id));
        assert_ne!(a.orientation, z.orientation);
        assert!(matches!(a.pcurve, PCurve2D::Line { .. }));
        assert!(matches!(z.pcurve, PCurve2D::Line { .. }));
    }
    let m = measure(b).unwrap();
    // Stock 8 × 1 × 4 minus the clipped 3 × 1 × 3 aperture.
    assert!((m.volume - 23.).abs() < 1e-10);
    assert!((m.area - 76.).abs() < 1e-10);
    assert!((m.centroid.x - 193. / 46.).abs() < 1e-12);
    assert!((m.centroid.y - 0.5).abs() < 1e-12);
    assert!((m.centroid.z - 101. / 46.).abs() < 1e-12);
    assert_eq!(coordinates(m.bounds.min), [0., 0., 0.]);
    assert_eq!(coordinates(m.bounds.max), [8., 1., 4.]);

    for x in [1., 3.5, 7.] {
        for y in [-0.5, 0.5, 1.5] {
            for z in [0.25, 2.75, 3.5, 4.5] {
                let material = y == 0.5 && z < 4. && !(2. < x && x < 5. && z < 3.);
                assert_eq!(ray_has_material(b, [x, y, z]), material, "{x}/{y}/{z}");
            }
        }
        let floor_owners = b
            .faces
            .iter()
            .filter(|&face| {
                support(b, face) == support_key(2, -1, 0.) && has_plane_point(b, face, [x, 0.5, 0.])
            })
            .count();
        assert_eq!(floor_owners, usize::from(x != 3.5), "floor at x={x}");
    }
}

fn reference(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}
fn face_by_support(b: &BrepBodyV2, s: Support) -> &Face {
    let owners = b
        .faces
        .iter()
        .filter(|f| support(b, f) == s)
        .collect::<Vec<_>>();
    let [f] = owners.as_slice() else {
        panic!("expected one authored support {s:?}")
    };
    f
}
fn recipients(e: &TopologyEvolution, src: &TopologyRef) -> Vec<TopologyRef> {
    let keep = e
        .preserved
        .iter()
        .filter(|l| &l.from == src)
        .collect::<Vec<_>>();
    let split = e
        .split
        .iter()
        .filter(|l| &l.from == src)
        .collect::<Vec<_>>();
    let deleted = e.deleted.iter().filter(|l| *l == src).count();
    assert!(!e.merged.iter().any(|l| l.from.contains(src)));
    assert_eq!(keep.len() + split.len() + deleted, 1, "lineage for {src:?}");
    if let [k] = keep.as_slice() {
        vec![k.to.clone()]
    } else if let [split] = split.as_slice() {
        assert!(split.into.len() >= 2, "{src:?}");
        split.into.clone()
    } else {
        Vec::new()
    }
}
fn faces_for<'a>(b: &'a BrepBodyV2, targets: &[TopologyRef]) -> Vec<&'a Face> {
    targets
        .iter()
        .map(|t| {
            assert_eq!(t.body, b.id);
            let TopologyId::Face(id) = &t.entity else {
                panic!("a face must name face descendants only");
            };
            b.faces.iter().find(|f| &f.id == id).unwrap()
        })
        .collect()
}
fn x_interval(b: &BrepBodyV2, e: &Edge, y: f64) -> Option<(f64, f64)> {
    let [a, z] = edge_ends(b, e);
    (a[1] == y && z[1] == y && a[2] == 0. && z[2] == 0. && a[0] != z[0])
        .then(|| (a[0].min(z[0]), a[0].max(z[0])))
}
fn assert_pieces(mut x: Vec<(f64, f64)>) {
    x.sort_by(|a, z| a.0.total_cmp(&z.0));
    let mut merged = Vec::<(f64, f64)>::new();
    for p in x {
        if let Some(last) = merged.last_mut() {
            assert!(last.1 <= p.0, "rail spans overlap");
            if last.1 == p.0 {
                last.1 = p.1;
                continue;
            }
        }
        merged.push(p);
    }
    assert_eq!(merged, [(0., 2.), (5., 8.)], "rail crossing door threshold");
}
fn check_lineage(stock: &BrepBodyV2, tool: &BrepBodyV2, out: &BrepBodyV2, e: &TopologyEvolution) {
    assert_eq!(out.id, stock.id);
    let left = reference(stock, TopologyId::Body(stock.id.clone()));
    assert_eq!(recipients(e, &left), [left.clone()]);
    let right = reference(tool, TopologyId::Body(tool.id.clone()));
    assert!(recipients(e, &right).is_empty());
    for y in [0., 1.] {
        let matching = stock
            .edges
            .iter()
            .filter(|edge| x_interval(stock, edge, y) == Some((0., 8.)))
            .collect::<Vec<_>>();
        let [rail] = matching.as_slice() else {
            panic!("one identifiable authored floor rail at y={y}")
        };
        let src = reference(stock, TopologyId::Edge(rail.id.clone()));
        let into = recipients(e, &src);
        assert!(into.len() >= 2, "floor rail must split, not disappear");
        assert_pieces(
            into.iter()
                .map(|t| {
                    assert_eq!(t.body, out.id);
                    let TopologyId::Edge(id) = &t.entity else {
                        panic!("an edge must map to an edge")
                    };
                    let edge = out.edges.iter().find(|edge| &edge.id == id).unwrap();
                    x_interval(out, edge, y).expect("split edge retains the exact support")
                })
                .collect(),
        );
        // A counterfeit sill cannot be hidden by omitting its lineage.
        assert_pieces(
            out.edges
                .iter()
                .filter_map(|e| x_interval(out, e, y))
                .collect(),
        );
    }
    let floor = support_key(2, -1, 0.);
    let src = reference(
        stock,
        TopologyId::Face(face_by_support(stock, floor).id.clone()),
    );
    let floor_desc = recipients(e, &src);
    assert!(floor_desc.len() >= 2);
    let floor_faces = faces_for(out, &floor_desc);
    assert!(floor_faces.iter().all(|f| support(out, f) == floor));
    assert_eq!(
        floor_faces
            .iter()
            .map(|f| twice_area(out, f) / 2.)
            .sum::<f64>(),
        5.
    );
    let tool_floor = reference(
        tool,
        TopologyId::Face(face_by_support(tool, floor).id.clone()),
    );
    assert!(
        recipients(e, &tool_floor).is_empty(),
        "redundant tool floor owns no material"
    );
    for (axis, sign, value) in [(0, -1, 2.), (0, 1, 5.), (2, 1, 3.)] {
        let source_face = face_by_support(tool, support_key(axis, sign, value));
        let src = reference(tool, TopologyId::Face(source_face.id.clone()));
        let into = recipients(e, &src);
        let created = faces_for(out, &into);
        assert!(
            !created.is_empty(),
            "cutter material boundary lost its ancestry"
        );
        assert!(
            created
                .iter()
                .all(|f| support(out, f) == support_key(axis, -sign, value)),
            "difference reverses cutter material normals"
        );
        assert_eq!(
            created.iter().map(|f| twice_area(out, f) / 2.).sum::<f64>(),
            3.
        );
    }
    for (axis, sign, pos) in [(0, -1, 0.), (0, 1, 8.), (1, -1, 0.), (1, 1, 1.), (2, 1, 4.)] {
        let s = support_key(axis, sign, pos);
        let src = reference(
            stock,
            TopologyId::Face(face_by_support(stock, s).id.clone()),
        );
        let into = recipients(e, &src);
        let f = faces_for(out, &into);
        assert!(!f.is_empty() && f.iter().all(|face| support(out, face) == s));
        let owner_area = f.iter().map(|f| twice_area(out, f) / 2.).sum::<f64>();
        assert_eq!(
            owner_area,
            [[4., 4.], [23., 23.], [0., 8.]][axis][usize::from(sign == 1)]
        );
    }
}

#[test]
fn wave_d_floor_doorway_generic_difference_cold_redo_and_real_step() {
    let (left, right) = (stock(), matched_tool());
    let mut live = start(&left, &right);
    let a = entity(WALL);
    let b = entity(TOOL);
    let initial = live.export_checkpoint_json().unwrap();

    let preview = live
        .execute(KernelCommandV2::Preview {
            owner: "door-profile".into(),
            base_revision: 1,
            edit: Box::new(difference()),
        })
        .unwrap();
    let KernelOutputV2::Preview {
        lease,
        change: wanted,
    } = preview.output
    else {
        panic!("a generic supported Boolean must be previewable");
    };
    assert_eq!(live.export_checkpoint_json().unwrap(), initial);
    assert!(live.preview_entity(&lease, &b).unwrap().is_none());
    assert_eq!(live.body(&a).unwrap(), &left);
    assert_eq!(live.body(&b).unwrap(), &right);
    let draft = live
        .preview_entity(&lease, &a)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    check_geometry(&draft);
    check_lineage(&left, &right, &draft, &wanted.topology);

    let committed = live
        .execute(KernelCommandV2::CommitPreview { lease })
        .unwrap();
    let KernelOutputV2::Edited { change } = committed.output else {
        panic!("one atomic editing revision, not an untracked geometry change");
    };
    assert_eq!(change, wanted);
    assert_eq!((committed.base_revision, committed.revision), (1, 2));
    assert_eq!(change.upserted, [a.clone()]);
    assert_eq!(change.removed, [b.clone()]);
    assert_eq!(live.history_depths(), (2, 0));
    assert_eq!(live.body(&a).unwrap(), &draft);
    assert!(live.entity(&b).is_none());

    live.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(live.history_depths(), (1, 1));
    assert_eq!(live.body(&a).unwrap(), &left);
    assert_eq!(live.body(&b).unwrap(), &right);
    let checkpoint = live.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("floor-doorway-cold", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(cold.history_depths(), (1, 1));
    assert!(matches!(
        cold.execute_at(1, difference()),
        Err(KernelSessionErrorV2::StaleRevision { .. })
    ));
    let missing = KernelCommandV2::Boolean {
        operation: super::ops::BooleanOpV2::Difference,
        left: left.id.clone(),
        right: BodyId("unavailable-doorway-tool".to_owned()),
    };
    assert!(matches!(
        cold.execute(missing),
        Err(KernelSessionErrorV2::MissingEntity(_))
    ));
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);

    assert_eq!(
        live.execute(KernelCommandV2::Redo {}).unwrap(),
        cold.execute(KernelCommandV2::Redo {}).unwrap()
    );
    assert_eq!(cold.history_depths(), (2, 0));
    assert_eq!(cold.body(&a).unwrap(), &draft);
    assert!(cold.entity(&b).is_none());
    check_geometry(cold.body(&a).unwrap());
    let stable = cold.export_checkpoint_json().unwrap();
    assert_eq!(stable, live.export_checkpoint_json().unwrap());
    for (kernel, schema, name) in [
        (
            KernelStepSchemaV2::Ap214,
            "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));",
            "floor-doorway-AP214.step",
        ),
        (
            KernelStepSchemaV2::Ap242,
            "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
            "floor-doorway-AP242.step",
        ),
    ] {
        let response = cold
            .execute(KernelCommandV2::ExportStep {
                entity: a.clone(),
                schema: kernel,
            })
            .unwrap();
        let KernelOutputV2::Step { text } = response.output else {
            panic!("missing STEP exchange bytes");
        };
        assert!(text.lines().any(|line| line == schema));
        assert!(text.contains("MANIFOLD_SOLID_BREP("));
        assert!(text.contains("ADVANCED_FACE("));
        assert!(text.contains("=LINE(") && !text.contains("FACETED_BREP("));
        let reopened = read_step(&text).unwrap();
        assert_eq!(
            reopened, draft,
            "trim, placement, and persistent IDs roundtrip"
        );
        check_geometry(&reopened);
        if let Some(dir) = std::env::var_os("TOMO_FLOOR_DOORWAY_WITNESS_DIR") {
            std::fs::write(std::path::Path::new(&dir).join(name), text).unwrap();
        }
    }
    assert_eq!(cold.export_checkpoint_json().unwrap(), stable);
}

#[test]
fn wave_d_floor_doorway_distinguishes_unproved_gaps_and_face_contact() {
    // Floor of the tool is one ULP above the host floor. Neither an
    // exact portal nor a supported positive threshold a tolerance away.
    let left = prism(WALL, [0., 0., 1.], [8., 1., 5.]);
    let right = prism(TOOL, [2., -1., 1_f64.next_up()], [5., 3., 4.]);
    let mut live = start(&left, &right);
    let before = live.export_checkpoint_json().unwrap();
    let result = live.execute_at(1, difference());
    assert!(
        matches!(
            result,
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedGeometry { .. }
                    | BrepV2Error::UnsupportedDegeneracy { .. }
            ))
        ),
        "unproved doorway floor gap: {result:?}"
    );
    assert_eq!(live.export_checkpoint_json().unwrap(), before);
    assert_eq!(live.history_depths(), (1, 0));
    assert_eq!(live.revision(), 1);
    assert_eq!(live.body(&entity(WALL)).unwrap(), &left);
    assert_eq!(live.body(&entity(TOOL)).unwrap(), &right);

    // The tool only touches the underside of the stock. No material is cut,
    // so successful Difference must not consume the tool or append history.
    let left = stock();
    let right = prism(TOOL, [2., -1., -2.], [5., 3., 0.]);
    let mut live = start(&left, &right);
    let before = live.export_checkpoint_json().unwrap();
    assert_eq!(live.execute_at(1, difference()).unwrap().output, KernelOutputV2::Unchanged);
    assert_eq!(live.export_checkpoint_json().unwrap(), before);
    assert_eq!(live.history_depths(), (1, 0));
    assert_eq!(live.revision(), 1);
    assert_eq!(live.body(&entity(WALL)).unwrap(), &left);
    assert_eq!(live.body(&entity(TOOL)).unwrap(), &right);

    // Two exact coincident faces (x=0 and z=0) are now solved cleanly by the
    // general planar Boolean fallback, yielding exact volume 17.0 and atomic undo.
    let left = stock();
    let right = prism(TOOL, [0., -1., 0.], [5., 3., 3.]);
    let mut live = start(&left, &right);
    live.execute_at(1, difference()).unwrap();
    let result_body = live.body(&entity(WALL)).unwrap().clone();
    validate(&result_body, TOL).unwrap();
    let vol = measure(&result_body).unwrap().volume;
    assert!((vol - 17.0).abs() < 1e-6, "expected volume 17.0, got {vol}");
    live.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(live.body(&entity(WALL)).unwrap(), &left);
    assert_eq!(live.body(&entity(TOOL)).unwrap(), &right);
    assert_eq!(live.history_depths(), (1, 1));
}

#[path = "floor_doorway_orientation_tests.rs"]
mod orientation;

#[test]
fn real_door_height_2m_in_wall_375m_metric_rail() {
    let a = prism(WALL, [0., 0., 0.], [8., 1., 3.75]);
    let b = prism(TOOL, [2., -1., 0.], [5., 3., 2.]);
    let mut session = start(&a, &b);
    let before = session.export_checkpoint_json().unwrap();
    let edit = session.execute(difference()).unwrap();
    let KernelOutputV2::Edited { change } = edit.output else {
        panic!()
    };
    let body = session.body(&entity(WALL)).unwrap().clone();
    validate(&body, TOL).unwrap();
    assert_eq!(body.shells.len(), 1);
    assert_eq!(
        body.vertices.len() as isize - body.edges.len() as isize + body.faces.len() as isize,
        2
    );
    let m = measure(&body).unwrap();
    assert!((m.volume - 24.).abs() < TOL);
    assert!((m.centroid.x - 4.125).abs() < TOL);
    assert!((m.centroid.z - 2.09375).abs() < TOL);
    assert!(body.vertices.iter().any(|v| v.position.z == 2.));
    let mut areas = BTreeMap::<Support, f64>::new();
    for f in &body.faces {
        *areas.entry(support(&body, f)).or_default() += twice_area(&body, f) / 2.;
    }
    assert_eq!(
        areas,
        BTreeMap::from([
            (support_key(0, -1, 0.), 3.75),
            (support_key(0, 1, 8.), 3.75),
            (support_key(1, -1, 0.), 24.),
            (support_key(1, 1, 1.), 24.),
            (support_key(2, -1, 0.), 5.),
            (support_key(2, 1, 3.75), 8.),
            (support_key(0, 1, 2.), 2.),
            (support_key(0, -1, 5.), 2.),
            (support_key(2, -1, 2.), 3.)
        ])
    );
    for x in [1., 3.5, 7.] {
        for z in [0.25, 1.75, 2.25, 3.5, 4.] {
            assert_eq!(
                ray_has_material(&body, [x, 0.5, z]),
                z < 3.75 && !(x > 2. && x < 5. && z < 2.)
            );
        }
    }
    // Every new jamb/lintel traces to the genuine unextended source
    // cutter support, never the auxiliary floor extension.
    for (src, dst) in [
        (support_key(0, -1, 2.), support_key(0, 1, 2.)),
        (support_key(0, 1, 5.), support_key(0, -1, 5.)),
        (support_key(2, 1, 2.), support_key(2, -1, 2.)),
    ] {
        let source = reference(&b, TopologyId::Face(face_by_support(&b, src).id.clone()));
        let ids = recipients(&change.topology, &source);
        let faces = faces_for(&body, &ids);
        assert!(!faces.is_empty() && faces.iter().all(|f| support(&body, f) == dst));
    }
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.body(&entity(WALL)).unwrap(), &a);
    assert_eq!(session.body(&entity(TOOL)).unwrap(), &b);
    let checkpoint = session.export_checkpoint_json().unwrap();
    assert_ne!(checkpoint, before); // same bodies, durable redo history
    let mut cold =
        KernelSessionV2::import_checkpoint_json("metric-door-cold", &checkpoint).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&entity(WALL)).unwrap(), &body);
    assert!(cold.entity(&entity(TOOL)).is_none());
    for (schema, name) in [
        (KernelStepSchemaV2::Ap214, "metric-door-214.step"),
        (KernelStepSchemaV2::Ap242, "metric-door-242.step"),
    ] {
        let response = cold
            .execute(KernelCommandV2::ExportStep {
                entity: entity(WALL),
                schema,
            })
            .unwrap();
        let KernelOutputV2::Step { text } = response.output else {
            panic!()
        };
        assert!(!text.contains("FACETED_BREP("));
        assert_eq!(read_step(&text).unwrap(), body);
        if let Some(dir) = std::env::var_os("TOMO_METRIC_DOOR_WITNESS_DIR") {
            std::fs::write(std::path::Path::new(&dir).join(name), text).unwrap();
        }
    }
}

#[test]
fn metric_rail_general_cardinal_crossing_is_not_door_specific() {
    use super::ops::{boolean_op, BooleanOpV2};
    let a = prism("metric-stock", [-1.5, -2., 0.], [6., 3.5, 3.75]);
    let b = prism("metric-tool", [0.75, -3.25, 1.25], [3.75, 4.25, 3.]);
    let va = 7.5 * 5.5 * 3.75;
    let vb = 3. * 7.5 * 1.75;
    let vi = 3. * 5.5 * 1.75;
    for (op, want) in [
        (BooleanOpV2::Intersection, vi),
        (BooleanOpV2::Difference, va - vi),
        (BooleanOpV2::Union, va + vb - vi),
    ] {
        let result = boolean_op(&a, &b, op, TOL).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let result = &result.bodies[0];
        validate(result, TOL).unwrap();
        assert!((measure(result).unwrap().volume - want).abs() < TOL);
    }
}
