//! Exact closed graph/cylinder Booleans for source-owned level circular
//! crossings. Retain the entire authored NURBS support, changing only its
//! actual circular trim. The analytic wall keeps native angular charts; no
//! rational/arctangent parameter approximation or mesh participates.
use super::super::*;
use super::{
    mixed_ssi::{
        certify_level_graph_cylinder_section, certify_level_support, graph_local_moments,
        LevelGraphCylinderSection, LocalGraphMoments,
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
const OP: &str = "level_graph_cylinder_boolean";
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
pub(super) fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
pub(super) fn add(a: f64, b: f64) -> Option<f64> {
    let z = a + b;
    let (l, s) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (z.is_finite() && s - (z - l) == 0.).then_some(z)
}
pub(super) fn shift(p: Vec3, d: Vec3) -> R<Vec3> {
    let bad = || err("nonrepresentable exact cylinder translation");
    Ok(Vec3::new(
        add(p.x, d.x).ok_or_else(bad)?,
        add(p.y, d.y).ok_or_else(bad)?,
        add(p.z, d.z).ok_or_else(bad)?,
    ))
}
pub(super) fn flipped(o: Orientation) -> Orientation {
    if o == Forward {
        Reversed
    } else {
        Forward
    }
}
pub(super) fn one<T>(xs: &[T], pred: impl Fn(&T) -> bool) -> R<&T> {
    let mut found = xs.iter().filter(|x| pred(x));
    let a = found
        .next()
        .ok_or_else(|| err("missing exact owned topology record"))?;
    if found.next().is_some() {
        return Err(err("ambiguous exact topology ownership"));
    }
    Ok(a)
}
pub(super) fn ring<'a>(b: &'a BrepBodyV2, id: &LoopId) -> R<&'a Loop> {
    one(&b.loops, |x| &x.id == id)
}
pub(super) fn co<'a>(b: &'a BrepBodyV2, id: &CoedgeId) -> R<&'a Coedge> {
    one(&b.coedges, |x| &x.id == id)
}
pub(super) fn edge<'a>(b: &'a BrepBodyV2, id: &EdgeId) -> R<&'a Edge> {
    one(&b.edges, |x| &x.id == id)
}
pub(super) fn face_ring<'a>(b: &'a BrepBodyV2, f: &Face) -> R<&'a Loop> {
    ring(
        b,
        f.outer_loop
            .as_ref()
            .ok_or_else(|| err("missing face outer trim"))?,
    )
}
pub(super) fn roof<'a>(b: &'a BrepBodyV2) -> R<(&'a Face, &'a crate::NurbsSurface)> {
    let f = one(&b.faces, |f| {
        matches!(f.surface, Surface3D::NurbsSurface { .. })
    })?;
    let Surface3D::NurbsSurface { surface } = &f.surface else {
        unreachable!()
    };
    Ok((f, surface))
}
fn wall(b: &BrepBodyV2) -> R<&Face> {
    one(&b.faces, |f| {
        matches!(f.surface, Surface3D::Cylinder { .. })
    })
}
pub(super) fn floor(b: &BrepBodyV2) -> R<&Face> {
    one(
        &b.faces,
        |f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z()&&frame.origin.z==0.&&f.orientation==Reversed),
    )
}
pub(super) fn cap_at(b: &BrepBodyV2, z: f64) -> R<&Face> {
    one(
        &b.faces,
        |f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z()&&frame.origin.z==z),
    )
}
pub(super) fn chart_arc(center: [f64; 2], radius: f64, orientation: Orientation) -> PCurve2D {
    PCurve2D::Arc {
        center,
        radius,
        angles: range(0., TAU),
        reversed: orientation == Reversed,
    }
}
fn normalize_circle(s: LevelGraphCylinderSection) -> R<(f64, [f64; 2], f64)> {
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = s.graph_pcurve
    else {
        return Err(err(
            "level section does not have exact angular graph circle",
        ));
    };
    if angles != range(0., TAU) || reversed {
        return Err(err("invalid level-circle chart"));
    }
    Ok((s.height, center, radius))
}
pub(super) fn rename(b: &mut BrepBodyV2, p: &str) {
    let n = |id: &mut String| id.insert_str(0, p);
    for x in &mut b.shells {
        n(&mut x.id.0);
        for f in &mut x.faces {
            n(&mut f.0);
        }
    }
    for x in &mut b.faces {
        n(&mut x.id.0);
        if let Some(a) = &mut x.outer_loop {
            n(&mut a.0);
        }
        for a in &mut x.inner_loops {
            n(&mut a.0);
        }
    }
    for x in &mut b.loops {
        n(&mut x.id.0);
        for c in &mut x.coedges {
            n(&mut c.0);
        }
    }
    for x in &mut b.coedges {
        n(&mut x.id.0);
        n(&mut x.edge.0);
        if let Some(t) = &mut x.twin {
            n(&mut t.0);
        }
    }
    for x in &mut b.edges {
        n(&mut x.id.0);
        n(&mut x.start.0);
        n(&mut x.end.0);
    }
    for x in &mut b.vertices {
        n(&mut x.id.0);
    }
}
pub(super) fn has_prefix(b: &BrepBodyV2, p: &str) -> bool {
    b.shells.iter().any(|x| x.id.0.starts_with(p))
        || b.faces.iter().any(|x| x.id.0.starts_with(p))
        || b.loops.iter().any(|x| x.id.0.starts_with(p))
        || b.coedges.iter().any(|x| x.id.0.starts_with(p))
        || b.edges.iter().any(|x| x.id.0.starts_with(p))
        || b.vertices.iter().any(|x| x.id.0.starts_with(p))
}
fn translated_cylinder(
    id: BodyId,
    pose: RigidPlacement,
    center: [f64; 2],
    r: f64,
    low: f64,
    high: f64,
) -> R<BrepBodyV2> {
    let h = add(high, -low).ok_or_else(|| err("inexact cylinder segment height"))?;
    let d = Vec3::new(center[0], center[1], low);
    let mut b = primitives::create_cylinder(id, pose, r, h)?;
    for v in &mut b.vertices {
        v.position = shift(v.position, d)?;
    }
    for e in &mut b.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = shift(*start, d)?;
                *end = shift(*end, d)?;
            }
            Curve3D::Circle { frame, .. } => frame.origin = shift(frame.origin, d)?,
            _ => return Err(err("unexpected analytic cylinder master")),
        }
    }
    for f in &mut b.faces {
        match &mut f.surface {
            Surface3D::Plane { frame } | Surface3D::Cylinder { frame, .. } => {
                frame.origin = shift(frame.origin, d)?
            }
            _ => return Err(err("unexpected analytic cylinder face")),
        }
    }
    Ok(b)
}
fn reverse_wall(b: &mut BrepBodyV2) -> R<()> {
    let f = wall(b)?.clone();
    let id = f
        .outer_loop
        .ok_or_else(|| err("missing cylinder wall loop"))?;
    b.faces
        .iter_mut()
        .find(|x| x.id == f.id)
        .ok_or_else(|| err("missing cylinder face"))?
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
/// Retire an internal analytic cap FACE, retaining its real circle,
/// coedge, loop and reciprocal wall twin. The loop is rebound to the
/// actual stock graph/floor owner by the caller, never duplicated.
pub(super) fn retire_cap(b: &mut BrepBodyV2, z: f64, pc: PCurve2D, orient: Orientation) -> R<LoopId> {
    let f = cap_at(b, z)?.clone();
    let l = face_ring(b, &f)?.clone();
    if l.coedges.len() != 1 || !f.inner_loops.is_empty() {
        return Err(err("cap is not one complete circular trim"));
    }
    let c = b
        .coedges
        .iter_mut()
        .find(|c| c.id == l.coedges[0])
        .ok_or_else(|| err("missing cap coedge"))?;
    c.orientation = orient;
    c.pcurve = pc;
    b.faces.retain(|x| x.id != f.id);
    b.shells[0].faces.retain(|x| x != &f.id);
    Ok(l.id)
}
pub(super) fn attach(b: &mut BrepBodyV2, id: &FaceId, l: LoopId) -> R<()> {
    b.faces
        .iter_mut()
        .find(|f| &f.id == id)
        .ok_or_else(|| err("missing actual hole owner"))?
        .inner_loops
        .push(l);
    Ok(())
}
pub(super) fn append_shell(b: &mut BrepBodyV2, c: BrepBodyV2) {
    b.shells[0].faces.extend(c.shells[0].faces.iter().cloned());
    b.faces.extend(c.faces);
    b.loops.extend(c.loops);
    b.coedges.extend(c.coedges);
    b.edges.extend(c.edges);
    b.vertices.extend(c.vertices);
}
/// Generic topology operation on the actual canonical positive height graph
/// and a certified level-circular interior cutter. No shape-specific stock
/// fixture or geometric replacement surface is generated here.
fn generate(
    stock: &BrepBodyV2,
    id: BodyId,
    section: &LevelGraphCylinderSection,
    op: BooleanOpV2,
    prefix: &str,
) -> R<BrepBodyV2> {
    let h = section.height;
    let center = section.center;
    let r = section.radius;
    let (_, s) = roof(stock)?;
    let (_, cn, rn) = normalize_circle(section.clone())?;
    if op == BooleanOpV2::Intersection {
        let mut b = translated_cylinder(id, stock.placement, center, r, 0., h)?;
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
        let mut c = translated_cylinder(id, stock.placement, center, r, 0., h)?;
        rename(&mut c, prefix);
        reverse_wall(&mut c)?;
        let lower = retire_cap(&mut c, 0., chart_arc(center, r, Forward), Forward)?;
        let upper = retire_cap(&mut c, h, chart_arc(cn, rn, Reversed), Reversed)?;
        attach(&mut b, &floor_id, lower)?;
        attach(&mut b, &top, upper)?;
        append_shell(&mut b, c);
    } else {
        let mut c = translated_cylinder(id, stock.placement, center, r, h, section.cylinder_top)?;
        rename(&mut c, prefix);
        let lower = retire_cap(&mut c, h, chart_arc(cn, rn, Reversed), Reversed)?;
        attach(&mut b, &top, lower)?;
        append_shell(&mut b, c);
    }
    Ok(b)
}
// Exact geometric equivalence independent of labels/array ordering; every
// actual directed trim, including closed-circle loops and periodic seam
// pairs, must be that of the reconstructed supported shell. Public
// validation additionally checks full Links and topo_invariants first.
pub(super) fn equivalent(expected: &BrepBodyV2, actual: &BrepBodyV2) -> R<()> {
    let bad = || {
        err("persisted topology or exact surface/trim differs from certified level-circle shell")
    };
    if [
        expected.faces.len(),
        expected.loops.len(),
        expected.coedges.len(),
        expected.edges.len(),
        expected.vertices.len(),
        expected.shells.len(),
    ] != [
        actual.faces.len(),
        actual.loops.len(),
        actual.coedges.len(),
        actual.edges.len(),
        actual.vertices.len(),
        actual.shells.len(),
    ] || actual.shells[0].kind != ShellKind::Outer
    {
        return Err(bad());
    }
    let mut vm = BTreeMap::new();
    for v in &expected.vertices {
        vm.insert(
            &v.id,
            &one(&actual.vertices, |w| w.position == v.position)?.id,
        );
    }
    let mut em = BTreeMap::new();
    for e in &expected.edges {
        let a = one(&actual.edges, |a| {
            &a.start == vm[&e.start]
                && &a.end == vm[&e.end]
                && a.curve == e.curve
                && a.domain == e.domain
        })?;
        em.insert(&e.id, &a.id);
    }
    let match_loop = |l: &Loop, a: &Loop| -> R<bool> {
        if l.coedges.len() != a.coedges.len() {
            return Ok(false);
        }
        let lc = l
            .coedges
            .iter()
            .map(|id| co(expected, id))
            .collect::<R<Vec<_>>>()?;
        let ac = a
            .coedges
            .iter()
            .map(|id| co(actual, id))
            .collect::<R<Vec<_>>>()?;
        Ok((0..lc.len()).any(|k| {
            lc.iter().enumerate().all(|(i, c)| {
                let a = ac[(i + k) % ac.len()];
                &a.edge == em[&c.edge] && a.orientation == c.orientation && a.pcurve == c.pcurve
            })
        }))
    };
    for f in &expected.faces {
        let a = one(&actual.faces, |a| {
            a.surface == f.surface
                && a.domain == f.domain
                && a.orientation == f.orientation
                && a.inner_loops.len() == f.inner_loops.len()
        })?;
        if !match_loop(face_ring(expected, f)?, face_ring(actual, a)?)? {
            return Err(bad());
        }
        for l in &f.inner_loops {
            let l = ring(expected, l)?;
            let mut count = 0;
            for al in &a.inner_loops {
                if match_loop(l, ring(actual, al)?)? {
                    count += 1;
                }
            }
            if count != 1 {
                return Err(bad());
            }
        }
    }
    Ok(())
}
pub(in crate::brep::v2) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        &&b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Cylinder{..})).count()==1
        &&b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if s.control_points.iter().all(|p|p.weight==1.))).count()==1
        &&b.faces.iter().any(|f|matches!(f.surface,Surface3D::NurbsSurface{..})&&f.outer_loop.iter().chain(&f.inner_loops).any(|id|ring(b,id).ok().is_some_and(|l|l.coedges.iter().any(|cid|co(b,cid).ok().is_some_and(|c|matches!(c.pcurve,PCurve2D::Arc{..}))))))
}
pub(in crate::brep::v2) struct Proof {
    section: LevelGraphCylinderSection,
    op: BooleanOpV2,
    surface: crate::NurbsSurface,
}
pub(in crate::brep::v2) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    let (f, s) = roof(b)?;
    let w = s
        .control_points
        .last()
        .ok_or_else(|| err("empty roof net"))?
        .pos
        .x;
    let stock =
        sweep_extrude::create_heightfield_solid(b.id.clone(), b.placement.frame(), w, w, s, t)?;
    let layout = wall(b)?;
    let Surface3D::Cylinder {
        frame: _,
        radius: _,
    } = layout.surface
    else {
        unreachable!()
    };
    let (op, cut_loop) = if f.inner_loops.is_empty() {
        (BooleanOpV2::Intersection, face_ring(b, f)?)
    } else {
        if f.inner_loops.len() != 1 {
            return Err(err("requires one circular roof cut"));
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
    if cut_loop.coedges.len() != 1 {
        return Err(err("level cut is not complete circular roof trim"));
    }
    let c = co(b, &cut_loop.coedges[0])?;
    let e = edge(b, &c.edge)?;
    let Curve3D::Circle { frame, radius } = e.curve else {
        return Err(err("roof cut is not analytic circle master"));
    };
    let center = [frame.origin.x, frame.origin.y];
    let (h, cn, rn) = certify_level_support(s, center, radius, t)?;
    if frame
        != (Plane {
            origin: Vec3::new(center[0], center[1], h),
            ..Plane::xy()
        })
        || e.domain != range(0., TAU)
        || c.pcurve
            != chart_arc(
                cn,
                rn,
                if op == BooleanOpV2::Intersection {
                    Forward
                } else {
                    Reversed
                },
            )
    {
        return Err(err(
            "roof circle master/chart/height differs from exact level section",
        ));
    }
    let cylinder_top = if op == BooleanOpV2::Union {
        let Surface3D::Cylinder { frame, .. } = layout.surface else {
            unreachable!()
        };
        add(frame.origin.z, layout.domain.v.max).ok_or_else(|| err("inexact upper cap height"))?
    } else {
        h
    };
    if op == BooleanOpV2::Union && s.control_points.iter().any(|c| c.pos.z >= cylinder_top - t) {
        return Err(err("union cylinder top fails complete roof separation"));
    }
    let section = LevelGraphCylinderSection {
        graph_owner: TopologyRef {
            body: stock.id.clone(),
            entity: TopologyId::Face(roof(&stock)?.0.id.clone()),
        },
        cylinder_owner: TopologyRef {
            body: b.id.clone(),
            entity: TopologyId::Face(layout.id.clone()),
        },
        placement: stock.placement,
        master: e.curve.clone(),
        graph_pcurve: chart_arc(cn, rn, Forward),
        cylinder_pcurve: PCurve2D::Line {
            start: [0., h],
            end: [TAU, h],
            domain: range(0., TAU),
        },
        center,
        radius,
        height: h,
        cylinder_top,
    };
    let expected = generate(&stock, b.id.clone(), &section, op, "certificate:")?;
    equivalent(&expected, b)?;
    // The circular UV disk is strictly interior. The graph is globally
    // injective in XY, its positive heights avoid the floor, and on the
    // entire circular seam its exact height equals the analytic wall
    // bound. The material is thus the true disk-under-graph (I), rectangle
    // minus disk-under-graph (D), or that material plus the over-height
    // cylinder (U), with no crossings except the owned circular boundary.
    Ok(Proof {
        section,
        op,
        surface: s.clone(),
    })
}
impl Proof {
    pub(in crate::brep::v2) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        let (stock, disk) = graph_local_moments(
            &self.surface,
            self.section.center,
            self.section.radius,
            1e-9,
        )?;
        let minus = |a: LocalGraphMoments, d: LocalGraphMoments| LocalGraphMoments {
            volume: a.volume - d.volume,
            first: a.first - d.first,
        };
        let mut result = match self.op {
            BooleanOpV2::Intersection => disk,
            BooleanOpV2::Difference | BooleanOpV2::Union => minus(stock, disk),
        };
        let h = self.section.cylinder_top;
        let r = self.section.radius;
        let [x, y] = self.section.center;
        if self.op == BooleanOpV2::Union {
            let v = PI * r * r * h;
            result.volume += v;
            result.first = result.first + Vec3::new(x, y, h * 0.5) * v;
        }
        if !result.volume.is_finite() || result.volume <= 0. {
            return Err(err("invalid level-circle solid moments"));
        }
        let rotated = b
            .placement
            .world_vector(result.first * (1. / result.volume))?;
        let budget = (r.min(self.section.height) * 1e-6).min(1e-6);
        Ok(measure::SolidMoments {
            volume: result.volume,
            centroid: measure::placed(b.placement.frame().origin, rotated, budget)?,
        })
    }
}
pub(super) fn rf(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}
pub(super) fn topology(b: &BrepBodyV2) -> Vec<TopologyId> {
    use TopologyId as T;
    b.faces
        .iter()
        .map(|x| T::Face(x.id.clone()))
        .chain(b.loops.iter().map(|x| T::Loop(x.id.clone())))
        .chain(b.coedges.iter().map(|x| T::Coedge(x.id.clone())))
        .chain(b.edges.iter().map(|x| T::Edge(x.id.clone())))
        .chain(b.vertices.iter().map(|x| T::Vertex(x.id.clone())))
        .collect()
}
pub(super) fn local_edge_curve(e: &Edge, d: Vec3) -> R<Curve3D> {
    Ok(match e.curve {
        Curve3D::Line { start, end } => Curve3D::Line {
            start: shift(start, d)?,
            end: shift(end, d)?,
        },
        Curve3D::Circle { mut frame, radius } => {
            frame.origin = shift(frame.origin, d)?;
            Curve3D::Circle { frame, radius }
        }
        _ => return Err(err("unexpected exact cylinder topology")),
    })
}
fn lineage(
    stock: &BrepBodyV2,
    tool: &BrepBodyV2,
    out: &BrepBodyV2,
    section: &LevelGraphCylinderSection,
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
        let src = cap_at(tool, 0.)?;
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
        if op == BooleanOpV2::Union {
            let src = cap_at(tool, section.cylinder_top)?;
            let dst = cap_at(out, section.cylinder_top)?;
            tool_faces.insert(src.id.clone(), dst.id.clone());
            add_link(
                rf(tool, T::Face(src.id.clone())),
                rf(out, T::Face(dst.id.clone())),
            )?;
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
                    translated == z.curve && a.domain == z.domain
                }
                (Curve3D::Line { start, end }, Curve3D::Line { start: p, end: q }) => {
                    // Native seam stays on the same canonical cardinal
                    // generator and is only shortened at certified cuts.
                    p.x == start.x
                        && p.y == start.y
                        && q.x == start.x
                        && q.y == start.y
                        && p.z >= start.z
                        && q.z <= end.z
                        && p.z < q.z
                        && q.x == end.x
                        && q.y == end.y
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
    let cylinder = |b: &BrepBodyV2| {
        b.faces.len() == 3
            && b.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
                .count()
                == 1
    };
    let (stock, tool) = if graph(left) && cylinder(right) {
        (left, right)
    } else if cylinder(left) && graph(right) && op != BooleanOpV2::Difference {
        (right, left)
    } else {
        return None;
    };
    let (f, _) = match roof(stock) {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    let section = match certify_level_graph_cylinder_section(stock, &f.id, tool, t) {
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
        let canonical = primitives::create_cylinder(
            tool.id.clone(),
            tool.placement,
            section.radius,
            section.cylinder_top,
        )?;
        equivalent(&canonical, tool)?;
        let mut prefix = format!("level-circle:{}:{}:", left.id.0.len(), right.id.0.len());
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
        let a = [0, 3, 4, 3, 0];
        let b = [0, 0, 2, 0, 0];
        let cp = (0..5)
            .flat_map(|i| {
                (0..5).map(move |j| {
                    let n = 7 * a[i] * a[j] - 16 * (b[i] * a[j] + a[i] * b[j]);
                    ControlPoint::new(
                        Vec3::new(2. * i as f64, 2. * j as f64, 4. + f64::from(n) / 256.),
                        1.,
                    )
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
        let tool = primitives::create_cylinder(
            BodyId("cutter".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(4., 4., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            2.,
            6.,
        )
        .unwrap();
        (stock, tool)
    }
    #[test]
    fn level_circle_exact_nonradial_section_and_integrals() {
        let (a, b) = fixture();
        let (f, s) = roof(&a).unwrap();
        let proof = certify_level_graph_cylinder_section(&a, &f.id, &b, T).unwrap();
        assert_eq!(
            (proof.center, proof.radius, proof.height),
            ([4., 4.], 2., 4.)
        );
        assert!(
            matches!(proof.master,Curve3D::Circle{frame,radius} if frame.origin==Vec3::new(4.,4.,4.)&&radius==2.)
        );
        // Two equal-distance points off the circular seam yield different
        // heights, proving the stock is not merely a coaxial radial support.
        assert!((s.evaluate(0.8125, 0.5).z - s.evaluate(0.6875, 0.75).z).abs() > 1e-6);
        let (stock, disk) = graph_local_moments(s, [4., 4.], 2., T).unwrap();
        assert!((stock.volume - 1283. / 5.).abs() < 1e-10);
        assert!((disk.volume - 522173. * PI / 32768.).abs() < 1e-10);
        let mut bad = s.clone();
        bad.control_points[12].pos.z += 0.125;
        assert!(certify_level_support(&bad, [4., 4.], 2., T).is_err());
        assert!(certify_level_support(s, [4., 4.], 1., T).is_err());
    }
    #[test]
    fn level_circle_closed_cylinder_graph_all_boolean_operations() {
        let (a, b) = fixture();
        let vi = 522173. * PI / 32768.;
        let vs = 1283. / 5.;
        for (op, want) in [
            (BooleanOpV2::Intersection, vi),
            (BooleanOpV2::Difference, vs - vi),
            (BooleanOpV2::Union, vs - vi + 24. * PI),
        ] {
            let result = boolean_op(&a, &b, op, T).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert_eq!(result.bodies.len(), 1);
            let body = &result.bodies[0];
            assert!(candidate(body));
            super::super::super::validate::validate(body, T).unwrap();
            let m = measure::volume_centroid(body, T).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert!((m.volume - want).abs() < 1e-9, "{op:?}: {m:?} vs {want}");
            assert!((m.centroid.x - 4.).abs() < 1e-10 && (m.centroid.y - 2. * 2.).abs() < 1e-10);
            assert_eq!(body.shells[0].kind, ShellKind::Outer);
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
