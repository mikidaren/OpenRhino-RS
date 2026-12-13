//! 2D drafting output: SVG and vector PDF 1.4 drawings built from
//! [`crate::drafting_r6::make_2d_projection`].
//!
//! Visible segments are drawn solid, hidden segments dashed
//! (`stroke-dasharray="4 3"` in SVG, `[4 3] 0 d` in PDF). The PDF is
//! a hand-assembled `%PDF-1.4` file (Catalog / Pages / Page /
//! Contents) with exact `xref` byte offsets and a `%%EOF` trailer.

use std::collections::HashMap;
use std::path::Path;

use crate::curve::{Curve, CurveKind};
use crate::Vec3;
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

    // World +Z goes up in elevations; SVG y increases downwards.
    // Reflect about the bounds midpoint, preserving the original viewBox.
    // Keep historical Top and pictorial drawing coordinates unchanged.
    let svg_y = |v: f64| match view {
        Make2DView::Front | Make2DView::Right => min_y + (result.bounds_max[1] - v),
        _ => v,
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
            fmt_num(svg_y(segment.start[1])),
            fmt_num(segment.end[0]),
            fmt_num(svg_y(segment.end[1]))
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
                fmt_num(svg_y(segment.start[1])),
                fmt_num(segment.end[0]),
                fmt_num(svg_y(segment.end[1]))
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

// ---------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------

fn xy(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

/// Scans every number in `text`, honouring SVG number syntax:
/// signs, decimals and exponents may abut the previous number
/// (`"M10-20"` scans as `10, -20`).
fn scan_numbers(text: &str) -> Vec<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut numbers = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts_number = c.is_ascii_digit()
            || c == '.'
            || ((c == '-' || c == '+')
                && i + 1 < chars.len()
                && (chars[i + 1].is_ascii_digit() || chars[i + 1] == '.'));
        if !starts_number {
            i += 1;
            continue;
        }
        let start = i;
        if c == '-' || c == '+' {
            i += 1;
        }
        let mut seen_dot = false;
        let mut seen_digit = false;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_ascii_digit() {
                seen_digit = true;
                i += 1;
            } else if ch == '.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
            let mut j = i + 1;
            if j < chars.len() && (chars[j] == '-' || chars[j] == '+') {
                j += 1;
            }
            if j < chars.len() && chars[j].is_ascii_digit() {
                i = j;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        if seen_digit {
            let token: String = chars[start..i].iter().collect();
            if let Ok(value) = token.parse::<f64>() {
                if value.is_finite() {
                    numbers.push(value);
                }
            }
        }
    }
    numbers
}

fn attr_f64(attrs: &HashMap<String, String>, name: &str, default: f64) -> f64 {
    attrs
        .get(name)
        .and_then(|value| scan_numbers(value).into_iter().next())
        .unwrap_or(default)
}

fn parse_attrs(text: &str) -> HashMap<String, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut attrs = HashMap::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let name_start = i;
        while i < chars.len()
            && !chars[i].is_whitespace()
            && chars[i] != '='
            && chars[i] != '/'
        {
            i += 1;
        }
        let name: String = chars[name_start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' {
            continue;
        }
        i += 1; // '='
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let value = if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
            let value_start = i;
            while i < chars.len() && chars[i] != quote {
                i += 1;
            }
            let value: String = chars[value_start..i].iter().collect();
            if i < chars.len() {
                i += 1; // closing quote
            }
            value
        } else {
            let value_start = i;
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '/' {
                i += 1;
            }
            chars[value_start..i].iter().collect()
        };
        if !name.is_empty() {
            attrs.insert(name, value);
        }
    }
    attrs
}

#[derive(Debug, Clone, Copy)]
enum PathToken {
    Command(char),
    Number(f64),
}

fn tokenize_path_d(d: &str) -> Vec<PathToken> {
    let chars: Vec<char> = d.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            tokens.push(PathToken::Command(c));
            i += 1;
            continue;
        }
        let starts_number = c.is_ascii_digit()
            || c == '.'
            || ((c == '-' || c == '+')
                && i + 1 < chars.len()
                && (chars[i + 1].is_ascii_digit() || chars[i + 1] == '.'));
        if !starts_number {
            i += 1;
            continue;
        }
        let start = i;
        if c == '-' || c == '+' {
            i += 1;
        }
        let mut seen_dot = false;
        let mut seen_digit = false;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_ascii_digit() {
                seen_digit = true;
                i += 1;
            } else if ch == '.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
            let mut j = i + 1;
            if j < chars.len() && (chars[j] == '-' || chars[j] == '+') {
                j += 1;
            }
            if j < chars.len() && chars[j].is_ascii_digit() {
                i = j;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        if seen_digit {
            let token: String = chars[start..i].iter().collect();
            if let Ok(value) = token.parse::<f64>() {
                if value.is_finite() {
                    tokens.push(PathToken::Number(value));
                }
            }
        }
    }
    tokens
}

fn push_path_curve(curves: &mut Vec<Curve>, points: &mut Vec<Vec3>, closed: bool) {
    if points.len() >= 2 {
        let taken = std::mem::take(points);
        curves.push(Curve::from_polyline(taken, closed));
    } else {
        points.clear();
    }
}

/// Parses an SVG path `d` attribute supporting `M/m`, `L/l`, `H/h`,
/// `V/v` and `Z/z` (including implicit repeated coordinate pairs and
/// relative commands) into one [`Curve`] per subpath.
fn parse_path_d(d: &str) -> Vec<Curve> {
    let tokens = tokenize_path_d(d);
    let mut curves: Vec<Curve> = Vec::new();
    let mut points: Vec<Vec3> = Vec::new();
    let mut closed = false;
    let mut current = (0.0f64, 0.0f64);
    let mut start_point = (0.0f64, 0.0f64);
    let mut has_current = false;
    let mut command = '\0';
    let mut index = 0usize;

    let take_number = |index: &mut usize| -> Option<f64> {
        match tokens.get(*index) {
            Some(PathToken::Number(value)) => {
                *index += 1;
                Some(*value)
            }
            _ => None,
        }
    };

    while index < tokens.len() {
        match tokens[index] {
            PathToken::Command(c) => {
                command = c;
                index += 1;
                if c == 'Z' || c == 'z' {
                    if has_current && points.len() >= 2 {
                        closed = true;
                    }
                    current = start_point;
                }
            }
            PathToken::Number(_) => match command {
                'M' | 'm' => {
                    push_path_curve(&mut curves, &mut points, closed);
                    closed = false;
                    let Some(x) = take_number(&mut index) else {
                        continue;
                    };
                    let Some(y) = take_number(&mut index) else {
                        continue;
                    };
                    let point = if command == 'm' && has_current {
                        (current.0 + x, current.1 + y)
                    } else {
                        (x, y)
                    };
                    points = vec![xy(point.0, point.1)];
                    current = point;
                    start_point = point;
                    has_current = true;
                    // Further implicit pairs are treated as lineto.
                    command = if command == 'm' { 'l' } else { 'L' };
                }
                'L' | 'l' => {
                    let Some(x) = take_number(&mut index) else {
                        continue;
                    };
                    let Some(y) = take_number(&mut index) else {
                        continue;
                    };
                    let point = if command == 'l' && has_current {
                        (current.0 + x, current.1 + y)
                    } else {
                        (x, y)
                    };
                    if !has_current {
                        start_point = point;
                    }
                    points.push(xy(point.0, point.1));
                    current = point;
                    has_current = true;
                }
                'H' | 'h' => {
                    let Some(x) = take_number(&mut index) else {
                        continue;
                    };
                    let point = (
                        if command == 'h' && has_current {
                            current.0 + x
                        } else {
                            x
                        },
                        current.1,
                    );
                    if !has_current {
                        start_point = point;
                    }
                    points.push(xy(point.0, point.1));
                    current = point;
                    has_current = true;
                }
                'V' | 'v' => {
                    let Some(y) = take_number(&mut index) else {
                        continue;
                    };
                    let point = (
                        current.0,
                        if command == 'v' && has_current {
                            current.1 + y
                        } else {
                            y
                        },
                    );
                    if !has_current {
                        start_point = point;
                    }
                    points.push(xy(point.0, point.1));
                    current = point;
                    has_current = true;
                }
                _ => {
                    index += 1;
                }
            },
        }
    }
    push_path_curve(&mut curves, &mut points, closed);
    curves
}

fn points_attribute(value: &str) -> Vec<Vec3> {
    let numbers = scan_numbers(value);
    numbers
        .chunks_exact(2)
        .map(|pair| xy(pair[0], pair[1]))
        .collect()
}

fn ellipse_curve(cx: f64, cy: f64, rx: f64, ry: f64, kind: CurveKind) -> Curve {
    let segments = 32usize;
    let points = (0..segments)
        .map(|i| {
            let angle = 2.0 * std::f64::consts::PI * i as f64 / segments as f64;
            xy(cx + rx * angle.cos(), cy + ry * angle.sin())
        })
        .collect();
    Curve {
        points,
        closed: true,
        kind,
    }
}

/// Imports an SVG file as 3D XY curves (z = 0). Supported elements:
/// `<line>`, `<polyline>`, `<polygon>`, `<rect>`, `<circle>`,
/// `<ellipse>` and `<path d="...">` with `M/m/L/l/H/h/V/v/Z/z`.
/// Coordinates are taken verbatim (no SVG Y-flip), so files written
/// by [`export_svg_2d`] / `export_make2d_svg` round-trip exactly:
/// every exported `<line>` becomes one `Line` curve.
pub fn import_svg(path: &Path) -> Result<Vec<Curve>, GeomError> {
    let text = std::fs::read_to_string(path)?;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut curves: Vec<Curve> = Vec::new();
    let mut pos = 0usize;

    while pos < chars.len() {
        if chars[pos].1 != '<' {
            pos += 1;
            continue;
        }
        let byte_index = chars[pos].0;
        // Comments: skip to the closing marker.
        if text[byte_index..].starts_with("<!--") {
            match text[byte_index + 4..].find("-->") {
                Some(rel) => {
                    let target = byte_index + 4 + rel + 3;
                    while pos < chars.len() && chars[pos].0 < target {
                        pos += 1;
                    }
                }
                None => break,
            }
            continue;
        }
        if pos + 1 >= chars.len() {
            break;
        }
        let next = chars[pos + 1].1;
        if next == '/' || next == '?' || next == '!' {
            // Closing tag, processing instruction or declaration.
            while pos < chars.len() && chars[pos].1 != '>' {
                pos += 1;
            }
            pos += 1;
            continue;
        }
        // Tag name.
        pos += 1;
        let name_start = pos;
        while pos < chars.len()
            && (chars[pos].1.is_ascii_alphanumeric() || chars[pos].1 == '-' || chars[pos].1 == ':')
        {
            pos += 1;
        }
        if name_start == pos {
            continue;
        }
        let raw_name: String = chars[name_start..pos]
            .iter()
            .map(|&(_, c)| c)
            .collect::<String>()
            .to_ascii_lowercase();
        let tag = raw_name
            .rsplit(':')
            .next()
            .unwrap_or(raw_name.as_str())
            .to_string();
        let attrs_start = if pos < chars.len() {
            chars[pos].0
        } else {
            text.len()
        };
        // Find '>' outside quotes.
        let mut quote: Option<char> = None;
        let mut attrs_end = text.len();
        while pos < chars.len() {
            let c = chars[pos].1;
            match quote {
                Some(q) => {
                    if c == q {
                        quote = None;
                    }
                }
                None => {
                    if c == '"' || c == '\'' {
                        quote = Some(c);
                    } else if c == '>' {
                        attrs_end = chars[pos].0;
                        break;
                    }
                }
            }
            pos += 1;
        }
        let attrs_text = if attrs_start <= attrs_end && attrs_end <= text.len() {
            &text[attrs_start..attrs_end]
        } else {
            ""
        };
        let attrs = parse_attrs(attrs_text);
        pos += 1; // consume '>'

        match tag.as_str() {
            "line" => {
                let a = xy(
                    attr_f64(&attrs, "x1", 0.0),
                    attr_f64(&attrs, "y1", 0.0),
                );
                let b = xy(
                    attr_f64(&attrs, "x2", 0.0),
                    attr_f64(&attrs, "y2", 0.0),
                );
                curves.push(Curve::line(a, b));
            }
            "polyline" => {
                if let Some(value) = attrs.get("points") {
                    let points = points_attribute(value);
                    if points.len() >= 2 {
                        curves.push(Curve {
                            points,
                            closed: false,
                            kind: CurveKind::Polyline,
                        });
                    }
                }
            }
            "polygon" => {
                if let Some(value) = attrs.get("points") {
                    let points = points_attribute(value);
                    if points.len() >= 3 {
                        curves.push(Curve::from_polyline(points, true));
                        if let Some(last) = curves.last_mut() {
                            last.kind = CurveKind::Polygon;
                        }
                    }
                }
            }
            "rect" => {
                let x = attr_f64(&attrs, "x", 0.0);
                let y = attr_f64(&attrs, "y", 0.0);
                let w = attr_f64(&attrs, "width", 0.0);
                let h = attr_f64(&attrs, "height", 0.0);
                if w > 0.0 && h > 0.0 {
                    curves.push(Curve {
                        points: vec![
                            xy(x, y),
                            xy(x + w, y),
                            xy(x + w, y + h),
                            xy(x, y + h),
                        ],
                        closed: true,
                        kind: CurveKind::Rectangle,
                    });
                }
            }
            "circle" => {
                let r = attr_f64(&attrs, "r", 0.0);
                if r > 0.0 {
                    curves.push(ellipse_curve(
                        attr_f64(&attrs, "cx", 0.0),
                        attr_f64(&attrs, "cy", 0.0),
                        r,
                        r,
                        CurveKind::Circle,
                    ));
                }
            }
            "ellipse" => {
                let rx = attr_f64(&attrs, "rx", 0.0);
                let ry = attr_f64(&attrs, "ry", 0.0);
                if rx > 0.0 && ry > 0.0 {
                    curves.push(ellipse_curve(
                        attr_f64(&attrs, "cx", 0.0),
                        attr_f64(&attrs, "cy", 0.0),
                        rx,
                        ry,
                        CurveKind::Circle,
                    ));
                }
            }
            "path" => {
                if let Some(d) = attrs.get("d") {
                    curves.extend(parse_path_d(d));
                }
            }
            _ => {}
        }
    }
    Ok(curves)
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
    fn elevation_svg_places_high_z_above_low_z_at_nonzero_elevation() {
        let line = Curve::line(Vec3::new(1., 2., 10.), Vec3::new(4., 5., 12.));
        for view in [Make2DView::Front, Make2DView::Right] {
            let svg = build_svg(&[], std::slice::from_ref(&line), view, false);
            assert!(svg.contains(&format!("<title>Make2D {} view</title>", view.as_str())));
            let first = svg.lines().find(|l| l.starts_with("<line ")).unwrap();
            let last = svg.lines().rfind(|l| l.starts_with("<line ")).unwrap();
            assert!(first.contains(r#"y1="12""#) && last.contains(r#"y2="10""#));
        }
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

    fn write_and_import(svg: &str, stem: &str) -> Vec<Curve> {
        let path = temp_path(stem, "svg");
        std::fs::write(&path, svg).unwrap();
        let curves = import_svg(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        curves
    }

    #[test]
    fn svg_import_all_element_kinds() {
        let svg = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg">
<line x1="0" y1="0" x2="10" y2="0"/>
<polyline points="0,0 5,5 10,0"/>
<polygon points="0,0 10,0 10,10 0,10"/>
<rect x="2" y="3" width="4" height="5"/>
<circle cx="20" cy="20" r="5"/>
<path d="M100 100 L110 100 L110 110 Z"/>
</svg>"##;
        let curves = write_and_import(svg, "svg_all");
        assert_eq!(curves.len(), 6, "curves: {curves:?}");
        assert_eq!(curves[0].kind, crate::CurveKind::Line);
        assert_eq!(curves[0].points.len(), 2);
        assert!((curves[0].points[1].x - 10.0).abs() < 1e-9);
        assert_eq!(curves[1].points.len(), 3);
        assert!(!curves[1].closed);
        assert!(curves[2].closed);
        assert_eq!(curves[2].points.len(), 4);
        assert_eq!(curves[3].kind, crate::CurveKind::Rectangle);
        assert!(curves[3].closed);
        let rect_bbox = curves[3].bounding_box();
        assert!((rect_bbox.min.x - 2.0).abs() < 1e-9);
        assert!((rect_bbox.max.y - 8.0).abs() < 1e-9);
        assert_eq!(curves[4].kind, crate::CurveKind::Circle);
        assert!(curves[4].closed);
        let c_bbox = curves[4].bounding_box();
        assert!((c_bbox.min.x - 15.0).abs() < 1e-6, "{:?}", c_bbox.min);
        assert!((c_bbox.max.x - 25.0).abs() < 1e-6, "{:?}", c_bbox.max);
        assert!(curves[5].closed);
        assert_eq!(curves[5].points.len(), 3);
        for curve in &curves {
            assert!(curve.points.iter().all(|p| p.z == 0.0));
        }
    }

    #[test]
    fn svg_import_path_relative_and_implicit_commands() {
        // Absolute H/V, relative m/l/h/v, implicit lineto after M,
        // abutting signs and decimals.
        let svg = r##"<svg><path d="M0 0 H10 V10 H0 Z"/>
<path d="m1 1 2 0 0 2 h-2 z"/>
<path d="M10-20L30.5 40"/>
<path d="M0 0 5 5 10 0"/></svg>"##;
        let curves = write_and_import(svg, "svg_path");
        assert_eq!(curves.len(), 4, "curves: {curves:?}");
        assert!(curves[0].closed);
        assert_eq!(curves[0].points.len(), 4);
        assert!((curves[0].length() - 40.0).abs() < 1e-9);
        assert!(curves[1].closed);
        assert!((curves[1].bounding_box().min.x - 1.0).abs() < 1e-9);
        assert!((curves[1].bounding_box().max.x - 3.0).abs() < 1e-9);
        assert!((curves[1].bounding_box().max.y - 3.0).abs() < 1e-9);
        assert_eq!(curves[2].points[0], Vec3::new(10.0, -20.0, 0.0));
        assert_eq!(curves[2].points[1], Vec3::new(30.5, 40.0, 0.0));
        // Implicit pairs after M become lineto points.
        assert_eq!(curves[3].points.len(), 3);
        assert!(!curves[3].closed);
    }

    #[test]
    fn svg_round_trips_own_export_svg_2d() {
        let path = temp_path("svg_roundtrip", "svg");
        export_svg_2d(&box_scene(), &[], Make2DView::Top, true, &path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let line_count = svg.matches("<line").count();
        assert!(line_count > 0);
        let curves = import_svg(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(curves.len(), line_count);
        assert!(curves.iter().all(|c| c.kind == crate::CurveKind::Line));
        let bbox = curves[0].bounding_box();
        assert!(bbox.is_valid());
    }

    #[test]
    fn svg_round_trips_make2d_svg_export() {
        use crate::drafting_r6::{export_make2d_svg, make_2d_projection};
        let result = make_2d_projection(&box_scene(), &[], Make2DView::Top, true);
        let svg = export_make2d_svg(&result, 100.0, 100.0);
        let expected = svg.matches("<line").count();
        assert!(expected > 0, "{svg}");
        let curves = write_and_import(&svg, "svg_make2d");
        assert_eq!(curves.len(), expected);
    }

    #[test]
    fn svg_import_empty_and_garbage_do_not_panic() {
        assert!(write_and_import("", "svg_empty").is_empty());
        assert!(write_and_import("not xml at all <<<", "svg_garbage").is_empty());
        let curves = write_and_import(
            "<svg><unknown foo=\"bar\"/><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/></svg>",
            "svg_unknown",
        );
        assert_eq!(curves.len(), 1);
        // Degenerate elements are skipped, not errors.
        let curves = write_and_import(
            "<svg><rect x=\"0\" y=\"0\" width=\"0\" height=\"5\"/><circle cx=\"0\" cy=\"0\" r=\"0\"/><path d=\"M0 0\"/></svg>",
            "svg_degenerate",
        );
        assert!(curves.is_empty());
    }
}
