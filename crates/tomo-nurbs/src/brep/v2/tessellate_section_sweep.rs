//! Synchronized derived display for a validated closed rational section sweep.
//! All incident triangles consume one exact master edge's packed samples,
//! including the planar cap owners. No display data enters the B-Rep.
use super::*;
use std::collections::BTreeMap;
type Packed = [f32; 3];
type R<T> = Result<T, BrepV2Error>;

fn stable(p: Vec3, t: f64) -> R<Packed> {
    Ok(packed(p, t)?.map(|v| if v == 0. { 0. } else { v }))
}
fn uses<'a>(b: &'a BrepBodyV2, f: &Face) -> R<Vec<&'a Coedge>> {
    let ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| deg("section display lacks its exact ring"))?;
    ring.coedges
        .iter()
        .map(|id| {
            b.coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| deg("missing exact coedge"))
        })
        .collect()
}

pub(super) fn display(
    b: &BrepBodyV2,
    t: f64,
    certified_hessian: (f64, f64, f64),
) -> R<BodyDisplay> {
    display_impl(b, t, None, false, Some(certified_hessian))
}
pub(super) fn display_homothetic(b: &BrepBodyV2, t: f64, n: usize) -> R<BodyDisplay> {
    if 32 * n > MAX_TRIANGLES || 16 * n + 8 > MAX_SEGMENTS {
        return Err(deg("rounded loft display exceeds combined budget"));
    }
    display_impl(b, t, Some(n), false, None)
}
pub(super) fn display_corner_band(b: &BrepBodyV2, t: f64, n: usize) -> R<BodyDisplay> {
    if 32 * n > MAX_TRIANGLES || 16 * n + 8 > MAX_SEGMENTS {
        return Err(deg("corner band display exceeds combined budget"));
    }
    display_impl(b, t, Some(n), true, None)
}
fn display_impl(
    b: &BrepBodyV2,
    t: f64,
    homothetic: Option<usize>,
    band: bool,
    hessian: Option<(f64, f64, f64)>,
) -> R<BodyDisplay> {
    // The public tessellator validates the complete closed section law
    // before selecting this path; no geometric classification by samples.
    let plans = b
        .faces
        .iter()
        .filter_map(|f| {
            let Surface3D::NurbsSurface { surface } = &f.surface else {
                return None;
            };
            Some(if let Some(n) = homothetic {
                // The certified homothetic cone family needs one station strip;
                // its chord-vs-arc bound is independent of height.
                Ok((
                    f,
                    (
                        surface.clone(),
                        Vec3::zero(),
                        (0..=n).map(|i| i as f64 / n as f64).collect(),
                        vec![0., 1.],
                    ),
                ))
            } else {
                spline_grid_plan_with_hessian(surface, t, hessian).map(|p| (f, p))
            })
        })
        .collect::<R<Vec<_>>>()?;
    // All side charts are single-span [0,1]^2, so the highest segment count
    // from the existing Hessian certificate refines all other plans.
    let us = &plans
        .iter()
        .max_by_key(|(_, p)| p.2.len())
        .ok_or_else(|| deg("missing section side U grid"))?
        .1
         .2;
    let vs = &plans
        .iter()
        .max_by_key(|(_, p)| p.3.len())
        .ok_or_else(|| deg("missing section side V grid"))?
        .1
         .3;
    let (nu, nv) = (us.len() - 1, vs.len() - 1);
    let n = plans.len();
    let triangles = nu
        .checked_mul(nv)
        .and_then(|x| x.checked_add(nu))
        .and_then(|x| x.checked_mul(2 * n));
    let wires = nu
        .checked_mul(2)
        .and_then(|x| x.checked_add(nv))
        .and_then(|x| x.checked_mul(n));
    if triangles.is_none_or(|x| x > MAX_TRIANGLES) || wires.is_none_or(|x| x > MAX_SEGMENTS) {
        return Err(deg(
            "closed section display exceeds combined resource budget",
        ));
    }
    let mut master = BTreeMap::new();
    for e in &b.edges {
        let param = if homothetic.is_some() {
            let a = b
                .vertices
                .iter()
                .find(|v| v.id == e.start)
                .ok_or_else(|| deg("missing rounded loft edge start"))?;
            let z = b
                .vertices
                .iter()
                .find(|v| v.id == e.end)
                .ok_or_else(|| deg("missing rounded loft edge end"))?;
            if a.position.z == z.position.z {
                us
            } else {
                vs
            }
        } else if matches!(e.curve, Curve3D::Line { .. }) {
            us
        } else {
            vs
        };
        let chain = match &e.curve {
            Curve3D::Line { start, end } => param
                .iter()
                .map(|&u| {
                    stable(
                        if u == 0. {
                            *start
                        } else if u == 1. {
                            *end
                        } else {
                            start.lerp(*end, u)
                        },
                        t,
                    )
                })
                .collect::<R<Vec<_>>>()?,
            Curve3D::NurbsCurve { curve } => param
                .iter()
                .map(|&v| {
                    stable(
                        if v == 0. {
                            curve.control_points[0].pos
                        } else if v == 1. {
                            curve.control_points[curve.control_points.len() - 1].pos
                        } else {
                            curve.evaluate(v)
                        },
                        t,
                    )
                })
                .collect::<R<Vec<_>>>()?,
            _ => return Err(deg("unexpected exact section edge support")),
        };
        if chain.windows(2).any(|p| p[0] == p[1]) {
            return Err(deg("section wire collapsed at packed precision"));
        }
        master.insert(&e.id, chain);
    }
    let mut mesh = display_mesh(&b.id);
    let mut ids = vec![];
    let append = |mesh: &mut TriMesh, ids: &mut Vec<FaceId>, part: TriMesh, id: &FaceId| {
        let off = mesh.positions.len() as u32;
        ids.extend(std::iter::repeat_n(id.clone(), part.triangle_count()));
        mesh.positions.extend(part.positions);
        mesh.normals.extend(part.normals);
        mesh.indices
            .extend(part.indices.into_iter().map(|i| i + off));
    };
    for (f, (s, o, _, _)) in &plans {
        let mut part = draw_spline_grid(s, *o, &b.id, f.orientation, t, us, vs, None)?;
        // Every iso-chart boundary is already proven identical to its
        // oriented 3D master. Check the canonical packed point against the
        // same rebased evaluation/packing budget used by draw_spline_grid.
        for c in uses(b, f)? {
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                return Err(deg("missing certified section iso trim"));
            };
            let along_u = start[1] == end[1];
            let along = if along_u {
                start[0] < end[0]
            } else {
                start[1] < end[1]
            };
            let reverse = along != (c.orientation == Orientation::Forward);
            let chain = master
                .get(&c.edge)
                .ok_or_else(|| deg("missing master edge chain"))?;
            let len = if along_u { us.len() } else { vs.len() };
            if chain.len() != len {
                return Err(deg("inconsistent section grid/edge owner"));
            }
            for j in 0..len {
                let (i, k) = if along_u {
                    (j, if start[1] == 0. { 0 } else { nv })
                } else {
                    (if start[0] == 0. { 0 } else { nu }, j)
                };
                let common = chain[if reverse { len - 1 - j } else { j }];
                let (p, _, _) = s.derivatives(us[i], vs[k]);
                let source = raster_rebase(*o, p, t)
                    .ok_or_else(|| deg("section sample restore exceeds chord budget"))?;
                let gap = Vec3::from_f32(common).distance(source);
                if !gap.is_finite() || gap > t * 0.25 {
                    return Err(deg("shared section master exceeds packing budget"));
                }
                part.positions[i * vs.len() + k] = common;
            }
        }
        check_draw_triangles(&part)?;
        append(&mut mesh, &mut ids, part, &f.id);
    }
    // Convex cap fan preserves every tessellated shared rim sub-segment.
    for f in b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
    {
        let Surface3D::Plane { frame } = f.surface else {
            unreachable!()
        };
        if band {
            let part = draw_band_cap(b, f, frame, &master, t)?;
            append(&mut mesh, &mut ids, part, &f.id);
            continue;
        }
        let mut points = vec![];
        let mut tail = None;
        let mut center = Vec3::zero();
        let mut count = 0usize;
        for c in uses(b, f)? {
            let chain = &master[&c.edge];
            let at = |j| {
                chain[if c.orientation == Orientation::Forward {
                    j
                } else {
                    chain.len() - 1 - j
                }]
            };
            if tail.is_some_and(|p| p != at(0)) {
                return Err(deg("section cap packed boundary gap"));
            }
            points.extend((0..chain.len() - 1).map(at));
            tail = Some(at(chain.len() - 1));
            let e = b
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| deg("missing cap edge"))?;
            let (start, end) = match &e.curve {
                Curve3D::Line { start, end } => (*start, *end),
                Curve3D::NurbsCurve { curve } if homothetic.is_some() => (
                    curve.control_points[0].pos,
                    curve
                        .control_points
                        .last()
                        .ok_or_else(|| deg("missing arc rim endpoint"))?
                        .pos,
                ),
                _ => return Err(deg("section cap requires certified rim")),
            };
            center = center
                + if c.orientation == Orientation::Forward {
                    start
                } else {
                    end
                };
            count += 1;
        }
        if points.len() < 3 || tail.as_ref() != points.first() {
            return Err(deg("open section cap polyline"));
        }
        let m = points.len();
        let mut part = display_mesh(&b.id);
        part.positions = points;
        part.positions
            .push(stable(center * (1. / count as f64), t)?);
        part.normals.resize(m + 1, frame.normal.to_f32());
        for j in 0..m {
            part.indices
                .extend([m as u32, j as u32, ((j + 1) % m) as u32]);
        }
        check_draw_triangles(&part)?;
        append(&mut mesh, &mut ids, part, &f.id);
    }
    check_draw_triangles(&mesh)?;
    let mut edge_segment_ids = vec![];
    for e in &b.edges {
        for pair in master[&e.id].windows(2) {
            mesh.edges.extend_from_slice(pair);
            edge_segment_ids.push(e.id.clone());
        }
    }
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids: ids,
        edge_segment_ids,
    })
}

// Each cap has two oppositely oriented concentric arcs, and two radial edges.
// Pair corresponding exact master samples; each strip cell is convex. Retain
// the full sampled radial master at the two ends so all face skins share edges.
fn draw_band_cap(
    b: &BrepBodyV2,
    f: &Face,
    frame: Plane,
    master: &BTreeMap<&EdgeId, Vec<Packed>>,
    t: f64,
) -> R<TriMesh> {
    let mut ring = uses(b, f)?;
    let first = ring
        .iter()
        .position(|c| {
            matches!(
                b.edges.iter().find(|e| e.id == c.edge).map(|e| &e.curve),
                Some(Curve3D::NurbsCurve { .. })
            )
        })
        .ok_or_else(|| deg("missing corner band rim"))?;
    if ring.len() != 4 {
        return Err(deg("invalid band cap rim"));
    }
    ring.rotate_left(first);
    let chains = ring
        .iter()
        .map(|c| {
            let mut chain = master[&c.edge].clone();
            if c.orientation == Orientation::Reversed {
                chain.reverse();
            }
            chain
        })
        .collect::<Vec<_>>();
    let (a, end, back, start) = (&chains[0], &chains[1], &chains[2], &chains[3]);
    let n = a.len() - 1;
    if n == 0
        || chains.iter().any(|p| p.len() != n + 1)
        || (0..4).any(|j| chains[j].last() != chains[(j + 1) % 4].first())
    {
        return Err(deg("band cap master mismatch"));
    }
    let mut part = display_mesh(&b.id);
    for j in 0..n {
        let p = [a[j], a[j + 1], back[n - 1 - j], back[n - j]];
        let mut rim = vec![p[0], p[1]];
        if j + 1 == n {
            rim.extend_from_slice(&end[1..n]);
        }
        rim.extend([p[2], p[3]]);
        if j == 0 {
            rim.extend_from_slice(&start[1..n]);
        }
        let center = stable(
            p.iter()
                .map(|v| Vec3::from_f32(*v))
                .fold(Vec3::zero(), |a, b| a + b)
                * 0.25,
            t,
        )?;
        let off = part.positions.len() as u32;
        let m = rim.len();
        part.positions.extend(rim);
        part.positions.push(center);
        part.normals
            .extend(std::iter::repeat_n(frame.normal.to_f32(), m + 1));
        for k in 0..m {
            part.indices
                .extend([off + m as u32, off + k as u32, off + ((k + 1) % m) as u32]);
        }
    }
    check_draw_triangles(&part)?;
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn section_sweep_display_shares_every_rim_and_rail_segment() {
        use crate::brep::v2::section_sweep::create_section_sweep;
        let p = [(-2., -2.), (2., -2.), (2., 2.), (-2., 2.)].map(|(x, y)| Vec3::new(x, y, 0.));
        let b = create_section_sweep(
            BodyId("twisted-display".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            &p,
            16.,
            1.,
            1e-9,
        )
        .unwrap();
        let original = b.clone();
        let d = tessellate(&b, 0.1).unwrap();
        assert_eq!(b, original);
        assert_eq!(d.triangle_face_ids.len(), d.mesh.triangle_count());
        assert_eq!(d.mesh.edges.len(), 2 * d.edge_segment_ids.len());
        // Independently count unordered position-pair incidence. Identical
        // packed master chain samples must close both incident triangle skins,
        // even though their normals/vertex rows belong to different faces.
        let key = |p: Packed| p.map(|x| if x == 0. { 0 } else { x.to_bits() });
        let mut incidence = BTreeMap::new();
        for q in d.mesh.indices.chunks_exact(3) {
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let x = key(d.mesh.positions[q[i] as usize]);
                let y = key(d.mesh.positions[q[j] as usize]);
                let (k, sign) = if x < y { ((x, y), 1) } else { ((y, x), -1) };
                let entry = incidence.entry(k).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += sign;
            }
        }
        assert!(incidence.values().all(|&v| v == (2, 0)));
        for p in d.mesh.edges.chunks_exact(2) {
            let a = key(p[0]);
            let b = key(p[1]);
            assert_eq!(incidence[&(a.min(b), a.max(b))], (2, 0));
        }
        assert!(tessellate(&b, 1e-12).is_err());
    }
}
