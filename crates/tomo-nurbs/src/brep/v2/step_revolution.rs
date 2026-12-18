use super::*;

const ORBIT: ParameterRange = ParameterRange { min: 0., max: TURN };
const TOL: f64 = 1e-9;
use std::f64::consts::{FRAC_PI_2, PI};
fn cardinal_partial(a: f64) -> bool {
    a == FRAC_PI_2 || a == PI || a == PI + FRAC_PI_2
}

fn bounded(curve: &crate::NurbsCurve, origin: Vec3, direction: Vec3) -> R<()> {
    check(
        curve.degree == 2
            && curve.control_points.len() == 3
            && direction == Vec3::unit_z()
            && curve
                .control_points
                .iter()
                .all(|p| p.pos.x - origin.x > TOL && p.pos.y == origin.y)
            && curve
                .control_points
                .windows(2)
                .all(|p| p[1].pos.z - p[0].pos.z > TOL),
        "expected one rising off-axis quadratic meridian in the local XZ plane",
    )?;
    super::super::sweep_extrude::validate_revolution_profile(curve, origin, direction, TURN, TOL)
}

type Ends = ([f64; 2], [f64; 2]);
fn side(edges: Ends, u: ParameterRange, angle: f64) -> R<usize> {
    let t0 = u.min;
    let t1 = u.max;
    [
        ([0., t0], [0., t1]),
        ([0., t1], [angle, t1]),
        ([angle, t0], [angle, t1]),
        ([0., t0], [angle, t0]),
    ]
    .iter()
    .position(|x| *x == edges)
    .ok_or_else(|| err("foreign or reversed revolution chart side"))
}

fn certify_partial_meridian(
    start: &crate::NurbsCurve,
    end: &crate::NurbsCurve,
    o: Vec3,
    angle: f64,
) -> R<()> {
    use super::super::measure::Iv;
    check(
        start.degree == end.degree
            && start.knots == end.knots
            && !end.closed
            && start.control_points.len() == end.control_points.len(),
        "foreign partial STEP end meridian basis",
    )?;
    let i = Iv::exact;
    let quarter = if angle == FRAC_PI_2 {
        0.25
    } else if angle == PI {
        0.5
    } else {
        0.75
    };
    let an = Iv {
        lo: TURN.next_down(),
        hi: TURN.next_up(),
    }
    .scale(quarter)
    .minus(i(angle));
    let angle_error = i(an.lo.abs().max(an.hi.abs()));
    for (p, q) in start.control_points.iter().zip(&end.control_points) {
        let r = i(p.pos.x).minus(i(o.x));
        let (x, y) = if angle == FRAC_PI_2 {
            (i(o.x), i(o.y).plus(r))
        } else if angle == PI {
            (i(o.x).minus(r), i(o.y))
        } else {
            (i(o.x), i(o.y).minus(r))
        };
        let norm = |q: Iv| q.lo.abs().max(q.hi.abs());
        let delta = i(norm(x.minus(i(q.pos.x))))
            .plus(i(norm(y.minus(i(q.pos.y)))))
            .plus(i(norm(i(p.pos.z).minus(i(q.pos.z)))))
            .plus(i(norm(r)).times(angle_error));
        check(
            p.weight == q.weight && delta.hi.is_finite() && delta.hi <= TOL,
            "partial STEP end meridian is not the rotated full control curve",
        )?;
    }
    Ok(())
}

fn source_weights(d: &Data, id: u64, n: usize) -> R<Vec<(String, i32)>> {
    let v = d.get(id)?;
    if v.is("B_SPLINE_CURVE_WITH_KNOTS") {
        return Ok(vec![("1".into(), 0); n]);
    }
    let weights = parts(v.list()?, "RATIONAL_B_SPLINE_CURVE", 1)?[0].list()?;
    check(weights.len() == n, "partial STEP raw weight count differs")?;
    weights
        .iter()
        .map(super::affine_mm::normalized_positive)
        .collect()
}

pub(super) struct WriterPlan<'a> {
    pub(super) face: &'a FaceId,
    pub(super) support: u64,
    pub(super) meridian: u64,
    pub(super) seam: &'a EdgeId,
    pub(super) full: bool,
    pub(super) edge_pcs: HashMap<&'a EdgeId, Vec<u64>>,
    pub(super) seam_pcs: HashMap<&'a CoedgeId, u64>,
}

pub(super) fn prepare<'a>(w: &mut Writer, b: &'a BrepBodyV2) -> R<WriterPlan<'a>> {
    let ([face], [shell]) = (b.faces.as_slice(), b.shells.as_slice()) else {
        return Err(err("one revolved open sheet required"));
    };
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin,
        axis_direction,
    } = &face.surface
    else {
        return Err(err("revolved STEP sheet requires a NURBS meridian"));
    };
    let angle = face.domain.v.max;
    let full = angle == TURN;
    check(
        shell.kind == ShellKind::Open
            && face.orientation == Orientation::Forward
            && face.domain.v.min == 0.
            && (full || cardinal_partial(angle)),
        "STEP revolution supports a forward 90, 180, 270 or 360 degree sheet",
    )?;
    bounded(curve, *axis_origin, *axis_direction)?;
    super::super::validate::validate(b, TOL)?;
    let seam = b
        .edges
        .iter()
        .find(|e| matches!(&e.curve, Curve3D::NurbsCurve { curve: c } if c == curve))
        .ok_or_else(|| err("edge must preserve the authored meridian exactly"))?;
    let meridian = write_curve(w, curve, false)?;
    let o = w.triple("CARTESIAN_POINT", *axis_origin)?;
    let n = w.triple("DIRECTION", *axis_direction)?;
    let axis = w.put(format!("AXIS1_PLACEMENT('',#{o},#{n})"));
    let support = w.put(format!("SURFACE_OF_REVOLUTION('',#{meridian},#{axis})"));
    let cx = w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    let mut edge_pcs: HashMap<&EdgeId, Vec<u64>> = HashMap::new();
    let mut seam_pcs = HashMap::new();
    let mut used = [false; 4];
    for c in &b.coedges {
        let PCurve2D::Line {
            mut start,
            mut end,
            domain,
        } = c.pcurve
        else {
            return Err(err("revolution pcurve must be linear"));
        };
        check(domain == UNIT, "foreign revolution pcurve domain")?;
        if c.orientation == Orientation::Reversed {
            std::mem::swap(&mut start, &mut end);
        }
        let edges = ([start[1], start[0]], [end[1], end[0]]);
        let i = side(edges, face.domain.u, angle)?;
        let is_seam = full && c.edge == seam.id;
        let expected = if full {
            is_seam == (i % 2 == 0)
        } else if i == 0 {
            c.edge == seam.id
        } else {
            c.edge != seam.id
        };
        check(
            !used[i] && expected,
            "duplicate or misowned revolution side",
        )?;
        if !full && i == 2 {
            let edge = b
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| err("missing end meridian for partial STEP"))?;
            let Curve3D::NurbsCurve { curve: end } = &edge.curve else {
                return Err(err("partial STEP end meridian must retain a NURBS curve"));
            };
            certify_partial_meridian(curve, end, *axis_origin, angle)?;
        }
        used[i] = true;
        let line = put_chart_line(w, edges.0, edges.1)?;
        let dr = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{line}),#{cx})"));
        let pc = w.put(format!("PCURVE('',#{support},#{dr})"));
        edge_pcs.entry(&c.edge).or_default().push(pc);
        if is_seam {
            seam_pcs.insert(&c.id, pc);
        }
    }
    check(
        used == [true; 4]
            && edge_pcs.len() == if full { 3 } else { 4 }
            && seam_pcs.len() == if full { 2 } else { 0 },
        "incomplete revolved sheet",
    )?;
    Ok(WriterPlan {
        face: &face.id,
        support,
        meridian,
        seam: &seam.id,
        full,
        edge_pcs,
        seam_pcs,
    })
}

pub(super) fn read(
    d: &Data,
    scale: f64,
    shell_id: u64,
    body_id: BodyId,
    placement: RigidPlacement,
) -> R<BrepBodyV2> {
    let full = d.0.values().any(|v| v.is("SEAM_CURVE"));
    let angle = if full {
        TURN
    } else {
        let mut rims = Vec::new();
        for w in d.0.values().filter(|v| v.is("SURFACE_CURVE")) {
            let w = w.args("SURFACE_CURVE", 4)?;
            let id = w[1].id()?;
            if d.get(id)?.is("TRIMMED_CURVE") {
                let (circle, a) = trimmed_arc(d, id)?;
                d.args(circle, "CIRCLE", 3)?;
                rims.push(a);
            }
        }
        check(
            rims.len() == 2
                && rims[0] == rims[1]
                && rims[0].min == 0.
                && cardinal_partial(rims[0].max),
            "partial STEP revolution requires two matching positive bounded cardinal rims",
        )?;
        rims[0].max
    };
    let angle_domain = if full {
        ORBIT
    } else {
        ParameterRange {
            min: 0.,
            max: angle,
        }
    };
    if !full {
        check(
            d.0.values().filter(|x| x.is("TRIMMED_CURVE")).count() == 6,
            "partial STEP revolution requires four unique chart and two bounded model trims",
        )?;
    }
    for (k, count) in [
        ("SURFACE_OF_REVOLUTION", 1),
        ("SURFACE_OF_LINEAR_EXTRUSION", 0),
        ("PLANE", 0),
        ("CYLINDRICAL_SURFACE", 0),
        ("CONICAL_SURFACE", 0),
        ("SPHERICAL_SURFACE", 0),
        ("TOROIDAL_SURFACE", 0),
        ("AXIS1_PLACEMENT", 1),
        ("CIRCLE", 2),
        ("OPEN_SHELL", 1),
        ("CLOSED_SHELL", 0),
        ("ADVANCED_FACE", 1),
        ("FACE_OUTER_BOUND", 1),
        ("FACE_BOUND", 0),
        ("EDGE_LOOP", 1),
        ("EDGE_CURVE", if full { 3 } else { 4 }),
        ("VERTEX_POINT", if full { 2 } else { 4 }),
        ("SEAM_CURVE", usize::from(full)),
        ("SURFACE_CURVE", if full { 2 } else { 4 }),
        ("PCURVE", 4),
        ("ORIENTED_EDGE", if full { 2 } else { 4 }),
        ("SEAM_EDGE", if full { 2 } else { 0 }),
        ("SHELL_BASED_SURFACE_MODEL", 1),
        ("MANIFOLD_SOLID_BREP", 0),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == count,
            "incomplete or surplus revolved STEP topology",
        )?;
    }
    check(
        !d.0.values().any(|v| {
            let spline = |x: &Val| {
                x.is("B_SPLINE_SURFACE")
                    || x.is("B_SPLINE_SURFACE_WITH_KNOTS")
                    || x.is("RATIONAL_B_SPLINE_SURFACE")
            };
            spline(v) || matches!(v, Val::List(parts) if parts.iter().any(spline))
        }),
        "unowned spline support in a revolved STEP sheet",
    )?;
    let one = |item: &Val| -> R<u64> {
        let refs = item.refs()?;
        let [id] = refs.as_slice() else {
            return Err(err("exactly one reference required for revolved sheet"));
        };
        Ok(*id)
    };
    let shell = d.args(shell_id, "OPEN_SHELL", 2)?;
    let face_id = one(&shell[1])?;
    let f = d.args(face_id, "ADVANCED_FACE", 4)?;
    check(
        f[3].sense()? == Orientation::Reversed,
        "STEP rotation axes require opposite face sense",
    )?;
    let bound = d.args(one(&f[1])?, "FACE_OUTER_BOUND", 3)?;
    check(
        bound[2].sense()? == Orientation::Forward,
        "unsupported reversed revolve bound",
    )?;
    let loop_id = bound[1].id()?;
    let ring = d.args(loop_id, "EDGE_LOOP", 2)?;
    let raw = ring[1].refs()?;
    check(
        raw.len() == 4 && raw.iter().collect::<BTreeSet<_>>().len() == 4,
        "four distinct revolve side uses required",
    )?;

    let support = f[2].id()?;
    let s = d.args(support, "SURFACE_OF_REVOLUTION", 3)?;
    let profile_id = s[1].id()?;
    let profile = spline_curve(d, profile_id, scale, false)?;
    let ax = d.args(s[2].id()?, "AXIS1_PLACEMENT", 3)?;
    let origin = d.triple(ax[1].id()?, "CARTESIAN_POINT")? * scale;
    // AXIS1_PLACEMENT supplies direction ratios, not a unit vector.
    // Absent direction also means +Z. Limit both forms to the same
    // supported axis without an approximate near-parallel test.
    let n = Vec3::unit_z();
    if !matches!(&ax[2], Val::Atom(x) if x == "$") {
        let q = d.triple(ax[2].id()?, "DIRECTION")?;
        check(
            q.x == 0. && q.y == 0. && q.z > 0.,
            "unsupported revolution axis direction",
        )?;
    }
    bounded(&profile, origin, n)?;
    let (t0, t1) = profile.domain();
    let u = ParameterRange { min: t0, max: t1 };
    let mut vertices = BTreeMap::new();
    for (&i, v) in &d.0 {
        if v.is("VERTEX_POINT") {
            let a = v.args("VERTEX_POINT", 2)?;
            vertices.insert(
                i,
                Vertex {
                    id: VertexId(name(&a[0], i)?),
                    position: d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale,
                },
            );
        }
    }
    let mut edge_ids = BTreeMap::new();
    let mut charts = HashMap::<u64, Vec<(u64, usize, Ends)>>::new();
    let mut wrappers = BTreeSet::new();
    let mut chart_ids = BTreeSet::new();
    let mut circle_ids = BTreeSet::new();
    let mut definitions = BTreeSet::new();
    let mut meridians = BTreeSet::from([profile_id]);
    let mut sides = [false; 4];
    for (&id, v) in &d.0 {
        if !v.is("EDGE_CURVE") {
            continue;
        }
        let a = v.args("EDGE_CURVE", 5)?;
        check(
            a[4].sense()? == Orientation::Forward,
            "expected forward STEP edge support",
        )?;
        let start = vertices
            .get(&a[1].id()?)
            .ok_or_else(|| err("missing revolved edge start"))?;
        let end = vertices
            .get(&a[2].id()?)
            .ok_or_else(|| err("missing revolved edge end"))?;
        let raw_wrap = a[3].id()?;
        check(wrappers.insert(raw_wrap), "reused revolve curve wrapper")?;
        let seam = d.get(raw_wrap)?.is("SEAM_CURVE");
        let wrapper = d.args(
            raw_wrap,
            if seam { "SEAM_CURVE" } else { "SURFACE_CURVE" },
            4,
        )?;
        let curve_id = wrapper[1].id()?;
        let pcurves = wrapper[2].refs()?;
        check(
            wrapper[3].atom()? == ".CURVE_3D." && pcurves.len() == if seam { 2 } else { 1 },
            "invalid revolved curve association",
        )?;
        let mut own = Vec::new();
        for pc in pcurves {
            check(chart_ids.insert(pc), "reused revolution PCURVE")?;
            let p = d.args(pc, "PCURVE", 3)?;
            check(
                p[1].id()? == support,
                "revolve chart belongs to another support",
            )?;
            let definition = p[2].id()?;
            if !full {
                check(
                    definitions.insert(definition),
                    "reused partial STEP pcurve definition",
                )?;
            }
            let trims = chart_line(d, parametric_item(d, definition)?)?;
            let k = side(trims, u, angle)?;
            check(
                !sides[k] && (if full { seam == (k % 2 == 0) } else { !seam }),
                "duplicate or misowned revolution chart",
            )?;
            sides[k] = true;
            own.push((pc, k, trims));
        }
        let k = own[0].1;
        let (curve, domain) = if k % 2 == 0 {
            let c = spline_curve(d, curve_id, scale, false)?;
            check(
                (k == 2 && !full || c == profile)
                    && c.start_point() == start.position
                    && c.end_point() == end.position,
                "seam differs from complete meridian or endpoints",
            )?;
            if !full {
                meridians.insert(curve_id);
                check(
                    source_weights(d, s[1].id()?, profile.control_points.len())?
                        == source_weights(d, curve_id, c.control_points.len())?,
                    "partial STEP meridian raw weights differ",
                )?;
                if k == 2 {
                    certify_partial_meridian(&profile, &c, origin, angle)?;
                }
            }
            (Curve3D::NurbsCurve { curve: c }, u)
        } else {
            let basis = if full {
                curve_id
            } else {
                let (basis, a) = trimmed_arc(d, curve_id)?;
                check(
                    a == angle_domain,
                    "partial 3D rim and UV angular interval disagree",
                )?;
                basis
            };
            check(circle_ids.insert(basis), "reused revolved rim support")?;
            let c = d.args(basis, "CIRCLE", 3)?;
            let frame = d.frame(c[1].id()?, scale)?;
            let radius = c[2].real()? * scale;
            let endpoint = if k == 1 {
                profile.end_point()
            } else {
                profile.start_point()
            };
            let center = origin + n * (endpoint - origin).dot(n);
            check(
                (start.id == end.id) == full
                    && start.position == endpoint
                    && frame.origin == center
                    && frame.x_axis == Vec3::unit_x()
                    && frame.normal == n
                    && radius == (endpoint - center).x,
                "revolved rim support or chart does not match its endpoint orbit",
            )?;
            let orbit = if full {
                Curve3D::Circle { frame, radius }
            } else {
                Curve3D::Arc {
                    frame,
                    radius,
                    angles: angle_domain,
                }
            };
            (orbit, angle_domain)
        };
        charts.insert(id, own);
        edge_ids.insert(
            id,
            Edge {
                id: EdgeId(name(&a[0], id)?),
                start: start.id.clone(),
                end: end.id.clone(),
                curve,
                domain,
            },
        );
    }
    check(sides == [true; 4], "incomplete revolved STEP chart")?;
    if !full {
        let spline = |v: &Val| {
            v.is("B_SPLINE_CURVE_WITH_KNOTS")
                || matches!(v,Val::List(parts) if parts.iter().any(|x|x.is("B_SPLINE_CURVE")))
        };
        check(
            d.0.values()
                .filter(|v| v.is("DEFINITIONAL_REPRESENTATION"))
                .count()
                == definitions.len()
                && d.0.values().filter(|v| spline(v)).count() == meridians.len(),
            "orphan partial STEP pcurve definition or meridian",
        )?;
    }
    let mut uses = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut seam_ids = Vec::new();
    let mut ring_ids = Vec::new();
    for id in raw {
        let seam = d.get(id)?.is("SEAM_EDGE");
        let a = d.args(
            id,
            if seam { "SEAM_EDGE" } else { "ORIENTED_EDGE" },
            if seam { 6 } else { 5 },
        )?;
        check(
            a[1].atom()? == "*" && a[2].atom()? == "*",
            "expected derived oriented vertices",
        )?;
        let raw_edge = a[3].id()?;
        let e = edge_ids
            .get(&raw_edge)
            .ok_or_else(|| err("missing revolution edge"))?;
        let own = &charts[&raw_edge];
        let assigned = if seam {
            let pc = a[5].id()?;
            own.iter().find(|p| p.0 == pc && own.len() == 2)
        } else {
            own.first().filter(|_| own.len() == 1)
        };
        let &(pc, _, (s, z)) =
            assigned.ok_or_else(|| err("SEAM_EDGE phase not owned by its edge"))?;
        check(used.insert(pc), "reused SEAM_EDGE phase")?;
        let o = a[4].sense()?;
        let (start, end) = if o == Orientation::Forward {
            (s, z)
        } else {
            (z, s)
        };
        let id_value = CoedgeId(name(&a[0], id)?);
        if seam {
            seam_ids.push(id);
        }
        ring_ids.push(id_value.clone());
        uses.insert(
            id,
            Coedge {
                id: id_value,
                edge: e.id.clone(),
                twin: None,
                orientation: o,
                pcurve: PCurve2D::Line {
                    start: [start[1], start[0]],
                    end: [end[1], end[0]],
                    domain: UNIT,
                },
            },
        );
    }
    if full {
        let [i, j] = seam_ids.as_slice() else {
            return Err(err("two revolve seam uses required"));
        };
        let right = uses
            .get(j)
            .ok_or_else(|| err("absent seam use"))?
            .id
            .clone();
        let left = uses.get_mut(i).ok_or_else(|| err("absent seam use"))?;
        left.twin = Some(right);
        let left_id = left.id.clone();
        uses.get_mut(j).ok_or_else(|| err("absent seam use"))?.twin = Some(left_id);
    } else {
        check(
            seam_ids.is_empty(),
            "partial STEP revolution cannot carry seam twins",
        )?;
    }
    check(used == chart_ids, "unreferenced revolution chart side")?;

    let lid = LoopId(name(&ring[0], loop_id)?);
    let fid = FaceId(name(&f[0], face_id)?);
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: body_id,
        placement,
        shells: vec![Shell {
            id: ShellId(name(&shell[0], shell_id)?),
            kind: ShellKind::Open,
            faces: vec![fid.clone()],
        }],
        faces: vec![Face {
            id: fid,
            surface: Surface3D::RevolvedSurface {
                profile: Curve3D::NurbsCurve { curve: profile },
                axis_origin: origin,
                axis_direction: n,
            },
            domain: SurfaceDomain { u, v: angle_domain },
            orientation: Orientation::Forward,
            outer_loop: Some(lid.clone()),
            inner_loops: vec![],
        }],
        loops: vec![Loop {
            id: lid,
            coedges: ring_ids,
        }],
        coedges: uses.into_values().collect(),
        edges: edge_ids.into_values().collect(),
        vertices: vertices.into_values().collect(),
    };
    super::super::validate::validate(&body, TOL)?;
    Ok(body)
}

#[cfg(test)]
#[path = "step_revolution_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "step_revolution_partial_tests.rs"]
mod partial_tests;
