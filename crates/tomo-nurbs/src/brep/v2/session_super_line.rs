//! Stroke edits use the same draft, preview lease and history as other V2 commands.
use super::*;
use crate::brep::v2::{
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    PCurve2D, Surface3D,
};
use tomo_geom::Plane;
#[path = "stroke_arc.rs"]
mod arc;
#[path = "stroke_graph.rs"]
mod graph;
#[path = "stroke_insert.rs"]
mod insert;
#[path = "stroke_joint.rs"]
mod joint;
#[path = "stroke_layer.rs"]
mod layer;
#[path = "stroke_pull.rs"]
mod pull;
#[path = "stroke_scope.rs"]
mod scope;
pub(super) use scope::StrokeIndex;
#[path = "stroke_seal.rs"]
mod seal;
#[path = "stroke_partition.rs"]
mod sew;
use graph::{boundary, Graph, P};
const T: f64 = GEOMETRY_TOLERANCE;
fn xyz(v: Vec3) -> P {
    [v.x, v.y, v.z]
}
fn v([x, y, z]: P) -> Vec3 {
    Vec3::new(x, y, z)
}
fn bad(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "super_line",
        reason: reason.into(),
    }
    .into()
}

struct Sheet {
    face: usize,
    id: EntityIdV2,
    rings: Vec<Vec<Vec3>>,
    normal: Vec3,
}
impl Sheet {
    fn read(id: &EntityIdV2, b: &BrepBodyV2, index: usize) -> Option<Self> {
        let face = &b.faces[index];
        let Surface3D::Plane { frame } = face.surface else {
            return None;
        };
        let mut rings = vec![];
        for lid in std::iter::once(face.outer_loop.as_ref()?).chain(&face.inner_loops) {
            let r = b.loops.iter().find(|r| &r.id == lid)?;
            let mut pts = vec![];
            for cid in &r.coedges {
                let c = b.coedges.iter().find(|c| &c.id == cid)?;
                let PCurve2D::Line { start: [u, w], .. } = c.pcurve else {
                    return None;
                };
                pts.push(
                    b.placement
                        .world_point(frame.origin + frame.x_axis * u + frame.y_axis * w)
                        .ok()?,
                );
            }
            rings.push(pts);
        }
        Some(Self {
            face: index,
            id: id.clone(),
            rings,
            normal: b.placement.world_vector(frame.normal).ok()?,
        })
    }
    fn contains(&self, p: Vec3) -> bool {
        self.rings
            .iter()
            .fold(false, |inside, ring| inside ^ self.inside_ring(ring, p))
    }
    fn inside_ring(&self, ring: &[Vec3], p: Vec3) -> bool {
        let origin = self.rings[0][0];
        if (p - origin).dot(self.normal).abs() > T {
            return false;
        }
        let x = (self.rings[0][1] - origin).normalize();
        let y = self.normal.cross(x);
        let mut inside = false;
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (u, w) = (a - p, b - p);
            let (ay, by) = (u.dot(y), w.dot(y));
            if (ay > 0.) != (by > 0.) && u.dot(x) + (w - u).dot(x) * ay / (ay - by) > 0. {
                inside = !inside
            }
        }
        inside
    }
}
fn planar(id: String, rings: &[Vec<Vec3>], normal: Vec3) -> Result<(BrepBodyV2, Plane)> {
    let origin = rings[0][0];
    let x_axis = (rings[0][1] - origin).normalize();
    let y_axis = normal.cross(x_axis).normalize();
    let frame = Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    };
    let uv = |p: Vec3| [(p - origin).dot(x_axis), (p - origin).dot(y_axis)];
    let segments = |r: &Vec<Vec3>| {
        r.iter()
            .zip(r.iter().cycle().skip(1))
            .map(|(&a, &b)| ProfileSegment::Line {
                start: uv(a),
                end: uv(b),
            })
            .collect()
    };
    // Keep profile tolerances local. The rigid placement carries the site translation.
    let profile = PlanarProfile {
        frame: Plane {
            origin: Vec3::new(0., 0., 0.),
            ..frame
        },
        outer: segments(&rings[0]),
        holes: rings[1..].iter().map(segments).collect(),
    };
    let mut body = create_planar_srf(BodyId(id), &profile, T)?;
    body.placement = RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(BrepV2Error::from)?;
    Ok((body, frame))
}
// New coplanar cells connected by a full edge belong to one open shell.
// Vertex-only contacts and folds belong to different charts.
struct Patch {
    normal: Vec3,
    edges: BTreeSet<(usize, usize)>,
    cells: Vec<sew::Rings>,
}
impl Patch {
    fn build(self, id: String) -> Result<KernelEntityV2> {
        let (mut body, frame) = planar(id.clone(), &self.cells[0], self.normal)?;
        if self.cells.len() == 1 {
            return Ok(KernelEntityV2::Body { body });
        }
        let sheet = Sheet::read(&EntityIdV2(id.clone()), &body, 0)
            .ok_or_else(|| bad("Missing planar stroke chart."))?;
        let face = &mut body.faces[0];
        for &p in self.cells.iter().flatten().flatten() {
            for (axis, range) in [
                (frame.x_axis, &mut face.domain.u),
                (frame.y_axis, &mut face.domain.v),
            ] {
                let t = (p - frame.origin).dot(axis);
                range.min = range.min.min(t);
                range.max = range.max.max(t);
            }
        }
        let parts = sew::Partition::from([(0, self.cells)]);
        Ok(KernelEntityV2::Body {
            body: sew::partition(&body, &[sheet], &parts, &id, vec![])?,
        })
    }
}

impl KernelSessionV2 {
    /// Compute the changed cells and cut segments for a hover. This read
    /// neither allocates entity identities nor replaces a tool preview.
    pub fn pencil_candidates(
        &self,
        command: KernelCommandV2,
    ) -> Result<Vec<(EntityIdV2, Arc<KernelEntityV2>)>> {
        let plain = matches!(command, KernelCommandV2::SuperLine { .. });
        if !plain
            && !matches!(
                command,
                KernelCommandV2::SuperLineRing { .. }
                    | KernelCommandV2::SuperLineSplit { .. }
                    | KernelCommandV2::SuperLineProject { .. }
                    | KernelCommandV2::SuperLineTrace { .. }
            )
        {
            return Err(bad("Expected a pencil stroke."));
        }
        let Some(edit) = self.prepare(command)? else {
            return Ok(vec![]);
        };
        self.check_document_geometry_edit(&edit)?;
        // The transient rubber band already shows an isolated straight line.
        if plain
            && matches!(edit.records.as_slice(),[r] if r.before.is_none() && matches!(r.after.as_deref(),Some(KernelEntityV2::Curve{..})))
        {
            return Ok(vec![]);
        }
        Ok(edit
            .records
            .into_iter()
            .filter_map(|r| r.after.map(|e| (r.id, e)))
            .collect())
    }

    pub(super) fn prepare_directional(
        &self,
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
        direction: Vec3,
        split: bool,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
    ) -> Result<Option<EntityEdit>> {
        use crate::brep::v2::sweep_extrude::{self as sweep, CylinderProjectionPiece as Piece};
        checked_point(direction)?;
        let direction = direction.normalize();
        let normal = (end - start).cross(direction);
        if normal.length() <= T {
            return Err(bad("Choose a transverse direction."));
        }
        if split {
            return self.prepare_trace(
                id,
                start,
                end,
                true,
                true,
                Some(direction),
                layer,
                object_id,
            );
        }
        let axis = normal.normalize().cross((end - start).normalize());
        checked_point(start)?;
        checked_point(end)?;
        valid_id(&id.0, "trace")?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        let binding = layer::Binding::read(self, layer, object_id)?;
        use crate::brep::v2::spline_trim;
        let mut candidates = vec![];
        for (key, entity) in self.entities() {
            if binding.as_ref().is_some_and(|b| !b.editable.contains(key)) {
                continue;
            }
            let Some(body) = entity.body() else { continue };

            for f in &body.faces {
                let cylindrical = matches!(f.surface, Surface3D::Cylinder { .. });
                let mut add = |pieces: Vec<Curve3D>| {
                    if let Some(piece) = pieces.first() {
                        let mid = match piece {
                            Curve3D::Line { start, end } => (*start + *end) * 0.5,
                            Curve3D::NurbsCurve { curve } => {
                                let (a, b) = curve.domain();
                                curve.evaluate((a + b) * 0.5)
                            }
                            _ => unreachable!(),
                        };
                        candidates.push((
                            axis.dot(mid - start).abs(),
                            pieces,
                            cylindrical.then_some(key),
                        ))
                    }
                };
                match &f.surface {
                    Surface3D::NurbsSurface { .. } => {
                        if let Ok(paths) = spline_trim::project(body, f, [start, end], direction) {
                            add(paths
                                .into_iter()
                                .map(|curve| Curve3D::NurbsCurve { curve })
                                .collect())
                        }
                    }
                    Surface3D::Cylinder { .. } => {
                        if let Ok(branches) = sweep::project_line_to_cylindrical_face(
                            body,
                            &f.id,
                            [start, end],
                            direction,
                            T,
                        ) {
                            for branch in branches {
                                add(branch
                                    .pieces
                                    .into_iter()
                                    .map(|p| match p {
                                        Piece::Generator { start, end } => {
                                            Curve3D::Line { start, end }
                                        }
                                        Piece::Rational(curve) => Curve3D::NurbsCurve { curve },
                                    })
                                    .collect())
                            }
                        }
                    }
                    Surface3D::Plane { .. } if body.faces.len() == 1 => {
                        if let Ok(paths) = sweep::project_line_spans_to_planar_face(
                            body,
                            &f.id,
                            [start, end],
                            Some(direction),
                            T,
                        ) {
                            add(paths
                                .into_iter()
                                .map(|[start, end]| Curve3D::Line { start, end })
                                .collect())
                        }
                    }
                    _ => {}
                }
            }
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (_, mut pieces, wall) = candidates
            .pop()
            .ok_or_else(|| bad("Direction misses the surface."))?;
        if let Some(id) = wall {
            // Follow only the connected component on the picked skin. A seam
            // may split a conic, but the far branch cannot share its endpoints.
            let ends = |c: &Curve3D| match c {
                Curve3D::Line { start, end } => [*start, *end],
                Curve3D::NurbsCurve { curve } => [
                    curve.control_points[0].pos,
                    curve.control_points.last().unwrap().pos,
                ],
                _ => unreachable!(),
            };
            let along = direction.cross(normal.normalize());
            let mut links = vec![];
            for (_, other, owner) in candidates {
                if owner == Some(id) {
                    links.extend(other)
                }
            }
            let mut i = 0;
            while i < pieces.len() {
                let [p, q] = ends(&pieces[i]);
                links.retain(|other| {
                    let [a, b] = ends(other);
                    let shared = [p.distance(a), p.distance(b), q.distance(a), q.distance(b)]
                        .map(|x| x <= T);
                    if shared.iter().all(|x| !*x) {
                        return true;
                    }
                    if !(shared[0] && shared[3] || shared[1] && shared[2]) {
                        pieces.push(other.clone())
                    }
                    false
                });
                i += 1
            }
            let key = |c: &Curve3D| {
                ends(c)
                    .iter()
                    .map(|p| p.dot(along))
                    .fold(f64::INFINITY, f64::min)
            };
            pieces.sort_by(|a, b| key(a).total_cmp(&key(b)));
            if pieces.len() > 1 {
                let mut ordered: Vec<crate::NurbsCurve> = vec![];
                for part in pieces {
                    let [a, b] = ends(&part);
                    let mut c = match part {
                        Curve3D::Line { start, end } => crate::NurbsCurve::line(start, end),
                        Curve3D::NurbsCurve { curve } => curve,
                        _ => unreachable!(),
                    };
                    if (b - a).dot(along) < 0. {
                        c = c.reverse()
                    }
                    if let Some(prev) = ordered.last() {
                        let seam = prev.control_points.last().unwrap().pos;
                        if seam.distance(c.control_points[0].pos) > T {
                            return Err(bad("Cylinder projection changes branch."));
                        }
                        c.control_points[0].pos = seam;
                    }
                    ordered.push(c);
                }
                let curve = crate::curve_ops_r6::nurbs_join_clamped_c0(ordered, false)
                    .map_err(BrepV2Error::from)?;
                pieces = vec![Curve3D::NurbsCurve { curve }];
            }
        }
        let mut edit =
            self.prepare_entity_batch(pieces.into_iter().enumerate().map(|(i, curve)| {
                KernelEntityV2::Curve {
                    id: if i == 0 {
                        id.clone()
                    } else {
                        EntityIdV2(format!("{}:{}", id.0, i))
                    },
                    curve,
                }
            }))?;
        if let Some(binding) = binding {
            binding.apply_with_sources(self, &mut edit, &BTreeMap::new(), &BTreeMap::new())?
        }
        Ok(Some(edit))
    }
    pub(super) fn prepare_trace(
        &self,
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
        project: bool,
        split: bool,
        projection: Option<Vec3>,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
    ) -> Result<Option<EntityEdit>> {
        use crate::brep::v2::surface_trace::{project_z, uv_segment};
        checked_point(start)?;
        checked_point(end)?;
        valid_id(&id.0, "trace")?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        let binding = layer::Binding::read(self, layer, object_id)?;
        use crate::brep::v2::{spline_trim as spline, surface_trim as trim};
        let mut candidates = vec![];
        for (key, entity) in self.entities() {
            if binding.as_ref().is_some_and(|b| !b.editable.contains(key)) {
                continue;
            }
            let Some(body) = entity.body() else { continue };
            let a = body
                .placement
                .local_point(start)
                .map_err(BrepV2Error::from)?;
            let b = body.placement.local_point(end).map_err(BrepV2Error::from)?;
            for face in &body.faces {
                let Surface3D::NurbsSurface { surface: s } = &face.surface else {
                    continue;
                };

                if let Some(d) = projection {
                    if body.faces.len() == 1 {
                        if let Ok((score, parts)) =
                            spline::cut_projected(body, face, [start, end], d)
                        {
                            candidates.push((score, key, body, face, s, vec![], Some(parts)))
                        }
                    }
                    continue;
                }
                let (p, q) = if project {
                    let Some(pair) = project_z(s, a, b, T) else {
                        continue;
                    };
                    pair
                } else {
                    let uv = |p| {
                        let (i, j, _, _) = s.closest_uv(p);
                        [i, j]
                    };
                    (uv(a), uv(b))
                };
                let Ok(spans) = (if spline::candidate(body) {
                    spline::trace(&spline::read(body, face)?, p, q)
                } else {
                    crate::brep::v2::sweep_extrude::chart_spans(body, face, p, q)
                }) else {
                    continue;
                };
                if spans.is_empty() {
                    continue;
                }
                let eval = |x: [f64; 2]| {
                    s.evaluate(
                        x[0].clamp(face.domain.u.min, face.domain.u.max),
                        x[1].clamp(face.domain.v.min, face.domain.v.max),
                    )
                };
                let distance = eval(p).distance(a) + eval(q).distance(b);
                candidates.push((distance, key, body, face, s, spans, None));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some((score, _, source, _, surface, ..)) = candidates.first() else {
            return Err(bad("Stroke misses the supported surface trim."));
        };
        let mut created = vec![];
        let mut records = vec![];
        let mut sources = BTreeMap::new();
        let mut seen = vec![];
        for (distance, key, body, f, s, spans, projected) in &candidates {
            if distance - score > T {
                break;
            }
            if *surface != *s || source.placement != body.placement {
                return Err(bad("Choose one unambiguous surface."));
            }

            let fresh = |n: usize| {
                if n == 0 {
                    id.clone()
                } else {
                    EntityIdV2(format!("{}:{}", id.0, n))
                }
            };
            if split {
                if body.faces.len() != 1 {
                    return Err(bad("Split across one open sheet per region."));
                }
                let id_for = |i: usize| {
                    if i == 0 {
                        body.id.clone()
                    } else {
                        BodyId(fresh(created.len() + i - 1).0)
                    }
                };
                let mut panels = if projected.is_some() || spline::candidate(body) {
                    let local;
                    let parts = if let Some(regions) = projected {
                        regions
                    } else {
                        local = spline::partition(&spline::read(body, f)?, spans)?;
                        &local
                    };
                    parts
                        .iter()
                        .enumerate()
                        .map(|(i, r)| spline::sheet(id_for(i), body.placement, s, r, f))
                        .collect::<std::result::Result<Vec<_>, _>>()?
                } else {
                    trim::partition(trim::loops(body, f)?, spans)?
                        .iter()
                        .enumerate()
                        .map(|(i, r)| trim::sheet(id_for(i), body.placement, s, r, f))
                        .collect::<std::result::Result<Vec<_>, _>>()?
                }
                .into_iter();
                let part = panels.next().unwrap();
                crate::brep::v2::validate::validate(&part, T)?;
                self.check_new_topology(body, &part)?;
                records.push(RecordDelta {
                    id: (*key).clone(),
                    before: Some(self.entities[*key].clone()),
                    after: Some(Arc::new(KernelEntityV2::Body { body: part })),
                });
                for panel in panels {
                    sources.insert(EntityIdV2(panel.id.0.clone()), (*key).clone());
                    created.push(KernelEntityV2::Body { body: panel });
                }
            } else {
                for &(p, q) in spans {
                    let next = fresh(created.len());
                    if seen.contains(&(p, q)) {
                        continue;
                    }
                    seen.push((p, q));
                    let mut curve = uv_segment(s, p, q)?;
                    for cp in &mut curve.control_points {
                        cp.pos = body
                            .placement
                            .world_point(cp.pos)
                            .map_err(BrepV2Error::from)?
                    }
                    let curve = Curve3D::NurbsCurve { curve };
                    created.push(KernelEntityV2::Curve { id: next, curve });
                }
            }
        }
        let mut edit = self.prepare_entity_batch(created.into_iter())?;
        edit.records.extend(records);
        if let Some(binding) = binding {
            binding.apply_with_sources(self, &mut edit, &BTreeMap::new(), &sources)?
        }
        Ok(Some(edit))
    }
    pub(super) fn prepare_ring(
        &self,
        id: EntityIdV2,
        point: Vec3,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
    ) -> Result<Option<EntityEdit>> {
        valid_id(&id.0, "ring")?;
        checked_point(point)?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        let binding = layer::Binding::read(self, layer, object_id)?;
        let mut targets = vec![];
        for key in scope::connected(self, binding.as_ref(), point, point)? {
            let Some(body) = self.entities[&key].body() else {
                continue;
            };
            let Some(wall) = crate::brep::v2::circular_wall::CircularWall::read(body) else {
                continue;
            };
            let p = body
                .placement
                .local_point(point)
                .map_err(BrepV2Error::from)?;
            let dr = wall.radius() - p.x.hypot(p.y);
            if dr >= -T && p.z >= -T && p.z <= wall.bounds()[1].z + T {
                targets.push((dr.abs(), key, wall, p.z))
            }
        }
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, key, wall, z)) = targets.first() else {
            return Err(bad("Pick a station on the cylinder wall."));
        };
        if targets.len() > 1 && targets[1].0 - targets[0].0 <= T {
            return Err(bad("Choose an unambiguous cylinder."));
        }
        let Some((body, pairs)) = wall.partition(true, *z, &id.0, T)? else {
            return Ok(None);
        };
        self.check_new_topology(self.body(key)?, &body)?;
        let mut edit = EntityEdit {
            records: vec![RecordDelta {
                id: key.clone(),
                before: Some(self.entities[key].clone()),
                after: Some(Arc::new(KernelEntityV2::Body { body })),
            }],
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        };
        if let Some(binding) = binding {
            let children = pairs
                .into_iter()
                .map(|(a, b)| ((key.clone(), a.0), vec![b.0]))
                .collect();
            binding.apply(self, &mut edit, &children)?
        }
        Ok(Some(edit))
    }

    pub(super) fn prepare_super_line(
        &self,
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
        previous: Option<EntityIdV2>,
    ) -> Result<Option<EntityEdit>> {
        if distance(start, end)? <= T {
            return Err(bad("Choose distinct endpoints."));
        }
        valid_id(&id.0, "stroke")?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        let binding = layer::Binding::read(self, layer, object_id)?;
        // A measurement correction can replace a loose last segment. Once a
        // stroke has changed other topology, its fragments are not a handle.
        if let Some(old) = &previous {
            let last = self
                .undo
                .last()
                .ok_or_else(|| bad("No stroke to resize."))?;
            let mut outputs = last.records.iter().filter(|r| r.after.is_some());
            let Some(row) = outputs
                .next()
                .filter(|r| r.id == *old && r.before.is_none())
            else {
                return Err(bad("Select the most recent loose stroke."));
            };
            if outputs.next().is_some()
                || binding.as_ref().is_some_and(|b| !b.mergeable.contains(old))
            {
                return Err(bad("Cannot resize a divided stroke."));
            }
            let Some(KernelEntityV2::Curve {
                curve: Curve3D::Line { start: a, end: b },
                ..
            }) = row.after.as_deref()
            else {
                return Err(bad("The stroke has already formed a face."));
            };
            let other = if (*a - start).length() <= T {
                *b
            } else if (*b - start).length() <= T {
                *a
            } else {
                return Err(bad("The stroke anchor changed."));
            };
            let axis = (other - start).normalize();
            if (end - start).dot(axis) <= T || (end - start).cross(axis).length() > T {
                return Err(bad("A length edit must preserve the stroke direction."));
            }
            if (end - other).length() <= T {
                return Ok(None);
            }
        }
        let mut records = vec![];
        let mut children = BTreeMap::new();
        let mut on_wall = false;
        let mut lines = vec![];
        let mut loose = vec![];
        let mut strips = vec![];
        let mut sheets = vec![];
        let mut arcs = vec![];
        for eid in scope::connected(self, binding.as_ref(), start, end)? {
            if previous.as_ref() == Some(&eid) {
                continue;
            }
            let entity = self.entities[&eid].as_ref();
            match entity {
                KernelEntityV2::Curve {
                    curve: Curve3D::Line { start, end },
                    ..
                } => {
                    loose.push(eid.clone());
                    lines.push([xyz(*start), xyz(*end)])
                }
                // Each nonempty degree-one knot span is exactly the segment
                // joining its controls, including for positive rational weights.
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve },
                    ..
                } if curve.degree == 1 => {
                    strips.push((loose.len(), curve));
                    for (i, pair) in curve.control_points.windows(2).enumerate() {
                        if curve.knots[i + 1] < curve.knots[i + 2] {
                            loose.push(eid.clone());
                            lines.push([xyz(pair[0].pos), xyz(pair[1].pos)]);
                        }
                    }
                }
                KernelEntityV2::Curve { curve, .. } => {
                    if let Some(cut) = arc::Cut::intersect(eid, curve, start, end) {
                        arcs.push(cut)
                    }
                }
                KernelEntityV2::Body { body } => {
                    if let Some(wall) = crate::brep::v2::circular_wall::CircularWall::read(body) {
                        let local = |p| body.placement.local_point(p).map_err(BrepV2Error::from);
                        if let Some(u) = wall.generator(local(start)?, local(end)?, T) {
                            on_wall = true;
                            if let Some((next, pairs)) = wall.partition(false, u, &id.0, T)? {
                                self.check_new_topology(body, &next)?;
                                for (from, to) in pairs {
                                    children.insert((eid.clone(), from.0), vec![to.0]);
                                }
                                records.push(RecordDelta {
                                    before: Some(self.entities[&eid].clone()),
                                    id: eid,
                                    after: Some(Arc::new(KernelEntityV2::Body { body: next })),
                                });
                            }
                        }
                    } else if let Some(panels) = (0..body.faces.len())
                        .map(|i| Sheet::read(&eid, body, i))
                        .collect::<Option<Vec<_>>>()
                    {
                        sheets.extend(panels)
                    }
                }
                _ => {}
            }
        }
        if previous.is_none() {
            if let Some(edit) = self.retrace_insert(&sheets, &id.0, start, end)? {
                return Ok(Some(edit));
            }
        }
        let mut owner = vec![None; lines.len()];
        for (idx, s) in sheets.iter().enumerate() {
            for r in &s.rings {
                for (&a, &b) in r.iter().zip(r.iter().cycle().skip(1)) {
                    lines.push([xyz(a), xyz(b)]);
                    owner.push(Some(idx));
                }
            }
        }
        let g = Graph::build(
            &lines,
            [xyz(start), xyz(end)],
            T,
            arcs.iter().flat_map(arc::Cut::points),
        );
        let mut removed: BTreeSet<_> = previous.into_iter().collect();
        let mut created = vec![];
        let mut used = if on_wall {
            g.stroke.clone()
        } else {
            BTreeSet::new()
        };
        let name = |i: usize| {
            if i == 0 {
                id.0.clone()
            } else {
                format!("{}:{}", id.0, i)
            }
        };
        let mut partition = sew::Partition::new();
        let mut inserts: BTreeMap<usize, Vec<Vec<Vec3>>> = BTreeMap::new();
        let mut patches: Vec<Patch> = vec![];
        for ring in &g.cells {
            let keys = boundary(ring);
            let points: Vec<_> = ring.iter().map(|&i| v(g.pts[i])).collect();
            let origin = points[0];
            let normal = points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .fold(Vec3::new(0., 0., 0.), |sum, (&a, &b)| {
                    sum + (a - origin).cross(b - origin)
                })
                .normalize();
            let mut parts = vec![points];
            // A boundary in the interior of a sheet partitions that sheet. A detached
            // closed loop instead adds one inner trim and an independently editable face.
            let mut host = None;
            let mut duplicate = false;
            let mut crosses_void = false;
            for (i, s) in sheets.iter().enumerate() {
                if s.normal.cross(normal).length() > T
                    || ((s.rings[0][0] - origin).dot(normal)).abs() > T
                {
                    continue;
                }
                let shared = |e: &(usize, usize)| g.edges[e].iter().any(|&j| owner[j] == Some(i));
                if keys.iter().all(shared) {
                    duplicate = true;
                    break;
                }
                let interior = keys
                    .iter()
                    .filter(|e| !shared(e))
                    .any(|&(a, b)| s.contains((v(g.pts[a]) + v(g.pts[b])) * 0.5));
                if !interior {
                    // A stroke across a trim also bounds cycles on the empty
                    // side of the rim. Only an actual insert can own those cells.
                    if keys.iter().any(shared) && s.rings.len() > 1 {
                        crosses_void |= keys.iter().filter(|e| !shared(e)).any(|&(a, b)| {
                            let mid = (v(g.pts[a]) + v(g.pts[b])) * 0.5;
                            s.rings[1..].iter().any(|r| s.inside_ring(r, mid))
                        });
                    }
                    continue;
                }
                host = Some(i);
                if keys.iter().any(shared) {
                    let cell = Sheet {
                        face: 0,
                        id: id.clone(),
                        rings: parts.clone(),
                        normal,
                    };
                    for hole in &s.rings[1..] {
                        if !hole
                            .iter()
                            .any(|p| cell.rings[0].iter().any(|q| (*p - *q).length() <= T))
                            && cell.contains(hole[0])
                        {
                            parts.push(hole.clone())
                        }
                    }
                } else {
                    inserts.entry(i).or_default().push(parts[0].clone());
                }
            }
            if duplicate || (host.is_none() && crosses_void) {
                continue;
            }
            used.extend(keys.iter().copied());
            if let Some(i) = host {
                partition.entry(i).or_default().push(parts)
            } else {
                let mut patch = Patch {
                    normal,
                    edges: keys.into_iter().collect(),
                    cells: vec![parts],
                };
                for i in (0..patches.len()).rev() {
                    let other = &patches[i];
                    if other.normal.cross(normal).length() <= T
                        && !other.edges.is_disjoint(&patch.edges)
                        && other
                            .cells
                            .iter()
                            .flatten()
                            .flatten()
                            .all(|p| (*p - origin).dot(normal).abs() <= T)
                    {
                        let joined = patches.remove(i);
                        patch.edges.extend(joined.edges);
                        patch.cells.extend(joined.cells);
                    }
                }
                patches.push(patch)
            }
        }
        for patch in patches {
            created.push(patch.build(name(created.len()))?)
        }
        for (i, holes) in inserts {
            let s = &sheets[i];
            let mut rings = s.rings.clone();
            rings.extend(holes);
            partition.entry(i).or_default().insert(0, rings);
        }
        for cut in arcs {
            if cut.apply(&g, &mut used, &mut created, &name)? {
                removed.insert(cut.id);
            }
        }
        let mut count = vec![0; lines.len()];
        for sources in g.edges.values() {
            for &j in sources {
                count[j] += 1;
            }
        }
        // A T-junction on a rim must survive beyond this single gesture.
        // Store the new boundary vertex even before there is a second cell.
        let mut cuts: BTreeMap<EntityIdV2, Vec<Vec3>> = BTreeMap::new();
        for (&(a, b), sources) in &g.edges {
            for &j in sources {
                if count[j] < 2 {
                    continue;
                }
                if let Some(i) = owner[j] {
                    let s = &sheets[i];
                    cuts.entry(s.id.clone())
                        .or_default()
                        .extend([v(g.pts[a]), v(g.pts[b])]);
                    partition.entry(i).or_insert_with(|| vec![s.rings.clone()]);
                }
            }
        }
        for (&e, sources) in &g.edges {
            let covered = used.contains(&e) || sources.iter().any(|&j| owner[j].is_some());
            for &j in sources.iter().filter(|&&j| j < loose.len()) {
                if covered || count[j] > 1 {
                    removed.insert(loose[j].clone());
                }
            }
        }
        // Preserve uninterrupted runs on a split degree-one NURBS. A single
        // incision must not expand every distant control span into an entity.
        // Never bridge a stroke, a junction, a repeated knot or a consumed edge.
        let mut kept = vec![false; loose.len()];
        if strips
            .iter()
            .any(|(first, _)| removed.contains(&loose[*first]))
        {
            let mut degree = vec![0usize; g.pts.len()];
            let mut eligible = vec![None; loose.len()];
            for (&e, sources) in &g.edges {
                let (a, b) = e;
                degree[a] += 1;
                degree[b] += 1;
                if sources.len() != 1 || used.contains(&e) || g.stroke.contains(&e) {
                    continue;
                }
                let j = *sources.first().unwrap();
                if j >= loose.len() || count[j] != 1 {
                    continue;
                }
                let [p, q] = lines[j];
                if [g.pts[a], g.pts[b]] == [p, q] {
                    eligible[j] = Some((a, b));
                } else if [g.pts[b], g.pts[a]] == [p, q] {
                    eligible[j] = Some((b, a));
                }
            }
            for (mut j, curve) in strips {
                if !removed.contains(&loose[j]) {
                    continue;
                }
                let mut spans = vec![];
                for i in 0..curve.control_points.len() - 1 {
                    if curve.knots[i + 1] < curve.knots[i + 2] {
                        spans.push((j, i, eligible[j]));
                        j += 1;
                    }
                }
                let mut from = 0;
                while from < spans.len() {
                    let mut to = from + 1;
                    while to < spans.len() {
                        let (_, prev, Some((_, a))) = spans[to - 1] else {
                            break;
                        };
                        let (_, next, Some((b, _))) = spans[to] else {
                            break;
                        };
                        if prev + 1 != next || a != b || degree[a] != 2 {
                            break;
                        }
                        to += 1;
                    }
                    if to - from >= 2 {
                        let start = spans[from].1;
                        let end = spans[to - 1].1 + 1;
                        let mut knots = curve.knots[start..=end + 2].to_vec();
                        knots[0] = curve.knots[start + 1];
                        *knots.last_mut().unwrap() = curve.knots[end + 1];
                        let run = crate::NurbsCurve {
                            degree: 1,
                            knots,
                            control_points: curve.control_points[start..=end].to_vec(),
                            closed: false,
                        };
                        created.push(KernelEntityV2::Curve {
                            id: EntityIdV2(name(created.len())),
                            curve: Curve3D::NurbsCurve { curve: run },
                        });
                        kept[spans[from].0..=spans[to - 1].0].fill(true);
                    }
                    from = to;
                }
            }
        }
        for (&e, sources) in &g.edges {
            let covered = used.contains(&e) || sources.iter().any(|&j| owner[j].is_some());
            let emit = sources
                .iter()
                .all(|&j| j < loose.len() && !kept[j] && removed.contains(&loose[j]));
            if emit && !covered {
                let (a, b) = e;
                created.push(KernelEntityV2::Curve {
                    id: EntityIdV2(name(created.len())),
                    curve: Curve3D::Line {
                        start: v(g.pts[a]),
                        end: v(g.pts[b]),
                    },
                });
            }
        }

        for key in partition
            .keys()
            .map(|i| sheets[*i].id.clone())
            .collect::<BTreeSet<_>>()
        {
            let source = self.body(&key)?;
            let body = sew::partition_with_children(
                source,
                &sheets,
                &partition,
                &id.0,
                cuts.remove(&key).unwrap_or_default(),
                |from, to| {
                    children
                        .entry((key.clone(), from.0.clone()))
                        .or_insert_with(Vec::new)
                        .push(to.0.clone());
                },
            )?;
            self.check_new_topology(source, &body)?;
            records.push(RecordDelta {
                before: Some(self.entities[&key].clone()),
                id: key,
                after: Some(Arc::new(KernelEntityV2::Body { body })),
            });
        }
        if created.iter().any(|e| e.body().is_some()) {
            seal::close(
                self,
                &sheets,
                binding.as_ref(),
                &mut created,
                &mut records,
                &mut removed,
            )?;
        }
        if !created.is_empty() {
            records.extend(self.prepare_entity_batch(created.into_iter())?.records)
        }
        if records.is_empty() && removed.is_empty() {
            return Ok(None);
        }
        let mut edit = EntityEdit {
            records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        };
        for key in removed {
            edit.records.push(RecordDelta {
                before: Some(self.entities[&key].clone()),
                id: key,
                after: None,
            });
        }
        if let Some(binding) = binding {
            binding.apply(self, &mut edit, &children)?
        }
        Ok(Some(edit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_floor_move_and_canopy_junction() {
        use super::super::session_batch_types::BatchTransformV2;
        use crate::brep::v2::command::SubobjectTargetV2;
        let mut s = KernelSessionV2::new("room").unwrap();
        let p = [
            (0., 0., 0.),
            (0., 20., 0.),
            (20., 20., 0.),
            (20., 0., 0.),
            (0., 0., 20.),
            (20., 0., 20.),
            (0., 0., 10.),
            (0., -10., 10.),
            (20., -10., 10.),
            (20., 0., 10.),
        ]
        .map(|(x, y, z)| Vec3::new(x, y, z));
        for (i, (a, b)) in [(0, 1), (1, 2), (2, 3), (3, 0), (0, 4), (4, 5), (5, 3)]
            .into_iter()
            .enumerate()
        {
            stroke(&mut s, i, p[a], p[b]);
        }
        assert_eq!(s.entities().count(), 1);
        let id = s.entities().next().unwrap().0.clone();
        assert_eq!(id.0, "s3");
        let before = s.body(&id).unwrap().clone();
        s.execute(KernelCommandV2::Undo {}).unwrap();
        let floor = s.body(&id).unwrap();
        assert!(before.faces.iter().any(|f| f.id == floor.faces[0].id));
        assert!(floor.edges.iter().all(|e| before.edges.contains(e)));
        assert!(floor.vertices.iter().all(|v| before.vertices.contains(v)));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        let shared = before
            .coedges
            .iter()
            .find(|c| c.twin.is_some())
            .unwrap()
            .edge
            .clone();
        let corner = before
            .vertices
            .iter()
            .find(|v| before.placement.world_point(v.position).unwrap() == p[0])
            .unwrap()
            .id
            .clone();
        for (target, faces) in [
            (
                SubobjectTargetV2::Edge {
                    body: id.clone(),
                    edge: shared,
                },
                2,
            ),
            (
                SubobjectTargetV2::Vertex {
                    body: id.clone(),
                    vertex: corner,
                },
                4,
            ),
        ] {
            s.execute(KernelCommandV2::TransformSubobject {
                target,
                transform: BatchTransformV2::Move {
                    world_displacement: Vec3::new(0., -2., 2.),
                },
            })
            .unwrap();
            let b = s.body(&id).unwrap();
            assert_eq!(b.faces.len(), faces);
            assert_eq!(b.vertices.len(), 6);
            assert!(b
                .vertices
                .iter()
                .any(|v| b.placement.world_point(v.position).unwrap() == Vec3::new(0., -2., 2.)));
            s.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(s.body(&id).unwrap(), &before);
        }
        for (i, (a, b)) in [(6, 7), (7, 8), (8, 9), (9, 6)].into_iter().enumerate() {
            stroke(&mut s, i + 7, p[a], p[b]);
        }
        assert_eq!(counts(&s), (4, 0));
        assert_eq!(s.entities().count(), 2);
        let (canopy, b) = s
            .entities()
            .find_map(|(key, e)| {
                e.body()
                    .filter(|b| b.faces.len() == 1)
                    .map(|b| (key.clone(), b))
            })
            .unwrap();
        let attachment = b
            .edges
            .iter()
            .find(|edge| {
                [&edge.start, &edge.end].iter().all(|id| {
                    b.placement
                        .world_point(b.vertices.iter().find(|v| &v.id == *id).unwrap().position)
                        .unwrap()
                        .y
                        .abs()
                        <= T
                })
            })
            .unwrap();
        let target = SubobjectTargetV2::Edge {
            body: canopy,
            edge: attachment.id.clone(),
        };
        let old = s.entities.clone();
        s.execute(KernelCommandV2::MovePencilJoint {
            target,
            world_displacement: Vec3::new(0., 0., 2.),
        })
        .unwrap();
        for (_, e) in s.entities() {
            let body = e.body().unwrap();
            assert_eq!(
                body.vertices
                    .iter()
                    .filter(|v| {
                        let p = body.placement.world_point(v.position).unwrap();
                        p.y.abs() <= T && (p.z - 12.).abs() <= T
                    })
                    .count(),
                2
            );
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.entities, old);

        // Pick the opposite side of the joint. The wall's vertex order need
        // not match the canopy's. Only the picked end should follow.
        let wall = s.body(&id).unwrap();
        let origin = Vec3::new(0., 0., 10.);
        let vertex = wall
            .vertices
            .iter()
            .find(|v| wall.placement.world_point(v.position).unwrap() == origin)
            .unwrap()
            .id
            .clone();
        let delta = Vec3::new(0., 0., 2.);
        s.execute(KernelCommandV2::MovePencilJoint {
            target: SubobjectTargetV2::Vertex {
                body: id.clone(),
                vertex,
            },
            world_displacement: delta,
        })
        .unwrap();
        let moved = s.entities.clone();
        for (_, e) in s.entities() {
            let body = e.body().unwrap();
            let has = |p: Vec3| {
                body.vertices
                    .iter()
                    .any(|v| (body.placement.world_point(v.position).unwrap() - p).length() <= T)
            };
            assert!(has(origin + delta));
            assert!(has(Vec3::new(20., 0., 10.)));
            assert!(!has(origin));
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.entities, old);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.entities, moved);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        stroke(
            &mut s,
            11,
            Vec3::new(10., -10., 10.),
            Vec3::new(10., 0., 10.),
        );
        assert_eq!(counts(&s), (5, 0));
        for (_, e) in s.entities() {
            let body = e.body().unwrap();
            assert!(body.vertices.iter().any(
                |v| body.placement.world_point(v.position).unwrap() == Vec3::new(10., 0., 10.)
            ));
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (4, 0));
    }
    #[test]
    fn folded_sheets_share_a_ridge_and_split_both_sides() {
        let mut s = KernelSessionV2::new("ridge").unwrap();
        let points = [
            (0., 0., 0.),
            (16., 0., 10.),
            (16., 32., 10.),
            (0., 32., 0.),
            (32., 0., 0.),
            (32., 32., 0.),
            (0., 16., 0.),
            (16., 16., 10.),
            (32., 16., 0.),
        ]
        .map(|(x, y, z)| Vec3::new(x, y, z));
        for (i, (a, b)) in [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (1, 4),
            (4, 5),
            (5, 2),
            (6, 7),
            (7, 8),
        ]
        .into_iter()
        .enumerate()
        {
            stroke(&mut s, i, points[a], points[b]);
            if i >= 6 {
                assert_eq!(s.entities().count(), 1);
                let b = s.entities().next().unwrap().1.body().unwrap();
                assert_eq!(b.shells[0].kind, crate::brep::v2::ShellKind::Open);
                assert_eq!(
                    (b.faces.len(), b.edges.len(), b.vertices.len()),
                    [(2, 7, 6), (3, 10, 8), (4, 12, 9)][i - 6]
                );
                assert_eq!(
                    b.coedges.iter().filter(|c| c.twin.is_some()).count(),
                    [2, 6, 8][i - 6]
                );
            }
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (3, 0));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(counts(&s), (4, 0));
    }
    #[test]
    fn last_stroke_seals_a_skew_prism_and_undo_restores_the_sheets() {
        for delta in [Vec3::new(0., 0., 6.), Vec3::new(1., -2., -5.)] {
            let mut s = KernelSessionV2::new("shell").unwrap();
            let p = |x, y| Vec3::new(x, y, 0.);
            let base = [p(0., 0.), p(6., 0.), p(6., 6.), p(0., 6.)];
            for i in 0..4 {
                stroke(&mut s, i, base[i], base[(i + 1) % 4]);
            }
            for (i, &q) in base.iter().enumerate() {
                stroke(&mut s, 4 + i, q, q + delta);
            }
            for i in 0..3 {
                stroke(&mut s, 8 + i, base[i] + delta, base[i + 1] + delta);
            }
            let before = s.entities.clone();
            stroke(&mut s, 11, base[3] + delta, base[0] + delta);
            assert_eq!(s.entities().count(), 1);
            let b = s.entities().next().unwrap().1.body().unwrap();
            assert_eq!(b.shells[0].kind, crate::brep::v2::ShellKind::Outer);
            assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
            assert!(b.coedges.iter().all(|c| c.twin.is_some()));
            s.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(s.entities, before);
            s.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(counts(&s), (6, 0));
        }
    }
    #[test]
    fn rational_skylight_replays_two_notched_sheets() {
        use crate::brep::v2::{spline_trim, tessellate, ParameterRange};
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 3.6), Vec3::new(6., 0., 3.6));
        let b = crate::NurbsCurve::line(Vec3::new(0., 3.6, 2.9), Vec3::new(6., 3.6, 4.1));
        let stock =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("roof".into()), &[a, b], T).unwrap();
        let domain = ParameterRange { min: 0., max: 1. };
        let p = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let outer = (0..4)
            .map(|i| PCurve2D::Line {
                start: p[i],
                end: p[(i + 1) % 4],
                domain,
            })
            .collect();
        let hole = vec![PCurve2D::Arc {
            center: [0.5, 0.5],
            radius: 0.25,
            angles: ParameterRange {
                min: 0.,
                max: std::f64::consts::TAU,
            },
            reversed: true,
        }];
        let body = spline_trim::spline_trimmed_sheet(&stock, &[outer, hole], T).unwrap();
        tessellate::tessellate(&body, 0.001).unwrap();
        let projections = spline_trim::project(
            &body,
            &body.faces[0],
            [Vec3::new(-2., 1.8, 6.), Vec3::new(8., 1.8, 6.)],
            Vec3::new(0.3, 0.15, -1.).normalize(),
        )
        .unwrap();
        assert_eq!(projections.len(), 2);
        for curve in projections {
            for i in 0..=10 {
                let p = curve.evaluate(i as f64 / 10.);
                assert!((p.y - 1.8 - 0.15 * (6. - p.z)).abs() < T);
            }
        }
        for y in [1.8, 2.16, 0.4] {
            let mut session = KernelSessionV2::new("roof").unwrap();
            session
                .import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }])
                .unwrap();
            let start = Vec3::new(-1., y, 6.);
            let end = Vec3::new(7., y, 6.);
            session
                .execute(KernelCommandV2::SuperLineSplit {
                    id: EntityIdV2("panel".into()),
                    start,
                    end,
                    layer: None,
                    object_id: None,
                })
                .unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json(
                "cold",
                &session.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            assert_eq!(cold.entities().count(), 2);
            for (_, e) in cold.entities() {
                tessellate::tessellate(e.body().unwrap(), 0.001).unwrap();
            }
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.entities().count(), 1);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
        }
    }
    #[test]
    fn oblique_cut_on_bicubic_patch_replays_and_preserves_plane() {
        use crate::brep::v2::{spline_trim, tessellate, ParameterRange, WeightedUv};
        let id = BodyId("canopy".into());
        let sections: Vec<_> = (0..4)
            .map(|i| {
                let v = i as f64 / 3.;
                let ctrl = (0..4)
                    .map(|j| {
                        let u = j as f64 / 3.;
                        crate::ControlPoint::new(
                            tomo_geom::Vec3::new(
                                6. * u + 0.18 * v * (1. - v) * u,
                                3.6 * v,
                                3.6 + v * (1.2 * u - 0.7)
                                    + [0., 0.7, -0.4, 0.][j]
                                    + 0.55 * v * (1. - v),
                            ),
                            1.,
                        )
                    })
                    .collect();
                crate::NurbsCurve::new(3, vec![0., 0., 0., 0., 1., 1., 1., 1.], ctrl, false)
                    .unwrap()
            })
            .collect();
        let stock = crate::brep::v2::sweep_extrude::create_loft(id, &sections, 1e-9).unwrap();

        let domain = ParameterRange { min: 0., max: 1. };
        let p = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let outer: Vec<_> = (0..4)
            .map(|i| PCurve2D::Line {
                start: p[i],
                end: p[(i + 1) % 4],
                domain,
            })
            .collect();
        let hole = vec![PCurve2D::NurbsCurve {
            degree: 2,
            knots: vec![0., 0., 0., 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1., 1., 1.],
            control_points: [
                [1., 0.],
                [1., -1.],
                [0., -1.],
                [-1., -1.],
                [-1., 0.],
                [-1., 1.],
                [0., 1.],
                [1., 1.],
                [1., 0.],
            ]
            .into_iter()
            .enumerate()
            .map(|(j, [x, y])| WeightedUv {
                position: [0.5 + x * 0.15, 0.5 + y * 0.25],
                weight: if j % 2 == 0 { 1. } else { 0.5_f64.sqrt() },
            })
            .collect(),
            domain,
        }];

        let body = spline_trim::spline_trimmed_sheet(&stock, &[outer, hole], T).unwrap();
        let mut session = KernelSessionV2::new("slopes").unwrap();
        session
            .import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
            .unwrap();
        let cut = |x: f64| KernelCommandV2::SuperLineProject {
            id: EntityIdV2("oblique".into()),
            start: Vec3::new(-1., 1.8, 6.),
            end: Vec3::new(x, 1.8, 6.),
            direction: Vec3::new(0.3, 0.15, -1.),
            split: true,
            layer: None,
            object_id: None,
        };
        assert!(session.execute(cut(1.)).is_err());
        session.execute(cut(7.)).unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold",
            &session.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(cold.entities().count(), 2);
        for (_, e) in cold.entities() {
            let panel = e.body().unwrap();
            tessellate::tessellate(panel, 0.001).unwrap();
            assert!(panel.faces[0].inner_loops.is_empty());
            let mut count = 0;
            for edge in &panel.edges {
                let Curve3D::NurbsCurve { curve } = &edge.curve else {
                    panic!()
                };
                if curve.degree == 18 {
                    count += 1;
                    for c in &curve.control_points {
                        assert!((c.pos.y - 1.8 - 0.15 * (6. - c.pos.z)).abs() < 1.02 * T)
                    }
                }
            }
            assert!(count > 1)
        }
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 1);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.entities().count(), 2);
    }
    #[test]
    fn cubic_eave_and_round_plan_opening_keep_drawable_trims() {
        use crate::brep::v2::{spline_trim, tessellate, ParameterRange, WeightedUv};
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 3.6), Vec3::new(6., 0., 3.6));
        let b = crate::NurbsCurve::line(Vec3::new(0., 3.6, 2.9), Vec3::new(6., 3.6, 4.1));
        let stock =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("roof".into()), &[a, b], T).unwrap();
        let domain = ParameterRange { min: 0., max: 1. };
        let p = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let outer: Vec<_> = (0..4)
            .map(|i| PCurve2D::Line {
                start: p[i],
                end: p[(i + 1) % 4],
                domain,
            })
            .collect();
        let hole = vec![PCurve2D::NurbsCurve {
            degree: 2,
            knots: vec![0., 0., 0., 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1., 1., 1.],
            control_points: [
                [1., 0.],
                [1., -1.],
                [0., -1.],
                [-1., -1.],
                [-1., 0.],
                [-1., 1.],
                [0., 1.],
                [1., 1.],
                [1., 0.],
            ]
            .into_iter()
            .enumerate()
            .map(|(j, [x, y])| WeightedUv {
                position: [0.5 + x * 0.15, 0.5 + y * 0.25],
                weight: if j % 2 == 0 { 1. } else { 0.5_f64.sqrt() },
            })
            .collect(),
            domain,
        }];
        let mut shaped = outer.clone();
        shaped[2] = PCurve2D::NurbsCurve {
            degree: 3,
            knots: vec![0., 0., 0., 0., 0.42, 1., 1., 1., 1.],
            control_points: [[1., 1.], [0.7, 0.76], [0.5, 1.], [0.3, 0.83], [0., 1.]]
                .into_iter()
                .map(|position| WeightedUv {
                    position,
                    weight: 1.,
                })
                .collect(),
            domain,
        };
        let body = spline_trim::spline_trimmed_sheet(&stock, &[shaped, hole], T).unwrap();
        tessellate::tessellate(&body, 0.001).unwrap();
        for (start, end) in [
            (Vec3::new(-1., 2.16, 6.), Vec3::new(7., 2.16, 6.)),
            (Vec3::new(3., -1., 6.), Vec3::new(3., 5., 6.)),
        ] {
            let mut session = KernelSessionV2::new("roof").unwrap();
            session
                .import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }])
                .unwrap();

            session
                .execute(KernelCommandV2::SuperLineSplit {
                    id: EntityIdV2("panel".into()),
                    start,
                    end,
                    layer: None,
                    object_id: None,
                })
                .unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json(
                "cold",
                &session.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            assert_eq!(cold.entities().count(), 2);
            for (_, e) in cold.entities() {
                tessellate::tessellate(e.body().unwrap(), 0.001).unwrap();
            }
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.entities().count(), 1);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
        }
    }
    #[test]
    fn skylight_split_keeps_void_and_replays() {
        use crate::brep::v2::{surface_trim as trim, tessellate};
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 3.6), Vec3::new(6., 0., 3.6));
        let b = crate::NurbsCurve::line(Vec3::new(0., 3.6, 2.9), Vec3::new(6., 3.6, 4.1));
        let stock =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("roof".into()), &[a, b], T).unwrap();
        let outer = vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let hole = vec![[0.25, 0.25], [0.25, 0.75], [0.75, 0.75], [0.75, 0.25]];
        let u = vec![
            [0., 0.],
            [1., 0.],
            [1., 1.],
            [0.75, 1.],
            [0.75, 0.25],
            [0.25, 0.25],
            [0.25, 1.],
            [0., 1.],
        ];
        for (rings, y, n, holes, area) in [
            (vec![outer.clone(), hole.clone()], 1.8, 2, 0, 0.75),
            (vec![outer, hole], 0.6, 2, 1, 0.75),
            (vec![u], 1.8, 3, 0, 0.625),
        ] {
            let mut session = KernelSessionV2::new("roof").unwrap();
            let body = crate::brep::v2::surface_trace::trimmed_sheet(&stock, &rings, T).unwrap();
            tessellate::tessellate(&body, 0.001).unwrap();
            session
                .import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
                .unwrap();
            let cmd = KernelCommandV2::SuperLineSplit {
                id: EntityIdV2("panel".into()),
                start: Vec3::new(-1., y, 6.),
                end: Vec3::new(7., y, 6.),
                layer: None,
                object_id: None,
            };
            session.execute(cmd).unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json(
                "cold",
                &session.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            assert_eq!(cold.entities().count(), n);
            let mut projected = 0.;
            let mut total = 0.;
            let mut voids = 0;
            for (_, e) in cold.entities() {
                let b = e.body().unwrap();
                let f = &b.faces[0];
                voids += f.inner_loops.len();
                for r in trim::loops(b, f).unwrap() {
                    total += crate::planar_display_trim::uv_signed_area(&r);
                }
                let mesh = tessellate::tessellate(b, 0.001).unwrap().mesh;
                for tri in mesh.indices.chunks_exact(3) {
                    let [a, b, c] =
                        [0, 1, 2].map(|i| mesh.positions[tri[i] as usize].map(f64::from));
                    let x = (a[0] + b[0] + c[0]) / 3.;
                    let y = (a[1] + b[1] + c[1]) / 3.;
                    assert!(!(x > 1.5 && x < 4.5 && y > 0.9 && y < 2.7));
                    projected +=
                        ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.;
                }
            }
            assert!((projected - 6. * 3.6 * area).abs() < 1e-5);
            assert_eq!(voids, holes);
            assert!((total - area).abs() < T);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.entities().count(), 1);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.entities().count(), n);
        }
    }
    #[test]
    fn split_twisted_roof() {
        let mut s = KernelSessionV2::new("roof").unwrap();
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 0.), Vec3::new(10., 0., 0.));
        let b = crate::NurbsCurve::line(Vec3::new(0., 10., 0.), Vec3::new(10., 10., 5.));
        let body =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("roof".into()), &[a, b], T).unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
            .unwrap();
        let split = |id: &str, x, y| KernelCommandV2::SuperLineSplit {
            id: EntityIdV2(id.into()),
            start: Vec3::new(-1., x, 8.),
            end: Vec3::new(11., y, 8.),
            layer: None,
            object_id: None,
        };
        s.execute(split("panel", -1., 11.)).unwrap();
        assert_eq!(s.entities().count(), 2);
        s.execute(split("cross", 5., 5.)).unwrap();
        assert_eq!(s.entities().count(), 4);
        for (_, e) in s.entities() {
            let b = e.body().unwrap();
            crate::brep::v2::tessellate::tessellate(b, 0.001).unwrap();
        }
        let cold =
            KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
                .unwrap();
        assert_eq!(cold.entities().count(), 4);
        s.execute(KernelCommandV2::SuperLineTrace {
            id: EntityIdV2("skylight".into()),
            start: Vec3::new(-1., 2., 12.),
            end: Vec3::new(11., 2., 12.),
            project: true,
            layer: None,
            object_id: None,
        })
        .unwrap();
        assert_eq!(s.entities().count(), 6);
        let mut lengths = vec![];
        for (_, e) in s.entities() {
            if let KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            } = e
            {
                lengths.push(curve.evaluate(1.).x - curve.evaluate(0.).x)
            }
        }
        lengths.sort_by(f64::total_cmp);
        assert!((lengths[0] - 2.).abs() < T && (lengths[1] - 8.).abs() < T);
        let checkpoint = s.export_checkpoint_json().unwrap();
        assert!(s
            .execute(KernelCommandV2::SuperLineSplit {
                id: EntityIdV2("short".into()),
                start: Vec3::new(1., 1., 12.),
                end: Vec3::new(3., 2., 12.),
                layer: None,
                object_id: None
            })
            .is_err());
        assert_eq!(checkpoint, s.export_checkpoint_json().unwrap());
    }
    #[test]
    fn surface_trace_project_and_pull() {
        let mut s = KernelSessionV2::new("roof").unwrap();
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 0.), Vec3::new(10., 0., 0.));
        let b = crate::NurbsCurve::line(Vec3::new(0., 10., 0.), Vec3::new(10., 10., 5.));
        let body =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("roof".into()), &[a, b], T).unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
            .unwrap();
        for project in [true, false] {
            let id = EntityIdV2(format!("trace-{project}"));
            let (h, k) = if project { (12., 12.) } else { (0., 5.) };
            s.execute(KernelCommandV2::SuperLineTrace {
                id: id.clone(),
                start: Vec3::new(0., 0., h),
                end: Vec3::new(10., 10., k),
                project,
                layer: None,
                object_id: None,
            })
            .unwrap();
            let Some(KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            }) = s.entity(&id)
            else {
                panic!()
            };
            assert!(curve.evaluate(0.5).distance(Vec3::new(5., 5., 1.25)) < 1e-9);
        }
        let cold =
            KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
                .unwrap();
        assert_eq!(cold.entities().count(), 3);
    }
    #[test]
    fn directional_projection_tracks_one_skin_across_levels_in_both_directions() {
        for reverse in [false, true] {
            let mut s = KernelSessionV2::new("front").unwrap();
            s.execute(KernelCommandV2::Cylinder {
                id: BodyId("c".into()),
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                radius: 10.,
                height: 20.,
            })
            .unwrap();
            for h in [5., 12.] {
                s.execute(KernelCommandV2::SuperLineRing {
                    id: EntityIdV2(format!("r{h}")),
                    point: Vec3::new(0., 10., h),
                    layer: None,
                    object_id: None,
                })
                .unwrap();
            }
            let (a, b) = (Vec3::new(-4., -14., 2.), Vec3::new(4., -14., 16.));
            let (start, end) = if reverse { (b, a) } else { (a, b) };
            let id = EntityIdV2("trace".into());
            s.execute(KernelCommandV2::SuperLineProject {
                id: id.clone(),
                start,
                end,
                direction: Vec3::new(0., 1., 0.),
                split: false,
                layer: None,
                object_id: None,
            })
            .unwrap();
            let mut restored = KernelSessionV2::import_checkpoint_json(
                "cold",
                &s.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            assert_eq!(restored.entities().count(), 2);
            let Some(KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            }) = restored.entity(&id)
            else {
                panic!()
            };
            let (lo, hi) = curve.domain();
            assert!((curve.evaluate(lo).x - start.x).abs() < T);
            assert!((curve.evaluate(hi).x - end.x).abs() < T);
            for i in 0..=100 {
                let p = curve.evaluate(lo + (hi - lo) * i as f64 / 100.);
                assert!(
                    p.y < 0.
                        && (p.x.hypot(p.y) - 10.).abs() < T
                        && (p.z - 9. - 1.75 * p.x).abs() < T
                );
            }
            restored.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(restored.entities().count(), 1);
        }
    }
    #[test]
    fn cylinder_grid_ring_and_generators() {
        use crate::brep::v2::{measure, tessellate, validate};
        for first in [true, false] {
            let mut s = KernelSessionV2::new("drum").unwrap();
            s.execute(KernelCommandV2::Cylinder {
                id: BodyId("c".into()),
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                radius: 10.,
                height: 20.,
            })
            .unwrap();
            let key = EntityIdV2("c".into());
            let rail = |s: &mut KernelSessionV2| {
                stroke(s, 1, Vec3::new(0., 10., 20.), Vec3::new(0., 10., 0.))
            };
            let ring = |i: usize, h: f64| KernelCommandV2::SuperLineRing {
                id: EntityIdV2(format!("r{i}")),
                point: Vec3::new(0., 10., h),
                layer: None,
                object_id: None,
            };
            if first {
                rail(&mut s)
            }
            s.execute(ring(1, 12.)).unwrap();
            tessellate::tessellate(s.body(&key).unwrap(), 0.001).unwrap();
            if !first {
                rail(&mut s)
            }
            s.execute(ring(2, 5.)).unwrap();
            stroke(&mut s, 2, Vec3::new(6., 8., 0.), Vec3::new(6., 8., 20.));
            s.execute(ring(3, 12.)).unwrap();
            assert_eq!(s.revision(), 5);
            let b = s.body(&key).unwrap();
            assert_eq!(
                (b.faces.len(), b.edges.len(), b.vertices.len()),
                (11, 21, 12)
            );
            assert_eq!(b.cylindrical_panels().len(), 9);
            let m = measure::measure(b).unwrap();
            assert!((m.volume - 2000. * std::f64::consts::PI).abs() < 1e-8);
            let display = tessellate::tessellate(b, 0.001).unwrap();
            assert!(b
                .faces
                .iter()
                .all(|f| display.triangle_face_ids.contains(&f.id)));
            let mut broken = b.clone();
            // A different sin/cos implementation can round a shared rail
            // coordinate differently, but it must still meet its own vertex.
            let mut rounded = b.clone();
            let vertex = rounded.vertices[0].position;
            let mut shifted = vertex;
            shifted.x += f64::EPSILON * 16.;
            rounded.vertices[0].position = shifted;
            assert!(validate::validate(&rounded, T).is_err());
            for edge in &mut rounded.edges {
                if let Curve3D::Line { start, end } = &mut edge.curve {
                    if *start == vertex {
                        *start = shifted
                    }
                    if *end == vertex {
                        *end = shifted
                    }
                }
            }
            validate::validate(&rounded, T).unwrap();
            broken.faces[2].domain.v.max += 1.;
            assert!(validate::validate(&broken, T).is_err());
            let mut cold = KernelSessionV2::import_checkpoint_json(
                "cold",
                &s.export_checkpoint_json().unwrap(),
            )
            .unwrap();
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&key).unwrap(), b);
        }
    }
    #[test]
    fn cylinder_generator_partition() {
        let mut s = KernelSessionV2::new("cyl").unwrap();
        let body = primitives::create_cylinder(
            BodyId("cyl".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            10.,
            20.,
        )
        .unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }])
            .unwrap();
        let key = EntityIdV2("cyl".into());
        for (i, (x, y)) in [(0., -10.), (-10., 0.), (6., 8.)].into_iter().enumerate() {
            let a = Vec3::new(x, y, 0.);
            let b = Vec3::new(x, y, 20.);
            stroke(&mut s, i, b, a);
            let wall = s.body(&key).unwrap();
            assert_eq!(wall.faces.len(), 4 + i);
            assert_eq!(wall.edges.len(), 3 * (i + 2));
            assert!(wall.coedges.iter().all(|c| c.twin.is_some()));
            let display = crate::brep::v2::tessellate::tessellate(wall, 0.01).unwrap();
            assert!(wall
                .faces
                .iter()
                .all(|f| display.triangle_face_ids.contains(&f.id)));
            let rev = s.revision();
            stroke(&mut s, 10 + i, a, b);
            assert_eq!(s.revision(), rev);
        }
        for _ in 0..3 {
            s.execute(KernelCommandV2::Undo {}).unwrap();
        }
        assert_eq!(s.body(&key).unwrap(), &body);
        stroke(&mut s, 20, Vec3::new(0., 10., 0.), Vec3::new(0., -10., 20.));
        assert_eq!(s.body(&key).unwrap(), &body);
        assert_eq!(s.entities().count(), 2);
    }
    #[test]
    fn solid_partition_preserves_the_shell() {
        let mut s = KernelSessionV2::new("box").unwrap();
        let body = primitives::create_box(
            BodyId("box".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            8.,
            6.,
            4.,
        )
        .unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }])
            .unwrap();
        let key = EntityIdV2("box".into());
        stroke(&mut s, 0, Vec3::new(2., 0., 4.), Vec3::new(5., 6., 4.));
        let b = s.body(&key).unwrap();
        assert_eq!(b.faces.len(), 7);
        assert_eq!(b.edges.len(), 15);
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));
        assert_eq!(b.shells[0].kind, crate::brep::v2::ShellKind::Outer);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&key).unwrap(), &body);
    }
    #[test]
    fn layer_stroke_replay() {
        use session_document::*;
        let mut s = KernelSessionV2::new("layers").unwrap();
        let uid = |i: u32| DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"));
        let layer = DocumentLayerV2 {
            id: uid(20),
            name: "Walls".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        };
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Initialize(layer),
        })
        .unwrap();
        let p = [point(0., 0.), point(4., 0.), point(0., 4.)];
        for i in 0..3 {
            s.execute(KernelCommandV2::SuperLine {
                id: EntityIdV2(format!("sl{i}")),
                start: p[i],
                end: p[(i + 1) % 3],
                layer: Some(uid(20)),
                object_id: Some(uid(100 + i as u32)),
            })
            .unwrap();
        }
        assert_eq!(counts(&s), (1, 0));
        assert_eq!(s.document.as_ref().unwrap().graph().objects.len(), 1);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.document.as_ref().unwrap().graph().objects.len(), 2);
    }
    #[test]
    fn chained_divider_reuses_boundary_contact() {
        for endpoint in [point(3., 6.), point(6., 3.)] {
            let mut s = KernelSessionV2::new("bent").unwrap();
            square(&mut s, 0, 0., 6.);
            stroke(&mut s, 4, point(0., 3.), point(3., 2.));
            assert_eq!(counts(&s), (1, 1));
            stroke(&mut s, 5, point(3., 2.), endpoint);
            assert_eq!(counts(&s), (2, 0));
        }
    }
    #[test]
    fn stroke_across_an_opening_preserves_the_void() {
        let mut s = KernelSessionV2::new("opening").unwrap();
        let p = |x, y| Vec3::new(x, y, 0.);
        let rings = vec![
            vec![p(0., 0.), p(6., 0.), p(6., 6.), p(0., 6.)],
            vec![p(2., 2.), p(2., 4.), p(4., 4.), p(4., 2.)],
        ];
        let (body, _) = planar("rim".into(), &rings, Vec3::new(0., 0., 1.)).unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }])
            .unwrap();
        stroke(&mut s, 0, p(0., 3.), p(6., 3.));
        assert_eq!(counts(&s), (2, 1));
        assert!(s.entities().any(|(_,e)| matches!(e,KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..} if (*start==p(2.,3.) && *end==p(4.,3.))||(*start==p(4.,3.) && *end==p(2.,3.)))));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&EntityIdV2("rim".into())).unwrap(), &body);
    }
    #[test]
    fn cut_through_filled_frame_and_grid() {
        let mut s = KernelSessionV2::new("window").unwrap();
        square(&mut s, 0, 0., 6.);
        square(&mut s, 4, 2., 4.);
        stroke(&mut s, 8, point(0., 3.), point(6., 3.));
        assert_eq!(counts(&s), (4, 0));
        let mut s = KernelSessionV2::new("grid").unwrap();
        square(&mut s, 0, 0., 6.);
        for (i, u) in [2., 4.].into_iter().enumerate() {
            stroke(&mut s, 4 + 2 * i, point(u, 0.), point(u, 6.));
            stroke(&mut s, 5 + 2 * i, point(0., u), point(6., u));
        }
        assert_eq!(counts(&s), (9, 0));
    }
    #[test]
    fn erase_only_one_of_two_dividers() {
        let mut s = KernelSessionV2::new("heal").unwrap();
        square(&mut s, 0, 0., 6.);
        for (i, x) in [2., 4.].into_iter().enumerate() {
            stroke(&mut s, 4 + i, point(x, 0.), point(x, 6.))
        }
        let b = s.entities().next().unwrap().1.body().unwrap();
        let edge = b
            .coedges
            .iter()
            .find(|c| c.twin.is_some())
            .unwrap()
            .edge
            .clone();
        let target = crate::brep::v2::command::EdgeTargetV2 {
            body: b.id.clone(),
            edge,
        };
        s.execute(KernelCommandV2::HealEdge { target }).unwrap();
        assert_eq!(counts(&s), (2, 0));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (3, 0));
    }
    #[test]
    fn star_produces_six_cells() {
        let mut s = KernelSessionV2::new("star").unwrap();
        let p = |i: usize| {
            let a = (i * 2 % 5) as f64 * std::f64::consts::TAU / 5.;
            Vec3::new(a.cos(), a.sin(), 0.)
        };
        for i in 0..5 {
            stroke(&mut s, i, p(i), p(i + 1))
        }
        assert_eq!(counts(&s), (6, 0));
    }
    fn point(x: f64, y: f64) -> Vec3 {
        Vec3::new(x, y, x + 2. * y)
    }
    fn stroke(s: &mut KernelSessionV2, i: usize, a: Vec3, b: Vec3) {
        let command = KernelCommandV2::SuperLine {
            layer: None,
            object_id: None,
            id: EntityIdV2(format!("s{i}")),
            start: a,
            end: b,
        };
        let json = serde_json::to_string(&command).unwrap();
        assert!(json.contains("super_line"));
        s.execute(serde_json::from_str(&json).unwrap()).unwrap();
    }
    fn square(s: &mut KernelSessionV2, i: usize, a: f64, b: f64) {
        let p = [point(a, a), point(b, a), point(b, b), point(a, b)];
        for k in 0..4 {
            stroke(s, i + k, p[k], p[(k + 1) % 4])
        }
    }
    fn counts(s: &KernelSessionV2) -> (usize, usize) {
        let faces = s.entities().filter(|(_, e)| e.body().is_some()).count();
        (
            s.entities()
                .filter_map(|(_, e)| e.body())
                .map(|b| b.faces.len())
                .sum(),
            s.entities().count() - faces,
        )
    }
    #[test]
    fn resize_last_line_reintersects_and_undo_restores_the_original() {
        let mut s = KernelSessionV2::new("measure").unwrap();
        stroke(&mut s, 0, point(2., -1.), point(2., 1.));
        stroke(&mut s, 1, point(0., 0.), point(1., 0.));
        let resize = |end| KernelCommandV2::ResizeSuperLine {
            previous: EntityIdV2("s1".into()),
            id: EntityIdV2("new".into()),
            start: point(0., 0.),
            end,
            layer: None,
            object_id: None,
        };
        assert!(s.execute(resize(point(1., 1.))).is_err());
        assert_eq!(s.revision(), 2);
        s.execute(resize(point(3., 0.))).unwrap();
        assert_eq!(counts(&s), (0, 4));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 2));
        assert!(s.entities.contains_key(&EntityIdV2("s1".into())));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(counts(&s), (0, 4));
    }
    #[test]
    fn pencil_batch_accepts_32768_and_rejects_the_next_entity_atomically() {
        let mut s = KernelSessionV2::new("capacity").unwrap();
        let lines = |n: usize| {
            (0..n)
                .map(|i| KernelEntityV2::Curve {
                    id: EntityIdV2(format!("edge-{i}")),
                    curve: Curve3D::Line {
                        start: point(0., i as f64),
                        end: point(1., i as f64),
                    },
                })
                .collect::<Vec<_>>()
        };
        let error = s.import_entities_atomic_at(0, lines(32_769)).unwrap_err();
        assert!(error.to_string().contains("expected 1 to 32768 entities"));
        assert_eq!(counts(&s), (0, 0));
        s.import_entities_atomic_at(0, lines(32_768)).unwrap();
        assert_eq!(counts(&s), (0, 32_768));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 0));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(counts(&s), (0, 32_768));
    }

    #[test]
    fn incision_preserves_long_uninterrupted_runs() {
        let mut s = KernelSessionV2::new("dense").unwrap();
        let points = (0..=5000).map(|i| point(i as f64, 0.)).collect();
        s.execute(KernelCommandV2::Polyline {
            id: EntityIdV2("long".into()),
            points,
            closed: false,
        })
        .unwrap();
        stroke(&mut s, 0, point(2500.5, -1.), point(2500.5, 1.));
        assert_eq!(counts(&s), (0, 6));
        let n: usize = s
            .entities()
            .filter_map(|(_, e)| match e {
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve },
                    ..
                } => Some(curve.control_points.len() - 1),
                _ => None,
            })
            .sum();
        assert_eq!(n, 4999);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 1));
    }

    #[test]
    fn polyline_cut_keeps_tail_and_undo_restores_curve() {
        let mut s = KernelSessionV2::new("poly").unwrap();
        let id = EntityIdV2("wire".into());
        let points = vec![point(0., 0.), point(4., 0.), point(4., 4.)];
        s.execute(KernelCommandV2::Polyline {
            id: id.clone(),
            points: points.clone(),
            closed: false,
        })
        .unwrap();
        let before = s.entities[&id].clone();
        stroke(&mut s, 0, point(3., 2.), point(5., 2.));
        assert_eq!(counts(&s), (0, 5));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 1));
        assert_eq!(s.entities[&id], before);
        stroke(&mut s, 1, points[2], points[0]);
        assert_eq!(counts(&s), (1, 0));
    }

    #[test]
    fn circular_strokes_keep_analytic_arcs_and_true_contacts() {
        use crate::brep::v2::ParameterRange;
        let p = |x, y| Vec3::new(x, y, 0.);
        let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
        let circle = || {
            let mut s = KernelSessionV2::new("circle").unwrap();
            s.execute(KernelCommandV2::Circle {
                id: EntityIdV2("ring".into()),
                placement,
                radius: 2.,
            })
            .unwrap();
            s
        };
        let mut s = circle();
        stroke(&mut s, 0, p(-3., 2.), p(3., 2.));
        assert_eq!(counts(&s), (0, 3));
        assert!(matches!(
            s.entity(&EntityIdV2("ring".into())),
            Some(KernelEntityV2::Curve {
                curve: Curve3D::Circle { .. },
                ..
            })
        ));
        let mut s = circle();
        stroke(&mut s, 0, Vec3::new(-3., 0., 1.), Vec3::new(3., 0., 1.));
        assert_eq!(counts(&s), (0, 2));
        let mut s = circle();
        stroke(&mut s, 0, p(-3., 0.5), p(3., 0.5));
        assert_eq!(counts(&s), (2, 2));
        for b in s.entities().filter_map(|(_, e)| e.body()) {
            assert!(b
                .edges
                .iter()
                .any(|e| matches!(e.curve,Curve3D::Arc{radius,..} if radius==2.)));
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 1));
        let mut s = KernelSessionV2::new("arch").unwrap();
        s.execute(KernelCommandV2::Arc {
            id: EntityIdV2("arch".into()),
            placement,
            radius: 2.,
            angles: ParameterRange {
                min: 0.,
                max: std::f64::consts::PI,
            },
        })
        .unwrap();
        stroke(&mut s, 0, p(-2., 0.), p(2., 0.));
        assert_eq!(counts(&s), (1, 0));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        stroke(&mut s, 1, p(0., 1.), p(0., 3.));
        assert_eq!(counts(&s), (0, 4));
    }

    #[test]
    fn rectangle_diagonal_forms_two_cells() {
        let mut s = KernelSessionV2::new("rect").unwrap();
        s.execute(KernelCommandV2::Rectangle {
            id: EntityIdV2("rim".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4.,
            height: 3.,
        })
        .unwrap();
        stroke(&mut s, 0, Vec3::new(0., 0., 0.), Vec3::new(4., 3., 0.));
        assert_eq!(counts(&s), (2, 0));
        assert_eq!(s.entities().count(), 1);
        let b = s.entities().next().unwrap().1.body().unwrap();
        assert_eq!(b.edges.len(), 5);
        assert_eq!(b.coedges.iter().filter(|c| c.twin.is_some()).count(), 2);
    }

    #[test]
    fn survey_coordinates_keep_local_profiles_and_world_cuts() {
        let mut s = KernelSessionV2::new("survey").unwrap();
        let a = 1_000_000.;
        square(&mut s, 0, a, a + 1.);
        assert_eq!(counts(&s), (1, 0));
        let body = s.entities().find_map(|(_, e)| e.body()).unwrap();
        for vertex in &body.vertices {
            assert!(vertex.position.length() <= (point(a + 1., a + 1.) - point(a, a)).length() + T);
            let p = body.placement.world_point(vertex.position).unwrap();
            assert!([a, a + 1.].contains(&p.x) && [a, a + 1.].contains(&p.y));
            assert!((p - point(p.x, p.y)).length() <= T);
        }
        stroke(&mut s, 4, point(a, a + 0.5), point(a + 1., a + 0.5));
        assert_eq!(counts(&s), (2, 0));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (1, 0));
    }
    #[test]
    fn close_split_restore() {
        let mut s = KernelSessionV2::new("pencil").unwrap();
        square(&mut s, 0, 0., 4.);
        assert_eq!(counts(&s), (1, 0));
        stroke(&mut s, 4, point(-1., 2.), point(5., 2.));
        assert_eq!(counts(&s), (2, 2));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (1, 0));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(counts(&s), (0, 3));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(counts(&s), (1, 0));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(counts(&s), (2, 2));
    }
    #[test]
    fn nested_trim() {
        let mut s = KernelSessionV2::new("nested").unwrap();
        square(&mut s, 0, 0., 6.);
        square(&mut s, 4, 1., 5.);
        square(&mut s, 8, 2., 4.);
        assert_eq!(counts(&s), (3, 0));
        assert_eq!(
            s.entities()
                .map(|(_, e)| e
                    .body()
                    .unwrap()
                    .faces
                    .iter()
                    .map(|f| f.inner_loops.len())
                    .sum::<usize>())
                .sum::<usize>(),
            2
        );
    }
    #[test]
    fn crossing_and_degenerate() {
        let mut s = KernelSessionV2::new("cross").unwrap();
        stroke(&mut s, 0, point(0., 0.), point(2., 2.));
        stroke(&mut s, 1, point(2., 0.), point(0., 2.));
        assert_eq!(counts(&s), (0, 4));
        assert!(s
            .execute(KernelCommandV2::SuperLine {
                layer: None,
                object_id: None,
                id: EntityIdV2("bad".into()),
                start: point(0., 0.),
                end: point(0., 0.)
            })
            .is_err());
        assert_eq!(counts(&s), (0, 4));
    }
}
