//! Exact topology and geometry witnesses for explicitly charted line shells.
//! Normalized binary64 axes are UV chart data, not an incidence oracle.
use super::*;
use crate::brep::v2::projection::Dyadic as D;

type Point = [D; 3];

#[path = "vertical_partition.rs"]
mod vertical_partition;

fn exact(v: Vec3) -> R<Point> {
    Ok([D::from_f64(v.x)?, D::from_f64(v.y)?, D::from_f64(v.z)?])
}

fn delta(p: Point, o: Point) -> R<Point> {
    Ok([p[0].sub(o[0])?, p[1].sub(o[1])?, p[2].sub(o[2])?])
}

fn det(a: Point, b: Point, i: usize, j: usize) -> R<D> {
    Ok(a[i].mul(b[j])?.sub(a[j].mul(b[i])?)?)
}

fn cross(a: Point, b: Point) -> R<Point> {
    Ok([det(a, b, 1, 2)?, det(a, b, 2, 0)?, det(a, b, 0, 1)?])
}

fn dot(a: Point, b: Point) -> R<i128> {
    Ok(a[0]
        .mul(b[0])?
        .add(a[1].mul(b[1])?)?
        .add(a[2].mul(b[2])?)?
        .significand)
}

fn pairs(ring: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

// Check the cap in master coordinates, not in its rounded UV chart.
// All inequalities use exact binary64 order or bounded dyadic predicates.
fn simple_cap(raw: &[[f64; 3]], pos: &[Point], ring: &[usize], axes: [usize; 2]) -> R<bool> {
    let [i, j] = axes;
    let turn = |a: usize, b: usize, c: usize| {
        Ok::<_, BrepV2Error>(
            det(delta(pos[b], pos[a])?, delta(pos[c], pos[a])?, i, j)?
                .significand
                .signum(),
        )
    };
    for (k, (a, b)) in pairs(ring).enumerate() {
        let c = ring[(k + 2) % ring.len()];
        if turn(a, b, c)? == 0
            && !axes.into_iter().any(|u| {
                raw[a][u].min(raw[c][u]) < raw[b][u] && raw[b][u] < raw[a][u].max(raw[c][u])
            })
        {
            return Ok(false);
        }
        for (l, (c, d)) in pairs(ring).enumerate().skip(k + 2) {
            if (k == 0 && l + 1 == ring.len())
                || axes.into_iter().any(|u| {
                    raw[a][u].max(raw[b][u]) < raw[c][u].min(raw[d][u])
                        || raw[c][u].max(raw[d][u]) < raw[a][u].min(raw[b][u])
                })
            {
                continue;
            }
            if turn(a, b, c)? * turn(a, b, d)? <= 0 && turn(c, d, a)? * turn(c, d, b)? <= 0 {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

// Any non-collinear triple of incident vertices defines the exact carrier.
fn carrier_basis(pos: &[Point], ring: &[usize]) -> R<(Point, [usize; 3])> {
    // A directed cardinal vector carries only its axis. Positive
    // rescaling to a signed unit axis preserves the support and its sign,
    // and prevents unnecessary third-order products with large dyadic
    // significands (typical of decimal tapered supports).
    let reduce_axis = |v: Point| -> R<Point> {
        let mut axes = v.iter().enumerate().filter(|(_, a)| a.significand != 0);
        if let Some((i, a)) = axes.next() {
            if axes.next().is_none() {
                let mut direction = [D::ZERO; 3];
                direction[i] = D::from_f64(a.significand.signum() as f64)?;
                return Ok(direction);
            }
        }
        Ok(v)
    };
    let origin = pos[ring[0]];
    for w in ring[1..].windows(2) {
        let n = cross(reduce_axis(delta(pos[w[0]], origin)?)?,
                      reduce_axis(delta(pos[w[1]], origin)?)?)?;
        if n.iter().any(|v| v.significand != 0) {
            // A cardinal carrier itself can be scaled to a signed unit axis.
            return Ok((reduce_axis(n)?, [ring[0], w[0], w[1]]));
        }
    }
    Err(err("collinear planar boundary"))
}

fn carrier(pos: &[Point], ring: &[usize]) -> R<Point> {
    Ok(carrier_basis(pos,ring)?.0)
}

// Two caps must share an exact, simple section, connected by one wall per
// section edge and the same non-tangent rail displacement at every vertex.
// This proves the closed material without a global convexity assumption.
fn translated_caps(raw: &[[f64; 3]], pos: &[Point], rings: &[Vec<usize>]) -> R<bool> {
    let n = rings.len() - 2;
    if n < 3 || raw.len() != 2 * n {
        return Ok(false);
    }
    let mut owners = BTreeMap::new();
    for (face, ring) in rings.iter().enumerate() {
        for (i, (a, b)) in pairs(ring).enumerate() {
            owners
                .entry(edge(a, b))
                .or_insert_with(Vec::new)
                .push((face, i));
        }
    }
    'base: for (cap, base) in rings.iter().enumerate().filter(|(_, r)| r.len() == n) {
        let base_vertices: BTreeSet<_> = base.iter().copied().collect();
        let mut walls = BTreeSet::new();
        let mut targets = BTreeSet::new();
        let mut mapped = BTreeMap::new();
        let mut shift = None;
        for (a, b) in pairs(base) {
            let Some(&[(x, i), (y, j)]) = owners.get(&edge(a, b)).map(Vec::as_slice) else {
                continue 'base;
            };
            let (wall, k) = if x == cap { (y, j) } else { (x, i) };
            let r = &rings[wall];
            if wall == cap || r.len() != 4 || !walls.insert(wall) {
                continue 'base;
            }
            let (mut u, mut v) = (r[(k + 3) % 4], r[(k + 2) % 4]);
            if r[k] != a {
                std::mem::swap(&mut u, &mut v);
            }
            for (source, target) in [(a, u), (b, v)] {
                if base_vertices.contains(&target)
                    || mapped.insert(source, target).is_some_and(|p| p != target)
                {
                    continue 'base;
                }
                let d = delta(pos[target], pos[source])?;
                if let Some(first) = shift {
                    if delta(d, first)?.iter().any(|v| v.significand != 0) {
                        continue 'base;
                    }
                } else {
                    shift = Some(d);
                }
            }
            targets.insert(edge(u, v));
        }

        let Some((_, lid)) = rings
            .iter()
            .enumerate()
            .find(|(i, _)| *i != cap && !walls.contains(i))
        else {
            continue;
        };
        let lid_edges: BTreeSet<_> = pairs(lid).map(|(a, b)| edge(a, b)).collect();
        if lid.len() != n
            || mapped.values().copied().collect::<BTreeSet<_>>().len() != n
            || lid_edges != targets
        {
            continue;
        }

        let normal = carrier(pos, base)?;
        let k = (0..3).find(|&k| normal[k].significand != 0).unwrap();
        if dot(normal, shift.unwrap())? != 0
            && simple_cap(raw, pos, base, [(k + 1) % 3, (k + 2) % 3])?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn certify_planar(b: &BrepBodyV2) -> R<bool> {
    check(
        planar_hint(b),
        "outside bounded explicitly charted planar shell",
    )?;
    let raw: Vec<_> = b
        .vertices
        .iter()
        .map(|v| [v.position.x, v.position.y, v.position.z])
        .collect();
    let pos = b
        .vertices
        .iter()
        .map(|v| exact(v.position))
        .collect::<R<Vec<_>>>()?;
    let vs: BTreeMap<_, _> = b
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (&v.id, i))
        .collect();
    let es: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let cs: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            unreachable!()
        };
        check(
            vs.get(&e.start)
                .is_some_and(|&i| b.vertices[i].position == start)
                && vs
                    .get(&e.end)
                    .is_some_and(|&i| b.vertices[i].position == end),
            "line master differs from actual vertex",
        )?;
    }
    let mut rings = Vec::new();
    for f in &b.faces {
        let lp = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .ok_or_else(|| err("missing planar loop"))?;
        let mut ring = Vec::new();
        for id in &lp.coedges {
            let c = cs.get(id).ok_or_else(|| err("missing planar coedge"))?;
            let e = es
                .get(&c.edge)
                .ok_or_else(|| err("missing planar master"))?;
            let id = if c.orientation == Orientation::Forward {
                &e.start
            } else {
                &e.end
            };
            ring.push(*vs.get(id).ok_or_else(|| err("missing planar vertex"))?);
        }
        let unique: BTreeSet<_> = ring.iter().copied().collect();
        check(
            ring.len() >= 3 && unique.len() == ring.len(),
            "invalid planar ring",
        )?;
        rings.push(ring);
    }
    // Missing a bounded certificate for the new route must not mask
    // the established strict convex proof for the same vertices.
    let translated = translated_caps(&raw, &pos, &rings)?
        || matches!(vertical_partition::prove(&raw, &pos, &rings), Ok(true));
    for (face, ring) in b.faces.iter().zip(&rings) {
        let Surface3D::Plane { frame } = face.surface else {
            unreachable!()
        };
        // The native validator checks original UV/chart lifts.
        let origin = pos[ring[0]];
        let (n, basis) = carrier_basis(&pos, ring)?;
        let known = |p: Vec3| basis.iter().any(|&i| b.vertices[i].position == p);
        check(
            known(frame.origin) || dot(n, delta(exact(frame.origin)?, origin)?)? == 0,
            "planar chart origin is off the exact carrier",
        )?;
        for &v in ring {
            check(
                // Basis vertices lie on the carrier by the exact cross construction.
                basis.contains(&v) || dot(n, delta(pos[v], origin)?)? == 0,
                "planar vertex is off the exact carrier",
            )?;
        }
        if !translated {
            // The dominant stored-normal component only chooses the outward
            // sign, never participates in an equality/half-space predicate.
            let a = if face.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            let a = [a.x, a.y, a.z];
            let k = (0..3)
                .max_by(|&i, &j| a[i].abs().total_cmp(&a[j].abs()))
                .unwrap();
            check(
                n[k].significand != 0,
                "planar chart has indeterminate outward direction",
            )?;
            let forward = (n[k].significand > 0) == (a[k] > 0.);
            let owned: BTreeSet<_> = ring.iter().copied().collect();
            for (_, &p) in pos.iter().enumerate().filter(|(i, _)| !owned.contains(i)) {
                let s = dot(n, delta(p, origin)?)?;
                check(
                    if forward { s < 0 } else { s > 0 },
                    "not a strict exact convex supporting-plane incidence or translated line solid",
                )?;
            }
        }
    }
    Ok(translated)
}
