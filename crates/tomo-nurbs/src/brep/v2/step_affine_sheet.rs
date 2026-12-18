use super::super::affine_trim::{quadratic, Chart};
use super::affine_mm as mm;
use super::*;

const MAX_EDGES: usize = 256;
const MAX_HOLES: usize = 16;
const TOL: f64 = 1e-9;
type UV = [f64; 2];

// ISO FACE.bounds is a set, while native face.inner_loops is ordered.
// Pick one total order over persistent IDs, not over circle area, source
// STEP instance numbers, or an author's physical record arrangement.
fn loop_order(a: &LoopId, b: &LoopId) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Greater, Less};
    let (a, b) = (a.0.as_bytes(), b.0.as_bytes());
    let numeric = |s: &[u8]| {
        !s.is_empty() && (s.len() == 1 || s[0] != b'0') && s.iter().all(u8::is_ascii_digit)
    };
    match (numeric(a), numeric(b)) {
        (true, true) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
        (true, false) => Less,
        (false, true) => Greater,
        (false, false) => a.cmp(b),
    }
}

fn one(v: &Val) -> R<u64> {
    let ids = v.refs()?;
    let [id] = ids.as_slice() else {
        return Err(err("one affine STEP item required"));
    };
    Ok(*id)
}
fn linear(c: &crate::NurbsCurve) -> R<ParameterRange> {
    c.validate()?;
    let (min, max) = c.domain();
    let p = &c.control_points;
    check(
        !c.closed
            && c.degree == 1
            && p.len() == 2
            && p[0].weight == p[1].weight
            && (1e-250..=1e250).contains(&p[0].weight)
            && c.knots == [min, min, max, max],
        "affine STEP edge must retain a complete degree-one constant-weight spline",
    )?;
    Ok(ParameterRange { min, max })
}
fn same_lift(chart: &Chart, s: UV, z: UV, c: &crate::NurbsCurve, a: Vec3, b: Vec3) -> R<()> {
    check(
        chart.exact_lift(s) == Some(c.control_points[0].pos)
            && chart.exact_lift(z) == Some(c.control_points[1].pos)
            && c.control_points[0].pos == a
            && c.control_points[1].pos == b,
        "affine STEP pcurve does not exactly lift to its authored edge and vertices",
    )
}
fn native_grid(f: &Face) -> Option<mm::Grid> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return None;
    };
    let cp = s
        .control_points
        .iter()
        .map(|p| mm::recovered_mm(p.pos))
        .collect::<Option<Vec<_>>>()?;
    let cp = cp.try_into().ok()?;
    let lo = mm::recovered_uv([f.domain.u.min, f.domain.v.min])?;
    let hi = mm::recovered_uv([f.domain.u.max, f.domain.v.max])?;
    mm::Grid::new(cp, lo, hi).ok()
}
fn recover_lift(grid: &mm::Grid, start: UV, end: UV, curve: &crate::NurbsCurve) -> Option<bool> {
    let a = mm::recovered_uv(start)?;
    let b = mm::recovered_uv(end)?;
    let p = mm::recovered_mm(curve.control_points[0].pos)?;
    let q = mm::recovered_mm(curve.control_points[1].pos)?;
    Some(grid.lift_matches(a, p) && grid.lift_matches(b, q))
}
pub(super) fn emit_mm(b: &BrepBodyV2) -> R<bool> {
    let [f] = b.faces.as_slice() else {
        return Ok(false);
    };
    let Some(chart) = super::super::affine_trim::open_with_hole(b, f) else {
        return Ok(false);
    };
    if b.placement != identity()?
        || !(1..=MAX_HOLES).contains(&f.inner_loops.len())
        || b.edges.len() > MAX_EDGES
    {
        return Ok(false);
    }
    let Some(grid) = native_grid(f) else {
        return Ok(false);
    };
    let mut needed = false;
    for c in &b.coedges {
        let Some(e) = b.edges.iter().find(|e| e.id == c.edge) else {
            return Ok(false);
        };
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            return Ok(false);
        };
        let PCurve2D::Line {
            mut start,
            mut end,
            domain,
        } = c.pcurve
        else {
            return Ok(false);
        };
        if linear(curve)? != e.domain
            || domain != e.domain
            || mm::recovered_uv([domain.min, domain.max]).is_none()
        {
            return Ok(false);
        }
        if c.orientation == Orientation::Reversed {
            std::mem::swap(&mut start, &mut end);
        }
        if !recover_lift(&grid, start, end, curve).unwrap_or(false) {
            return Ok(false);
        }
        needed |= chart.exact_lift(start) != Some(curve.control_points[0].pos)
            || chart.exact_lift(end) != Some(curve.control_points[1].pos);
    }
    Ok(needed)
}

pub(super) fn writer<'a>(
    w: &mut Writer,
    b: &'a BrepBodyV2,
    f: &'a Face,
    surfaces: &mut HashMap<&'a FaceId, u64>,
    edge_pcs: &mut HashMap<&'a EdgeId, Vec<u64>>,
) -> R<()> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(err(
            "affine STEP polygon requires the original spline surface",
        ));
    };
    check(
        (1..=MAX_HOLES).contains(&f.inner_loops.len()),
        "affine STEP polygonal cutout count exceeds bounded profile",
    )?;
    check(
        f.inner_loops
            .windows(2)
            .all(|x| loop_order(&x[0], &x[1]).is_lt()),
        "affine STEP inner loops must have canonical persistent-ID order",
    )?;
    let chart = super::super::affine_trim::open_with_hole(b, f)
        .ok_or_else(|| err("trimmed spline is not a certified affine open sheet"))?;
    check(
        !b.edges.is_empty() && b.edges.len() <= MAX_EDGES && b.edges.len() == b.coedges.len(),
        "affine STEP edge budget or free-edge count invalid",
    )?;
    super::super::validate::validate(b, TOL)?;
    let source_grid = if w.affine_mm {
        Some(
            native_grid(f)
                .ok_or_else(|| err("cannot reconstruct exact millimetre STEP control grid"))?,
        )
    } else {
        None
    };
    let mut records = Vec::new();
    let mut seen = BTreeSet::new();
    for c in &b.coedges {
        check(
            c.twin.is_none() && seen.insert(&c.edge),
            "affine STEP edge requires one free coedge",
        )?;
        let e = b
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| err("missing affine STEP edge"))?;
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            return Err(err(
                "affine STEP must retain the original degree-one edge spline",
            ));
        };
        let PCurve2D::Line {
            mut start,
            mut end,
            domain,
        } = c.pcurve
        else {
            return Err(err("affine STEP requires explicit linear pcurve"));
        };
        if c.orientation == Orientation::Reversed {
            std::mem::swap(&mut start, &mut end);
        }
        let vertex = |id: &VertexId| {
            b.vertices
                .iter()
                .find(|v| v.id == *id)
                .map(|v| v.position)
                .ok_or_else(|| err("missing affine STEP vertex"))
        };
        check(
            linear(curve)? == e.domain && domain == e.domain,
            "affine STEP pcurve and edge must retain the same complete parameter interval",
        )?;
        let (a, z) = (vertex(&e.start)?, vertex(&e.end)?);
        if let Some(grid) = &source_grid {
            check(
                recover_lift(grid, start, end, curve) == Some(true)
                    && a == curve.control_points[0].pos
                    && z == curve.control_points[1].pos,
                "cannot reconstruct exact millimetre STEP trim or vertices",
            )?;
        } else {
            same_lift(&chart, start, end, curve, a, z)?;
        }
        let uv = crate::NurbsCurve::new(
            1,
            curve.knots.clone(),
            [start, end]
                .map(|q| crate::ControlPoint::new(Vec3::new(q[0], q[1], 0.), 1.))
                .to_vec(),
            false,
        )?;
        records.push((&e.id, uv));
    }
    let support = spline_entity(w, s)?;
    let ctx = w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    surfaces.insert(&f.id, support);
    for (edge, uv) in records {
        let curve = write_curve(w, &uv, true)?;
        let rep = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{curve}),#{ctx})"));
        let pc = w.put(format!("PCURVE('',#{support},#{rep})"));
        edge_pcs.insert(edge, vec![pc]);
    }
    Ok(())
}

fn spline_curve_entity(v: &Val) -> bool {
    v.is("B_SPLINE_CURVE_WITH_KNOTS")
        || matches!(v,Val::List(parts) if parts.iter().any(|x|x.is("B_SPLINE_CURVE")))
}
fn spline_support(v: &Val) -> bool {
    v.is("B_SPLINE_SURFACE_WITH_KNOTS")
        || matches!(v, Val::List(parts) if parts.iter().any(|x| x.is("B_SPLINE_SURFACE")))
}
pub(super) fn candidate(d: &Data, shell: &[Val]) -> R<bool> {
    let faces = shell[1].refs()?;
    let [id] = faces.as_slice() else {
        return Ok(false);
    };
    let f = d.args(*id, "ADVANCED_FACE", 4)?;
    Ok(f[1].refs()?.len() > 1 && spline_support(d.get(f[2].id()?)?))
}

pub(super) fn read(
    d: &Data,
    scale: f64,
    shell_id: u64,
    body_id: BodyId,
    placement: RigidPlacement,
) -> R<BrepBodyV2> {
    let shell = d.args(shell_id, "OPEN_SHELL", 2)?;
    let face_id = one(&shell[1])?;
    let f = d.args(face_id, "ADVANCED_FACE", 4)?;
    let support = f[2].id()?;
    let bounds = f[1].refs()?;
    check(
        (2..=1 + MAX_HOLES).contains(&bounds.len())
            && bounds.iter().collect::<BTreeSet<_>>().len() == bounds.len(),
        "affine STEP polygonal cutout count or bound ownership invalid",
    )?;
    check(
        d.0.values().filter(|x| spline_support(x)).count() == 1,
        "affine STEP requires only one original surface support",
    )?;
    // Only the single affine mm source/identity-pose lane uses exact
    // decimal proof. Other STEP shapes and the established pose read path
    // still use their existing codec.
    let source_mm = scale == 0.001 && placement == identity()?;
    if source_mm {
        mm::exact_identity_origins(d)?;
    }
    let xyz = |p| {
        if source_mm {
            Ok(mm::metres(mm::mm_xyz(d, p)?))
        } else {
            Ok(d.triple(p, "CARTESIAN_POINT")? * scale)
        }
    };
    let surface = natural_surface_xyz(d, support, xyz)?;
    let chart = quadratic(&surface)
        .ok_or_else(|| err("trimmed STEP spline is not a certified affine quadratic sheet"))?;
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let source_grid = if source_mm {
        let net = mm::surface_points(d, support)?
            .into_iter()
            .map(|p| mm::mm_xyz(d, p))
            .collect::<R<Vec<_>>>()?
            .try_into()
            .map_err(|_| err("source surface needs nine control points"))?;
        let lo = mm::recovered_uv([u0, v0])
            .ok_or_else(|| err("source chart minimum is not exact on UV grid"))?;
        let hi = mm::recovered_uv([u1, v1])
            .ok_or_else(|| err("source chart maximum is not exact on UV grid"))?;
        Some(mm::Grid::new(net, lo, hi)?)
    } else {
        None
    };

    let orientation = f[3].sense()?;
    let mut vertex = BTreeMap::new();
    for (&id, v) in &d.0 {
        if v.is("VERTEX_POINT") {
            let a = v.args("VERTEX_POINT", 2)?;
            vertex.insert(
                id,
                Vertex {
                    id: VertexId(name(&a[0], id)?),
                    position: xyz(a[1].id()?)?,
                },
            );
        }
    }
    check(
        (6..=MAX_EDGES).contains(&vertex.len()),
        "affine STEP edge budget invalid",
    )?;
    let mut edges = BTreeMap::new();
    let mut trims = BTreeMap::<u64, (UV, UV)>::new();
    let mut pcs = BTreeSet::new();
    let mut definitions = BTreeSet::new();
    let mut curve_entities = BTreeSet::new();
    let mut wrappers = BTreeSet::new();
    for (&id, v) in &d.0 {
        if !v.is("EDGE_CURVE") {
            continue;
        }
        let a = v.args("EDGE_CURVE", 5)?;
        check(
            a[4].sense()? == Orientation::Forward,
            "affine STEP edge support must be forward",
        )?;
        let s = vertex
            .get(&a[1].id()?)
            .ok_or_else(|| err("missing affine STEP edge start"))?;
        let z = vertex
            .get(&a[2].id()?)
            .ok_or_else(|| err("missing affine STEP edge end"))?;
        let wire = a[3].id()?;
        check(wrappers.insert(wire), "reused affine STEP edge wrapper")?;
        let wrapper = d.args(wire, "SURFACE_CURVE", 4)?;
        check(
            wrapper[3].atom()? == ".CURVE_3D.",
            "unsupported affine STEP master representation",
        )?;
        let pc = one(&wrapper[2])?;
        check(pcs.insert(pc), "reused affine STEP pcurve")?;
        let p = d.args(pc, "PCURVE", 3)?;
        check(
            p[1].id()? == support,
            "affine STEP pcurve belongs to a foreign support",
        )?;
        let e_id = wrapper[1].id()?;
        let def = p[2].id()?;
        let uv_id = parametric_item(d, def)?;
        check(
            definitions.insert(def) && curve_entities.insert(e_id) && curve_entities.insert(uv_id),
            "reused affine STEP curve or parametric definition",
        )?;
        let e = spline_curve_xyz(d, e_id, scale, false, xyz)?;
        let uv = spline_curve(d, uv_id, 1., true)?;
        let domain = linear(&e)?;
        check(linear(&uv)?==domain && uv.control_points[0].weight==1.,
            "affine STEP pcurve and edge must retain the same complete parameter interval with canonical UV weight")?;
        let q = |i: usize| {
            let p = uv.control_points[i].pos;
            [p.x, p.y]
        };
        if let Some(grid) = &source_grid {
            let e_xyz = mm::curve_points(d, e_id, false)?;
            let e_uv = mm::curve_points(d, uv_id, true)?;
            let ([a_xyz, z_xyz], [a_uv, z_uv]) = (e_xyz.as_slice(), e_uv.as_slice()) else {
                return Err(err("source affine trim must have two control points"));
            };
            let source_a = mm::mm_xyz(d, *a_xyz)?;
            let source_z = mm::mm_xyz(d, *z_xyz)?;
            let source_vertex =
                |v: &Val| mm::mm_xyz(d, d.args(v.id()?, "VERTEX_POINT", 2)?[1].id()?);
            check(
                source_a == source_vertex(&a[1])?
                    && source_z == source_vertex(&a[2])?
                    && grid.lift_matches(mm::exact_uv(d, *a_uv)?, source_a)
                    && grid.lift_matches(mm::exact_uv(d, *z_uv)?, source_z),
                "source millimetre affine pcurve does not exactly lift to the edge and vertices",
            )?;
        } else {
            same_lift(&chart, q(0), q(1), &e, s.position, z.position)?;
        }
        trims.insert(id, (q(0), q(1)));
        edges.insert(
            id,
            Edge {
                id: EdgeId(name(&a[0], id)?),
                start: s.id.clone(),
                end: z.id.clone(),
                curve: Curve3D::NurbsCurve { curve: e },
                domain,
            },
        );
        check(edges.len() <= MAX_EDGES, "affine STEP edge budget exceeded")?;
    }
    let mut loop_rows = BTreeMap::new();
    let mut coedges = BTreeMap::new();
    let mut inner = Vec::new();
    let mut outer = None;
    let mut loop_ids = BTreeSet::new();
    let mut associated_edges = BTreeSet::new();
    let mut associated_vertices = BTreeSet::new();
    for id in bounds {
        let outside = d.get(id)?.is("FACE_OUTER_BOUND");
        let a = d.args(
            id,
            if outside {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            },
            3,
        )?;
        check(
            a[2].sense()? == Orientation::Forward,
            "reversed affine STEP bound unsupported",
        )?;
        let raw_loop = a[1].id()?;
        let l = d.args(raw_loop, "EDGE_LOOP", 2)?;
        let lid = LoopId(name(&l[0], raw_loop)?);
        check(
            loop_ids.insert(lid.clone()),
            "duplicate persistent affine STEP loop id",
        )?;
        let mut uses = Vec::new();
        let oriented = l[1].refs()?;
        check(
            (3..=MAX_EDGES).contains(&oriented.len()),
            "invalid affine STEP ring size",
        )?;
        for id in oriented {
            let e = d.args(id, "ORIENTED_EDGE", 5)?;
            check(
                e[1].atom()? == "*" && e[2].atom()? == "*",
                "expected derived affine STEP edge vertices",
            )?;
            let raw_edge = e[3].id()?;
            check(
                associated_edges.insert(raw_edge),
                "open affine STEP edge must belong to only one loop use",
            )?;
            let edge = edges
                .get(&raw_edge)
                .ok_or_else(|| err("missing affine STEP edge"))?;
            let (s, z) = *trims
                .get(&raw_edge)
                .ok_or_else(|| err("missing affine STEP trim"))?;
            associated_vertices.insert(&edge.start);
            associated_vertices.insert(&edge.end);
            let orientation = e[4].sense()?;
            let (start, end) = if orientation == Orientation::Forward {
                (s, z)
            } else {
                (z, s)
            };
            let cid = CoedgeId(name(&e[0], id)?);
            let c = Coedge {
                id: cid.clone(),
                edge: edge.id.clone(),
                twin: None,
                orientation,
                pcurve: PCurve2D::Line {
                    start,
                    end,
                    domain: edge.domain,
                },
            };
            check(
                coedges.insert(id, c).is_none(),
                "reused affine STEP oriented edge",
            )?;
            uses.push(cid);
        }
        check(
            loop_rows
                .insert(
                    raw_loop,
                    Loop {
                        id: lid.clone(),
                        coedges: uses,
                    },
                )
                .is_none(),
            "reused affine STEP loop",
        )?;
        if outside {
            check(
                outer.replace(lid).is_none(),
                "multiple affine STEP outer bounds",
            )?;
        } else {
            inner.push(lid);
        }
    }
    let n = edges.len();
    check(
        d.0.values().filter(|v| spline_curve_entity(v)).count() == curve_entities.len(),
        "orphan affine STEP spline curve",
    )?;

    check(
        associated_edges.len() == n && associated_vertices.len() == vertex.len(),
        "unowned affine STEP edges or vertices",
    )?;
    let l = loop_rows.len();
    check(
        l > 1 && !inner.is_empty(),
        "affine STEP sheet needs a closed outer and an inner loop",
    )?;
    for (k, count) in [
        ("SURFACE_OF_LINEAR_EXTRUSION", 0),
        ("SURFACE_OF_REVOLUTION", 0),
        ("PLANE", 0),
        ("CYLINDRICAL_SURFACE", 0),
        ("CONICAL_SURFACE", 0),
        ("TOROIDAL_SURFACE", 0),
        ("SPHERICAL_SURFACE", 0),
        ("GEOMETRIC_CURVE_SET", 0),
        ("TRIMMED_CURVE", 0),
        ("LINE", 0),
        ("DEFINITIONAL_REPRESENTATION", definitions.len()),
        ("SEAM_EDGE", 0),
        ("SEAM_CURVE", 0),
        ("CLOSED_SHELL", 0),
        ("MANIFOLD_SOLID_BREP", 0),
        ("OPEN_SHELL", 1),
        ("SHELL_BASED_SURFACE_MODEL", 1),
        ("ADVANCED_FACE", 1),
        ("FACE_OUTER_BOUND", 1),
        ("FACE_BOUND", l - 1),
        ("EDGE_LOOP", l),
        ("ORIENTED_EDGE", n),
        ("SURFACE_CURVE", n),
        ("PCURVE", n),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == count,
            "orphan or surplus affine STEP topology",
        )?;
    }
    inner.sort_by(loop_order);
    let face_id = FaceId(name(&f[0], face_id)?);
    let b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: body_id,
        placement,
        shells: vec![Shell {
            id: ShellId(name(&shell[0], shell_id)?),
            kind: ShellKind::Open,
            faces: vec![face_id.clone()],
        }],
        faces: vec![Face {
            id: face_id,
            surface: Surface3D::NurbsSurface { surface },
            domain: SurfaceDomain {
                u: ParameterRange { min: u0, max: u1 },
                v: ParameterRange { min: v0, max: v1 },
            },
            orientation,
            outer_loop: Some(outer.ok_or_else(|| err("missing affine STEP outer bound"))?),
            inner_loops: inner,
        }],
        loops: loop_rows.into_values().collect(),
        coedges: coedges.into_values().collect(),
        edges: edges.into_values().collect(),
        vertices: vertex.into_values().collect(),
    };
    super::super::validate::validate(&b, TOL)?;
    Ok(b)
}

#[cfg(test)]
#[path = "step_affine_sheet_tests.rs"]
mod tests;
