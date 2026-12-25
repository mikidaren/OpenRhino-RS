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
        create_extrude_profile, create_extrude_profile_open, create_planar_srf, create_sweep1,
        sweep_curve_wall, PlanarProfile, ProfileSegment,
    },
    Face, LoopId, PCurve2D, ShellKind, Surface3D,
};
use crate::NurbsCurve;
use std::f64::consts::PI;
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
/// Native shape classification, not execution authority: the direction,
/// geometry certificate, document scope and revision still need validation.
pub fn supports_planar_sheet_extrusion(body: &BrepBodyV2) -> bool {
    matches!(body.shells.as_slice(),[shell] if shell.kind==ShellKind::Open)
        && matches!(body.faces.as_slice(),[face] if supported_trim(face,body))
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
fn circle_profile(id: BodyId, frame: Plane, radius: f64, delta: Vec3) -> Result<BrepBodyV2> {
    let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            ProfileSegment::Arc {
                center: [0., 0.],
                radius,
                start_angle: 0.,
                sweep_angle: PI,
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius,
                start_angle: PI,
                sweep_angle: PI,
            },
        ],
        holes: vec![],
    };
    let mut body = create_extrude_profile_open(
        id,
        &profile,
        displacement_local(placement, delta),
        GEOMETRY_TOLERANCE,
    )?;
    body.placement = placement;
    Ok(body)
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
    let x_axis = (control[1].pos - origin).normalize();
    let normal = control
        .iter()
        .skip(2)
        .find_map(|p| {
            let cross = x_axis.cross(p.pos - origin);
            (cross.length() > GEOMETRY_TOLERANCE).then(|| cross.normalize())
        })
        .ok_or_else(|| {
            unsupported("Closed profile is collinear; choose a nondegenerate planar outline.")
        })?;
    let y_axis = normal.cross(x_axis).normalize();
    let placement = RigidPlacement::try_from(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    })
    .map_err(BrepV2Error::from)?;
    let mut uv = Vec::with_capacity(control.len());
    for cp in control {
        let p = placement.local_point(cp.pos).map_err(BrepV2Error::from)?;
        // Do not silently project an unrelated non-planar source curve.
        if p.z.abs() > GEOMETRY_TOLERANCE
            || placement
                .world_point(Vec3::new(p.x, p.y, 0.))
                .map_err(BrepV2Error::from)?
                .distance(cp.pos)
                > GEOMETRY_TOLERANCE
        {
            return Err(unsupported(
                "The closed outline is not planar; choose a planar profile.",
            ));
        }
        uv.push([p.x, p.y]);
    }
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: uv
            .windows(2)
            .map(|w| ProfileSegment::Line {
                start: w[0],
                end: w[1],
            })
            .collect(),
        holes: vec![],
    };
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
    let origin = curve.start_point();
    let profile = curve.translate(-origin);
    let rail = Curve3D::Line {
        start: Vec3::zero(),
        end: delta,
    };
    let mut body = if profile.closed
        || profile.start_point().distance(profile.end_point()) <= GEOMETRY_TOLERANCE
    {
        sweep_curve_wall(id, &profile, delta, GEOMETRY_TOLERANCE)?
    } else {
        create_sweep1(id.clone(), &rail, &profile, GEOMETRY_TOLERANCE)
            .or_else(|_| sweep_curve_wall(id, &profile, delta, GEOMETRY_TOLERANCE))?
    };
    body.placement = RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(BrepV2Error::from)?;
    Ok(body)
}
fn extrude_curve(id: BodyId, curve: &Curve3D, delta: Vec3) -> Result<BrepBodyV2> {
    match curve {
        Curve3D::Line { start, end } => line_sheet(id, *start, *end, delta),
        Curve3D::Circle { frame, radius } => {
            // Some analytic wall families do not have a cold-read certificate;
            // an exact rational conic uses the same open-wall path as ellipses.
            if let Ok(body) = circle_profile(id.clone(), *frame, *radius, delta) {
                if validate::validate(&body, GEOMETRY_TOLERANCE).is_ok() {
                    return Ok(body);
                }
            }
            open_sweep(
                id,
                crate::nurbs_ellipse(*frame, *radius, *radius).map_err(BrepV2Error::from)?,
                delta,
            )
        }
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
                (ExtrudeSourceV2::Sheet { .. }, KernelEntityV2::Body { body })
                    if supports_planar_sheet_extrusion(body) =>
                {
                    extrude_face(body, &body.faces[0], id, delta)?
                }
                (ExtrudeSourceV2::Face { face: face_id, .. }, KernelEntityV2::Body { body }) => {
                    let face = body
                        .faces
                        .iter()
                        .find(|f| &f.id == face_id)
                        .ok_or_else(|| invalid("Selected native face no longer exists."))?;
                    extrude_face(body, face, id, delta)?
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
