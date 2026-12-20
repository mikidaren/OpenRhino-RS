//! Native SVG/DXF export of a certified isolated circular cylinder.
//!
//! A whole scene enters the kernel certificate before export. This adapter
//! does not perform visibility inference or fabricate topological edges.

use super::{
    cardinal_axis, drawing_unit_scale, exact_minor, render_make2d_dxf, render_make2d_svg, xy,
    CadUnits, ExactDrawingError, Geometry, Piece, Point, R,
};
use tomo_nurbs::brep::v2::{
    projection::ProjectionFrame,
    projection_cylinder::{make_2d_isolated_cylinder, CylinderDrawing2D, CylinderStrokeGeometry2D},
    projection_hlr::Visibility,
    BrepBodyV2, BrepV2Error,
};

/// Controls paper ink only. The returned certificate always retains every
/// hidden stroke and its exact source, even when the ink is suppressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoincidentHiddenStrokes {
    /// Omit only hidden strokes that the kernel certified have an exactly
    /// coincident visible partner. No tolerance or coordinate deduplication.
    #[default]
    Suppress,
    /// Export every hidden stroke on the hidden group/layer, including
    /// certified coincident partners.
    Keep,
}

/// Vector document plus native source provenance. SVG/DXF stores visibility
/// in groups/layers; face and rim identities are available in the certificate,
/// not encoded as synthetic edge identifiers in either file.
#[derive(Debug)]
pub struct IsolatedCylinderDrawingExchange {
    pub text: String,
    pub drawing: CylinderDrawing2D,
}

#[derive(Debug, thiserror::Error)]
pub enum CylinderDrawingExchangeError {
    #[error(transparent)]
    Projection(#[from] BrepV2Error),
    #[error(transparent)]
    Encoding(#[from] ExactDrawingError),
}

fn checked_xy([x, y]: Point) -> R<Point> {
    xy([x, y, 0.])
}

fn paper_pieces(drawing: &CylinderDrawing2D, hidden_ink: CoincidentHiddenStrokes) -> R<Vec<Piece>> {
    let mut pieces = Vec::with_capacity(drawing.strokes().len());
    for stroke in drawing.strokes() {
        let hidden = stroke.visibility == Visibility::Hidden;
        if hidden
            && hidden_ink == CoincidentHiddenStrokes::Suppress
            && stroke.coincident_opposite.is_some()
        {
            continue;
        }
        let geometry = match &stroke.geometry {
            CylinderStrokeGeometry2D::Segment { start, end } => {
                let (a, b) = (checked_xy(*start)?, checked_xy(*end)?);
                if a == b {
                    return Err(ExactDrawingError::InvalidProof(
                        "certified cylinder stroke collapsed to a point",
                    ));
                }
                Geometry::Line(a, b)
            }
            CylinderStrokeGeometry2D::Circle {
                center,
                cosine,
                sine,
            } => {
                let (center, a, b) = (
                    checked_xy(*center)?,
                    checked_xy(*cosine)?,
                    checked_xy(*sine)?,
                );
                if cardinal_axis(a).is_none()
                    || !exact_minor(a, b).is_some_and(|(ratio, _)| ratio == 1.)
                {
                    return Err(ExactDrawingError::InvalidProof(
                        "certified cylinder rim is not an exact cardinal circle",
                    ));
                }
                // A full native conic. Keep the signed basis; the shared
                // renderers write a real circle, not a spline approximation.
                Geometry::Conic {
                    center,
                    a,
                    b,
                    start: 0,
                    end: 4,
                }
            }
        };
        pieces.push(Piece { hidden, geometry });
    }
    Ok(pieces)
}

/// Make SVG of the entire occluding scene, which must contain exactly one
/// certified capped cylinder seen from a cardinal side or axial direction.
/// This is not a mixed-scene or arbitrary-view Make2D entry point.
pub fn export_isolated_cylinder_svg(
    scene: &[BrepBodyV2],
    frame: &ProjectionFrame,
    tolerance: f64,
    hidden_ink: CoincidentHiddenStrokes,
) -> Result<IsolatedCylinderDrawingExchange, CylinderDrawingExchangeError> {
    let drawing = make_2d_isolated_cylinder(scene, frame, tolerance)?.to_strokes_2d()?;
    let pieces = paper_pieces(&drawing, hidden_ink)?;
    let text = render_make2d_svg(&pieces)?;
    Ok(IsolatedCylinderDrawingExchange { text, drawing })
}

/// Make ASCII DXF of the entire one-cylinder scene. Native LINE/CIRCLE
/// entities use existing visible/hidden layers and exact metre/mm units.
/// The kernel rejects unsupported views, placements and scene topology.
pub fn export_isolated_cylinder_dxf(
    scene: &[BrepBodyV2],
    frame: &ProjectionFrame,
    tolerance: f64,
    units: CadUnits,
    hidden_ink: CoincidentHiddenStrokes,
) -> Result<IsolatedCylinderDrawingExchange, CylinderDrawingExchangeError> {
    let drawing = make_2d_isolated_cylinder(scene, frame, tolerance)?.to_strokes_2d()?;
    let scale = drawing_unit_scale(units)?;
    let pieces = paper_pieces(&drawing, hidden_ink)?;
    let text = render_make2d_dxf(&pieces, units, scale)?;
    Ok(IsolatedCylinderDrawingExchange { text, drawing })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        exact_curves::{read_exact_dxf_document, ExactDxfUnitPolicy},
        model::CadEntity,
        parse_dxf_str,
    };
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        primitives::{create_box, create_cylinder},
        projection::ProjectionView,
        projection_cylinder::{CylinderDrawingSource, GeneratorBranch},
        BodyId, Curve3D, RigidPlacement, Surface3D,
    };

    const TOL: f64 = 1e-9;
    use CoincidentHiddenStrokes::{Keep, Suppress};

    fn cylinder(origin: Vec3) -> BrepBodyV2 {
        create_cylinder(
            BodyId("column".into()),
            RigidPlacement::try_from(Plane {
                origin,
                ..Plane::xy()
            })
            .unwrap(),
            2.,
            4.,
        )
        .unwrap()
    }

    fn frame(view: ProjectionView) -> ProjectionFrame {
        ProjectionFrame::new(view).unwrap()
    }

    fn endpoint_pair(entity: &CadEntity) -> ([f64; 3], [f64; 3]) {
        let CadEntity::Line { start, end, .. } = entity else {
            panic!("side view must contain native LINEs only");
        };
        if start[0] < end[0] || (start[0] == end[0] && start[1] <= end[1]) {
            (*start, *end)
        } else {
            (*end, *start)
        }
    }

    #[test]
    fn exact_drafting_cylinder_front_has_four_true_visible_lines_and_no_seam() {
        let scene = [cylinder(Vec3::zero())];
        let view = frame(ProjectionView::Front);
        let svg = export_isolated_cylinder_svg(&scene, &view, TOL, Suppress).unwrap();
        let dxf = export_isolated_cylinder_dxf(&scene, &view, TOL, CadUnits::Meters, Keep).unwrap();
        let dxf_clean =
            export_isolated_cylinder_dxf(&scene, &view, TOL, CadUnits::Meters, Suppress).unwrap();
        assert_eq!(svg.drawing, dxf.drawing);
        assert_eq!(svg.drawing, dxf_clean.drawing);
        assert_eq!(svg.text.matches("<line ").count(), 4);
        assert!(svg
            .text
            .contains(r#"<line x1="-2e0" y1="0" x2="-2e0" y2="4e0"/>"#));
        assert!(!svg.text.contains("<path"));
        assert!(!svg.text.contains("<polyline"));
        assert_eq!(
            export_isolated_cylinder_svg(&scene, &view, TOL, Suppress)
                .unwrap()
                .text,
            svg.text
        );

        let visible_lines = [
            ([-2., 0., 0.], [-2., 4., 0.]),
            ([2., 0., 0.], [2., 4., 0.]),
            ([-2., 0., 0.], [2., 0., 0.]),
            ([-2., 4., 0.], [2., 4., 0.]),
        ];
        let kept = parse_dxf_str(&dxf.text).unwrap();
        let clean = parse_dxf_str(&dxf_clean.text).unwrap();
        assert_eq!(kept.entities.len(), 6);
        assert_eq!(clean.entities.len(), 4);
        for expected in &visible_lines {
            assert_eq!(
                clean
                    .entities
                    .iter()
                    .filter(|line| {
                        line.layer() == "Make2D_Visible" && endpoint_pair(line) == *expected
                    })
                    .count(),
                1
            );
        }
        for expected in &visible_lines[2..] {
            assert_eq!(
                kept.entities
                    .iter()
                    .filter(|line| {
                        line.layer() == "Make2D_Hidden" && endpoint_pair(line) == *expected
                    })
                    .count(),
                1
            );
        }

        let wall = scene[0]
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .unwrap();
        assert_eq!(svg.drawing.wall(), &wall.id);
        let strokes = svg.drawing.strokes();
        assert_eq!(strokes.len(), 6);
        for branch in [
            GeneratorBranch::LowerTransverse,
            GeneratorBranch::UpperTransverse,
        ] {
            assert!(strokes.iter().any(|s| matches!(
                &s.source,
                CylinderDrawingSource::WallSilhouette { face, branch: b, source_v }
                    if face == &wall.id && *b == branch
                        && source_v.min == 0. && source_v.max == 4.
            )));
        }
        assert!(strokes.iter().all(|s| match &s.source {
            CylinderDrawingSource::Rim(id) => scene[0]
                .edges
                .iter()
                .any(|e| { &e.id == id && matches!(e.curve, Curve3D::Circle { .. }) }),
            _ => true,
        }));
        assert_eq!(
            strokes
                .iter()
                .filter(|s| s.visibility == Visibility::Hidden && s.coincident_opposite.is_some())
                .count(),
            2
        );
    }

    #[test]
    fn exact_drafting_cylinder_top_exports_real_circles_in_both_units_and_retains_back_rim() {
        let scene = [cylinder(Vec3::new(1.25, -0.75, 0.))];
        let view = frame(ProjectionView::Top);
        let svg = export_isolated_cylinder_svg(&scene, &view, TOL, Suppress).unwrap();
        assert_eq!(svg.text.matches("<circle ").count(), 1);
        assert!(svg.text.contains("matrix(2e0 0 0 2e0 1.25e0 -7.5e-1)"));
        assert_eq!(
            export_isolated_cylinder_svg(&scene, &view, TOL, Keep)
                .unwrap()
                .text
                .matches("<circle ")
                .count(),
            2
        );
        assert_eq!(svg.drawing.strokes().len(), 2);
        assert_ne!(
            svg.drawing.strokes()[0].source,
            svg.drawing.strokes()[1].source
        );
        assert_eq!(svg.drawing.strokes()[0].visibility, Visibility::Visible);
        assert_eq!(svg.drawing.strokes()[1].visibility, Visibility::Hidden);

        for (units, code, radius, center) in [
            (CadUnits::Meters, 6, 2., [1.25, -0.75, 0.]),
            (CadUnits::Millimeters, 4, 2000., [1250., -750., 0.]),
        ] {
            let output = export_isolated_cylinder_dxf(&scene, &view, TOL, units, Keep).unwrap();
            assert_eq!(output.drawing, svg.drawing);
            let legacy = parse_dxf_str(&output.text).unwrap();
            assert_eq!(legacy.units, units);
            assert_eq!(legacy.entities.len(), 2);
            for layer in ["Make2D_Visible", "Make2D_Hidden"] {
                assert!(legacy.entities.iter().any(|e| matches!(
                    e, CadEntity::Circle { layer: name, center: p, radius: r, .. }
                        if name == layer && *p == center && *r == radius
                )));
            }
            let exact =
                read_exact_dxf_document(&output.text, ExactDxfUnitPolicy::RequireInsunits).unwrap();
            assert_eq!(exact.source_insunits, Some(code));
            assert_eq!(exact.curves.len(), 2);
            assert!(exact.other_entity_counts.is_empty());
            assert!(exact.curves.iter().all(|e| e.kind == "CIRCLE"));
        }
    }

    #[test]
    fn exact_drafting_cylinder_rejects_empty_mixed_and_uncertified_scenes() {
        let body = cylinder(Vec3::zero());
        let block = create_box(BodyId("block".into()), body.placement.clone(), 1., 1., 1.).unwrap();
        let front = frame(ProjectionView::Front);
        for scene in [vec![], vec![block.clone()], vec![block, body.clone()]] {
            assert!(matches!(
                export_isolated_cylinder_svg(&scene, &front, TOL, Suppress),
                Err(CylinderDrawingExchangeError::Projection(_))
            ));
        }
        assert!(matches!(
            export_isolated_cylinder_dxf(
                std::slice::from_ref(&body),
                &frame(ProjectionView::Isometric),
                TOL,
                CadUnits::Meters,
                Suppress,
            ),
            Err(CylinderDrawingExchangeError::Projection(_))
        ));
        assert!(matches!(
            export_isolated_cylinder_dxf(&[body], &front, TOL, CadUnits::Feet, Suppress,),
            Err(CylinderDrawingExchangeError::Encoding(
                ExactDrawingError::Unsupported { .. }
            ))
        ));
    }
}
