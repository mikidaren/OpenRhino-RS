use super::*;
fn arc_trim(d: &Data, id: u64) -> R<(u64, ParameterRange, bool)> {
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    check(a[5].atom()? == ".PARAMETER.", "arc has no PARAMETER master")?;
    let param = |v: &Val| -> R<f64> {
        let [u] = v.list()? else {
            return Err(err("ambiguous arc trim"));
        };
        u.args("PARAMETER_VALUE", 1)?[0].real()
    };
    let p = param(&a[2])?;
    let q = param(&a[3])?;
    let reverse = a[4].sense()? == Orientation::Reversed;
    let r = if reverse {
        ParameterRange { min: q, max: p }
    } else {
        ParameterRange { min: p, max: q }
    };
    check(
        r.max > r.min && r.max - r.min < TURN && r.min >= -TURN && r.max <= TURN,
        "out-of-range or wrapped arc",
    )?;
    Ok((a[1].id()?, r, reverse))
}
fn read_frame(d: &Data, id: u64, scale: f64, planar_line_chart: bool) -> R<Plane> {
    let a = d.args(id, "AXIS2_PLACEMENT_3D", 4)?;
    let o = d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
    let z = d.triple(a[2].id()?, "DIRECTION")?;
    let x = d.triple(a[3].id()?, "DIRECTION")?;
    if planar_line_chart {
        // Exact line-shell writers use the authored x/z and their direct
        // cross for y. Renormalizing these already valid directions changes
        // the UV chart by an ULP; the master-plane check uses exact vertices.
        let frame = Plane { origin: o, x_axis: x, y_axis: z.cross(x), normal: z };
        if let Ok(placement) = RigidPlacement::try_from(frame) {
            return Ok(placement.frame());
        }
    }
    // Reuse authored directions without introducing a second unnecessary
    // normalization when they already form a certified orthonormal frame.
    // Otherwise use STEP's authoritative projected orthonormal basis.
    if x.dot(z) == 0.
        && (x.dot(x) - 1.).abs() <= 4. * f64::EPSILON
        && (z.dot(z) - 1.).abs() <= 4. * f64::EPSILON
    {
        let f = Plane {
            origin: o,
            x_axis: x,
            y_axis: z.cross(x).normalize(),
            normal: z,
        };
        return RigidPlacement::try_from(f)
            .map(|p| p.frame())
            .map_err(Into::into);
    }
    d.frame(id, scale)
}
fn read_circle(d: &Data, id: u64, scale: f64) -> R<(Plane, f64)> {
    let c = d.args(id, "CIRCLE", 3)?;
    let r = c[2].real()? * scale;
    check(r > 0. && r.is_finite(), "invalid circle radius")?;
    Ok((read_frame(d, c[1].id()?, scale, false)?, r))
}
fn read_master(d: &Data, id: u64, scale: f64,cubic:bool) -> R<(Curve3D, ParameterRange)> {
    if spline_item(d.get(id)?, "B_SPLINE_CURVE_WITH_KNOTS") {
        let curve = spline_curve(d, id, scale, false)?;
        check(
            ((curve.degree == 2
                && curve.control_points.len() == 3
                && curve.knots == [0., 0., 0., 1., 1., 1.])
                || (cubic && cubic_curve(&curve))) && !curve.closed,
            "section master must be one complete open quadratic span",
        )?;
        return Ok((Curve3D::NurbsCurve { curve }, UNIT));
    }
    if d.get(id)?.is("CIRCLE") {
        let (frame, radius) = read_circle(d, id, scale)?;
        return Ok((
            Curve3D::Circle { frame, radius },
            ParameterRange { min: 0., max: TURN },
        ));
    }
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    let base = a[1].id()?;
    if d.get(base)?.is("CIRCLE") {
        let (_, r, rev) = arc_trim(d, id)?;
        check(!rev, "reversed model curve not supported")?;
        let (frame, radius) = read_circle(d, base, scale)?;
        return Ok((
            Curve3D::Arc {
                frame,
                radius,
                angles: r,
            },
            r,
        ));
    }
    let ([p, q], l) = trimmed_line_refs(d, id)?;
    let line = d.args(l, "LINE", 3)?;
    let anchor = d.triple(line[1].id()?, "CARTESIAN_POINT")?;
    let s = d.triple(p, "CARTESIAN_POINT")?;
    let e = d.triple(q, "CARTESIAN_POINT")?;
    let v = d.args(line[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?;
    check(
        s == anchor && dir == e - s && v[2].real()? == (e - s).length(),
        "finite line does not have its authored unit-domain orientation and speed",
    )?;
    Ok((
        Curve3D::Line {
            start: s * scale,
            end: e * scale,
        },
        UNIT,
    ))
}
fn read_uv(d: &Data, id: u64, surface: u64, scale: f64, level: bool, roll: bool) -> R<PCurve2D> {
    let p = d.args(id, "PCURVE", 3)?;
    check(
        p[1].id()? == surface,
        "pcurve belongs to wrong analytic surface",
    )?;
    let item = parametric_item(d, p[2].id()?)?;
    let factor = if d.get(surface)?.is("PLANE") {
        scale
    } else {
        1.
    };
    if d.get(item)?.is("CIRCLE") {
        check(
            d.get(surface)?.is("PLANE")
                || (level && spline_item(d.get(surface)?, "B_SPLINE_SURFACE_WITH_KNOTS")),
            "disk pcurve outside certified plane or polynomial graph chart",
        )?;
        let (center, radius) = chart_circle(d, item, factor)?;
        return Ok(PCurve2D::Arc {
            center,
            radius,
            angles: ParameterRange { min: 0., max: TURN },
            reversed: false,
        });
    }
    if d.get(item)?.is("TRIMMED_CURVE") {
        check(
            d.get(surface)?.is("PLANE"),
            "circular trim on a nonplanar chart",
        )?;
        let (c, a, rev) = arc_trim(d, item)?;
        let (center, radius) = chart_circle(d, c, factor)?;
        return Ok(PCurve2D::Arc {
            center,
            radius,
            angles: a,
            reversed: rev,
        });
    }
    if roll && d.get(surface)?.is("PLANE") && matches!(d.get(item)?, Val::List(_)) {
        let curve = spline_curve(d, item, factor, true)?;
        check(!curve.closed, "closed ellipse trim is not a finite roll rim")?;
        let pcurve = PCurve2D::NurbsCurve {
            degree: curve.degree,
            knots: curve.knots,
            control_points: curve.control_points.into_iter().map(|p| WeightedUv {
                position: [p.pos.x, p.pos.y],
                weight: p.weight,
            }).collect(),
            domain: UNIT,
        };
        check(plane_archive::roll_trim(&pcurve), "invalid projected rational roll rim chart")?;
        return Ok(pcurve);
    }
    let a = d.args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9)?;
    if a[1].atom()? == "2" {
        check(
            d.get(surface)?.is("PLANE")
                && a[3].atom()? == ".UNSPECIFIED."
                && a[4].atom()? == ".F."
                && matches!(a[5].atom()?, ".F." | ".U.")
                && a[8].atom()? == ".UNSPECIFIED.",
            "quadratic chart needs an explicit polynomial plane owner",
        )?;
        let c = spline_curve(d, item, factor, true)?;
        check(
            c.degree == 2
                && c.knots == [0., 0., 0., 1., 1., 1.]
                && c.control_points.len() == 3
                && c.control_points.iter().all(|p| p.weight == 1.)
                && !c.closed,
            "expected one full unit-weight quadratic plane chart",
        )?;
        return Ok(PCurve2D::NurbsCurve {
            degree: c.degree,
            knots: c.knots,
            control_points: c
                .control_points
                .into_iter()
                .map(|p| WeightedUv {
                    position: [p.pos.x, p.pos.y],
                    weight: p.weight,
                })
                .collect(),
            domain: UNIT,
        });
    }
    check(
        a[1].atom()? == "1"
            && a[3].atom()? == ".UNSPECIFIED."
            && a[4].atom()? == ".F."
            && a[5].atom()? == ".F."
            && a[8].atom()? == ".UNSPECIFIED.",
        "only exact open degree-1 UV spans",
    )?;
    let m = a[6].list()?;
    let k = a[7].list()?;
    check(
        m.len() == 2
            && m[0].atom()? == "2"
            && m[1].atom()? == "2"
            && k.len() == 2
            && k[0].real()? == 0.
            && k[1].real()? == 1.,
        "unexpected UV knots",
    )?;
    let [p, q]: [u64; 2] = a[2]
        .refs()?
        .try_into()
        .map_err(|_| err("not one linear UV span"))?;
    let uv = |id| -> R<[f64; 2]> {
        let [u, v] = pair(d, id, "CARTESIAN_POINT")?;
        Ok([
            u * factor,
            v * if d.get(surface)?.is("CYLINDRICAL_SURFACE")
                || (level && d.get(surface)?.is("CONICAL_SURFACE"))
            {
                scale
            } else {
                factor
            },
        ])
    };
    Ok(PCurve2D::Line {
        start: uv(p)?,
        end: uv(q)?,
        domain: UNIT,
    })
}
fn support_in(d: &Data, id: u64, scale: f64, domain: SurfaceDomain, level: bool,cubic:bool,roll:bool) -> R<Surface3D> {
    let s = d.get(id)?;
    if s.is("PLANE") {
        return Ok(Surface3D::Plane {
            frame: read_frame(d, d.args(id, "PLANE", 2)?[1].id()?, scale, false)?,
        });
    }
    if s.is("TOROIDAL_SURFACE") || s.is("CYLINDRICAL_SURFACE") || s.is("SPHERICAL_SURFACE") {
        return support(d, id, scale);
    }
    if level && s.is("CONICAL_SURFACE") {
        return support(d, id, scale);
    }
    if spline_item(s, "B_SPLINE_SURFACE_WITH_KNOTS") {
        if cubic {
            let a=d.args(id,"B_SPLINE_SURFACE_WITH_KNOTS",13)?;
            check(a[5].atom()?==".F."&&a[6].atom()?==".F.","periodic shell requires individually open clamped cubic supports")?;
        }
        let surface = natural_surface(d, id, scale)?;
        check(
            ((section_support(&surface) || roof_support(&surface) || (cubic&&cubic_support(&surface))
                || (roll && plane_archive::roll_support(&surface)))
                && domain == (SurfaceDomain { u: UNIT, v: UNIT }))
                || (level
                    && level_support(&surface)
                    && domain.u.min >= 0.
                    && domain.v.min >= 0.
                    && domain.u.max <= 1.
                    && domain.v.max <= 1.),
            "spline face requires a complete full-span certified chart",
        )?;
        return Ok(Surface3D::NurbsSurface { surface });
    }
    let s = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let (frame, radius) = read_circle(d, s[1].id()?, scale)?;
    let v = d.args(s[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?;
    let mag = v[2].real()?;
    check(
        mag.is_finite() && mag > 0. && dir.length() > 0.,
        "invalid swept vector",
    )?;
    let displacement = if dir.length() == mag {
        dir * scale
    } else {
        dir.normalize() * (mag * scale)
    };
    Ok(Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles: domain.u,
        },
        displacement,
    })
}
pub(super) fn limits<'a>(pcs: impl Iterator<Item = &'a PCurve2D>) -> R<SurfaceDomain> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pcs {
        let (l, h) = match p {
            PCurve2D::Line { start, end, .. } => (
                [start[0].min(end[0]), start[1].min(end[1])],
                [start[0].max(end[0]), start[1].max(end[1])],
            ),
            PCurve2D::Arc {
                center,
                radius,
                angles,
                ..
            } => sweep_extrude::ProfileSegment::Arc {
                center: *center,
                radius: *radius,
                start_angle: angles.min,
                sweep_angle: angles.max - angles.min,
            }
            .bounds(),
            PCurve2D::NurbsCurve { control_points, .. } if quadratic_uv(p) => {
                // The authored plane chart envelope is the convex hull of
                // its directed control points, not a sampled extremum.
                let mut low = [f64::INFINITY; 2];
                let mut high = [f64::NEG_INFINITY; 2];
                for p in control_points {
                    for i in 0..2 {
                        low[i] = low[i].min(p.position[i]);
                        high[i] = high[i].max(p.position[i]);
                    }
                }
                (low, high)
            }
            _ => return Err(err("unsupported trim bound")),
        };
        for i in 0..2 {
            lo[i] = lo[i].min(l[i]);
            hi[i] = hi[i].max(h[i]);
        }
    }
    check(lo[0] < hi[0] && lo[1] < hi[1], "empty UV face domain")?;
    Ok(SurfaceDomain {
        u: ParameterRange {
            min: lo[0],
            max: hi[0],
        },
        v: ParameterRange {
            min: lo[1],
            max: hi[1],
        },
    })
}
pub(super) fn read(
    d: &Data,
    scale: f64,
    sh: u64,
    id: BodyId,
    placement: RigidPlacement,
    sealed: Option<&sealed_box_void_plan::SealedVoidPlan>,
) -> R<BrepBodyV2> {
    let shell = d.args(sh, "CLOSED_SHELL", 2)?;
    let mut face_ids = shell[1].refs()?;
    if let Some(plan) = sealed {
        check(face_ids == plan.outer.faces, "sealed explicit outer ownership mismatch")?;
        face_ids.extend(plan.void_element.faces.iter().copied());
    }
    let archive = plane_archive::read(d, &face_ids, scale)?;
    let archived = archive.is_some();
    let roll = archive.as_ref().is_some_and(|a| a.profile == plane_archive::Profile::ObliqueRoll);
    let arch = archive.as_ref().is_some_and(|a| a.profile == plane_archive::Profile::ThroughArch);
    check(sealed.is_none() || !archived, "authored plane archive does not describe a sealed cavity")?;
    let annular = annular_planar::source_hint(d, &face_ids)?;
    check(sealed.is_none() || annular, "sealed void requires explicit annular charts")?;
    let cubic=cubic_source_hint(d,&face_ids)?;
    if cubic {check(scale==1.,"closed cubic profile requires metre geometry")?;}
    let level = level_source_hint(d, &face_ids)?;
    let planar=!archived && planar_source_hint(d,&face_ids)?;
    let star=spherical_star_source_hint(d,&face_ids)?;
    let oblique_round=oblique_round_source_hint(d,&face_ids)?;
    let mut vertices = BTreeMap::new();
    let mut edges = BTreeMap::new();
    let mut cs = BTreeMap::<u64, Coedge>::new();
    let mut loops = BTreeMap::new();
    let mut faces = BTreeMap::new();
    let mut planar_axes = BTreeMap::new();
    let mut uses: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut scoped_bounds = BTreeSet::new();
    let mut outer_bounds = 0usize;
    let mut surfaces = BTreeSet::new();
    let mut plane_count = 0usize;
    let mut assoc = BTreeMap::<(u64, u64), Vec<u64>>::new();
    let mut used_seams = 0;
    let mut extrusion_count = 0;
    let mut torus_count = 0;
    let mut cylinder_count = 0;
    let mut sphere_count = 0;
    let mut cone_count = 0;
    let mut spline_supports = 0usize;
    let mut strict_masters=BTreeSet::new();
    let mut strict_lines=BTreeSet::new();
    let mut strict_circles=BTreeSet::new();
    let mut spline_masters = BTreeSet::new();
    let mut circle_masters = BTreeSet::new();
    let mut chart_items = BTreeSet::new();
    let mut shared_chart_item = false;
    let mut charts = BTreeSet::new();
    let mut wrappers = BTreeSet::new();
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
    for (&i, v) in &d.0 {
        if v.is("EDGE_CURVE") {
            let a = v.args("EDGE_CURVE", 5)?;
            let scid = a[3].id()?;
            let seam = d.get(scid)?.is("SEAM_CURVE");
            used_seams += usize::from(seam);
            let sc = d.args(scid, if seam { "SEAM_CURVE" } else { "SURFACE_CURVE" }, 4)?;
            check(
                wrappers.insert(scid)
                    && a[4].sense()? == Orientation::Forward
                    && sc[3].atom()? == ".CURVE_3D.",
                "shared wrapper or non-forward model master",
            )?;
            let master_id = sc[1].id()?;
            let (curve, domain) = read_master(d, master_id, scale,cubic)?;
            if cubic {
                check(!seam&&d.get(master_id)?.is("B_SPLINE_CURVE_WITH_KNOTS")&&matches!(&curve,Curve3D::NurbsCurve{curve:c}if cubic_curve(c)),"closed cubic requires actual independent unit cubic masters and two owners")?;
            }
            if planar || star || oblique_round || annular || archived {
                check(!seam && strict_masters.insert(master_id),"invalid or shared exact master")?;
                if matches!(curve,Curve3D::Line{..}) {
                    let (_,line)=trimmed_line_refs(d,master_id)?;
                    check(strict_lines.insert(line),"reused exact master line")?;
                } else if !(roll && matches!(curve, Curve3D::NurbsCurve { .. })) {
                    check((star || oblique_round || arch) && matches!(curve,Curve3D::Arc{..}),"wrong master family on explicitly charted body")?;
                    let base=d.args(master_id,"TRIMMED_CURVE",6)?[1].id()?;
                    check(strict_circles.insert(base),"shared analytic circle master")?;
                }
            }
            if matches!(curve, Curve3D::NurbsCurve { .. }) {
                check(spline_masters.insert(master_id), "shared section master")?;
            }
            if level && matches!(curve, Curve3D::Circle { .. }) {
                check(
                    circle_masters.insert(master_id),
                    "shared level circle master",
                )?;
            }
            let get = |j: &Val| -> R<VertexId> {
                Ok(vertices
                    .get(&j.id()?)
                    .ok_or_else(|| err("edge has no vertex"))?
                    .id
                    .clone())
            };
            edges.insert(
                i,
                Edge {
                    id: EdgeId(name(&a[0], i)?),
                    start: get(&a[1])?,
                    end: get(&a[2])?,
                    curve,
                    domain,
                },
            );
            let p = sc[2].refs()?;
            check(p.len() == 2, "expected two face-owned charts")?;
            let sid0 = d.args(p[0], "PCURVE", 3)?[1].id()?;
            let sid1 = d.args(p[1], "PCURVE", 3)?[1].id()?;
            check(
                seam == (sid0 == sid1),
                "periodic seam needs two charts on the same support",
            )?;
            for pi in p {
                let sid = d.args(pi, "PCURVE", 3)?[1].id()?;
                check(charts.insert(pi), "repeated chart identity")?;
                let def = d.args(pi, "PCURVE", 3)?[2].id()?;
                let item = parametric_item(d, def)?;
                shared_chart_item |= !chart_items.insert(item);
                assoc.entry((i, sid)).or_default().push(pi);
            }
        }
    }
    let mut order = vec![];
    for fi in face_ids {
        let f = d.args(fi, "ADVANCED_FACE", 4)?;
        let surf = f[2].id()?;
        let fid = FaceId(name(&f[0], fi)?);
        check(
            surfaces.insert(surf),
            "surface shared between distinct faces is not certified",
        )?;
        if d.get(surf)?.is("PLANE") {
            plane_count += 1;
        }
        let s = d.get(surf)?;
        spline_supports += usize::from(spline_item(s, "B_SPLINE_SURFACE_WITH_KNOTS"));
        extrusion_count += usize::from(s.is("SURFACE_OF_LINEAR_EXTRUSION"));
        if (oblique_round || arch) && s.is("SURFACE_OF_LINEAR_EXTRUSION"){
            let base=d.args(surf,"SURFACE_OF_LINEAR_EXTRUSION",3)?[1].id()?;
            check(strict_circles.insert(base),"shared swept support circle")?;
        }
        torus_count += usize::from(s.is("TOROIDAL_SURFACE"));
        cylinder_count += usize::from(s.is("CYLINDRICAL_SURFACE"));
        sphere_count += usize::from(s.is("SPHERICAL_SURFACE"));
        cone_count += usize::from(s.is("CONICAL_SURFACE"));
        let mut outer = None;
        let mut inner = vec![];
        let mut owned = vec![];
        for bound in f[1].refs()? {
            let bb = d.get(bound)?;
            let is_outer = bb.is("FACE_OUTER_BOUND");
            check(scoped_bounds.insert(bound), "bound shared between faces")?;
            if is_outer {
                outer_bounds += 1;
            }
            let b = bb.args(
                if is_outer {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                },
                3,
            )?;
            check(
                b[2].sense()? == Orientation::Forward,
                "reversed bound not certified",
            )?;
            let li = b[1].id()?;
            let l = d.args(li, "EDGE_LOOP", 2)?;
            let lid = LoopId(name(&l[0], li)?);
            if is_outer {
                check(outer.replace(lid.clone()).is_none(), "repeated outer ring")?
            } else {
                inner.push(lid.clone())
            }
            let mut ring = vec![];
            for ci in l[1].refs()? {
                let c = d.args(ci, "ORIENTED_EDGE", 5)?;
                check(
                    c[1].atom()? == "*" && c[2].atom()? == "*",
                    "overridden edge bounds",
                )?;
                let ei = c[3].id()?;
                let e = edges.get(&ei).ok_or_else(|| err("missing edge of trim"))?;
                let sense = c[4].sense()?;
                let pcs = assoc
                    .get_mut(&(ei, surf))
                    .ok_or_else(|| err("chart not owned by incident face"))?;
                let pos = if pcs.len() == 2 {
                    // A seam's two directed use charts differ by one period,
                    // independent of the order in associated_geometry.
                    // A reversed analytic cavity flips the incident use
                    // winding, but keeps the actual authored generator master.
                    let forward_at_full = !(level && f[3].sense()? == Orientation::Reversed);
                    let phase = if (sense == Orientation::Forward) == forward_at_full {
                        TURN
                    } else {
                        0.
                    };
                    pcs.iter().position(|&k| matches!(read_uv(d,k,surf,scale,level,roll),Ok(PCurve2D::Line{start,end,..}) if start[0]==phase && end[0]==phase)).ok_or_else(||err("missing directed periodic seam chart"))?
                } else {
                    0
                };
                let pi = pcs.remove(pos);
                if pcs.is_empty() {
                    assoc.remove(&(ei, surf));
                }
                let mut pc = read_uv(d, pi, surf, scale, level, roll)?;
                if sense == Orientation::Reversed {
                    pc = reverse(pc, roll)?;
                }
                let cid = CoedgeId(name(&c[0], ci)?);
                ring.push(cid.clone());
                owned.push(ci);
                uses.entry(ei).or_default().push(ci);
                check(
                    cs.insert(
                        ci,
                        Coedge {
                            id: cid,
                            edge: e.id.clone(),
                            orientation: sense,
                            twin: None,
                            pcurve: pc,
                        },
                    )
                    .is_none(),
                    "reused oriented edge",
                )?;
            }
            check(
                loops
                    .insert(
                        li,
                        Loop {
                            id: lid,
                            coedges: ring,
                        },
                    )
                    .is_none(),
                "reused face loop",
            )?;
        }
        check(outer.is_some(), "missing outside trim")?;
        let (surface, domain) = if let Some(&(frame, domain)) = archive.as_ref().and_then(|a| a.faces.get(&fi)) {
            (Surface3D::Plane { frame }, domain)
        } else {
            let domain = limits(owned.iter().map(|i| &cs[i].pcurve))?;
            let surface = if annular {
                Surface3D::Plane { frame: annular_planar::frame_in(d, surf, scale)? }
            } else {
                support_in(d, surf, scale, domain, level,cubic,roll)?
            };
            (surface, domain)
        };
        if planar {
            planar_axes.insert(fid.clone(), d.args(surf, "PLANE", 2)?[1].id()?);
        }
        order.push(fid.clone());
        check(
            faces
                .insert(
                    fi,
                    Face {
                        id: fid,
                        orientation: f[3].sense()?,
                        outer_loop: outer,
                        inner_loops: inner,
                        domain,
                        surface,
                    },
                )
                .is_none(),
            "reused face",
        )?;
    }
    for (_, ids) in uses {
        let [a, b]: [u64; 2] = ids
            .try_into()
            .map_err(|_| err("edge not in exactly two loops"))?;
        let x = cs[&a].id.clone();
        let y = cs[&b].id.clone();
        cs.get_mut(&a).ok_or_else(|| err("missing edge use"))?.twin = Some(y);
        cs.get_mut(&b).ok_or_else(|| err("missing twin"))?.twin = Some(x);
    }
    check(assoc.is_empty(), "unconsumed edge to surface association")?;
    // Orphan topology cannot be silently discarded when reading one solid.
    for (k, n) in [
        ("CLOSED_SHELL", 1 + usize::from(sealed.is_some())),
        ("MANIFOLD_SOLID_BREP", usize::from(sealed.is_none())),
        ("BREP_WITH_VOIDS", usize::from(sealed.is_some())),
        ("ORIENTED_CLOSED_SHELL", usize::from(sealed.is_some())),
        ("PLANE", plane_count),
        ("SURFACE_OF_LINEAR_EXTRUSION", extrusion_count),
        ("TOROIDAL_SURFACE", torus_count),
        ("CYLINDRICAL_SURFACE", cylinder_count),
        ("SPHERICAL_SURFACE", sphere_count),
        ("CONICAL_SURFACE", cone_count),
        ("FACE_OUTER_BOUND", outer_bounds),
        ("FACE_BOUND", scoped_bounds.len() - outer_bounds),
        ("ADVANCED_FACE", faces.len()),
        ("EDGE_LOOP", loops.len()),
        ("ORIENTED_EDGE", cs.len()),
        ("EDGE_CURVE", edges.len()),
        ("VERTEX_POINT", vertices.len()),
        ("PCURVE", charts.len()),
        ("SURFACE_CURVE", wrappers.len() - used_seams),
        ("SEAM_CURVE", used_seams),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == n,
            "orphan topology or pcurve",
        )?;
    }
    // Explicitly count complex and polynomial spline surface declarations.
    // Each quadratic curve master and each explicit pcurve is consumed only
    // through its own topology reference.
    if planar || star || oblique_round || annular || archived {
        let mut bounded = strict_masters.iter().filter(|&&id| d.get(id).is_ok_and(|v| v.is("TRIMMED_CURVE"))).copied().collect::<BTreeSet<_>>();
        for &i in &chart_items {
            if d.get(i)?.is("TRIMMED_CURVE") {
                check((star || oblique_round || arch) && bounded.insert(i),"shared exact chart trim")?;
                let base=d.args(i,"TRIMMED_CURVE",6)?[1].id()?;
                check(strict_circles.insert(base),"shared analytic chart circle")?;
            }
        }
        check(d.0.iter().filter(|(_,v)|v.is("LINE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==strict_lines
            && d.0.iter().filter(|(_,v)|v.is("TRIMMED_CURVE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==bounded
            && d.0.iter().filter(|(_,v)|v.is("CIRCLE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==strict_circles
            && !shared_chart_item,"orphan or shared exact master/chart")?;
    }
    if spline_supports != 0 || !spline_masters.is_empty() || planar || star || oblique_round || annular || archived {
        check(
            d.0.values()
                .filter(|v| spline_item(v, "B_SPLINE_SURFACE_WITH_KNOTS"))
                .count()
                == spline_supports,
            "orphan spline surface",
        )?;
        let spline_charts = chart_items
            .iter()
            .filter(|&&id| {
                d.get(id)
                    .is_ok_and(|v| spline_item(v, "B_SPLINE_CURVE_WITH_KNOTS"))
            })
            .copied()
            .collect::<BTreeSet<_>>();
        check(
            !shared_chart_item
                && (level || star || oblique_round || arch || spline_charts == chart_items)
                && chart_items.is_disjoint(&spline_masters)
                && d.0
                    .iter()
                    .filter(|(_, v)| spline_item(v, "B_SPLINE_CURVE_WITH_KNOTS"))
                    .map(|(&id, _)| id)
                    .collect::<BTreeSet<_>>()
                    == spline_charts
                        .union(&spline_masters)
                        .copied()
                        .collect::<BTreeSet<_>>(),
            "orphan or reused section chart/master",
        )?;
        if level {
            let circle_charts = chart_items
                .iter()
                .filter(|&&id| d.get(id).is_ok_and(|v| v.is("CIRCLE")))
                .copied()
                .collect::<BTreeSet<_>>();
            check(
                chart_items.is_disjoint(&circle_masters)
                    && d.0
                        .iter()
                        .filter(|(_, v)| v.is("CIRCLE"))
                        .map(|(&id, _)| id)
                        .collect::<BTreeSet<_>>()
                        == circle_charts
                            .union(&circle_masters)
                            .copied()
                            .collect::<BTreeSet<_>>(),
                "orphan or reused level circle chart/master",
            )?;
        }
    }
    if cubic{
        check(spline_supports==faces.len()&&spline_masters.len()==edges.len()&&used_seams==0&&chart_items.len()==2*edges.len()&&d.0.values().all(|v|!v.is("LINE")&&!v.is("CIRCLE")&&!v.is("TRIMMED_CURVE")),"closed cubic requires consumed cubic masters and distinct natural charts")?;
    }
    let cavity = sealed.map(|plan| -> R<(u64, Shell)> {
        let vi = plan.void_element.shell;
        let raw = d.args(vi, "CLOSED_SHELL", 2)?;
        Ok((vi, Shell {
            id: ShellId(name(&raw[0], vi)?),
            kind: ShellKind::Void,
            faces: order.split_off(plan.outer.faces.len()),
        }))
    }).transpose()?;
    let mut shells = vec![Shell {
        id: ShellId(name(&shell[0], sh)?),
        kind: ShellKind::Outer,
        faces: order,
    }];
    let cavity_id = cavity.map(|(vi, cavity)| {
        let id = cavity.id.clone();
        shells.push(cavity);
        if vi < sh {
            shells.swap(0, 1);
        }
        id
    });
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells,
        faces: faces.into_values().collect(),
        loops: loops.into_values().collect(),
        coedges: cs.into_values().collect(),
        edges: edges.into_values().collect(),
        vertices: vertices.into_values().collect(),
    };
    let named_axes: BTreeSet<_> = d.0.iter().filter_map(|(&id, v)| {
        if v.is("AXIS2_PLACEMENT_3D") && v.args("AXIS2_PLACEMENT_3D",4).ok()
            .and_then(|a| a[0].string().ok()) == Some(DIRECT_CROSS_UV) { Some(id) } else { None }
    }).collect();
    if planar {
        let translated = certify_planar(&b)?;
        let mut consumed = BTreeSet::new();
        // A proved translated line solid already uses the direct-cross
        // basis. Convex shells otherwise retain their established normalized
        // convention, except a named axis with independently exact UV evidence.
        for i in 0..b.faces.len() {
            let axis = planar_axes[&b.faces[i].id];
            if named_axes.contains(&axis) {
                let frame = read_frame(d,axis,scale,true)?;
                let Surface3D::Plane { frame: current } = b.faces[i].surface else { unreachable!() };
                check(!translated && consumed.insert(axis)
                    && frame != current
                    && frame.x_axis.dot(frame.normal) == 0.
                    && frame.y_axis == frame.normal.cross(frame.x_axis)
                    && authored_line_projection(&b,&b.faces[i],frame),
                    "named direct-cross UV has no exact authored endpoint projection proof")?;
                b.faces[i].surface = Surface3D::Plane { frame };
            } else if translated {
                b.faces[i].surface = Surface3D::Plane { frame: read_frame(d,axis,scale,true)? };
            }
        }
        check(consumed == named_axes, "unbound direct-cross UV axis")?;
    } else {
        check(named_axes.is_empty(),"direct-cross UV axis outside certified planar shell")?;
    }
    if let Some(id) = cavity_id {
        nested_line_prism_void::restore_nested_annular(&mut b, &id)?;
    } else {
        validate::validate(&b, 1e-9)?;
    }
    if annular {
        annular_planar::certify_records(&b)?;
    }
    if star { super::super::super::fillet::spherical_star::certificate(&b,1e-9)?; }
    if oblique_round {check(oblique_round_hint(&b),"not the certified quarter-circle oblique prism profile")?;}
    if b.coedges.iter().any(|c| quadratic_uv(&c.pcurve)) {
        check(
            roof_arrangement_hint(&b),
            "quadratic chart outside certified roof arrangement",
        )?;
    }
    if let Some(archive) = archive {
        archive.profile.certify(&b)?;
    } else if spline_supports != 0 || !spline_masters.is_empty() {
        if section_sweep_hint(&b) {
            super::super::super::section_sweep::certificate(&b, 1e-9)?;
        } else if level {
            check(
                level_graph_hint(&b),
                "spline faces outside certified level graph round-support profile",
            )?;
            certify_level_graph(&b)?;
        } else if cubic {
            check(closed_cubic_hint(&b),"closed cubic outside certified periodic profile")?;
            super::super::super::subd_limit::periodic::certificate(&b,1e-9)?;
        } else {
            check(
                roof_arrangement_hint(&b),
                "spline faces outside certified closed profile",
            )?;
            super::super::super::boolean::height_partition::certificate(&b, 1e-9)?;
        }
    }
    Ok(b)
}

