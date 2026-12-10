use crate::{Curve, GeomError, TriMesh, Vec3};
use std::path::Path;

// ---------------------------------------------------------------- IGES

fn iges_line(section: char, sequence: usize, content: &str) -> String {
    let mut body: String = content.chars().take(72).collect();
    while body.chars().count() < 72 {
        body.push(' ');
    }
    format!("{body}{section}{sequence:>7}\n")
}

fn iges_field(value: i64) -> String {
    format!("{value:>8}")
}

fn iges_hollerith(text: &str) -> String {
    format!("{}H{}", text.chars().count(), text)
}

fn iges_label(text: &str) -> String {
    let truncated: String = text.chars().take(8).collect();
    format!("{truncated:<8}")
}

#[allow(clippy::too_many_arguments)]
fn push_iges_entity(
    directory: &mut Vec<String>,
    parameters: &mut Vec<String>,
    next_directory_entry: &mut usize,
    next_parameter_line: &mut usize,
    entity_type: i64,
    form: i64,
    label: &str,
    parameter_data: &str,
) {
    let entry = *next_directory_entry;
    *next_directory_entry += 1;

    let chars: Vec<char> = parameter_data.chars().collect();
    let chunks: Vec<String> = if chars.is_empty() {
        vec![String::new()]
    } else {
        chars
            .chunks(64)
            .map(|chunk| chunk.iter().collect::<String>())
            .collect()
    };
    let first_parameter_line = *next_parameter_line;
    for chunk in &chunks {
        parameters.push(format!("{chunk:<64}{entry:>8}"));
        *next_parameter_line += 1;
    }

    let line1 = [
        entity_type,
        first_parameter_line as i64,
        entity_type,
        0,
        1,
        0,
        0,
        0,
        0,
    ]
    .iter()
    .map(|v| iges_field(*v))
    .collect::<String>();
    let line2_head = [entity_type, 0, 0, chunks.len() as i64, form, 0, 0]
        .iter()
        .map(|v| iges_field(*v))
        .collect::<String>();
    let line2 = format!("{line2_head}{}{}", iges_label(label), iges_field(0));
    directory.push(line1);
    directory.push(line2);
}

fn iges_real(value: f64) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    if value == 0.0 {
        "0.0".to_string()
    } else {
        format!("{value:.6}")
    }
}

/// Serializes to IGES 5.3 with fixed 80-column records. Curves and mesh
/// edges become Type 110 (Line) entities; mesh triangles become Type
/// 106 (Copious Data) entities.
pub fn to_iges_string(meshes: &[TriMesh], curves: &[Curve]) -> String {
    let mut directory: Vec<String> = Vec::new();
    let mut parameters: Vec<String> = Vec::new();
    let mut next_entry = 1usize;
    let mut next_parameter = 1usize;

    // Curves as line segments.
    for curve in curves {
        if curve.points.len() < 2 {
            continue;
        }
        let mut segments: Vec<(Vec3, Vec3)> =
            curve.points.windows(2).map(|w| (w[0], w[1])).collect();
        if curve.closed && curve.points.len() >= 3 {
            let first = curve.points[0];
            let last = curve.points[curve.points.len() - 1];
            if first.distance(last) > 1e-9 {
                segments.push((last, first));
            }
        }
        for (a, b) in segments {
            let data = format!(
                "110,{},{},{},{},{},{},0,0;",
                iges_real(a.x),
                iges_real(a.y),
                iges_real(a.z),
                iges_real(b.x),
                iges_real(b.y),
                iges_real(b.z)
            );
            push_iges_entity(
                &mut directory,
                &mut parameters,
                &mut next_entry,
                &mut next_parameter,
                110,
                0,
                "LINE",
                &data,
            );
        }
    }

    // Mesh triangles as copious data (form 4: xyz triplets), edges as lines.
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let coords: Vec<String> = [ia, ib, ic]
                .iter()
                .flat_map(|&i| {
                    let p = Vec3::from_f32(mesh.positions[i]);
                    [iges_real(p.x), iges_real(p.y), iges_real(p.z)]
                })
                .collect();
            let data = format!("106,3,4,{};", coords.join(","));
            push_iges_entity(
                &mut directory,
                &mut parameters,
                &mut next_entry,
                &mut next_parameter,
                106,
                4,
                &mesh.name,
                &data,
            );
        }
        for pair in mesh.edges.chunks_exact(2) {
            let a = Vec3::from_f32(pair[0]);
            let b = Vec3::from_f32(pair[1]);
            let data = format!(
                "110,{},{},{},{},{},{},0,0;",
                iges_real(a.x),
                iges_real(a.y),
                iges_real(a.z),
                iges_real(b.x),
                iges_real(b.y),
                iges_real(b.z)
            );
            push_iges_entity(
                &mut directory,
                &mut parameters,
                &mut next_entry,
                &mut next_parameter,
                110,
                0,
                &mesh.name,
                &data,
            );
        }
    }

    let start_lines = vec!["OpenRhino-RS IGES 5.3 Export".to_string()];
    let global_values = [
        iges_hollerith(","),
        iges_hollerith(";"),
        iges_hollerith("OpenRhino-RS"),
        iges_hollerith("openrhino.igs"),
        iges_hollerith("OpenRhino-RS"),
        iges_hollerith("1.0"),
        "32".to_string(),
        "38".to_string(),
        "6".to_string(),
        "38".to_string(),
        "6".to_string(),
        iges_hollerith("OpenRhino-RS"),
        "1000.000000".to_string(),
        "11".to_string(),
        "0".to_string(),
        "1.000000".to_string(),
    ];
    let global_record = format!("{};", global_values.join(","));
    let global_chars: Vec<char> = global_record.chars().collect();
    let global_lines: Vec<String> = global_chars
        .chunks(72)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect();

    let mut out = String::new();
    for (i, line) in start_lines.iter().enumerate() {
        out.push_str(&iges_line('S', i + 1, line));
    }
    for (i, line) in global_lines.iter().enumerate() {
        out.push_str(&iges_line('G', i + 1, line));
    }
    for (i, line) in directory.iter().enumerate() {
        out.push_str(&iges_line('D', i + 1, line));
    }
    for (i, line) in parameters.iter().enumerate() {
        out.push_str(&iges_line('P', i + 1, line));
    }
    let terminate = format!(
        "S{:07}G{:07}D{:07}P{:07}",
        start_lines.len(),
        global_lines.len(),
        directory.len(),
        parameters.len()
    );
    out.push_str(&iges_line('T', 1, &terminate));
    out
}

pub fn export_iges(meshes: &[TriMesh], curves: &[Curve], path: &Path) -> Result<(), GeomError> {
    std::fs::write(path, to_iges_string(meshes, curves))?;
    Ok(())
}

// ---------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------

fn parse_iges_number(token: &str) -> Option<f64> {
    let cleaned: String = token
        .trim()
        .chars()
        .map(|c| if c == 'D' || c == 'd' { 'E' } else { c })
        .collect();
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Splits parameter data (`"110,1.0,2.0,...;"`) into numeric fields,
/// accepting Fortran `D` exponents in place of `E`.
fn entity_numbers(parameter_data: &str) -> Vec<f64> {
    parameter_data
        .trim()
        .trim_end_matches(';')
        .split(',')
        .filter_map(parse_iges_number)
        .collect()
}

fn point_at(values: &[f64], index: usize) -> Vec3 {
    let get = |offset: usize| values.get(index + offset).copied().unwrap_or(0.0);
    Vec3::new(get(0), get(1), get(2))
}

/// Groups 80-column Parameter Data (`P`) records by directory entry
/// (columns 65-72), concatenating each entity's 64-character chunks.
/// Lines without the fixed `P` column are tolerated when they look
/// like bare parameter records (`"110,...; 1P 1"`), so hand-written
/// minimal IGES files also parse.
fn collect_parameter_entities(text: &str) -> Vec<String> {
    let mut order: Vec<usize> = Vec::new();
    let mut by_entry: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut push_chunk = |entry: usize, chunk: &str, order: &mut Vec<usize>, by_entry: &mut std::collections::HashMap<usize, String>| {
        if !by_entry.contains_key(&entry) {
            order.push(entry);
        }
        by_entry.entry(entry).or_default().push_str(chunk);
    };

    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() >= 73 && chars[72] == 'P' {
            let content: String = chars[..64].iter().collect();
            let entry_text: String = chars[64..72].iter().collect();
            let entry = entry_text
                .trim()
                .parse::<usize>()
                .unwrap_or_else(|_| order.last().copied().unwrap_or(1));
            push_chunk(entry, &content, &mut order, &mut by_entry);
            continue;
        }
        if chars.len() >= 73 && "SGDT".contains(chars[72]) {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains(',') {
            continue;
        }
        if !trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        // Bare record fallback: content up to ';', entry digits before
        // the 'P' that follows it (if any).
        let (content, entry) = match trimmed.find(';') {
            Some(end) => {
                let rest = trimmed[end + 1..].trim();
                let entry = rest
                    .split('P')
                    .next()
                    .and_then(|head| {
                        let digits: String =
                            head.chars().take_while(|c| c.is_ascii_digit()).collect();
                        digits.parse::<usize>().ok()
                    })
                    .or_else(|| order.last().copied())
                    .unwrap_or(1);
                (trimmed[..=end].to_string(), entry)
            }
            None => (
                trimmed.to_string(),
                order.last().copied().unwrap_or(1),
            ),
        };
        push_chunk(entry, &content, &mut order, &mut by_entry);
    }

    order
        .into_iter()
        .filter_map(|entry| by_entry.remove(&entry))
        .collect()
}

fn iges_canonical(value: f32) -> f32 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

fn add_mesh_vertex(
    mesh: &mut TriMesh,
    seen: &mut std::collections::HashMap<[u32; 3], u32>,
    point: Vec3,
) -> u32 {
    let point = [
        iges_canonical(point.x as f32),
        iges_canonical(point.y as f32),
        iges_canonical(point.z as f32),
    ];
    let key = [point[0].to_bits(), point[1].to_bits(), point[2].to_bits()];
    if let Some(&index) = seen.get(&key) {
        return index;
    }
    let index = mesh.add_vertex(Vec3::from_f32(point));
    seen.insert(key, index);
    index
}

fn import_arc_100(values: &[f64]) -> Option<Curve> {
    if values.len() < 13 {
        return None;
    }
    let center = point_at(values, 1);
    let mut normal = point_at(values, 4).normalize();
    if normal == Vec3::zero() {
        normal = Vec3::unit_z();
    }
    let start = point_at(values, 7);
    let end = point_at(values, 10);
    let start_vec = start - center;
    let radius = start_vec.length();
    if radius <= f64::EPSILON {
        return None;
    }
    let u = start_vec.normalize();
    let mut v = normal.cross(u);
    if v.length() < 1e-12 {
        let helper = if u.x.abs() < 0.9 {
            Vec3::unit_x()
        } else {
            Vec3::unit_y()
        };
        v = normal.cross(helper.cross(normal).normalize()).normalize();
        // Re-derive u in the center plane start direction for safety.
        let _ = v;
        v = normal.cross(u);
        if v.length() < 1e-12 {
            return None;
        }
    }
    v = v.normalize();
    let full_circle = start.distance(end) < 1e-9;
    let sweep = if full_circle {
        2.0 * std::f64::consts::PI
    } else {
        let w = (end - center).normalize();
        let mut angle = u
            .cross(w)
            .dot(normal)
            .atan2(u.dot(w).clamp(-1.0, 1.0));
        if angle <= 0.0 {
            angle += 2.0 * std::f64::consts::PI;
        }
        angle
    };
    let segments = ((sweep / (std::f64::consts::PI / 16.0)).ceil() as usize)
        .clamp(8, 128);
    let count = if full_circle { segments } else { segments + 1 };
    let points: Vec<Vec3> = (0..count)
        .map(|i| {
            let angle = sweep * i as f64 / segments as f64;
            center + (u.scale(angle.cos()) + v.scale(angle.sin())).scale(radius)
        })
        .collect();
    Some(Curve {
        points,
        closed: full_circle,
        kind: if full_circle {
            crate::CurveKind::Circle
        } else {
            crate::CurveKind::Arc
        },
    })
}

fn clamped_uniform_knots(control_count: usize, degree: usize) -> Vec<f64> {
    let n = control_count;
    let p = degree;
    let mut knots = vec![0.0; n + p + 1];
    if n > p + 1 {
        for i in (p + 1)..n {
            knots[i] = (i - p) as f64 / (n - p) as f64;
        }
    }
    for slot in knots.iter_mut().skip(n) {
        *slot = 1.0;
    }
    knots
}

/// One homogeneous (x*w, y*w, z*w, w) De Boor evaluation.
fn eval_rational_bspline(
    control: &[[f64; 4]],
    knots: &[f64],
    degree: usize,
    t: f64,
) -> Vec3 {
    let n = control.len();
    if n == 0 {
        return Vec3::zero();
    }
    if n == 1 {
        return Vec3::new(control[0][0], control[0][1], control[0][2]);
    }
    let degree = degree.min(n - 1);
    let t_min = knots.get(degree).copied().unwrap_or(0.0);
    let t_max = knots.get(n).copied().unwrap_or(1.0);
    let t = t.clamp(t_min, t_max);
    let mut span = n - 1;
    for k in degree..n {
        if k + 1 < knots.len() && t < knots[k + 1] {
            span = k;
            break;
        }
    }
    if t >= t_max {
        span = n - 1;
    }
    let first = span.saturating_sub(degree);
    let mut d: Vec<[f64; 4]> = control[first..=span].to_vec();
    for r in 1..=degree {
        for i in ((first + r)..=span).rev() {
            let j = i - first;
            let denom = knots
                .get(i + degree - r + 1)
                .copied()
                .unwrap_or(0.0)
                - knots.get(i).copied().unwrap_or(0.0);
            let alpha = if denom.abs() < f64::EPSILON {
                0.0
            } else {
                (t - knots[i]) / denom
            };
            for component in 0..4 {
                d[j][component] = d[j - 1][component] * (1.0 - alpha) + d[j][component] * alpha;
            }
        }
    }
    let result = d[degree];
    if result[3].abs() > f64::EPSILON {
        Vec3::new(result[0] / result[3], result[1] / result[3], result[2] / result[3])
    } else {
        Vec3::new(result[0], result[1], result[2])
    }
}

fn import_bspline_126(values: &[f64]) -> Option<Curve> {
    // 126, K, M, PROP1..4, [weights], [knots], control points.
    if values.len() < 7 {
        return None;
    }
    let upper = values[1] as usize;
    let degree_raw = values[2] as usize;
    let control_count = upper.saturating_add(1);
    if control_count == 0 || control_count > 10_000 {
        return None;
    }
    let closed_prop = values.get(4).copied().unwrap_or(0.0) > 0.5;
    let knot_count = control_count + degree_raw + 1;
    let rest = &values[7..];

    let mut weights: Vec<f64> = vec![1.0; control_count];
    let mut knots: Vec<f64> = Vec::new();
    let mut control_points: Vec<Vec3> = Vec::new();

    let triplets = |chunk: &[f64]| -> Vec<Vec3> {
        chunk
            .chunks_exact(3)
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect()
    };

    if rest.len() == control_count + knot_count + control_count * 3 {
        weights = rest[..control_count].to_vec();
        knots = rest[control_count..control_count + knot_count].to_vec();
        control_points = triplets(&rest[control_count + knot_count..]);
    } else if rest.len() == knot_count + control_count * 3 {
        knots = rest[..knot_count].to_vec();
        control_points = triplets(&rest[knot_count..]);
    } else if rest.len() == control_count + knot_count + control_count * 4 {
        weights = rest[..control_count].to_vec();
        knots = rest[control_count..control_count + knot_count].to_vec();
        let chunk = &rest[control_count + knot_count..];
        control_points = chunk
            .chunks_exact(4)
            .map(|p| {
                if p[3].abs() > f64::EPSILON {
                    Vec3::new(p[0] / p[3], p[1] / p[3], p[2] / p[3])
                } else {
                    Vec3::new(p[0], p[1], p[2])
                }
            })
            .collect();
    } else if rest.len() >= control_count * 3 {
        // Tolerant fallback: trailing triplets are the control points.
        if rest.len() >= control_count + control_count * 3 {
            weights = rest[..control_count].to_vec();
        }
        control_points = triplets(&rest[rest.len() - control_count * 3..]);
    } else if rest.len() >= 3 {
        let points = triplets(rest);
        if points.len() >= 2 {
            return Some(Curve::from_polyline(points, closed_prop));
        }
        return None;
    } else {
        return None;
    }

    if control_points.len() != control_count || control_count < 2 {
        return None;
    }
    let degree = degree_raw.min(control_count - 1);
    let knots_valid = knots.len() == control_count + degree + 1
        && knots.windows(2).all(|w| w[0] <= w[1])
        && knots.get(control_count).copied().unwrap_or(0.0)
            > knots.get(degree).copied().unwrap_or(0.0);
    if !knots_valid {
        knots = clamped_uniform_knots(control_count, degree);
    }

    let homogeneous: Vec<[f64; 4]> = control_points
        .iter()
        .zip(weights.iter())
        .map(|(p, &w)| {
            let w = if w.is_finite() && w > 0.0 { w } else { 1.0 };
            [p.x * w, p.y * w, p.z * w, w]
        })
        .collect();

    let t_min = knots.get(degree).copied().unwrap_or(0.0);
    let t_max = knots.get(control_count).copied().unwrap_or(1.0);
    let samples = 33usize;
    let mut points: Vec<Vec3> = (0..samples)
        .map(|i| {
            let t = t_min + (t_max - t_min) * i as f64 / (samples - 1) as f64;
            eval_rational_bspline(&homogeneous, &knots, degree, t)
        })
        .collect();
    let closed = closed_prop
        || (points.len() > 1
            && points[0].distance(*points.last().unwrap_or(&points[0])) < 1e-9);
    if closed && points.len() > 1 {
        let first = points[0];
        let last = *points.last().unwrap_or(&first);
        if first.distance(last) < 1e-9 {
            points.pop();
        }
    }
    Some(Curve {
        points,
        closed,
        kind: crate::CurveKind::Nurbs,
    })
}

/// Imports an IGES file by walking its Parameter Data (`P`) records:
/// Entity 110 (Line) and Entity 100 (Circular Arc) become curves,
/// Entity 106 (Copious Data) with three points becomes a mesh
/// triangle (all such triangles aggregate into one mesh) while
/// longer copious data becomes a polyline curve, and Entity 126
/// (Rational B-Spline Curve) is sampled through rational De Boor
/// evaluation. Unknown entities are skipped, never panicked on.
/// `export_iges` output (110 lines + 106 triangles) round-trips.
pub fn import_iges(path: &Path) -> Result<(Vec<TriMesh>, Vec<Curve>), GeomError> {
    let text = std::fs::read_to_string(path)?;
    let entities = collect_parameter_entities(&text);

    let mut mesh = TriMesh::new("IGES");
    let mut seen: std::collections::HashMap<[u32; 3], u32> = std::collections::HashMap::new();
    let mut curves: Vec<Curve> = Vec::new();

    for entity in &entities {
        let values = entity_numbers(entity);
        if values.is_empty() {
            continue;
        }
        let entity_type = values[0].round() as i64;
        match entity_type {
            110 => {
                if values.len() >= 7 {
                    curves.push(Curve::line(point_at(&values, 1), point_at(&values, 4)));
                }
            }
            100 => {
                if let Some(curve) = import_arc_100(&values) {
                    curves.push(curve);
                }
            }
            106 => {
                if values.len() < 3 {
                    continue;
                }
                // Layout: 106, K (point count), form, values...
                let form = values[2].round() as i64;
                let stride = if form == 1 { 2 } else { 3 };
                let points: Vec<Vec3> = values[3..]
                    .chunks_exact(stride)
                    .map(|chunk| {
                        if stride == 2 {
                            Vec3::new(chunk[0], chunk[1], 0.0)
                        } else {
                            Vec3::new(chunk[0], chunk[1], chunk[2])
                        }
                    })
                    .collect();
                if points.len() == 3 {
                    let ia = add_mesh_vertex(&mut mesh, &mut seen, points[0]);
                    let ib = add_mesh_vertex(&mut mesh, &mut seen, points[1]);
                    let ic = add_mesh_vertex(&mut mesh, &mut seen, points[2]);
                    mesh.add_triangle_indices(ia, ib, ic);
                } else if points.len() >= 2 {
                    curves.push(Curve::from_polyline(points, false));
                }
            }
            126 => {
                if let Some(curve) = import_bspline_126(&values) {
                    curves.push(curve);
                }
            }
            _ => {}
        }
    }

    let meshes = if mesh.positions.is_empty() {
        Vec::new()
    } else {
        mesh.compute_flat_normals();
        vec![mesh]
    };
    Ok((meshes, curves))
}

#[cfg(test)]
mod iges_import_tests {
    use super::*;
    use crate::{make_box, CurveKind};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_iges_{}_{}_{}.igs",
            std::process::id(),
            stem,
            n
        ))
    }

    /// Wraps one parameter record in a minimal 80-column IGES file.
    fn iges_file(records: &[String]) -> String {
        let mut out = String::new();
        let mut p_line = |out: &mut String, seq: usize, body: &str| {
            let mut padded = body.to_string();
            while padded.chars().count() < 72 {
                padded.push(' ');
            }
            out.push_str(&format!("{}P{:>7}\n", &padded[..72.min(padded.len())], seq));
        };
        out.push_str("OpenRhino-RS test IGES                                            S       1\n");
        let mut seq = 1usize;
        for (index, record) in records.iter().enumerate() {
            let entry = index + 1;
            for chunk in record.chars().collect::<Vec<_>>().chunks(64) {
                let text: String = chunk.iter().collect();
                p_line(&mut out, seq, &format!("{text:<64}{entry:>8}"));
                seq += 1;
            }
        }
        out.push_str(&format!(
            "S       1G       0D       0P{:>7}                                         T       1\n",
            seq - 1
        ));
        out
    }

    fn write_and_import(records: &[String], stem: &str) -> (Vec<TriMesh>, Vec<Curve>) {
        let path = temp_path(stem);
        std::fs::write(&path, iges_file(records)).unwrap();
        let result = import_iges(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        result
    }

    #[test]
    fn iges_round_trip_meshes_and_curves() {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 3.0, 0.0),
        );
        mesh.add_triangle(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(2.0, 0.0, 5.0),
            Vec3::new(0.0, 3.0, 5.0),
        );
        let curves = vec![
            Curve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            Curve::from_polyline(
                vec![
                    Vec3::new(0.0, 1.0, 0.0),
                    Vec3::new(1.0, 1.0, 0.0),
                    Vec3::new(1.0, 2.0, 0.0),
                ],
                false,
            ),
        ];
        let path = temp_path("roundtrip");
        export_iges(std::slice::from_ref(&mesh), &curves, &path).unwrap();
        let (meshes, imported_curves) = import_iges(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].triangle_count(), 2);
        let bbox = meshes[0].bounding_box();
        assert!((bbox.max.x - 2.0).abs() < 1e-6, "{:?}", bbox.max);
        assert!((bbox.max.y - 3.0).abs() < 1e-6);
        assert!((bbox.max.z - 5.0).abs() < 1e-6);
        // Line curve -> 1 segment; polyline -> 2 segments.
        assert_eq!(imported_curves.len(), 3, "{imported_curves:?}");
        assert_eq!(imported_curves[0].kind, CurveKind::Line);
        assert!((imported_curves[0].points[1].x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn iges_imports_line_110_record() {
        let (meshes, curves) = write_and_import(
            &["110,0.0,0.0,0.0,3.0,4.0,0.0,0,0;".to_string()],
            "line110",
        );
        assert!(meshes.is_empty());
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].kind, CurveKind::Line);
        assert!((curves[0].length() - 5.0).abs() < 1e-6);
    }

    #[test]
    fn iges_imports_circular_arc_100() {
        // Center origin, normal +Z, start (1,0,0), end (0,1,0): quarter arc.
        let (meshes, curves) = write_and_import(
            &["100,0.0,0.0,0.0,0.0,0.0,1.0,1.0,0.0,0.0,0.0,1.0,0.0;".to_string()],
            "arc100",
        );
        assert!(meshes.is_empty());
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].kind, CurveKind::Arc);
        assert!(!curves[0].closed);
        assert!(curves[0].points.len() >= 9, "{}", curves[0].points.len());
        let first = curves[0].points[0];
        let last = *curves[0].points.last().unwrap();
        assert!(first.distance(Vec3::new(1.0, 0.0, 0.0)) < 1e-6, "{first:?}");
        assert!(last.distance(Vec3::new(0.0, 1.0, 0.0)) < 1e-6, "{last:?}");
        for p in &curves[0].points {
            assert!((p.length() - 1.0).abs() < 1e-6, "radius at {p:?}");
        }
        assert!(
            (curves[0].length() - std::f64::consts::FRAC_PI_2).abs() < 0.05,
            "arc length {}",
            curves[0].length()
        );
    }

    #[test]
    fn iges_imports_copious_data_106_triangle_and_polyline() {
        let (meshes, curves) = write_and_import(
            &[
                "106,3,4,0.0,0.0,0.0,2.0,0.0,0.0,0.0,3.0,0.0;".to_string(),
                "106,4,4,0.0,0.0,1.0,1.0,0.0,1.0,1.0,1.0,1.0,0.0,1.0,0.0;".to_string(),
            ],
            "copious106",
        );
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].triangle_count(), 1);
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].points.len(), 4);
        assert_eq!(curves[0].kind, CurveKind::Polyline);
    }

    #[test]
    fn iges_imports_rational_bspline_126() {
        // Quadratic Bezier-ish B-spline: degree 2, control points
        // (0,0,0) (1,2,0) (2,0,0), unit weights, clamped knots.
        let record = "126,2,2,0,0,0,0,1.0,1.0,1.0,0.0,0.0,0.0,1.0,1.0,1.0,\
                      0.0,0.0,0.0,1.0,2.0,0.0,2.0,0.0,0.0;"
            .replace(' ', "");
        let (meshes, curves) = write_and_import(&[record], "bspline126");
        assert!(meshes.is_empty());
        assert_eq!(curves.len(), 1, "{curves:?}");
        assert_eq!(curves[0].kind, CurveKind::Nurbs);
        assert!(curves[0].points.len() >= 16);
        let first = curves[0].points[0];
        let last = *curves[0].points.last().unwrap();
        assert!(first.distance(Vec3::zero()) < 1e-6, "{first:?}");
        assert!(last.distance(Vec3::new(2.0, 0.0, 0.0)) < 1e-6, "{last:?}");
        // Quadratic Bezier midpoint: 0.25*(0,0)+0.5*(1,2)+0.25*(2,0) = (1,1,0).
        let mid = curves[0].points[curves[0].points.len() / 2];
        assert!(mid.distance(Vec3::new(1.0, 1.0, 0.0)) < 1e-6, "mid {mid:?}");
    }

    #[test]
    fn iges_empty_and_unknown_entities_do_not_panic() {
        let path = temp_path("empty");
        std::fs::write(&path, iges_file(&[])).unwrap();
        let (meshes, curves) = import_iges(&path).unwrap();
        assert!(meshes.is_empty() && curves.is_empty());

        let (meshes, curves) = write_and_import(
            &["999,1.0,2.0,3.0;".to_string(), "not an entity record".to_string()],
            "unknown",
        );
        assert!(meshes.is_empty() && curves.is_empty());
        let _ = std::fs::remove_file(&path);

        // Zero-panic on a real export of an empty scene and a box.
        let path = temp_path("box");
        export_iges(&[make_box(1.0, 1.0, 1.0, Vec3::zero())], &[], &path).unwrap();
        let (meshes, curves) = import_iges(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].triangle_count(), 12);
        // Box edges are exported as 110 lines.
        assert!(!curves.is_empty());
    }
}
