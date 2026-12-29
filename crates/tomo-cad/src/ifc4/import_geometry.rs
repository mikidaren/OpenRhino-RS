//! Strict inverse for bounded authored IFC4 Body geometry. No proximity
//! welding or tessellation, and row-derived IDs are new native identities.
use super::read_spf::{SpfDocument, SpfValue as V};
use super::{Ifc4Error, Ifc4GeometryKind};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::{
        classify::CertifiedSolid,
        stitch::{stitch_selected_shell, StitchFace, StitchRail, StitchUse, StitchVertex},
    },
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    *,
};
type R<T> = Result<T, Ifc4Error>;
const T: f64 = 1e-9;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn bad() -> Ifc4Error {
    Ifc4Error::Invalid("invalid IFC Body geometry or contradictory ownership")
}
fn unsupported() -> Ifc4Error {
    Ifc4Error::Unsupported("unproved IFC Body geometry")
}
fn row<'a>(d: &'a SpfDocument, i: usize, k: &str, n: usize, c: &mut BTreeSet<usize>) -> R<&'a [V]> {
    let r = d.rows.get(&i).ok_or_else(bad)?;
    if r.keyword != k || r.args.len() != n {
        return Err(bad());
    }
    c.insert(i);
    Ok(&r.args)
}
fn rf(v: &V) -> R<usize> {
    if let V::Ref(i) = v {
        Ok(*i)
    } else {
        Err(bad())
    }
}
fn list(v: &V) -> R<&[V]> {
    if let V::List(a) = v {
        Ok(a)
    } else {
        Err(bad())
    }
}
fn one(v: &V) -> R<usize> {
    let [a] = list(v)? else {
        return Err(unsupported());
    };
    rf(a)
}
fn is_enum(v: &V, name: &str) -> bool {
    matches!(v,V::Enum(s) if s==name)
}
fn is_str(v: &V, name: &str) -> bool {
    matches!(v,V::String(s) if s==name)
}
fn num(v: &V) -> R<f64> {
    let x = match v {
        V::Real(x) => *x,
        V::Integer(i) if i.unsigned_abs() <= 1u64 << 53 => *i as f64,
        _ => return Err(bad()),
    };
    if x.is_finite() {
        Ok(if x == 0. { 0. } else { x })
    } else {
        Err(bad())
    }
}
fn coords<const N: usize>(
    d: &SpfDocument,
    i: usize,
    k: &str,
    c: &mut BTreeSet<usize>,
) -> R<[f64; N]> {
    let a = row(d, i, k, 1, c)?;
    let a = list(&a[0])?;
    if a.len() != N {
        return Err(bad());
    }
    let mut out = [0.; N];
    for (j, v) in a.iter().enumerate() {
        out[j] = num(v)?;
    }
    Ok(out)
}
fn vec3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn range(xs: impl Iterator<Item = f64>) -> ParameterRange {
    let mut r = ParameterRange {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
    };
    for x in xs {
        r.min = r.min.min(x);
        r.max = r.max.max(x);
    }
    r
}
fn canonical_axis3(d: &SpfDocument, i: usize, c: &mut BTreeSet<usize>) -> R<()> {
    let a = row(d, i, "IFCAXIS2PLACEMENT3D", 3, c)?;
    if coords::<3>(d, rf(&a[0])?, "IFCCARTESIANPOINT", c)? != [0., 0., 0.]
        || coords::<3>(d, rf(&a[1])?, "IFCDIRECTION", c)? != [0., 0., 1.]
        || coords::<3>(d, rf(&a[2])?, "IFCDIRECTION", c)? != [1., 0., 0.]
    {
        return Err(unsupported());
    }
    Ok(())
}
fn canonical_axis2(d: &SpfDocument, i: usize, c: &mut BTreeSet<usize>) -> R<()> {
    let a = row(d, i, "IFCAXIS2PLACEMENT2D", 2, c)?;
    if coords::<2>(d, rf(&a[0])?, "IFCCARTESIANPOINT", c)? != [0., 0.]
        || coords::<2>(d, rf(&a[1])?, "IFCDIRECTION", c)? != [1., 0.]
    {
        return Err(unsupported());
    }
    Ok(())
}
fn swept(
    d: &SpfDocument,
    i: usize,
    frame: Plane,
    id: BodyId,
    c: &mut BTreeSet<usize>,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    let a = row(d, i, "IFCEXTRUDEDAREASOLID", 4, c)?;
    canonical_axis3(d, rf(&a[1])?, c)?;
    if coords::<3>(d, rf(&a[2])?, "IFCDIRECTION", c)? != [0., 0., 1.] {
        return Err(unsupported());
    }
    let h = num(&a[3])?;
    if h <= T {
        return Err(bad());
    }
    let profile = rf(&a[0])?;
    let kind = d.rows.get(&profile).ok_or_else(bad)?.keyword.as_str();
    let pose = RigidPlacement::try_from(frame).map_err(|_| bad())?;
    if kind == "IFCCIRCLEPROFILEDEF" {
        let p = row(d, profile, kind, 4, c)?;
        if !is_enum(&p[0], "AREA") || !matches!(p[1], V::Null) {
            return Err(unsupported());
        }
        canonical_axis2(d, rf(&p[2])?, c)?;
        let r = num(&p[3])?;
        let b = primitives::create_cylinder(id, pose, r, h).map_err(|_| unsupported())?;
        CertifiedSolid::from_body(&b, T).map_err(|_| unsupported())?;
        return Ok((b, Ifc4GeometryKind::ExtrudedCircle));
    }
    if kind == "IFCRECTANGLEPROFILEDEF" {
        let p = row(d, profile, kind, 5, c)?;
        if !is_enum(&p[0], "AREA") || !matches!(p[1], V::Null) {
            return Err(unsupported());
        }
        canonical_axis2(d, rf(&p[2])?, c)?;
        let x = num(&p[3])?;
        let y = num(&p[4])?;
        if x <= T || y <= T || x * 0.5 * 2. != x || y * 0.5 * 2. != y {
            return Err(unsupported());
        }
        let (x, y) = (0.5 * x, 0.5 * y);
        let points = [[-x, -y], [x, -y], [x, y], [-x, y]];
        let mut b = create_extrude_profile(
            id,
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..4)
                    .map(|j| ProfileSegment::Line {
                        start: points[j],
                        end: points[(j + 1) % 4],
                    })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., h),
            T,
        )
        .map_err(|_| unsupported())?;
        b.placement = pose;
        CertifiedSolid::from_body(&b, T).map_err(|_| unsupported())?;
        return Ok((b, Ifc4GeometryKind::ExtrudedRectangle));
    }
    Err(unsupported())
}
fn faceted(
    d: &SpfDocument,
    i: usize,
    frame: Plane,
    id: BodyId,
    c: &mut BTreeSet<usize>,
) -> R<BrepBodyV2> {
    let a = row(d, i, "IFCFACETEDBREP", 1, c)?;
    let s = row(d, rf(&a[0])?, "IFCCLOSEDSHELL", 1, c)?;
    let fs = list(&s[0])?;
    if !(4..=128).contains(&fs.len()) {
        return Err(Ifc4Error::ResourceLimit);
    }
    let mut fragments = vec![];
    let mut owned = BTreeSet::new();
    let mut points = BTreeMap::new();
    let mut uses = 0usize;
    for f in fs {
        let f = rf(f)?;
        if !owned.insert(f) {
            return Err(bad());
        }
        let a = row(d, f, "IFCFACE", 1, c)?;
        let bound = one(&a[0])?;
        if !owned.insert(bound) {
            return Err(bad());
        }
        let a = row(d, bound, "IFCFACEOUTERBOUND", 2, c)?;
        let flip = if is_enum(&a[1], "T") {
            false
        } else if is_enum(&a[1], "F") {
            true
        } else {
            return Err(bad());
        };
        let lp = rf(&a[0])?;
        if !owned.insert(lp) {
            return Err(bad());
        }
        let a = row(d, lp, "IFCPOLYLOOP", 1, c)?;
        let ps = list(&a[0])?;
        if ps.len() < 3 {
            return Err(bad());
        }
        uses = uses
            .checked_add(ps.len())
            .filter(|n| *n <= 768)
            .ok_or(Ifc4Error::ResourceLimit)?;
        let mut ring = vec![];
        let mut seen = BTreeSet::new();
        for p in ps {
            let p = rf(p)?;
            if !seen.insert(p) {
                return Err(bad());
            }
            let q = coords::<3>(d, p, "IFCCARTESIANPOINT", c)?;
            points.insert(p, q);
            if points.len() > 128 {
                return Err(Ifc4Error::ResourceLimit);
            }
            ring.push((p, q));
        }
        if flip {
            ring.reverse();
        }
        // Cardinal plane chart: every coordinate is exactly a supplied point
        // component. Origin lies at the support constant, plane axes are unit.
        let mut ax = (0..3).filter(|&k| ring.iter().all(|(_, v)| v[k] == ring[0].1[k]));
        let k = ax.next().ok_or_else(unsupported)?;
        if ax.next().is_some() {
            return Err(unsupported());
        }
        let u = (k + 1) % 3;
        let v = (k + 2) % 3;
        let mut origin = [0.; 3];
        origin[k] = ring[0].1[k];
        let mut x = [0.; 3];
        x[u] = 1.;
        let mut y = [0.; 3];
        y[v] = 1.;
        let mut n = [0.; 3];
        n[k] = 1.;
        let plane = Plane {
            origin: vec3(origin),
            x_axis: vec3(x),
            y_axis: vec3(y),
            normal: vec3(n),
        };
        let uv = |p: [f64; 3]| [p[u], p[v]];
        // Translation-free area candidate selects sense, later exact
        // native stitching/orthogonal or convex certificates must prove it.
        let area = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.1[u] * b.1[v] - b.1[u] * a.1[v])
            .sum::<f64>();
        if !area.is_finite() || area == 0. {
            return Err(unsupported());
        }
        let orientation = if area > 0. {
            Orientation::Forward
        } else {
            Orientation::Reversed
        };
        let vertex = |(p, q): (usize, [f64; 3])| StitchVertex {
            key: format!("ifc-point-{p:09}"),
            position: vec3(q),
            sources: vec![],
        };
        let boundary = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&a, &b)| {
                let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
                StitchUse {
                    rail: StitchRail {
                        key: format!("ifc-edge-{:09}-{:09}", lo.0, hi.0),
                        start: vertex(lo),
                        end: vertex(hi),
                        curve: Curve3D::Line {
                            start: vec3(lo.1),
                            end: vec3(hi.1),
                        },
                        domain: UNIT,
                        sources: vec![],
                    },
                    orientation: if a.0 < b.0 {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    },
                    pcurve: PCurve2D::Line {
                        start: uv(a.1),
                        end: uv(b.1),
                        domain: UNIT,
                    },
                    sources: vec![],
                }
            })
            .collect();
        fragments.push(StitchFace {
            key: format!("ifc-face-{f:09}"),
            surface: Surface3D::Plane { frame: plane },
            domain: SurfaceDomain {
                u: range(ring.iter().map(|p| p.1[u])),
                v: range(ring.iter().map(|p| p.1[v])),
            },
            orientation,
            boundary,
            sources: vec![],
            loop_sources: vec![],
        });
    }
    let pose = RigidPlacement::try_from(frame).map_err(|_| bad())?;
    let b = stitch_selected_shell(id, pose, &fragments, T)
        .map_err(|_| unsupported())?
        .body;
    if CertifiedSolid::from_body(&b, T).is_err() {
        // Verify actual stitched loop ownership and exact rank-cell material
        // certificate, rather than filling from the polyloop vertex hull.
        let vertices: BTreeMap<_, _> = b
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| (&v.id, i))
            .collect();
        let mut polygons = vec![];
        for f in &b.shells[0].faces {
            let f = b.faces.iter().find(|x| &x.id == f).ok_or_else(bad)?;
            let l = b
                .loops
                .iter()
                .find(|l| Some(&l.id) == f.outer_loop.as_ref())
                .ok_or_else(bad)?;
            let mut ring = vec![];
            for cid in &l.coedges {
                let c = b.coedges.iter().find(|c| &c.id == cid).ok_or_else(bad)?;
                let e = b.edges.iter().find(|e| e.id == c.edge).ok_or_else(bad)?;
                ring.push(
                    *vertices
                        .get(if c.orientation == Orientation::Forward {
                            &e.start
                        } else {
                            &e.end
                        })
                        .ok_or_else(bad)?,
                );
            }
            polygons.push(ring);
        }
        super::orthogonal::certify(&b, &polygons)?;
    }
    validate::validate(&b, T).map_err(|_| unsupported())?;
    Ok(b)
}
// Full workbench plane/line shell reconstruction: keep the IFC shared
// point rows, ordered outer and inner loops and opposite coedge twins.
// The native validator proves the resulting shell and closed material.
fn faceted_workbench(
    d: &SpfDocument,
    i: usize,
    frame: Plane,
    id: BodyId,
    c: &mut BTreeSet<usize>,
    factor: f64,
) -> R<BrepBodyV2> {
    let a = row(d, i, "IFCFACETEDBREP", 1, c)?;
    let a = row(d, rf(&a[0])?, "IFCCLOSEDSHELL", 1, c)?;
    let fs = list(&a[0])?;
    if fs.len() < 4 || fs.len() > 4096 {
        return Err(Ifc4Error::ResourceLimit);
    }
    let mut body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(frame).map_err(|_| bad())?,
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let mut points = BTreeMap::<usize, Vec3>::new();
    let mut edges = BTreeMap::<(usize, usize), Vec<usize>>::new();
    let mut owned = BTreeSet::new();
    for f in fs {
        let f = rf(f)?;
        if !owned.insert(f) {
            return Err(bad());
        }
        let a = row(d, f, "IFCFACE", 1, c)?;
        let mut outer = None;
        let mut inner = Vec::new();
        for v in list(&a[0])? {
            let k = rf(v)?;
            if !owned.insert(k) {
                return Err(bad());
            }
            let kw = d.rows.get(&k).ok_or_else(bad)?.keyword.as_str();
            if kw != "IFCFACEOUTERBOUND" && kw != "IFCFACEBOUND" {
                return Err(bad());
            }
            let a = row(d, k, kw, 2, c)?;
            let p = rf(&a[0])?;
            if !owned.insert(p) {
                return Err(bad());
            }
            let a2 = row(d, p, "IFCPOLYLOOP", 1, c)?;
            let mut ring = Vec::new();
            let mut seen = BTreeSet::new();
            for q in list(&a2[0])? {
                let q = rf(q)?;
                if !seen.insert(q) {
                    return Err(bad());
                }
                let pt = vec3(coords::<3>(d, q, "IFCCARTESIANPOINT", c)?) * factor;
                if ![pt.x, pt.y, pt.z].into_iter().all(f64::is_finite) { return Err(bad()); }
                points.insert(q, pt);
                ring.push(q);
            }
            if ring.len() < 3 {
                return Err(bad());
            }
            if is_enum(&a[1], "F") {
                ring.reverse()
            } else if !is_enum(&a[1], "T") {
                return Err(bad());
            }
            if kw == "IFCFACEOUTERBOUND" {
                if outer.replace((k, ring)).is_some() {
                    return Err(bad());
                }
            } else {
                inner.push((k, ring));
            }
        }
        let outer = outer.ok_or_else(bad)?;
        let origin = points[&outer.1[0]];
        let x = (points[&outer.1[1]] - origin).normalize();
        let normal = outer
            .1
            .iter()
            .skip(2)
            .map(|p| x.cross(points[p] - origin))
            .find(|v| v.length() > T)
            .ok_or_else(unsupported)?
            .normalize();
        let y = normal.cross(x);
        let plane = Plane {
            origin,
            x_axis: x,
            y_axis: y,
            normal,
        };
        let uv = |p: usize| {
            let q = points[&p] - origin;
            [q.dot(x), q.dot(y)]
        };
        let area = outer
            .1
            .iter()
            .zip(outer.1.iter().cycle().skip(1))
            .map(|(&p, &q)| {
                let a = uv(p);
                let b = uv(q);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum::<f64>();
        if !area.is_finite() || area.abs() <= T * T {
            return Err(unsupported());
        }
        let orientation = if area > 0. {
            Orientation::Forward
        } else {
            Orientation::Reversed
        };
        let domain = SurfaceDomain {
            u: range(outer.1.iter().map(|&p| uv(p)[0])),
            v: range(outer.1.iter().map(|&p| uv(p)[1])),
        };
        let outer_id = LoopId(format!("ifc-loop-{}", outer.0));
        let inner_ids = inner
            .iter()
            .map(|(id, _)| LoopId(format!("ifc-loop-{id}")))
            .collect();
        for (lid, ring) in std::iter::once(outer).chain(inner) {
            if ring
                .iter()
                .any(|p| (points[p] - origin).dot(normal).abs() > T)
            {
                return Err(unsupported());
            }
            let mut use_ids = Vec::new();
            for (&p, &q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (lo, hi) = if p < q { (p, q) } else { (q, p) };
                let edge_id = EdgeId(format!("ifc-edge-{lo}-{hi}"));
                let uses = edges.entry((lo, hi)).or_default();
                if uses.is_empty() {
                    body.edges.push(Edge {
                        id: edge_id.clone(),
                        start: VertexId(format!("ifc-point-{lo}")),
                        end: VertexId(format!("ifc-point-{hi}")),
                        curve: Curve3D::Line {
                            start: points[&lo],
                            end: points[&hi],
                        },
                        domain: UNIT,
                    });
                }
                let i = body.coedges.len();
                let cid = CoedgeId(format!("ifc-coedge-{i}"));
                uses.push(i);
                body.coedges.push(Coedge {
                    id: cid.clone(),
                    edge: edge_id,
                    twin: None,
                    orientation: if p < q {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    },
                    pcurve: PCurve2D::Line {
                        start: uv(p),
                        end: uv(q),
                        domain: UNIT,
                    },
                });
                use_ids.push(cid);
            }
            body.loops.push(Loop {
                id: LoopId(format!("ifc-loop-{lid}")),
                coedges: use_ids,
            });
        }
        body.faces.push(Face {
            id: FaceId(format!("ifc-face-{f}")),
            surface: Surface3D::Plane { frame: plane },
            domain,
            orientation,
            outer_loop: Some(outer_id),
            inner_loops: inner_ids,
        });
    }
    for uses in edges.values() {
        let [a, b] = uses.as_slice() else {
            return Err(unsupported());
        };
        if body.coedges[*a].orientation == body.coedges[*b].orientation {
            return Err(unsupported());
        }
        body.coedges[*a].twin = Some(body.coedges[*b].id.clone());
        body.coedges[*b].twin = Some(body.coedges[*a].id.clone());
    }
    body.vertices = points
        .into_iter()
        .map(|(id, position)| Vertex {
            id: VertexId(format!("ifc-point-{id}")),
            position,
        })
        .collect();
    body.shells.push(Shell {
        id: ShellId("ifc-shell".into()),
        kind: ShellKind::Outer,
        faces: body.faces.iter().map(|f| f.id.clone()).collect(),
    });
    super::geometry::workbench_facets(&body)?;
    Ok(body)
}
#[cfg(test)]
pub(super) fn decode_body(
    d: &SpfDocument,
    representation: usize,
    frame: Plane,
    id: BodyId,
    consumed: &mut BTreeSet<usize>,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    decode_body_mode(d, representation, frame, id, consumed, false)
}
pub(super) fn decode_body_mode(
    d: &SpfDocument,
    representation: usize,
    frame: Plane,
    id: BodyId,
    consumed: &mut BTreeSet<usize>,
    workbench: bool,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    let mut c = BTreeSet::new();
    let p = row(d, representation, "IFCPRODUCTDEFINITIONSHAPE", 3, &mut c)?;
    if !matches!(p[0], V::Null) || !matches!(p[1], V::Null) {
        return Err(unsupported());
    }
    let rep = one(&p[2])?;
    decode_leaf_with_consumed(d, rep, frame, id, consumed, workbench, c)
}
pub(super) fn decode_leaf_body_mode(
    d: &SpfDocument,
    representation: usize,
    frame: Plane,
    id: BodyId,
    consumed: &mut BTreeSet<usize>,
    workbench: bool,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    decode_leaf_with_consumed(
        d,
        representation,
        frame,
        id,
        consumed,
        workbench,
        BTreeSet::new(),
    )
}
fn decode_leaf_with_consumed(
    d: &SpfDocument,
    rep: usize,
    frame: Plane,
    id: BodyId,
    consumed: &mut BTreeSet<usize>,
    workbench: bool,
    mut c: BTreeSet<usize>,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    let a = row(d, rep, "IFCSHAPEREPRESENTATION", 4, &mut c)?;
    if !is_str(&a[1], "Body") {
        return Err(unsupported());
    }
    let _context = rf(&a[0])?;
    let solid = one(&a[3])?;
    let output = if is_str(&a[2], "Brep") {
        (
            if workbench {
                faceted_workbench(d, solid, frame, id, &mut c, 1.)?
            } else {
                faceted(d, solid, frame, id, &mut c)?
            },
            Ifc4GeometryKind::FacetedBrep,
        )
    } else if is_str(&a[2], "SweptSolid") {
        let analytic=workbench && d.rows.get(&solid).filter(|r|r.keyword=="IFCEXTRUDEDAREASOLID")
            .and_then(|r|r.args.first()).and_then(|v|rf(v).ok()).and_then(|p|d.rows.get(&p))
            .is_some_and(|r|matches!(r.keyword.as_str(),"IFCARBITRARYCLOSEDPROFILEDEF"|"IFCARBITRARYPROFILEDEFWITHVOIDS"));
        if analytic {local_source::swept_source(d,solid,frame,id,&mut c,1.,Some(1.))?}
        else {swept(d, solid, frame, id, &mut c)?}
    } else if workbench && is_str(&a[2], "CSG") {
        let csg = row(d, solid, "IFCCSGSOLID", 1, &mut c)?;
        let s = row(d, rf(&csg[0])?, "IFCSPHERE", 2, &mut c)?;
        canonical_axis3(d, rf(&s[0])?, &mut c)?;
        let radius = num(&s[1])?;
        let pose = RigidPlacement::try_from(frame).map_err(|_| bad())?;
        (
            primitives::create_sphere(id, pose, radius).map_err(|_| unsupported())?,
            Ifc4GeometryKind::Sphere,
        )
    } else if is_str(&a[2], "AdvancedBrep") {
        (
            advanced(d, solid, frame, id, &mut c)?,
            Ifc4GeometryKind::AdvancedBrep,
        )
    } else {
        return Err(unsupported());
    };
    certify_native_body(&output)?;
    if c.iter().any(|i| consumed.contains(i)) {
        return Err(bad());
    }
    consumed.extend(c);
    Ok(output)
}

fn certify_native_body(output: &(BrepBodyV2, Ifc4GeometryKind)) -> R<()> {
    // Import admission has a complete native material and analytic
    // mass/bounds certificate; never publish a partial/unmeasurable body.
    if output.1 == Ifc4GeometryKind::AdvancedBrep {
        // Native SectionSweep has separate analytic volume and bounded
        // surface/bounds APIs, not an unsupported scalar measure().
        let m = measure::volume_centroid(&output.0, T).map_err(|_| unsupported())?;
        if !m.volume.is_finite() || m.volume <= 0. {
            return Err(unsupported());
        }
        measure::spline_bounds(&output.0, T, 1e-6).map_err(|_| unsupported())?;
        // Area is not rounded into an invented scalar. The certified
        // surface envelope and exact native reconstructed support are
        // retained; any tighter requested quantity uses the ordinary
        // bounded integration API and can explicitly refuse.
        measure::spline_area_bounds(&output.0, T, 0.05).map_err(|_| unsupported())?;
    } else {
        let m = measure::measure(&output.0).map_err(|_| unsupported())?;
        if !m.volume.is_finite()
            || m.volume <= 0.
            || !m.area.is_finite()
            || m.area <= 0.
            || !m.bounds.is_valid()
        {
            return Err(unsupported());
        }
    }
    Ok(())
}

#[path = "import_geometry_local.rs"]
mod local_source;
pub(super) use local_source::{angle_unit,declared_angle_factor,decode_body_local_source_with_angle};

#[cfg(test)]
mod tests {
    use super::super::read_spf::parse_spf;
    use super::*;
    use tomo_nurbs::brep::v2::measure::measure;
    fn check(b: &BrepBodyV2, vol: f64, area: f64) {
        let m = measure(b).unwrap();
        assert!((m.volume - vol).abs() < 1e-6, "{m:?}");
        assert!((m.area - area).abs() < 1e-6, "{m:?}");
    }
    #[test]
    fn independent_geometry_read_actual_ifc() {
        let d = parse_spf(include_str!("fixtures/h1-independent-two-products.ifc")).unwrap();
        let mut used = BTreeSet::new();
        for (i, volume, area) in [
            (66, 2., 19.),
            (88, 2. * std::f64::consts::PI, 6. * std::f64::consts::PI),
        ] {
            let (b, _) =
                decode_body(&d, i, Plane::xy(), BodyId(format!("ifc-{i}")), &mut used).unwrap();
            check(&b, volume, area);
        }
        let d = parse_spf(include_str!("fixtures/g4-native-cardinal-doorway.ifc")).unwrap();
        let (b, _) = decode_body(
            &d,
            120,
            Plane::xy(),
            BodyId("ifc-doorway".into()),
            &mut BTreeSet::new(),
        )
        .unwrap();
        check(&b, 24., 75.5);
    }
    #[test]
    fn actual_advanced_writer_section_sweep_inverse() {
        let p = RigidPlacement::try_from(Plane::xy()).unwrap();
        let profile = [
            Vec3::new(-2., -2., 0.),
            Vec3::new(2., -2., 0.),
            Vec3::new(2., 2., 0.),
            Vec3::new(-2., 2., 0.),
        ];
        let source =
            section_sweep::create_section_sweep(BodyId("section".into()), p, &profile, 16., 1., T)
                .unwrap();
        let mut w = super::super::spf::Spf::new();
        let origin = w.entity("IFCCARTESIANPOINT", "(0.,0.,0.)").unwrap();
        let z = w.entity("IFCDIRECTION", "(0.,0.,1.)").unwrap();
        let x = w.entity("IFCDIRECTION", "(1.,0.,0.)").unwrap();
        let axis = w
            .entity("IFCAXIS2PLACEMENT3D", format!("{origin},{z},{x}"))
            .unwrap();
        let ctx = w
            .entity(
                "IFCGEOMETRICREPRESENTATIONCONTEXT",
                format!("$,'Model',3,1.E-9,{axis},$"),
            )
            .unwrap();
        let (shape, _, kind) = super::super::advanced::emit_body(&mut w, &source, ctx).unwrap();
        assert_eq!(kind, Ifc4GeometryKind::AdvancedBrep);
        let text = w.finish();
        let doc = parse_spf(&text).unwrap();
        let (body, k) = decode_body(
            &doc,
            shape.row(),
            Plane::xy(),
            BodyId("imported".into()),
            &mut BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(k, Ifc4GeometryKind::AdvancedBrep);
        let m = measure::volume_centroid(&source, T).unwrap();
        let restored = measure::volume_centroid(&body, T).unwrap();
        assert!((m.volume - restored.volume).abs() < 1e-6);
        assert!((m.centroid - restored.centroid).length() < 1e-6);
        // This native API must explicitly refuse a finer interval if its
        // certified subdivision budget is exhausted, never invent a scalar.
        assert!(matches!(
            measure::spline_area_bounds(&source, T, 1e-6),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        let area = measure::spline_area_bounds(&source, T, 0.05).unwrap();
        let restored_area = measure::spline_area_bounds(&body, T, 0.05).unwrap();
        assert!(
            (area.lower - restored_area.lower).abs() < 1e-6
                && (area.upper - restored_area.upper).abs() < 1e-6
        );
        let bounds = measure::spline_bounds(&source, T, 1e-6).unwrap();
        let restored_bounds = measure::spline_bounds(&body, T, 1e-6).unwrap();
        for (a, b) in [
            (bounds.min_lo, restored_bounds.min_lo),
            (bounds.min_hi, restored_bounds.min_hi),
            (bounds.max_lo, restored_bounds.max_lo),
            (bounds.max_hi, restored_bounds.max_hi),
        ] {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-6)
            }
        }
        assert!(source.edges.iter().all(|e| body
            .edges
            .iter()
            .any(|z| e.curve == z.curve && e.domain == z.domain)));
        assert_eq!(source.faces.len(), body.faces.len());
        assert_eq!(source.edges.len(), body.edges.len());
        assert!(source
            .faces
            .iter()
            .all(|f| body.faces.iter().any(|g| f.surface == g.surface
                && f.domain == g.domain
                && f.orientation == g.orientation)));
        let mut bad = doc.clone();
        let r = bad
            .rows
            .values_mut()
            .find(|r| r.keyword == "IFCRATIONALBSPLINECURVEWITHKNOTS")
            .unwrap();
        let V::List(w) = r.args.last_mut().unwrap() else {
            panic!()
        };
        w[1] = V::Real(1.01);
        assert!(decode_body(
            &bad,
            shape.row(),
            Plane::xy(),
            BodyId("bad-weight".into()),
            &mut BTreeSet::new()
        )
        .is_err());
    }
    #[test]
    fn rectangle_extrusion_is_actual_solid_and_unknown_refuses() {
        let text="ISO-10303-21;HEADER;FILE_DESCRIPTION(('ViewDefinition[DesignTransferView]'),'2;1');FILE_NAME('rectangle','2026-01-01T00:00:00',(''),(''),'TOMO public fixture','TOMO','');FILE_SCHEMA(('IFC4'));ENDSEC;DATA;#1=IFCCARTESIANPOINT((0.,0.));#2=IFCDIRECTION((1.,0.));#3=IFCAXIS2PLACEMENT2D(#1,#2);#4=IFCRECTANGLEPROFILEDEF(.AREA.,$,#3,4.,2.);#5=IFCCARTESIANPOINT((0.,0.,0.));#6=IFCDIRECTION((0.,0.,1.));#7=IFCDIRECTION((1.,0.,0.));#8=IFCAXIS2PLACEMENT3D(#5,#6,#7);#9=IFCEXTRUDEDAREASOLID(#4,#8,#6,3.);#10=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-9,#8,$);#11=IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#9));#12=IFCPRODUCTDEFINITIONSHAPE($,$,(#11));ENDSEC;END-ISO-10303-21;";
        let d = parse_spf(text).unwrap();
        let mut used = BTreeSet::new();
        let (b, k) = decode_body(&d, 12, Plane::xy(), BodyId("rect".into()), &mut used).unwrap();
        assert_eq!(k, Ifc4GeometryKind::ExtrudedRectangle);
        check(&b, 24., 52.);
        assert!(decode_body(&d, 12, Plane::xy(), BodyId("duplicated".into()), &mut used).is_err());
        let changed = text.replace("IFCRECTANGLEPROFILEDEF", "IFCARBITRARYCLOSEDPROFILEDEF");
        let d = parse_spf(&changed).unwrap();
        assert!(decode_body(
            &d,
            12,
            Plane::xy(),
            BodyId("unknown".into()),
            &mut BTreeSet::new()
        )
        .is_err());
    }
}

// Bounded natural rectangular NURBS patch reader. Reconstructed chart
// trims must match complete authored support boundary control nets.
fn sense(v: &V) -> R<Orientation> {
    if is_enum(v, "T") {
        Ok(Orientation::Forward)
    } else if is_enum(v, "F") {
        Ok(Orientation::Reversed)
    } else {
        Err(bad())
    }
}
fn integer(v: &V) -> R<usize> {
    if let V::Integer(i) = v {
        usize::try_from(*i).map_err(|_| bad())
    } else {
        Err(bad())
    }
}
fn full_knots(m: &V, k: &V, degree: usize) -> R<Vec<f64>> {
    let [a, b] = list(m)? else {
        return Err(unsupported());
    };
    let [x, y] = list(k)? else {
        return Err(unsupported());
    };
    if integer(a)? != degree + 1 || integer(b)? != degree + 1 || num(x)? != 0. || num(y)? != 1. {
        return Err(unsupported());
    }
    let mut out = vec![0.; degree + 1];
    out.extend(vec![1.; degree + 1]);
    Ok(out)
}
fn direction3(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>) -> R<Vec3> {
    Ok(vec3(coords(d, rf(v)?, "IFCDIRECTION", c)?))
}
fn point3(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>) -> R<Vec3> {
    Ok(vec3(coords(d, rf(v)?, "IFCCARTESIANPOINT", c)?))
}
fn plane3(d: &SpfDocument, i: usize, c: &mut BTreeSet<usize>) -> R<Plane> {
    let a = row(d, i, "IFCAXIS2PLACEMENT3D", 3, c)?;
    let origin = point3(d, &a[0], c)?;
    let z = direction3(d, &a[1], c)?;
    let x = direction3(d, &a[2], c)?;
    // Only cardinal planar cap charts: no inferred normalization.
    let cardinal = |v: Vec3| {
        [v.x, v.y, v.z].iter().filter(|&&x| x == 0.).count() == 2
            && [v.x, v.y, v.z].iter().any(|x| x.abs() == 1.)
    };
    if !cardinal(x) || !cardinal(z) || x.dot(z) != 0. {
        return Err(unsupported());
    }
    Ok(Plane {
        origin,
        x_axis: x,
        y_axis: z.cross(x),
        normal: z,
    })
}
#[path = "advanced_curved_trace.rs"]
mod curved_trace;
fn adv_surface(d: &SpfDocument, i: usize, c: &mut BTreeSet<usize>) -> R<Surface3D> {
    let kind = d.rows.get(&i).ok_or_else(bad)?.keyword.as_str();
    if kind == "IFCPLANE" {
        let a = row(d, i, kind, 1, c)?;
        return Ok(Surface3D::Plane {
            frame: plane3(d, rf(&a[0])?, c)?,
        });
    }
    let rational = kind == "IFCRATIONALBSPLINESURFACEWITHKNOTS";
    if !rational && kind != "IFCBSPLINESURFACEWITHKNOTS" {
        return Err(unsupported());
    }
    let a = row(d, i, kind, if rational { 13 } else { 12 }, c)?;
    let du = integer(&a[0])?;
    let dv = integer(&a[1])?;
    if !((1..=2).contains(&du) && (1..=2).contains(&dv) || (!rational && du == 3 && dv == 3))
        || !is_enum(&a[3], "UNSPECIFIED")
        || !is_enum(&a[4], "F")
        || !is_enum(&a[5], "F")
        || !is_enum(&a[6], "U")
        || !is_enum(&a[11], "UNSPECIFIED")
    {
        return Err(unsupported());
    }
    let ku = full_knots(&a[7], &a[9], du)?;
    let kv = full_knots(&a[8], &a[10], dv)?;
    let rows = list(&a[2])?;
    if rows.len() != du + 1 {
        return Err(bad());
    }
    let weights = if rational {
        let w = list(&a[12])?;
        if w.len() != rows.len() {
            return Err(bad());
        }
        Some(w)
    } else {
        None
    };
    let mut cp = vec![];
    for (u, r) in rows.iter().enumerate() {
        let pts = list(r)?;
        if pts.len() != dv + 1 {
            return Err(bad());
        }
        let w = if let Some(rows) = weights {
            let w = list(&rows[u])?;
            if w.len() != pts.len() {
                return Err(bad());
            }
            Some(w)
        } else {
            None
        };
        for (v, p) in pts.iter().enumerate() {
            cp.push(tomo_nurbs::ControlPoint::new(
                point3(d, p, c)?,
                w.map(|w| num(&w[v])).transpose()?.unwrap_or(1.),
            ));
        }
    }
    let surface =
        tomo_nurbs::NurbsSurface::new(du, dv, ku, kv, du + 1, dv + 1, cp).map_err(|_| bad())?;
    Ok(Surface3D::NurbsSurface { surface })
}
fn adv_curve(
    d: &SpfDocument,
    i: usize,
    start: Vec3,
    end: Vec3,
    c: &mut BTreeSet<usize>,
) -> R<Curve3D> {
    let kind = d.rows.get(&i).ok_or_else(bad)?.keyword.as_str();
    if kind == "IFCLINE" {
        let a = row(d, i, kind, 2, c)?;
        let p = point3(d, &a[0], c)?;
        let v = row(d, rf(&a[1])?, "IFCVECTOR", 2, c)?;
        let delta = direction3(d, &v[0], c)?;
        let mag = num(&v[1])?;
        // Canonical writer's vector carries the actual endpoint difference.
        // Exact TwoSum residuals prove no spatial rounding; line master domain
        // is endpoint-trimmed, independent of IFC vector magnitude.
        let sum_exact = |a: f64, b: f64, z: f64| {
            let s = a + b;
            let q = s - a;
            s == z && ((a - (s - q)) + (b - q)) == 0.
        };
        if p != start
            || mag <= 0.
            || mag != delta.length()
            || !sum_exact(start.x, delta.x, end.x)
            || !sum_exact(start.y, delta.y, end.y)
            || !sum_exact(start.z, delta.z, end.z)
        {
            return Err(unsupported());
        }
        return Ok(Curve3D::Line { start, end });
    }
    let rational = kind == "IFCRATIONALBSPLINECURVEWITHKNOTS";
    if !rational && kind != "IFCBSPLINECURVEWITHKNOTS" {
        return Err(unsupported());
    }
    let a = row(d, i, kind, if rational { 9 } else { 8 }, c)?;
    let degree = integer(&a[0])?;
    if !(degree == 2 || (!rational && degree == 3))
        || !is_enum(&a[2], "UNSPECIFIED")
        || !is_enum(&a[3], "F")
        || !is_enum(&a[4], "U")
        || !is_enum(&a[7], "UNSPECIFIED")
    {
        return Err(unsupported());
    }
    let knots = full_knots(&a[5], &a[6], degree)?;
    let pts = list(&a[1])?;
    if pts.len() != degree + 1 {
        return Err(bad());
    }
    let w = if rational {
        let w = list(&a[8])?;
        if w.len() != 3 {
            return Err(bad());
        }
        Some(w)
    } else {
        None
    };
    let mut cp = vec![];
    for (j, p) in pts.iter().enumerate() {
        cp.push(tomo_nurbs::ControlPoint::new(
            point3(d, p, c)?,
            w.map(|x| num(&x[j])).transpose()?.unwrap_or(1.),
        ));
    }
    if cp[0].pos != start || cp[degree].pos != end {
        return Err(bad());
    }
    let curve = tomo_nurbs::NurbsCurve::new(degree, knots, cp, false).map_err(|_| bad())?;
    Ok(Curve3D::NurbsCurve { curve })
}
fn natural_trace(
    surface: &tomo_nurbs::NurbsSurface,
    curve: &Curve3D,
    orientation: Orientation,
) -> R<PCurve2D> {
    let nu = surface.num_u;
    let nv = surface.num_v;
    let cp = &surface.control_points;
    let sides = [
        (
            (0..nu).map(|u| cp[u * nv]).collect::<Vec<_>>(),
            [0., 0.],
            [1., 0.],
        ),
        (
            (0..nv).map(|v| cp[(nu - 1) * nv + v]).collect::<Vec<_>>(),
            [1., 0.],
            [1., 1.],
        ),
        (
            (0..nu)
                .rev()
                .map(|u| cp[u * nv + nv - 1])
                .collect::<Vec<_>>(),
            [1., 1.],
            [0., 1.],
        ),
        (
            (0..nv).rev().map(|v| cp[v]).collect::<Vec<_>>(),
            [0., 1.],
            [0., 0.],
        ),
    ];
    let master = match curve {
        Curve3D::Line { start, end } => vec![
            tomo_nurbs::ControlPoint::new(*start, 1.),
            tomo_nurbs::ControlPoint::new(*end, 1.),
        ],
        Curve3D::NurbsCurve { curve } => curve.control_points.clone(),
        _ => return Err(unsupported()),
    };
    let mut found = None;
    for (mut points, mut a, mut b) in sides {
        for rev in [false, true] {
            if rev {
                points.reverse();
                std::mem::swap(&mut a, &mut b);
            }
            // A degree-one rational boundary with a common positive
            // weight is exactly the endpoint line; homogeneous scale
            // cancels, and no varying-weight rail is admitted.
            let matches = if matches!(curve, Curve3D::Line { .. }) {
                let linear = points.len() == 2
                    && points[0].weight > 0.
                    && points[0].weight == points[1].weight
                    && points[0].pos == master[0].pos
                    && points[1].pos == master[1].pos;
                let quadratic = points.len() == 3
                    && points.iter().all(|p| p.weight == 1.)
                    && points[0].pos == master[0].pos
                    && points[2].pos == master[1].pos
                    && curved_trace::exact_midpoint(points[0].pos, points[2].pos)
                        .is_ok_and(|p| p == points[1].pos);
                linear || quadratic
            } else {
                points == master
            };
            if matches {
                let (start, end) = if orientation == Orientation::Forward {
                    (a, b)
                } else {
                    (b, a)
                };
                if found
                    .replace(PCurve2D::Line {
                        start,
                        end,
                        domain: UNIT,
                    })
                    .is_some()
                {
                    return Err(bad());
                }
            }
        }
    }
    found.ok_or_else(unsupported)
}
fn planar_trace(plane: Plane, curve: &Curve3D, orientation: Orientation) -> R<PCurve2D> {
    let project = |p: Vec3| -> R<[f64; 2]> {
        let sub = |a: f64, b: f64| -> R<f64> {
            let q = a - b;
            let v = q - a;
            let err = (a - (q - v)) + (-b - v);
            if !q.is_finite() || err != 0. {
                Err(unsupported())
            } else {
                Ok(q)
            }
        };
        let q = Vec3::new(
            sub(p.x, plane.origin.x)?,
            sub(p.y, plane.origin.y)?,
            sub(p.z, plane.origin.z)?,
        );
        if q.dot(plane.normal) != 0. {
            return Err(unsupported());
        }
        Ok([q.dot(plane.x_axis), q.dot(plane.y_axis)])
    };
    match curve {
        Curve3D::Line { start, end } => {
            let mut a = project(*start)?;
            let mut b = project(*end)?;
            if orientation == Orientation::Reversed {
                std::mem::swap(&mut a, &mut b);
            }
            Ok(PCurve2D::Line {
                start: a,
                end: b,
                domain: UNIT,
            })
        }
        Curve3D::NurbsCurve { curve }
            if curve.degree == 2
                && curve.control_points.len() == 3
                && curve.knots == [0., 0., 0., 1., 1., 1.]
                && curve.control_points.iter().all(|p| p.weight == 1.) =>
        {
            let mut points = curve
                .control_points
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: project(p.pos)?,
                        weight: 1.,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            if orientation == Orientation::Reversed {
                points.reverse();
            }
            Ok(PCurve2D::NurbsCurve {
                degree: 2,
                knots: curve.knots.clone(),
                control_points: points,
                domain: UNIT,
            })
        }
        _ => Err(unsupported()),
    }
}
fn advanced(
    d: &SpfDocument,
    i: usize,
    frame: Plane,
    id: BodyId,
    c: &mut BTreeSet<usize>,
) -> R<BrepBodyV2> {
    let a = row(d, i, "IFCADVANCEDBREP", 1, c)?;
    let shell = rf(&a[0])?;
    let a = row(d, shell, "IFCCLOSEDSHELL", 1, c)?;
    let fs = list(&a[0])?;
    if !(4..=128).contains(&fs.len()) {
        return Err(Ifc4Error::ResourceLimit);
    }
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(frame).map_err(|_| bad())?,
        vertices: vec![],
        edges: vec![],
        coedges: vec![],
        loops: vec![],
        faces: vec![],
        shells: vec![],
    };
    let mut owned = BTreeSet::new();
    let mut vertices = BTreeMap::<usize, Vertex>::new();
    let mut edges = BTreeMap::<usize, Edge>::new();
    let mut uses = BTreeMap::<usize, Vec<usize>>::new();
    for f in fs {
        let f = rf(f)?;
        if !owned.insert(f) {
            return Err(bad());
        }
        let a = row(d, f, "IFCADVANCEDFACE", 3, c)?;
        let bound = one(&a[0])?;
        let surf = adv_surface(d, rf(&a[1])?, c)?;
        let orientation = sense(&a[2])?;
        if !owned.insert(bound) {
            return Err(bad());
        }
        let a = row(d, bound, "IFCFACEOUTERBOUND", 2, c)?;
        if sense(&a[1])? != Orientation::Forward {
            return Err(unsupported());
        }
        let lp = rf(&a[0])?;
        if !owned.insert(lp) {
            return Err(bad());
        }
        let a = row(d, lp, "IFCEDGELOOP", 1, c)?;
        let us = list(&a[0])?;
        if us.len() < 3 || b.coedges.len() + us.len() > 768 {
            return Err(Ifc4Error::ResourceLimit);
        }
        let mut ids = vec![];
        let mut uv = vec![];
        for us in us {
            let ui = rf(us)?;
            if !owned.insert(ui) {
                return Err(bad());
            }
            let a = row(d, ui, "IFCORIENTEDEDGE", 4, c)?;
            if !matches!(a[0], V::Derived) || !matches!(a[1], V::Derived) {
                return Err(unsupported());
            }
            let ei = rf(&a[2])?;
            let orient = sense(&a[3])?;
            if !edges.contains_key(&ei) {
                let e = row(d, ei, "IFCEDGECURVE", 4, c)?;
                if sense(&e[3])? != Orientation::Forward {
                    return Err(unsupported());
                }
                let v0 = rf(&e[0])?;
                let v1 = rf(&e[1])?;
                for vi in [v0, v1] {
                    if !vertices.contains_key(&vi) {
                        let v = row(d, vi, "IFCVERTEXPOINT", 1, c)?;
                        vertices.insert(
                            vi,
                            Vertex {
                                id: VertexId(format!("ifc-vertex-{vi}")),
                                position: point3(d, &v[0], c)?,
                            },
                        );
                    }
                }
                let start = &vertices[&v0];
                let end = &vertices[&v1];
                let curve = adv_curve(d, rf(&e[2])?, start.position, end.position, c)?;
                edges.insert(
                    ei,
                    Edge {
                        id: EdgeId(format!("ifc-edge-{ei}")),
                        start: start.id.clone(),
                        end: end.id.clone(),
                        curve,
                        domain: UNIT,
                    },
                );
                if vertices.len() > 128 {
                    return Err(Ifc4Error::ResourceLimit);
                }
            }
            let e = &edges[&ei];
            let pc = match &surf {
                Surface3D::Plane { frame } => planar_trace(*frame, &e.curve, orient)?,
                Surface3D::NurbsSurface { surface } => natural_trace(surface, &e.curve, orient)?,
                _ => return Err(unsupported()),
            };
            uv.extend(curved_trace::uv_extents(&pc)?);
            let cid = CoedgeId(format!("ifc-coedge-{ui}"));
            ids.push(cid.clone());
            uses.entry(ei).or_default().push(b.coedges.len());
            b.coedges.push(Coedge {
                id: cid,
                edge: e.id.clone(),
                twin: None,
                orientation: orient,
                pcurve: pc,
            });
        }
        let domain = match &surf {
            Surface3D::Plane { .. } => SurfaceDomain {
                u: range(uv.iter().map(|p| p[0])),
                v: range(uv.iter().map(|p| p[1])),
            },
            _ => SurfaceDomain { u: UNIT, v: UNIT },
        };
        let lid = LoopId(format!("ifc-loop-{lp}"));
        b.loops.push(Loop {
            id: lid.clone(),
            coedges: ids,
        });
        b.faces.push(Face {
            id: FaceId(format!("ifc-face-{f}")),
            surface: surf,
            domain,
            orientation,
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    for pair in uses.values() {
        let [a, z] = pair.as_slice() else {
            return Err(bad());
        };
        if b.coedges[*a].orientation == b.coedges[*z].orientation {
            return Err(bad());
        }
        b.coedges[*a].twin = Some(b.coedges[*z].id.clone());
        b.coedges[*z].twin = Some(b.coedges[*a].id.clone());
    }
    b.vertices.extend(vertices.into_values());
    b.edges.extend(edges.into_values());
    b.shells.push(Shell {
        id: ShellId(format!("ifc-shell-{shell}")),
        kind: ShellKind::Outer,
        faces: b.faces.iter().map(|f| f.id.clone()).collect(),
    });
    // This first advanced admission is deliberately the native exact
    // closed section-sweep family, not arbitrary charted closed shells.
    let planes = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
        .count();
    let sides=b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(1,2,2,3)&&s.control_points.iter().any(|c|c.weight!=1.))).count();
    let cubic=(16..=64).contains(&b.faces.len())&&b.faces.iter().all(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s}if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(3,3,4,4)&&s.control_points.iter().all(|p|p.weight==1.)));
    let roofs=b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s}if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,2,3,3)&&s.control_points.iter().all(|p|p.weight==1.))).count();
    let floor=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{frame}if frame.origin==Vec3::zero()&&frame.x_axis==Vec3::unit_y()&&frame.y_axis==Vec3::unit_x()&&frame.normal == -Vec3::unit_z()&&f.orientation==Orientation::Forward)).count();
    let constants=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{frame}if frame.normal==Vec3::unit_z()&&frame.origin.z>0.)).count();
    let partition = roofs > 0
        && roofs + planes == b.faces.len()
        && floor == roofs + constants
        && (roofs > 1
            || b.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
                .count()
                >= 2);
    if !cubic && !partition && (planes != 2 || sides < 3 || planes + sides != b.faces.len()) {
        return Err(unsupported());
    }
    // Only native exact certified families survive. No approximation, no
    // ad hoc reconstruction shape or inferred nonnatural pcurve.
    validate::validate(&b, T).map_err(|_| unsupported())?;
    Ok(b)
}
