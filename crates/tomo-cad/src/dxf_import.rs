//! Pure-Rust ASCII DXF importer (R12 through R2018+).
//!
//! Parses a DXF token stream into the shared [`CadDocument`] model and lowers
//! that document into the frontend scene payload used by TOMO3D. Binary DWG
//! input is detected up front and rejected with an actionable migration hint.

use std::collections::{BTreeMap, HashMap, HashSet};
pub use tomo_dxf_arc::tessellate_bulge_segment;
use tomo_dxf_arc::BULGE_SEGMENTS;

use crate::aci::aci_to_rgb;
use crate::dwg;
use crate::model::drawing_standard_fields;
use crate::model::{
    CadBounds, CadDocument, CadEntity, CadError, CadImportOptions, CadLayer, CadSceneCurve,
    CadSceneLayer, CadSceneMesh, CadScenePayload, CadSceneText, CadStats, CadUnits,
};

type Pair = (i32, String);

const MAX_INSERT_DEPTH: usize = 32;
// Count internal INSERT visits too: a tree of empty blocks can expand exponentially.
const MAX_INSERT_VISITS: usize = 1_000_000;

// ---------------------------------------------------------------------------
// Public helper: MTEXT formatting cleanup
// ---------------------------------------------------------------------------

/// Strip AutoCAD MTEXT inline formatting codes and `%%` degree/diameter escapes.
pub fn strip_mtext_formatting(raw: &str) -> String {
    crate::model::dxf_display_text(raw, true)
}

// ---------------------------------------------------------------------------
// Tokenization & field helpers
// ---------------------------------------------------------------------------

fn tokenize(input: &str) -> Result<Vec<Pair>, CadError> {
    let mut lines = input
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .peekable();
    let mut out = Vec::new();
    while let Some((line, raw)) = lines.next() {
        // Ignore a trailing whitespace-only separator after EOF, not missing values.
        if raw.trim().is_empty() && lines.peek().is_none() {
            break;
        }
        let code = raw.trim().parse::<i32>().map_err(|_| {
            CadError::InvalidDxf(format!("invalid DXF group code at line {}", line + 1))
        })?;
        let (_, text) = lines.next().ok_or_else(|| {
            CadError::InvalidDxf(format!("missing DXF group value at line {}", line + 2))
        })?;
        let text = if matches!(code, 1 | 3) {
            text
        } else {
            text.trim()
        };
        if matches!(code,10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059)
            && !text.parse::<f64>().is_ok_and(f64::is_finite)
        {
            return Err(CadError::InvalidDxf(format!(
                "invalid real in DXF group {code} at line {}",
                line + 2
            )));
        }
        if matches!(code,60..=79|90..=99|160..=179|270..=299|370..=389|400..=409|420..=429|440..=459|1060..=1071)
            && text.parse::<i64>().is_err()
        {
            return Err(CadError::InvalidDxf(format!(
                "invalid integer in DXF group {code} at line {}",
                line + 2
            )));
        }
        out.push((code, text.to_string()));
    }
    Ok(out)
}

fn val<'a>(fields: &'a [Pair], code: i32) -> Option<&'a str> {
    fields
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, v)| v.as_str())
}

fn fval(fields: &[Pair], code: i32, default: f64) -> f64 {
    val(fields, code)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(default)
}

fn ival(fields: &[Pair], code: i32, default: i32) -> i32 {
    val(fields, code)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(default)
}

// A malformed placement must never silently become an identity transform.
fn placement_field(fields: &[Pair], code: i32, default: f64) -> Result<f64, CadError> {
    let mut values = fields.iter().filter(|(k, _)| *k == code);
    let Some((_, value)) = values.next() else {
        return Ok(default);
    };
    let parsed = value.parse::<f64>().ok().filter(|n| n.is_finite());
    if values.next().is_some() || parsed.is_none() {
        return Err(CadError::InvalidDxf(format!(
            "invalid or duplicate block placement group {code}"
        )));
    }
    Ok(parsed.unwrap_or(default))
}

fn validate_insert_fields(fields: &[Pair]) -> Result<(), CadError> {
    let name = val(fields, 2).unwrap_or("");
    if name.is_empty() {
        return Err(CadError::InvalidDxf("INSERT without block name".into()));
    }
    for code in [10, 20, 30, 50] {
        placement_field(fields, code, 0.)?;
    }
    for code in [41, 42, 43] {
        if placement_field(fields, code, 1.)? == 0. {
            return Err(CadError::InvalidDxf(format!(
                "zero INSERT scale for {name} (group {code})"
            )));
        }
    }
    crate::exact_dxf_profile::insert_grid(fields).map_err(|e|CadError::InvalidDxf(e.to_string()))?;
    for (code, allowed) in [

        (66, 0.),
        (210, 0.),
        (220, 0.),
        (230, 1.),
    ] {
        if placement_field(fields, code, allowed)? != allowed {
            return Err(CadError::InvalidDxf(format!(
                "unsupported INSERT attributes or extrusion for {name} (group {code})"
            )));
        }
    }
    Ok(())
}

fn validate_primitive_fields(kind: &str, fields: &[Pair]) -> Result<(), CadError> {
    let required: &[i32] = match kind {
        "LINE" => &[10, 20, 11, 21],
        "POINT" => &[10, 20],
        "ARC" => &[10, 20, 40, 50, 51],
        "CIRCLE" => &[10, 20, 40],
        "ELLIPSE" => &[10, 20, 11, 21, 40],
        _ => &[],
    };
    for code in required {
        let mut iter = fields.iter().filter(|(k, _)| k == code);
        if iter.next().is_none() || iter.next().is_some() {
            return Err(CadError::InvalidDxf(format!(
                "{kind} missing or duplicate group {code}"
            )));
        }
    }
    if matches!(kind, "ARC" | "CIRCLE" | "ELLIPSE") && fval(fields, 40, 0.) <= 0. {
        return Err(CadError::InvalidDxf(format!(
            "{kind} non-positive radius/ratio"
        )));
    }
    if kind == "ELLIPSE"
        && (fval(fields, 40, 1.) > 1. || [11, 21, 31].iter().all(|c| fval(fields, *c, 0.) == 0.))
    {
        return Err(CadError::InvalidDxf(
            "invalid ELLIPSE major axis or axis ratio".into(),
        ));
    }
    Ok(())
}

fn record_fields(tokens: &[Pair], marker: usize) -> (usize, &[Pair]) {
    let begin = marker + 1;
    let end = tokens[begin..]
        .iter()
        .position(|(k, _)| *k == 0)
        .map_or(tokens.len(), |n| begin + n);
    (end, &tokens[begin..end])
}

fn aci_of(fields: &[Pair]) -> Option<i32> {
    val(fields, 62).and_then(|s| s.parse::<i32>().ok())
}

fn layer_of(fields: &[Pair]) -> String {
    crate::model::dxf_unicode_name(val(fields, 8).unwrap_or("0"))
}

fn section_tokens<'a>(tokens: &'a [Pair], name: &str) -> Option<&'a [Pair]> {
    let n = tokens.len();
    let mut i = 0;
    while i < n {
        if tokens[i].0 == 0
            && tokens[i].1 == "SECTION"
            && i + 1 < n
            && tokens[i + 1].0 == 2
            && tokens[i + 1].1 == name
        {
            let start = i + 2;
            let mut j = start;
            while j < n && !(tokens[j].0 == 0 && tokens[j].1 == "ENDSEC") {
                j += 1;
            }
            return Some(&tokens[start..j]);
        }
        i += 1;
    }
    None
}

/// Collect repeated `cx`/`cy`/`cz` groups into 3D points.
fn collect_xyz(fields: &[Pair], cx: i32, cy: i32, cz: i32) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let mut cur: Option<[f64; 3]> = None;
    for (c, v) in fields {
        let num = v.parse::<f64>().ok();
        match *c {
            code if code == cx => {
                if let Some(p) = cur.take() {
                    out.push(p);
                }
                cur = Some([num.unwrap_or(0.0), 0.0, 0.0]);
            }
            code if code == cy => {
                if let Some(p) = cur.as_mut() {
                    p[1] = num.unwrap_or(0.0);
                }
            }
            code if code == cz => {
                if let Some(p) = cur.as_mut() {
                    p[2] = num.unwrap_or(0.0);
                }
            }
            _ => {}
        }
    }
    if let Some(p) = cur.take() {
        out.push(p);
    }
    out
}

// ---------------------------------------------------------------------------
// Entity construction
// ---------------------------------------------------------------------------

/// Tessellate a list of 2D/3D vertices with per-vertex bulges into points.
fn tessellate_vertices(verts: &[[f64; 3]], bulges: &[f64], closed: bool) -> Vec<[f64; 3]> {
    if verts.is_empty() {
        return Vec::new();
    }
    let mut pts = vec![verts[0]];
    let n = verts.len();
    for i in 0..n - 1 {
        let b = bulges.get(i).copied().unwrap_or(0.0);
        if b.abs() < 1e-9 {
            pts.push(verts[i + 1]);
            continue;
        }
        let mut seg = tessellate_bulge_segment(
            [verts[i][0], verts[i][1]],
            [verts[i + 1][0], verts[i + 1][1]],
            b,
            verts[i][2],
            BULGE_SEGMENTS,
        );
        pts.append(&mut seg);
    }
    if closed && n > 1 {
        let b = bulges.get(n - 1).copied().unwrap_or(0.0);
        if b.abs() >= 1e-9 {
            let mut seg = tessellate_bulge_segment(
                [verts[n - 1][0], verts[n - 1][1]],
                [verts[0][0], verts[0][1]],
                b,
                verts[n - 1][2],
                BULGE_SEGMENTS,
            );
            pts.append(&mut seg);
            if pts.first() == pts.last() {
                pts.pop();
            }
        }
    }
    pts
}

fn build_lwpolyline(fields: &[Pair]) -> Result<CadEntity, CadError> {
    struct V {
        x: f64,
        y: f64,
        b: f64,
    }
    let mut verts: Vec<V> = Vec::new();
    let mut cur: Option<V> = None;
    for (c, v) in fields {
        let num = v.parse::<f64>().ok();
        match *c {
            10 => {
                if let Some(prev) = cur.take() {
                    verts.push(prev);
                }
                cur = Some(V {
                    x: num.unwrap_or(0.0),
                    y: 0.0,
                    b: 0.0,
                });
            }
            20 => {
                if let Some(p) = cur.as_mut() {
                    p.y = num.unwrap_or(0.0);
                }
            }
            42 => {
                if let Some(p) = cur.as_mut() {
                    p.b = num.unwrap_or(0.0);
                }
            }
            _ => {}
        }
    }
    if let Some(p) = cur.take() {
        verts.push(p);
    }

    let z = fval(fields, 38, 0.0);
    let closed = ival(fields, 70, 0) & 1 != 0;
    let pos: Vec<[f64; 3]> = verts.iter().map(|v| [v.x, v.y, z]).collect();
    let bulges: Vec<f64> = verts.iter().map(|v| v.b).collect();

    let plane = tomo_dxf_arc::ocs::LwPlane::parse(fields)
        .map_err(|msg| CadError::InvalidDxf(msg.into()))?;
    let mut points = tessellate_vertices(&pos, &bulges, closed);
    if let Some(plane) = plane {
        for point in &mut points {
            *point = plane.world(*point);
        }
    }
    Ok(CadEntity::Polyline {
        layer: layer_of(fields),
        aci: aci_of(fields),
        points,
        closed,
    })
}

fn build_simple_entity(kind: &str, fields: &[Pair]) -> Option<CadEntity> {
    let layer = layer_of(fields);
    let aci = aci_of(fields);

    let entity = match kind {
        "LINE" => CadEntity::Line {
            layer,
            aci,
            start: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            end: [
                fval(fields, 11, 0.0),
                fval(fields, 21, 0.0),
                fval(fields, 31, 0.0),
            ],
        },
        "CIRCLE" => CadEntity::Circle {
            layer,
            aci,
            center: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            radius: fval(fields, 40, 0.0),
        },
        "ARC" => CadEntity::Arc {
            layer,
            aci,
            center: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            radius: fval(fields, 40, 0.0),
            start_deg: fval(fields, 50, 0.0),
            end_deg: fval(fields, 51, 360.0),
        },
        "ELLIPSE" => CadEntity::Ellipse {
            layer,
            aci,
            center: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            major_axis: [
                fval(fields, 11, 0.0),
                fval(fields, 21, 0.0),
                fval(fields, 31, 0.0),
            ],
            minor_ratio: fval(fields, 40, 1.0),
            start_param: fval(fields, 41, 0.0),
            end_param: fval(fields, 42, std::f64::consts::TAU),
        },
        "SPLINE" => CadEntity::Spline {
            layer,
            aci,
            control_points: collect_xyz(fields, 10, 20, 30),
            fit_points: collect_xyz(fields, 11, 21, 31),
            closed: ival(fields, 70, 0) & 1 != 0,
            degree: ival(fields, 71, 3).max(1) as u32,
        },
        "POINT" => CadEntity::Point {
            layer,
            aci,
            position: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
        },
        "TEXT" => CadEntity::Text {
            layer,
            aci,
            position: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            text: crate::model::dxf_display_text(val(fields, 1).unwrap_or(""), false),
            height: fval(fields, 40, 1.0),
            rotation_deg: fval(fields, 50, 0.0),
        },
        "MTEXT" => {
            let mut parts: Vec<&str> = Vec::new();
            for (c, v) in fields {
                if *c == 3 {
                    parts.push(v.as_str());
                }
            }
            if let Some(t) = val(fields, 1) {
                parts.push(t);
            }
            let joined = parts.join("");
            CadEntity::Text {
                layer,
                aci,
                position: [
                    fval(fields, 10, 0.0),
                    fval(fields, 20, 0.0),
                    fval(fields, 30, 0.0),
                ],
                text: strip_mtext_formatting(&joined),
                height: fval(fields, 40, 1.0),
                // The shared source interpretation returns the true WCS
                // baseline; this planar display payload stores its XY angle.
                // Unknown or vertical directions retain the preview fallback,
                // not a fabricated source-evidence direction.
                rotation_deg: crate::exact_dxf_profile::label_locator::mtext_direction(fields)
                    .1
                    .filter(|v| v.x != 0. || v.y != 0.)
                    .map_or(0., |v| v.y.atan2(v.x).to_degrees()),
            }
        }
        "3DFACE" => {
            let a = [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ];
            let b = [
                fval(fields, 11, 0.0),
                fval(fields, 21, 0.0),
                fval(fields, 31, 0.0),
            ];
            let c = [
                fval(fields, 12, 0.0),
                fval(fields, 22, 0.0),
                fval(fields, 32, 0.0),
            ];
            let d = [
                fval(fields, 13, 0.0),
                fval(fields, 23, 0.0),
                fval(fields, 33, 0.0),
            ];
            CadEntity::Face3D {
                layer,
                aci,
                vertices: [a, b, c, d],
                is_triangle: c == d,
            }
        }
        "SOLID" => {
            let z = fval(fields, 30, fval(fields, 38, 0.0));
            let a = [fval(fields, 10, 0.0), fval(fields, 20, 0.0), z];
            let b = [fval(fields, 11, 0.0), fval(fields, 21, 0.0), z];
            let c = [fval(fields, 12, 0.0), fval(fields, 22, 0.0), z];
            let d = [fval(fields, 13, 0.0), fval(fields, 23, 0.0), z];
            CadEntity::Face3D {
                layer,
                aci,
                vertices: [a, b, c, d],
                is_triangle: c == d,
            }
        }
        "INSERT" => CadEntity::Insert {
            layer,
            aci,
            block_name: crate::model::dxf_unicode_name(val(fields, 2).unwrap_or("")),
            insertion: [
                fval(fields, 10, 0.0),
                fval(fields, 20, 0.0),
                fval(fields, 30, 0.0),
            ],
            scale: [
                fval(fields, 41, 1.0),
                fval(fields, 42, 1.0),
                fval(fields, 43, 1.0),
            ],
            rotation_deg: fval(fields, 50, 0.0),
            insert_array: crate::exact_dxf_profile::insert_grid(fields).ok().flatten(),
        },
        _ => return None,
    };
    Some(entity)
}

fn parse_entities(tokens: &[Pair]) -> Result<Vec<CadEntity>, CadError> {
    let mut out = Vec::new();
    let mut i = 0;
    let n = tokens.len();

    while i < n {
        if tokens[i].0 != 0 {
            i += 1;
            continue;
        }
        let kind = tokens[i].1.as_str();
        if kind == "MINSERT" {
            return Err(CadError::InvalidDxf("unsupported MINSERT array".into()));
        }

        if kind == "POLYLINE" {
            // Header record.
            let (mut j, raw) = record_fields(tokens, i);
            let header = drawing_standard_fields(raw)?;
            let closed = ival(&header, 70, 0) & 1 != 0;

            // VERTEX records up to SEQEND.
            let mut verts: Vec<[f64; 3]> = Vec::new();
            let mut bulges: Vec<f64> = Vec::new();
            while j < n && tokens[j].0 == 0 && tokens[j].1 == "VERTEX" {
                let (k, raw) = record_fields(tokens, j);
                let vf = drawing_standard_fields(raw)?;
                validate_primitive_fields("POINT", &vf)?;
                verts.push([fval(&vf, 10, 0.0), fval(&vf, 20, 0.0), fval(&vf, 30, 0.0)]);
                bulges.push(fval(&vf, 42, 0.0));
                j = k;
            }
            if j >= n || tokens[j].1 != "SEQEND" || verts.len() < 2 {
                return Err(CadError::InvalidDxf(
                    "POLYLINE missing vertices or SEQEND".into(),
                ));
            }
            j = record_fields(tokens, j).0;

            out.push(CadEntity::Polyline {
                layer: layer_of(&header),
                aci: aci_of(&header),
                points: tessellate_vertices(&verts, &bulges, closed),
                closed,
            });
            i = j;
            continue;
        }

        let supported = matches!(
            kind,
            "LINE"
                | "LWPOLYLINE"
                | "CIRCLE"
                | "ARC"
                | "ELLIPSE"
                | "SPLINE"
                | "POINT"
                | "TEXT"
                | "MTEXT"
                | "3DFACE"
                | "SOLID"
                | "INSERT"
        );

        if supported {
            let (j, raw) = record_fields(tokens, i);
            let fields = drawing_standard_fields(raw)?;
            validate_primitive_fields(kind, &fields)?;
            if kind == "INSERT" {
                validate_insert_fields(&fields)?;
            }
            if kind == "LWPOLYLINE" {
                out.push(build_lwpolyline(&fields)?);
            } else if let Some(entity) = build_simple_entity(kind, &fields) {
                out.push(entity);
            }
            i = j;
        } else {
            // Includes VERTEX / SEQEND encountered outside a POLYLINE.
            i += 1;
        }
    }

    Ok(out)
}

// ---------------------------------------------------------------------------
// HEADER / TABLES / BLOCKS parsing
// ---------------------------------------------------------------------------

fn parse_header(header: &[Pair], doc: &mut CadDocument) {
    let mut i = 0;
    let n = header.len();
    while i < n {
        if header[i].0 == 9 {
            let name = header[i].1.as_str();
            let mut j = i + 1;
            while j < n && header[j].0 != 9 {
                j += 1;
            }
            let sub = &header[i + 1..j];
            match name {
                "$ACADVER" => {
                    if let Some(v) = val(sub, 1) {
                        doc.acad_version = v.to_string();
                    }
                }
                "$INSUNITS" => {
                    doc.units = CadUnits::from_insunits(ival(sub, 70, 0));
                }
                "$DIMLFAC" => {
                    if let Some(v) = val(sub, 40).and_then(|s| s.parse::<f64>().ok()) {
                        if v.is_finite() && v > 0.0 {
                            doc.dim_scale_factor = Some(v);
                        }
                    }
                }
                "$DIMPOST" => {
                    if let Some(v) = val(sub, 1) {
                        if !v.is_empty() {
                            doc.dim_post = Some(v.to_string());
                        }
                    }
                }
                "$MEASUREMENT" => {
                    let m = ival(sub, 70, -1);
                    if m == 0 || m == 1 {
                        doc.measurement = Some(m as u16);
                    }
                }
                _ => {}
            }
            i = j;
        } else {
            i += 1;
        }
    }
}

fn parse_layers(tables: &[Pair], doc: &mut CadDocument) -> Result<(), CadError> {
    let mut inside = false;
    let mut i = 0;
    while i < tables.len() {
        if tables[i].0 != 0 {
            i += 1;
            continue;
        }
        let (end, raw) = record_fields(tables, i);
        match tables[i].1.as_str() {
            "TABLE" => inside = val(&drawing_standard_fields(raw)?, 2) == Some("LAYER"),
            "ENDTAB" => inside = false,
            "LAYER" if inside => {
                let f = drawing_standard_fields(raw)?;
                let mut layer = blank_layer();
                let name = val(&f, 2)
                    .filter(|n| !n.is_empty())
                    .ok_or_else(|| CadError::InvalidDxf("unnamed LAYER".into()))?;
                layer.name = crate::model::dxf_unicode_name(name);
                layer.aci_color = val(&f, 62)
                    .unwrap_or("7")
                    .parse::<i32>()
                    .map_err(|_| CadError::InvalidDxf(format!("invalid ACI for layer {name}")))?;
                if !(1..=255).contains(&layer.aci_color.unsigned_abs()) {
                    return Err(CadError::InvalidDxf(format!(
                        "invalid ACI for layer {name}"
                    )));
                }
                layer.visible = layer.aci_color >= 0;
                let flags = val(&f, 70)
                    .unwrap_or("0")
                    .parse::<u16>()
                    .map_err(|_| CadError::InvalidDxf(format!("invalid flags for layer {name}")))?;
                layer.frozen = flags & 1 != 0;
                layer.locked = flags & 4 != 0;
                layer.linetype = crate::model::dxf_unicode_name(val(&f, 6).unwrap_or("CONTINUOUS"));
                layer.rgb = if let Some(v) = val(&f, 420) {
                    let color = v
                        .parse::<i32>()
                        .ok()
                        .filter(|n| (0..=0xFFFFFF).contains(n))
                        .ok_or_else(|| {
                            CadError::InvalidDxf(format!("invalid true color for layer {name}"))
                        })?;
                    crate::aci::truecolor_to_rgb(color)
                } else {
                    aci_to_rgb(layer.aci_color)
                };
                let [r, g, b] = layer.rgb;
                layer.color_hex = format!("#{r:02X}{g:02X}{b:02X}");
                push_layer(layer, doc);
            }
            _ => {}
        }
        i = end;
    }
    Ok(())
}

fn blank_layer() -> CadLayer {
    CadLayer {
        name: "0".to_string(),
        aci_color: 7,
        rgb: aci_to_rgb(7),
        color_hex: "#E6EAF0".to_string(),
        visible: true,
        frozen: false,
        locked: false,
        linetype: "CONTINUOUS".to_string(),
        entity_count: 0,
    }
}

fn push_layer(layer: CadLayer, doc: &mut CadDocument) {
    if let Some(existing) = doc
        .layers
        .iter_mut()
        .find(|l| l.name.eq_ignore_ascii_case(&layer.name))
    {
        *existing = layer;
    } else {
        doc.layers.push(layer);
    }
}

fn parse_blocks(blocks: &[Pair], doc: &mut CadDocument) -> Result<(), CadError> {
    let n = blocks.len();
    let mut i = 0;
    while i < n {
        if blocks[i].0 == 0 && blocks[i].1 == "BLOCK" {
            let (mut j, raw) = record_fields(blocks, i);
            let header = drawing_standard_fields(raw)?;
            let name = crate::model::dxf_unicode_name(val(&header, 2).unwrap_or(""));
            let flags = val(&header, 70)
                .unwrap_or("0")
                .parse::<u16>()
                .map_err(|_| CadError::InvalidDxf(format!("invalid BLOCK flags for {name}")))?;
            let xref_path = val(&header, 1)
                .filter(|p| !p.trim().is_empty())
                .map(str::to_owned);
            let base_point = [
                placement_field(&header, 10, 0.)?,
                placement_field(&header, 20, 0.)?,
                placement_field(&header, 30, 0.)?,
            ];

            let start = j;
            while j < n && !(blocks[j].0 == 0 && blocks[j].1 == "ENDBLK") {
                j += 1;
            }
            if j == n || name.is_empty() {
                return Err(CadError::InvalidDxf(format!(
                    "missing name or ENDBLK for BLOCK {name}"
                )));
            }
            let entities = parse_entities(&blocks[start..j])?;
            if j < n {
                j += 1; // consume ENDBLK
            }
            if doc.blocks.contains_key(&name) {
                return Err(CadError::InvalidDxf(format!("duplicate BLOCK {name}")));
            }
            doc.blocks.insert(
                name.clone(),
                crate::model::CadBlock {
                    name,
                    base_point,
                    flags,
                    xref_path,
                    entities,
                },
            );
            i = j;
            continue;
        }
        i += 1;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Bounds & layer registration
// ---------------------------------------------------------------------------

fn entity_points(entity: &CadEntity) -> Vec<[f64; 3]> {
    match entity {
        CadEntity::Line { start, end, .. } => vec![*start, *end],
        CadEntity::Polyline { points, .. } => points.clone(),
        CadEntity::Circle { .. } | CadEntity::Arc { .. } | CadEntity::Ellipse { .. } => Vec::new(), // analytic envelope below
        CadEntity::Spline {
            control_points,
            fit_points,
            ..
        } => {
            let mut p = control_points.clone();
            p.extend_from_slice(fit_points);
            p
        }
        CadEntity::Point { position, .. } | CadEntity::Text { position, .. } => vec![*position],
        CadEntity::Face3D { vertices, .. } => vertices.to_vec(),
        CadEntity::Insert { insertion, .. } => vec![*insertion],
        CadEntity::Hatch { loops, .. } => loops.iter().flat_map(|l| l.iter().copied()).collect(),
    }
}

fn ensure_layer(doc: &mut CadDocument, name: &str) {
    if !doc.layers.iter().any(|l| l.name.eq_ignore_ascii_case(name)) {
        let mut layer = blank_layer();
        if name != "0" {
            layer.name = name.to_string();
        }
        doc.layers.push(layer);
    }
}

// ---------------------------------------------------------------------------
// Public entry point: parse
// ---------------------------------------------------------------------------

/// Read only layer-table metadata for an independently reviewed native DXF.
/// The implicit names come from the same source audit and admitted bindings,
/// never from geometry re-parsed by the legacy strict INSERT decoder.
pub(crate) fn reviewed_layer_inventory<'a>(
    input:&str, known_layers:impl IntoIterator<Item=&'a str>,
)->Result<Vec<CadLayer>,CadError>{
    let tokens=tokenize(input)?;
    let mut doc=CadDocument {
        acad_version:String::new(),units:CadUnits::Unitless,layers:vec![blank_layer()],
        blocks:HashMap::new(),entities:Vec::new(),bounds:CadBounds::default(),
        warnings:Vec::new(),annotations:Vec::new(),groups:Vec::new(),codepage:None,
        dim_scale_factor:None,dim_post:None,measurement:None,
    };
    if let Some(tables)=section_tokens(&tokens,"TABLES"){parse_layers(tables,&mut doc)?;}
    for layer in known_layers{ensure_layer(&mut doc,layer);}
    Ok(doc.layers)
}

/// Parse an ASCII DXF string into a [`CadDocument`].
pub fn parse_dxf_str(input: &str) -> Result<CadDocument, CadError> {
    let bytes = input.as_bytes();
    if dwg::is_binary_dwg(bytes) {
        return Err(CadError::UnsupportedBinaryDwg(dwg::inspect_dwg_bytes(
            bytes,
        )));
    }

    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Err(CadError::InvalidDxf("empty input".to_string()));
    }

    let mut sections = HashSet::new();
    let mut active_section = false;
    for (index, (code, value)) in tokens.iter().enumerate() {
        if *code != 0 {
            if !active_section && *code != 999 {
                return Err(CadError::InvalidDxf(format!(
                    "group {code} outside SECTION"
                )));
            }
            continue;
        }
        match value.as_str() {
            "SECTION" => {
                let Some((2, name)) = tokens.get(index + 1) else {
                    return Err(CadError::InvalidDxf("SECTION without name".into()));
                };
                if active_section || !sections.insert(name.as_str()) {
                    return Err(CadError::InvalidDxf(format!(
                        "nested or duplicate SECTION {name}"
                    )));
                }
                active_section = true;
            }
            "ENDSEC" => {
                if !active_section {
                    return Err(CadError::InvalidDxf("unmatched ENDSEC".into()));
                }
                active_section = false;
            }
            "EOF" if active_section || index + 1 != tokens.len() => {
                return Err(CadError::InvalidDxf("premature EOF".into()))
            }
            "EOF" => {}
            _ if !active_section => {
                return Err(CadError::InvalidDxf(format!("{value} outside SECTION")))
            }
            _ => {}
        }
    }
    if !matches!(tokens.last(),Some((0,end)) if end=="EOF") {
        return Err(CadError::InvalidDxf("missing terminal DXF EOF".into()));
    }
    if active_section || !sections.contains("ENTITIES") {
        return Err(CadError::InvalidDxf("missing ENDSEC or ENTITIES".into()));
    }

    let mut doc = CadDocument {
        acad_version: String::new(),
        units: CadUnits::Unitless,
        layers: Vec::new(),
        blocks: HashMap::new(),
        entities: Vec::new(),
        bounds: CadBounds::default(),
        warnings: Vec::new(),
        annotations: crate::model::drawing_annotations(&tokens)?,
        groups: Vec::new(),
        codepage: None,
        dim_scale_factor: None,
        dim_post: None,
        measurement: None,
    };
    // Layer "0" is always present in a DXF document.
    doc.layers.push(blank_layer());

    if let Some(header) = section_tokens(&tokens, "HEADER") {
        parse_header(header, &mut doc);
    }
    if let Some(tables) = section_tokens(&tokens, "TABLES") {
        parse_layers(tables, &mut doc)?;
    }
    if let Some(blocks) = section_tokens(&tokens, "BLOCKS") {
        parse_blocks(blocks, &mut doc)?;
    }

    if let Some(entities) = section_tokens(&tokens, "ENTITIES") {
        doc.entities = parse_entities(entities)?;
    }

    // Ensure layers exist and count authored top-level records.
    let entity_layers: Vec<String> = doc.entities.iter().map(|e| e.layer().to_string()).collect();
    for name in &entity_layers {
        ensure_layer(&mut doc, name);
    }
    for entity in &doc.entities {
        if let Some(layer) = doc
            .layers
            .iter_mut()
            .find(|l| l.name.eq_ignore_ascii_case(entity.layer()))
        {
            layer.entity_count += 1;
        }
    }
    // Block definitions may reference layers that never appear at top level.
    let block_layers: Vec<String> = doc
        .blocks
        .values()
        .flat_map(|b| b.entities.iter().map(|e| e.layer().to_string()))
        .collect();
    for name in &block_layers {
        ensure_layer(&mut doc, name);
    }

    let annotation_layers: Vec<_> = doc
        .annotations
        .iter()
        .filter(|a| a.is_dimension_or_leader())
        .map(|a| (a.layer.clone(), a.block_name.is_none()))
        .collect();
    for (name, top_level) in annotation_layers {
        ensure_layer(&mut doc, &name);
        if top_level {
            if let Some(layer) = doc
                .layers
                .iter_mut()
                .find(|l| l.name.eq_ignore_ascii_case(&name))
            {
                layer.entity_count += 1;
            }
        }
    }
    // The bounds of an INSERT are those of the placed geometry, not merely
    // its insertion point. Validate the reachable graph before returning any data.
    let mut bounds = CadBounds::default();
    let mut text_preview_approximation = false;
    let mut inspected_points = 0usize;
    walk_drawing(&doc, |e, pose, _, _| {
        let weight = match e {
            CadEntity::Polyline { points, .. } => points.len(),
            CadEntity::Spline {
                control_points,
                fit_points,
                ..
            } => control_points.len().saturating_add(fit_points.len()),
            _ => 1,
        };
        inspected_points = inspected_points.saturating_add(weight);
        if inspected_points > 4_000_000 {
            return Err(CadError::InvalidDxf(
                "expanded drawing point budget exceeded".into(),
            ));
        }
        if let CadEntity::Text { rotation_deg, .. } = e {
            let (a, b) = pose.text_axes(*rotation_deg);
            let (u, v) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
            text_preview_approximation |= a[0] * b[1] - a[1] * b[0] < 0.
                || (u - v).abs() > 1e-10 * u.max(v)
                || (a[0] * b[0] + a[1] * b[1]).abs() > 1e-10 * u * v;
        }
        let mut expand = |q: [f64; 3]| {
            if q.iter().any(|v| !v.is_finite()) {
                return Err(CadError::InvalidDxf(
                    "non-finite transformed DXF coordinates".into(),
                ));
            }
            bounds.expand(q);
            Ok(())
        };
        let envelope = match e {
            CadEntity::Circle { center, radius, .. } | CadEntity::Arc { center, radius, .. } => {
                Some((*center, [*radius, 0., 0.], [0., *radius, 0.]))
            }
            CadEntity::Ellipse {
                center,
                major_axis,
                minor_ratio,
                ..
            } => Some((
                *center,
                *major_axis,
                [
                    -major_axis[1] * minor_ratio,
                    major_axis[0] * minor_ratio,
                    0.,
                ],
            )),
            _ => None,
        };
        if let Some((center, x, y)) = envelope {
            // Full conic envelope is conservative for a trimmed arc.
            let c = pose.point(center);
            let (x, y) = (pose.vector(x), pose.vector(y));
            let radius: [f64; 3] = std::array::from_fn(|k| x[k].hypot(y[k]));
            expand(std::array::from_fn(|k| c[k] - radius[k]))?;
            expand(std::array::from_fn(|k| c[k] + radius[k]))?;
        } else {
            for p in entity_points(e) {
                expand(pose.point(p))?;
            }
        }
        Ok(())
    })?;
    doc.bounds = bounds;
    if text_preview_approximation {
        doc.warnings.push("INSERT text preview preserves anchor, direction and height; mirrored, sheared or nonuniform glyph outlines are not represented in the scene text payload".into());
    }

    Ok(doc)
}

// ---------------------------------------------------------------------------
// Scene lowering helpers
// ---------------------------------------------------------------------------

/// Full XY affine basis (possibly sheared after nested rotated, nonuniform
/// scales), independent Z scale, and WCS origin. Do not decompose these.
#[derive(Clone, Copy, Debug)]
struct Xform {
    x: [f64; 2],
    y: [f64; 2],
    z: f64,
    // Keep local and placed anchors separate. Subtracting a large local base
    // before scaling retains small architectural features at survey coordinates.
    base: [f64; 3],
    t: [f64; 3],
}
impl Xform {
    const ID: Self = Self {
        x: [1., 0.],
        y: [0., 1.],
        z: 1.,
        base: [0.; 3],
        t: [0.; 3],
    };
    fn vector(self, p: [f64; 3]) -> [f64; 3] {
        [
            self.x[0] * p[0] + self.y[0] * p[1],
            self.x[1] * p[0] + self.y[1] * p[1],
            self.z * p[2],
        ]
    }
    fn text_axes(self, angle: f64) -> ([f64; 3], [f64; 3]) {
        let (sin, cos) = angle.rem_euclid(360.).to_radians().sin_cos();
        (self.vector([cos, sin, 0.]), self.vector([-sin, cos, 0.]))
    }
    fn point(self, p: [f64; 3]) -> [f64; 3] {
        let v = self.vector(std::array::from_fn(|i| p[i] - self.base[i]));
        std::array::from_fn(|i| v[i] + self.t[i])
    }
    fn insert(
        self,
        base: [f64; 3],
        scale: [f64; 3],
        angle: f64,
        insertion: [f64; 3],
    ) -> Result<Self, CadError> {
        let (sin, cos) = angle.rem_euclid(360.).to_radians().sin_cos();
        let a = self.vector([scale[0] * cos, scale[0] * sin, 0.]);
        let b = self.vector([-scale[1] * sin, scale[1] * cos, 0.]);
        let out = Self {
            x: [a[0], a[1]],
            y: [b[0], b[1]],
            z: self.z * scale[2],
            base,
            t: self.point(insertion),
        };
        let norm_x = out.x[0].abs().max(out.x[1].abs());
        let norm_y = out.y[0].abs().max(out.y[1].abs());
        let det =
            (out.x[0] / norm_x) * (out.y[1] / norm_y) - (out.x[1] / norm_x) * (out.y[0] / norm_y);
        if out
            .x
            .iter()
            .chain(&out.y)
            .chain(&out.t)
            .chain(&out.base)
            .chain([&out.z])
            .any(|v| !v.is_finite())
            || out.z == 0.
            || !det.is_finite()
            || det == 0.
        {
            return Err(CadError::InvalidDxf(
                "non-finite or singular composed INSERT".into(),
            ));
        }
        Ok(out)
    }
}

struct Item<'a> {
    entity: &'a CadEntity,
    pose: Xform,
    layer: &'a str,
    color: [u8; 3],
}

fn transform_point(p: [f64; 3], pose: Xform, scale: f64) -> [f64; 3] {
    pose.point(p).map(|v| v * scale)
}

fn circle_points(center: [f64; 3], radius: f64, segments: usize) -> Vec<[f64; 3]> {
    (0..segments)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / segments as f64;
            [
                center[0] + radius * a.cos(),
                center[1] + radius * a.sin(),
                center[2],
            ]
        })
        .collect()
}

fn ccw_sweep(start: f64, end: f64, period: f64) -> f64 {
    let delta = (end.rem_euclid(period) - start.rem_euclid(period)).rem_euclid(period);
    if delta == 0. {
        period
    } else {
        delta
    }
}

fn arc_points(
    start_deg: f64,
    end_deg: f64,
    radius: f64,
    center: [f64; 3],
    segments: usize,
) -> Vec<[f64; 3]> {
    let sweep = ccw_sweep(start_deg, end_deg, 360.0);
    let start_deg = start_deg.rem_euclid(360.0);
    (0..=segments)
        .map(|k| {
            let deg = start_deg + sweep * k as f64 / segments as f64;
            let a = deg.to_radians();
            [
                center[0] + radius * a.cos(),
                center[1] + radius * a.sin(),
                center[2],
            ]
        })
        .collect()
}

fn ellipse_points(
    center: [f64; 3],
    major: [f64; 3],
    minor_ratio: f64,
    start: f64,
    end: f64,
    segments: usize,
) -> (Vec<[f64; 3]>, bool) {
    let sweep = ccw_sweep(start, end, std::f64::consts::TAU);
    let start = start.rem_euclid(std::f64::consts::TAU);
    let perp = [-major[1], major[0], 0.0];
    let closed = sweep >= std::f64::consts::TAU - 1e-6;
    let points = (0..=segments)
        .map(|k| {
            let t = start + sweep * k as f64 / segments as f64;
            [
                center[0] + major[0] * t.cos() + perp[0] * minor_ratio * t.sin(),
                center[1] + major[1] * t.cos() + perp[1] * minor_ratio * t.sin(),
                center[2] + major[2] * t.cos(),
            ]
        })
        .collect();
    (points, closed)
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn catmull_point(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], t: f64) -> [f64; 3] {
    let t2 = t * t;
    let t3 = t2 * t;
    std::array::from_fn(|i| {
        0.5 * ((2.0 * p1[i])
            + (-p0[i] + p2[i]) * t
            + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * t2
            + (-p0[i] + 3.0 * p1[i] - 3.0 * p2[i] + p3[i]) * t3)
    })
}

fn catmull_rom(points: &[[f64; 3]], closed: bool, per_span: usize) -> Vec<[f64; 3]> {
    if points.is_empty() {
        return Vec::new();
    }
    if points.len() == 1 {
        return vec![points[0]];
    }
    if points.len() == 2 {
        let mut out: Vec<[f64; 3]> = (0..per_span)
            .map(|k| lerp(points[0], points[1], k as f64 / per_span as f64))
            .collect();
        out.push(points[1]);
        return out;
    }

    let n = points.len();
    let spans = if closed { n } else { n - 1 };
    let per = per_span.max(1);
    let mut out = Vec::with_capacity(spans * per + 1);
    for i in 0..spans {
        let p0 = points[if i == 0 {
            if closed {
                n - 1
            } else {
                0
            }
        } else {
            i - 1
        }];
        let p1 = points[i];
        let p2 = points[(i + 1) % n];
        let p3 = if i + 2 >= n {
            points[n - 1]
        } else {
            points[i + 2]
        };
        for k in 0..per {
            out.push(catmull_point(p0, p1, p2, p3, k as f64 / per as f64));
        }
    }
    if !closed {
        out.push(points[n - 1]);
    }
    out
}

enum Prim {
    Curve {
        layer: String,
        color: [u8; 3],
        name: String,
        points: Vec<[f64; 3]>,
        closed: bool,
        kind: String,
    },
    Face {
        layer: String,
        color: [u8; 3],
        vertices: [[f64; 3]; 4],
        is_triangle: bool,
    },
    Text {
        layer: String,
        color: [u8; 3],
        position: [f64; 3],
        text: String,
        height: f64,
        rotation_deg: f64,
        kind: String,
    },
}

/// Stream occurrences, sharing block definitions. Active names track only the
/// current path, so valid reused definitions are rendered once per occurrence.
fn walk_drawing<'a>(
    doc: &'a CadDocument,
    mut visit: impl FnMut(&'a CadEntity, Xform, &'a str, [u8; 3]) -> Result<(), CadError>,
) -> Result<(), CadError> {
    let mut blocks = HashMap::new();
    for block in doc.blocks.values() {
        if blocks
            .insert(block.name.to_ascii_uppercase(), block)
            .is_some()
        {
            return Err(CadError::InvalidDxf(format!(
                "duplicate BLOCK {}",
                block.name
            )));
        }
    }
    let layers: HashMap<_, _> = doc
        .layers
        .iter()
        .map(|l| (l.name.to_ascii_uppercase(), l))
        .collect();
    let mut visits = 0usize;
    struct Node<'a> {
        entity: &'a CadEntity,
        pose: Xform,
        layer: &'a str,
        color: [u8; 3],
    }
    enum Frame<'a> {
        End,
        Nodes(std::slice::Iter<'a, CadEntity>, Xform, &'a str, [u8; 3]),
        Array {
            entities: &'a [CadEntity],
            grid: &'a crate::model::CadInsertArray,
            base: [f64;3], insertion:[f64;3], scale:[f64;3], angle:f64,
            parent:Xform, layer:&'a str, color:[u8;3], next:usize, count:usize,
        },
    }
    let mut stack = vec![Frame::Nodes(
        doc.entities.iter(),
        Xform::ID,
        "0",
        aci_to_rgb(7),
    )];
    let mut active = Vec::<&str>::new();
    while let Some(frame) = stack.last_mut() {
        let node = match frame {
            Frame::End => {
                active.pop();
                stack.pop();
                continue;
            }
            Frame::Array{entities,grid,base,insertion,scale,angle,parent,layer,color,next,count}=>{
                if *next==*count {stack.pop();continue;}
                let cell=grid.cell(*next).ok_or_else(||CadError::InvalidDxf("invalid INSERT cell".into()))?;
                *next+=1;
                // Count internal cell visits even when definition is empty.
                visits=visits.checked_add(1).ok_or_else(||CadError::InvalidDxf("INSERT cell count overflow".into()))?;
                if visits>MAX_INSERT_VISITS{return Err(CadError::InvalidDxf("expanded INSERT record limit exceeded".into()));}
                let shifted=grid.shifted_position(*insertion,cell,*angle).ok_or_else(||CadError::InvalidDxf("INSERT array offset overflow or collapse".into()))?;
                let pose=parent.insert(*base,*scale,*angle,shifted)?;
                let frame=Frame::Nodes((*entities).iter(),pose,*layer,*color);
                stack.push(frame);
                continue;
            }
            Frame::Nodes(it, pose, layer, color) => match it.next() {
                None => {
                    stack.pop();
                    continue;
                }
                Some(entity) => Node {
                    entity,
                    pose: *pose,
                    layer: *layer,
                    color: *color,
                },
            },
        };
        visits += 1;
        if visits > MAX_INSERT_VISITS {
            return Err(CadError::InvalidDxf(
                "expanded INSERT record limit exceeded".into(),
            ));
        }
        let entity = node.entity;
        let own_layer = entity.layer();
        let inherited = if own_layer == "0" {
            node.layer
        } else {
            own_layer
        };
        let table = layers.get(&inherited.to_ascii_uppercase());
        let layer = table.map_or(inherited, |l| l.name.as_str());
        let color = match entity.aci() {
            Some(0) => node.color,
            None | Some(256) => table.map_or_else(|| aci_to_rgb(7), |l| l.rgb),
            Some(aci) => aci_to_rgb(aci),
        };
        if let CadEntity::Insert {
            block_name,
            insertion,
            scale,
            rotation_deg,
            insert_array,
            ..
        } = entity
        {
            let block = blocks
                .get(&block_name.to_ascii_uppercase())
                .ok_or_else(|| {
                    CadError::InvalidDxf(format!("missing INSERT block {block_name}"))
                })?;
            // An xref may carry locally cached geometry. It cannot attest that
            // its external source is present, current, resolved or complete.
            // Never follow external paths; the raw definition remains inspectable.
            if block.flags & !3 != 0 || block.xref_path.is_some() {
                let mut path = active.clone();
                path.push(&block.name);
                return Err(CadError::InvalidDxf(format!(
                    "external/dependent or unsupported BLOCK on INSERT path {} (flags {}, xref {})",
                    path.join(" -> "),
                    block.flags,
                    block.xref_path.as_deref().unwrap_or("<none>")
                )));
            }
            if active.contains(&block.name.as_str()) {
                return Err(CadError::InvalidDxf(format!(
                    "cyclic INSERT path {} -> {}",
                    active.join(" -> "),
                    block.name
                )));
            }
            if active.len() >= MAX_INSERT_DEPTH {
                return Err(CadError::InvalidDxf(format!(
                    "INSERT nesting limit at {block_name}"
                )));
            }
            active.push(block.name.as_str());
            stack.push(Frame::End);
            if let Some(grid)=insert_array {
                let count=grid.cell_count().ok_or_else(||CadError::InvalidDxf("invalid INSERT array".into()))?;
                if count>MAX_INSERT_VISITS.saturating_sub(visits) {return Err(CadError::InvalidDxf("expanded INSERT record limit exceeded".into()));}
                let (rows,columns)=grid.counts().ok_or_else(||CadError::InvalidDxf("invalid INSERT array".into()))?;
                let col=if columns>1{grid.rotated_offset(crate::model::CadInsertCell{row:0,column:1},*rotation_deg).map(|p|node.pose.vector(p)).ok_or_else(||CadError::InvalidDxf("INSERT array offset overflow".into()))?}else{[0.;3]};
                let row=if rows>1{grid.rotated_offset(crate::model::CadInsertCell{row:1,column:0},*rotation_deg).map(|p|node.pose.vector(p)).ok_or_else(||CadError::InvalidDxf("INSERT array offset overflow".into()))?}else{[0.;3]};
                if !grid.unique_positions(*insertion,*rotation_deg)||!grid.unique_mapped_positions(col,row,|cell|{
                    let shifted=grid.shifted_position(*insertion,cell,*rotation_deg)?;
                    let pose=node.pose.insert(block.base_point,*scale,*rotation_deg,shifted).ok()?;
                    Some(pose.point(block.base_point))
                }){return Err(CadError::InvalidDxf("INSERT array cells collapse or allocation failed".into()));}
                stack.push(Frame::Array{entities:&block.entities,grid,base:block.base_point,insertion:*insertion,scale:*scale,angle:*rotation_deg,parent:node.pose,layer,color,next:0,count});
            }else{
                let pose=node.pose.insert(block.base_point,*scale,*rotation_deg,*insertion)?;
                stack.push(Frame::Nodes(block.entities.iter(),pose,layer,color));
            }
        } else {
            visit(entity, node.pose, layer, color)?;
        }
    }
    Ok(())
}

fn build_prims(items: &[Item<'_>], scale: f64, segments: usize) -> Vec<Prim> {
    let mut prims = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let entity = item.entity;
        let layer = item.layer.to_string();
        let color = item.color;
        let name = format!("entity-{idx}");
        let chain = item.pose;

        match entity {
            CadEntity::Line { start, end, .. } => {
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: vec![
                        transform_point(*start, chain, scale),
                        transform_point(*end, chain, scale),
                    ],
                    closed: false,
                    kind: "line".to_string(),
                });
            }
            CadEntity::Polyline { points, closed, .. } => {
                let pts = points
                    .iter()
                    .map(|p| transform_point(*p, chain, scale))
                    .collect();
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: pts,
                    closed: *closed,
                    kind: "polyline".to_string(),
                });
            }
            CadEntity::Circle { center, radius, .. } => {
                let pts = circle_points(*center, *radius, segments)
                    .iter()
                    .map(|p| transform_point(*p, chain, scale))
                    .collect();
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: pts,
                    closed: true,
                    kind: "circle".to_string(),
                });
            }
            CadEntity::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let pts = arc_points(*start_deg, *end_deg, *radius, *center, segments)
                    .iter()
                    .map(|p| transform_point(*p, chain, scale))
                    .collect();
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: pts,
                    closed: false,
                    kind: "arc".to_string(),
                });
            }
            CadEntity::Ellipse {
                center,
                major_axis,
                minor_ratio,
                start_param,
                end_param,
                ..
            } => {
                let (raw, closed) = ellipse_points(
                    *center,
                    *major_axis,
                    *minor_ratio,
                    *start_param,
                    *end_param,
                    segments,
                );
                let pts = raw
                    .iter()
                    .map(|p| transform_point(*p, chain, scale))
                    .collect();
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: pts,
                    closed,
                    kind: "ellipse".to_string(),
                });
            }
            CadEntity::Spline {
                control_points,
                fit_points,
                closed,
                ..
            } => {
                let base: &[[f64; 3]] = if fit_points.len() >= 2 {
                    fit_points
                } else {
                    control_points
                };
                let raw = catmull_rom(base, *closed, segments);
                let pts = raw
                    .iter()
                    .map(|p| transform_point(*p, chain, scale))
                    .collect();
                prims.push(Prim::Curve {
                    layer,
                    color,
                    name,
                    points: pts,
                    closed: *closed,
                    kind: "spline".to_string(),
                });
            }
            CadEntity::Point { position, .. } => {
                prims.push(Prim::Text {
                    layer,
                    color,
                    position: transform_point(*position, chain, scale),
                    text: String::new(),
                    height: 0.0,
                    rotation_deg: 0.0,
                    kind: "point".to_string(),
                });
            }
            CadEntity::Text {
                position,
                text,
                height,
                rotation_deg,
                ..
            } => {
                let (x, y) = chain.text_axes(*rotation_deg);
                prims.push(Prim::Text {
                    layer,
                    color,
                    position: transform_point(*position, chain, scale),
                    text: text.clone(),
                    height: height * scale.abs() * y[0].hypot(y[1]),
                    rotation_deg: if chain.x == [1., 0.] && chain.y == [0., 1.] {
                        *rotation_deg
                    } else {
                        x[1].atan2(x[0]).to_degrees()
                    },
                    kind: "text".to_string(),
                });
            }
            CadEntity::Face3D {
                vertices,
                is_triangle,
                ..
            } => {
                prims.push(Prim::Face {
                    layer,
                    color,
                    vertices: [
                        transform_point(vertices[0], chain, scale),
                        transform_point(vertices[1], chain, scale),
                        transform_point(vertices[2], chain, scale),
                        transform_point(vertices[3], chain, scale),
                    ],
                    is_triangle: *is_triangle,
                });
            }
            CadEntity::Insert { .. } => {
                // Leftover inserts (missing block or depth limit) have no geometry.
            }
            CadEntity::Hatch {
                loops,
                solid,
                pattern_name,
                ..
            } => {
                for loop_pts in loops {
                    if loop_pts.len() >= 2 {
                        prims.push(Prim::Curve {
                            layer: layer.clone(),
                            color,
                            name: if *solid || pattern_name.is_empty() {
                                "HATCH".to_string()
                            } else {
                                format!("HATCH ({pattern_name})")
                            },
                            points: loop_pts.iter().map(|p| transform_point(*p, chain, scale)).collect(),
                            closed: true,
                            kind: "hatch".to_string(),
                        });
                    }
                }
            }
        }
    }

    prims
}

fn vertex_key(p: [f64; 3]) -> String {
    format!("{:.6},{:.6},{:.6}", p[0], p[1], p[2])
}

// ---------------------------------------------------------------------------
// Public entry point: scene lowering
// ---------------------------------------------------------------------------

/// Compatibility preview for already validated documents. Programmatically built
/// documents or untrusted options should use the fallible version for diagnostics.
pub fn cad_document_to_scene(doc: &CadDocument, opts: &CadImportOptions) -> CadScenePayload {
    try_cad_document_to_scene(doc, opts).unwrap_or_else(|_| CadScenePayload {
        layers: vec![],
        curves: vec![],
        meshes: vec![],
        texts: vec![],
        origin_offset: [0.; 3],
        stats: CadStats::default(),
    })
}

/// Lower a document atomically: bad references, placements or preview limits
/// never leave behind partial geometry.
pub fn try_cad_document_to_scene(
    doc: &CadDocument,
    opts: &CadImportOptions,
) -> Result<CadScenePayload, CadError> {
    let scale = opts
        .unit_scale_override
        .unwrap_or_else(|| doc.units.to_meters_factor());
    if !scale.is_finite() || scale <= 0. || opts.curve_segments > 65_536 {
        return Err(CadError::InvalidDxf(
            "invalid scene unit scale or curve segment budget".into(),
        ));
    }
    let segments = opts.curve_segments.max(8);

    let filter: Option<HashSet<&str>> = opts
        .include_layers
        .as_ref()
        .map(|v| v.iter().map(|s| s.as_str()).collect());

    let layers: Vec<CadSceneLayer> = doc
        .layers
        .iter()
        .filter(|l| {
            filter
                .as_ref()
                .map_or(true, |f| f.contains(l.name.as_str()))
        })
        .map(|l| CadSceneLayer {
            name: l.name.clone(),
            color: l.rgb,
            visible: l.visible,
            frozen: l.frozen,
            locked: l.locked,
        })
        .collect();

    // Resolve nested INSERTs before filtering on each leaf’s effective layer.
    let mut items = Vec::new();
    let mut scene_points = 0usize;
    walk_drawing(doc, |entity, pose, layer, color| {
        if filter.as_ref().map_or(true, |f| f.contains(layer)) {
            let points = match entity {
                CadEntity::Line { .. } => 2,
                CadEntity::Polyline { points, .. } => points.len(),
                CadEntity::Arc { .. } | CadEntity::Circle { .. } | CadEntity::Ellipse { .. } => {
                    segments + 1
                }
                CadEntity::Spline {
                    control_points,
                    fit_points,
                    ..
                } => control_points
                    .len()
                    .max(fit_points.len())
                    .saturating_mul(segments)
                    .saturating_add(1),
                CadEntity::Face3D { .. } => 4,
                _ => 1,
            };
            scene_points = scene_points.saturating_add(points);
            if scene_points > 4_000_000 {
                return Err(CadError::InvalidDxf(
                    "expanded scene point budget exceeded".into(),
                ));
            }
            items.push(Item {
                entity,
                pose,
                layer,
                color,
            });
        }
        Ok(())
    })?;
    let prims = build_prims(&items, scale, segments);

    // Scaled bounds drive optional centering.
    let mut bounds = CadBounds::default();
    let mut expand = |p: [f64; 3]| -> Result<(), CadError> {
        if p.iter().any(|v| !v.is_finite()) {
            return Err(CadError::InvalidDxf(
                "unrepresentable transformed scene point".into(),
            ));
        }
        bounds.expand(p);
        Ok(())
    };
    for prim in &prims {
        match prim {
            Prim::Curve { points, .. } => {
                for p in points {
                    expand(*p)?;
                }
            }
            Prim::Face { vertices, .. } => {
                for p in vertices {
                    expand(*p)?;
                }
            }
            Prim::Text { position, .. } => expand(*position)?,
        }
    }
    let offset = if opts.center_to_origin && bounds.valid {
        let c = bounds.center();
        [c[0], c[1], bounds.min[2]]
    } else {
        [0.0, 0.0, 0.0]
    };

    let subtract = |mut p: [f64; 3]| -> [f64; 3] {
        p[0] -= offset[0];
        p[1] -= offset[1];
        p[2] -= offset[2];
        p
    };

    let mut curves: Vec<CadSceneCurve> = Vec::new();
    let mut texts: Vec<CadSceneText> = Vec::new();
    // Faces are aggregated per layer into one mesh, with shared vertices.
    let mut face_groups: BTreeMap<(String, [u8; 3]), (Vec<[f64; 3]>, Vec<[usize; 3]>)> =
        BTreeMap::new();

    for prim in prims {
        match prim {
            Prim::Curve {
                layer,
                color,
                name,
                points,
                closed,
                kind,
            } => {
                let points: Vec<[f64; 3]> = points.into_iter().map(subtract).collect();
                let i = curves.len();
                curves.push(CadSceneCurve {
                    id: format!("curve-{i}"),
                    name,
                    layer,
                    color,
                    points,
                    closed,
                    kind,
                });
            }
            Prim::Text {
                layer,
                color,
                position,
                text,
                height,
                rotation_deg,
                kind,
            } => {
                let position = subtract(position);
                let i = texts.len();
                texts.push(CadSceneText {
                    id: format!("text-{i}"),
                    name: format!("text-{i}"),
                    layer,
                    color,
                    position,
                    text,
                    height,
                    rotation_deg,
                    kind,
                });
            }
            Prim::Face {
                layer,
                color,
                vertices,
                is_triangle,
            } => {
                let group = face_groups.entry((layer, color)).or_default();

                let mut indices = [0usize; 4];
                for (k, v) in vertices.iter().enumerate() {
                    let p = subtract(*v);
                    let key = vertex_key(p);
                    let idx = if let Some(existing) =
                        group.0.iter().position(|q| vertex_key(*q) == key)
                    {
                        existing
                    } else {
                        let idx = group.0.len();
                        group.0.push(p);
                        idx
                    };
                    indices[k] = idx;
                }

                // Compute the triangle normal to orient the face outward (+Z).
                let a = group.0[indices[0]];
                let b = group.0[indices[1]];
                let c = group.0[indices[2]];
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let nz = u[0] * v[1] - u[1] * v[0];
                let [a, b, c, d] = indices;
                if nz < 0.0 {
                    group.1.push([a, c, b]);
                    if !is_triangle {
                        group.1.push([a, d, c]);
                    }
                } else {
                    group.1.push([a, b, c]);
                    if !is_triangle {
                        group.1.push([a, c, d]);
                    }
                }
            }
        }
    }

    let mut meshes: Vec<CadSceneMesh> = Vec::new();
    for ((layer_name, color), (vertices, faces)) in face_groups {
        let i = meshes.len();
        meshes.push(CadSceneMesh {
            id: format!("mesh-{i}"),
            name: format!("mesh-{layer_name}"),
            layer: layer_name,
            color,
            vertices,
            faces,
            kind: "face3d".to_string(),
        });
    }

    let stats = CadStats {
        entity_count: items.len(),
        layer_count: layers.len(),
        block_count: doc.blocks.len(),
        curve_count: curves.len(),
        mesh_count: meshes.len(),
        text_count: texts.len(),
    };

    Ok(CadScenePayload {
        layers,
        curves,
        meshes,
        texts,
        origin_offset: offset,
        stats,
    })
}

#[cfg(test)]
mod k1_insert_tests {
    use super::*;

    fn doc(blocks: &str, entities: &str) -> String {
        format!("0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }
    fn block(name: &str, fields: &str, body: &str) -> String {
        format!("0\nBLOCK\n2\n{name}\n{fields}{body}0\nENDBLK\n")
    }
    fn insert(name: &str, fields: &str) -> String {
        format!("0\nINSERT\n2\n{name}\n{fields}")
    }
    const LINE: &str = "0\nLINE\n8\n0\n62\n0\n10\n1\n20\n2\n30\n4\n11\n3\n21\n2\n31\n5\n";

    #[test]
    fn repeated_occurrences_apply_nested_bases_reflection_rotation_and_effective_color() {
        let small = block("Leaf", "10\n1\n20\n2\n30\n4\n", LINE);
        let large = block(
            "DOOR",
            "10\n10\n20\n4\n30\n3\n",
            &insert(
                "leaf",
                "8\n0\n62\n0\n10\n10\n20\n4\n30\n3\n41\n-2\n42\n3\n43\n4\n50\n45\n",
            ),
        );
        let place = |aci, z| {
            insert(
                "door",
                &format!(
                    "8\n门窗\n62\n{aci}\n10\n20\n20\n30\n30\n{z}\n41\n3\n42\n2\n43\n0.5\n50\n30\n"
                ),
            )
        };
        let drawing =
            parse_dxf_str(&doc(&(small + &large), &(place(1, 6) + &place(5, 10)))).unwrap();
        let options = CadImportOptions {
            include_layers: Some(vec!["门窗".into()]),
            ..Default::default()
        };
        let scene = try_cad_document_to_scene(&drawing, &options).unwrap();
        assert_eq!(scene.curves.len(), 2);
        for (i, entry) in scene.curves.iter().enumerate() {
            assert_eq!(entry.layer, "门窗");
            assert_eq!(entry.color, aci_to_rgb(if i == 0 { 1 } else { 5 }));
            let z = if i == 0 { 6. } else { 10. };
            let root2 = f64::sqrt(2.);
            let root3 = f64::sqrt(3.);
            for (got, want) in entry.points.iter().zip([
                [20., 30., z],
                [
                    20. - 3. * root2 * root3 + 2. * root2,
                    30. - 3. * root2 - 2. * root2 * root3,
                    z + 2.,
                ],
            ]) {
                assert!(
                    (0..3).all(|k| (got[k] - want[k]).abs() < 1e-10),
                    "{got:?} != {want:?}"
                );
            }
        }
    }

    #[test]
    fn subtract_survey_block_base_before_scale() {
        let line = "0\nLINE\n10\n1000000000000000\n20\n0\n11\n1000000000000001\n21\n0\n";
        let b = block("SURVEY", "10\n1000000000000000\n", line);
        let d = parse_dxf_str(&doc(&b, &insert("SURVEY", "41\n0.1\n"))).unwrap();
        let scene = try_cad_document_to_scene(&d, &Default::default()).unwrap();
        assert_eq!(scene.curves[0].points, vec![[0., 0., 0.], [0.1, 0., 0.]]);
    }

    #[test]
    fn unsupported_or_malformed_placements_fail_atomically() {
        for fields in [
            "41\n0\n",
            "41\nNaN\n",
            "42\nnot-a-float\n",
            "50\n1\n50\n2\n",
            "210\n1\n",
            "71\n0\n",
            "66\n1\n",
        ] {
            let bad = LINE.to_string() + &insert("A", fields);
            assert!(
                matches!(
                    parse_dxf_str(&doc(&block("A", "", LINE), &bad)),
                    Err(CadError::InvalidDxf(_))
                ),
                "{fields:?}"
            );
        }
        let duplicated = block("Window", "", LINE) + &block("WINDOW", "", LINE);
        assert!(matches!(
            parse_dxf_str(&doc(&duplicated, LINE)),
            Err(CadError::InvalidDxf(_))
        ));
    }

    #[test]
    fn checked_drawing_reports_bad_records_instead_of_inventing_zero_geometry() {
        for bad in [
            "0\nLINE\n10\n1\n20\n2\n21\n4\n",
            "0\nCIRCLE\n10\n1\n20\n2\n40\n-1\n",
            "0\nARC\n10\n1\n20\n2\n40\n1\n50\nInfinity\n51\n0\n",
            "0\nPOINT\n10\n1e99999\n20\n0\n",
            "0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n62\na\n",
        ] {
            assert!(
                matches!(parse_dxf_str(&doc("", bad)), Err(CadError::InvalidDxf(_))),
                "{bad:?}"
            );
        }
        for bad in [
            doc("", LINE).trim_end_matches("0\nEOF\n").to_string(),
            format!("0\nLINE\n{}", doc("", LINE)),
        ] {
            assert!(matches!(parse_dxf_str(&bad), Err(CadError::InvalidDxf(_))));
        }
        let truncated = doc("", LINE).replace("0\nENDSEC\n0\nEOF\n", "0\nEOF\n");
        assert!(matches!(
            parse_dxf_str(&truncated),
            Err(CadError::InvalidDxf(_))
        ));
    }

    #[test]
    fn checked_preview_rejects_invalid_options_without_partial_output() {
        let drawing = parse_dxf_str(&doc("", LINE)).unwrap();
        let bad = CadImportOptions {
            curve_segments: usize::MAX,
            ..Default::default()
        };
        assert!(matches!(
            try_cad_document_to_scene(&drawing, &bad),
            Err(CadError::InvalidDxf(_))
        ));
    }

    #[test]
    fn cached_external_block_is_observable_but_never_certified_as_local_geometry() {
        for flags in [4, 8, 16, 32, 64, 128] {
            let xref = block("DoorLib", &format!("70\n{flags}\n"), LINE);
            let nested = block("Floor", "", &insert("DoorLib", ""));
            let drawing = parse_dxf_str(&doc(&(xref.clone() + &nested), LINE)).unwrap();
            assert_eq!(drawing.blocks["DoorLib"].flags, flags);
            let err = crate::import_dxf_to_scene(
                &doc(&(xref + &nested), &insert("Floor", "")),
                &Default::default(),
            )
            .unwrap_err();
            assert!(
                matches!(err,CadError::InvalidDxf(reason) if reason.contains("Floor -> DoorLib") && reason.contains("external/dependent"))
            );
        }
        let xref = block("Architect", "1\nreferences/建筑.dwg\n", LINE);
        let mut d = parse_dxf_str(&doc(&xref, LINE)).unwrap();
        let placed = parse_dxf_str(&doc(
            &block("Architect", "", LINE),
            &insert("Architect", ""),
        ))
        .unwrap();
        d.entities.extend(placed.entities);
        assert!(
            matches!(try_cad_document_to_scene(&d,&Default::default()),Err(CadError::InvalidDxf(s)) if s.contains("references/建筑.dwg"))
        );
        let local = block("*Anonymous", "70\n1\n", LINE);
        assert!(crate::import_dxf_to_scene(
            &doc(&local, &insert("*Anonymous", "")),
            &Default::default()
        )
        .is_ok());
    }
    #[test]
    fn deep_valid_graph_is_not_truncated_at_eight_and_limit_is_an_error() {
        let mut blocks = block("L0", "", LINE);
        for k in 1..=MAX_INSERT_DEPTH {
            blocks += &block(
                &format!("L{k}"),
                "",
                &insert(&format!("L{}", k - 1), "10\n1\n"),
            );
        }
        let good = parse_dxf_str(&doc(&blocks, &insert("L12", ""))).unwrap();
        assert_eq!(
            try_cad_document_to_scene(&good, &Default::default())
                .unwrap()
                .curves[0]
                .points[0],
            [13., 2., 4.]
        );
        let bad = doc(&blocks, &insert(&format!("L{MAX_INSERT_DEPTH}"), ""));
        assert!(
            matches!(parse_dxf_str(&bad),Err(CadError::InvalidDxf(s)) if s.contains("nesting limit"))
        );
    }
}
