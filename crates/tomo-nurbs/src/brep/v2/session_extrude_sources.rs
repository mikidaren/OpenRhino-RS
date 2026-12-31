//! One native translated extrusion per selected source. No display geometry
//! participates; the stored curve or owned face chart supplies the boundary.
//! Created bodies and their active-layer bindings publish together.
use super::session_batch_types::{
    ExtrudeSourceOutputV2, ExtrudeSourceV2, MAX_BATCH_TARGETS, MAX_BATCH_WORK,
};
use super::session_document::{
    self as doc, DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentMaterialSourceV2,
    DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
};
use super::*;
use crate::brep::v2::{
    sweep_extrude::{
        closed_polyline_profile, create_extrude_circle_open, create_extrude_profile,
        create_extrude_profile_open, create_open_curve_extrude, create_planar_srf, PlanarProfile,
        ProfileSegment,
    },
    Face, LoopId, PCurve2D, ShellKind, Surface3D,
};
use crate::NurbsCurve;
use std::borrow::Cow;
use tomo_geom::Plane;

const MAX_PROFILE_SEGMENTS: usize = 256;
const MAX_PROFILE_HOLES: usize = 32;
fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "extrude sources",
        reason: reason.into(),
    }
    .into()
}
fn unsupported(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "extrude sources",
        reason: reason.into(),
    }
    .into()
}
fn displacement_local(placement: RigidPlacement, delta: Vec3) -> Vec3 {
    let f = placement.frame();
    Vec3::new(
        delta.dot(f.x_axis),
        delta.dot(f.y_axis),
        delta.dot(f.normal),
    )
}
fn supported_trim(face: &Face, body: &BrepBodyV2) -> bool {
    if !matches!(face.surface, Surface3D::Plane { .. })
        || face.outer_loop.is_none()
        || face.inner_loops.len() > MAX_PROFILE_HOLES
    {
        return false;
    }
    let mut segments = 0usize;
    for id in face.outer_loop.iter().chain(&face.inner_loops) {
        let Some(ring) = body.loops.iter().find(|ring| &ring.id == id) else {
            return false;
        };
        if ring.coedges.is_empty() {
            return false;
        }
        segments = segments.saturating_add(ring.coedges.len());
        if segments > MAX_PROFILE_SEGMENTS {
            return false;
        }
        for cid in &ring.coedges {
            if !body.coedges.iter().any(|c| {
                &c.id == cid && matches!(c.pcurve, PCurve2D::Line { .. } | PCurve2D::Arc { .. })
            }) {
                return false;
            }
        }
    }
    true
}
fn planar_extrusion_sheet(body: &BrepBodyV2) -> Result<Cow<'_, BrepBodyV2>> {
    if !matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Open) {
        return Err(unsupported("Choose a single open planar sheet."));
    }
    let [face] = body.faces.as_slice() else {
        return Err(unsupported("Choose a single open planar sheet."));
    };
    if supported_trim(face, body) {
        return Ok(Cow::Borrowed(body));
    }
    if !matches!(face.surface, Surface3D::NurbsSurface { .. }) {
        return Err(unsupported(
            "Choose a planar sheet bounded by native lines or arcs.",
        ));
    }
    let normalized = crate::brep::v2::sheet_sew::planar_panel(body, GEOMETRY_TOLERANCE)?;
    let Surface3D::Plane { frame } = normalized.faces[0].surface else {
        return Err(unsupported(
            "The sheet could not be expressed as an exact planar profile.",
        ));
    };
    // The sweep constructor lifts these normalized line trims to make its
    // base masters. Reject a chart that would round even one endpoint.
    for c in &normalized.coedges {
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(unsupported(
                "The sheet must have whole straight boundary masters.",
            ));
        };
        let Some(Curve3D::Line { start: a, end: b }) = normalized
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .map(|e| &e.curve)
        else {
            return Err(unsupported(
                "The sheet must have whole straight boundary masters.",
            ));
        };
        let (a, b) = if c.orientation == crate::brep::v2::Orientation::Forward {
            (*a, *b)
        } else {
            (*b, *a)
        };
        if (
            frame.point_at(start[0], start[1]),
            frame.point_at(end[0], end[1]),
        ) != (a, b)
        {
            return Err(unsupported(
                "This planar extrusion chart cannot lift its authored boundary exactly.",
            ));
        }
    }
    Ok(normalized)
}
/// Native shape classification, not execution authority: the direction,
/// geometry certificate, document scope and revision still need validation.
pub fn supports_planar_sheet_extrusion(body: &BrepBodyV2) -> bool {
    planar_sheet_extrusion_normal(body).is_some()
}

/// World normal from the same certified native sheet chart used to extrude.
/// The presentation can hide tangent directions without inspecting tessellation.
pub fn planar_sheet_extrusion_normal(body: &BrepBodyV2) -> Option<Vec3> {
    let sheet = planar_extrusion_sheet(body).ok()?;
    let Surface3D::Plane { frame } = &sheet.faces.first()?.surface else {
        return None;
    };
    sheet.placement.world_vector(frame.normal).ok()
}

fn extrude_sheet(body: &BrepBodyV2, id: BodyId, delta: Vec3) -> Result<BrepBodyV2> {
    let normalized = planar_extrusion_sheet(body)?;
    let output = extrude_face(&normalized, &normalized.faces[0], id, delta)?;
    if let Cow::Owned(normalized) = normalized {
        for edge in &normalized.edges {
            let Curve3D::Line { start: a, end: b } = edge.curve else {
                return Err(unsupported(
                    "The sheet must have whole straight boundary masters.",
                ));
            };
            let preserved = output
                .edges
                .iter()
                .filter(|e| {
                    matches!(e.curve, Curve3D::Line { start, end } if
                    (start == a && end == b) || (start == b && end == a))
                })
                .count();
            if preserved != 1 {
                return Err(unsupported(
                    "The extrusion does not preserve an exact copy of the sheet boundary.",
                ));
            }
        }
    }
    Ok(output)
}
fn ring(body: &BrepBodyV2, id: &LoopId) -> Result<Vec<ProfileSegment>> {
    let ring = body
        .loops
        .iter()
        .find(|r| &r.id == id)
        .ok_or_else(|| invalid("selected face boundary is missing"))?;
    ring.coedges.iter().map(|cid|{
        let coedge=body.coedges.iter().find(|c|&c.id==cid).ok_or_else(||invalid("selected face has a missing boundary coedge"))?;
        Ok(match &coedge.pcurve{
            PCurve2D::Line{start,end,..}=>ProfileSegment::Line{start:*start,end:*end},
            PCurve2D::Arc{center,radius,angles,reversed}=>ProfileSegment::Arc{center:*center,radius:*radius,start_angle:if *reversed{angles.max}else{angles.min},sweep_angle:if *reversed{angles.min-angles.max}else{angles.max-angles.min}},
            _=>return Err(unsupported("Choose a planar face bounded by native lines or arcs; spline trims are not yet supported.")),
        })
    }).collect()
}
fn extrude_face(body: &BrepBodyV2, face: &Face, id: BodyId, delta: Vec3) -> Result<BrepBodyV2> {
    validate::validate(body, GEOMETRY_TOLERANCE)?;
    if !supported_trim(face, body) {
        return Err(unsupported(
            "Choose a planar face bounded by native lines or arcs.",
        ));
    }
    let Surface3D::Plane { frame } = face.surface else {
        return Err(unsupported("Choose a planar face."));
    };
    let outer = ring(
        body,
        face.outer_loop
            .as_ref()
            .ok_or_else(|| invalid("face has no outer boundary"))?,
    )?;
    let holes = face
        .inner_loops
        .iter()
        .map(|id| ring(body, id))
        .collect::<Result<Vec<_>>>()?;
    let profile = PlanarProfile {
        frame,
        outer,
        holes,
    };
    let mut output = create_extrude_profile(
        id,
        &profile,
        displacement_local(body.placement, delta),
        GEOMETRY_TOLERANCE,
    )?;
    // Source chart coordinates are body-local; keep actual rigid placement.
    output.placement = body.placement;
    Ok(output)
}
fn closed_linear_profile(id: BodyId, curve: &NurbsCurve, delta: Vec3) -> Result<BrepBodyV2> {
    let control = &curve.control_points;
    if curve.degree != 1
        || control.len() < 4
        || control.len() > MAX_PROFILE_SEGMENTS + 1
        || control.first().map(|p| p.pos) != control.last().map(|p| p.pos)
        || !curve
            .knots
            .get(1..=control.len())
            .is_some_and(|knots| knots.windows(2).all(|x| x[0] < x[1]))
    {
        return Err(unsupported(
            "Choose a closed circle or continuous closed planar line chain for an uncapped extrusion.",
        ));
    }
    let origin = control[0].pos;
    // A continuous degree-one rational span traces the same straight
    // segment for any positive endpoint weights; do not exclude it just
    // because the parameter speed is nonuniform. Require clamped ends and
    // the actual closed geometric seam instead.
    if curve.knots.first() != curve.knots.get(1)
        || curve.knots.last() != curve.knots.get(curve.knots.len() - 2)
        || curve.start_point().distance(origin) > GEOMETRY_TOLERANCE
        || curve.end_point().distance(origin) > GEOMETRY_TOLERANCE
    {
        return Err(unsupported(
            "The closed curve must have a genuine closed seam.",
        ));
    }
    let points: Vec<_> = control.iter().map(|cp| cp.pos).collect();
    let (placement, profile) = closed_polyline_profile(&points, GEOMETRY_TOLERANCE)?;
    let mut body = create_extrude_profile_open(
        id,
        &profile,
        displacement_local(placement, delta),
        GEOMETRY_TOLERANCE,
    )?;
    body.placement = placement;
    Ok(body)
}
/// A straight source swept in a nonparallel direction is an analytic
/// parallelogram, not an inherently curved NURBS patch. Author it through
/// the existing planar-surface builder so it can itself be extruded later.
fn line_sheet(id: BodyId, start: Vec3, end: Vec3, delta: Vec3) -> Result<BrepBodyV2> {
    let span = end - start;
    let width = span.length();
    if !width.is_finite() || width <= GEOMETRY_TOLERANCE {
        return Err(unsupported("Choose a nondegenerate line."));
    }
    let x_axis = span * (1. / width);
    let cross = x_axis.cross(delta);
    let height = cross.length();
    if !height.is_finite() || height <= GEOMETRY_TOLERANCE {
        return Err(unsupported(
            "Extrude a line in a direction not parallel to the line.",
        ));
    }
    let normal = cross * (1. / height);
    let y_axis = normal.cross(x_axis).normalize();
    let placement = RigidPlacement::try_from(Plane {
        origin: start,
        x_axis,
        y_axis,
        normal,
    })
    .map_err(BrepV2Error::from)?;
    let local = displacement_local(placement, delta);
    if placement
        .world_point(Vec3::new(width, 0., 0.))
        .map_err(BrepV2Error::from)?
        .distance(end)
        > GEOMETRY_TOLERANCE
        || placement
            .world_vector(Vec3::new(local.x, local.y, 0.))
            .map_err(BrepV2Error::from)?
            .distance(delta)
            > GEOMETRY_TOLERANCE
    {
        return Err(unsupported(
            "The line or requested extrusion cannot be represented in its planar chart.",
        ));
    }
    let uv = [
        [0., 0.],
        [width, 0.],
        [width + local.x, local.y],
        [local.x, local.y],
    ];
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: uv[i],
                end: uv[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    };
    let mut body = create_planar_srf(id, &profile, GEOMETRY_TOLERANCE)?;
    body.placement = placement;
    Ok(body)
}
fn open_sweep(id: BodyId, curve: NurbsCurve, delta: Vec3) -> Result<BrepBodyV2> {
    Ok(create_open_curve_extrude(id, curve, delta, GEOMETRY_TOLERANCE)?)
}
fn extrude_curve(id: BodyId, curve: &Curve3D, delta: Vec3) -> Result<BrepBodyV2> {
    match curve {
        Curve3D::Line { start, end } => line_sheet(id, *start, *end, delta),
        Curve3D::Circle { frame, radius } => Ok(create_extrude_circle_open(
            id, *frame, *radius, delta, GEOMETRY_TOLERANCE,
        )?),
        Curve3D::NurbsCurve { curve } if curve.closed => {
            closed_linear_profile(id.clone(), curve, delta)
                .or_else(|_| open_sweep(id, curve.clone(), delta))
        }
        Curve3D::NurbsCurve { curve } if curve.degree == 1 && curve.control_points.len() == 2 => {
            line_sheet(id, curve.start_point(), curve.end_point(), delta)
        }
        Curve3D::NurbsCurve { curve } => open_sweep(id, curve.clone(), delta),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            let curve = NurbsCurve::arc_on_plane(
                *frame,
                *radius,
                angles.min.to_degrees(),
                angles.max.to_degrees(),
            )
            .map_err(BrepV2Error::from)?;
            open_sweep(id, curve, delta)
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let curve =
                crate::nurbs_ellipse(*frame, *radius_x, *radius_y).map_err(BrepV2Error::from)?;
            open_sweep(id, curve, delta)
        }
    }
}
fn check_destination(
    graph: Option<&DocumentGraphV2>,
    layer: &Option<DocumentIdV2>,
    rows: &[ExtrudeSourceOutputV2],
) -> Result<()> {
    match (graph, layer) {
        (None, None) if rows.iter().all(|r| r.object_id.is_none()) => Ok(()),
        (Some(graph), Some(layer)) => {
            let state = doc::effective_layer_state(graph, layer)?;
            if !state.visible || state.locked {
                return Err(invalid("Choose a visible, unlocked destination layer."));
            }
            let mut known = doc::graph_ids(graph);
            for row in rows {
                let object = row.object_id.as_ref().ok_or_else(|| {
                    invalid("Each new extrusion needs a fresh object UUID on the active layer.")
                })?;
                if !doc::good_uuid(object) || !known.insert(object.clone()) {
                    return Err(invalid(
                        "Each new extrusion needs a distinct fresh object UUID.",
                    ));
                }
            }
            Ok(())
        }
        _ => Err(invalid(
            "Choose the current native destination layer and explicit output identities.",
        )),
    }
}
impl KernelSessionV2 {
    pub(super) fn prepare_extrude_sources(
        &self,
        rows: Vec<ExtrudeSourceOutputV2>,
        delta: Vec3,
        layer: Option<DocumentIdV2>,
    ) -> Result<Option<EntityEdit>> {
        checked_point(delta)?;
        if !delta.length().is_finite() || delta.length() <= GEOMETRY_TOLERANCE {
            return Err(invalid("Enter a nonzero extrusion distance."));
        }
        if !(1..=MAX_BATCH_TARGETS).contains(&rows.len())
            || rows
                .iter()
                .map(|r| &r.source)
                .collect::<BTreeSet<_>>()
                .len()
                != rows.len()
        {
            return Err(invalid(
                "Select distinct native extrusion sources within the batch limit.",
            ));
        }
        let mut ids = BTreeSet::new();
        let source_ids = rows
            .iter()
            .map(|r| r.source.entity_id())
            .collect::<Vec<_>>();
        self.check_editable_roots(&source_ids)?;
        let graph = self.document_graph();
        check_destination(graph, &layer, &rows)?;
        let mut candidate = graph.cloned();
        let mut bodies = Vec::with_capacity(rows.len());
        let mut work = 0usize;
        for row in &rows {
            valid_id(&row.entity_id.0, "extrusion output")?;
            if !ids.insert(row.entity_id.clone()) || self.allocated.contains(&row.entity_id) {
                return Err(KernelSessionErrorV2::DuplicateEntity(row.entity_id.clone()));
            }
            if row
                .object_id
                .as_ref()
                .is_some_and(|id| self.allocated_document.contains(id))
            {
                return Err(invalid("Extrusion object UUID has already been used."));
            }
            let id = BodyId(row.entity_id.0.clone());
            let source = self
                .entity(&row.source.entity_id())
                .ok_or_else(|| invalid("Extrusion source is missing."))?;
            work = work.saturating_add(match source {
                KernelEntityV2::Body { body } => topology_refs(body).len(),
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve },
                    ..
                } => curve.control_points.len(),
                _ => 1,
            });
            if work > MAX_BATCH_WORK {
                return Err(invalid(
                    "Extrusion source exceeds the batch geometry budget.",
                ));
            }
            let output = match (&row.source, source) {
                (ExtrudeSourceV2::Curve { .. }, KernelEntityV2::Curve { curve, .. }) => {
                    extrude_curve(id, curve, delta)?
                }
                (ExtrudeSourceV2::Sheet { .. }, KernelEntityV2::Body { body }) => {
                    extrude_sheet(body, id, delta)?
                }
                (ExtrudeSourceV2::Face { face: face_id, .. }, KernelEntityV2::Body { body }) => {
                    let face = body
                        .faces
                        .iter()
                        .find(|f| &f.id == face_id)
                        .ok_or_else(|| invalid("Selected native face no longer exists."))?;
                    if matches!(face.surface, Surface3D::NurbsSurface { .. }) {
                        // Only the exact single-open-sheet normalization is
                        // supported, not extraction or flattening of a solid face.
                        extrude_sheet(body, id, delta)?
                    } else {
                        extrude_face(body, face, id, delta)?
                    }
                }
                _ => return Err(unsupported(
                    "Choose native curves or an open planar sheet; use PushPull for solid faces.",
                )),
            };
            work = work.saturating_add(topology_refs(&output).len());
            if work > MAX_BATCH_WORK {
                return Err(invalid(
                    "Extrusion output exceeds the batch geometry budget.",
                ));
            }
            if let (Some(graph), Some(layer), Some(object_id)) =
                (&mut candidate, &layer, &row.object_id)
            {
                graph.objects.push(DocumentObjectV2 {
                    id: object_id.clone(),
                    name: String::new(),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer: layer.clone(),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity {
                        id: row.entity_id.clone(),
                    },
                });
            }
            bodies.push(output);
        }
        // Existing canonical insertion and graph batch history validate IDs,
        // B-Rep, placement, new native UUIDs and linked geometry atomically.
        let records = self.prepare_body_batch(bodies)?.records;
        self.finish_batch(records, candidate)
    }
}
