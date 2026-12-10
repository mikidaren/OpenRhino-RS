//! 2D drafting output: SVG and vector PDF 1.4 drawings built from
//! [`crate::drafting_r6::make_2d_projection`].
//!
//! Visible segments are drawn solid, hidden segments dashed
//! (`stroke-dasharray="4 3"` in SVG, `[4 3] 0 d` in PDF). The PDF is
//! a hand-assembled `%PDF-1.4` file (Catalog / Pages / Page /
//! Contents) with exact `xref` byte offsets and a `%%EOF` trailer.

use std::path::Path;

use crate::curve::Curve;
use crate::drafting_r6::{make_2d_projection, Make2DView, ProjectedSegment2D};
use crate::mesh::TriMesh;
use crate::GeomError;

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let text = format!("{value:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn selected_segments<'a>(
    segments: &'a [ProjectedSegment2D],
    include_hidden: bool,
) -> Vec<&'a ProjectedSegment2D> {
    segments
        .iter()
        .filter(|s| include_hidden || !s.hidden)
        .collect()
}

fn build_svg(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
) -> String {
    let result = make_2d_projection(meshes, curves, view, include_hidden);
    let segments = selected_segments(&result.segments, include_hidden);
    let raw_w = result.bounds_max[0] - result.bounds_min[0];
    let raw_h = result.bounds_max[1] - result.bounds_min[1];
    let (min_x, min_y) = if segments.is_empty() {
        (0.0, 0.0)
    } else {
        (result.bounds_min[0], result.bounds_min[1])
    };
    let width = if raw_w.is_finite() && raw_w > 0.0 {
        raw_w
    } else {
        100.0
    };
    let height = if raw_h.is_finite() && raw_h > 0.0 {
        raw_h
    } else {
        100.0
    };
    let view_w = if raw_w.is_finite() && raw_w > 0.0 {
        raw_w
    } else {
        1.0
    };
    let view_h = if raw_h.is_finite() && raw_h > 0.0 {
        raw_h
    } else {
        1.0
    };

    let mut svg = String::new();
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.3}mm\" height=\"{:.3}mm\" viewBox=\"{} {} {} {}\">\n",
        width,
        height,
        fmt_num(min_x),
        fmt_num(min_y),
        fmt_num(view_w),
        fmt_num(view_h)
    ));
    svg.push_str(&format!(
        "<title>Make2D {} view</title>\n",
        view.as_str()
    ));
    svg.push_str("<g id=\"Make2D_Visible\">\n");
    for segment in segments.iter().filter(|s| !s.hidden) {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\"/>\n",
            fmt_num(segment.start[0]),
            fmt_num(segment.start[1]),
            fmt_num(segment.end[0]),
            fmt_num(segment.end[1])
        ));
    }
    svg.push_str("</g>\n");
    let has_hidden = segments.iter().any(|s| s.hidden);
    if has_hidden {
        svg.push_str("<g id=\"Make2D_Hidden\" stroke-dasharray=\"4 3\">\n");
        for segment in segments.iter().filter(|s| s.hidden) {
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-dasharray=\"4 3\"/>\n",
                fmt_num(segment.start[0]),
                fmt_num(segment.start[1]),
                fmt_num(segment.end[0]),
                fmt_num(segment.end[1])
            ));
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

/// Exports the Make2D projection of `meshes`/`curves` (`view`,
/// hidden lines only when `include_hidden`) as a standalone SVG
/// drawing to `path`.
pub fn export_svg_2d(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
    path: &Path,
) -> Result<(), GeomError> {
    let svg = build_svg(meshes, curves, view, include_hidden);
    std::fs::write(path, svg)?;
    Ok(())
}

/// Builds a complete `%PDF-1.4` vector drawing of the Make2D
/// projection: Catalog, Pages, Page (MediaBox sized to the drawing
/// plus a margin) and a Contents stream stroking each segment with
/// `m`/`l`/`S` paths; hidden segments use the `[4 3] 0 d` dash
/// pattern. The `xref` table records exact byte offsets.
pub fn to_pdf_2d_bytes(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
) -> Vec<u8> {
    let result = make_2d_projection(meshes, curves, view, include_hidden);
    let segments = selected_segments(&result.segments, include_hidden);
    let raw_w = result.bounds_max[0] - result.bounds_min[0];
    let raw_h = result.bounds_max[1] - result.bounds_min[1];
    let margin = 20.0;
    let page_w = if raw_w.is_finite() && raw_w > 0.0 {
        raw_w + 2.0 * margin
    } else {
        200.0
    };
    let page_h = if raw_h.is_finite() && raw_h > 0.0 {
        raw_h + 2.0 * margin
    } else {
        200.0
    };
    let min_x = if segments.is_empty() {
        0.0
    } else {
        result.bounds_min[0]
    };
    let min_y = if segments.is_empty() {
        0.0
    } else {
        result.bounds_min[1]
    };
    let to_page = |p: [f64; 2]| -> [f64; 2] {
        [p[0] - min_x + margin, p[1] - min_y + margin]
    };

    let mut content = String::from("[] 0 d\n0 G\n1 w\n");
    for segment in segments.iter().filter(|s| !s.hidden) {
        let a = to_page(segment.start);
        let b = to_page(segment.end);
        content.push_str(&format!(
            "{} {} m\n{} {} l\nS\n",
            fmt_num(a[0]),
            fmt_num(a[1]),
            fmt_num(b[0]),
            fmt_num(b[1])
        ));
    }
    if segments.iter().any(|s| s.hidden) {
        content.push_str("[4 3] 0 d\n");
        for segment in segments.iter().filter(|s| s.hidden) {
            let a = to_page(segment.start);
            let b = to_page(segment.end);
            content.push_str(&format!(
                "{} {} m\n{} {} l\nS\n",
                fmt_num(a[0]),
                fmt_num(a[1]),
                fmt_num(b[0]),
                fmt_num(b[1])
            ));
        }
        content.push_str("[] 0 d\n");
    }

    let objects: Vec<String> = vec![
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << >> >>\nendobj\n",
            fmt_num(page_w),
            fmt_num(page_h)
        ),
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content.len(),
            content
        ),
    ];

    let mut pdf: Vec<u8> = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::with_capacity(objects.len());
    for object in &objects {
        offsets.push(pdf.len());
        pdf.extend_from_slice(object.as_bytes());
    }
    let xref_offset = pdf.len();
    let mut xref = String::from("xref\n0 5\n");
    xref.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        xref.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.extend_from_slice(xref.as_bytes());
    let trailer = format!(
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}

/// Writes [`to_pdf_2d_bytes`] to `path`.
pub fn export_pdf_2d(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
    path: &Path,
) -> Result<(), GeomError> {
    std::fs::write(path, to_pdf_2d_bytes(meshes, curves, view, include_hidden))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Curve, Plane, Vec3};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str, ext: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_svgpdf_{}_{}_{}.{}",
            std::process::id(),
            stem,
            n,
            ext
        ))
    }

    fn box_scene() -> Vec<TriMesh> {
        vec![make_box(2.0, 3.0, 4.0, Vec3::zero())]
    }

    #[test]
    fn svg_export_top_view_visible_only() {
        let path = temp_path("svg_top", "svg");
        export_svg_2d(&box_scene(), &[], Make2DView::Top, false, &path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(svg.starts_with("<?xml"), "{svg}");
        assert!(svg.contains("<svg"), "{svg}");
        assert!(svg.contains("viewBox="), "{svg}");
        assert!(svg.contains("<line"), "{svg}");
        assert!(svg.contains("Make2D_Visible"), "{svg}");
        assert!(!svg.contains("stroke-dasharray"), "no hidden lines expected:\n{svg}");
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn svg_export_with_hidden_is_dashed() {
        let path = temp_path("svg_hidden", "svg");
        export_svg_2d(&box_scene(), &[], Make2DView::Top, true, &path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(svg.contains("Make2D_Hidden"), "{svg}");
        assert!(svg.contains("stroke-dasharray=\"4 3\""), "{svg}");
    }

    #[test]
    fn pdf_structure_xref_offsets_and_hidden_dash() {
        let bytes = to_pdf_2d_bytes(&box_scene(), &[], Make2DView::Front, true);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.starts_with("%PDF-1.4\n"), "{text}");
        for needle in [
            "/Type /Catalog",
            "/Pages 2 0 R",
            "/Type /Pages",
            "/Kids [3 0 R]",
            "/Type /Page",
            "/Parent 2 0 R",
            "/MediaBox [0 0 ",
            "/Contents 4 0 R",
            "<< /Length ",
            "stream\n",
            "endstream",
            "[4 3] 0 d",
            " m\n",
            " l\n",
            "S\n",
        ] {
            assert!(text.contains(needle), "missing {needle} in PDF");
        }
        assert!(text.trim_end().ends_with("%%EOF"), "no EOF marker");

        // startxref must point at the xref table, and every xref
        // entry offset must point at its "N 0 obj" header.
        let startxref: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(&text[startxref..startxref + 4], "xref", "startxref wrong");
        let xref_lines: Vec<&str> = text[startxref..].lines().collect();
        assert_eq!(xref_lines[0], "xref");
        assert_eq!(xref_lines[1], "0 5");
        for obj in 1..=4usize {
            // Lines: 0="xref", 1="0 5", 2=free entry (object 0),
            // so object N's entry is at line 2 + N.
            let entry = xref_lines[2 + obj];
            let offset: usize = entry[..10].trim().parse().unwrap();
            let header = format!("{obj} 0 obj");
            assert_eq!(
                &text[offset..offset + header.len()],
                header,
                "xref offset for object {obj} is wrong"
            );
            assert!(entry.ends_with("n "), "xref entry not in-use: {entry:?}");
        }
        assert!(xref_lines[2].ends_with("f "), "free entry malformed");
    }

    #[test]
    fn pdf_export_file_matches_bytes_and_hidden_toggle() {
        let curves = vec![Curve::line(Vec3::zero(), Vec3::new(3.0, 0.0, 0.0))];
        let bytes = to_pdf_2d_bytes(&[], &curves, Make2DView::Top, false);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.contains(" m\n"), "curve line missing:\n{text}");
        assert!(!text.contains("[4 3] 0 d"), "no dash expected:\n{text}");

        let path = temp_path("pdf_file", "pdf");
        export_pdf_2d(&box_scene(), &[], Make2DView::Top, true, &path).unwrap();
        let written = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(written, to_pdf_2d_bytes(&box_scene(), &[], Make2DView::Top, true));
        assert!(written.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn pdf_empty_scene_is_still_valid() {
        let bytes = to_pdf_2d_bytes(&[], &[], Make2DView::Top, false);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/MediaBox [0 0 200 200]"), "{text}");
        assert!(text.trim_end().ends_with("%%EOF"));
        // A lone curve in an unusual view must not panic either.
        let circle = vec![Curve::circle(Plane::xy(), 1.0, 16)];
        let four = to_pdf_2d_bytes(&[], &circle, Make2DView::FourView, true);
        assert!(String::from_utf8_lossy(&four).starts_with("%PDF-1.4"));
    }
}
