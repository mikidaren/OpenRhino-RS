//! Pure-Rust ASCII DXF importer (R12 through R2018+).
//!
//! Parses a DXF token stream into the shared [`CadDocument`] model and lowers
//! that document into the frontend scene payload used by TOMO3D. Binary DWG
//! input is detected up front and rejected with an actionable migration hint.

use std::collections::{HashMap, HashSet};

use crate::aci::aci_to_rgb;
use crate::dwg;
use crate::model::{
    CadBounds, CadDocument, CadEntity, CadError, CadImportOptions, CadLayer, CadSceneCurve,
    CadSceneLayer, CadSceneMesh, CadScenePayload, CadSceneText, CadStats, CadUnits,
};

type Pair = (i32, String);

const DEFAULT_ARC_SEGMENTS: usize = 16;
const MAX_INSERT_DEPTH: usize = 8;

// ---------------------------------------------------------------------------
// Public helper: MTEXT formatting cleanup
// ---------------------------------------------------------------------------

/// Strip AutoCAD MTEXT inline formatting codes and `%%` degree/diameter escapes.
pub fn strip_mtext_formatting(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    let n = chars.len();

    while i < n {
        let c = chars[i];

        // Line breaks -> spaces.
        if c == '\\' && i + 1 < n && (chars[i + 1] == 'P' || chars[i + 1] == 'p') {
            out.push(' ');
            i += 2;
            continue;
        }

        // \\L \\l \\O \\o \\~ -> space.
        if c == '\\' && i + 1 < n {
            match chars[i + 1] {
                'L' | 'l' | 'O' | 'o' | '~' => {
                    out.push(' ');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Formatting switches terminated by ';' that are dropped entirely.
        if c == '\\' && i + 1 < n {
            let code = chars[i + 1];
            if matches!(code, 'f' | 'F' | 'H' | 'C' | 'W' | 'Q' | 'T' | 'A') {
                i += 2;
                while i < n && chars[i] != ';' {
                    i += 1;
                }
                if i < n {
                    i += 1; // consume the ';'
                }
                continue;
            }
        }

        // Braces are structural only.
        if c == '{' || c == '}' {
            i += 1;
            continue;
        }

        // %%c / %%d / %%p escapes.
        if c == '%' && i + 2 < n && chars[i + 1] == '%' {
            let third = chars[i + 2];
            let replacement = match third {
                'c' | 'C' => Some('\u{00D8}'), // Ø
                'd' | 'D' => Some('\u{00B0}'), // °
                'p' | 'P' => Some('\u{00B1}'), // ±
                _ => None,
            };
            if let Some(r) = replacement {
                out.push(r);
                i += 3;
                continue;
            }
        }

        out.push(c);
        i += 1;
    }

    out.trim().to_string()
}

// ---------------------------------------------------------------------------
// Public helper: bulge arc tessellation
// ---------------------------------------------------------------------------

/// Tessellate a single LWPOLYLINE segment carrying an AutoCAD bulge.
///
/// The returned points start *after* `p0` and end exactly at `p1`, so callers
/// push `p0` once before appending these. A zero bulge collapses to just `p1`.
pub fn tessellate_bulge_segment(
    p0: [f64; 2],
    p1: [f64; 2],
    bulge: f64,
    z: f64,
    segments: usize,
) -> Vec<[f64; 3]> {
    let end = [p1[0], p1[1], z];
    if bulge.abs() < 1e-9 {
        return vec![end];
    }
    if segments == 0 {
        return vec![end];
    }

    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-12 {
        return vec![end];
    }

    // AutoCAD: bulge = tan(included_angle / 4).
    let sweep = 4.0 * bulge.atan();
    let half = sweep * 0.5;
    let tan_half = half.tan();

    if tan_half.abs() < 1e-12 {
        // Degenerate (near-full-circle) bulge: approximate with a chord.
        return vec![end];
    }

    let ux = dx / chord;
    let uy = dy / chord;
    // Left-hand normal of the p0 -> p1 chord. Signed `half` puts the center
    // on the left for CCW bulges and on the right for CW bulges.
    let nx = -uy;
    let ny = ux;
    let h = (chord * 0.5) / tan_half;

    let cx = (p0[0] + p1[0]) * 0.5 + h * nx;
    let cy = (p0[1] + p1[1]) * 0.5 + h * ny;
    let radius = (chord * 0.5) / half.sin().abs();
    let start_angle = (p0[1] - cy).atan2(p0[0] - cx);

    let steps = segments.max(1);
    let mut points = Vec::with_capacity(steps);
    for k in 1..=steps {
        let t = k as f64 / steps as f64;
        if k == steps {
            points.push(end);
        } else {
            let angle = start_angle + sweep * t;
            points.push([
                cx + radius * angle.cos(),
                cy + radius * angle.sin(),
                z,
            ]);
        }
    }
    points
}

// ---------------------------------------------------------------------------
// Tokenization & field helpers
// ---------------------------------------------------------------------------

fn tokenize(input: &str) -> Vec<Pair> {
    let lines: Vec<&str> = input.lines().collect();
    let mut out = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i + 1 < lines.len() {
        if let Ok(code) = lines[i].trim().parse::<i32>() {
            out.push((code, lines[i + 1].trim().to_string()));
        }
        i += 2;
    }
    out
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

fn aci_of(fields: &[Pair]) -> Option<i32> {
    val(fields, 62).and_then(|s| s.parse::<i32>().ok())
}

fn layer_of(fields: &[Pair]) -> String {
    val(fields, 8).unwrap_or("0").to_string()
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
            DEFAULT_ARC_SEGMENTS,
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
                DEFAULT_ARC_SEGMENTS,
            );
            pts.append(&mut seg);
            if pts.first() == pts.last() {
                pts.pop();
            }
        }
    }
    pts
}

fn build_lwpolyline(fields: &[Pair]) -> CadEntity {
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

    CadEntity::Polyline {
        layer: layer_of(fields),
        aci: aci_of(fields),
        points: tessellate_vertices(&pos, &bulges, closed),
        closed,
    }
}

fn build_simple_entity(kind: &str, fields: &[Pair]) -> Option<CadEntity> {
    let layer = layer_of(fields);
    let aci = aci_of(fields);

    let entity = match kind {
        "LINE" => CadEntity::Line {
            layer,
            aci,
            start: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            end: [fval(fields, 11, 0.0), fval(fields, 21, 0.0), fval(fields, 31, 0.0)],
        },
        "LWPOLYLINE" => return Some(build_lwpolyline(fields)),
        "CIRCLE" => CadEntity::Circle {
            layer,
            aci,
            center: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            radius: fval(fields, 40, 0.0),
        },
        "ARC" => CadEntity::Arc {
            layer,
            aci,
            center: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            radius: fval(fields, 40, 0.0),
            start_deg: fval(fields, 50, 0.0),
            end_deg: fval(fields, 51, 360.0),
        },
        "ELLIPSE" => CadEntity::Ellipse {
            layer,
            aci,
            center: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            major_axis: [fval(fields, 11, 0.0), fval(fields, 21, 0.0), fval(fields, 31, 0.0)],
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
            position: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
        },
        "TEXT" => CadEntity::Text {
            layer,
            aci,
            position: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            text: val(fields, 1).unwrap_or("").to_string(),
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
                position: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
                text: strip_mtext_formatting(&joined),
                height: fval(fields, 40, 1.0),
                // MTEXT rotation (group 50) is stored in radians.
                rotation_deg: fval(fields, 50, 0.0).to_degrees(),
            }
        }
        "3DFACE" => {
            let a = [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)];
            let b = [fval(fields, 11, 0.0), fval(fields, 21, 0.0), fval(fields, 31, 0.0)];
            let c = [fval(fields, 12, 0.0), fval(fields, 22, 0.0), fval(fields, 32, 0.0)];
            let d = [fval(fields, 13, 0.0), fval(fields, 23, 0.0), fval(fields, 33, 0.0)];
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
            block_name: val(fields, 2).unwrap_or("").to_string(),
            insertion: [fval(fields, 10, 0.0), fval(fields, 20, 0.0), fval(fields, 30, 0.0)],
            scale: [fval(fields, 41, 1.0), fval(fields, 42, 1.0), fval(fields, 43, 1.0)],
            rotation_deg: fval(fields, 50, 0.0),
        },
        _ => return None,
    };
    Some(entity)
}

fn parse_entities(tokens: &[Pair]) -> Vec<CadEntity> {
    let mut out = Vec::new();
    let mut i = 0;
    let n = tokens.len();

    while i < n {
        if tokens[i].0 != 0 {
            i += 1;
            continue;
        }
        let kind = tokens[i].1.as_str();

        if kind == "POLYLINE" {
            // Header record.
            let mut j = i + 1;
            let mut header: Vec<Pair> = Vec::new();
            while j < n && tokens[j].0 != 0 {
                header.push(tokens[j].clone());
                j += 1;
            }
            let closed = ival(&header, 70, 0) & 1 != 0;

            // VERTEX records up to SEQEND.
            let mut verts: Vec<[f64; 3]> = Vec::new();
            let mut bulges: Vec<f64> = Vec::new();
            while j < n && tokens[j].0 == 0 && tokens[j].1 == "VERTEX" {
                let mut k = j + 1;
                let mut vf: Vec<Pair> = Vec::new();
                while k < n && tokens[k].0 != 0 {
                    vf.push(tokens[k].clone());
                    k += 1;
                }
                verts.push([
                    fval(&vf, 10, 0.0),
                    fval(&vf, 20, 0.0),
                    fval(&vf, 30, 0.0),
                ]);
                bulges.push(fval(&vf, 42, 0.0));
                j = k;
            }
            if j < n && tokens[j].0 == 0 && tokens[j].1 == "SEQEND" {
                j += 1;
                while j < n && tokens[j].0 != 0 {
                    j += 1;
                }
            }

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
            let mut j = i + 1;
            let mut fields: Vec<Pair> = Vec::new();
            while j < n && tokens[j].0 != 0 {
                fields.push(tokens[j].clone());
                j += 1;
            }
            if let Some(entity) = build_simple_entity(kind, &fields) {
                out.push(entity);
            }
            i = j;
        } else {
            // Includes VERTEX / SEQEND encountered outside a POLYLINE.
            i += 1;
        }
    }

    out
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
                _ => {}
            }
            i = j;
        } else {
            i += 1;
        }
    }
}

fn parse_layers(tables: &[Pair], doc: &mut CadDocument) {
    let n = tables.len();
    let mut i = 0;

    // Locate the LAYER table declaration.
    while i < n {
        if tables[i].0 == 0 && tables[i].1 == "TABLE" {
            if i + 1 < n && tables[i + 1].0 == 2 && tables[i + 1].1 == "LAYER" {
                i += 2;
                break;
            }
        }
        i += 1;
    }
    if i >= n {
        return;
    }

    let mut current: Option<CadLayer> = None;
    while i < n {
        if tables[i].0 == 0 {
            match tables[i].1.as_str() {
                "LAYER" => {
                    if let Some(layer) = current.take() {
                        push_layer(layer, doc);
                    }
                    current = Some(blank_layer());
                }
                "ENDTAB" => {
                    if let Some(layer) = current.take() {
                        push_layer(layer, doc);
                    }
                    break;
                }
                _ => {
                    if let Some(layer) = current.take() {
                        push_layer(layer, doc);
                    }
                    break;
                }
            }
            i += 1;
            continue;
        }

        if let Some(layer) = current.as_mut() {
            let code = tables[i].0;
            let text = tables[i].1.as_str();
            match code {
                2 => layer.name = text.to_string(),
                62 => {
                    let aci = text.parse::<i32>().unwrap_or(0);
                    layer.visible = aci >= 0;
                    layer.aci_color = aci;
                    let rgb = aci_to_rgb(aci);
                    layer.rgb = rgb;
                    layer.color_hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                }
                70 => {
                    let flags = text.parse::<i32>().unwrap_or(0);
                    layer.frozen = flags & 1 != 0;
                    layer.locked = flags & 4 != 0;
                }
                6 => layer.linetype = text.to_string(),
                420 => {
                    if let Ok(c420) = text.parse::<i32>() {
                        layer.rgb = crate::aci::truecolor_to_rgb(c420);
                        layer.color_hex = format!(
                            "#{:02X}{:02X}{:02X}",
                            layer.rgb[0], layer.rgb[1], layer.rgb[2]
                        );
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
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
    if let Some(existing) = doc.layers.iter_mut().find(|l| l.name == layer.name) {
        *existing = layer;
    } else {
        doc.layers.push(layer);
    }
}

fn parse_blocks(blocks: &[Pair], doc: &mut CadDocument) {
    let n = blocks.len();
    let mut i = 0;
    while i < n {
        if blocks[i].0 == 0 && blocks[i].1 == "BLOCK" {
            let mut j = i + 1;
            let mut header: Vec<Pair> = Vec::new();
            while j < n && blocks[j].0 != 0 {
                header.push(blocks[j].clone());
                j += 1;
            }
            let name = val(&header, 2).unwrap_or("").to_string();
            let base_point = [
                fval(&header, 10, 0.0),
                fval(&header, 20, 0.0),
                fval(&header, 30, 0.0),
            ];

            let start = j;
            while j < n && !(blocks[j].0 == 0 && blocks[j].1 == "ENDBLK") {
                j += 1;
            }
            let entities = parse_entities(&blocks[start..j]);
            if j < n {
                j += 1; // consume ENDBLK
            }
            if !name.is_empty() {
                doc.blocks.insert(
                    name.clone(),
                    crate::model::CadBlock {
                        name,
                        base_point,
                        entities,
                    },
                );
            }
            i = j;
            continue;
        }
        i += 1;
    }
}

// ---------------------------------------------------------------------------
// Bounds & layer registration
// ---------------------------------------------------------------------------

fn entity_points(entity: &CadEntity) -> Vec<[f64; 3]> {
    match entity {
        CadEntity::Line { start, end, .. } => vec![*start, *end],
        CadEntity::Polyline { points, .. } => points.clone(),
        CadEntity::Circle {
            center, radius, ..
        }
        | CadEntity::Arc {
            center, radius, ..
        } => vec![
            [center[0] - radius, center[1] - radius, center[2]],
            [center[0] + radius, center[1] + radius, center[2]],
        ],
        CadEntity::Ellipse {
            center,
            major_axis,
            minor_ratio,
            ..
        } => {
            let perp = [-major_axis[1], major_axis[0], 0.0];
            vec![
                [
                    center[0] - major_axis[0] - perp[0] * minor_ratio,
                    center[1] - major_axis[1] - perp[1] * minor_ratio,
                    center[2],
                ],
                [
                    center[0] + major_axis[0] + perp[0] * minor_ratio,
                    center[1] + major_axis[1] + perp[1] * minor_ratio,
                    center[2],
                ],
            ]
        }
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
    }
}

fn ensure_layer(doc: &mut CadDocument, name: &str) {
    if !doc.layers.iter().any(|l| l.name == name) {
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

/// Parse an ASCII DXF string into a [`CadDocument`].
pub fn parse_dxf_str(input: &str) -> Result<CadDocument, CadError> {
    let bytes = input.as_bytes();
    if dwg::is_binary_dwg(bytes) {
        return Err(CadError::UnsupportedBinaryDwg(dwg::inspect_dwg_bytes(bytes)));
    }

    let tokens = tokenize(input);
    if tokens.is_empty() {
        return Err(CadError::InvalidDxf("empty input".to_string()));
    }

    let has_section = tokens
        .iter()
        .any(|(c, v)| *c == 0 && v == "SECTION");
    let has_entities = tokens
        .iter()
        .any(|(c, v)| *c == 2 && v == "ENTITIES");
    if !has_section || !has_entities {
        return Err(CadError::InvalidDxf(
            "no SECTION / ENTITIES found".to_string(),
        ));
    }

    let mut doc = CadDocument {
        acad_version: String::new(),
        units: CadUnits::Unitless,
        layers: Vec::new(),
        blocks: HashMap::new(),
        entities: Vec::new(),
        bounds: CadBounds::default(),
        warnings: Vec::new(),
    };
    // Layer "0" is always present in a DXF document.
    doc.layers.push(blank_layer());

    if let Some(header) = section_tokens(&tokens, "HEADER") {
        parse_header(header, &mut doc);
    }
    if let Some(tables) = section_tokens(&tokens, "TABLES") {
        parse_layers(tables, &mut doc);
    }
    if let Some(blocks) = section_tokens(&tokens, "BLOCKS") {
        parse_blocks(blocks, &mut doc);
    }

    if let Some(entities) = section_tokens(&tokens, "ENTITIES") {
        doc.entities = parse_entities(entities);
    }

    // Ensure layers exist, count entities and expand document bounds.
    let entity_layers: Vec<String> = doc.entities.iter().map(|e| e.layer().to_string()).collect();
    for name in &entity_layers {
        ensure_layer(&mut doc, name);
    }
    for entity in &doc.entities {
        if let Some(layer) = doc.layers.iter_mut().find(|l| l.name == entity.layer()) {
            layer.entity_count += 1;
        }
        for p in entity_points(entity) {
            doc.bounds.expand(p);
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

    Ok(doc)
}

// ---------------------------------------------------------------------------
// Scene lowering helpers
// ---------------------------------------------------------------------------

/// Affine transform contributed by one INSERT: local -= base, scale, rotate Z, += insertion.
#[derive(Clone, Debug)]
struct Xform {
    base: [f64; 3],
    scale: [f64; 3],
    cos: f64,
    sin: f64,
    translate: [f64; 3],
}

impl Xform {
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let x = (p[0] - self.base[0]) * self.scale[0];
        let y = (p[1] - self.base[1]) * self.scale[1];
        let z = (p[2] - self.base[2]) * self.scale[2];
        [
            x * self.cos - y * self.sin + self.translate[0],
            x * self.sin + y * self.cos + self.translate[1],
            z + self.translate[2],
        ]
    }
}

struct Item {
    entity: CadEntity,
    chain: Vec<Xform>,
}

fn transform_point(p: [f64; 3], chain: &[Xform], scale: f64) -> [f64; 3] {
    let mut q = p;
    for xf in chain {
        q = xf.apply(q);
    }
    [q[0] * scale, q[1] * scale, q[2] * scale]
}

fn color_for(doc: &CadDocument, layer: &str, aci: Option<i32>) -> [u8; 3] {
    doc.layers
        .iter()
        .find(|l| l.name == layer)
        .map(|l| l.rgb)
        .unwrap_or_else(|| aci_to_rgb(aci.unwrap_or(7)))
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

fn arc_points(start_deg: f64, end_deg: f64, radius: f64, center: [f64; 3], segments: usize) -> Vec<[f64; 3]> {
    let mut end = end_deg;
    while end <= start_deg {
        end += 360.0;
    }
    (0..=segments)
        .map(|k| {
            let deg = start_deg + (end - start_deg) * k as f64 / segments as f64;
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
    let mut end = end;
    while end <= start {
        end += std::f64::consts::TAU;
    }
    let perp = [-major[1], major[0], 0.0];
    let closed = (end - start).abs() >= std::f64::consts::TAU - 1e-6;
    let points = (0..=segments)
        .map(|k| {
            let t = start + (end - start) * k as f64 / segments as f64;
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
        0.5
            * ((2.0 * p1[i])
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
        let p0 = points[if i == 0 { if closed { n - 1 } else { 0 } } else { i - 1 }];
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

fn collect_items<'a>(
    entity: &CadEntity,
    chain: &[Xform],
    doc: &CadDocument,
    filter: &Option<HashSet<&'a str>>,
    out: &mut Vec<Item>,
    depth: usize,
) {
    if let Some(f) = filter {
        if !f.contains(entity.layer()) {
            return;
        }
    }

    if let CadEntity::Insert {
        block_name,
        insertion,
        scale,
        rotation_deg,
        ..
    } = entity
    {
        if depth >= MAX_INSERT_DEPTH {
            doc.warnings
                .iter()
                .for_each(|_| {}); // no-op; warnings are immutable here
            return;
        }
        if let Some(block) = doc.blocks.get(block_name) {
            let rad = rotation_deg.to_radians();
            let xf = Xform {
                base: block.base_point,
                scale: *scale,
                cos: rad.cos(),
                sin: rad.sin(),
                translate: *insertion,
            };
            let mut new_chain = Vec::with_capacity(chain.len() + 1);
            new_chain.push(xf);
            new_chain.extend_from_slice(chain);
            for child in &block.entities {
                collect_items(child, &new_chain, doc, filter, out, depth + 1);
            }
        }
        return;
    }

    out.push(Item {
        entity: entity.clone(),
        chain: chain.to_vec(),
    });
}

fn build_prims(items: &[Item], doc: &CadDocument, scale: f64, segments: usize) -> Vec<Prim> {
    let mut prims = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let entity = &item.entity;
        let layer = entity.layer().to_string();
        let color = color_for(doc, &layer, entity.aci());
        let name = format!("entity-{idx}");
        let chain = &item.chain;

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
            CadEntity::Circle {
                center, radius, ..
            } => {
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
                prims.push(Prim::Text {
                    layer,
                    color,
                    position: transform_point(*position, chain, scale),
                    text: text.clone(),
                    height: height * scale.abs(),
                    rotation_deg: *rotation_deg,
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

/// Lower a parsed document into the TOMO3D scene payload.
pub fn cad_document_to_scene(doc: &CadDocument, opts: &CadImportOptions) -> CadScenePayload {
    let scale = opts
        .unit_scale_override
        .unwrap_or_else(|| doc.units.to_meters_factor());
    let segments = opts.curve_segments.max(8);

    let filter: Option<HashSet<&str>> = opts
        .include_layers
        .as_ref()
        .map(|v| v.iter().map(|s| s.as_str()).collect());

    let layers: Vec<CadSceneLayer> = doc
        .layers
        .iter()
        .filter(|l| filter.as_ref().map_or(true, |f| f.contains(l.name.as_str())))
        .map(|l| CadSceneLayer {
            name: l.name.clone(),
            color: l.rgb,
            visible: l.visible,
            frozen: l.frozen,
            locked: l.locked,
        })
        .collect();

    // Recursively expand INSERTs into transform chains.
    let mut items: Vec<Item> = Vec::new();
    for entity in &doc.entities {
        collect_items(entity, &[], doc, &filter, &mut items, 0);
    }

    let prims = build_prims(&items, doc, scale, segments);

    // Scaled bounds drive optional centering.
    let mut bounds = CadBounds::default();
    for prim in &prims {
        match prim {
            Prim::Curve { points, .. } => {
                for p in points {
                    bounds.expand(*p);
                }
            }
            Prim::Face { vertices, .. } => {
                for p in vertices {
                    bounds.expand(*p);
                }
            }
            Prim::Text { position, .. } => bounds.expand(*position),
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
    let mut face_groups: HashMap<String, ([u8; 3], Vec<[f64; 3]>, Vec<[usize; 3]>)> =
        HashMap::new();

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
                let group = face_groups
                    .entry(layer)
                    .or_insert_with(|| (color, Vec::new(), Vec::new()));
                group.0 = color;

                let mut indices = [0usize; 4];
                for (k, v) in vertices.iter().enumerate() {
                    let p = subtract(*v);
                    let key = vertex_key(p);
                    let idx = if let Some(existing) = group.1.iter().position(|q| vertex_key(*q) == key) {
                        existing
                    } else {
                        let idx = group.1.len();
                        group.1.push(p);
                        idx
                    };
                    indices[k] = idx;
                }

                // Compute the triangle normal to orient the face outward (+Z).
                let a = group.1[indices[0]];
                let b = group.1[indices[1]];
                let c = group.1[indices[2]];
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let nz = u[0] * v[1] - u[1] * v[0];
                if nz < 0.0 {
                    indices.swap(1, 2);
                }

                group.2.push([indices[0], indices[1], indices[2]]);
                if !is_triangle {
                    group.2.push([indices[0], indices[2], indices[3]]);
                }
            }
        }
    }

    let mut meshes: Vec<CadSceneMesh> = Vec::new();
    for (layer_name, (color, vertices, faces)) in face_groups {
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

    CadScenePayload {
        layers,
        curves,
        meshes,
        texts,
        origin_offset: offset,
        stats,
    }
}
