//! Raw topology ownership for a future two-rectangular-shell STEP profile.
//! This plan cannot admit geometry or change the public representation guard.
use super::*;

#[derive(Debug)]
pub(super) struct RawBoxShell {
    pub shell: u64,
    pub faces: Vec<u64>,
    pub bounds: BTreeSet<u64>,
    pub loops: BTreeSet<u64>,
    pub coedges: BTreeSet<u64>,
    pub edges: BTreeMap<u64, Vec<Orientation>>,
    pub vertices: BTreeSet<u64>,
}

#[derive(Debug)]
pub(super) struct SealedVoidPlan {
    pub solid: u64,
    pub wrapper: u64,
    pub outer: RawBoxShell,
    pub void_element: RawBoxShell,
}

fn box_shell(d: &Data, shell: u64) -> R<RawBoxShell> {
    let a = d.args(shell, "CLOSED_SHELL", 2)?;
    a[0].string()?;
    let faces = a[1].refs()?;
    check(
        faces.len() == 6 && faces.iter().copied().collect::<BTreeSet<_>>().len() == 6,
        "sealed box shell requires six distinct faces",
    )?;
    let mut plan = RawBoxShell {
        shell,
        faces,
        bounds: BTreeSet::new(),
        loops: BTreeSet::new(),
        coedges: BTreeSet::new(),
        edges: BTreeMap::new(),
        vertices: BTreeSet::new(),
    };
    for &face in &plan.faces {
        let f = d.args(face, "ADVANCED_FACE", 4)?;
        let fb = f[1].refs()?;
        let [id] = fb.as_slice() else {
            return Err(err("sealed box face requires one outer bound"));
        };
        check(plan.bounds.insert(*id), "sealed box face bound is reused")?;
        let bound = d.args(*id, "FACE_OUTER_BOUND", 3)?;
        check(
            bound[2].sense()? == Orientation::Forward,
            "sealed box face bound must be forward",
        )?;
        d.args(f[2].id()?, "PLANE", 2)?;
        f[3].sense()?;
        let lid = bound[1].id()?;
        check(plan.loops.insert(lid), "sealed box face loop is reused")?;
        let ring = d.args(lid, "EDGE_LOOP", 2)?[1].refs()?;
        check(
            ring.len() == 4,
            "sealed box face requires four directed uses",
        )?;
        let mut directed = Vec::with_capacity(4);
        for o in ring {
            check(plan.coedges.insert(o), "sealed box coedge is reused")?;
            let use_ = d.args(o, "ORIENTED_EDGE", 5)?;
            check(
                use_[1].atom()? == "*" && use_[2].atom()? == "*",
                "sealed box coedge requires derived endpoints",
            )?;
            let ei = use_[3].id()?;
            let sense = use_[4].sense()?;
            let curve = d.args(ei, "EDGE_CURVE", 5)?;
            d.args(curve[3].id()?, "LINE", 3)?;
            curve[4].sense()?;
            let (p, q) = (curve[1].id()?, curve[2].id()?);
            check(p != q, "sealed box edge has identical endpoint references")?;
            for v in [p, q] {
                d.args(v, "VERTEX_POINT", 2)?;
                plan.vertices.insert(v);
            }
            plan.edges.entry(ei).or_default().push(sense);
            directed.push(if sense == Orientation::Forward {
                (p, q)
            } else {
                (q, p)
            });
        }
        check(
            (0..4).all(|i| directed[i].1 == directed[(i + 1) % 4].0),
            "sealed box face loop is not closed by its owned vertex references",
        )?;
    }
    Ok(plan)
}

fn census(d: &Data, kind: &str) -> BTreeSet<u64> {
    d.0.iter()
        .filter_map(|(&id, row)| row.is(kind).then_some(id))
        .collect()
}

fn exact_census(d: &Data, kind: &str, a: BTreeSet<u64>, b: BTreeSet<u64>) -> R<()> {
    check(
        a.union(&b).copied().collect::<BTreeSet<_>>() == census(d, kind),
        "orphan or surplus sealed box topology",
    )
}

/// This only resolves the raw STEP topology graph. Callers must separately
/// verify the sole advanced shape representation, context and product link,
/// certify raw LINE support in source units, apply .F. exactly once, and
/// prove native box geometry, shell signs and strict interior containment.
pub(super) fn ownership_plan(d: &Data, solid: u64) -> R<SealedVoidPlan> {
    check(
        census(d, "BREP_WITH_VOIDS") == BTreeSet::from([solid])
            && census(d, "MANIFOLD_SOLID_BREP").is_empty()
            && census(d, "FACETED_BREP").is_empty()
            && census(d, "OPEN_SHELL").is_empty()
            && census(d, "SHELL_BASED_SURFACE_MODEL").is_empty(),
        "sealed box profile requires one unambiguous BREP_WITH_VOIDS solid",
    )?;
    let body = d.args(solid, "BREP_WITH_VOIDS", 3)?;
    body[0].string()?;
    let outer_id = body[1].id()?;
    let voids = body[2].refs()?;
    let [wrapper] = voids.as_slice() else {
        return Err(err("sealed box profile requires exactly one oriented void"));
    };
    let orient = d.args(*wrapper, "ORIENTED_CLOSED_SHELL", 4)?;
    orient[0].string()?;
    check(
        orient[1].atom()? == "*" && orient[3].sense()? == Orientation::Reversed,
        "sealed void wrapper requires a derived face set and .F. orientation",
    )?;
    let inner_id = orient[2].id()?;
    check(
        outer_id != inner_id,
        "outer and void shell references alias",
    )?;
    check(
        census(d, "CLOSED_SHELL") == BTreeSet::from([outer_id, inner_id])
            && census(d, "ORIENTED_CLOSED_SHELL") == BTreeSet::from([*wrapper]),
        "sealed box requires two actual closed shells and one void wrapper",
    )?;
    let outer = box_shell(d, outer_id)?;
    let void_element = box_shell(d, inner_id)?;
    let oa = outer.faces.iter().copied().collect::<BTreeSet<_>>();
    let va = void_element.faces.iter().copied().collect::<BTreeSet<_>>();
    check(oa.is_disjoint(&va), "face owned by both sealed box shells")?;
    check(
        outer.bounds.is_disjoint(&void_element.bounds)
            && outer.loops.is_disjoint(&void_element.loops)
            && outer.coedges.is_disjoint(&void_element.coedges),
        "bound, loop or coedge owned by both sealed box shells",
    )?;
    let oe = outer.edges.keys().copied().collect::<BTreeSet<_>>();
    let ve = void_element.edges.keys().copied().collect::<BTreeSet<_>>();
    check(oe.is_disjoint(&ve), "edge owned by both sealed box shells")?;
    check(
        outer.vertices.is_disjoint(&void_element.vertices),
        "vertex owned by both sealed box shells",
    )?;
    for shell in [&outer, &void_element] {
        check(
            shell.vertices.len() == 8
                && shell.edges.len() == 12
                && shell.coedges.len() == 24
                && shell
                    .edges
                    .values()
                    .all(|u| matches!(u.as_slice(), [a, b] if a != b)),
            "sealed box shell requires eight vertices and twelve opposite edge pairs",
        )?;
    }
    exact_census(d, "ADVANCED_FACE", oa, va)?;
    exact_census(
        d,
        "FACE_OUTER_BOUND",
        outer.bounds.clone(),
        void_element.bounds.clone(),
    )?;
    exact_census(
        d,
        "EDGE_LOOP",
        outer.loops.clone(),
        void_element.loops.clone(),
    )?;
    exact_census(
        d,
        "ORIENTED_EDGE",
        outer.coedges.clone(),
        void_element.coedges.clone(),
    )?;
    exact_census(d, "EDGE_CURVE", oe, ve)?;
    exact_census(
        d,
        "VERTEX_POINT",
        outer.vertices.clone(),
        void_element.vertices.clone(),
    )?;
    check(
        census(d, "FACE_BOUND").is_empty(),
        "sealed box profile has no inner face bounds",
    )?;
    Ok(SealedVoidPlan {
        solid,
        wrapper: *wrapper,
        outer,
        void_element,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_box_step_read_keeps_both_owned_shells_and_exact_material() {
        use crate::brep::v2::{measure::measure, migrate::decode_v2_json};
        let mut first = None;
        for raw in RAW {
            let body = read_step(raw).unwrap();
            let [outer, cavity] = body.shells.as_slice() else {
                panic!("expected two shells");
            };
            assert_eq!(
                (outer.kind, cavity.kind),
                (ShellKind::Outer, ShellKind::Void)
            );
            assert_eq!(outer.id.0, "outer closed shell");
            assert_eq!(cavity.id.0, "cavity closed shell");
            assert_eq!(
                (body.vertices.len(), body.edges.len(), body.faces.len()),
                (16, 24, 12)
            );
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let encoded = write_step(&body, schema).unwrap();
                assert!(encoded.contains("BREP_WITH_VOIDS("));
                assert_eq!(read_step(&encoded).unwrap(), body);
            }
            let mass = measure(&body).unwrap();
            assert!((mass.volume - 180.).abs() < 1e-10);
            assert!((mass.area - 240.).abs() < 1e-10);
            assert!(mass.centroid.distance(Vec3::new(62. / 15., 89. / 30., 2.)) < 1e-10);
            assert_eq!(
                decode_v2_json(&serde_json::to_string(&body).unwrap()).unwrap(),
                body
            );
            if let Some(other) = &first {
                assert_eq!(&body, other);
            } else {
                first = Some(body);
            }
        }
    }

    const RAW: [&str; 2] = [
        include_str!("fixtures/sealed-box-with-void-214-mm.stp"),
        include_str!("fixtures/sealed-box-with-void-242-mm.stp"),
    ];

    fn once(text: &str, before: &str, after: &str) -> String {
        assert_eq!(text.matches(before).count(), 1);
        text.replacen(before, after, 1)
    }

    #[test]
    fn sealed_box_raw_plan_resolves_shell_roles_and_refuses_owner_aliases() {
        for raw in RAW {
            let d = parse(raw).unwrap();
            let plan = ownership_plan(&d, 269).unwrap();
            assert_eq!(
                (
                    plan.solid,
                    plan.wrapper,
                    plan.outer.shell,
                    plan.void_element.shell
                ),
                (269, 268, 136, 267)
            );
            let alias = once(raw, "*,#267,.F.);", "*,#136,.F.);");
            let crossed = once(
                raw,
                "#267=CLOSED_SHELL('cavity closed shell',(#211,#222,#233,#244,#255,#266));",
                "#267=CLOSED_SHELL('cavity closed shell',(#211,#222,#233,#244,#255,#135));",
            );
            let crossed = once(
                &crossed,
                "#136=CLOSED_SHELL('outer closed shell',(#80,#91,#102,#113,#124,#135));",
                "#136=CLOSED_SHELL('outer closed shell',(#80,#91,#102,#113,#124,#266));",
            );
            for (bad, diagnostic) in [
                (alias, "outer and void shell references alias"),
                (crossed, "edge owned by both sealed box shells"),
            ] {
                let d = parse(&bad).unwrap();
                assert!(
                    matches!(ownership_plan(&d, 269), Err(BrepV2Error::UnsupportedInterchange(reason))
                        if reason == diagnostic)
                );
            }
            crate::brep::v2::validate::validate(&read_step(raw).unwrap(), 1e-9).unwrap();
        }
    }
}

// A signed coordinate axis proved from the raw direction ratios, not their
// normalized result (which can hide an underflowed transverse component).
fn source_axis(p: Vec3) -> Option<(usize, f64)> {
    let v = [p.x, p.y, p.z];
    let i = v.iter().position(|&a| a != 0.)?;
    if v.iter().enumerate().any(|(k, &a)| k != i && a != 0.) {
        return None;
    }
    Some((i, v[i].signum()))
}

fn source_xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn source_point(d: &Data, vertex: u64) -> R<[f64; 3]> {
    Ok(source_xyz(d.triple(
        d.args(vertex, "VERTEX_POINT", 2)?[1].id()?,
        "CARTESIAN_POINT",
    )?))
}

fn exact_binary64_sum(a: f64, b: f64, want: f64) -> bool {
    let s = a + b;
    let bv = s - a;
    s.is_finite() && s == want && (a - (s - bv)) + (b - bv) == 0.
}

fn shell_source_bounds(d: &Data, shell: &RawBoxShell, scale: f64) -> R<[[f64; 3]; 2]> {
    let points = shell
        .vertices
        .iter()
        .map(|&id| Ok((id, source_point(d, id)?)))
        .collect::<R<BTreeMap<_, _>>>()?;
    let mut range = [[0.; 3]; 2];
    for k in 0..3 {
        let mut scalar: Vec<_> = points.values().map(|p| p[k]).collect();
        scalar.sort_by(f64::total_cmp);
        scalar.dedup();
        let [low, high] = scalar.as_slice() else {
            return Err(err(
                "sealed box source vertices must occupy two levels per axis",
            ));
        };
        check(
            low < high
                && (low * scale).is_finite()
                && (high * scale).is_finite()
                && low * scale < high * scale,
            "sealed box source length was lost in metre conversion",
        )?;
        range[0][k] = *low;
        range[1][k] = *high;
    }
    let mut masks = BTreeSet::new();
    for p in points.values() {
        let mask = (0..3).fold(0, |n, k| n | (usize::from(p[k] == range[1][k]) << k));
        check(
            masks.insert(mask),
            "sealed box source repeats a physical corner",
        )?;
    }
    check(
        masks.len() == 8,
        "sealed box source does not enumerate all corners",
    )?;

    for &ei in shell.edges.keys() {
        let edge = d.args(ei, "EDGE_CURVE", 5)?;
        let [p, q] = [points[&edge[1].id()?], points[&edge[2].id()?]];
        let line = d.args(edge[3].id()?, "LINE", 3)?;
        let anchor = source_xyz(d.triple(line[1].id()?, "CARTESIAN_POINT")?);
        let vector = d.args(line[2].id()?, "VECTOR", 3)?;
        let (axis, sign) = source_axis(d.triple(vector[1].id()?, "DIRECTION")?)
            .ok_or_else(|| err("sealed box rail direction is not a raw cardinal axis"))?;
        let curve_sign = if edge[4].sense()? == Orientation::Forward {
            sign
        } else {
            -sign
        };
        check(
            vector[2].real()? > 0.
                && q[axis] != p[axis]
                && (q[axis] - p[axis]).signum() == curve_sign
                && (0..3).all(|i| i == axis || (p[i] == q[i] && p[i] == anchor[i])),
            "sealed box edge endpoints are not on the exact authored cardinal LINE",
        )?;
    }

    let mut sides = BTreeSet::new();
    for &fi in &shell.faces {
        let face = d.args(fi, "ADVANCED_FACE", 4)?;
        let bound = d.args(face[1].refs()?[0], "FACE_OUTER_BOUND", 3)?;
        let raw_ring = d.args(bound[1].id()?, "EDGE_LOOP", 2)?[1].refs()?;
        let mut vertices = BTreeSet::new();
        for oi in raw_ring {
            let use_ = d.args(oi, "ORIENTED_EDGE", 5)?;
            let e = d.args(use_[3].id()?, "EDGE_CURVE", 5)?;
            vertices.insert(e[1].id()?);
            vertices.insert(e[2].id()?);
        }
        let plane = d.args(face[2].id()?, "PLANE", 2)?;
        let aid = plane[1].id()?;
        let axis = d.args(aid, "AXIS2_PLACEMENT_3D", 4)?;
        let raw_origin = source_xyz(d.triple(axis[1].id()?, "CARTESIAN_POINT")?);
        let (k, normal_sign) = source_axis(d.triple(axis[2].id()?, "DIRECTION")?)
            .ok_or_else(|| err("sealed box face normal is not a raw cardinal axis"))?;
        let (u, _) = source_axis(d.triple(axis[3].id()?, "DIRECTION")?)
            .ok_or_else(|| err("sealed box face chart is not a raw cardinal axis"))?;
        let high = raw_origin[k] == range[1][k];
        let outward_sign = if high { 1. } else { -1. };
        let effective_normal = if face[3].sense()? == Orientation::Forward {
            normal_sign
        } else {
            -normal_sign
        };
        check(
            k != u
                && (high || raw_origin[k] == range[0][k])
                && vertices.len() == 4
                && vertices.iter().all(|v| points[v][k] == raw_origin[k])
                && sides.insert((k, high)),
            "sealed box source loop is not an exact rectangular face on its authored PLANE",
        )?;
        check(
            effective_normal == outward_sign,
            "sealed box underlying CLOSED_SHELL must be outward before void orientation",
        )?;

        // The generic planar chart is obtained by projection in metres.
        // Require its lift to be exact, rejecting a distant tangent chart
        // origin that would erase a transverse low bit during projection.
        let frame = d.frame(aid, scale)?;
        let x = source_xyz(frame.x_axis);
        let y = source_xyz(frame.y_axis);
        let origin = source_xyz(frame.origin);
        for v in vertices {
            let [a, b, c] = points[&v];
            let p = Vec3::new(a * scale, b * scale, c * scale);
            let offset = p - frame.origin;
            let uv = [offset.dot(frame.x_axis), offset.dot(frame.y_axis)];
            let target = source_xyz(p);
            check(
                (0..3).all(|i| {
                    let step = if x[i] != 0. {
                        x[i] * uv[0]
                    } else {
                        y[i] * uv[1]
                    };
                    exact_binary64_sum(origin[i], step, target[i])
                }),
                "sealed box chart cannot reproduce its exact vertex after metre conversion",
            )?;
        }
    }
    check(
        sides.len() == 6,
        "sealed box source does not own all six faces",
    )?;
    Ok(range)
}

/// Source coordinates, converted chart and strict box containment all have
/// independent evidence before interpreting the single .F. wrapper.
pub(super) fn certify_source_boxes(d: &Data, plan: &SealedVoidPlan, scale: f64) -> R<()> {
    let outer = shell_source_bounds(d, &plan.outer, scale)?;
    let inner = shell_source_bounds(d, &plan.void_element, scale)?;
    // The exact affine source requires strict separation. Reserve the same
    // 5*t margin as native convex enclosure in both charts, directed inward.
    let margin = (5.0e-9_f64).next_up();
    let gap = |hi: f64, lo: f64| {
        ((hi - lo).next_down() * scale).next_down() > margin
            && (hi * scale - lo * scale).next_down() > margin
    };
    check(
        (0..3).all(|i| gap(inner[0][i], outer[0][i]) && gap(outer[1][i], inner[1][i])),
        "sealed cavity is not strictly contained in the authored outer box",
    )
}
