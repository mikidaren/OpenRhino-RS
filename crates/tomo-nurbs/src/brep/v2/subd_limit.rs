//! Convert a regular uniform bicubic B-spline span to a native natural Bezier
//! B-Rep patch. No approximation or mesh conversion: every clamped control is
//! proven exactly representable, or the conversion refuses.
use super::{projection::Dyadic as D, *};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;
const M: [[f64; 4]; 4] = [
    [1., 4., 1., 0.],
    [0., 4., 2., 0.],
    [0., 2., 4., 0.],
    [0., 1., 4., 1.],
];
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const KNOTS: [f64; 8] = [0., 0., 0., 0., 1., 1., 1., 1.];
type R<T> = Result<T, BrepV2Error>;
fn bad(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "regular_subd_limit_patch",
        reason: s.into(),
    }
}
fn coefficient(
    grid: &[[Vec3; 4]; 4],
    i: usize,
    j: usize,
    component: impl Fn(Vec3) -> f64,
) -> R<f64> {
    let mut sum = D::ZERO;
    for a in 0..4 {
        for b in 0..4 {
            let w = M[i][a] * M[j][b];
            if w != 0. {
                sum = sum.add(D::from_f64(component(grid[a][b]))?.mul(D::from_f64(w)?)?)?;
            }
        }
    }
    let q = sum.to_f64()? / 36.;
    if D::from_f64(q)?
        .mul(D::from_f64(36.)?)?
        .sub(sum)?
        .significand
        != 0
    {
        return Err(bad("exact clamped coefficient is not representable"));
    }
    Ok(q)
}
fn surface(b: [[Vec3; 4]; 4]) -> R<NurbsSurface> {
    Ok(NurbsSurface::new(
        3,
        3,
        KNOTS.to_vec(),
        KNOTS.to_vec(),
        4,
        4,
        b.iter()
            .flatten()
            .copied()
            .map(ControlPoint::unweighted)
            .collect(),
    )?)
}
fn xy_affine(s: &NurbsSurface) -> bool {
    (s.degree_u, s.degree_v, s.num_u, s.num_v) == (3, 3, 4, 4)
        && s.knots_u == KNOTS
        && s.knots_v == KNOTS
        && s.control_points.len() == 16
        && s.control_points
            .iter()
            .all(|p| p.weight == 1. && [p.pos.x, p.pos.y, p.pos.z].into_iter().all(f64::is_finite))
        && (0..4).all(|i| {
            (0..4).all(|j| {
                s.control_points[i * 4 + j].pos.x == s.control_points[i * 4].pos.x
                    && s.control_points[i * 4 + j].pos.y == s.control_points[j].pos.y
            })
        })
}
pub(super) fn sheet_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s]if s.kind==ShellKind::Open)
        && !b.faces.is_empty()
        && b.faces
            .iter()
            .all(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if xy_affine(s)))
}
fn axis_exact(values: [f64; 4], t: f64) -> R<()> {
    if values[3] - values[0] <= t {
        return Err(bad("bicubic graph has zero or reversed metric width"));
    }
    for i in 0..4 {
        let n = D::from_f64(values[0])?
            .mul(D::from_f64((3 - i) as f64)?)?
            .add(D::from_f64(values[3])?.mul(D::from_f64(i as f64)?)?)?;
        if D::from_f64(values[i])?
            .mul(D::from_f64(3.)?)?
            .sub(n)?
            .significand
            != 0
        {
            return Err(bad("bicubic graph XY control rows are not exactly affine"));
        }
    }
    Ok(())
}
fn sides(s: &NurbsSurface) -> [[Vec3; 4]; 4] {
    let at = |i: usize, j: usize| s.control_points[i * 4 + j].pos;
    [
        std::array::from_fn(|i| at(i, 0)),
        std::array::from_fn(|i| at(3, i)),
        std::array::from_fn(|i| at(3 - i, 3)),
        std::array::from_fn(|i| at(0, 3 - i)),
    ]
}
fn key(x: f64) -> u64 {
    if x == 0. {
        0
    } else {
        x.to_bits()
    }
}
/// Exact rectangular graph tiling and natural master/owner identity.
/// This certifies an OPEN graph only. The complete XY rank-cell rectangle
/// proves global non-self-intersection, not merely local derivative samples.
pub(super) fn certify_sheet(b: &BrepBodyV2, t: f64) -> R<()> {
    use std::collections::{BTreeMap, BTreeSet};
    if !sheet_candidate(b)
        || b.faces.len() > 64
        || b.edges.len() > 256
        || b.vertices.len() > 256
        || b.coedges.len() != 4 * b.faces.len()
        || b.loops.len() != b.faces.len()
    {
        return Err(bad("bounded open rectangular bicubic graph required"));
    }
    let mut xs = vec![];
    let mut ys = vec![];
    let mut cells = BTreeSet::new();
    let mut surfaces = BTreeMap::new();
    let mut vertices = BTreeMap::new();
    let mut emap = BTreeMap::new();
    let mut uses = BTreeMap::<EdgeId, usize>::new();
    let faces: BTreeMap<_, _> = b.faces.iter().map(|f| (&f.id, f)).collect();
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let cos: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let verts: BTreeMap<_, _> = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
    if faces.len() != b.faces.len()
        || loops.len() != b.loops.len()
        || cos.len() != b.coedges.len()
        || edges.len() != b.edges.len()
        || verts.len() != b.vertices.len()
    {
        return Err(bad("duplicate bicubic topology identity"));
    }
    let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    for f in &b.faces {
        let Surface3D::NurbsSurface { surface: s } = &f.surface else {
            return Err(bad("bicubic support missing"));
        };
        let at = |i: usize, j: usize| s.control_points[i * 4 + j].pos;
        axis_exact(std::array::from_fn(|i| at(i, 0).x), t)?;
        axis_exact(std::array::from_fn(|j| at(0, j).y), t)?;
        if f.orientation != Orientation::Forward
            || f.domain != (SurfaceDomain { u: UNIT, v: UNIT })
            || !f.inner_loops.is_empty()
        {
            return Err(bad("natural forward bicubic face required"));
        }
        let (x0, x1, y0, y1) = (at(0, 0).x, at(3, 0).x, at(0, 0).y, at(0, 3).y);
        xs.extend([x0, x1]);
        ys.extend([y0, y1]);
        surfaces.insert([key(x0), key(x1), key(y0), key(y1)], s);
        if !cells.insert([key(x0), key(x1), key(y0), key(y1)]) {
            return Err(bad("duplicate bicubic graph cell"));
        }
        let l = f
            .outer_loop
            .as_ref()
            .and_then(|id| loops.get(id))
            .ok_or_else(|| bad("bicubic missing ring"))?;
        if l.coedges.len() != 4 {
            return Err(bad("bicubic requires four natural uses"));
        }
        let sides = sides(s);
        let mut labels = vec![];
        for id in &l.coedges {
            let c = cos.get(id).ok_or_else(|| bad("missing bicubic coedge"))?;
            let PCurve2D::Line { start, end, domain } = c.pcurve else {
                return Err(bad("nonlinear bicubic pcurve"));
            };
            if domain != UNIT {
                return Err(bad("nonunit bicubic pcurve domain"));
            }
            let k = (0..4)
                .find(|&k| start == uv[k] && end == uv[(k + 1) % 4])
                .ok_or_else(|| bad("incorrect natural side"))?;
            labels.push(k);
            let e = edges
                .get(&c.edge)
                .ok_or_else(|| bad("missing cubic edge master"))?;
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(bad("cubic boundary must preserve exact master"));
            };
            if e.domain != UNIT
                || curve.degree != 3
                || curve.knots != KNOTS
                || curve.closed
                || curve.control_points.len() != 4
            {
                return Err(bad("invalid cubic master"));
            }
            let actual: Vec<_> = if c.orientation == Orientation::Forward {
                curve.control_points.clone()
            } else {
                curve.control_points.iter().rev().copied().collect()
            };
            if actual != sides[k].map(ControlPoint::unweighted) {
                return Err(bad("bicubic exact shared master mismatch"));
            }
            let (a, z) = if c.orientation == Orientation::Forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            for (id, p) in [(a, sides[k][0]), (z, sides[k][3])] {
                if verts.get(id) != Some(&p) {
                    return Err(bad("bicubic edge/vertex mismatch"));
                }
                let q = [key(p.x), key(p.y)];
                if vertices.insert(q, id.clone()).is_some_and(|old| old != *id) {
                    return Err(bad("aliased bicubic vertex"));
                }
            }
            let a = [key(sides[k][0].x), key(sides[k][0].y)];
            let z = [key(sides[k][3].x), key(sides[k][3].y)];
            let sorted = if a < z { [a, z] } else { [z, a] };
            if emap
                .insert(sorted, e.id.clone())
                .is_some_and(|old| old != e.id)
            {
                return Err(bad("aliased bicubic seam master"));
            }
            *uses.entry(e.id.clone()).or_default() += 1;
        }
        if (0..4).any(|i| labels[(i + 1) % 4] != (labels[i] + 1) % 4) {
            return Err(bad("bicubic natural traversal"));
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| *a == *b);
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| *a == *b);
    if (xs.len() - 1) * (ys.len() - 1) != b.faces.len()
        || vertices.len() != b.vertices.len()
        || emap.len() != b.edges.len()
    {
        return Err(bad(
            "bicubic requires complete rectangular rank-cell tiling",
        ));
    }
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            if !cells.contains(&[key(x[0]), key(x[1]), key(y[0]), key(y[1])]) {
                return Err(bad("bicubic rank-cell hole or overlap"));
            }
        }
    }
    // Cross-multiply true cubic derivative controls in physical XY metric.
    // A shared position master alone is not a G1 certificate.
    let derivative = |a: f64, b: f64, scale0: f64, c: f64, d: f64, scale1: f64| -> R<bool> {
        let f = D::from_f64;
        Ok(f(a)?
            .sub(f(b)?)?
            .mul(f(scale1)?)?
            .sub(f(c)?.sub(f(d)?)?.mul(f(scale0)?)?)?
            .significand
            == 0)
    };
    for (i, x) in xs.windows(2).enumerate() {
        for (j, y) in ys.windows(2).enumerate() {
            let net = surfaces[&[key(x[0]), key(x[1]), key(y[0]), key(y[1])]];
            let z = |s: &NurbsSurface, u: usize, v: usize| s.control_points[u * 4 + v].pos.z;
            if i + 2 < xs.len() {
                let right = surfaces[&[key(x[1]), key(xs[i + 2]), key(y[0]), key(y[1])]];
                for v in 0..4 {
                    if !derivative(
                        z(net, 3, v),
                        z(net, 2, v),
                        D::from_f64(x[1])?.sub(D::from_f64(x[0])?)?.to_f64()?,
                        z(right, 1, v),
                        z(right, 0, v),
                        D::from_f64(xs[i + 2])?.sub(D::from_f64(x[1])?)?.to_f64()?,
                    )? {
                        return Err(bad("bicubic shared seam derivative mismatch"));
                    }
                }
            }
            if j + 2 < ys.len() {
                let top = surfaces[&[key(x[0]), key(x[1]), key(y[1]), key(ys[j + 2])]];
                for u in 0..4 {
                    if !derivative(
                        z(net, u, 3),
                        z(net, u, 2),
                        D::from_f64(y[1])?.sub(D::from_f64(y[0])?)?.to_f64()?,
                        z(top, u, 1),
                        z(top, u, 0),
                        D::from_f64(ys[j + 2])?.sub(D::from_f64(y[1])?)?.to_f64()?,
                    )? {
                        return Err(bad("bicubic shared seam derivative mismatch"));
                    }
                }
            }
        }
    }
    for (edge, id) in emap {
        let boundary = edge[0][0] == edge[1][0]
            && (edge[0][0] == key(xs[0]) || edge[0][0] == key(*xs.last().unwrap()))
            || edge[0][1] == edge[1][1]
                && (edge[0][1] == key(ys[0]) || edge[0][1] == key(*ys.last().unwrap()));
        if uses.get(&id) != Some(&(if boundary { 1 } else { 2 })) {
            return Err(bad(
                "bicubic edge incidence disagrees with rectangular tiling",
            ));
        }
    }
    Ok(())
}
fn clamped_grid(grid: [[Vec3; 4]; 4], t: f64) -> R<[[Vec3; 4]; 4]> {
    if !t.is_finite()
        || t <= 0.
        || grid
            .iter()
            .flatten()
            .any(|p| ![p.x, p.y, p.z].into_iter().all(f64::is_finite))
    {
        return Err(bad("invalid finite source controls or tolerance"));
    }
    let mut b = [[Vec3::zero(); 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            b[i][j] = Vec3::new(
                coefficient(&grid, i, j, |p| p.x)?,
                coefficient(&grid, i, j, |p| p.y)?,
                coefficient(&grid, i, j, |p| p.z)?,
            );
        }
    }
    Ok(b)
}
/// Exact one-span bicubic limit of a uniform regular 4x4 source control net.
/// This is an open natural face, not a closed SubD conversion.
pub fn regular_subd_limit_patch(id: BodyId, grid: [[Vec3; 4]; 4], t: f64) -> R<BrepBodyV2> {
    let b = clamped_grid(grid, t)?;
    let surface = surface(b)?;
    let edge = |p: [Vec3; 4]| -> R<(Curve3D, ParameterRange)> {
        let curve = NurbsCurve::new(
            3,
            KNOTS.to_vec(),
            p.into_iter().map(ControlPoint::unweighted).collect(),
            false,
        )?;
        Ok((Curve3D::NurbsCurve { curve }, UNIT))
    };
    let supports = [
        edge([b[0][0], b[1][0], b[2][0], b[3][0]])?,
        edge(b[3])?,
        edge([b[0][3], b[1][3], b[2][3], b[3][3]])?,
        edge(b[0])?,
    ];
    let body = sweep_extrude::patch(
        id,
        Surface3D::NurbsSurface { surface },
        SurfaceDomain { u: UNIT, v: UNIT },
        [b[0][0], b[3][0], b[3][3], b[0][3]],
        supports,
        t,
    )?;
    certify_sheet(&body, t)?;
    validate::validate(&body, t)?;
    Ok(body)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cage() -> [[Vec3; 4]; 4] {
        std::array::from_fn(|u| {
            std::array::from_fn(|v| {
                Vec3::new(
                    6. * u as f64,
                    6. * v as f64,
                    if u == 1 && v == 1 { 36. } else { 0. },
                )
            })
        })
    }
    #[test]
    fn actual_bicubic_limit_natural_patch() {
        let g = cage();
        let b = regular_subd_limit_patch(BodyId("subd".into()), g, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        assert_eq!(b.edges.len(), 4);
        assert!(b
            .edges
            .iter()
            .all(|e| matches!(&e.curve,Curve3D::NurbsCurve{curve} if curve.degree==3)));
        let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
            panic!()
        };
        assert_eq!(surface.control_points[0].pos, Vec3::new(6., 6., 16.));
        assert_eq!(surface.control_points[15].pos, Vec3::new(12., 12., 1.));
        for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let text = step_io::write_step(&b, schema).unwrap();
            let imported = step_io::read_step(&text).unwrap();
            assert_eq!(imported.shells[0].kind, ShellKind::Open);
            assert!(imported.faces.iter().any(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if s.degree_u==3&&s.degree_v==3&&s.control_points==surface.control_points)));
        }
    }
    #[test]
    fn inexact_and_degenerate_refusal() {
        let mut g = cage();
        g[1][1].z = 1.;
        assert!(regular_subd_limit_patch(BodyId("bad".into()), g, 1e-9).is_err());
        let g = [[Vec3::zero(); 4]; 4];
        assert!(regular_subd_limit_patch(BodyId("bad".into()), g, 1e-9).is_err());
    }
}
/// Regular source span with source cage-corner indices (not sampled points).
#[derive(Debug, Clone, PartialEq)]
pub struct RegularSubdSpan {
    pub source_face: usize,
    pub corners: [usize; 4],
    pub controls: [[Vec3; 4]; 4],
}
/// Stitch a complete rectangular collection of exact regular graph patches.
/// Adjacent natural borders share one original-corner-keyed cubic master.
/// The resulting shell is open; no arbitrary extraordinary or closed cage
/// is purported to be a finite exact bicubic patch set.
#[path = "subd_periodic.rs"]
pub(super) mod periodic;
pub fn regular_subd_limit_sheet(id: BodyId, spans: &[RegularSubdSpan], t: f64) -> R<BrepBodyV2> {
    stitch_spans(id,spans,t,false)
}
/// Complete exact periodic regular Catmull-Clark limit, admitted only after
/// a coherent source cage proof and independent persisted geometric proof.
pub fn regular_subd_limit_closed(id: BodyId, spans: &[RegularSubdSpan], t: f64) -> R<BrepBodyV2> {
    periodic::certify_source_spans(spans)?;
    stitch_spans(id,spans,t,true)
}
fn stitch_spans(id: BodyId, spans: &[RegularSubdSpan], t: f64, closed:bool) -> R<BrepBodyV2> {
    use std::collections::{BTreeMap, BTreeSet};
    use tomo_geom::Plane;
    if spans.is_empty() || spans.len() > 64 || id.0.trim().is_empty() {
        return Err(bad("bounded nonempty regular span set required"));
    }
    let mut ss = spans.to_vec();
    ss.sort_by_key(|s| s.source_face);
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy())?,
        shells: vec![Shell {
            id: ShellId(if closed{"subd-closed"}else{"subd-sheet"}.into()),
            kind: if closed{ShellKind::Outer}else{ShellKind::Open},
            faces: vec![],
        }],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let mut fs = BTreeSet::new();
    let mut vertices = BTreeMap::<usize, Vec3>::new();
    let mut masters = BTreeMap::<(usize, usize), Edge>::new();
    let mut uses = BTreeMap::<EdgeId, Vec<usize>>::new();
    let vkey = |i: usize| VertexId(format!("source-v/{i}"));
    for src in ss {
        if !fs.insert(src.source_face)
            || src.corners.into_iter().collect::<BTreeSet<_>>().len() != 4
        {
            return Err(bad("duplicated source face or corner"));
        }
        let s = surface(clamped_grid(src.controls, t)?)?;
        let ss = sides(&s);
        let f = FaceId(format!("source-f/{}", src.source_face));
        let l = LoopId(format!("source-l/{}", src.source_face));
        let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let mut cs = vec![];
        for k in 0..4 {
            let a = src.corners[k];
            let z = src.corners[(k + 1) % 4];
            let pts = ss[k];
            for (idx, p) in [(a, pts[0]), (z, pts[3])] {
                if vertices.insert(idx, p).is_some_and(|old| old != p) {
                    return Err(bad("source corner limit positions disagree"));
                }
            }
            let (forward, pair) = if a < z {
                (true, (a, z))
            } else {
                (false, (z, a))
            };
            let mut controls = pts.map(ControlPoint::unweighted);
            if !forward {
                controls.reverse();
            }
            let e = Edge {
                id: EdgeId(format!("source-e/{}/{}", pair.0, pair.1)),
                start: vkey(pair.0),
                end: vkey(pair.1),
                curve: Curve3D::NurbsCurve {
                    curve: NurbsCurve::new(
                        3,
                        KNOTS.to_vec(),
                        controls.into_iter().collect(),
                        false,
                    )?,
                },
                domain: UNIT,
            };
            if masters
                .insert(pair, e.clone())
                .is_some_and(|previous| previous != e)
            {
                return Err(bad(
                    "adjacent limit patches have different exact border masters",
                ));
            }
            let c = Coedge {
                id: CoedgeId(format!("source-c/{}/{}", src.source_face, k)),
                edge: e.id.clone(),
                twin: None,
                orientation: if forward {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve: PCurve2D::Line {
                    start: uv[k],
                    end: uv[(k + 1) % 4],
                    domain: UNIT,
                },
            };
            uses.entry(e.id).or_default().push(b.coedges.len());
            cs.push(c.id.clone());
            b.coedges.push(c);
        }
        b.loops.push(Loop {
            id: l.clone(),
            coedges: cs,
        });
        b.faces.push(Face {
            id: f.clone(),
            surface: Surface3D::NurbsSurface { surface: s },
            domain: SurfaceDomain { u: UNIT, v: UNIT },
            orientation: Orientation::Forward,
            outer_loop: Some(l),
            inner_loops: vec![],
        });
        b.shells[0].faces.push(f);
    }
    b.vertices = vertices
        .into_iter()
        .map(|(i, position)| Vertex {
            id: vkey(i),
            position,
        })
        .collect();
    b.edges = masters.into_values().collect();
    for indices in uses.values() {
        match indices.as_slice() {
            [_] if !closed => {}
            [i, j] if b.coedges[*i].orientation != b.coedges[*j].orientation => {
                let a = b.coedges[*i].id.clone();
                let z = b.coedges[*j].id.clone();
                b.coedges[*i].twin = Some(z);
                b.coedges[*j].twin = Some(a)
            }
            _ => return Err(bad("nonmanifold original cage seam")),
        }
    }
    if closed{periodic::certificate(&b,t)?;}else{certify_sheet(&b,t)?;}
    validate::validate(&b, t)?;
    Ok(b)
}
#[cfg(test)]
mod seam_tests {
    use super::*;
    #[test]
    fn two_genuine_regular_bicubic_spans_share_exact_c1_master() {
        let spans: Vec<_> = (0..2)
            .map(|k| RegularSubdSpan {
                source_face: k,
                corners: [
                    4 * (k + 1) + 1,
                    4 * (k + 2) + 1,
                    4 * (k + 2) + 2,
                    4 * (k + 1) + 2,
                ],
                controls: std::array::from_fn(|u| {
                    std::array::from_fn(|v| {
                        Vec3::new(
                            3. * (u + k) as f64,
                            3. * v as f64,
                            if u + k == 2 && v == 1 { 36. } else { 0. },
                        )
                    })
                }),
            })
            .collect();
        let b = regular_subd_limit_sheet(BodyId("two-spans".into()), &spans, 1e-9).unwrap();
        assert_eq!(
            (
                b.faces.len(),
                b.vertices.len(),
                b.edges.len(),
                b.coedges.len()
            ),
            (2, 6, 7, 8)
        );
        let e = b
            .edges
            .iter()
            .find(|e| b.coedges.iter().filter(|c| c.edge == e.id).count() == 2)
            .unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            panic!()
        };
        assert_eq!(
            curve
                .control_points
                .iter()
                .map(|p| p.pos.z)
                .collect::<Vec<_>>(),
            [16., 16., 8., 4.]
        );
        for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let raw = step_io::write_step(&b, schema).unwrap();
            let back = step_io::read_step(&raw).unwrap();
            assert_eq!(back.shells[0].kind, ShellKind::Open);
            assert_eq!(back.faces.len(), 2);
            assert_eq!(back.edges.len(), 7);
            let mut bad = b.clone();
            let edge = bad.edges.iter_mut().find(|v| v.id == e.id).unwrap();
            let Curve3D::NurbsCurve { curve } = &mut edge.curve else {
                panic!()
            };
            curve.control_points[1].pos.z = curve.control_points[1].pos.z.next_up();
            assert!(validate::validate(&bad, 1e-9).is_err());
        }
    }
}
#[cfg(test)]
mod metric_tests {
    use super::*;
    #[test]
    fn shallow_true_bicubic_surface_area_interval_and_no_solid_volume() {
        let c = std::array::from_fn(|u| {
            std::array::from_fn(|v| {
                Vec3::new(
                    3. * u as f64,
                    3. * v as f64,
                    if u == 1 && v == 1 { 36. / 1048576. } else { 0. },
                )
            })
        });
        let b = regular_subd_limit_patch(BodyId("shallow-metric".into()), c, 1e-9).unwrap();
        let a = crate::brep::v2::measure::spline_area_bounds(&b, 1e-9, 1e-6).unwrap();
        assert!(a.upper - a.lower <= 1e-6 && a.lower >= 9. - 1e-6 && a.upper <= 9. + 1e-6);
        assert!(crate::brep::v2::measure::volume_centroid(&b, 1e-9).is_err());
    }
}
