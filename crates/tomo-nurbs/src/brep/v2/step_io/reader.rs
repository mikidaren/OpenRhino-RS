use super::*;

/// Read one supported metre-, millimetre- or centimetre-based body. Empty STEP
/// topology labels acquire their stable Part 21 instance numbers. Nonempty labels
/// are preserved. Units are resolved from the actual representation context.
/// Ingress certifies shell topology and geometry with a 1e-9 metre tolerance;
/// unsupported trims or shell arrangements remain explicit errors.
pub fn read_step(text: &str) -> R<BrepBodyV2> {
    read_step_data(parse(text)?)
}

// STEP's generic frame reader interprets DIRECTIONs as ratios and
// orthonormalizes them. Some authored unit frames already satisfy native
// precision but change by one ULP on a second normalization. Only recover
// the encoded ratios when they independently form a valid rigid frame and
// every actual conic rim/chart control, owner and twin proves that chart.
fn retain_certified_conic_cap_axes(d: &Data, body: &mut BrepBodyV2, scale: f64) {
    use super::super::boolean::oblique_cylinder::{candidate, proof};
    if !candidate(body) || proof(body, 1e-9).is_ok() {
        return;
    }
    let replay = || -> R<BrepBodyV2> {
        let mut checked = body.clone();
        for (&id, row) in &d.0 {
            if !row.is("ADVANCED_FACE") {
                continue;
            }
            let f = d.args(id, "ADVANCED_FACE", 4)?;
            let id = FaceId(name(&f[0], id)?);
            let Some(Face {
                surface: Surface3D::Plane { frame },
                ..
            }) = checked.faces.iter_mut().find(|face| face.id == id)
            else {
                continue;
            };
            let plane = d.args(f[2].id()?, "PLANE", 2)?;
            let axis = d.args(plane[1].id()?, "AXIS2_PLACEMENT_3D", 4)?;
            let origin = d.triple(axis[1].id()?, "CARTESIAN_POINT")? * scale;
            let normal = d.triple(axis[2].id()?, "DIRECTION")?;
            let x_axis = d.triple(axis[3].id()?, "DIRECTION")?;
            let y = normal.cross(x_axis);
            let y_axis = match (y.x, y.y, y.z) {
                (x, 0., 0.) if x != 0. => Vec3::new(x.signum(), 0., 0.),
                (0., y, 0.) if y != 0. => Vec3::new(0., y.signum(), 0.),
                (0., 0., z) if z != 0. => Vec3::new(0., 0., z.signum()),
                _ => y.normalize(),
            };
            *frame = RigidPlacement::try_from(Plane {
                origin,
                x_axis,
                y_axis,
                normal,
            })?
            .frame();
        }
        proof(&checked, 1e-9)?;
        Ok(checked)
    };
    if let Ok(checked) = replay() {
        *body = checked;
    }
}

pub(super) fn read_step_data(d: Data) -> R<BrepBodyV2> {
    let open =
        d.0.values()
            .any(|v| v.is("MANIFOLD_SURFACE_SHAPE_REPRESENTATION"));
    let outer =
        d.0.values()
            .any(|v| v.is("ADVANCED_BREP_SHAPE_REPRESENTATION"));
    check(
        open != outer,
        "requires exactly one shell representation kind",
    )?;
    let sealed_box = !open && d.0.values().any(|v| v.is("BREP_WITH_VOIDS"));
    let (rep_kind, body_kind, shell_kind) = if open {
        (
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            "SHELL_BASED_SURFACE_MODEL",
            "OPEN_SHELL",
        )
    } else {
        (
            "ADVANCED_BREP_SHAPE_REPRESENTATION",
            if sealed_box {
                "BREP_WITH_VOIDS"
            } else {
                "MANIFOLD_SOLID_BREP"
            },
            "CLOSED_SHELL",
        )
    };
    let repr = d.args(d.unique(rep_kind)?, rep_kind, 3)?;
    let items = repr[1].refs()?;
    let solid = d.unique(body_kind)?;
    let context=repr[2].id()?;
    let declared_scale=d.scale(context)?;
    let cardinal_mm=cardinal_portal_mm::declared(&d,context,declared_scale,open,sealed_box)?;
    let scale=if cardinal_mm{1.}else{declared_scale};
    for &i in &items {
        if i != solid {
            check(
                d.frame(i, scale)? == identity()?.frame(),
                "nonidentity representation placement",
            )?
        }
    }
    check(
        items.iter().filter(|&&id| id == solid).count() == 1,
        "solid absent or repeated in representation",
    )?;
    let sealed_plan = if sealed_box {
        Some(sealed_box_void_plan::certify_source_plan(&d, solid, scale)?)
    } else {
        None
    };
    let a = d.args(solid, body_kind, if sealed_box { 3 } else { 2 })?;
    let shell_id = if open {
        let ids = a[1].refs()?;
        check(ids.len() == 1, "one open shell required")?;
        ids[0]
    } else {
        a[1].id()?
    };
    let shell = d.args(shell_id, shell_kind, 2)?;
    if let Some(plan) = sealed_plan.as_ref().filter(|plan| plan.explicit_charts) {
        let placement = certify_single_representation_scoped(
            &d,
            scale,
            rep_kind,
            false,
            Some(plan.solid),
        )?;
        return charted_solid::read_annular_void(
            &d,
            scale,
            plan,
            BodyId(name(&a[0], solid)?),
            placement,
        );
    }
    if charted_solid::has_plane_archive(&d) {
        check(!open && !sealed_box, "authored plane archive needs one closed outer shell")?;
    }
    if !open && !sealed_box && charted_solid::source_candidate(&d, shell)? {
        check(!cardinal_mm,"whole-mm portal must use the ordinary native solid reader")?;
        let placement = certify_single_representation(&d, scale, rep_kind, false)?;
        return charted_solid::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }

    if d.0.values().any(|v| v.is("SURFACE_OF_REVOLUTION")) {
        check(open, "revolved STEP support requires an open shell")?;
        let placement = certify_single_representation(&d, scale, rep_kind, open)?;
        return revolution::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }
    check(
        !d.0.values().any(|v| v.is("SEAM_EDGE")),
        "SEAM_EDGE requires the supported revolution profile",
    )?;

    if open && affine_sheet::candidate(&d, shell)? {
        let placement = certify_single_representation(&d, scale, rep_kind, open)?;
        return affine_sheet::read(&d, scale, shell_id, BodyId(name(&a[0], solid)?), placement);
    }
    let mut body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId(name(&a[0], solid)?),
        placement: identity()?,
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let mut vertex = BTreeMap::new();
    let mut coedge = BTreeMap::new();
    let mut loops = BTreeMap::new();
    let mut faces = BTreeMap::new();
    let mut uses: HashMap<u64, Vec<u64>> = HashMap::new();
    for (&i, v) in &d.0 {
        if v.is("VERTEX_POINT") {
            let a = v.args("VERTEX_POINT", 2)?;
            let p = d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
            check(
                [p.x, p.y, p.z].iter().all(|n| n.is_finite()),
                "invalid length conversion",
            )?;
            vertex.insert(
                i,
                Vertex {
                    id: VertexId(name(&a[0], i)?),
                    position: p,
                },
            );
        }
    }
    let sweep_count =
        d.0.values()
            .filter(|x| x.is("SURFACE_OF_LINEAR_EXTRUSION"))
            .count();
    let mut shell_faces = shell[1].refs()?;
    if let Some(plan) = &sealed_plan {
        check(
            plan.outer.shell == shell_id,
            "sealed box outer owner differs from its solid",
        )?;
        debug_assert!(d.get(plan.wrapper)?.is("ORIENTED_CLOSED_SHELL"));
        shell_faces.extend(plan.void_element.faces.iter().copied());
    }
    let panels = panel_strip::read_supports(&d, open, &shell_faces, scale)?;
    let closed_ridge = !open && !panels.is_empty();
    let mut closed_panel_uses: HashMap<u64, Vec<u64>> = HashMap::new();
    // A single swept patch is only a dispatch hint; non-legacy shells
    // must prove complete tangent/rail ownership after decoding.
    let edge_round = sweep_count == 1
        && !open
        && shell_faces.len() > 5
        && shell_faces.iter().all(|&fi| {
            d.args(fi, "ADVANCED_FACE", 4)
                .is_ok_and(|f| f[1].refs().is_ok_and(|bounds| bounds.len() == 1))
        });
    let wedge = sweep_count == 1 && !open && (shell_faces.len() == 5 || edge_round);
    // A count is only a dispatch hint. After geometry validation, certify
    // every independently paired bore and its cap-loop/rail ownership.
    let max_sweep_faces = 2 * super::super::step_round_void_cert::MAX_ROUND_VOID_HOLES;
    let round_void = !open
        && (2..=max_sweep_faces).contains(&sweep_count)
        && sweep_count.is_multiple_of(2)
        && shell_faces.len() == 6 + sweep_count;
    let rounded_void = !open && sweep_count == 4 && shell_faces.len() == 14;
    let d_void = !open && sweep_count == 3 && shell_faces.len() == 12;
    let capsule = !open && sweep_count == 2 && shell_faces.len() == 6;
    // Four swept walls in this twelve-face shell are a dispatch hint only.
    // Actual outer/circular/rectangular ring ownership is certified below.
    let capsule_mixed = !open && sweep_count == 4 && shell_faces.len() == 12;
    let charted_void = round_void || rounded_void || d_void || capsule || capsule_mixed;
    let raw_positive_z = |v: Vec3| v.x == 0. && v.y == 0. && v.z.is_finite() && v.z > 0.;
    check(
        sweep_count == 0 || wedge || charted_void,
        "unsupported swept STEP shell",
    )?;
    let mut reflected_walls = BTreeMap::new();
    if charted_void {
        for (&id, _) in
            d.0.iter()
                .filter(|(_, v)| v.is("SURFACE_OF_LINEAR_EXTRUSION"))
        {
            if capsule_mixed {
                let sweep = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
                let v = d.args(sweep[2].id()?, "VECTOR", 3)?;
                check(
                    raw_positive_z(d.triple(v[1].id()?, "DIRECTION")?),
                    "mixed capsule sweep requires exact authored +Z direction",
                )?;
            }
            let reflected = reflected_chart(&d, id, scale, d_void)?;
            check(
                !capsule || !reflected,
                "capsule requires positive swept phase",
            )?;
            reflected_walls.insert(id, reflected);
        }
    }
    let read_edges::ReadEdges{edge,mut explicit,analytic_edges,panel_edges,arc_edges,strip_seams,mut rounded_planar_trims,seam_wrappers,associated_ids,wrappers}=read_edges::read_edges(&d,scale,&vertex,&shell_faces,&panels,open,closed_ridge,wedge,round_void,rounded_void,d_void,capsule,capsule_mixed,charted_void,raw_positive_z,&reflected_walls)?;
    let mut face_ids = Vec::new();
    let mut used_sweeps = BTreeSet::new();
    for fi in shell_faces {
        let a = d.args(fi, "ADVANCED_FACE", 4)?;
        let surface_id = a[2].id()?;
        let is_sweep = d.get(surface_id)?.is("SURFACE_OF_LINEAR_EXTRUSION");
        let surface = if is_sweep {
            check(
                used_sweeps.insert(surface_id),
                "one swept support cannot be reused by multiple faces",
            )?;
            // Scope each trim by both its source edge and declared supporting
            // surface. Equal-radius walls never share a parameter association.
            swept_support(
                &d,
                surface_id,
                scale,
                round_void || d_void || capsule || capsule_mixed,
                rounded_void,
                d_void,
                explicit
                    .iter()
                    .filter(|((_, sf), _)| *sf == surface_id)
                    .flat_map(|(_, v)| v.iter())
                    .filter_map(|p| match p {
                        StepTrim2d::SweepLine { start, end } => Some((*start, *end)),
                        _ => None,
                    }),
            )?
        } else if d_void && d.get(surface_id)?.is("PLANE") {
            d_plane_support(&d, surface_id, scale)?
        } else {
            support(&d, surface_id, scale)?
        };
        if wedge || charted_void {
            check(
                matches!(
                    surface,
                    Surface3D::Plane { .. } | Surface3D::ExtrudedSurface { .. }
                ),
                "unsupported support in swept STEP shell",
            )?;
        }
        let face_sense = a[3].sense()?;
        let mut outer = None;
        let mut inner = vec![];
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let bounds = a[1].refs()?;
        let one = bounds.len() == 1;
        if !one
            && !bounds
                .iter()
                .any(|id| d.get(*id).is_ok_and(|v| v.is("FACE_OUTER_BOUND")))
        {
            return Err(err("multiple bounds with no designated outer loop"));
        }
        for bi in bounds {
            let b = d.get(bi)?;
            let out = b.is("FACE_OUTER_BOUND");
            let b = b.args(
                if out {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                },
                3,
            )?;
            check(
                b[2].sense()? == Orientation::Forward,
                "reversed FACE_BOUND not supported",
            )?;
            let li = b[1].id()?;
            let l = d.args(li, "EDGE_LOOP", 2)?;
            let lid = LoopId(name(&l[0], li)?);
            if out || one {
                check(outer.replace(lid.clone()).is_none(), "two outer loops")?
            } else {
                inner.push(lid.clone())
            }
            let mut ids = Vec::new();
            let mut ends = Vec::new();
            for oi in l[1].refs()? {
                let o = d.args(oi, "ORIENTED_EDGE", 5)?;
                check(
                    o[1].atom()? == "*" && o[2].atom()? == "*",
                    "invalid derived endpoints",
                )?;
                let ei = o[3].id()?;
                let e = edge.get(&ei).ok_or_else(|| err("missing edge curve"))?;
                if let Some((cap_uses, wall_uses)) = rounded_planar_trims.get_mut(&ei) {
                    check(
                        matches!(surface, Surface3D::Plane { .. }),
                        "bounded planar line uses a nonplanar support",
                    )?;
                    if !out && !one {
                        *cap_uses += 1;
                    } else {
                        check(one, "bounded planar line belongs to a cap outer boundary")?;
                        *wall_uses += 1;
                    }
                }
                let orientation = o[4].sense()?;
                let (first, last) = if orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                ends.push((first, last));
                let key = (ei, a[2].id()?);
                let pc = if let Some(pcs) = explicit.get_mut(&key) {
                    if panel_edges.contains(&ei) {
                        let [one] = pcs.as_slice() else {
                            return Err(err("expected one open cylinder chart"));
                        };
                        let value = finite_cylinder::read(one, &surface, e, orientation)?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::RuledIso { start, end, domain }] = pcs.as_slice() {
                        let expected = trim(&surface, e, orientation, face_sense)?;
                        let value = if orientation == Orientation::Forward {
                            linear(*start, *end)
                        } else {
                            linear(*end, *start)
                        };
                        check(
                            strip_seams.contains(&ei)
                                && matches!(e.curve, Curve3D::NurbsCurve { .. })
                                && *domain == e.domain
                                && value == expected,
                            "ruled ridge chart has wrong owned side or master parameter domain",
                        )?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::Spline(curve)] = pcs.as_slice() {
                        let value = authored_trim(curve, e, &surface, orientation)?;
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::FiniteArc {
                        center,
                        radius,
                        angles,
                        reverse_basis,
                    }] = pcs.as_slice()
                    {
                        let value = if edge_round {
                            let (pc, reflection) = super::super::fillet::step_fillet_cert::end_chart(
                                e,
                                &surface,
                                orientation,
                            )
                            .ok_or_else(|| err("incompatible planar chart for a bounded round"))?;
                            check(matches!(&pc,PCurve2D::Arc{center:k,radius:r,angles:a,..} if k==center && r==radius && a==angles) && reflection==*reverse_basis,
                                  "round pcurve center, radius, phase or directed basis disagrees with the master")?;
                            pc
                        } else if *reverse_basis {
                            check(
                                charted_void && !capsule,
                                "reversed planar arc outside a certified opening",
                            )?;
                            reflected_void_cap_trim(
                                *center,
                                *radius,
                                *angles,
                                e,
                                &surface,
                                orientation,
                                rounded_void,
                            )?
                        } else {
                            use_finite_arc(*center, *radius, *angles, e, &surface, orientation)?
                        };
                        explicit.remove(&key);
                        value
                    } else if let [StepTrim2d::SweepLine { start, end }] = pcs.as_slice() {
                        check(is_sweep, "swept chart attached to a different support")?;
                        let value = if orientation == Orientation::Forward {
                            linear(*start, *end)
                        } else {
                            linear(*end, *start)
                        };
                        explicit.remove(&key);
                        value
                    } else {
                        // A closed cylindrical or apex-conical patch has
                        // a unique directed UV rectangle. Its axial limits
                        // fix the corners; the two uses of the same
                        // generator must occupy opposite chart boundaries.
                        // Never assign the seam by association-list order.
                        let expected = trim(&surface, e, orientation, face_sense)?;
                        let mut indices = pcs.iter().enumerate().filter_map(|(i, x)| {
                            analytic_trim_matches(x, &expected, e, &surface, orientation)
                                .then_some(i)
                        });
                        let j=indices.next().ok_or_else(||err("explicit chart curve disagrees with directed model edge or seam orbit"))?;
                        check(indices.next().is_none(), "ambiguous analytic pcurve orbit")?;
                        pcs.remove(j);
                        if pcs.is_empty() {
                            explicit.remove(&key);
                        }
                        expected
                    }
                } else {
                    check(
                        !panel_edges.contains(&ei)
                            && !analytic_edges.contains(&ei)
                            && !arc_edges.contains(&ei)
                            && !is_sweep
                            && !strip_seams.contains(&ei),
                        "missing explicit surface association on wrapped analytic edge",
                    )?;
                    trim(&surface, e, orientation, face_sense)?
                };
                let (min, max) = match pc {
                    PCurve2D::Line { start, end, .. } => (
                        [start[0].min(end[0]), start[1].min(end[1])],
                        [start[0].max(end[0]), start[1].max(end[1])],
                    ),
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } if arc_edges.contains(&ei) => {
                        let (start_angle, sweep_angle) = if reversed {
                            (angles.max, angles.min - angles.max)
                        } else {
                            (angles.min, angles.max - angles.min)
                        };
                        super::super::sweep_extrude::ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle,
                            sweep_angle,
                        }
                        .bounds()
                    }
                    PCurve2D::Arc { center, radius, .. } => (
                        [center[0] - radius, center[1] - radius],
                        [center[0] + radius, center[1] + radius],
                    ),
                    PCurve2D::NurbsCurve {
                        ref control_points, ..
                    } => {
                        let first = control_points
                            .first()
                            .ok_or_else(|| err("empty spline trim"))?
                            .position;
                        let last = control_points
                            .last()
                            .ok_or_else(|| err("empty spline trim"))?
                            .position;
                        let min = [first[0].min(last[0]), first[1].min(last[1])];
                        let max = [first[0].max(last[0]), first[1].max(last[1])];
                        // Positive weights keep the full curve in its control hull.
                        // When both coordinate extrema occur at interpolated endpoints,
                        // these are tight physical UV bounds, not just a control box.
                        check(
                            control_points.iter().all(|p| {
                                (0..2).all(|k| p.position[k] >= min[k] && p.position[k] <= max[k])
                            }),
                            "planar spline trim extrema not proven by its endpoints",
                        )?;
                        (min, max)
                    }
                };
                for j in 0..2 {
                    lo[j] = lo[j].min(min[j]);
                    hi[j] = hi[j].max(max[j]);
                }
                if matches!(surface, Surface3D::Sphere { .. }) {
                    let north = (orientation == Orientation::Forward)
                        == (face_sense == Orientation::Forward);
                    if north {
                        hi[1] = std::f64::consts::FRAC_PI_2
                    } else {
                        lo[1] = -std::f64::consts::FRAC_PI_2
                    }
                }
                let id = CoedgeId(name(&o[0], oi)?);
                ids.push(id.clone());
                uses.entry(ei).or_default().push(oi);
                if closed_ridge && panels.contains(&surface_id) {
                    // Record only traversed face-loop uses, never wrapper
                    // declarations. The latter must agree with these owners.
                    closed_panel_uses.entry(ei).or_default().push(surface_id);
                }
                check(
                    coedge
                        .insert(
                            oi,
                            Coedge {
                                id,
                                edge: e.id.clone(),
                                twin: None,
                                orientation,
                                pcurve: pc,
                            },
                        )
                        .is_none(),
                    "coedge used twice",
                )?;
            }
            check(
                !ends.is_empty()
                    && ends
                        .iter()
                        .zip(ends.iter().cycle().skip(1))
                        .all(|(l, r)| l.1 == r.0),
                "boundary is not a closed polygon",
            )?;
            check(
                loops
                    .insert(
                        li,
                        Loop {
                            id: lid,
                            coedges: ids,
                        },
                    )
                    .is_none(),
                "loop belongs to multiple faces",
            )?;
        }
        check(
            outer.is_some() && hi[0] > lo[0] && hi[1] > lo[1],
            "empty face",
        )?;
        let id = FaceId(name(&a[0], fi)?);
        face_ids.push(id.clone());
        check(
            faces
                .insert(
                    fi,
                    Face {
                        id,
                        surface,
                        domain: SurfaceDomain {
                            u: ParameterRange {
                                min: lo[0],
                                max: hi[0],
                            },
                            v: ParameterRange {
                                min: lo[1],
                                max: hi[1],
                            },
                        },
                        orientation: a[3].sense()?,
                        outer_loop: outer,
                        inner_loops: inner,
                    },
                )
                .is_none(),
            "duplicate face",
        )?;
    }
    check(
        explicit.is_empty(),
        "explicit pcurve doesn't belong to this edge and face",
    )?;
    if closed_ridge {
        check(
            (
                vertex.len(),
                edge.len(),
                faces.len(),
                loops.len(),
                coedge.len(),
            ) == (10, 15, 7, 7, 30)
                && closed_panel_uses.len() == 7
                && closed_panel_uses
                    .keys()
                    .all(|id| uses.get(id).is_some_and(|u| u.len() == 2)),
            "closed ruled ridge requires the bounded two-panel shell incidence",
        )?;
        let mut shared = BTreeSet::new();
        for (&id, actual) in &closed_panel_uses {
            match actual.as_slice() {
                [_] => (), // A roof-to-wall edge, not the roof-to-roof ridge.
                [a, b] if a != b && panels.contains(a) && panels.contains(b) => {
                    shared.insert(id);
                }
                _ => return Err(err("invalid actual closed ruled ridge owners")),
            }
        }
        check(
            shared.len() == 1 && shared == strip_seams,
            "closed ruled ridge requires one actual shared roof edge with both explicit charts",
        )?;
    } else if !panels.is_empty() {
        let shared = uses
            .iter()
            .filter_map(|(&edge, uses)| (uses.len() == 2).then_some(edge))
            .collect::<BTreeSet<_>>();
        check(
            shared.len() == 1 && strip_seams == shared,
            "ruled strip requires one actual shared edge with both explicit charts",
        )?;
    }
    // The rounded-opening certificate subsequently proves that the single
    // plane-wall use and the cap-inner use belong to the same opening cycle.
    check(
        rounded_planar_trims.values().all(|&n| n == (1, 1)),
        "bounded planar line must have one cap-inner and one planar wall use",
    )?;
    check(!faces.is_empty(), "empty shell")?;
    let vertex_use: BTreeSet<_> = edge.values().flat_map(|e| [&e.start, &e.end]).collect();
    check(
        vertex_use.len() == vertex.len() && edge.len() == uses.len(),
        "unused/duplicate vertices or unused edges",
    )?;
    for use_list in uses.values() {
        if open && use_list.len() == 1 {
            continue;
        }
        let [x, y] = use_list[..] else {
            return Err(err("closed shell requires two uses per edge"));
        };
        let (a, b) = (&coedge[&x], &coedge[&y]);
        check(a.orientation != b.orientation, "same-sense twin edges")?;
        let (ax, by) = (a.id.clone(), b.id.clone());
        if let Some(a) = coedge.get_mut(&x) {
            a.twin = Some(by)
        }
        if let Some(b) = coedge.get_mut(&y) {
            b.twin = Some(ax)
        }
    }
    for (k, n) in [
        ("SURFACE_CURVE", wrappers.len()),
        ("SURFACE_OF_LINEAR_EXTRUSION", used_sweeps.len()),
        ("PCURVE", associated_ids.len()),
        ("SEAM_CURVE", seam_wrappers.len()),
        ("ADVANCED_FACE", faces.len()),
        ("EDGE_LOOP", loops.len()),
        ("ORIENTED_EDGE", coedge.len()),
        (
            "CLOSED_SHELL",
            if sealed_box { 2 } else { usize::from(!open) },
        ),
        ("OPEN_SHELL", usize::from(open)),
        ("MANIFOLD_SOLID_BREP", usize::from(!open && !sealed_box)),
        ("SHELL_BASED_SURFACE_MODEL", usize::from(open)),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == n,
            "orphan/surplus topology",
        )?;
    }
    body.placement = certify_single_representation_scoped(
        &d,
        scale,
        rep_kind,
        open,
        sealed_plan.as_ref().map(|p| p.solid),
    )?;
    let void_shell = if let Some(plan) = &sealed_plan {
        let vi = plan.void_element.shell;
        let raw = d.args(vi, "CLOSED_SHELL", 2)?;
        let void_faces = face_ids.split_off(plan.outer.faces.len());
        Some((
            vi,
            plan.profile,
            Shell {
                id: ShellId(name(&raw[0], vi)?),
                kind: ShellKind::Void,
                faces: void_faces,
            },
        ))
    } else {
        None
    };
    body.shells.push(Shell {
        id: ShellId(name(&shell[0], shell_id)?),
        kind: if open {
            ShellKind::Open
        } else {
            ShellKind::Outer
        },
        faces: face_ids,
    });
    let flipped = if let Some((vi, profile, cavity)) = void_shell {
        let id = cavity.id.clone();
        body.shells.push(cavity);
        if vi < shell_id {
            body.shells.swap(0, 1);
        }
        Some((id, profile))
    } else {
        None
    };
    body.vertices = vertex.into_values().collect();
    body.edges = edge.into_values().collect();
    body.coedges = coedge.into_values().collect();
    body.loops = loops.into_values().collect();
    body.faces = faces.into_values().collect();
    macro_rules! distinct {
        ($rows:expr) => {{
            let mut ids = BTreeSet::new();
            check(
                $rows.iter().all(|v| ids.insert(&v.id)),
                "duplicate persistent id",
            )?;
        }};
    }
    distinct!(body.vertices);
    distinct!(body.edges);
    distinct!(body.coedges);
    distinct!(body.loops);
    distinct!(body.faces);
    // Convert all lengths to body-local metres before certifying ownership,
    // orientation and volume. An exchange file is never a trusted solid.
    if cardinal_mm {
        body=cardinal_portal_mm::into_metric(&body)?;
    }
    if let Some((id, profile)) = flipped {
        use sealed_box_void_plan::SealedVoidProfile;
        match profile {
            SealedVoidProfile::NestedLinePrism => {
                nested_line_prism_void::restore_nested_annular(&mut body, &id)?;
            }
            SealedVoidProfile::Convex => {
                void_orientation::orient_planar_void(&mut body, &id, true)?;
                convex_void::certify_native(&body)?;
            }
            SealedVoidProfile::Rectangular => {
                void_orientation::orient_planar_void(&mut body, &id, false)?;
                sealed_box_void_writer::certify_native_box_void(&body)?;
            }
            SealedVoidProfile::OrthogonalU => {
                void_orientation::orient_planar_void(&mut body, &id, false)?;
                sealed_u_void_writer::certify_native_u_void(&body)?;
            }
        }
    } else {
        retain_certified_conic_cap_axes(&d, &mut body, scale);
        super::super::validate::validate(&body, 1e-9)?;
    }
    if !panel_edges.is_empty() {
        check(
            panel_edges.len() == 4 && super::super::validate::finite_open_cylinder(&body),
            "every finite cylinder edge requires one owned explicit pcurve",
        )?;
    }
    if edge_round {
        check(
            super::super::fillet::step_fillet_cert::certified_normal_round(&body),
            "invalid round tangency, rail or cap ownership",
        )?;
    }
    if round_void {
        check(
            super::super::step_round_void_cert::round_void_profile(&body),
            "swept walls do not certify independent circular slab voids",
        )?;
    } else if rounded_void {
        check(
            super::super::step_rounded_void_cert::rounded_void_profile(&body),
            "swept and planar walls do not prove one rounded rectangle void",
        )?;
    } else if d_void {
        check(
            super::super::step_d_void_cert::d_void_profile(&body),
            "swept and planar walls do not certify independent D outline, bore and shaft rings",
        )?;
    } else if capsule {
        check(
            capsule_profile::certify(&body).is_some(),
            "STEP shell is outside the exact capsule profile",
        )?;
    } else if capsule_mixed {
        check(
            super::super::step_d_void_cert::capsule_mixed_profile(&body),
            "STEP shell is outside the exact capsule/mixed-hole ownership profile",
        )?;
    }
    Ok(body)
}
