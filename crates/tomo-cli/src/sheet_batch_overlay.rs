//! Composite *cut ink* in one world XY chart. The inputs are typed section
//! results at this level, not serialized per-body drawings or visible faces.
//! Every contour is kept, including holes and coincident lines on separate
//! parts; this is an overlay, not a fused footprint or background HLR.
use super::{CliResult, TOL};
use tomo_cad::{
    exact_drafting_export::{export_exact_make2d_dxf, export_exact_make2d_svg},
    CadUnits,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    projection::{
        project_curve_exact, ProjectedCurve, ProjectedEdge, ProjectionFrame, ProjectionView,
    },
    projection_hlr::classify_projected_edges,
    section_v2::SectionResult,
    EdgeId, VertexId,
};
pub(super) fn draw(level: f64, sections: &[SectionResult]) -> CliResult<(String, String)> {
    let w = Plane {
        origin: Vec3::new(0., 0., level),
        ..Plane::xy()
    };
    let chart = ProjectionFrame::new(ProjectionView::Custom {
        origin: w.origin,
        right: w.x_axis,
        up: w.y_axis,
        toward_viewer: w.normal,
    })
    .map_err(|e| e.to_string())?;
    let mut ink = Vec::new();
    // The qualified IDs here are in this paper drawing only, not claims
    // about the B-Rep's authored vertex/edge handles.
    let vertex = |p: [f64; 3]| {
        let bits = |x: f64| if x == 0. { 0 } else { x.to_bits() };
        VertexId(format!("cut-point:{:016x},{:016x}", bits(p[0]), bits(p[1])))
    };
    for section in sections {
        for (i, contour) in section.loops().iter().enumerate() {
            for (j, segment) in contour.segments().iter().enumerate() {
                let curve = project_curve_exact(segment.curve(), &section.placement(), &chart)
                    .map_err(|e| e.to_string())?;
                let ProjectedCurve::Line { start, end } = &curve else {
                    return Err("combined floor plan: non-linear cut is not certified, no tessellation fallback".into());
                };
                if start[2] != 0.
                    || end[2] != 0.
                    || start == end
                    || segment.domain().min != 0.
                    || segment.domain().max != 1.
                {
                    return Err("combined floor plan: cut is not a complete nondegenerate LINE on this world level".into());
                }
                ink.push(ProjectedEdge {
                    body: section.body().clone(),
                    edge: EdgeId(format!("cut-loop-{i}-segment-{j}")),
                    start: vertex(*start),
                    end: vertex(*end),
                    domain: segment.domain(),
                    curve,
                });
            }
        }
    }
    // This drawing contains only ink on the cut plane: there are no
    // background bodies, depth-separated strokes, or occluders to invent.
    let spans = classify_projected_edges(&ink, &[], &chart, TOL).map_err(|e| e.to_string())?;
    let svg = export_exact_make2d_svg(&chart, &ink, &spans).map_err(|e| e.to_string())?;
    let dxf = export_exact_make2d_dxf(&chart, &ink, &spans, CadUnits::Meters)
        .map_err(|e| e.to_string())?;
    Ok((svg, dxf))
}
