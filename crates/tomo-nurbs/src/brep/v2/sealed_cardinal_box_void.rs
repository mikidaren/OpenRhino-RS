//! Exact native certificate for one strictly enclosed cardinal box cavity.
use super::*;

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Debug, Clone, Copy)]
pub(in crate::brep::v2) struct SealedCardinalBoxVoidProof {
    roles: (usize, usize),
}

impl SealedCardinalBoxVoidProof {
    pub(in crate::brep::v2) fn roles(self) -> (usize, usize) {
        self.roles
    }
}

fn box_roles(b: &BrepBodyV2) -> Option<(usize, usize)> {
    let roles = match b.shells.as_slice() {
        [a, b] if a.kind == ShellKind::Outer && b.kind == ShellKind::Void => (0, 1),
        [a, b] if a.kind == ShellKind::Void && b.kind == ShellKind::Outer => (1, 0),
        _ => return None,
    };
    (b.shells.iter().all(|s| s.faces.len() == 6)
        && (
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len(),
        ) == (12, 12, 48, 24, 16))
        .then_some(roles)
}

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    box_roles(b).is_some()
}

fn coords(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn signed_axis(p: Vec3) -> Option<(usize, f64)> {
    let p = coords(p);
    let i = p.into_iter().position(|x| x != 0.)?;
    (p[i].abs() == 1. && (0..3).all(|j| j == i || p[j] == 0.)).then_some((i, p[i]))
}

fn exact_sum(origin: f64, offset: f64, expected: f64) -> bool {
    let s = origin + offset;
    let b = s - origin;
    s.is_finite() && s == expected && (origin - (s - b)) + (offset - b) == 0.
}

#[derive(Clone, Copy)]
struct Extents {
    min: [f64; 3],
    max: [f64; 3],
}

impl Extents {
    fn corner(self, p: Vec3) -> Option<u8> {
        let mut bits = 0;
        for (i, x) in coords(p).into_iter().enumerate() {
            if x == self.max[i] {
                bits |= 1 << i;
            } else if x != self.min[i] {
                return None;
            }
        }
        Some(bits)
    }
}

struct BoxFace {
    axis: usize,
    plane_at: f64,
    normal_positive: bool,
    u: (usize, f64),
    v: (usize, f64),
    sense: Orientation,
    corners: [Vec3; 4],
}

fn prove_box(b: &BrepBodyV2, a: &Links, shell: usize, t: f64) -> Option<Extents> {
    let mut bounds = Extents {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };
    let (mut vertices, mut edges) = (BTreeSet::new(), BTreeSet::new());
    let mut faces = Vec::with_capacity(6);
    for &fi in &a.shell_faces[shell] {
        let f = &b.faces[fi];
        let Surface3D::Plane { frame } = f.surface else {
            return None;
        };
        let [ri] = a.face_rings[fi].as_slice() else {
            return None;
        };
        let ring = &a.rings[*ri];
        let [_, _, _, _] = ring.as_slice() else {
            return None;
        };
        let (axis, n) = signed_axis(frame.normal)?;
        let (u, us) = signed_axis(frame.x_axis)?;
        let (v, vs) = signed_axis(frame.y_axis)?;
        if axis == u || axis == v || u == v || frame.normal != frame.x_axis.cross(frame.y_axis) {
            return None;
        }
        let origin = coords(frame.origin);
        if origin.into_iter().any(|x| !x.is_finite()) {
            return None;
        }
        let mut corners = [Vec3::zero(); 4];
        let mut uv_min = [f64::INFINITY; 2];
        let mut uv_max = [f64::NEG_INFINITY; 2];
        for (i, &ci) in ring.iter().enumerate() {
            let c = &b.coedges[ci];
            let ei = a.edge_of[ci];
            let e = &b.edges[ei];
            let (start, end) = a.ends[ei];
            let PCurve2D::Line {
                start: uv0,
                end: uv1,
                domain,
            } = c.pcurve
            else {
                return None;
            };
            if domain != UNIT
                || e.domain != UNIT
                || e.curve
                    != (Curve3D::Line {
                        start: b.vertices[start].position,
                        end: b.vertices[end].position,
                    })
            {
                return None;
            }
            let (s, z) = a.directed(b, ci);
            corners[i] = b.vertices[s].position;
            for (vertex, uv) in [(s, uv0), (z, uv1)] {
                let p = coords(b.vertices[vertex].position);
                if p[axis] != origin[axis]
                    || !exact_sum(origin[u], us * uv[0], p[u])
                    || !exact_sum(origin[v], vs * uv[1], p[v])
                {
                    return None;
                }
                for i in 0..3 {
                    bounds.min[i] = bounds.min[i].min(p[i]);
                    bounds.max[i] = bounds.max[i].max(p[i]);
                }
                for i in 0..2 {
                    uv_min[i] = uv_min[i].min(uv[i]);
                    uv_max[i] = uv_max[i].max(uv[i]);
                }
                vertices.insert(vertex);
            }
            edges.insert(ei);
        }
        if [f.domain.u.min, f.domain.v.min] != uv_min || [f.domain.u.max, f.domain.v.max] != uv_max
        {
            return None;
        }
        faces.push(BoxFace {
            axis,
            plane_at: origin[axis],
            normal_positive: (n > 0.) == (f.orientation == Orientation::Forward),
            u: (u, us),
            v: (v, vs),
            sense: f.orientation,
            corners,
        });
    }
    if vertices.len() != 8
        || edges.len() != 12
        || (0..3).any(|i| {
            let span = bounds.max[i] - bounds.min[i];
            !span.is_finite() || span.next_down() <= t
        })
    {
        return None;
    }
    let mut sides = 0u8;
    let mut all_corners = 0u8;
    for f in faces {
        let high = f.plane_at == bounds.max[f.axis];
        if !high && f.plane_at != bounds.min[f.axis] {
            return None;
        }
        let normal_positive = high == (b.shells[shell].kind == ShellKind::Outer);
        let side = 1u8 << (f.axis * 2 + usize::from(high));
        if f.normal_positive != normal_positive || sides & side != 0 {
            return None;
        }
        sides |= side;
        let [a, b, c, d] = f.corners;
        let bits = [
            bounds.corner(a)?,
            bounds.corner(b)?,
            bounds.corner(c)?,
            bounds.corner(d)?,
        ];
        let mut seen = 0u8;
        for (i, &a) in bits.iter().enumerate() {
            if (a ^ bits[(i + 1) % 4]).count_ones() != 1 || seen & (1 << a) != 0 {
                return None;
            }
            seen |= 1 << a;
        }
        all_corners |= seen;

        // Winding on the exact ordinal corners, not floating UV shoelace
        // arithmetic with a possibly remote planar parameter origin.
        let uv_bit = |c: u8, (axis, sign): (usize, f64)| {
            if (c & (1 << axis) != 0) == (sign > 0.) {
                1_i32
            } else {
                0_i32
            }
        };
        let [[u0, v0], [u1, v1], [u2, v2], _] =
            bits.map(|corner| [uv_bit(corner, f.u), uv_bit(corner, f.v)]);
        let cross = (u1 - u0) * (v2 - v1) - (v1 - v0) * (u2 - u1);
        if cross == 0 || (cross > 0) != (f.sense == Orientation::Forward) {
            return None;
        }
    }
    (sides == 0b11_1111 && all_corners == u8::MAX).then_some(bounds)
}

pub(super) fn outer_box_bounds(b: &BrepBodyV2, t: f64) -> Option<[[f64; 3]; 2]> {
    if !matches!(b.schema, BrepSchemaV2::V2)
        || !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer && s.faces.len() == 6)
        || (b.faces.len(), b.loops.len(), b.coedges.len(), b.edges.len(), b.vertices.len())
            != (6, 6, 24, 12, 8)
    {
        return None;
    }
    let links = Links::build(b).ok()?;
    topo_invariants(b, &links).ok()?;
    let bounds = prove_box(b, &links, 0, t)?;
    Some([bounds.min, bounds.max])
}

pub(super) fn certify(b: &BrepBodyV2, a: &Links, t: f64) -> Check<SealedCardinalBoxVoidProof> {
    let fail = || BrepV2Error::UnsupportedGeometry {
        operation: "sealed_cardinal_box_void",
        reason: "expected exact outer and inward cavity rectangular boxes".into(),
    };
    let roles = box_roles(b).ok_or_else(fail)?;
    let outer = prove_box(b, a, roles.0, t).ok_or_else(fail)?;
    let cavity = prove_box(b, a, roles.1, t).ok_or_else(fail)?;
    let margin = (5. * t).next_up();
    if !(0..3).all(|i| {
        (cavity.min[i] - outer.min[i]).next_down() > margin
            && (outer.max[i] - cavity.max[i]).next_down() > margin
    }) {
        return Err(geom(
            TopologyId::Shell(b.shells[roles.1].id.clone()),
            "rectangular box cavity must have strict interior clearance",
        ));
    }
    Ok(SealedCardinalBoxVoidProof { roles })
}
