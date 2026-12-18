//! One axis-aligned U section and a strictly enclosed box cavity.
//! Verification evidence consists of the authored planes, four types of
//! axis rails, closed rings and directed inequalities, not triangle data.
use super::super::measure::Iv;
use super::*;

type P = [f64; 2];
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    b.shells.len() == 2
        && b.shells
            .iter()
            .any(|s| s.kind == ShellKind::Outer && s.faces.len() == 10)
        && b.shells
            .iter()
            .any(|s| s.kind == ShellKind::Void && s.faces.len() == 6)
        && (
            b.faces.len(),
            b.loops.len(),
            b.edges.len(),
            b.coedges.len(),
            b.vertices.len(),
        ) == (16, 16, 36, 72, 24)
        && b.faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
}

fn need(condition: bool) -> Option<()> {
    condition.then_some(())
}
fn range2(r: &[P]) -> ([f64; 2], [f64; 2]) {
    r.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}
fn cycle(a: &[P], b: &[P]) -> bool {
    a.len() == b.len()
        && (0..a.len()).any(|shift| (0..a.len()).all(|i| a[(shift + i) % a.len()] == b[i]))
}

struct Prism {
    ring: Vec<P>,
    lo: f64,
    hi: f64,
}

fn exact_lift(f: Plane, uv: P, p: Vec3) -> bool {
    [
        (f.origin.x, f.x_axis.x, f.y_axis.x, p.x),
        (f.origin.y, f.x_axis.y, f.y_axis.y, p.y),
        (f.origin.z, f.x_axis.z, f.y_axis.z, p.z),
    ]
    .into_iter()
    .all(|(base, x, y, target)| {
        // At most one basis coefficient is a nonzero signed unit axis.
        let offset = if x != 0. {
            x * uv[0]
        } else if y != 0. {
            y * uv[1]
        } else {
            0.
        };
        let q = base + offset;
        let bv = q - base;
        q.is_finite() && q == target && (base - (q - bv)) + (offset - bv) == 0.
    })
}

fn prism(b: &BrepBodyV2, links: &Links, si: usize, t: f64) -> Option<Prism> {
    let outer = b.shells[si].kind == ShellKind::Outer;
    let card = |p| {
        [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
            .into_iter()
            .any(|q| p == q || p == -q)
    };
    let mut lids = Vec::new();
    let mut walls = Vec::new();
    for &fi in &links.shell_faces[si] {
        let f = &b.faces[fi];
        let f0 = checked_plane(f).ok()?;
        need(card(f0.x_axis) && card(f0.y_axis) && f0.normal == f0.x_axis.cross(f0.y_axis))?;
        let area = planar_area(b, links, fi, f0, t).ok()?;
        let n = f0.normal * area.signum();
        let [l] = links.face_rings[fi].as_slice() else {
            return None;
        };
        let mut points = Vec::new();
        for &ci in &links.rings[*l] {
            let e = &b.edges[links.edge_of[ci]];
            let (start, end) = links.ends[links.edge_of[ci]];
            need(
                e.domain == UNIT
                    && e.curve
                        == (Curve3D::Line {
                            start: b.vertices[start].position,
                            end: b.vertices[end].position,
                        }),
            )?;
            let (a, z) = links.directed(b, ci);
            let (p, q) = (b.vertices[a].position, b.vertices[z].position);
            let PCurve2D::Line { start, end, domain } = b.coedges[ci].pcurve else {
                return None;
            };
            need(
                domain == UNIT
                    && [start, end]
                        .iter()
                        .all(|uv| in_d(uv[0], f.domain.u, 0.) && in_d(uv[1], f.domain.v, 0.))
                    && exact_lift(f0, start, p)
                    && exact_lift(f0, end, q),
            )?;
            need(!points.contains(&p))?;
            points.push(p);
        }
        if n.z != 0. {
            need(points.len() == if outer { 8 } else { 4 })?;
            need(points.iter().all(|p| p.z == f0.origin.z))?;
            lids.push((
                f0.origin.z,
                n.z,
                points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            ));
        } else {
            need(points.len() == 4)?;
            walls.push((n, points));
        }
    }
    let [a, z] = lids.as_slice() else {
        return None;
    };
    let (low, high) = if a.0 < z.0 { (a, z) } else { (z, a) };
    let sign = if outer { 1. } else { -1. };
    need(high.0 - low.0 > t && low.1 == -sign && high.1 == sign)?;
    let mut ring = low.2.clone();
    let mut other = high.2.clone();
    if outer {
        ring.reverse();
    } else {
        other.reverse();
    }
    need(cycle(&ring, &other) && walls.len() == ring.len())?;
    let mut assigned = vec![false; ring.len()];
    for (normal, vertices) in walls {
        let i = (0..ring.len()).find(|&i| {
            let p = ring[i];
            let q = ring[(i + 1) % ring.len()];
            let d = Vec3::new(q[0] - p[0], q[1] - p[1], 0.);
            if !((d.x == 0. && d.y.abs() > t) || (d.y == 0. && d.x.abs() > t)) {
                return false;
            }
            let n = Vec3::new(
                d.y.signum() * f64::from(d.y != 0.),
                -d.x.signum() * f64::from(d.x != 0.),
                0.,
            ) * sign;
            if n != normal {
                return false;
            }
            [p, q].into_iter().all(|p| {
                [low.0, high.0]
                    .into_iter()
                    .all(|z| vertices.contains(&Vec3::new(p[0], p[1], z)))
            })
        })?;
        need(!std::mem::replace(&mut assigned[i], true))?;
    }
    need(assigned.into_iter().all(|v| v))?;
    Some(Prism {
        ring,
        lo: low.0,
        hi: high.0,
    })
}

pub(super) fn certify(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let fail = |reason: &str| BrepV2Error::UnsupportedGeometry {
        operation: "orthogonal_box_void",
        reason: reason.into(),
    };
    let outer = b
        .shells
        .iter()
        .position(|s| s.kind == ShellKind::Outer)
        .ok_or_else(|| fail("missing outer shell"))?;
    let p = prism(b, a, outer, t)
        .ok_or_else(|| fail("expected exact axis-aligned U prism caps and sides"))?;
    let q = prism(b, a, 1 - outer, t)
        .ok_or_else(|| fail("expected exact inward axis-aligned box cavity"))?;
    let ([xmin, ymin], [xmax, ymax]) = range2(&p.ring);
    let elbows = p
        .ring
        .iter()
        .copied()
        .filter(|x| x[0] != xmin && x[0] != xmax && x[1] != ymin && x[1] != ymax)
        .collect::<Vec<_>>();
    let [x, z] = elbows.as_slice() else {
        return Err(fail(
            "expected one rectangular notch on the positive Y side",
        ));
    };
    let (left, right) = (x[0].min(z[0]), x[0].max(z[0]));
    let notch = x[1];
    let outline = [
        [xmin, ymin],
        [xmax, ymin],
        [xmax, ymax],
        [right, ymax],
        [right, notch],
        [left, notch],
        [left, ymax],
        [xmin, ymax],
    ];
    if x[1] != z[1]
        || !(xmin < left && left < right && right < xmax && ymin < notch && notch < ymax)
        || !cycle(&p.ring, &outline)
    {
        return Err(fail(
            "expected one rectangular notch on the positive Y side",
        ));
    }
    let ([a0, b0], [a1, b1]) = range2(&q.ring);
    if !(a0 < a1 && b0 < b1) || !cycle(&q.ring, &[[a0, b0], [a1, b0], [a1, b1], [a0, b1]]) {
        return Err(fail("expected a complete rectangular void section"));
    }
    let margin = (5. * t).next_up();
    let gap = |hi: f64, lo: f64| (hi - lo).next_down() > margin;
    let separated = gap(left, a1) || gap(a0, right) || gap(notch, b1);
    if !(gap(a0, xmin)
        && gap(xmax, a1)
        && gap(b0, ymin)
        && gap(ymax, b1)
        && gap(q.lo, p.lo)
        && gap(p.hi, q.hi)
        && separated)
    {
        return Err(geom(
            TopologyId::Shell(b.shells[1 - outer].id.clone()),
            "box cavity crosses or touches the U notch or outer boundary",
        ));
    }
    let width = |hi, lo| Iv::exact(hi).minus(Iv::exact(lo));
    let wings = width(left, xmin)
        .plus(width(xmax, right))
        .times(width(ymax, notch));
    let floor = width(xmax, xmin).times(width(notch, ymin));
    let volume = floor
        .plus(wings)
        .times(width(p.hi, p.lo))
        .minus(width(a1, a0).times(width(b1, b0)).times(width(q.hi, q.lo)));
    if !(volume.lo.is_finite() && volume.lo > ((t * t).next_up() * t).next_up()) {
        return Err(fail("cannot certify positive material volume"));
    }
    Ok(())
}
