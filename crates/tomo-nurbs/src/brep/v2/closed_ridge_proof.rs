//! First closed curved-ridge certificate: two unit-weight quadratic graph
//! panels, a flat rectangular bottom, and four vertical planar walls.
//! Integrate as a private child of validate.rs, AFTER Links/topo_invariants.
//! No broadening of the open ruled strip or general NURBS validation.
use super::*;

const OP: &str = "closed_ridge";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const U: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const V: [f64; 4] = [0., 0., 1., 1.];
const C_UV: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];

// Physical, not persistent-ID slots: b0..b3, t0..t3, ridge west/east.
const EDGES: [(usize, usize); 15] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
    (4, 5),
    (5, 9),
    (9, 6),
    (6, 7),
    (7, 8),
    (8, 4),
    (8, 9),
];
const SOUTH: [usize; 4] = [4, 5, 9, 8];
const NORTH: [usize; 4] = [8, 9, 6, 7];
const PLANE_RINGS: [&[usize]; 5] = [
    &[0, 3, 2, 1],
    &[0, 1, 5, 4],
    &[1, 2, 6, 9, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 8, 7],
];

#[derive(Debug, Clone, Copy)]
pub(in crate::brep::v2) struct ClosedRidgeProof {
    pub south_face: usize,
    pub north_face: usize,
    pub ridge_edge: usize,
    pub floor_face: usize,
    /// South, east, north, west, indexed into `body.faces`.
    pub walls: [usize; 4],
    /// South, east-south, east-north, north, west-north, west-south edges.
    pub eaves: [usize; 6],
    pub width: f64,
    pub split_y: f64,
    pub length: f64,
    pub eave_z: f64,
    pub ridge_middle_control_z: f64,
}

fn refuse(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn need(ok: bool, reason: &str) -> Check<()> {
    if ok {
        Ok(())
    } else {
        Err(refuse(reason))
    }
}
fn support(f: &Face) -> Option<&crate::NurbsSurface> {
    let Surface3D::NurbsSurface { surface } = &f.surface else {
        return None;
    };
    (surface.degree_u == 2 && surface.num_u == 3 && surface.degree_v == 1 && surface.num_v == 2)
        .then_some(surface)
}

/// Count/type dispatch only, never a proof. No old supported 1-patch roof or
/// 2-face open ruled strip falls through this closed shape selector.
pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        && b.faces.len() == 7
        && b.faces.iter().filter(|f| support(f).is_some()).count() == 2
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            == 5
}

fn ring<'a>(a: &'a Links, fi: usize) -> Option<&'a [usize]> {
    let [li] = a.face_rings.get(fi)?.as_slice() else {
        return None;
    };
    Some(a.rings.get(*li)?.as_slice())
}

/// Match the real directed ring with arbitrary cyclic start. A reversed or
/// transposed loop cannot be accepted as a reordered record.
fn ring_offset(b: &BrepBodyV2, a: &Links, ring: &[usize], wanted: &[usize]) -> Option<usize> {
    if ring.len() != wanted.len() {
        return None;
    }
    let n = wanted.len();
    (0..n).find(|&s| {
        ring.iter()
            .enumerate()
            .all(|(i, &c)| a.directed(b, c) == (wanted[(s + i) % n], wanted[(s + i + 1) % n]))
    })
}

#[derive(Clone, Copy)]
enum CenterWeights {
    Unit,
    ExactThreeHalves,
}

impl CenterWeights {
    fn expected(self, _ridge_middle: bool) -> f64 {
        match self {
            Self::Unit => 1.,
            Self::ExactThreeHalves if _ridge_middle => 1.5,
            Self::ExactThreeHalves => 1.,
        }
    }
}

/// Given freshly built and structurally validated Links, certify geometry
/// from the actual records. Nothing is sewn, projected or repaired.
/// Unit-weight consumers retain the original proof path.
pub(super) fn certify(b: &BrepBodyV2, a: &Links, t: f64) -> Check<ClosedRidgeProof> {
    certify_with_center_weights(b, a, t, CenterWeights::Unit)
}

fn certify_with_center_weights(
    b: &BrepBodyV2,
    a: &Links,
    t: f64,
    weights: CenterWeights,
) -> Check<ClosedRidgeProof> {
    need(
        t.is_finite() && t > 0.,
        "requires a positive finite tolerance",
    )?;
    need(
        candidate(b),
        "requires one closed shell with exactly two graph panels and five planes",
    )?;
    need(
        (
            b.vertices.len(),
            b.edges.len(),
            b.loops.len(),
            b.coedges.len(),
        ) == (10, 15, 7, 30),
        "unexpected closed ridge incidence counts",
    )?;

    let mut roofs = b
        .faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| support(f).map(|s| (i, s)))
        .collect::<Vec<_>>();
    for &(fi, s) in &roofs {
        need(
            s.control_points.len() == 6 && s.knots_u == U && s.knots_v == V,
            "requires two complete normalized clamped quadratic panels",
        )?;
        let f = &b.faces[fi];
        need(
            f.orientation == Orientation::Forward && f.domain.u == UNIT && f.domain.v == UNIT,
            "requires full outward natural panel domains",
        )?;
        for cp in &s.control_points {
            check_homogeneous(cp, f)?;
            if matches!(weights, CenterWeights::Unit) {
                need(
                    cp.weight == 1.,
                    "the first closed ridge certificate requires unit weights",
                )?;
            }
        }
    }
    roofs.sort_by(|a, b| {
        a.1.control_points[0]
            .pos
            .y
            .total_cmp(&b.1.control_points[0].pos.y)
    });
    let [(south, lo), (north, hi)] = roofs.as_slice() else {
        return Err(refuse("requires two graph panels"));
    };
    let (south, north) = (*south, *north);
    let width = lo.control_points[4].pos.x;
    let split_y = lo.control_points[1].pos.y;
    let length = hi.control_points[1].pos.y;
    let eave_z = lo.control_points[0].pos.z;
    let crest = lo.control_points[3].pos.z;
    let middle_x = width * 0.5;
    let scale = width.max(length).max(crest);
    let v_lower = ((width * length).next_down() * eave_z).next_down();
    need(
        middle_x.is_normal()
            && middle_x > t
            && split_y > t
            && length - split_y > t
            && eave_z > t
            && crest - eave_z > t
            && 256. * f64::EPSILON * scale <= t
            && v_lower.is_finite()
            && v_lower > ((t * t).next_up() * t).next_up(),
        "collapsed, nonpositive or unrepresentable ridge envelope",
    )?;

    // Exact control positions fix the two band charts and straight eaves.
    // Unit weights give an affine XY projection; the isolated rational
    // proof below establishes its non-affine projection separately.
    for (s, ys) in [(lo, [0., split_y]), (hi, [split_y, length])] {
        for (i, x) in [0., middle_x, width].into_iter().enumerate() {
            for (j, y) in ys.into_iter().enumerate() {
                let ridge_middle = i == 1 && y == split_y;
                let z = if ridge_middle { crest } else { eave_z };
                let cp = s.control_points[2 * i + j];
                need(
                    cp.pos == Vec3::new(x, y, z),
                    "panel controls do not prove the exact affine projection and straight eaves",
                )?;
                need(
                    cp.weight == weights.expected(ridge_middle),
                    "only the exact certified shared-middle ridge weight is permitted",
                )?;
            }
        }
    }
    let p = [
        Vec3::new(0., 0., 0.),
        Vec3::new(width, 0., 0.),
        Vec3::new(width, length, 0.),
        Vec3::new(0., length, 0.),
        Vec3::new(0., 0., eave_z),
        Vec3::new(width, 0., eave_z),
        Vec3::new(width, length, eave_z),
        Vec3::new(0., length, eave_z),
        Vec3::new(0., split_y, eave_z),
        Vec3::new(width, split_y, eave_z),
    ];
    let mut actual_v = [0; 10];
    for (k, wanted) in p.iter().enumerate() {
        let mut found = b
            .vertices
            .iter()
            .enumerate()
            .filter(|(_, v)| &v.position == wanted);
        let Some((i, _)) = found.next() else {
            return Err(refuse("missing exact envelope vertex"));
        };
        need(found.next().is_none(), "envelope vertex duplicated")?;
        actual_v[k] = i;
    }

    let mut actual_e = [None; 15];
    for (i, e) in b.edges.iter().enumerate() {
        let (x, y) = a.ends[i];
        let Some(k) = EDGES.iter().position(|&(s, z)| {
            (x, y) == (actual_v[s], actual_v[z]) || (y, x) == (actual_v[s], actual_v[z])
        }) else {
            return Err(refuse("edge does not join two owned envelope vertices"));
        };
        need(
            actual_e[k].replace(i).is_none(),
            "duplicate envelope edge with a different persistent ID",
        )?;
        need(
            e.domain == UNIT,
            "every full edge must retain its normalized master domain",
        )?;
        if k == 14 {
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(refuse("ridge must be a genuine quadratic master edge"));
            };
            curve.validate()?;
            let common = [
                lo.control_points[1],
                lo.control_points[3],
                lo.control_points[5],
            ];
            need(x == actual_v[8] && y == actual_v[9] && !curve.closed && curve.degree == 2
                && curve.knots == U && curve.control_points == common
                && common == [hi.control_points[0],hi.control_points[2],hi.control_points[4]],
                "one actual ridge must retain exact matching control poles, knots, weights and endpoints")?;
        } else {
            need(
                matches!(e.curve, Curve3D::Line { start, end }
                if start == b.vertices[x].position && end == b.vertices[y].position),
                "each exterior edge must be the exact independently authored straight line",
            )?;
        }
    }
    let actual_e = actual_e
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| refuse("missing envelope edge slot"))?;

    let mut ridge_uses = [None; 2];
    for (slot, (fi, corners)) in [(south, SOUTH), (north, NORTH)].into_iter().enumerate() {
        let ring = ring(a, fi).ok_or_else(|| refuse("roof face must have one natural loop"))?;
        let wanted = corners.map(|i| actual_v[i]);
        let offset = ring_offset(b, a, ring, &wanted)
            .ok_or_else(|| refuse("roof ring does not traverse its exact projected band"))?;
        for (i, &ci) in ring.iter().enumerate() {
            let k = (i + offset) % 4;
            let edge = a.edge_of[ci];
            need(
                b.coedges[ci].pcurve
                    == (PCurve2D::Line {
                        start: C_UV[k],
                        end: C_UV[(k + 1) % 4],
                        domain: UNIT,
                    }),
                "panel pcurve is not the full oriented chart on its owned side",
            )?;
            if edge == actual_e[14] {
                need(
                    (slot, k, b.coedges[ci].orientation)
                        == if slot == 0 {
                            (0, 2, Orientation::Reversed)
                        } else {
                            (1, 0, Orientation::Forward)
                        },
                    "ridge must be south v=1 reversed and north v=0 forward",
                )?;
                need(
                    ridge_uses[slot].replace(ci).is_none(),
                    "duplicate ridge use in roof",
                )?;
            }
        }
    }
    let [Some(cs), Some(cn)] = ridge_uses else {
        return Err(refuse("the same ridge must join both actual panel loops"));
    };
    need(
        a.uses[actual_e[14]].len() == 2
            && a.uses[actual_e[14]].contains(&cs)
            && a.uses[actual_e[14]].contains(&cn)
            && b.coedges[cs].twin.as_ref() == Some(&b.coedges[cn].id)
            && b.coedges[cn].twin.as_ref() == Some(&b.coedges[cs].id),
        "ridge owners must be real opposite twins on the one shared EdgeId",
    )?;

    // Face rings are matched against known physical cycles, not against
    // record IDs. In the east/west loops, the collinear ridge endpoint is
    // the shared corner of two exterior roof edges, not a fabricated seam.
    let normals = [
        -Vec3::unit_z(),
        -Vec3::unit_y(),
        Vec3::unit_x(),
        Vec3::unit_y(),
        -Vec3::unit_x(),
    ];
    let mut plane_faces = [None; 5];
    for (fi, f) in b
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.surface, Surface3D::Plane { .. }))
    {
        let r = ring(a, fi)
            .ok_or_else(|| refuse("floor and walls must be single simply trimmed plane faces"))?;
        let slot = PLANE_RINGS
            .iter()
            .position(|expected| {
                let want = expected.iter().map(|&k| actual_v[k]).collect::<Vec<_>>();
                ring_offset(b, a, r, &want).is_some()
            })
            .ok_or_else(|| {
                refuse("plane ring does not own its correct physical floor or wall cycle")
            })?;
        need(
            plane_faces[slot].replace(fi).is_none(),
            "duplicate floor or wall role",
        )?;
        let frame = checked_plane(f)?;
        let area = planar_area(b, a, fi, frame, t)?;
        let expected_n = normals[slot];
        need(
            frame.normal * area.signum() == expected_n
                && (p[PLANE_RINGS[slot][0]] - frame.origin).dot(expected_n) == 0.,
            "plane face does not cover its outward rectangular envelope support",
        )?;
        for &c in r {
            let (v0, v1) = a.directed(b, c);
            let PCurve2D::Line { start, end, domain } = b.coedges[c].pcurve else {
                return Err(refuse("planar owner does not have a straight chart"));
            };
            need(
                domain == UNIT
                    && frame_p(frame, start) == b.vertices[v0].position
                    && frame_p(frame, end) == b.vertices[v1].position,
                "each straight plane chart must lift exactly to its owned edge endpoints",
            )?;
        }
    }
    let [Some(floor), Some(sw), Some(ew), Some(nw), Some(ww)] = plane_faces else {
        return Err(refuse("missing floor or wall"));
    };
    Ok(ClosedRidgeProof {
        south_face: south,
        north_face: north,
        ridge_edge: actual_e[14],
        floor_face: floor,
        walls: [sw, ew, nw, ww],
        eaves: [
            actual_e[8],
            actual_e[9],
            actual_e[10],
            actual_e[11],
            actual_e[12],
            actual_e[13],
        ],
        width,
        split_y,
        length,
        eave_z,
        ridge_middle_control_z: crest,
    })
}

// A separate typed receipt prevents using polynomial-only algorithms
// for the explicitly certified rational geometry.
#[derive(Debug)]
pub(in crate::brep::v2) struct BoundedRationalClosedRidgeProof {
    // Reuse the exact incidence, wall and full-trim checks, without granting
    // a rational result to consumers of the unit-only public proof hook.
    geometry: ClosedRidgeProof,
    #[cfg(test)]
    projected_jacobian_lower: [f64; 2],
}

pub(super) fn certify_rational(
    b: &BrepBodyV2,
    a: &Links,
    t: f64,
) -> Check<BoundedRationalClosedRidgeProof> {
    let geometry = certify_with_center_weights(b, a, t, CenterWeights::ExactThreeHalves)?;

    // Let B=2u(1-u), s=B/2 in [0,1/4], and D=1+s*tau, with tau=v
    // on the south panel and tau=1-v on the north. The common denominator
    // is strictly positive. For band length H, Y_v=H(1+s)/D² >= 4H/5;
    // for fixed u this maps the full v interval onto that physical band.
    //
    // Fix physical Y and let q be its normalized distance from the eave
    // toward the ridge, so 0<=q<=1. X=W/2+W(u-1/2)F, where
    // F=(1+s(1-q))/(1+s)>=4/5. Then
    // X_u|Y = W*(F + q*(2u-1)^2/(2*(1+s)^2)) >= 4W/5.
    // The x fiber therefore runs exactly 0..W once, and
    // det(d(X,Y)/d(u,v))=Y_v*X_u|Y >= 16 W H / 25.
    // Each roof is a global graph, the interiors of its two Y bands are
    // disjoint, and its heights clear the floor by positivity of the
    // weights and controls. At any exterior edge B*tau=0, so that edge
    // is exactly the pre-existing straight planar rim. The shared ridge
    // identity is from the unchanged complete control/master and UV checks.
    let factor = (16.0_f64 / 25.).next_down();
    let projected_jacobian_lower = [
        geometry.split_y,
        (geometry.length - geometry.split_y).next_down(),
    ]
    .map(|band| ((geometry.width * band).next_down() * factor).next_down());
    need(
        projected_jacobian_lower
            .iter()
            .all(|j| j.is_finite() && *j > 0.),
        "the rational ridge projected Jacobian lower bound is not representable",
    )?;
    Ok(BoundedRationalClosedRidgeProof {
        geometry,
        #[cfg(test)]
        projected_jacobian_lower,
    })
}

#[cfg(test)]
#[path = "closed_ridge_rational_tests.rs"]
mod rational_tests;

impl BoundedRationalClosedRidgeProof {
    pub(in crate::brep::v2) fn geometry(&self) -> &ClosedRidgeProof {
        &self.geometry
    }
}
