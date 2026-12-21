//! Certified level-circle graph/cone material operations.
use super::super::*;
use super::{
    level_graph_cylinder::{
        add, append_shell, attach, cap_at, chart_arc, co, edge, equivalent, face_ring, flipped,
        floor, has_prefix, local_edge_curve, one, range, rename, retire_cap, rf, ring, roof, shift,
        topology,
    },
    mixed_ssi::{
        certify_level_graph_cone_section, exact_cone_line_subset, graph_local_moments,
        recover_cone_base, LevelGraphConeSection, LocalGraphMoments,
    },
    ops::{finish_with_splits, BooleanOpV2, BooleanResultV2},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::{PI, TAU},
};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};
type R<T> = Result<T, BrepV2Error>;
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "level_graph_cone_boolean",
        reason: reason.into(),
    }
}
fn wall(b: &BrepBodyV2) -> R<&Face> {
    one(&b.faces, |f| matches!(f.surface, Surface3D::Cone { .. }))
}
fn normalize_circle(s: LevelGraphConeSection) -> R<(f64, [f64; 2], f64)> {
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = s.graph_pcurve
    else {
        return Err(err("missing circle chart"));
    };
    if reversed || angles != range(0., TAU) {
        return Err(err("bad circle chart"));
    }
    Ok((s.height, center, radius))
}
fn cap_any(b: &BrepBodyV2, z: f64) -> R<&Face> {
    one(
        &b.faces,
        |f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal.z.abs()==1.&&frame.origin.z==z),
    )
}
fn segment(
    id: BodyId,
    pose: RigidPlacement,
    s: &LevelGraphConeSection,
    upper: bool,
) -> R<BrepBodyV2> {
    let [x, y] = s.center;
    let a = s.apex_height;
    let h = s.height;
    let r = s.radius;
    let axial = add(a, -h).ok_or_else(|| err("inexact cone axial position"))?;
    let (low, high, rl, rh, v0, v1) = if upper {
        (h, a, r, 0., 0., axial)
    } else {
        (0., h, s.base_radius, r, axial, a)
    };
    let point = |r, z| {
        Ok::<_, BrepV2Error>(Vec3::new(
            add(x, r).ok_or_else(|| err("inexact cone rim"))?,
            y,
            z,
        ))
    };
    let up = |z| Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    };
    let domain = |a, b, c, d| SurfaceDomain {
        u: range(a, b),
        v: range(c, d),
    };
    let uv = |start, end| PCurve2D::Line {
        start,
        end,
        domain: range(0., 1.),
    };
    let mut b = primitives::Builder::new(id, pose)?;
    let top = b.vertex(point(rh, high)?);
    let bottom = b.vertex(point(rl, low)?);
    let seam = b.line(top, bottom);
    let lower = b.edge(
        bottom,
        bottom,
        Curve3D::Circle {
            frame: up(low),
            radius: rl,
        },
        range(0., TAU),
    );
    let upper_rim = if upper {
        None
    } else {
        Some(b.edge(
            top,
            top,
            Curve3D::Circle {
                frame: up(high),
                radius: rh,
            },
            range(0., TAU),
        ))
    };
    let mut ring = vec![];
    if let Some(e) = upper_rim {
        ring.push((e, Reversed, uv([0., v0], [TAU, v0])));
    }
    ring.extend([
        (seam, Forward, uv([TAU, v0], [TAU, v1])),
        (lower, Forward, uv([TAU, v1], [0., v1])),
        (seam, Reversed, uv([0., v1], [0., v0])),
    ]);
    b.face(
        Surface3D::Cone {
            apex_frame: Plane {
                origin: Vec3::new(x, y, a),
                x_axis: Vec3::unit_x(),
                y_axis: -Vec3::unit_y(),
                normal: -Vec3::unit_z(),
            },
            semi_angle: s.semi_angle,
        },
        domain(0., TAU, v0, v1),
        Forward,
        ring,
    );
    b.face(
        Surface3D::Plane { frame: up(low) },
        domain(-rl, rl, -rl, rl),
        Reversed,
        [(lower, Reversed, chart_arc([0., 0.], rl, Reversed))],
    );
    if let Some(e) = upper_rim {
        b.face(
            Surface3D::Plane { frame: up(high) },
            domain(-rh, rh, -rh, rh),
            Forward,
            [(e, Forward, chart_arc([0., 0.], rh, Forward))],
        );
    }
    b.finish()
}
fn reverse_wall(b: &mut BrepBodyV2) -> R<()> {
    let f = wall(b)?.clone();
    let id = f.outer_loop.ok_or_else(|| err("missing cone wall loop"))?;
    b.faces
        .iter_mut()
        .find(|x| x.id == f.id)
        .ok_or_else(|| err("missing cone face"))?
        .orientation = Reversed;
    let l = b
        .loops
        .iter_mut()
        .find(|x| x.id == id)
        .ok_or_else(|| err("missing wall trim"))?;
    l.coedges.reverse();
    for cid in &l.coedges {
        let c = b
            .coedges
            .iter_mut()
            .find(|c| &c.id == cid)
            .ok_or_else(|| err("missing wall coedge"))?;
        c.orientation = flipped(c.orientation);
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(err("nonlinear native wall chart"));
        };
        std::mem::swap(start, end);
    }
    Ok(())
}
fn generate(
    stock: &BrepBodyV2,
    id: BodyId,
    section: &LevelGraphConeSection,
    op: BooleanOpV2,
    prefix: &str,
) -> R<BrepBodyV2> {
    let h = section.height;
    let center = section.center;
    let (_, s) = roof(stock)?;
    let (_, cn, rn) = normalize_circle(section.clone())?;
    if op == BooleanOpV2::Intersection {
        let mut b = segment(id, stock.placement, section, false)?;
        rename(&mut b, prefix);
        let cap = cap_at(&b, h)?.clone();
        let loop_id = cap
            .outer_loop
            .ok_or_else(|| err("missing intersection circular top"))?;
        let l = ring(&b, &loop_id)?.clone();
        let f = b
            .faces
            .iter_mut()
            .find(|f| f.id == cap.id)
            .ok_or_else(|| err("missing top owner"))?;
        f.surface = Surface3D::NurbsSurface { surface: s.clone() };
        let [u, v] = cn;
        f.domain = SurfaceDomain {
            u: range(
                add(u, -rn).ok_or_else(|| err("inexact roof trim domain"))?,
                add(u, rn).ok_or_else(|| err("inexact roof trim domain"))?,
            ),
            v: range(
                add(v, -rn).ok_or_else(|| err("inexact roof trim domain"))?,
                add(v, rn).ok_or_else(|| err("inexact roof trim domain"))?,
            ),
        };
        let c = b
            .coedges
            .iter_mut()
            .find(|c| c.id == l.coedges[0])
            .ok_or_else(|| err("missing circular graph trim"))?;
        c.pcurve = chart_arc(cn, rn, Forward);
        return Ok(b);
    }
    let mut b = stock.clone();
    b.id = id.clone();
    if stock.id != id {
        // Reversed caller-order Union keeps the left tool BodyId, not the
        // stock namespace. Never reuse arbitrary old tool nested handles
        // for geometry copied from the other source.
        rename(&mut b, &format!("{prefix}stock:"));
    }
    let top = roof(&b)?.0.id.clone();
    if op == BooleanOpV2::Difference {
        let floor_id = floor(&b)?.id.clone();
        let mut c = segment(id, stock.placement, section, false)?;
        rename(&mut c, prefix);
        reverse_wall(&mut c)?;
        let lower = retire_cap(
            &mut c,
            0.,
            chart_arc(center, section.base_radius, Forward),
            Forward,
        )?;
        let upper = retire_cap(&mut c, h, chart_arc(cn, rn, Reversed), Reversed)?;
        attach(&mut b, &floor_id, lower)?;
        attach(&mut b, &top, upper)?;
        append_shell(&mut b, c);
    } else {
        let mut c = segment(id, stock.placement, section, true)?;
        rename(&mut c, prefix);
        let lower = retire_cap(&mut c, h, chart_arc(cn, rn, Reversed), Reversed)?;
        attach(&mut b, &top, lower)?;
        append_shell(&mut b, c);
    }
    Ok(b)
}
pub(in crate::brep::v2) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        &&b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Cone{..})).count()==1
        &&b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if s.control_points.iter().all(|p|p.weight==1.))).count()==1
        &&b.faces.iter().any(|f|matches!(f.surface,Surface3D::NurbsSurface{..})&&f.outer_loop.iter().chain(&f.inner_loops).any(|id|ring(b,id).ok().is_some_and(|l|l.coedges.iter().any(|cid|co(b,cid).ok().is_some_and(|c|matches!(c.pcurve,PCurve2D::Arc{..}))))))
}

pub(in crate::brep::v2) struct Proof {
    section: LevelGraphConeSection,
    op: BooleanOpV2,
    surface: crate::NurbsSurface,
    t: f64,
}
pub(in crate::brep::v2) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    let (f, s) = roof(b)?;
    let w = s
        .control_points
        .last()
        .ok_or_else(|| err("empty roof"))?
        .pos
        .x;
    let mut stock = sweep_extrude::create_heightfield_solid(
        BodyId("cone-proof-stock".into()),
        Plane::xy(),
        w,
        w,
        s,
        t,
    )?;
    let layout = wall(b)?;
    let Surface3D::Cone { apex_frame, .. } = layout.surface else {
        unreachable!()
    };
    let (op, l) = if f.inner_loops.is_empty() {
        (BooleanOpV2::Intersection, face_ring(b, f)?)
    } else {
        if f.inner_loops.len() != 1 {
            return Err(err("multiple cone cuts"));
        }
        (
            if layout.orientation == Reversed {
                BooleanOpV2::Difference
            } else {
                BooleanOpV2::Union
            },
            ring(b, &f.inner_loops[0])?,
        )
    };
    if l.coedges.len() != 1 {
        return Err(err("incomplete circle"));
    }
    let e = edge(b, &co(b, &l.coedges[0])?.edge)?;
    let Curve3D::Circle { frame, radius } = e.curve else {
        return Err(err("noncircle roof trim"));
    };
    let center = [frame.origin.x, frame.origin.y];
    let h = frame.origin.z;
    let a = apex_frame.origin.z;
    let base = recover_cone_base(radius, a, h)?;
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(center[0], center[1], 0.),
        ..Plane::xy()
    })?;
    let cone = primitives::create_cone(BodyId("cone-proof-tool".into()), pose, base, a)?;
    let mut section = certify_level_graph_cone_section(&stock, &roof(&stock)?.0.id, &cone, t)?;
    stock.placement = b.placement;
    section.placement = b.placement;
    if section.center != center || section.height != h || section.radius != radius {
        return Err(err("inexact recovered source cone"));
    }
    equivalent(
        &generate(&stock, b.id.clone(), &section, op, "certificate:")?,
        b,
    )?;
    Ok(Proof {
        section,
        op,
        surface: s.clone(),
        t,
    })
}
impl Proof {
    pub(in crate::brep::v2) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        let s = &self.section;
        let (stock, disk) = graph_local_moments(&self.surface, s.center, s.radius, self.t)?;
        let (r, r0, h, a) = (s.base_radius, s.radius, s.height, s.apex_height);
        let [x, y] = s.center;
        let cyl = PI * r0 * r0 * h;
        let fr = PI * h * (r * r + r * r0 + r0 * r0) / 3.;
        let zfr = PI * h * h * (r * r + 2. * r * r0 + 3. * r0 * r0) / 12.;
        let outer = fr - cyl;
        let i = LocalGraphMoments {
            volume: disk.volume + outer,
            first: disk.first + Vec3::new(x * outer, y * outer, zfr - cyl * h * 0.5),
        };
        let cone = PI * r * r * a / 3.;
        let out = match self.op {
            BooleanOpV2::Intersection => i,
            BooleanOpV2::Difference => LocalGraphMoments {
                volume: stock.volume - i.volume,
                first: stock.first - i.first,
            },
            BooleanOpV2::Union => LocalGraphMoments {
                volume: stock.volume - i.volume + cone,
                first: stock.first - i.first + Vec3::new(x, y, a * 0.25) * cone,
            },
        };
        if !out.volume.is_finite()
            || out.volume <= 128. * f64::EPSILON * (stock.volume + cone)
            || ![out.first.x, out.first.y, out.first.z]
                .iter()
                .all(|x| x.is_finite())
        {
            return Err(err("uncertifiable cone moments"));
        }
        let rotated = b.placement.world_vector(out.first * (1. / out.volume))?;
        Ok(measure::SolidMoments {
            volume: out.volume,
            centroid: measure::placed(
                b.placement.frame().origin,
                rotated,
                (r0.min(h) * 1e-6).min(1e-6),
            )?,
        })
    }
}
fn lineage(
    stock: &BrepBodyV2,
    tool: &BrepBodyV2,
    out: &BrepBodyV2,
    section: &LevelGraphConeSection,
    op: BooleanOpV2,
    prefix: &str,
    t: f64,
) -> R<BooleanResultV2> {
    use TopologyId as T;
    let mut preserved = vec![];
    let mut merged = vec![];
    let mut from = BTreeSet::new();
    let mut to = BTreeSet::new();
    let mut add_link = |a: TopologyRef, b: TopologyRef| -> R<()> {
        if !from.insert((a.body.clone(), a.entity.clone()))
            || !to.insert((b.body.clone(), b.entity.clone()))
        {
            return Err(err("ambiguous reused level-circle source/result handle"));
        }
        preserved.push(PreservedTopology { from: a, to: b });
        Ok(())
    };
    if op == BooleanOpV2::Difference {
        add_link(
            rf(stock, T::Body(stock.id.clone())),
            rf(out, T::Body(out.id.clone())),
        )?;
        add_link(
            rf(stock, T::Shell(stock.shells[0].id.clone())),
            rf(out, T::Shell(out.shells[0].id.clone())),
        )?;
    } else {
        merged.push(MergedTopology {
            from: vec![
                rf(stock, T::Body(stock.id.clone())),
                rf(tool, T::Body(tool.id.clone())),
            ],
            into: rf(out, T::Body(out.id.clone())),
        });
        merged.push(MergedTopology {
            from: vec![
                rf(stock, T::Shell(stock.shells[0].id.clone())),
                rf(tool, T::Shell(tool.shells[0].id.clone())),
            ],
            into: rf(out, T::Shell(out.shells[0].id.clone())),
        });
    }
    let mut tool_faces: BTreeMap<FaceId, FaceId> = BTreeMap::new();
    let source_wall = wall(tool)?;
    let target_wall = wall(out)?;
    tool_faces.insert(source_wall.id.clone(), target_wall.id.clone());
    add_link(
        rf(tool, T::Face(source_wall.id.clone())),
        rf(out, T::Face(target_wall.id.clone())),
    )?;
    if op == BooleanOpV2::Intersection {
        let a = roof(stock)?.0;
        let b = roof(out)?.0;
        add_link(
            rf(stock, T::Face(a.id.clone())),
            rf(out, T::Face(b.id.clone())),
        )?;
        let src = cap_any(tool, 0.)?;
        let dst = floor(out)?;
        tool_faces.insert(src.id.clone(), dst.id.clone());
        merged.push(MergedTopology {
            from: vec![
                rf(stock, T::Face(floor(stock)?.id.clone())),
                rf(tool, T::Face(src.id.clone())),
            ],
            into: rf(out, T::Face(dst.id.clone())),
        });
    } else {
        // Every stock outer boundary handle is kept verbatim by generate.
        // The roof/floor face may acquire one actual circular inner loop.
        let all_out = topology(out).into_iter().collect::<BTreeSet<_>>();
        for id in topology(stock) {
            let mut target = id.clone();
            if stock.id != out.id {
                let text = match &mut target {
                    T::Face(x) => &mut x.0,
                    T::Loop(x) => &mut x.0,
                    T::Coedge(x) => &mut x.0,
                    T::Edge(x) => &mut x.0,
                    T::Vertex(x) => &mut x.0,
                    _ => return Err(err("unexpected stock nested handle")),
                };
                text.insert_str(0, &format!("{prefix}stock:"));
            }
            if !all_out.contains(&target) {
                return Err(err("stock outside boundary identity lost"));
            }
            add_link(rf(stock, id), rf(out, target))?;
        }
    }
    for (a, z) in &tool_faces {
        let a = one(&tool.faces, |f| &f.id == a)?;
        let z = one(&out.faces, |f| &f.id == z)?;
        add_link(
            rf(tool, T::Loop(face_ring(tool, a)?.id.clone())),
            rf(out, T::Loop(face_ring(out, z)?.id.clone())),
        )?;
    }
    let d = Vec3::new(section.center[0], section.center[1], 0.);
    let mut tool_edges = BTreeMap::new();
    for a in &tool.edges {
        let translated = local_edge_curve(a, d)?;
        let mut found = None;
        for z in &out.edges {
            let matches = match (&translated, &z.curve) {
                (Curve3D::Circle { .. }, Curve3D::Circle { .. }) => {
                    matches!((&translated,&z.curve),(Curve3D::Circle{frame:f,radius:r},Curve3D::Circle{frame:g,radius:s}) if f.origin==g.origin && r==s && f.x_axis==g.x_axis && f.y_axis == -g.y_axis && f.normal == -g.normal)
                        && a.domain == z.domain
                }
                (Curve3D::Line { start, end }, Curve3D::Line { start: p, end: q }) => {
                    // Native seam stays on the same canonical cardinal
                    // generator and is only shortened at certified cuts.
                    p.z > q.z && exact_cone_line_subset(*start, *end, *p, *q)?
                }
                _ => false,
            };
            if matches {
                if found.replace(z).is_some() {
                    return Err(err("ambiguous exact cylinder edge descendant"));
                }
            }
        }
        if let Some(z) = found {
            tool_edges.insert(a.id.clone(), z.id.clone());
            add_link(
                rf(tool, T::Edge(a.id.clone())),
                rf(out, T::Edge(z.id.clone())),
            )?;
        }
    }
    for v in &tool.vertices {
        let p = shift(v.position, d)?;
        if let Some(z) = out.vertices.iter().find(|z| z.position == p) {
            add_link(
                rf(tool, T::Vertex(v.id.clone())),
                rf(out, T::Vertex(z.id.clone())),
            )?;
        }
    }
    for (a, z) in &tool_faces {
        let sf = one(&tool.faces, |f| &f.id == a)?;
        let df = one(&out.faces, |f| &f.id == z)?;
        for cid in &face_ring(tool, sf)?.coedges {
            let c = co(tool, cid)?;
            let Some(dst_edge) = tool_edges.get(&c.edge) else {
                continue;
            };
            let mut matches = vec![];
            for id in &face_ring(out, df)?.coedges {
                let d = co(out, id)?;
                if &d.edge != dst_edge {
                    continue;
                }
                // Distinguish the two real chart uses of the seam, even
                // when a material subtraction reverses the wall face.
                if let (
                    PCurve2D::Line {
                        start: a, end: b, ..
                    },
                    PCurve2D::Line {
                        start: x, end: y, ..
                    },
                ) = (&c.pcurve, &d.pcurve)
                {
                    if a[0] == b[0] && x[0] == y[0] && a[0] != x[0] {
                        continue;
                    }
                }
                matches.push(d);
            }
            if matches.len() > 1 {
                return Err(err("ambiguous directed cylinder use lineage"));
            }
            if let Some(d) = matches.first() {
                add_link(
                    rf(tool, T::Coedge(c.id.clone())),
                    rf(out, T::Coedge(d.id.clone())),
                )?;
            }
        }
    }
    finish_with_splits(stock, tool, vec![out.clone()], preserved, vec![], merged, t)
}
pub(in crate::brep::v2) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    t: f64,
) -> Option<R<BooleanResultV2>> {
    let graph = |b: &BrepBodyV2| {
        b.faces.len() == 6
            && b.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .count()
                == 1
    };
    let cone = |b: &BrepBodyV2| {
        b.faces.len() == 2
            && b.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Cone { .. }))
                .count()
                == 1
    };
    let (stock, tool) = if graph(left) && cone(right) {
        (left, right)
    } else if cone(left) && graph(right) && op != BooleanOpV2::Difference {
        (right, left)
    } else {
        return None;
    };
    let (f, _) = match roof(stock) {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    let section = match certify_level_graph_cone_section(stock, &f.id, tool, t) {
        Ok(v) => v,
        // This operation is an additional bounded admission. Preserve
        // existing disjoint/other certified Boolean fallbacks for shapes
        // that do not belong to this exact level-circle family.
        Err(
            BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. },
        ) => return None,
        Err(e) => return Some(Err(e)),
    };
    Some((|| {
        // Recheck the actual analytic source body against canonical native
        // circle/seam records. Nominal support/type labels alone do not
        // certify exact source topology.
        let canonical = primitives::create_cone(
            tool.id.clone(),
            tool.placement,
            section.base_radius,
            section.apex_height,
        )?;
        equivalent(&canonical, tool)?;
        let mut prefix = format!("level-cone:{}:{}:", left.id.0.len(), right.id.0.len());
        while has_prefix(stock, &prefix) || has_prefix(tool, &prefix) {
            prefix.push(':');
        }
        let out = generate(stock, left.id.clone(), &section, op, &prefix)?;
        super::super::validate::validate(&out, t)?;
        lineage(stock, tool, &out, &section, op, &prefix, t)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        boolean::ops::boolean_op,
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    use crate::{ControlPoint, NurbsSurface};
    const T: f64 = 1e-9;
    /// Independent exact Bernstein degree-elevation coefficients:
    /// 12A_i=[0,3,4,3,0], 12(A²)_i=[0,0,2,0,0].
    /// h=4+9 A B(7/16−A−B) => dyadic z poles.
    fn fixture() -> (BrepBodyV2, BrepBodyV2) {
        let z = [
            [8.; 5],
            [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
            [8., 2045. / 256., 479. / 64., 2045. / 256., 8.],
            [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
            [8.; 5],
        ];
        let cp = (0..5)
            .flat_map(|i| {
                (0..5).map(move |j| {
                    ControlPoint::new(Vec3::new(2. * i as f64, 2. * j as f64, z[i][j]), 1.)
                })
            })
            .collect();
        let k = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
        let s = NurbsSurface::new(4, 4, k.clone(), k, 5, 5, cp).unwrap();
        let stock = sweep_extrude::create_heightfield_solid(
            BodyId("nonradial-roof".into()),
            Plane::xy(),
            8.,
            8.,
            &s,
            T,
        )
        .unwrap();
        let tool = primitives::create_cone(
            BodyId("cutter".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(4., 4., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            3.,
            12.,
        )
        .unwrap();
        (stock, tool)
    }
    #[test]
    fn level_circle_closed_cone_graph_all_boolean_operations() {
        let (a, b) = fixture();
        let vi = 872306935. * PI / 25165824.;
        let vs = 10267. / 20.;
        for (op, want) in [
            (BooleanOpV2::Intersection, vi),
            (BooleanOpV2::Difference, vs - vi),
            (BooleanOpV2::Union, vs - vi + 36. * PI),
        ] {
            let result = boolean_op(&a, &b, op, T).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert_eq!(result.bodies.len(), 1);
            let body = &result.bodies[0];
            assert!(candidate(body));
            super::super::super::validate::validate(body, T).unwrap();
            let m = measure::volume_centroid(body, T).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert!((m.volume - want).abs() < 1e-9, "{op:?}: {m:?} vs {want}");
            assert!((m.centroid.x - 4.).abs() < 1e-10 && (m.centroid.y - 2. * 2.).abs() < 1e-10);
            let want_z = match op {
                BooleanOpV2::Intersection => 2.768581728668955,
                BooleanOpV2::Difference => 4.344943437425602,
                BooleanOpV2::Union => 4.0510417072848925,
            };
            assert!((m.centroid.z - want_z).abs() < 1e-9, "{op:?}: {m:?}");
            assert_eq!(body.shells[0].kind, ShellKind::Outer);
            let mut drift = body.clone();
            let f = drift
                .faces
                .iter_mut()
                .find(|f| matches!(f.surface, Surface3D::Cone { .. }))
                .unwrap();
            let Surface3D::Cone { semi_angle, .. } = &mut f.surface else {
                unreachable!()
            };
            *semi_angle = semi_angle.next_up();
            assert!(super::super::super::validate::validate(&drift, T).is_err());
            assert!(body.coedges.iter().all(|c| c.twin.is_some()));
            assert!(result
                .evolution
                .preserved
                .iter()
                .any(|p| p.from.body == a.id));
            assert!(result
                .evolution
                .preserved
                .iter()
                .any(|p| p.from.body == b.id));
            let mut bad = body.clone();
            let f = bad
                .faces
                .iter_mut()
                .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .unwrap();
            let Surface3D::NurbsSurface { surface } = &mut f.surface else {
                panic!()
            };
            surface.control_points[12].pos.z += 0.125;
            assert!(super::super::super::validate::validate(&bad, T).is_err());
        }
    }
    #[test]
    fn level_circle_actual_session_reverse_and_cold_history() {
        let (a, b) = fixture();
        for (l, r, op) in [
            (a.clone(), b.clone(), BooleanOpV2::Difference),
            (b.clone(), a.clone(), BooleanOpV2::Union),
            (b.clone(), a.clone(), BooleanOpV2::Intersection),
        ] {
            let mut s = KernelSessionV2::new("level-circle").unwrap();
            s.import_bodies_atomic_at(0, vec![l.clone(), r.clone()])
                .unwrap();
            s.execute(KernelCommandV2::Boolean {
                left: l.id.clone(),
                right: r.id.clone(),
                operation: op,
            })
            .unwrap_or_else(|e| panic!("{op:?}: {e}"));
            let id = EntityIdV2::from(&l.id);
            let peer = EntityIdV2::from(&r.id);
            let result = s.body(&id).unwrap().clone();
            assert!(s.body(&peer).is_err());
            if l.id == b.id {
                let old = topology(&l).into_iter().collect::<BTreeSet<_>>();
                assert!(topology(&result).into_iter().all(|id| !old.contains(&id)));
            }
            let checkpoint = s.export_checkpoint_json().unwrap();
            let mut cold =
                KernelSessionV2::import_checkpoint_json("cold-circle", &checkpoint).unwrap();
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &l);
            assert_eq!(cold.body(&peer).unwrap(), &r);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &result);
        }
        let mut far = b.clone();
        far.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(20., 20., 0.),
            ..Plane::xy()
        })
        .unwrap();
        let union = boolean_op(&a, &far, BooleanOpV2::Union, T).unwrap();
        assert_eq!(
            union.bodies.len(),
            2,
            "existing disjoint analytic/NURBS path must not be shadowed"
        );
    }
}
