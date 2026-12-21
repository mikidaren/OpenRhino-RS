//! Native section cut + clipped hatch output. No synthetic background.
use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    projection::{project_curve_exact, ProjectionView},
    section_v2::{
        background::SectionBackground,
        hatch::{hatch_with_spec, HatchSpec},
        SectionResult,
    },
    RigidPlacement,
};
const LAYERS: [(&str, f64); 4] = [
    ("SECTION_CUT", 0.0005),
    ("SECTION_HATCH", 0.00013),
    ("SECTION_VISIBLE", 0.00025),
    ("SECTION_HIDDEN", 0.00018),
];
fn pieces(
    section: &SectionResult,
    hatch: Option<HatchSpec>,
    background: Option<&SectionBackground>,
    format: DrawingFormat,
) -> R<(Vec<Piece>, Vec<usize>)> {
    let p = section.plane();
    let frm = ProjectionFrame::new(ProjectionView::Custom {
        origin: p.origin,
        right: p.x_axis,
        up: p.y_axis,
        toward_viewer: p.normal,
    })
    .map_err(|_| ExactDrawingError::InvalidProof("section chart"))?;
    require_unit_chart(&frm, format)?;
    let identity = RigidPlacement::try_from(Plane::xy())
        .map_err(|_| ExactDrawingError::InvalidProof("identity placement"))?;
    let mut pieces = vec![];
    for r in section.loops() {
        for seg in r.segments() {
            let c = project_curve_exact(seg.curve(), &identity, &frm)
                .map_err(|_| ExactDrawingError::Precision("section curve projection"))?;
            let on_plane = match &c {
                ProjectedCurve::Line { start, end } => start[2] == 0. && end[2] == 0.,
                ProjectedCurve::Conic {
                    center,
                    cosine,
                    sine,
                } => center[2] == 0. && cosine[2] == 0. && sine[2] == 0.,
                ProjectedCurve::Nurbs { controls, .. } => {
                    controls.iter().all(|c| c.position[2] == 0.)
                }
            };
            if !on_plane {
                return Err(ExactDrawingError::InvalidProof("nonplanar section master"));
            }
            let g = geom_curve(&c, seg.domain(), format)?
                .ok_or_else(|| ExactDrawingError::InvalidProof("rank-zero section master"))?;
            pieces.push(Piece {
                geometry: g,
                hidden: false,
            });
            if pieces.len() > MAX_PIECES {
                return Err(ExactDrawingError::ResourceLimit);
            }
        }
    }
    let n = pieces.len();
    if n == 0 {
        return Err(ExactDrawingError::InvalidProof("empty section drawing"));
    }
    if let Some(spec) = hatch {
        let strokes = hatch_with_spec(section, spec)
            .map_err(|_| unsupported(format, "hatch section clipping not certified"))?;
        for s in strokes {
            pieces.push(Piece {
                geometry: Geometry::Line(s.start, s.end),
                hidden: false,
            });
            if pieces.len() > MAX_PIECES {
                return Err(ExactDrawingError::ResourceLimit);
            }
        }
    }
    let mut groups = vec![0; n];
    groups.resize(pieces.len(), 1);
    if let Some(bg) = background {
        if !bg.matches_section(section) {
            return Err(ExactDrawingError::InvalidProof(
                "section background binding",
            ));
        }
        if !bg.edges().is_empty() {
            for p in prepared(bg.edges(), bg.spans(), format)? {
                groups.push(if p.hidden { 3 } else { 2 });
                pieces.push(p);
                if pieces.len() > MAX_PIECES {
                    return Err(ExactDrawingError::ResourceLimit);
                }
            }
        }
    }
    Ok((pieces, groups))
}
/// Native DXF LINE/CIRCLE/SPLINE section and mathematically clipped hatch.
pub fn export_exact_section_dxf(
    section: &SectionResult,
    hatch: Option<HatchSpec>,
    units: CadUnits,
    background: Option<&SectionBackground>,
) -> R<String> {
    let (pieces, groups) = pieces(section, hatch, background, DrawingFormat::Dxf)?;
    let f = drawing_unit_scale(units)?;
    let b = bounds(&pieces)?;
    let mut w = Dxf::new();
    w.section("HEADER")?;
    w.pair(9, "$ACADVER")?;
    w.pair(1, "AC1015")?;
    w.pair(9, "$HANDSEED")?;
    w.pair(5, "100000")?;
    w.pair(9, "$INSUNITS")?;
    w.pair(70, units.to_insunits())?;
    w.pair(9, "$EXTMIN")?;
    w.extremum(b.min, f, false)?;
    w.pair(9, "$EXTMAX")?;
    w.extremum(b.max, f, true)?;
    w.pair(0, "ENDSEC")?;
    let records = w.drawing_tables(f, true)?;
    w.standard_blocks(&records)?;
    w.section("ENTITIES")?;
    for (i, p) in pieces.iter().enumerate() {
        write_dxf_geometry(
            &mut w,
            &p.geometry,
            &records[0],
            f,
            true,
            LAYERS[groups[i]].0,
        )?;
    }
    w.pair(0, "ENDSEC")?;
    w.pair(0, "EOF")?;
    Ok(w.out)
}
/// SVG native polynomial/conic paths, metric section cut and hatch ink.
pub fn export_exact_section_svg(
    section: &SectionResult,
    hatch: Option<HatchSpec>,
    background: Option<&SectionBackground>,
) -> R<String> {
    let (pieces, groups) = pieces(section, hatch, background, DrawingFormat::Svg)?;
    let b = bounds(&pieces)?;
    let lo = b.min.map(|v| (v - 0.001).next_down());
    let hi = b.max.map(|v| (v + 0.001).next_up());
    let width = (hi[0] - lo[0]).next_up();
    let height = (hi[1] - lo[1]).next_up();
    if !bounded(width * 1000.) || !bounded(height * 1000.) || width <= 0. || height <= 0. {
        return Err(ExactDrawingError::Precision("section page extent"));
    }
    let mut out=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\" fill=\"none\" stroke=\"black\"><g transform=\"scale(1,-1)\">\n",Number(width*1000.),Number(height*1000.),Number(lo[0]),Number(-hi[1]),Number(width),Number(height));
    for (i, (name, weight)) in LAYERS.into_iter().enumerate() {
        if i == 3 {
            writeln!(
                out,
                "<g id=\"{name}\" stroke-width=\"{}\" stroke-dasharray=\"0.004 0.002\">",
                Number(weight)
            )
            .map_err(fmt_err)?;
        } else {
            writeln!(out, "<g id=\"{name}\" stroke-width=\"{}\">", Number(weight))
                .map_err(fmt_err)?;
        }
        for (p, _) in pieces.iter().zip(&groups).filter(|(_, g)| **g == i) {
            if let Geometry::Conic {
                center,
                a,
                b,
                start,
                end,
            } = &p.geometry
            {
                if end - start != 4
                    || cardinal_axis(*a).is_none()
                    || cardinal_axis(*b).is_none()
                    || a[0].abs().max(a[1].abs()) != b[0].abs().max(b[1].abs())
                {
                    return Err(unsupported(
                        DrawingFormat::Svg,
                        "section conic not exact full circle",
                    ));
                }
                writeln!(
                    out,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"/>",
                    Number(center[0]),
                    Number(center[1]),
                    Number(a[0].abs().max(a[1].abs()))
                )
                .map_err(fmt_err)?;
            } else {
                svg_piece(&mut out, &p.geometry, false)?;
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g></svg>\n");
    text_budget(&out)?;
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        primitives::create_box,
        section_v2::{background::section_background, section_body},
        BodyId,
    };
    #[test]
    fn refuses_stale_background_with_persistent_id() {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let a = create_box(BodyId("same".into()), pose, 4., 2., 4.).unwrap();
        let b = create_box(BodyId("same".into()), pose, 8., 2., 4.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 2.),
            ..Plane::xy()
        };
        let s = section_body(&a, p, 1e-9).unwrap();
        let bg = section_background(&[a], &s, 1e-9).unwrap();
        let other = section_body(&b, p, 1e-9).unwrap();
        assert!(export_exact_section_svg(&s, None, Some(&bg)).is_ok());
        assert!(export_exact_section_svg(&other, None, Some(&bg)).is_err());
        assert!(export_exact_section_dxf(&other, None, CadUnits::Meters, Some(&bg)).is_err());
    }
}
