//! Read-only native/Web document exchange. Geometry, object attributes and visibility
//! are obtained from the pinned Rust document, never from a frontend view or mesh.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use tomo_cad::{
    exact_drafting_export::{
        export_exact_make2d_dxf, export_exact_make2d_svg, export_isolated_cylinder_dxf,
        export_isolated_cylinder_svg, CoincidentHiddenStrokes,
    },
    CadUnits,
};
use tomo_nurbs::{
    brep::v2::{
        command::KernelEntityV2,
        projection::{project_body_edges_exact, ProjectionFrame, ProjectionView},
        projection_hlr::classify_projected_edges,
        session::KernelSessionV2,
        Curve3D, PCurve2D, Surface3D,
    },
    io_3dm_v2::{write_native_3dm_document, Native3dmWriteVersion},
};

#[path = "session_v2_point_exchange.rs"]
mod point_exchange;

#[path = "session_v2_make2d.rs"]
mod make2d;
#[path = "session_v2_industrial_exchange.rs"]
mod industrial;
use industrial::{ExchangeUnit, ExchangeSchema, ImportFormat};

const MAX_FILE: usize = 32 * 1024 * 1024;
const TOL: f64 = 1e-9;

#[derive(Deserialize)]
#[serde(tag = "format", deny_unknown_fields, rename_all_fields = "camelCase")]
pub(super) enum ExportRequest {
    #[serde(rename = "make2d")]
    Make2d(make2d::DrawingRequest),
    #[serde(rename = "3dm")]
    Rhino { version: Option<u8>, ids:Option<Vec<String>>, unit:Option<ExchangeUnit> },
    #[serde(rename = "step")]
    Step { schema:Option<ExchangeSchema>, ids:Option<Vec<String>>, unit:Option<ExchangeUnit>, assembly:Option<industrial::StepAssemblyMode> },
    #[serde(rename = "ifc")]
    Ifc { ids:Option<Vec<String>>, unit:Option<ExchangeUnit>, bim_source:Option<String>, bim_sources:Option<Vec<String>> },
    #[serde(rename = "skp")]
    Skp { ids:Option<Vec<String>>, unit:Option<ExchangeUnit> },
    #[serde(rename = "prepare_import")]
    PrepareImport { source_format:ImportFormat, bytes_base64:String },
    #[serde(rename = "svg")]
    Svg {
        view: View,
        source_body: Option<String>,
    },
    #[serde(rename = "dxf")]
    Dxf {
        view: Option<View>,
        geometry: Option<GeometryMode>,
        ids: Option<Vec<String>>,
        source_body: Option<String>,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum GeometryMode { Model }

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum View {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

impl From<View> for ProjectionView {
    fn from(v: View) -> Self {
        match v {
            View::Top => Self::Top,
            View::Bottom => Self::Bottom,
            View::Front => Self::Front,
            View::Back => Self::Back,
            View::Left => Self::Left,
            View::Right => Self::Right,
        }
    }
}

pub(super) struct ExportError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

pub(super) fn export_exact(
    session: &KernelSessionV2,
    request: ExportRequest,
) -> Result<Value, ExportError> {
    if matches!(request, ExportRequest::Rhino { ids:None, unit:None, .. }) && session.document_graph().is_none()
        && (session.entities().next().is_none() || !session.entities().all(|(_,e)|matches!(e,KernelEntityV2::Point{..}))) {
        return Err(ExportError{code:"nativeDocumentGraphRequired",message:"Rhino export requires a native-compatible document graph with authored object attributes.".into()});
    }
    encode(session, request).map_err(|message| ExportError {
        code: "exportRejected",
        message,
    })
}

fn encode(session: &KernelSessionV2, request: ExportRequest) -> Result<Value, String> {
    let (format, bytes) = match request {
        ExportRequest::Make2d(request) => return make2d::render(session, request),
        ExportRequest::Rhino { version, ids:None, unit:None } => {
            if session.document_graph().is_some() {
                return industrial::exchange(session, ExportRequest::Rhino { version, ids:None, unit:None });
            }
            let version = match version.unwrap_or(8) {
                7 => Native3dmWriteVersion::V7,
                8 => Native3dmWriteVersion::V8,
                _ => {
                    return Err(
                        "Exact Rhino export supports native archive versions 7 and 8.".into(),
                    )
                }
            };
            (
                "3dm",
                point_exchange::loose_rhino(session,version)?,
            )
        }
        request @ (ExportRequest::Rhino { .. } | ExportRequest::Step { .. } | ExportRequest::Ifc { .. } | ExportRequest::Skp { .. } | ExportRequest::PrepareImport { .. }) => return industrial::exchange(session,request),
        ExportRequest::Svg { view, source_body } => {
            ("svg", drawing(session, view, source_body.as_deref(), true)?)
        }
        ExportRequest::Dxf { view:None, source_body:None, geometry:Some(GeometryMode::Model), ids } => ("dxf",point_exchange::model_points(session, ids)?),
        ExportRequest::Dxf { view:Some(view), source_body, geometry:None, ids:None } => (
            "dxf",
            drawing(session, view, source_body.as_deref(), false)?,
        ),
        ExportRequest::Dxf { .. } => return Err("DXF requires either a drafting view or a model-space point scope, not both.".into()),
    };
    if bytes.is_empty() || bytes.len() > MAX_FILE {
        return Err("Exact export exceeds the 32 MiB transport budget or has no content.".into());
    }
    Ok(
        json!({"op":"export_exact","format":format,"byteLength":bytes.len(),"bytesBase64":STANDARD.encode(bytes)}),
    )
}

fn drawing(
    session: &KernelSessionV2,
    view: View,
    source: Option<&str>,
    svg: bool,
) -> Result<Vec<u8>, String> {
    if session.document_graph().is_some() {
        return Err(
            "Exact drafting cannot flatten a native document's occurrences or definition members."
                .into(),
        );
    }
    if source.is_some_and(|s| {
        s.is_empty() || s.len() > 256 || s.trim() != s || s.chars().any(char::is_control)
    }) {
        return Err("Invalid exact drafting source body identifier.".into());
    }
    let frame = ProjectionFrame::new(view.into()).map_err(|e| e.to_string())?;
    let mut sources = Vec::new();
    let mut occluders = Vec::new();
    let (mut edge_count, mut face_count, mut rows, mut coefficients) =
        (0usize, 0usize, 0usize, 0usize);
    let mut curved_source = false;
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err(
                "Complete-scene exact drafting does not support standalone curve objects.".into(),
            );
        };
        if occluders.len() >= 32 {
            return Err("Exact drafting exceeds the 32-body budget.".into());
        }
        edge_count = edge_count.saturating_add(body.edges.len());
        face_count = face_count.saturating_add(body.faces.len());
        for n in [
            body.shells.len(),
            body.faces.len(),
            body.loops.len(),
            body.coedges.len(),
            body.edges.len(),
            body.vertices.len(),
        ] {
            rows = rows.saturating_add(n);
        }
        rows = body
            .shells
            .iter()
            .map(|s| s.faces.len())
            .chain(body.faces.iter().map(|f| f.inner_loops.len()))
            .chain(body.loops.iter().map(|l| l.coedges.len()))
            .fold(rows, usize::saturating_add);
        let curve_size = |curve: &Curve3D| {
            if let Curve3D::NurbsCurve { curve } = curve {
                curve.knots.len().saturating_add(curve.control_points.len())
            } else {
                0
            }
        };
        for n in body
            .edges
            .iter()
            .map(|edge| curve_size(&edge.curve))
            .chain(body.faces.iter().map(|f| {
                match &f.surface {
                    Surface3D::NurbsSurface { surface } => surface
                        .control_points
                        .len()
                        .saturating_add(surface.knots_u.len())
                        .saturating_add(surface.knots_v.len()),
                    Surface3D::ExtrudedSurface { profile, .. }
                    | Surface3D::RevolvedSurface { profile, .. } => curve_size(profile),
                    _ => 0,
                }
            }))
            .chain(body.coedges.iter().map(|c| {
                if let PCurve2D::NurbsCurve {
                    knots,
                    control_points,
                    ..
                } = &c.pcurve
                {
                    knots.len().saturating_add(control_points.len())
                } else {
                    0
                }
            }))
        {
            coefficients = coefficients.saturating_add(n);
        }
        if edge_count > 768 || face_count > 256 || rows > 8192 || coefficients > 65536 {
            return Err("Complete scene exceeds the exact drafting topology budget.".into());
        }
        if source.is_none_or(|id| id == body.id.0) {
            // Drawing only the topological seams of a curved body would omit its
            // analytic silhouette. Do not certify an edge-only surrogate.
            if !body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
                || !body
                    .coedges
                    .iter()
                    .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
                || !body
                    .edges
                    .iter()
                    .all(|e| matches!(e.curve, Curve3D::Line { .. }))
            {
                curved_source = true;
            }
            sources.push(body);
        }
        // Other bodies still participate in the kernel's proof, including
        // curved occluders only when its classifier explicitly admits them.
        occluders.push(body);
    }
    if sources.is_empty() {
        return Err("Exact drawing source body is missing or the document is empty.".into());
    }
    if curved_source {
        // The dedicated round-cylinder writer includes certified wall silhouettes
        // rather than mistakenly treating a periodic seam as an authored stroke.
        let [body] = occluders.as_slice() else {
            return Err(
                "Complete silhouettes of these mixed drawing sources are not supported.".into(),
            );
        };
        if !body
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        {
            return Err(
                "Complete silhouettes of this exact drawing source are not supported.".into(),
            );
        }
        let scene = std::slice::from_ref(*body);
        let ink = CoincidentHiddenStrokes::Keep;
        let file = if svg {
            export_isolated_cylinder_svg(scene, &frame, TOL, ink)
        } else {
            export_isolated_cylinder_dxf(scene, &frame, TOL, CadUnits::Meters, ink)
        }
        .map_err(|e| e.to_string())?;
        return Ok(file.text.into_bytes());
    }
    let mut edges = Vec::new();
    for body in sources {
        edges.extend(project_body_edges_exact(body, &frame, TOL).map_err(|e| e.to_string())?);
    }
    if edges.is_empty() {
        return Err("Exact drawing has no projectable edges.".into());
    }
    edges.sort_by(|a, b| (&a.body, &a.edge).cmp(&(&b.body, &b.edge)));
    let occluders: Vec<_> = occluders.into_iter().cloned().collect();
    let spans =
        classify_projected_edges(&edges, &occluders, &frame, TOL).map_err(|e| e.to_string())?;
    let text = if svg {
        export_exact_make2d_svg(&frame, &edges, &spans)
    } else {
        export_exact_make2d_dxf(&frame, &edges, &spans, CadUnits::Meters)
    }
    .map_err(|e| e.to_string())?;
    Ok(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{command::KernelCommandV2, BodyId, RigidPlacement};

    #[test]
    fn isolated_cylinder_keeps_real_side_silhouettes_and_both_visibility_layers() {
        let mut session = KernelSessionV2::new("cylinder-exchange").unwrap();
        session
            .execute(KernelCommandV2::Cylinder {
                id: BodyId("column".into()),
                placement: RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
                radius: 2.,
                height: 4.,
            })
            .unwrap();
        let checkpoint = session.export_checkpoint_json().unwrap();
        let bytes = drawing(&session, View::Front, None, false).unwrap();
        let dxf = tomo_cad::parse_dxf_str(std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(
            dxf.entities
                .iter()
                .filter(|e| e.layer() == "Make2D_Visible")
                .count(),
            4
        );
        assert_eq!(
            dxf.entities
                .iter()
                .filter(|e| e.layer() == "Make2D_Hidden")
                .count(),
            2
        );
        assert!(drawing(&session, View::Top, Some("different"), true).is_err());
        assert!(export_exact(&session, ExportRequest::Rhino { version: Some(8), ids: None, unit: None }).is_err());
        assert_eq!(checkpoint, session.export_checkpoint_json().unwrap());
    }
}
