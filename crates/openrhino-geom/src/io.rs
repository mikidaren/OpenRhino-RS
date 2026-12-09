//! STEP AP214, IGES 5.3, OBJ and ASCII STL interchange.

use crate::{Curve, CurveKind, GeomError, TriMesh, Vec3};
use std::collections::HashMap;
use std::path::Path;

/// Formats a STEP real number.
fn fmt_real(value: f64) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let text = format!("{value:.6}");
    if text == "-0.000000" {
        "0.000000".to_string()
    } else {
        text
    }
}

fn step_string(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c == '\'' {
                '\''
            } else if c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .collect();
    cleaned.replace('\'', "''")
}

struct StepBuilder {
    entities: Vec<String>,
}

impl StepBuilder {
    fn new() -> Self {
        Self {
            entities: Vec::new(),
        }
    }

    fn add(&mut self, body: String) -> usize {
        let id = self.entities.len() + 1;
        self.entities.push(format!("#{id}={body};"));
        id
    }
}

fn step_refs(ids: &[usize]) -> String {
    ids.iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn step_point(
    builder: &mut StepBuilder,
    cache: &mut HashMap<[u32; 3], usize>,
    point: [f32; 3],
) -> usize {
    let key = [point[0].to_bits(), point[1].to_bits(), point[2].to_bits()];
    if let Some(id) = cache.get(&key) {
        return *id;
    }
    let id = builder.add(format!(
        "CARTESIAN_POINT('',({},{},{}))",
        fmt_real(point[0] as f64),
        fmt_real(point[1] as f64),
        fmt_real(point[2] as f64)
    ));
    cache.insert(key, id);
    id
}

fn step_direction(builder: &mut StepBuilder, direction: Vec3) -> usize {
    builder.add(format!(
        "DIRECTION('',({},{},{}))",
        fmt_real(direction.x),
        fmt_real(direction.y),
        fmt_real(direction.z)
    ))
}

/// Serializes meshes as a STEP AP214 faceted B-rep
/// (`POLY_LOOP -> FACE_OUTER_BOUND -> ADVANCED_FACE -> CLOSED_SHELL ->
/// FACETED_BREP`) and curves as `POLYLINE` entities.
pub fn to_step_ap214_string(meshes: &[TriMesh], curves: &[Curve]) -> String {
    let mut builder = StepBuilder::new();
    let mut point_cache: HashMap<[u32; 3], usize> = HashMap::new();
    let mut brep_ids: Vec<usize> = Vec::new();

    for mesh in meshes {
        let mut face_ids: Vec<usize> = Vec::new();
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let pa = mesh.positions[ia];
            let pb = mesh.positions[ib];
            let pc = mesh.positions[ic];
            let a = Vec3::from_f32(pa);
            let b = Vec3::from_f32(pb);
            let c = Vec3::from_f32(pc);

            let ids = [
                step_point(&mut builder, &mut point_cache, pa),
                step_point(&mut builder, &mut point_cache, pb),
                step_point(&mut builder, &mut point_cache, pc),
            ];
            let loop_id = builder.add(format!("POLY_LOOP('',({}))", step_refs(&ids)));
            let bound_id = builder.add(format!("FACE_OUTER_BOUND('',#{loop_id},.T.)"));

            // Planar face surface through the triangle.
            let mut normal = (b - a).cross(c - a).normalize();
            if normal == Vec3::zero() {
                normal = Vec3::unit_z();
            }
            let x_candidate = (b - a) - normal.scale((b - a).dot(normal));
            let mut x_dir = x_candidate.normalize();
            if x_dir == Vec3::zero() {
                x_dir = if normal.y.abs() < 0.9 {
                    Vec3::unit_y().cross(normal).normalize()
                } else {
                    Vec3::unit_x().cross(normal).normalize()
                };
            }
            let normal_id = step_direction(&mut builder, normal);
            let x_id = step_direction(&mut builder, x_dir);
            let placement_id = builder.add(format!(
                "AXIS2_PLACEMENT_3D('',#{},#{normal_id},#{x_id})",
                ids[0]
            ));
            let plane_id = builder.add(format!("PLANE('',#{placement_id})"));
            let face_id = builder.add(format!("ADVANCED_FACE('',(#{bound_id}),#{plane_id},.T.)"));
            face_ids.push(face_id);
        }
        if face_ids.is_empty() {
            continue;
        }
        let shell_id = builder.add(format!("CLOSED_SHELL('',({}))", step_refs(&face_ids)));
        let name = if mesh.name.is_empty() {
            "Mesh".to_string()
        } else {
            mesh.name.clone()
        };
        let brep_id = builder.add(format!(
            "FACETED_BREP('{}',#{shell_id})",
            step_string(&name)
        ));
        brep_ids.push(brep_id);
    }

    let mut polyline_ids: Vec<usize> = Vec::new();
    for curve in curves {
        if curve.points.len() < 2 {
            continue;
        }
        let mut pts = curve.points.clone();
        if curve.closed && pts.len() >= 3 {
            let first = pts[0];
            let last = pts[pts.len() - 1];
            if first.distance(last) > 1e-9 {
                pts.push(first);
            }
        }
        let ids: Vec<usize> = pts
            .iter()
            .map(|p| step_point(&mut builder, &mut point_cache, p.to_f32()))
            .collect();
        let id = builder.add(format!("POLYLINE('',({}))", step_refs(&ids)));
        polyline_ids.push(id);
    }
    let curve_set_id = if polyline_ids.is_empty() {
        None
    } else {
        Some(builder.add(format!(
            "GEOMETRIC_CURVE_SET('',({}))",
            step_refs(&polyline_ids)
        )))
    };

    // Representation context with millimetre units (OCC/FreeCAD style).
    let origin_id = step_point(&mut builder, &mut point_cache, [0.0, 0.0, 0.0]);
    let exp_length = builder.add("DIMENSIONAL_EXPONENTS(1.0,0.0,0.0,0.0,0.0,0.0,0.0)".to_string());
    let exp_none = builder.add("DIMENSIONAL_EXPONENTS(0.0,0.0,0.0,0.0,0.0,0.0,0.0)".to_string());
    let length_unit = builder.add(format!(
        "(LENGTH_UNIT() NAMED_UNIT(#{exp_length}) SI_UNIT(.MILLI.,.METRE.))"
    ));
    let plane_angle_unit = builder.add(format!(
        "(NAMED_UNIT(#{exp_none}) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))"
    ));
    let solid_angle_unit = builder.add(format!(
        "(NAMED_UNIT(#{exp_none}) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())"
    ));
    let uncertainty = builder.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0E-7),#{length_unit},'DISTANCE_ACCURACY_VALUE','Maximum Tolerance')"
    ));
    let context_id = builder.add(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{uncertainty})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length_unit},#{plane_angle_unit},#{solid_angle_unit})) REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'))"
    ));

    let mut item_ids = vec![origin_id];
    item_ids.extend_from_slice(&brep_ids);
    if let Some(id) = curve_set_id {
        item_ids.push(id);
    }
    let shape_rep_id = builder.add(format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('',({}),#{context_id})",
        step_refs(&item_ids)
    ));

    let app_context_id =
        builder.add("APPLICATION_CONTEXT('core data for automotive design')".to_string());
    let _app_protocol_id = builder.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2020,#{app_context_id})"
    ));
    let product_context_id = builder.add(format!("PRODUCT_CONTEXT('',#{app_context_id},'design')"));
    let product_id = builder.add(format!(
        "PRODUCT('OpenRhino-RS','OpenRhino-RS','',(#{product_context_id}))"
    ));
    let formation_id = builder.add(format!(
        "PRODUCT_FORMATION_WITH_SPECIFIED_SOURCE('','',#{product_id},.MADE.)"
    ));
    let property_id = builder.add(format!("PROPERTY_DEFINITION('shape','',#{formation_id})"));
    let _shape_def_id = builder.add(format!(
        "SHAPE_DEFINITION_REPRESENTATION(#{property_id},#{shape_rep_id})"
    ));

    let mut out = String::new();
    out.push_str("ISO-10303-21;\n");
    out.push_str("HEADER;\n");
    out.push_str("FILE_DESCRIPTION(('OpenRhino-RS STEP AP214'),'2;1');\n");
    out.push_str(
        "FILE_NAME('openrhino.step','2026-12-09T00:00:00',('OpenRhino-RS'),('OpenRhino-RS'),'OpenRhino-RS','OpenRhino-RS','');\n",
    );
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 }'));\n");
    out.push_str("ENDSEC;\n");
    out.push_str("DATA;\n");
    for entity in &builder.entities {
        out.push_str(entity);
        out.push('\n');
    }
    out.push_str("ENDSEC;\n");
    out.push_str("END-ISO-10303-21;\n");
    out
}

pub fn export_step_ap214(
    meshes: &[TriMesh],
    curves: &[Curve],
    path: &Path,
) -> Result<(), GeomError> {
    std::fs::write(path, to_step_ap214_string(meshes, curves))?;
    Ok(())
}

type StepEntity = (usize, String, String);

fn parse_step_entities(content: &str) -> Vec<StepEntity> {
    let mut entities = Vec::new();
    for chunk in content.split(';') {
        let Some(eq) = chunk.find('=') else {
            continue;
        };
        let left = chunk[..eq].trim();
        let Some(id_text) = left.strip_prefix('#') else {
            continue;
        };
        let Ok(id) = id_text.trim().parse::<usize>() else {
            continue;
        };
        let body = chunk[eq + 1..].trim();
        let Some(open) = body.find('(') else {
            continue;
        };
        if open == 0 {
            continue; // complex entity instance (units/context)
        }
        let Some(close) = body.rfind(')') else {
            continue;
        };
        let name = body[..open].trim().to_string();
        if name.is_empty() {
            continue;
        }
        entities.push((id, name, body[open + 1..close].to_string()));
    }
    entities
}

fn split_step_args(args: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut chars = args.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            current.push(c);
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    current.push(chars.next().unwrap());
                } else {
                    in_string = false;
                }
            }
            continue;
        }
        match c {
            '\'' => {
                in_string = true;
                current.push(c);
            }
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() || !parts.is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn step_refs_in(text: &str) -> Vec<usize> {
    let mut refs = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            let mut digits = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_ascii_digit() {
                    digits.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            if let Ok(digits) = digits.parse::<usize>() {
                refs.push(digits);
            }
        }
    }
    refs
}

fn step_first_string(args: &[String]) -> Option<String> {
    let first = args.first()?.trim();
    if !first.starts_with('\'') {
        return None;
    }
    let inner = first
        .strip_prefix('\'')
        .unwrap_or(first)
        .strip_suffix('\'')
        .unwrap_or(first.strip_prefix('\'').unwrap_or(first));
    Some(inner.replace("''", "'"))
}

fn parse_step_point(args: &[String]) -> Option<Vec3> {
    let coords_text = args
        .get(1)?
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')');
    let mut values = Vec::new();
    for part in coords_text.split(',') {
        values.push(part.trim().parse::<f64>().ok()?);
    }
    if values.len() != 3 {
        return None;
    }
    Some(Vec3::new(values[0], values[1], values[2]))
}

fn loop_points(
    loop_ids: &[usize],
    loops: &HashMap<usize, Vec<usize>>,
    points: &HashMap<usize, Vec3>,
) -> Vec<Vec3> {
    let mut out = Vec::new();
    for loop_id in loop_ids {
        if let Some(ids) = loops.get(loop_id) {
            for id in ids {
                if let Some(p) = points.get(id) {
                    out.push(*p);
                }
            }
        }
    }
    out
}

/// Best-effort STEP reader: reconstructs meshes from
/// `FACETED_BREP`/`MANIFOLD_SOLID_BREP -> CLOSED_SHELL -> faces ->
/// FACE_OUTER_BOUND -> POLY_LOOP -> CARTESIAN_POINT` chains and curves
/// from `POLYLINE` entities.
pub fn import_step_basic(path: &Path) -> Result<(Vec<TriMesh>, Vec<Curve>), GeomError> {
    let content = std::fs::read_to_string(path)?;
    let entities = parse_step_entities(&content);

    let mut by_id: HashMap<usize, (String, Vec<String>)> = HashMap::new();
    for (id, name, args) in &entities {
        by_id.insert(*id, (name.clone(), split_step_args(args)));
    }

    let mut points: HashMap<usize, Vec3> = HashMap::new();
    let mut loops: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut bound_loop: HashMap<usize, usize> = HashMap::new();
    let mut face_bounds: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut shell_faces: HashMap<usize, Vec<usize>> = HashMap::new();

    for (id, (name, args)) in by_id.iter() {
        match name.as_str() {
            "CARTESIAN_POINT" => {
                if let Some(p) = parse_step_point(args) {
                    points.insert(*id, p);
                }
            }
            "POLY_LOOP" => {
                if let Some(list) = args.get(1) {
                    loops.insert(*id, step_refs_in(list));
                }
            }
            "FACE_OUTER_BOUND" | "FACE_BOUND" => {
                if let Some(list) = args.get(1) {
                    if let Some(loop_id) = step_refs_in(list).first() {
                        bound_loop.insert(*id, *loop_id);
                    }
                }
            }
            "ADVANCED_FACE" | "FACE_SURFACE" => {
                if let Some(list) = args.get(1) {
                    face_bounds.insert(*id, step_refs_in(list));
                }
            }
            "CLOSED_SHELL" | "OPEN_SHELL" => {
                if let Some(list) = args.get(1) {
                    shell_faces.insert(*id, step_refs_in(list));
                }
            }
            _ => {}
        }
    }

    let face_loop_ids = |face_id: usize| -> Vec<usize> {
        let mut ids = Vec::new();
        if let Some(bounds) = face_bounds.get(&face_id) {
            for bound in bounds {
                if let Some(loop_id) = bound_loop.get(bound) {
                    ids.push(*loop_id);
                }
            }
        }
        ids
    };

    let mut meshes: Vec<TriMesh> = Vec::new();
    let mut brep_found = false;
    for (id, name, raw_args) in &entities {
        if !matches!(
            name.as_str(),
            "FACETED_BREP" | "MANIFOLD_SOLID_BREP" | "ADVANCED_BREP"
        ) {
            continue;
        }
        brep_found = true;
        let args = split_step_args(raw_args);
        let shell_refs = step_refs_in(args.get(1).map(|s| s.as_str()).unwrap_or(""));
        let Some(shell_id) = shell_refs.first() else {
            continue;
        };
        let Some(faces) = shell_faces.get(shell_id) else {
            continue;
        };
        let mesh_name = step_first_string(&args)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("STEPMesh{}", meshes.len() + 1));
        let mut mesh = TriMesh::new(mesh_name);
        let mut local_loops: Vec<Vec<Vec3>> = Vec::new();
        for face_id in faces {
            for loop_id in face_loop_ids(*face_id) {
                let pts = loop_points(&[loop_id], &loops, &points);
                if pts.len() >= 3 {
                    local_loops.push(pts);
                }
            }
        }
        for pts in &local_loops {
            let base = mesh.positions.len() as u32;
            for p in pts {
                mesh.add_vertex(*p);
            }
            for i in 1..pts.len() - 1 {
                mesh.add_triangle_indices(base, base + i as u32, base + i as u32 + 1);
            }
            for (i, p) in pts.iter().enumerate() {
                mesh.add_edge(*p, pts[(i + 1) % pts.len()]);
            }
        }
        let _ = id;
        if !mesh.positions.is_empty() {
            mesh.compute_flat_normals();
            meshes.push(mesh);
        }
    }

    if !brep_found {
        // Loose POLY_LOOP entities: group everything into one mesh.
        let mut mesh = TriMesh::new("STEPMesh1");
        for (id, name, _) in &entities {
            if name != "POLY_LOOP" {
                continue;
            }
            let pts = loop_points(&[*id], &loops, &points);
            if pts.len() < 3 {
                continue;
            }
            let base = mesh.positions.len() as u32;
            for p in &pts {
                mesh.add_vertex(*p);
            }
            for i in 1..pts.len() - 1 {
                mesh.add_triangle_indices(base, base + i as u32, base + i as u32 + 1);
            }
            for (i, p) in pts.iter().enumerate() {
                mesh.add_edge(*p, pts[(i + 1) % pts.len()]);
            }
        }
        if !mesh.positions.is_empty() {
            mesh.compute_flat_normals();
            meshes.push(mesh);
        }
    }

    let mut curves: Vec<Curve> = Vec::new();
    for (id, name, raw_args) in &entities {
        if name != "POLYLINE" {
            continue;
        }
        let _ = id;
        let args = split_step_args(raw_args);
        let Some(list) = args.get(1) else {
            continue;
        };
        let mut pts: Vec<Vec3> = Vec::new();
        for point_id in step_refs_in(list) {
            if let Some(p) = points.get(&point_id) {
                pts.push(*p);
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let mut closed = false;
        if pts.len() >= 3 && pts[0].distance(pts[pts.len() - 1]) < 1e-6 {
            closed = true;
            pts.pop();
        }
        curves.push(Curve {
            points: pts,
            closed,
            kind: CurveKind::Polyline,
        });
    }

    Ok((meshes, curves))
}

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

// ----------------------------------------------------------------- OBJ

fn obj_name(name: &str) -> String {
    let cleaned: String = name.split_whitespace().collect::<Vec<_>>().join("_");
    if cleaned.is_empty() {
        "Mesh".to_string()
    } else {
        cleaned
    }
}

/// Exports meshes as Wavefront OBJ (`o`, `v`, `vn`, `f a//a` records).
pub fn export_obj(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::from("# OpenRhino-RS OBJ Export\n");
    let mut vertex_offset = 0usize;
    let mut normal_offset = 0usize;
    for mesh in meshes {
        out.push_str(&format!("o {}\n", obj_name(&mesh.name)));
        for p in &mesh.positions {
            out.push_str(&format!(
                "v {:.6} {:.6} {:.6}\n",
                p[0] as f64, p[1] as f64, p[2] as f64
            ));
        }
        let normals: Vec<[f32; 3]> =
            if !mesh.normals.is_empty() && mesh.normals.len() == mesh.positions.len() {
                mesh.normals.clone()
            } else {
                let mut tmp = mesh.clone();
                if tmp.indices.is_empty() {
                    tmp.normals = vec![[0.0, 0.0, 1.0]; tmp.positions.len()];
                } else {
                    tmp.compute_flat_normals();
                }
                tmp.normals
            };
        for n in &normals {
            out.push_str(&format!(
                "vn {:.6} {:.6} {:.6}\n",
                n[0] as f64, n[1] as f64, n[2] as f64
            ));
        }
        for tri in mesh.indices.chunks_exact(3) {
            let valid = tri.iter().all(|&i| (i as usize) < mesh.positions.len());
            if !valid {
                continue;
            }
            let a = vertex_offset + tri[0] as usize + 1;
            let b = vertex_offset + tri[1] as usize + 1;
            let c = vertex_offset + tri[2] as usize + 1;
            let na = normal_offset + tri[0] as usize + 1;
            let nb = normal_offset + tri[1] as usize + 1;
            let nc = normal_offset + tri[2] as usize + 1;
            out.push_str(&format!("f {a}//{na} {b}//{nb} {c}//{nc}\n"));
        }
        vertex_offset += mesh.positions.len();
        normal_offset += normals.len();
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn finalize_obj_mesh(
    mesh: &mut TriMesh,
    normal_source: &[[f32; 3]],
    face_normals: &[Option<usize>],
) {
    if mesh.positions.is_empty() {
        return;
    }
    if normal_source.is_empty() {
        mesh.compute_flat_normals();
        return;
    }
    let mut normals = vec![[0.0, 0.0, 1.0]; mesh.positions.len()];
    if normal_source.len() == mesh.positions.len() {
        normals.copy_from_slice(normal_source);
    }
    for (position_index, normal_index) in mesh.indices.iter().zip(face_normals.iter()) {
        if let Some(ni) = normal_index {
            if *ni < normal_source.len() && (*position_index as usize) < normals.len() {
                normals[*position_index as usize] = normal_source[*ni];
            }
        }
    }
    mesh.normals = normals;
}

fn resolve_obj_index(index: i64, total: i64, base: i64) -> Option<usize> {
    if index == 0 {
        return None;
    }
    let global = if index > 0 { index - 1 } else { total + index };
    let local = global - base;
    if local < 0 {
        None
    } else {
        Some(local as usize)
    }
}

/// Imports Wavefront OBJ, splitting meshes on `o` records and
/// triangulating polygon faces.
pub fn import_obj(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let content = std::fs::read_to_string(path)?;
    let mut meshes: Vec<TriMesh> = Vec::new();
    let mut current = TriMesh::new("Mesh");
    let mut normal_source: Vec<[f32; 3]> = Vec::new();
    let mut face_normals: Vec<Option<usize>> = Vec::new();
    let mut total_vertices: i64 = 0;
    let mut total_normals: i64 = 0;
    let mut base_vertices: i64 = 0;
    let mut base_normals: i64 = 0;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "o" || line.starts_with("o ") {
            let name = line[1..].trim();
            let name = if name.is_empty() { "Mesh" } else { name };
            if current.positions.is_empty() {
                current.name = name.to_string();
            } else {
                finalize_obj_mesh(&mut current, &normal_source, &face_normals);
                meshes.push(current);
                base_vertices = total_vertices;
                base_normals = total_normals;
                current = TriMesh::new(name);
                normal_source.clear();
                face_normals.clear();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let values: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|token| token.parse::<f64>().ok())
                .collect();
            if values.len() >= 3 {
                current
                    .positions
                    .push([values[0] as f32, values[1] as f32, values[2] as f32]);
                total_vertices += 1;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("vn ") {
            let values: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|token| token.parse::<f64>().ok())
                .collect();
            if values.len() >= 3 {
                normal_source.push([values[0] as f32, values[1] as f32, values[2] as f32]);
                total_normals += 1;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("f ") {
            let mut corners: Vec<(usize, Option<usize>)> = Vec::new();
            let mut valid = true;
            for token in rest.split_whitespace() {
                let parts: Vec<&str> = token.split('/').collect();
                let Ok(vertex_index) = parts[0].parse::<i64>() else {
                    valid = false;
                    break;
                };
                let Some(position) = resolve_obj_index(vertex_index, total_vertices, base_vertices)
                else {
                    valid = false;
                    break;
                };
                let normal = if parts.len() >= 3 {
                    parts[2]
                        .parse::<i64>()
                        .ok()
                        .and_then(|ni| resolve_obj_index(ni, total_normals, base_normals))
                } else {
                    None
                };
                corners.push((position, normal));
            }
            if valid && corners.len() >= 3 {
                for i in 1..corners.len() - 1 {
                    for &(position, normal) in &[corners[0], corners[i], corners[i + 1]] {
                        current.indices.push(position as u32);
                        face_normals.push(normal);
                    }
                }
            }
            continue;
        }
        // vt, g, s, usemtl, mtllib and unknown records are ignored.
    }

    if !current.positions.is_empty() {
        finalize_obj_mesh(&mut current, &normal_source, &face_normals);
        meshes.push(current);
    }
    Ok(meshes)
}

// ----------------------------------------------------------------- STL

/// Exports meshes as ASCII STL with per-facet normals.
pub fn export_stl_ascii(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::from("solid openrhino\n");
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let a = Vec3::from_f32(mesh.positions[ia]);
            let b = Vec3::from_f32(mesh.positions[ib]);
            let c = Vec3::from_f32(mesh.positions[ic]);
            let mut normal = (b - a).cross(c - a).normalize();
            if normal == Vec3::zero() {
                normal = Vec3::unit_z();
            }
            out.push_str(&format!(
                "  facet normal {} {} {}\n",
                fmt_real(normal.x),
                fmt_real(normal.y),
                fmt_real(normal.z)
            ));
            out.push_str("    outer loop\n");
            for p in [a, b, c] {
                out.push_str(&format!(
                    "      vertex {} {} {}\n",
                    fmt_real(p.x),
                    fmt_real(p.y),
                    fmt_real(p.z)
                ));
            }
            out.push_str("    endloop\n");
            out.push_str("  endfacet\n");
        }
    }
    out.push_str("endsolid openrhino\n");
    std::fs::write(path, out)?;
    Ok(())
}
