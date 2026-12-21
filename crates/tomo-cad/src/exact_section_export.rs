//! Native section cut + clipped hatch output. No synthetic background.
use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    projection::{project_curve_exact, ProjectionView},
    section_v2::{
        background::SectionBackground,
        hatch::{hatch_query, HatchQuery, HatchSpec},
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
    hatch: Option<HatchQuery>,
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
    let lengths = exact_chart_lengths(&frm, format)?;
    if lengths != [1., 1.] && background.is_some() {
        return Err(unsupported(
            format,
            "nonunit chart requires separately certified hatch/background metric",
        ));
    }
    let identity = RigidPlacement::try_from(Plane::xy())
        .map_err(|_| ExactDrawingError::InvalidProof("identity placement"))?;
    let mut pieces = vec![];
    let mut conic_written = false;
    if let Some(c) = section.affine_conic() {
        let vector_frame = ProjectionFrame::new(ProjectionView::Custom {
            origin: tomo_geom::Vec3::zero(),
            right: p.x_axis,
            up: p.y_axis,
            toward_viewer: p.normal,
        })
        .map_err(|_| ExactDrawingError::InvalidProof("section conic frame"))?;
        let center = frm
            .project_point(c.center)
            .map_err(|_| ExactDrawingError::Precision("section conic center"))?;
        let a = vector_frame
            .project_point(c.cosine)
            .map_err(|_| ExactDrawingError::Precision("section conic cosine"))?;
        let b = vector_frame
            .project_point(c.sine)
            .map_err(|_| ExactDrawingError::Precision("section conic sine"))?;
        if center[2] != 0. || a[2] != 0. || b[2] != 0. || !has_area(xy(a)?, xy(b)?) {
            return Err(ExactDrawingError::InvalidProof("section affine conic"));
        }
        let c2 = |q: [f64; 3]| -> [f64; 2] { [q[0] / lengths[0], q[1] / lengths[1]] };
        let (va, vb) = (c2(a), c2(b));
        let exact = |q: [f64; 3], v: [f64; 2]| (0..2).all(|i| exact_mul(v[i], lengths[i], q[i]));
        let cardinal =
            cardinal_axis(va).is_some() && cardinal_axis(vb).is_some() && has_area(va, vb);
        let rx = va[0].abs().max(vb[0].abs());
        let ry = va[1].abs().max(vb[1].abs());
        if format == DrawingFormat::Svg
            || (exact(a, va)
                && exact(b, vb)
                && cardinal
                && decimal_ratio(rx.min(ry), rx.max(ry)).is_some())
        {
            pieces.push(Piece {
                geometry: Geometry::Conic {
                    center: xy(center)?,
                    a: xy(a)?,
                    b: xy(b)?,
                    start: 0,
                    end: 4,
                },
                hidden: false,
            });
            conic_written = true;
        }
    }
    if !conic_written {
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
    }
    if lengths != [1., 1.] {
        normalise_exact_pieces(&mut pieces, lengths, format)?;
    }
    let n = pieces.len();
    if n == 0 {
        return Err(ExactDrawingError::InvalidProof("empty section drawing"));
    }
    if let Some(spec) = hatch {
        let strokes = hatch_query(section, spec)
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
// Exact finite decimal ratio of two positive binary64 radius coefficients.
// A non-dyadic ratio is not rounded into a binary64 authoring coefficient;
// the terminating decimal string itself is the exact IFC/DXF number.
fn decimal_ratio(minor: f64, major: f64) -> Option<String> {
    if !minor.is_finite() || !major.is_finite() || minor <= 0. || minor > major {
        return None;
    }
    let part = |x: f64| {
        let b = x.to_bits();
        let exp = ((b >> 52) & 2047) as i32;
        let mut n = u128::from(b & ((1u64 << 52) - 1));
        let e = if exp == 0 {
            -1074
        } else {
            n |= 1u128 << 52;
            exp - 1075
        };
        let k = n.trailing_zeros();
        (n >> k, e + k as i32)
    };
    let (mut num, a) = part(minor);
    let (mut den, b) = part(major);
    let e = a - b;
    if e >= 0 {
        num = num.checked_mul(1u128.checked_shl(e as u32)?)?;
    } else {
        den = den.checked_mul(1u128.checked_shl((-e) as u32)?)?
    }
    let mut x = num;
    let mut y = den;
    while y != 0 {
        let r = x % y;
        x = y;
        y = r;
    }
    num /= x;
    den /= x;
    let (mut t, mut fives) = (0u32, 0u32);
    while den % 2 == 0 {
        den /= 2;
        t += 1
    }
    while den % 5 == 0 {
        den /= 5;
        fives += 1
    }
    if den != 1 {
        return None;
    }
    let k = t.max(fives);
    let n = num
        .checked_mul(2u128.checked_pow(k - t)?)?
        .checked_mul(5u128.checked_pow(k - fives)?)?;
    Some(if k == 0 {
        n.to_string()
    } else {
        format!("{n}e-{k}")
    })
}
fn write_section_decimal_ellipse(
    w: &mut Dxf,
    g: &Geometry,
    owner: &str,
    f: f64,
    layer: &str,
) -> R<bool> {
    let Geometry::Conic {
        center,
        a,
        b,
        start,
        end,
    } = g
    else {
        return Ok(false);
    };
    if end - start != 4
        || cardinal_axis(*a).is_none()
        || cardinal_axis(*b).is_none()
        || !has_area(*a, *b)
    {
        return Ok(false);
    }
    let rx = a[0].abs().max(b[0].abs());
    let ry = a[1].abs().max(b[1].abs());
    if rx == ry {
        return Ok(false);
    }
    let Some(r) = decimal_ratio(rx.min(ry), rx.max(ry)) else {
        return Ok(false);
    };
    let (major, normal) = if rx > ry {
        ([rx, 0.], 1)
    } else {
        ([0., ry], 1)
    };
    w.entity("ELLIPSE", owner, layer)?;
    w.pair(100, "AcDbEllipse")?;
    w.point(10, *center, f)?;
    w.point(11, major, f)?;
    w.normal(normal)?;
    w.pair(40, r)?;
    w.real(41, 0.)?;
    w.real(42, std::f64::consts::TAU)?;
    Ok(true)
}
/// Native DXF LINE/CIRCLE/SPLINE section and mathematically clipped hatch.
pub fn export_exact_section_dxf(
    section: &SectionResult,
    hatch: Option<HatchSpec>,
    units: CadUnits,
    background: Option<&SectionBackground>,
) -> R<String> {
    export_exact_section_dxf_query(section, hatch.map(HatchQuery::Cardinal), units, background)
}
pub fn export_exact_section_dxf_query(
    section: &SectionResult,
    hatch: Option<HatchQuery>,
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
        if write_section_decimal_ellipse(&mut w, &p.geometry, &records[0], f, LAYERS[groups[i]].0)?
        {
            continue;
        }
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
    export_exact_section_svg_query(section, hatch.map(HatchQuery::Cardinal), background)
}
pub fn export_exact_section_svg_query(
    section: &SectionResult,
    hatch: Option<HatchQuery>,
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
                if !(1..=4).contains(&(end - start))
                    || cardinal_axis(*a).is_none()
                    || cardinal_axis(*b).is_none()
                {
                    return Err(unsupported(
                        DrawingFormat::Svg,
                        "section conic not a cardinal metric ellipse",
                    ));
                }
                let rx = a[0].abs().max(b[0].abs());
                let ry = a[1].abs().max(b[1].abs());
                if rx <= 0. || ry <= 0. {
                    return Err(unsupported(
                        DrawingFormat::Svg,
                        "rank-deficient section conic",
                    ));
                }
                if end - start < 4 {
                    let [x, y] = conic_offset(*a, *b, *start);
                    let [u, v] = conic_offset(*a, *b, *end);
                    let x = sum(center[0], x)?;
                    let y = sum(center[1], y)?;
                    let u = sum(center[0], u)?;
                    let v = sum(center[1], v)?;
                    let sweep = u8::from(a[0] * b[1] - a[1] * b[0] > 0.);
                    let large = u8::from(end - start > 2);
                    writeln!(
                        out,
                        "<path d=\"M {} {} A {} {} 0 {large} {sweep} {} {}\"/>",
                        Number(x),
                        Number(y),
                        Number(rx),
                        Number(ry),
                        Number(u),
                        Number(v)
                    )
                    .map_err(fmt_err)?;
                } else if rx == ry {
                    writeln!(
                        out,
                        "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"/>",
                        Number(center[0]),
                        Number(center[1]),
                        Number(rx)
                    )
                    .map_err(fmt_err)?;
                } else {
                    writeln!(
                        out,
                        "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"/>",
                        Number(center[0]),
                        Number(center[1]),
                        Number(rx),
                        Number(ry)
                    )
                    .map_err(fmt_err)?;
                }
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
