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
