//! Symmetric edit of a certified rectangular wall using its two live supports.
use super::*;

const OP: &str = "wall_thickness";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WallThicknessAxisV1 {
    X,
    Y,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct WallThicknessEditV1 {
    pub body: BodyId,
    pub negative_face: FaceId,
    pub positive_face: FaceId,
    pub axis: WallThicknessAxisV1,
    pub center_local_mm: i64,
    pub from_mm: i64,
    pub to_mm: i64,
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn limits(c: i64, t: i64) -> R<[f64; 2]> {
    if c.unsigned_abs() > 100_000_000 || !(2..=10_000).contains(&t) || t % 2 != 0 {
        return Err(parameter(
            "wall mm",
            "bounded integral centre and positive even mm thickness required",
        ));
    }
    Ok([(c - t / 2) as f64 / 1000., (c + t / 2) as f64 / 1000.])
}

struct BoxProof {
    extents: [[f64; 3]; 2],
    sides: [[FaceId; 2]; 3],
}
fn prove_box(b: &BrepBodyV2, g: &Graph) -> R<BoxProof> {
    g.require_planar_closed(b, OP)?;
    if (
        b.vertices.len(),
        b.edges.len(),
        b.faces.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (8, 12, 6, 6, 24)
    {
        return Err(unsupported(
            OP,
            "expected a closed unperforated rectangular wall",
        ));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for vertex in &b.vertices {
        for (i, n) in xyz(vertex.position).into_iter().enumerate() {
            lo[i] = lo[i].min(n);
            hi[i] = hi[i].max(n);
        }
    }
    if (0..3).any(|i| !lo[i].is_finite() || !hi[i].is_finite() || hi[i] <= lo[i]) {
        return Err(unsupported(OP, "degenerate bound"));
    }
    let corner = |id: &VertexId| -> R<usize> {
        let p = xyz(b.vertices[g.vertices[id]].position);
        let mut mask = 0;
        for i in 0..3 {
            if p[i] == hi[i] {
                mask |= 1 << i;
            } else if p[i] != lo[i] {
                return Err(unsupported(OP, "vertex not on cardinal box corner"));
            }
        }
        Ok(mask)
    };
    let mut all_corners = BTreeSet::new();
    for v in &b.vertices {
        all_corners.insert(corner(&v.id)?);
    }
    if all_corners.len() != 8 {
        return Err(unsupported(OP, "duplicate corners"));
    }
    for e in &b.edges {
        if (corner(&e.start)? ^ corner(&e.end)?).count_ones() != 1 {
            return Err(unsupported(OP, "noncardinal edge"));
        }
    }
    let mut sides: [[Option<FaceId>; 2]; 3] = Default::default();
    for f in &b.faces {
        let n = xyz(normal(f, OP)?);
        let p = xyz(frame(f, OP)?.origin);
        let a = (0..3)
            .find(|&i| n[i].abs() == 1. && (0..3).all(|j| j == i || n[j] == 0.))
            .ok_or_else(|| unsupported(OP, "noncardinal support"))?;
        let s = usize::from(n[a] > 0.);
        let at = if s == 0 { lo[a] } else { hi[a] };
        let lid = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| unsupported(OP, "missing support loop"))?;
        let l = &b.loops[g.loops[lid]];
        if !f.inner_loops.is_empty()
            || l.coedges.len() != 4
            || p[a] != at
            || sides[a][s].replace(f.id.clone()).is_some()
        {
            return Err(unsupported(
                OP,
                "expected six unique exterior whole supports",
            ));
        }
        let mut corners = BTreeSet::new();
        for c in &l.coedges {
            let e = &b.edges[g.edges[&b.coedges[g.coedges[c]].edge]];
            for id in [&e.start, &e.end] {
                let v = corner(id)?;
                if ((v >> a) & 1) != s {
                    return Err(unsupported(OP, "off-support face vertex"));
                }
                corners.insert(v);
            }
        }
        if corners.len() != 4 {
            return Err(unsupported(OP, "incomplete support rectangle"));
        }
    }
    let [[Some(a), Some(b)], [Some(c), Some(d)], [Some(e), Some(f)]] = sides else {
        return Err(unsupported(OP, "missing exterior support"));
    };
    Ok(BoxProof {
        extents: [lo, hi],
        sides: [[a, b], [c, d], [e, f]],
    })
}

pub(in crate::brep::v2) fn resize_wall(
    b: &BrepBodyV2,
    q: &WallThicknessEditV1,
    tol: f64,
) -> R<EditedBody> {
    let axis = match q.axis {
        WallThicknessAxisV1::X => 0,
        WallThicknessAxisV1::Y => 1,
    };
    let old = limits(q.center_local_mm, q.from_mm)?;
    let target = limits(q.center_local_mm, q.to_mm)?;
    let g = Graph::build(b, tol)?;
    let before = prove_box(b, &g)?;
    if q.body != b.id
        || [before.extents[0][axis], before.extents[1][axis]] != old
        || [&q.negative_face, &q.positive_face] != [&before.sides[axis][0], &before.sides[axis][1]]
        || q.from_mm == q.to_mm
    {
        return Err(unsupported(
            OP,
            "wrong support, stale centre/thickness, or unchanged",
        ));
    }
    let mut shifts = BTreeMap::new();
    for s in 0..2 {
        let id = &before.sides[axis][s];
        let f = frame(&b.faces[g.faces[id]], OP)?;
        shifts.insert(id.clone(), (target[s] - old[s]) * xyz(f.normal)[axis]);
    }
    let r = displaced_supports(b, &g, &shifts, &BTreeSet::new(), Vec3::zero(), tol, OP)?;
    let g_after = Graph::build(&r.body, tol)?;
    let after = prove_box(&r.body, &g_after)?;
    let mut expected = before.extents;
    expected[0][axis] = target[0];
    expected[1][axis] = target[1];
    if after.extents != expected || after.sides != before.sides || r.body.placement != b.placement {
        return Err(unstable(OP, "post-edit support or placement mismatch"));
    }
    Ok(r)
}
