//! Certified union of two actual line/arc prism layers across one shared
//! shoulder. Verification inserts only a temporary opposing cap in each
//! half; neither the native body nor its boundary geometry is rebuilt.
use super::*;

pub(in crate::brep::v2) struct CollarProof {
    pub stock: BrepBodyV2,
    pub collar: BrepBodyV2,
    pub shared_area: f64,
}

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.schema, BrepSchemaV2::V2)
        && matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        && b.faces.len() >= 6
        && b.faces.len() % 2 == 0
        && b.faces.iter().all(|f| {
            f.inner_loops.is_empty()
                && f.outer_loop.is_some()
                && matches!(
                    f.surface,
                    Surface3D::Plane { .. }
                        | Surface3D::ExtrudedSurface {
                            profile: Curve3D::Arc { .. },
                            ..
                        }
                )
        })
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .count()
            >= 2
}

struct Layer {
    cap: usize,
    uses: Vec<usize>,
    middle: Vec<usize>,
    walls: BTreeSet<usize>,
}

fn opposite(a: &Links, c: usize) -> Option<usize> {
    let [i, j] = a.uses[a.edge_of[c]].as_slice() else {
        return None;
    };
    Some(if *i == c { *j } else { *i })
}

impl Layer {
    fn walk(b: &BrepBodyV2, a: &Links, owner: &[usize], cap: usize) -> Option<Self> {
        let [ring] = a.face_rings[cap].as_slice() else {
            return None;
        };
        let uses = a.rings[*ring].clone();
        let mut middle = vec![];
        let mut walls = BTreeSet::new();
        for &c in &uses {
            let near = opposite(a, c)?;
            let side = owner[near];
            if side == cap || !walls.insert(side) {
                return None;
            }
            let [r] = a.face_rings[side].as_slice() else {
                return None;
            };
            let ports = &a.rings[*r];
            if ports.len() != 4 {
                return None;
            }
            let i = ports.iter().position(|&u| u == near)?;
            let mid = ports[(i + 2) % 4];
            let (start, end) = a.directed(b, c);
            let (x, y) = a.directed(b, mid);
            let (left, right) = (a.edge_of[ports[(i + 1) % 4]], a.edge_of[ports[(i + 3) % 4]]);
            if ![left, right]
                .into_iter()
                .all(|e| matches!(b.edges[e].curve, Curve3D::Line { .. }))
                || !joins(a.ends[left], start, x)
                || !joins(a.ends[right], end, y)
            {
                return None;
            }
            middle.push(mid);
        }
        Some(Self {
            cap,
            uses,
            middle,
            walls,
        })
    }

    fn top_normal_translation(&self, b: &BrepBodyV2, a: &Links, n: Vec3, t: f64) -> Option<Vec3> {
        let diffs = self.uses.iter().zip(&self.middle).flat_map(|(&top, &mid)| {
            let (x, y) = a.directed(b, top);
            let (u, v) = a.directed(b, mid);
            [(x, u), (y, v)].map(|(s, z)| b.vertices[s].position - b.vertices[z].position)
        });
        let d = n * diffs.clone().next()?.dot(n);
        (d.dot(n) > t && diffs.into_iter().all(|v| fits(v, d, t))).then_some(d)
    }
}

fn joins((s, z): (usize, usize), a: usize, b: usize) -> bool {
    (s == a && z == b) || (s == b && z == a)
}

fn reversed(uv: &PCurve2D) -> Option<PCurve2D> {
    Some(match *uv {
        PCurve2D::Line { start, end, domain } => PCurve2D::Line {
            start: end,
            end: start,
            domain,
        },
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed: !reversed,
        },
        _ => return None,
    })
}

fn direction(o: Orientation) -> f64 {
    if o == Orientation::Forward {
        1.
    } else {
        -1.
    }
}

/// Reuse the actual omitted half's reciprocal coedges as temporary interface
/// uses. Only their 2D chart changes; the shared 3D records remain identical.
fn half(
    b: &BrepBodyV2,
    a: &Links,
    layer: &Layer,
    normal_layer: &Layer,
    other_cap: usize,
    mid_frame: Plane,
    flip: bool,
) -> Option<(BrepBodyV2, usize)> {
    let cap = &b.faces[normal_layer.cap];
    let virtual_cap = &b.faces[other_cap];
    let mut out = b.clone();
    let kept = layer
        .walls
        .iter()
        .copied()
        .chain([layer.cap])
        .collect::<BTreeSet<_>>();
    let ring_indices = kept
        .iter()
        .flat_map(|&i| a.face_rings[i].iter().copied())
        .collect::<BTreeSet<_>>();
    let mut uses = ring_indices
        .iter()
        .flat_map(|&i| a.rings[i].iter().copied())
        .collect::<BTreeSet<_>>();
    let mut temporary_uses = vec![];
    for (&exterior, &normal_side) in normal_layer.uses.iter().zip(&normal_layer.middle) {
        let i = if flip {
            opposite(a, normal_side)?
        } else {
            normal_side
        };
        let c = &mut out.coedges[i];
        c.pcurve = if flip {
            reversed(&b.coedges[exterior].pcurve)?
        } else {
            b.coedges[exterior].pcurve.clone()
        };
        if !uses.insert(i) {
            return None;
        }
        temporary_uses.push(c.id.clone());
    }
    if flip {
        temporary_uses.reverse();
    }
    let lid = virtual_cap.outer_loop.as_ref()?;
    let mut f = virtual_cap.clone();
    f.surface = Surface3D::Plane { frame: mid_frame };
    f.domain = cap.domain;
    f.orientation = if flip {
        if cap.orientation == Orientation::Forward {
            Orientation::Reversed
        } else {
            Orientation::Forward
        }
    } else {
        cap.orientation
    };
    out.shells[0].faces = kept
        .iter()
        .map(|&i| b.faces[i].id.clone())
        .chain([f.id.clone()])
        .collect();
    out.faces = kept
        .iter()
        .map(|&i| b.faces[i].clone())
        .chain([f])
        .collect();
    out.loops = ring_indices
        .iter()
        .map(|&i| b.loops[i].clone())
        .chain([Loop {
            id: lid.clone(),
            coedges: temporary_uses,
        }])
        .collect();
    let edges = uses.iter().map(|&i| a.edge_of[i]).collect::<BTreeSet<_>>();
    let vertices = edges
        .iter()
        .flat_map(|&i| {
            let (x, y) = a.ends[i];
            [x, y]
        })
        .collect::<BTreeSet<_>>();
    out.coedges = uses.iter().map(|&i| out.coedges[i].clone()).collect();
    out.edges = edges.iter().map(|&i| b.edges[i].clone()).collect();
    out.vertices = vertices.iter().map(|&i| b.vertices[i].clone()).collect();
    let idx = out.faces.len() - 1;
    Some((out, idx))
}

fn finish_half(b: &BrepBodyV2, t: f64) -> Check<Links> {
    let a = Links::build(b)?;
    topo_invariants(b, &a)?;
    check_edges(b, &a, t)?;
    // Deliberately call the single-layer proof, not recursive collar admission.
    mixed_prism(b, &a, t)?;
    Ok(a)
}

pub(super) fn with_links(b: &BrepBodyV2, a: &Links, t: f64) -> Option<CollarProof> {
    if !candidate(b) {
        return None;
    }
    let mut owner = vec![0; b.coedges.len()];
    for (i, rs) in a.face_rings.iter().enumerate() {
        for &r in rs {
            for &c in &a.rings[r] {
                owner[c] = i;
            }
        }
    }
    let caps: Vec<_> = b
        .faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let Surface3D::Plane { .. } = f.surface else {
                return None;
            };
            a.face_rings[i]
                .iter()
                .flat_map(|&r| a.rings[r].iter().copied())
                .any(|c| matches!(b.coedges[c].pcurve, PCurve2D::Arc { .. }))
                .then_some(i)
        })
        .collect();
    let [x, y] = caps.as_slice() else { return None };
    let first = Layer::walk(b, a, &owner, *x)?;
    let second = Layer::walk(b, a, &owner, *y)?;
    if !first.walls.is_disjoint(&second.walls)
        || first.walls.contains(y)
        || second.walls.contains(x)
        || first.walls.len() + second.walls.len() + 2 != b.faces.len()
        || first.middle.len() != second.middle.len()
    {
        return None;
    }
    let interface: BTreeSet<_> = first.middle.iter().map(|&i| a.edge_of[i]).collect();
    if interface.len() != first.middle.len()
        || interface != second.middle.iter().map(|&i| a.edge_of[i]).collect()
    {
        return None;
    }
    for (normal, other) in [(&first, &second), (&second, &first)] {
        let cap = &b.faces[normal.cap];
        let far = &b.faces[other.cap];
        let (Surface3D::Plane { frame }, Surface3D::Plane { frame: far_frame }) =
            (&cap.surface, &far.surface)
        else {
            continue;
        };
        let n = frame.normal * direction(cap.orientation);
        let Some(d) = normal.top_normal_translation(b, a, n, t) else {
            continue;
        };
        let mid = Plane {
            origin: frame.origin - d,
            ..*frame
        };
        let stock_h = (mid.origin - far_frame.origin).dot(n);
        if !stock_h.is_finite() || stock_h <= t {
            continue;
        }
        let (stock, mid_stock) = half(b, a, other, normal, normal.cap, mid, false)?;
        let (collar, _) = half(b, a, normal, normal, other.cap, mid, true)?;
        let (Ok(sa), Ok(_)) = (finish_half(&stock, t), finish_half(&collar, t)) else {
            continue;
        };
        let area = cap_area(&stock, &sa, mid_stock, t).ok()?.abs();
        // The two copies share every actual interface edge and the exact
        // same finite planar trim region with opposite chart orientation.
        // The two certified translated sections occupy opposite open slabs.
        return Some(CollarProof {
            stock,
            collar,
            shared_area: area,
        });
    }
    None
}

pub(in crate::brep::v2) fn certificate(b: &BrepBodyV2, t: f64) -> Option<CollarProof> {
    if !candidate(b) {
        return None;
    }
    let a = Links::build(b).ok()?;
    topo_invariants(b, &a).ok()?;
    check_edges(b, &a, t).ok()?;
    with_links(b, &a, t)
}
