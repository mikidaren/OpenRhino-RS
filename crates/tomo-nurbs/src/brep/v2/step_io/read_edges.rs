use super::*;

pub(super) struct ReadEdges {
    pub(super) edge: BTreeMap<u64, Edge>,
    pub(super) explicit: HashMap<(u64, u64), Vec<StepTrim2d>>,
    pub(super) analytic_edges: BTreeSet<u64>,
    pub(super) panel_edges: BTreeSet<u64>,
    pub(super) arc_edges: BTreeSet<u64>,
    pub(super) strip_seams: BTreeSet<u64>,
    pub(super) rounded_planar_trims: BTreeMap<u64, (usize, usize)>,
    pub(super) seam_wrappers: BTreeSet<u64>,
    pub(super) associated_ids: BTreeSet<u64>,
    pub(super) wrappers: BTreeSet<u64>,
}
pub(super) fn read_edges(
    d: &Data,
    scale: f64,
    vertex: &BTreeMap<u64, Vertex>,
    shell_faces: &[u64],
    panels: &BTreeSet<u64>,
    open: bool,
    closed_ridge: bool,
    wedge: bool,
    round_void: bool,
    rounded_void: bool,
    d_void: bool,
    capsule: bool,
    capsule_mixed: bool,
    charted_void: bool,
    raw_positive_z: impl Fn(Vec3) -> bool,
    reflected_walls: &BTreeMap<u64, bool>,
) -> R<ReadEdges> {
    let mut edge = BTreeMap::new();
    let mut explicit: HashMap<(u64, u64), Vec<StepTrim2d>> = HashMap::new();
    let mut analytic_edges = BTreeSet::new();
    let mut panel_edges = BTreeSet::new();
    let mut arc_edges = BTreeSet::new();
    let mut sweep_edges = BTreeSet::new();
    let mut strip_seams = BTreeSet::new();
    let mut signed_arc_charts = BTreeMap::new();
    let mut rounded_planar_trims = BTreeMap::new();
    let mut seam_wrappers = BTreeSet::new();
    let mut associated_ids = BTreeSet::new();
    let mut wrappers = BTreeSet::new();
    for (&i, v) in &d.0 {
        if v.is("EDGE_CURVE") {
            let a = v.args("EDGE_CURVE", 5)?;
            let (s, e) = (a[1].id()?, a[2].id()?);
            let start = vertex.get(&s).ok_or_else(|| err("missing start vertex"))?;
            let end = vertex.get(&e).ok_or_else(|| err("missing end vertex"))?;
            let mut gid = a[3].id()?;
            let seam = d.get(gid)?.is("SEAM_CURVE");
            let wrapped = seam || d.get(gid)?.is("SURFACE_CURVE");
            if wrapped {
                let (kind, seen) = if seam {
                    ("SEAM_CURVE", &mut seam_wrappers)
                } else {
                    ("SURFACE_CURVE", &mut wrappers)
                };
                check(seen.insert(gid), "shared curve wrapper unsupported")?;
                let sc = d.args(gid, kind, 4)?;
                let pcs = sc[2].refs()?;
                check(
                    (1..=2).contains(&pcs.len()) && (!seam || pcs.len() == 2),
                    "invalid pcurve association count",
                )?;
                let mut groups = BTreeSet::new();
                let mut analytic_count = 0;
                let mut finite_count = 0;
                let mut sweep_trim_count = 0;
                let mut strip_count = 0;
                let mut all_axial = true;
                let mut has_cone = false;
                let mut masters = Vec::new();
                for id in pcs {
                    check(associated_ids.insert(id), "reused pcurve reference")?;
                    let (surface, mut actual) = read_pcurve(&d, id, scale, &panels)?;
                    let strip = matches!(&actual, StepTrim2d::RuledIso { .. });
                    strip_count += usize::from(strip);
                    let conical = matches!(&actual, StepTrim2d::ConeLine { .. });
                    let axial = conical || matches!(&actual, StepTrim2d::CylinderLine { .. });
                    has_cone |= conical;
                    let finite = matches!(&actual, StepTrim2d::FiniteArc { .. });
                    let sweep = matches!(&actual, StepTrim2d::SweepLine { .. });
                    let analytic =
                        !finite && !sweep && !strip && !matches!(&actual, StepTrim2d::Spline(_));
                    if charted_void {
                        if let StepTrim2d::SweepLine { start, end } = &mut actual {
                            let reflected = *reflected_walls
                                .get(&surface)
                                .ok_or_else(|| err("missing extrusion direction"))?;
                            let decode_u = if rounded_void {
                                native_quarter_chart_u
                            } else {
                                native_chart_u
                            };
                            start[0] = decode_u(start[0], reflected)?;
                            end[0] = decode_u(end[0], reflected)?;
                            if start[1] == end[1] {
                                let range = ParameterRange {
                                    min: start[0],
                                    max: end[0],
                                };
                                if rounded_void {
                                    principal_quarter(range)?;
                                } else {
                                    principal_half(range)?;
                                }
                                check(
                                    signed_arc_charts.insert(i, range).is_none(),
                                    "arc must have a single swept-wall association",
                                )?;
                            }
                        }
                    }
                    sweep_trim_count += usize::from(sweep);
                    finite_count += usize::from(finite);
                    masters.push(axial);
                    analytic_count += usize::from(analytic);
                    all_axial &= axial;
                    groups.insert(surface);
                    explicit.entry((i, surface)).or_default().push(actual);
                }
                let open_cylinder = open
                    && shell_faces.len() == 1
                    && !seam
                    && masters.len() == 1
                    && !has_cone
                    && all_axial;
                if open_cylinder {
                    let m = d.get(sc[1].id()?)?;
                    check(
                        sc[3].atom()? == ".CURVE_3D."
                            && a[4].sense()? == Orientation::Forward
                            && (m.is("TRIMMED_CURVE") || m.is("LINE")),
                        "finite open cylinder requires its actual 3D master",
                    )?;
                    if m.is("TRIMMED_CURVE") {
                        arc_edges.insert(i);
                    }
                    panel_edges.insert(i);
                } else if strip_count > 0 {
                    check(!seam && strip_count==2 && masters.len()==2 && groups==*panels
                        && sc[3].atom()?==".CURVE_3D." && a[4].sense()?==Orientation::Forward,
                        "ruled ridge requires two distinct actual surface owners and a forward 3D master")?;
                    strip_seams.insert(i);
                } else if sweep_trim_count > 0 {
                    check(
                        !seam
                            && (if wedge {
                                sweep_trim_count == 1 && finite_count <= 1
                            } else {
                                let has_arc_trace = signed_arc_charts.contains_key(&i);
                                match (sweep_trim_count, finite_count) {
                                    (1, 1) => charted_void && has_arc_trace,
                                    // A circular bore rail joins two swept
                                    // walls. A rounded-rect rail joins a swept
                                    // and planar wall; the latter is projected
                                    // from the same bounded 3D line.
                                    (2, 0) => {
                                        (round_void || d_void || capsule_mixed) && !has_arc_trace
                                    }
                                    (1, 0) => {
                                        (rounded_void || d_void || capsule || capsule_mixed)
                                            && !has_arc_trace
                                    }
                                    _ => false,
                                }
                            })
                            && masters.len() == finite_count + sweep_trim_count
                            && groups.len() == masters.len()
                            && sc[3].atom()? == ".CURVE_3D.",
                        "invalid explicit swept curve associations",
                    )?;
                    sweep_edges.insert(i);
                    if finite_count == 1 {
                        arc_edges.insert(i);
                    }
                } else if finite_count > 0 {
                    check(open && !seam && finite_count==1 && masters.len()==1 && shell_faces.len()==1,
                       "finite arc requires a single proper planar sheet or a bounded normal wedge")?;
                    arc_edges.insert(i);
                } else if analytic_count > 0 {
                    check(
                        analytic_count == 2
                            && (if seam {
                                groups.len() == 1 && all_axial
                            } else {
                                groups.len() == 2 && masters.iter().filter(|&&x| x).count() == 1
                            }),
                        "expected one cylindrical/conical seam or exactly one axial ring/cap pair",
                    )?;
                    analytic_edges.insert(i);
                } else {
                    check(
                        !seam && groups.len() == masters.len(),
                        "ambiguous pcurves on same surface",
                    )?;
                }
                let master = sc[3].atom()?;
                check(
                    match master {
                        ".CURVE_3D." => true,
                        ".PCURVE_S1." => !has_cone && masters.first() == Some(&true),
                        ".PCURVE_S2." => !has_cone && masters.get(1) == Some(&true),
                        _ => false,
                    },
                    "unsupported pcurve master parameterization",
                )?;
                gid = sc[1].id()?;
                if analytic_count > 0 && !open_cylinder {
                    check(
                        d.get(gid)?.is(if seam { "LINE" } else { "CIRCLE" })
                            && a[4].sense()? == Orientation::Forward,
                        "wrong 3D support kind or sense for analytic pcurve",
                    )?;
                }
            }
            let (curve, domain) = if arc_edges.contains(&i) {
                let (basis, principal) = trimmed_arc(&d, gid)?;
                let angles = if charted_void {
                    let authored = signed_arc_charts
                        .remove(&i)
                        .ok_or_else(|| err("missing explicit swept arc chart"))?;
                    let expected = if rounded_void {
                        principal_quarter(authored)?
                    } else {
                        principal_half(authored)?
                    };
                    check(
                        expected == principal,
                        "model arc lies on a different phase than the explicit swept trim",
                    )?;
                    authored
                } else {
                    principal
                };
                let circle = d.args(basis, "CIRCLE", 3)?;
                let frame = d.frame(circle[1].id()?, scale)?;
                let radius = circle[2].real()? * scale;
                check(
                    s != e
                        && a[4].sense()? == Orientation::Forward
                        && radius.is_finite()
                        && radius > 0.,
                    "invalid finite circular edge sense, endpoints or radius",
                )?;
                for (t, pos) in [(angles.min, start.position), (angles.max, end.position)] {
                    check(
                        frame
                            .point_at(radius * t.cos(), radius * t.sin())
                            .distance(pos)
                            <= 1e-9,
                        "finite circular edge disagrees with a topological vertex",
                    )?;
                }
                (
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                    angles,
                )
            } else if sweep_edges.contains(&i) {
                let ([p, q], basis) = trimmed_line_refs(&d, gid)?;
                let (p_raw, q_raw) = (
                    d.triple(p, "CARTESIAN_POINT")?,
                    d.triple(q, "CARTESIAN_POINT")?,
                );
                let (p, q) = (p_raw * scale, q_raw * scale);
                let l = d.args(basis, "LINE", 3)?;
                let anchor_raw = d.triple(l[1].id()?, "CARTESIAN_POINT")?;
                let anchor = anchor_raw * scale;
                let v = d.args(l[2].id()?, "VECTOR", 3)?;
                let dir_raw = d.triple(v[1].id()?, "DIRECTION")?;
                let dir = dir_raw.normalize();
                if capsule_mixed {
                    // Check authored ratios before normalization and endpoints
                    // before metre conversion can round distinct values together.
                    check(
                        raw_positive_z(dir_raw),
                        "mixed capsule rail requires exact authored +Z LINE direction",
                    )?;
                    let vertex_raw = |id| {
                        let a = d.args(id, "VERTEX_POINT", 2)?;
                        d.triple(a[1].id()?, "CARTESIAN_POINT")
                    };
                    check(
                        anchor_raw == p_raw
                            && vertex_raw(s)? == p_raw
                            && vertex_raw(e)? == q_raw
                            && p_raw.x == q_raw.x
                            && p_raw.y == q_raw.y
                            && p_raw.z < q_raw.z,
                        "mixed capsule rail endpoints disagree with the authored +Z LINE",
                    )?;
                }
                check(
                    s != e
                        && p == start.position
                        && q == end.position
                        && p == anchor
                        && a[4].sense()? == Orientation::Forward
                        && dir.distance((q - p).normalize()) <= 1e-12,
                    "trimmed generator does not agree with its two topological endpoints",
                )?;
                if capsule {
                    check(
                        dir == Vec3::unit_z(),
                        "capsule rail requires exact authored +Z LINE direction",
                    )?;
                }
                if d_void {
                    // A relative angle alone can hide a physically displaced long rail.
                    let delta = q - p;
                    let locus = delta.cross(dir).length();
                    let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                    let uncertainty =
                        64. * f64::EPSILON * if axial { locus } else { delta.length() };
                    check(
                        locus + uncertainty <= 1e-9,
                        "D slab rail endpoint cannot be certified on its authored LINE",
                    )?;
                }
                (Curve3D::Line { start: p, end: q }, UNIT)
            } else if rounded_void && !wrapped && d.get(gid)?.is("TRIMMED_CURVE") {
                // An authored straight cap segment can end at a coordinate
                // differing by the last bit from its shared circular vertex.
                // Verify both representations; do not snap the exact finite
                // segment to topology and thereby change its planar trim.
                let ([p, q], basis) = trimmed_line_refs(&d, gid)?;
                let (p, q) = (
                    d.triple(p, "CARTESIAN_POINT")? * scale,
                    d.triple(q, "CARTESIAN_POINT")? * scale,
                );
                let l = d.args(basis, "LINE", 3)?;
                let anchor = d.triple(l[1].id()?, "CARTESIAN_POINT")? * scale;
                let v = d.args(l[2].id()?, "VECTOR", 3)?;
                let dir = d.triple(v[1].id()?, "DIRECTION")?.normalize();
                let delta = q - p;
                let span = delta.length();
                let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                let locus_error = delta.cross(dir).length();
                let error_scale = if axial { locus_error } else { span };
                let locus_bound = locus_error + 64. * f64::EPSILON * error_scale;
                check(
                    s != e
                        && span.is_finite()
                        && span > 1e-9
                        && p == anchor
                        && a[4].sense()? == Orientation::Forward
                        && dir.distance(delta.normalize()) <= 1e-12
                        && locus_bound <= ROUNDED_CAP_ENDPOINT_GAP
                        && p.distance(start.position) <= ROUNDED_CAP_ENDPOINT_GAP
                        && q.distance(end.position) <= ROUNDED_CAP_ENDPOINT_GAP,
                    "bounded planar line disagrees with its supporting line or topology",
                )?;
                rounded_planar_trims.insert(i, (0usize, 0usize));
                (Curve3D::Line { start: p, end: q }, UNIT)
            } else if d.get(gid)?.is("CIRCLE") {
                let c = d.args(gid, "CIRCLE", 3)?;
                let frame = d.frame(c[1].id()?, scale)?;
                let r = c[2].real()? * scale;
                let d = start.position - frame.origin;
                check(
                    s == e
                        && a[4].sense()? == Orientation::Forward
                        && r.is_finite()
                        && r > 0.
                        && d.dot(frame.normal).abs() <= 1e-9
                        && (d.length() - r).abs() <= 1e-9,
                    "circle requires one full turn at a valid seam vertex",
                )?;
                let phase = phase(frame, d);
                (
                    Curve3D::Circle { frame, radius: r },
                    ParameterRange {
                        min: phase,
                        max: phase + TURN,
                    },
                )
            } else if d.get(gid)?.is("B_SPLINE_CURVE_WITH_KNOTS")
                || matches!(d.get(gid)?, Val::List(_))
            {
                let c = spline_curve(&d, gid, scale, false)?;
                check(
                    a[4].sense()? == Orientation::Forward,
                    "reversed spline basis not supported",
                )?;
                let (lo, hi) = c.domain();
                (
                    Curve3D::NurbsCurve { curve: c },
                    ParameterRange { min: lo, max: hi },
                )
            } else {
                let line = d.args(gid, "LINE", 3)?;
                let anchor = d.triple(line[1].id()?, "CARTESIAN_POINT")?;
                let p = anchor * scale;
                let vector = d.args(line[2].id()?, "VECTOR", 3)?;
                check(vector[2].real()? > 0., "invalid line magnitude")?;
                let ratios = d.triple(vector[1].id()?, "DIRECTION")?;
                let dir = ratios.normalize();
                let sense = a[4].sense()?;
                let delta = end.position - start.position;
                check(
                    dir.length() > 0. && delta.length() > 0. && delta.length().is_finite(),
                    "degenerate edge",
                )?;
                let dist = start.position - p;
                check(
                    dist.cross(dir).length() <= 128. * f64::EPSILON * dist.length().max(1.),
                    "start off supporting line",
                )?;
                if !charted_void && (panels.is_empty() || closed_ridge) {
                    // Certify the raw 3D support even when its shell also
                    // contains a spline or its LINE is wrapped in SEAM_CURVE.
                    // Model-local unit conversion must not erase a real offset.
                    for id in [s, e] {
                        let v = d.args(id, "VERTEX_POINT", 2)?[1].id()?;
                        let authored = d.triple(v, "CARTESIAN_POINT")?;
                        check(
                            planar_source_vertex_on_line(authored, anchor, ratios, dir, scale),
                            "cannot certify both rail vertices on the STEP line within 1 nm",
                        )?;
                    }
                } else {
                    // A distant point on an infinite support is not a reason
                    // to enlarge the physical 1 nm ingress tolerance. Bound
                    // the cross-product roundoff as well as its residual;
                    // decline ill-conditioned proofs rather than silently
                    // snapping an untrusted STEP line to its two vertices.
                    for endpoint in [start.position, end.position] {
                        let from_anchor = endpoint - p;
                        // For an exactly coordinate-aligned basis the cross
                        // product contains only zero or signed component
                        // copies: a large along-axis parameter causes no
                        // cancellation in the perpendicular coordinates.
                        let axial = [dir.x, dir.y, dir.z].iter().filter(|&&x| x != 0.).count() == 1;
                        let residual = from_anchor.cross(dir).length();
                        let scale = if axial {
                            residual
                        } else {
                            from_anchor.length()
                        };
                        let uncertainty = 64. * f64::EPSILON * scale;
                        check(
                            residual + uncertainty <= 1e-9,
                            "cannot certify both rail vertices on the STEP line within 1 nm",
                        )?;
                    }
                }
                let expected = if sense == Orientation::Forward {
                    dir
                } else {
                    dir * (-1.)
                };
                check(
                    delta.normalize().distance(expected) < 1e-12,
                    "edge direction/sense mismatch",
                )?;
                (
                    Curve3D::Line {
                        start: start.position,
                        end: end.position,
                    },
                    UNIT,
                )
            };
            edge.insert(
                i,
                Edge {
                    id: EdgeId(name(&a[0], i)?),
                    start: start.id.clone(),
                    end: end.id.clone(),
                    curve,
                    domain,
                },
            );
        }
    }
    check(
        signed_arc_charts.is_empty(),
        "unused swept arc chart association",
    )?;
    Ok(ReadEdges {
        edge,
        explicit,
        analytic_edges,
        panel_edges,
        arc_edges,
        strip_seams,
        rounded_planar_trims,
        seam_wrappers,
        associated_ids,
        wrappers,
    })
}
