//! Prepare exact public sweep/revolve constructions from live curve entities.
//! Canonical typed commands do the geometry and own preview/execute/history.
use serde::Deserialize;
#[path = "point_curves_v2.rs"]
pub(crate) mod point_curves;
#[path = "spiral_curve_v2.rs"]
mod spiral_curve;
#[path = "duplicate_edge_v2.rs"]
mod duplicate_edge;
#[path = "duplicate_border_v2.rs"]
mod duplicate_border;
use std::collections::BTreeSet;
use std::f64::consts::PI;
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::{curve::{InterpolationKnotStyle, InterpolationTangent}, ControlPoint, NurbsCurve};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, FaceTargetV2, KernelCommandV2, KernelEntityV2},
    session::{ArchitectDivisionV2, KernelSessionV2},
    session_document::{AuthoredLayerCreateBatchV2, AuthoredLayerObjectV2, AuthoredLoftSectionV2,
        AuthoredPrimitiveV2, AuthoredProfileV2, DocumentEditV2, DocumentIdV2},
    BodyId, BrepBodyV2, Curve3D, FaceId, RigidPlacement, ShellKind, Surface3D,
    sweep_extrude::{create_extrude_profile, create_loft, create_planar_srf, project_conic_to_planar_face,
        project_line_spans_to_planar_face, project_line_to_cylindrical_face, project_line_to_planar_face,
        project_nurbs_to_planar_face, CylinderProjectionPiece, PlanarProfile, ProfileSegment},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectionBatch {
    layer: DocumentIdV2,
    object_ids: Vec<DocumentIdV2>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Feature {
    DivideStations {
        sources: Vec<EntityIdV2>, output_prefix: String, division: ArchitectDivisionV2, mark_ends: bool,
    },
    CurvePoints { body_id: BodyId, points: Vec<Vec3>, mode: point_curves::Mode, degree: Option<usize>, closed: bool },
    OpenInterpCurve { body_id: BodyId, points: Vec<Vec3>, knot_style: Option<InterpolationKnotStyle>, start_tangent: Option<InterpolationTangent>,
        end_tangent: Option<InterpolationTangent> },
    Ellipse { body_id: BodyId, frame: Plane, radius_x: f64, radius_y: f64 },
    SpiralCurve { body_id: BodyId, frame: Plane, radius_start: f64, radius_end: f64, height: f64, turns: f64, tolerance: f64 },
    DupEdge { body_id: BodyId, source: EntityIdV2, edge_id: tomo_nurbs::brep::v2::EdgeId },
    DupBorder { body_id: BodyId, source: EntityIdV2, face_id: Option<tomo_nurbs::brep::v2::FaceId>,
        layer: DocumentIdV2, object_ids: Vec<DocumentIdV2> },
    Revolve { body_id: BodyId, profile: EntityIdV2, origin: Vec3, axis: Vec3, radians: f64 },
    Sweep1 { body_id: BodyId, profile: EntityIdV2, rail: EntityIdV2 },
    Sweep2 { body_id: BodyId, profile: EntityIdV2, rail_a: EntityIdV2, rail_b: EntityIdV2 },
    ExtrudeCurve { body_id: BodyId, profile: EntityIdV2, frame: Plane, distance: f64, solid: Option<bool>, #[serde(default)] both_sides: bool, #[serde(default)] authored: bool, #[serde(default)] source_plane: bool },
    OffsetCurve { body_id: BodyId, profile: EntityIdV2, frame: Plane, side_point: Vec3, distance: Option<f64> },
    ProjectCurve { body_id: BodyId, profile: EntityIdV2, target: FaceTargetV2, direction: Vec3,
        batch: Option<ProjectionBatch> },
    PullCurve { body_id: BodyId, profile: EntityIdV2, target: FaceTargetV2,
        batch: Option<ProjectionBatch> },
    PlanarSrfCurves { body_id: BodyId, curves: Vec<EntityIdV2>, frame: Plane, #[serde(default)] authored: bool },
    LoftCurves { body_id: BodyId, sections: Vec<EntityIdV2>, #[serde(default)] authored: bool },
}
fn curve<'a>(session:&'a KernelSessionV2, id:&EntityIdV2) -> Result<&'a Curve3D,String> {
    match session.entity(id) {
        Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve),
        _ => Err("Pick a live exact curve in this document.".into()),
    }
}
pub(crate) fn prepare_surface_feature(session:&KernelSessionV2, raw:&str) -> Result<KernelCommandV2,String> {
    let feature:Feature=serde_json::from_str(raw).map_err(|e|e.to_string())?;
    let body_id=match &feature {
        Feature::DivideStations{..}=>None,
        Feature::CurvePoints{body_id,..}|Feature::OpenInterpCurve{body_id,..}|Feature::Ellipse{body_id,..}|Feature::Revolve{body_id,..}|Feature::Sweep1{body_id,..}|Feature::Sweep2{body_id,..}
        |Feature::DupEdge{body_id,..}|Feature::DupBorder{body_id,..}|Feature::SpiralCurve{body_id,..}|Feature::ExtrudeCurve{body_id,..}|Feature::OffsetCurve{body_id,..}
        |Feature::PlanarSrfCurves{body_id,..}|Feature::LoftCurves{body_id,..}
        |Feature::ProjectCurve{body_id,..}|Feature::PullCurve{body_id,..}=>Some(body_id)
    };
    if body_id.is_some_and(|id| id.0.is_empty() || id.0.len()>128 || id.0.trim()!=id.0 || id.0.chars().any(char::is_control)
        || session.entity(&EntityIdV2::from(id)).is_some())
    {
        return Err("A fresh exact body ID is required.".into());
    }
    // Session curve entities and requested axes already use world SI
    // coordinates. Identity placement leaves the authored basis unchanged.
    let placement=RigidPlacement::try_from(Plane::xy()).map_err(|e|e.to_string())?;
    Ok(match feature {
        Feature::DivideStations { sources, output_prefix, division, mark_ends } =>
            session.prepare_divide_stations_at(session.revision(), &sources, &output_prefix, &division, mark_ends)
                .map_err(|e| e.to_string())?,
        Feature::CurvePoints { body_id, points, mode, degree, closed } =>
            point_curves::prepare(EntityIdV2(body_id.0), points, mode, degree, closed, None, [None; 2])?,
        Feature::OpenInterpCurve { body_id, points, knot_style, start_tangent, end_tangent } =>
            point_curves::prepare(EntityIdV2(body_id.0), points, point_curves::Mode::Interpolate,
                None, false, knot_style, [start_tangent, end_tangent])?,
        Feature::Ellipse { body_id, frame, radius_x, radius_y } =>
            ellipse(EntityIdV2(body_id.0), frame, radius_x, radius_y)?,
        Feature::SpiralCurve { body_id, frame, radius_start, radius_end, height, turns, tolerance } =>
            spiral_curve::prepare(EntityIdV2(body_id.0), frame, radius_start, radius_end, height, turns, tolerance)?,
        Feature::DupEdge { body_id, source, edge_id } =>
            duplicate_edge::prepare(session, EntityIdV2(body_id.0), &source, &edge_id)?,
        Feature::DupBorder { body_id, source, face_id, layer, object_ids } =>
            duplicate_border::prepare(session, &body_id.0, &source, face_id.as_ref(), &layer, &object_ids)?,
        Feature::ExtrudeCurve { body_id,profile,frame,distance,solid,both_sides,authored,source_plane } => {
            let source=curve(session,&profile)?;
            validate_request(frame,distance)?;
            if both_sides && solid != Some(false) &&
                (matches!(source, Curve3D::Ellipse { .. }) ||
                 matches!(source, Curve3D::NurbsCurve { curve } if curve.closed && curve.degree == 2))
            {
                // The captured workplane provides only the axis. The native
                // command reads the unchanged world profile within its lease.
                KernelCommandV2::ExtrudeCenteredCurve {
                    id: body_id, source: profile, direction: frame.normal, distance,
                }
            } else {
                let frame=if source_plane {extrude_source_plane(source,frame)} else {frame};
                extrude(body_id,source,frame,distance,solid,both_sides,authored)?
            }
        },
        Feature::OffsetCurve { body_id,profile,frame,side_point,distance } =>
            offset(EntityIdV2(body_id.0),curve(session,&profile)?,frame,side_point,distance)?,
        Feature::ProjectCurve { body_id,profile,target,direction,batch } =>
            project_pull(session, EntityIdV2(body_id.0), &profile, &target, Some(direction), batch)?,
        Feature::PullCurve { body_id,profile,target,batch } =>
            project_pull(session, EntityIdV2(body_id.0), &profile, &target, None, batch)?,
        Feature::PlanarSrfCurves { body_id, curves, frame, authored } =>
            planar_srf_curves(session, body_id, &curves, frame, authored)?,
        Feature::LoftCurves { body_id, sections, authored } =>
            loft_curves(session, body_id, &sections, authored)?,

        Feature::Revolve { body_id,profile,origin,axis,radians } => KernelCommandV2::Revolve {
            id:body_id,placement,profile:curve(session,&profile)?.clone(),
            local_axis_origin:origin,local_axis_direction:axis,radians,
        },
        Feature::Sweep1 { body_id,profile,rail } => KernelCommandV2::Sweep1 {
            id:body_id,placement,rail:curve(session,&rail)?.clone(),profile:curve(session,&profile)?.clone(),
        },
        Feature::Sweep2 { body_id,profile,rail_a,rail_b } => {
            if rail_a==rail_b { return Err("Pick two distinct ordered exact rails.".into()); }
            KernelCommandV2::Sweep2 { id:body_id,placement,
                rail1:curve(session,&rail_a)?.clone(),rail2:curve(session,&rail_b)?.clone(),
                section:curve(session,&profile)?.clone() }
        }
    })
}

fn ellipse(
    id: EntityIdV2, frame: Plane, radius_x: f64, radius_y: f64,
) -> Result<KernelCommandV2, String> {
    let frame = RigidPlacement::try_from(frame).map_err(|e| e.to_string())?.frame();
    if ![radius_x, radius_y].into_iter().all(|r| r.is_finite() && r > 0.) {
        return Err("Ellipse semiaxes must be positive and finite.".into());
    }
    // Affine image of the exact rational unit circle, with unchanged weights
    // and knots. The saved spline is the conic itself, not a sampled fit.
    let circle = NurbsCurve::circle_on_plane(Plane::xy(), 1.).map_err(|e| e.to_string())?;
    let controls: Vec<_> = circle.control_points.iter().map(|p| {
        let q = frame.point_at(p.pos.x * radius_x, p.pos.y * radius_y);
        [q.x, q.y, q.z, p.weight]
    }).collect();
    if !controls.iter().flatten().all(|v| v.is_finite())
        || controls[0] == controls[4] || controls[2] == controls[6]
    {
        return Err("Ellipse semiaxes cannot be represented at this location.".into());
    }
    Ok(KernelCommandV2::NurbsCurve {
        id, degree: circle.degree, knots: circle.knots, controls, closed: true,
    })
}

const TOL: f64 = 1e-9;

fn project_pull(
    session: &KernelSessionV2, id: EntityIdV2, profile: &EntityIdV2,
    target: &FaceTargetV2, direction: Option<Vec3>, batch: Option<ProjectionBatch>,
) -> Result<KernelCommandV2, String> {
    let body = session.body(&EntityIdV2::from(&target.body)).map_err(|e| e.to_string())?;
    let source = curve(session, profile)?;
    let piece_id = |i| EntityIdV2(format!("{}:{}", id.0, i + 1));
    if let Curve3D::Line { start, end } = source {
        if body.faces.iter().find(|f| f.id == target.face)
            .is_some_and(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        {
            if let Some(axis) = direction {
                return project_cylinder_line(id, body, &target.face, [*start, *end], axis, batch);
            }
            let [start,end] = body.pull_line_on_cylindrical_face(&target.face, [*start,*end], TOL)
                .map_err(|e| e.to_string())?;
            return if let Some(batch) = batch {
                projection_batch(batch, vec![AuthoredPrimitiveV2::Line { id: piece_id(0), start, end }])
            } else {
                Ok(KernelCommandV2::Line { id, start, end })
            };
        }
        if direction.is_none() {
            if let Some(projected) = body.pull_line_on_planar_circular_hole(&target.face, [*start,*end], TOL)
                .map_err(|e| e.to_string())?
            {
                let NurbsCurve { degree, knots, control_points, closed } = projected;
                let controls = projection_controls(control_points);
                return if let Some(batch) = batch {
                    projection_batch(batch, vec![AuthoredPrimitiveV2::NurbsCurve {
                        id: piece_id(0), degree, knots, controls, closed,
                    }])
                } else {
                    Ok(KernelCommandV2::NurbsCurve { id, degree, knots, controls, closed })
                };
            }
        }
        if let Some(batch) = batch {
            let spans = project_line_spans_to_planar_face(body, &target.face, [*start, *end], direction, TOL)
                .map_err(|e| e.to_string())?;
            let pieces = spans.into_iter().enumerate().map(|(i, [start, end])|
                AuthoredPrimitiveV2::Line { id: piece_id(i), start, end }).collect();
            return projection_batch(batch, pieces);
        }
        let [start, end] = project_line_to_planar_face(body, &target.face, [*start, *end], direction, TOL)
            .map_err(|e| e.to_string())?;
        return Ok(KernelCommandV2::Line { id, start, end });
    }
    let (mut pieces, full) = match project_conic_to_planar_face(body, &target.face, source, direction, TOL) {
        Ok(curve) => (vec![curve], true),
        Err(error) => {
            let Curve3D::NurbsCurve { curve } = source else { return Err(error.to_string()); };
            project_nurbs_to_planar_face(body, &target.face, curve, direction, TOL)
                .map_err(|e| e.to_string())?
        }
    };
    if let Some(batch) = batch {
        let authored = pieces.into_iter().enumerate().map(|(i, projected)| AuthoredPrimitiveV2::NurbsCurve {
            id: piece_id(i), degree: projected.degree, knots: projected.knots,
            controls: projection_controls(projected.control_points), closed: projected.closed,
        }).collect();
        return projection_batch(batch, authored);
    }
    if pieces.len() != 1 {
        return Err("The picked face gives multiple disconnected projected spans; use a batch.".into());
    }
    if direction.is_none() && !full {
        return Err("The normal projection does not stay inside the picked face trim.".into());
    }
    let projected = pieces.pop().unwrap();
    Ok(KernelCommandV2::NurbsCurve {
        id, degree: projected.degree, knots: projected.knots,
        controls: projection_controls(projected.control_points), closed: projected.closed,
    })
}

fn projection_controls(points: Vec<ControlPoint>) -> Vec<[f64; 4]> {
    points.into_iter().map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight]).collect()
}

fn project_cylinder_line(
    id: EntityIdV2, body: &BrepBodyV2, face: &FaceId, ends: [Vec3; 2],
    axis: Vec3, batch: Option<ProjectionBatch>,
) -> Result<KernelCommandV2, String> {
    use CylinderProjectionPiece::{Generator, Rational};
    let mut pieces = project_line_to_cylindrical_face(body, face, ends, axis, TOL)
        .map_err(|e| e.to_string())?.into_iter().flat_map(|branch| branch.pieces);
    let first = pieces.next().ok_or("The line does not project onto the picked cylinder trim.")?;
    if let Some(batch) = batch {
        let authored = std::iter::once(first).chain(pieces).enumerate().map(|(i, piece)| {
            let id = EntityIdV2(format!("{}:{}", id.0, i + 1));
            match piece {
                Generator { start, end } => AuthoredPrimitiveV2::Line { id, start, end },
                Rational(curve) => AuthoredPrimitiveV2::NurbsCurve {
                    id, degree: curve.degree, knots: curve.knots,
                    controls: projection_controls(curve.control_points), closed: curve.closed,
                },
            }
        }).collect();
        return projection_batch(batch, authored);
    }
    if pieces.next().is_some() {
        return Err("The picked cylinder gives multiple projected spans; use a batch.".into());
    }
    Ok(match first {
        Generator { start, end } => KernelCommandV2::Line { id, start, end },
        Rational(curve) => KernelCommandV2::NurbsCurve {
            id, degree: curve.degree, knots: curve.knots,
            controls: projection_controls(curve.control_points), closed: curve.closed,
        },
    })
}

fn projection_batch(
    batch: ProjectionBatch, pieces: Vec<AuthoredPrimitiveV2>,
) -> Result<KernelCommandV2, String> {
    if batch.object_ids.len() < pieces.len() {
        return Err(format!("Supply at least {} destination object IDs for the projected spans.", pieces.len()));
    }
    // The caller can reserve IDs before the kernel knows the number of
    // intersections. Unused IDs are not part of the preview or transaction.
    let objects = pieces.into_iter().zip(batch.object_ids).map(|(geometry, object_id)|
        AuthoredLayerObjectV2 { object_id, geometry }).collect();
    Ok(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 { layer: batch.layer, objects }),
    })
}

fn validate_request(frame: Plane, distance: f64) -> Result<(),String> {
    RigidPlacement::try_from(frame).map_err(|e|e.to_string())?;
    if !distance.is_finite()||distance.abs()<=TOL { return Err("Supply a finite nonzero model distance.".into()); }
    Ok(())
}
fn in_plane(point:Vec3, frame:Plane)->bool {
    (point-frame.origin).dot(frame.normal).abs()<=TOL
}
fn offset(
    id: EntityIdV2, source: &Curve3D, frame: Plane, side: Vec3, distance: Option<f64>,
) -> Result<KernelCommandV2, String> {
    RigidPlacement::try_from(frame).map_err(|e| e.to_string())?;
    if !in_plane(side, frame) {
        return Err("Pick the offset side on the work plane.".into());
    }
    if distance.is_some_and(|d| !d.is_finite() || d <= TOL) {
        return Err("Supply a finite positive offset distance.".into());
    }
    let amount = |signed: f64| -> Result<f64, String> {
        if !signed.is_finite() || signed.abs() <= TOL {
            return Err("Pick either side away from the exact curve.".into());
        }
        Ok(distance.map_or(signed, |d| signed.signum() * d))
    };
    let radius = |basis: Plane, r: f64| {
        let alignment = basis.normal.dot(frame.normal);
        let radial = side.distance(basis.origin);
        if !in_plane(basis.origin, frame) || (alignment.abs() - 1.).abs() > TOL
            || !radial.is_finite() || radial <= TOL
        {
            return Err("The conic or the picked side is not defined on this work plane.".to_string());
        }
        let next = r + amount(radial - r)?;
        if next <= TOL || !next.is_finite() {
            return Err("The conic's offset collapses.".into());
        }
        Ok(next)
    };
    match source {
        Curve3D::Line { start, end } => {
            if !in_plane(*start, frame) || !in_plane(*end, frame) || start.distance(*end) <= TOL {
                return Err("The line is degenerate or off the work plane.".into());
            }
            let normal = frame.normal.cross((*end - *start).normalize());
            let delta = normal * amount((side - *start).dot(normal))?;
            Ok(KernelCommandV2::Line { id, start: *start + delta, end: *end + delta })
        }
        Curve3D::Circle { frame: basis, radius: r } => Ok(KernelCommandV2::Circle {
            id, placement: RigidPlacement::try_from(*basis).map_err(|e| e.to_string())?,
            radius: radius(*basis, *r)?,
        }),
        Curve3D::Arc { frame: basis, radius: r, angles } => Ok(KernelCommandV2::Arc {
            id, placement: RigidPlacement::try_from(*basis).map_err(|e| e.to_string())?,
            radius: radius(*basis, *r)?, angles: *angles,
        }),
        _ => Err("No exact offset is certified for this curve type.".into()),
    }
}
/// The interactive workplane supplies extrusion direction, not profile elevation.
/// Never translate the source: choose a parallel chart anchored to its actual
/// native support; the existing cap validation still checks every control/span.
fn extrude_source_plane(source:&Curve3D, frame:Plane)->Plane {
    let anchor=match source {
        Curve3D::Circle{frame:basis,..} if basis.normal==frame.normal||basis.normal == -frame.normal =>
            return Plane{origin:basis.origin,..frame},
        Curve3D::NurbsCurve{curve} if curve.closed && curve.degree==1 =>
            curve.control_points.first().map(|p|p.pos),
        _=>None,
    };
    let Some(anchor)=anchor else{return frame;};
    let h=(anchor-frame.origin).dot(frame.normal);
    Plane{origin:frame.origin+frame.normal*h,..frame}
}
fn extrude(id:BodyId,source:&Curve3D,frame:Plane,distance:f64,solid:Option<bool>,both_sides:bool,authored:bool)->Result<KernelCommandV2,String>{
    validate_request(frame,distance)?;
    if both_sides && solid != Some(false) {
        if !matches!(source, Curve3D::Circle { .. }) &&
            !matches!(source, Curve3D::NurbsCurve { curve } if curve.closed && curve.degree == 1) {
            return Err("BothSides needs an exact circle or a closed exact linear profile.".into());
        }
    }
    let displacement=frame.normal*distance;
    if solid == Some(false) {
        // Keep the native closed boundary in world space; the workplane
        // only determines the displacement, not where its rim is located.
        let closed = match source {
            Curve3D::Circle { frame, radius } =>
                Some(NurbsCurve::circle_on_plane(*frame, *radius).map_err(|e| e.to_string())?),
            Curve3D::Ellipse { frame, radius_x, radius_y } =>
                Some(tomo_nurbs::nurbs_ellipse(*frame, *radius_x, *radius_y).map_err(|e| e.to_string())?),
            Curve3D::NurbsCurve { curve } if curve.closed => Some(curve.clone()),
            _ => None,
        };
        if let Some(curve) = closed {
            // A single translated wall keeps shared rulings across the full
            // span, with the unmodified source at its middle—not two shells.
            let half = frame.normal * distance.abs();
            let (origin, sweep) = if both_sides {
                (-half, half * 2.)
            } else {
                (Vec3::zero(), displacement)
            };
            return Ok(KernelCommandV2::Sweep1 {
                id,
                placement: RigidPlacement::try_from(Plane { origin, ..Plane::xy() })
                    .map_err(|e| e.to_string())?,
                rail: Curve3D::Line { start: Vec3::zero(), end: sweep },
                profile: Curve3D::NurbsCurve { curve },
            });
        }
        if both_sides {
            return Err("BothSides needs a closed exact profile for an uncapped extrusion.".into());
        }
    }
    let uv=|point:Vec3|{ let v=point-frame.origin; [v.dot(frame.x_axis),v.dot(frame.y_axis)] };
    let cap=match source {
        Curve3D::Circle{frame:basis,radius} if both_sides=>{
            // Read only the live analytic circle. The base kernel certifies one
            // full circular trim and splits it at its analytic antipode.
            // A picked workplane may reverse the circle normal, but must not
            // move/project the source onto a different plane.
            if !radius.is_finite() || *radius <= TOL {
                return Err("BothSides needs a finite circle radius above model tolerance.".into());
            }
            if (frame.normal != basis.normal && frame.normal != -basis.normal) ||
                (basis.origin-frame.origin).dot(frame.normal) != 0. {
                return Err("BothSides needs the native circle plane to coincide exactly with the work plane.".into());
            }
            Some(PlanarProfile{frame:*basis,outer:vec![ProfileSegment::Arc{
                center:[0.,0.],radius:*radius,start_angle:0.,sweep_angle:std::f64::consts::TAU,
            }],holes:vec![]})
        }
        Curve3D::Circle{frame:basis,radius}=>{
            Some(PlanarProfile{frame:*basis,outer:[0.,PI].map(|start_angle| ProfileSegment::Arc{
                center:[0.,0.],radius:*radius,start_angle,sweep_angle:PI,
            }).to_vec(),holes:vec![]})
        }
        Curve3D::NurbsCurve{curve} if curve.closed=>{
            if curve.degree!=1||curve.control_points.len()>257||
                curve.control_points.iter().any(|p|p.weight!=1.||!in_plane(p.pos,frame)){
                return Err("Only an exact closed planar line chain or circle can currently cap.".into());
            }
            // A degree-one spline traces control segment i only when
            // knot[i+1] < knot[i+2]. A legal full-multiplicity internal knot
            // is a break, not a license to fill the missing segment.
            if both_sides && !curve.knots.get(1..=curve.control_points.len())
                .is_some_and(|active| active.windows(2).all(|span| span[0] < span[1]))
            {
                return Err("BothSides requires every linear control span to be continuous and nonempty.".into());
            }
            let mut uv_points=curve.control_points.iter().map(|p|uv(p.pos)).collect::<Vec<_>>();
            // The bounded symmetric kernel works in a source chart. Never
            // project a slightly off-plane source into a different closed solid.
            if both_sides && uv_points.iter().zip(&curve.control_points)
                .any(|(uv,ctrl)| frame.point_at(uv[0],uv[1]) != ctrl.pos)
            {
                return Err("BothSides requires an exactly representable source on its work plane.".into());
            }
            if uv_points.first()!=uv_points.last(){return Err("The exact profile has an open seam.".into());}
            if uv_points.len()<4 {return Err("An exact closed line chain needs three sides.".into());}
            // The planar authoring API requires a CCW outer loop.
            let area:f64=uv_points.windows(2).map(|p|p[0][0]*p[1][1]-p[1][0]*p[0][1]).sum();
            if area<0. {uv_points.reverse();}
            Some(PlanarProfile{frame,outer:uv_points.windows(2).map(|p|ProfileSegment::Line{start:p[0],end:p[1]}).collect(),holes:vec![]})
        }
        _=>None,
    };
    if let Some(profile)=cap {
        let body = if both_sides {
            tomo_nurbs::brep::v2::extrude_options::extrude_direction(
                id.clone(), &profile, frame.normal, distance, true, TOL,
            )
        } else {
            create_extrude_profile(id.clone(), &profile, displacement, TOL)
        }.map_err(|e|e.to_string())?;
        if authored {
            return if both_sides {
                Ok(KernelCommandV2::ExtrudeProfileOptions { id, profile, direction:frame.normal, distance, both_sides:true })
            } else {
                Ok(KernelCommandV2::ExtrudeProfile { id, profile:authored_profile(profile)?, displacement })
            };
        }
        return Ok(KernelCommandV2::ImportBrep{archive:serde_json::to_string(&body).map_err(|e|e.to_string())?});
    }
    if solid==Some(true){return Err("A solid extrusion needs a closed exact profile.".into());}
    Ok(KernelCommandV2::Sweep1{
        id,placement:RigidPlacement::try_from(Plane::xy()).map_err(|e|e.to_string())?,
        rail:Curve3D::Line{start:frame.origin,end:frame.origin+displacement},profile:source.clone(),
    })
}

/// Exact planar sheet: one outer ring plus up to 32 inner rings, each a
/// closed coplanar circle or degree-one line chain. The first curve selects
/// the orthonormal basis; every other curve must lie on that same plane.
fn planar_srf_curves(
    session: &KernelSessionV2, id: BodyId, curve_ids: &[EntityIdV2], fallback_frame: Plane, authored:bool,
) -> Result<KernelCommandV2, String> {
    if curve_ids.is_empty() || curve_ids.len() > 33 {
        return Err("Exact PlanarSrf requires between one and 33 curves.".into());
    }
    let mut seen = BTreeSet::new();
    for cid in curve_ids {
        if !seen.insert(cid.0.as_str()) {
            return Err("Each exact PlanarSrf curve must be distinct.".into());
        }
    }
    let curves = curve_ids.iter().map(|cid| curve(session, cid)).collect::<Result<Vec<_>, _>>()?;
    let basis = match curves[0] {
        Curve3D::Circle { frame, .. } => {
            RigidPlacement::try_from(*frame).map_err(|e| e.to_string())?;
            *frame
        }
        Curve3D::NurbsCurve { curve } if curve.closed && curve.degree == 1 => {
            let points = curve.control_points.iter().map(|p| p.pos).collect::<Vec<_>>();
            let mut found = None;
            'search: for i in 0..points.len() {
                for j in (i + 1)..points.len() {
                    for k in (j + 1)..points.len() {
                        let a = points[j] - points[i];
                        let b = points[k] - points[i];
                        if a.cross(b).length() > TOL {
                            found = Some((points[i], a.normalize(), a.cross(b).normalize()));
                            break 'search;
                        }
                    }
                }
            }
            let Some((origin, x_axis, mut normal)) = found else {
                return Err("Exact PlanarSrf requires non-collinear closed planar curves.".into());
            };
            if RigidPlacement::try_from(fallback_frame).is_ok()
                && normal.dot(fallback_frame.normal) < 0.0
            {
                normal = -normal;
            }
            let y_axis = normal.cross(x_axis).normalize();
            Plane { origin, x_axis, y_axis, normal }
        }
        _ => {
            RigidPlacement::try_from(fallback_frame).map_err(|e| e.to_string())?;
            fallback_frame
        }
    };
    let uv = |p: Vec3| {
        let v = p - basis.origin;
        [v.dot(basis.x_axis), v.dot(basis.y_axis)]
    };
    let on_basis = |p: Vec3| (p - basis.origin).dot(basis.normal).abs() <= 1e-6;
    let mut rings: Vec<(f64, Vec<ProfileSegment>, Vec<ProfileSegment>)> =
        Vec::with_capacity(curves.len());
    for source in &curves {
        let ring = match source {
            Curve3D::Circle { frame: cf, radius } => {
                if cf.normal.dot(basis.normal).abs() <= 1.0 - 1e-6
                    || !on_basis(cf.origin)
                    || !radius.is_finite()
                    || *radius <= TOL
                {
                    return Err("Every PlanarSrf curve must be a non-degenerate coplanar closed loop.".into());
                }
                let center = uv(cf.origin);
                let (r, mut ccw, mut cw) = (*radius, Vec::new(), Vec::new());
                for (start_angle, sweep_angle) in [(0.0, PI), (PI, PI)] {
                    ccw.push(ProfileSegment::Arc { center, radius: r, start_angle, sweep_angle });
                }
                for (start_angle, sweep_angle) in [(0.0, -PI), (-PI, -PI)] {
                    cw.push(ProfileSegment::Arc { center, radius: r, start_angle, sweep_angle });
                }
                (PI * r * r, ccw, cw)
            }
            Curve3D::NurbsCurve { curve } if curve.closed => {
                if curve.degree != 1
                    || curve.control_points.len() > 257
                    || curve.control_points.iter().any(|p| p.weight != 1.0 || !on_basis(p.pos))
                {
                    return Err("Every PlanarSrf curve must be a non-degenerate coplanar closed loop.".into());
                }
                let mut uv_pts = curve.control_points.iter().map(|p| uv(p.pos)).collect::<Vec<_>>();
                if uv_pts.first() != uv_pts.last() || uv_pts.len() < 4 {
                    return Err("An exact closed PlanarSrf line chain needs a closed seam with three sides.".into());
                }
                let signed2: f64 = uv_pts
                    .windows(2)
                    .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
                    .sum();
                if !signed2.is_finite() || signed2.abs() <= 1e-12 {
                    return Err("An exact closed PlanarSrf line chain must enclose area.".into());
                }
                if signed2 < 0.0 {
                    uv_pts.reverse();
                }
                let mut cw_pts = uv_pts.clone();
                cw_pts.reverse();
                let ccw = uv_pts.windows(2).map(|w| ProfileSegment::Line { start: w[0], end: w[1] }).collect();
                let cw = cw_pts.windows(2).map(|w| ProfileSegment::Line { start: w[0], end: w[1] }).collect();
                (0.5 * signed2.abs(), ccw, cw)
            }
            _ => return Err("Exact PlanarSrf requires closed coplanar line chains or circles.".into()),
        };
        rings.push(ring);
    }
    let mut outer_idx = 0;
    for (i, ring) in rings.iter().enumerate() {
        if ring.0 > rings[outer_idx].0 {
            outer_idx = i;
        }
    }
    let outer = rings[outer_idx].1.clone();
    let holes = rings
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != outer_idx)
        .map(|(_, ring)| ring.2.clone())
        .collect::<Vec<_>>();
    if holes.len() > 32 || outer.len() + holes.iter().map(Vec::len).sum::<usize>() > 256 {
        return Err("The exact PlanarSrf profile is too complex.".into());
    }
    let profile = PlanarProfile { frame: basis, outer, holes };
    let body = create_planar_srf(id.clone(), &profile, TOL)
        .map_err(|e| e.to_string())?;
    if body.shells.len() != 1 || body.shells[0].kind != ShellKind::Open || body.faces.len() != 1 {
        return Err("The exact PlanarSrf did not produce a single open sheet.".into());
    }
    if authored { return Ok(KernelCommandV2::PlanarSrf { id, profile: authored_profile(profile)? }); }
    Ok(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&body).map_err(|e| e.to_string())?,
    })
}

fn authored_profile(profile:PlanarProfile)->Result<AuthoredProfileV2,String>{
    Ok(AuthoredProfileV2{frame:RigidPlacement::try_from(profile.frame).map_err(|e|e.to_string())?,outer:profile.outer,holes:profile.holes})
}

/// Exact open loft through two to eight open sections (lines or NURBS).
fn loft_curves(
    session: &KernelSessionV2, id: BodyId, section_ids: &[EntityIdV2], authored:bool,
) -> Result<KernelCommandV2, String> {
    if section_ids.len() < 2 || section_ids.len() > 8 {
        return Err("Exact Loft requires between two and eight sections.".into());
    }
    let mut seen = BTreeSet::new();
    for sid in section_ids {
        if !seen.insert(sid.0.as_str()) {
            return Err("Each exact Loft section must be distinct.".into());
        }
    }
    let mut sections = Vec::with_capacity(section_ids.len());
    for sid in section_ids {
        let section = match curve(session, sid)? {
            Curve3D::Line { start, end } => {
                if start.distance(*end) <= TOL {
                    return Err("An exact Loft section line is degenerate.".into());
                }
                NurbsCurve::new(
                    1,
                    vec![0.0, 0.0, 1.0, 1.0],
                    vec![ControlPoint::new(*start, 1.0), ControlPoint::new(*end, 1.0)],
                    false,
                )
                .map_err(|e| e.to_string())?
            }
            Curve3D::NurbsCurve { curve } if !curve.closed => curve.clone(),
            _ => return Err("Exact Loft currently supports 2–8 open lines or open NURBS curves.".into()),
        };
        sections.push(section);
    }
    let body = create_loft(id.clone(), &sections, 1e-8).map_err(|e| e.to_string())?;
    if body.shells.len() != 1 || body.shells[0].kind != ShellKind::Open {
        return Err("The exact Loft did not produce a single open shell.".into());
    }
    if authored {
        return Ok(KernelCommandV2::LoftSections { id, sections:sections.into_iter().map(|c|AuthoredLoftSectionV2{degree:c.degree,knots:c.knots,controls:c.control_points.into_iter().map(|p|[p.pos.x,p.pos.y,p.pos.z,p.weight]).collect()}).collect() });
    }
    Ok(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&body).map_err(|e| e.to_string())?,
    })
}

#[cfg(test)]
#[path = "surface_feature_v2_curve_test.rs"]
mod curve_tests;
