//! Real ISO 10303-21 STEP AP214 export of NURBS curves and B-Rep solids.
//!
//! Curves are emitted as genuine `B_SPLINE_CURVE_WITH_KNOTS` complex
//! instances (with a `RATIONAL_B_SPLINE_CURVE` component when any
//! weight differs from 1) and faces as `B_SPLINE_SURFACE_WITH_KNOTS`
//! (likewise rational when needed) inside `ADVANCED_FACE`s grouped in
//! `OPEN_SHELL`/`CLOSED_SHELL` and referenced from
//! `MANIFOLD_SURFACE_SHAPE_REPRESENTATION`s.  Cartesian points,
//! vertices and edges are deduplicated by (rounded) geometry, so
//! adjacent faces of a closed solid share `EDGE_CURVE`s.

use crate::brep::{boundary_edges, curve_is_degenerate, BrepEdge, BrepFace, BrepSolid, TrimLoop};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use tomo_geom::Vec3;
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    let mut text = format!("{value:.10}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.push('0');
        }
    }
    if text == "-0.0" {
        text = "0.0".to_string();
    }
    text
}

fn fmt9(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    format!("{value:.9}")
}

fn point_key(point: Vec3) -> String {
    format!("{} {} {}", fmt9(point.x), fmt9(point.y), fmt9(point.z))
}

fn control_point_key(point: &ControlPoint) -> String {
    format!("{} | {}", point_key(point.pos), fmt9(point.weight))
}

fn escape_literal(text: &str) -> String {
    text.replace('\'', "''")
}

fn knot_multiplicities(knots: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let mut values: Vec<f64> = Vec::new();
    let mut multiplicities: Vec<usize> = Vec::new();
    for knot in knots {
        match values.last() {
            Some(last) if (*knot - *last).abs() <= 1e-10 => {
                if let Some(count) = multiplicities.last_mut() {
                    *count += 1;
                }
            }
            _ => {
                values.push(*knot);
                multiplicities.push(1);
            }
        }
    }
    (values, multiplicities)
}

fn bool_literal(value: bool) -> &'static str {
    if value {
        ".T."
    } else {
        ".F."
    }
}

fn join_ids(ids: &[usize]) -> String {
    ids.iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn is_rational_curve(curve: &NurbsCurve) -> bool {
    curve
        .control_points
        .iter()
        .any(|point| (point.weight - 1.0).abs() > 1e-12)
}

fn is_rational_surface(surface: &NurbsSurface) -> bool {
    surface
        .control_points
        .iter()
        .any(|point| (point.weight - 1.0).abs() > 1e-12)
}

/// Face loops as edge lists, falling back to the surface boundary
/// rectangle when a caller-supplied face carries no loops.
fn face_loops(face: &BrepFace) -> Vec<Vec<BrepEdge>> {
    if !face.loops.is_empty() {
        return face.loops.iter().map(|trim| trim.edges.clone()).collect();
    }
    let edges = boundary_edges(&face.surface);
    if edges.is_empty() {
        Vec::new()
    } else {
        vec![edges]
    }
}

/// Canonical (direction-independent) form of a curve for edge sharing:
/// returns the key, whether the canonical direction is the reverse of
/// the input, and the canonical curve itself.
fn canonical_curve(curve: &NurbsCurve) -> (String, bool, NurbsCurve) {
    let forward: Vec<String> = curve
        .control_points
        .iter()
        .map(control_point_key)
        .collect();
    let reverse: Vec<String> = forward.iter().rev().cloned().collect();
    let forward_key = forward.join(";");
    let reverse_key = reverse.join(";");
    if reverse_key < forward_key {
        let mut points: Vec<ControlPoint> = curve.control_points.clone();
        points.reverse();
        let (start, end) = curve.domain();
        let sum = start + end;
        let canonical = NurbsCurve {
            degree: curve.degree,
            knots: curve.knots.iter().rev().map(|k| sum - k).collect(),
            control_points: points,
            closed: curve.closed,
        };
        (reverse_key, true, canonical)
    } else {
        (forward_key, false, curve.clone())
    }
}

struct StepBuilder {
    lines: Vec<String>,
    points: HashMap<String, usize>,
    vertices: HashMap<String, usize>,
    directions: HashMap<String, usize>,
    edges: HashMap<String, usize>,
    context: usize,
    product_context: usize,
}

impl StepBuilder {
    fn new() -> Self {
        let mut builder = StepBuilder {
            lines: Vec::new(),
            points: HashMap::new(),
            vertices: HashMap::new(),
            directions: HashMap::new(),
            edges: HashMap::new(),
            context: 0,
            product_context: 0,
        };
        let app_context = builder.push("APPLICATION_CONTEXT('mechanical design')");
        builder.product_context = builder.push(&format!(
            "PRODUCT_CONTEXT('',#{app_context},'mechanical')"
        ));
        let length_unit = builder.push(
            "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))",
        );
        let angle_unit = builder.push(
            "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))",
        );
        let solid_angle_unit =
            builder.push("(NAMED_UNIT(*)SI_UNIT($,.STERADIANS.))");
        let uncertainty = builder.push(&format!(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.001),#{length_unit},'DISTANCE_ACCURACY_VALUE','Maximum Tolerance')"
        ));
        builder.context = builder.push(&format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{uncertainty}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length_unit},#{angle_unit},#{solid_angle_unit}))REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'))"
        ));
        builder
    }

    fn push(&mut self, text: &str) -> usize {
        let id = self.lines.len() + 1;
        self.lines.push(format!("#{id}={text};"));
        id
    }

    fn point(&mut self, point: Vec3) -> usize {
        let key = point_key(point);
        if let Some(id) = self.points.get(&key) {
            return *id;
        }
        let id = self.push(&format!(
            "CARTESIAN_POINT('',({},{},{}))",
            fmt_num(point.x),
            fmt_num(point.y),
            fmt_num(point.z)
        ));
        self.points.insert(key, id);
        id
    }

    fn direction(&mut self, value: Vec3) -> usize {
        let mut unit = value.normalize();
        if unit == Vec3::zero() {
            unit = Vec3::unit_z();
        }
        let key = point_key(unit);
        if let Some(id) = self.directions.get(&key) {
            return *id;
        }
        let id = self.push(&format!(
            "DIRECTION('',({},{},{}))",
            fmt_num(unit.x),
            fmt_num(unit.y),
            fmt_num(unit.z)
        ));
        self.directions.insert(key, id);
        id
    }

    fn vertex(&mut self, point: Vec3) -> usize {
        let key = point_key(point);
        if let Some(id) = self.vertices.get(&key) {
            return *id;
        }
        let point_id = self.point(point);
        let id = self.push(&format!("VERTEX_POINT('',#{point_id})"));
        self.vertices.insert(key, id);
        id
    }

    fn placement(&mut self, origin: Vec3) -> usize {
        let origin_id = self.point(origin);
        let z_id = self.direction(Vec3::unit_z());
        let x_id = self.direction(Vec3::unit_x());
        self.push(&format!(
            "AXIS2_PLACEMENT_3D('',#{origin_id},#{z_id},#{x_id})"
        ))
    }

    fn curve_entity(&mut self, curve: &NurbsCurve) -> usize {
        let point_ids: Vec<usize> = curve
            .control_points
            .iter()
            .map(|point| self.point(point.pos))
            .collect();
        let (knot_values, multiplicities) = knot_multiplicities(&curve.knots);
        let multiplicities_text = multiplicities
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let knots_text = knot_values
            .iter()
            .map(|value| fmt_num(*value))
            .collect::<Vec<_>>()
            .join(",");
        let closed = curve.closed
            || match (
                curve.control_points.first(),
                curve.control_points.last(),
            ) {
                (Some(first), Some(last)) => {
                    first.pos.distance(last.pos) < 1e-9
                        && curve.control_points.len() > 2
                }
                _ => false,
            };
        let mut text = format!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE_WITH_KNOTS('',{},({}),.UNSPECIFIED.,{},.F.,({}),({}),.UNSPECIFIED.)",
            curve.degree,
            join_ids(&point_ids),
            bool_literal(closed),
            multiplicities_text,
            knots_text
        );
        if is_rational_curve(curve) {
            let weights = curve
                .control_points
                .iter()
                .map(|point| fmt_num(point.weight))
                .collect::<Vec<_>>()
                .join(",");
            text.push_str(&format!("RATIONAL_B_SPLINE_CURVE(({weights}))"));
        }
        text.push_str("CURVE()GEOMETRIC_CURVE())");
        self.push(&text)
    }

    fn surface_closed_u(surface: &NurbsSurface) -> bool {
        if surface.num_u < 2 || surface.num_v == 0 {
            return false;
        }
        (0..surface.num_v).all(|iv| {
            let first = surface.control_points[iv];
            let last = surface.control_points[(surface.num_u - 1) * surface.num_v + iv];
            first.pos.distance(last.pos) < 1e-9
        })
    }

    fn surface_closed_v(surface: &NurbsSurface) -> bool {
        if surface.num_v < 2 || surface.num_u == 0 {
            return false;
        }
        (0..surface.num_u).all(|iu| {
            let first = surface.control_points[iu * surface.num_v];
            let last = surface.control_points[iu * surface.num_v + surface.num_v - 1];
            first.pos.distance(last.pos) < 1e-9
        })
    }

    fn surface_entity(&mut self, surface: &NurbsSurface) -> usize {
        let mut rows: Vec<String> = Vec::with_capacity(surface.num_u);
        let mut weight_rows: Vec<String> = Vec::new();
        let rational = is_rational_surface(surface);
        for iu in 0..surface.num_u {
            let mut row_ids: Vec<usize> = Vec::with_capacity(surface.num_v);
            let mut row_weights: Vec<String> = Vec::with_capacity(surface.num_v);
            for iv in 0..surface.num_v {
                let point = &surface.control_points[iu * surface.num_v + iv];
                row_ids.push(self.point(point.pos));
                if rational {
                    row_weights.push(fmt_num(point.weight));
                }
            }
            rows.push(format!("({})", join_ids(&row_ids)));
            if rational {
                weight_rows.push(format!("({})", row_weights.join(",")));
            }
        }
        let (u_values, u_multiplicities) = knot_multiplicities(&surface.knots_u);
        let (v_values, v_multiplicities) = knot_multiplicities(&surface.knots_v);
        let format_ints = |values: &[usize]| {
            values
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let format_knots = |values: &[f64]| {
            values
                .iter()
                .map(|value| fmt_num(*value))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut text = format!(
            "(BOUNDED_SURFACE()B_SPLINE_SURFACE_WITH_KNOTS('',{},{},({}),.UNSPECIFIED.,{},{},.F.,({}),({}),({}),({}),.UNSPECIFIED.)",
            surface.degree_u,
            surface.degree_v,
            rows.join(","),
            bool_literal(Self::surface_closed_u(surface)),
            bool_literal(Self::surface_closed_v(surface)),
            format_ints(&u_multiplicities),
            format_knots(&u_values),
            format_ints(&v_multiplicities),
            format_knots(&v_values)
        );
        if rational {
            text.push_str(&format!(
                "RATIONAL_B_SPLINE_SURFACE(({}))",
                weight_rows.join(",")
            ));
        }
        text.push_str("SURFACE()GEOMETRIC_SURFACE())");
        self.push(&text)
    }

    /// Returns the shared edge entity id and whether traversing
    /// `curve` runs in the canonical (entity) direction.
    fn edge_entity(&mut self, curve: &NurbsCurve) -> (usize, bool) {
        let (key, canonical_is_reverse, canonical) = canonical_curve(curve);
        let forward = !canonical_is_reverse;
        if let Some(id) = self.edges.get(&key) {
            return (*id, forward);
        }
        let curve_id = self.curve_entity(&canonical);
        let start = canonical
            .control_points
            .first()
            .map(|point| point.pos)
            .unwrap_or_default();
        let end = canonical
            .control_points
            .last()
            .map(|point| point.pos)
            .unwrap_or_default();
        let start_vertex = self.vertex(start);
        let end_vertex = self.vertex(end);
        let id = self.push(&format!(
            "EDGE_CURVE('',#{start_vertex},#{end_vertex},#{curve_id},.T.)"
        ));
        self.edges.insert(key, id);
        (id, forward)
    }

    fn oriented_edge(&mut self, edge_id: usize, forward: bool) -> usize {
        self.push(&format!(
            "ORIENTED_EDGE('',*,*,#{edge_id},{})",
            bool_literal(forward)
        ))
    }

    fn product_for(&mut self, name: &str, representation: usize) {
        let product = self.push(&format!(
            "PRODUCT('','{}','',(#{}) )",
            escape_literal(name),
            self.product_context
        ));
        let formation = self.push(&format!(
            "PRODUCT_FORMATION('1','',#{product},.MADE.)"
        ));
        let property = self.push(&format!(
            "PROPERTY_DEFINITION('','',#{formation})"
        ));
        self.push(&format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{property},#{representation})"
        ));
    }
}

fn build_step_string(solids: &[BrepSolid], curves: &[NurbsCurve]) -> String {
    let mut builder = StepBuilder::new();

    for solid in solids {
        let mut face_ids: Vec<usize> = Vec::new();
        for face in &solid.faces {
            let surface = if face.reversed {
                face.surface.flip_normal()
            } else {
                face.surface.clone()
            };
            let surface_id = builder.surface_entity(&surface);
            let mut bound_ids: Vec<usize> = Vec::new();
            for (loop_index, edges) in face_loops(face).into_iter().enumerate() {
                let mut oriented_ids: Vec<usize> = Vec::new();
                for edge in &edges {
                    if curve_is_degenerate(&edge.curve) {
                        continue;
                    }
                    let (edge_id, forward) = builder.edge_entity(&edge.curve);
                    let traverse_forward = if edge.reversed {
                        !forward
                    } else {
                        forward
                    };
                    oriented_ids.push(builder.oriented_edge(edge_id, traverse_forward));
                }
                if oriented_ids.is_empty() {
                    continue;
                }
                let loop_id = builder.push(&format!(
                    "EDGE_LOOP('',({}))",
                    join_ids(&oriented_ids)
                ));
                let bound = if loop_index == 0 {
                    builder.push(&format!("FACE_OUTER_BOUND('',#{loop_id},.T.)"))
                } else {
                    builder.push(&format!("FACE_BOUND('',#{loop_id},.T.)"))
                };
                bound_ids.push(bound);
            }
            let face_id = builder.push(&format!(
                "ADVANCED_FACE('',({}),#{surface_id},.T.)",
                join_ids(&bound_ids)
            ));
            face_ids.push(face_id);
        }
        let shell = if solid.closed || face_ids.len() >= 4 {
            builder.push(&format!(
                "CLOSED_SHELL('',({}))",
                join_ids(&face_ids)
            ))
        } else {
            builder.push(&format!(
                "OPEN_SHELL('',({}))",
                join_ids(&face_ids)
            ))
        };
        let placement = builder.placement(Vec3::zero());
        let representation = builder.push(&format!(
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{placement},#{shell}),#{})",
            builder.context
        ));
        builder.product_for(&solid.name, representation);
    }

    let standalone: Vec<&NurbsCurve> = curves
        .iter()
        .filter(|curve| !curve.control_points.is_empty())
        .collect();
    if !standalone.is_empty() {
        let curve_ids: Vec<usize> = standalone
            .iter()
            .map(|curve| builder.curve_entity(curve))
            .collect();
        let set_id = builder.push(&format!(
            "GEOMETRIC_CURVE_SET('',({}))",
            join_ids(&curve_ids)
        ));
        let placement = builder.placement(Vec3::zero());
        let representation = builder.push(&format!(
            "SHAPE_REPRESENTATION('',(#{placement},#{set_id}),#{})",
            builder.context
        ));
        builder.product_for("Curves", representation);
    }

    let mut output = String::new();
    output.push_str("ISO-10303-21;\n");
    output.push_str("HEADER;\n");
    output.push_str("FILE_DESCRIPTION(('TOMO3D NURBS B-Rep'),'2;1');\n");
    output.push_str(
        "FILE_NAME('tomo_nurbs.step','2026-12-10T00:00:00',('TOMO3D'),('TOMO3D'),'TOMO3D','TOMO3D','');\n",
    );
    output.push_str(
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n",
    );
    output.push_str("ENDSEC;\n");
    output.push_str("DATA;\n");
    for line in &builder.lines {
        output.push_str(line);
        output.push('\n');
    }
    output.push_str("ENDSEC;\n");
    output.push_str("END-ISO-10303-21;\n");
    output
}

/// Serialises solids and standalone curves as a STEP AP214 file.
pub fn to_step_nurbs_string(solids: &[BrepSolid], curves: &[NurbsCurve]) -> String {
    build_step_string(solids, curves)
}

/// Writes [`to_step_nurbs_string`] to `path`.
pub fn export_brep_step_nurbs(
    solids: &[BrepSolid],
    curves: &[NurbsCurve],
    path: &Path,
) -> NurbsResult<()> {
    std::fs::write(path, to_step_nurbs_string(solids, curves))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// ISO 10303-21 STEP AP214 NURBS import
// ---------------------------------------------------------------------------

/// Exact NURBS entities recovered from a STEP AP214 file.
#[derive(Debug, Clone, Default)]
pub struct StepNurbsImport {
    /// B-Rep solids assembled from `CLOSED_SHELL` / `OPEN_SHELL` groups.
    pub solids: Vec<BrepSolid>,
    /// Every parsed `B_SPLINE_SURFACE_WITH_KNOTS` (rational when weighted).
    pub surfaces: Vec<NurbsSurface>,
    /// Every parsed `B_SPLINE_CURVE_WITH_KNOTS` (rational when weighted).
    pub curves: Vec<NurbsCurve>,
}

/// Splits STEP statements on `;` outside strings and `/* */` comments.
fn step_statements(text: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut in_comment = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_comment {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_comment = false;
            }
            continue;
        }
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
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                in_comment = true;
            }
            ';' => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    statements.push(trimmed.to_string());
                }
                current.clear();
            }
            _ => current.push(c),
        }
    }
    statements
}

/// Maps entity id -> body text (the part after `=`).
fn step_entities(text: &str) -> HashMap<usize, String> {
    let mut entities = HashMap::new();
    for statement in step_statements(text) {
        let Some(rest) = statement.strip_prefix('#') else {
            continue;
        };
        let Some((id_text, body)) = rest.split_once('=') else {
            continue;
        };
        if let Ok(id) = id_text.trim().parse::<usize>() {
            entities.insert(id, body.trim().to_string());
        }
    }
    entities
}

fn sorted_ids(entities: &HashMap<usize, String>) -> Vec<usize> {
    let mut ids: Vec<usize> = entities.keys().copied().collect();
    ids.sort_unstable();
    ids
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut chars = text.chars().peekable();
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

/// First `(` after `start` that is outside a STEP string literal.
fn find_open_paren(text: &str, start: usize) -> Option<usize> {
    let mut in_string = false;
    let mut chars = text
        .char_indices()
        .skip_while(|(index, _)| *index < start)
        .peekable();
    while let Some((index, c)) = chars.next() {
        if in_string {
            if c == '\'' {
                if chars.peek().map(|(_, next)| *next) == Some('\'') {
                    chars.next();
                } else {
                    in_string = false;
                }
            }
            continue;
        }
        match c {
            '\'' => in_string = true,
            '(' => return Some(index),
            _ => {}
        }
    }
    None
}

fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let rest = &text[open..];
    let mut depth = 0i32;
    let mut in_string = false;
    let mut chars = rest.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        if in_string {
            if c == '\'' {
                if chars.peek().map(|(_, next)| *next) == Some('\'') {
                    chars.next();
                } else {
                    in_string = false;
                }
            }
            continue;
        }
        match c {
            '\'' => in_string = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// Argument list of `keyword(...)` inside a (possibly complex) entity body.
fn step_keyword_args(body: &str, keyword: &str) -> Option<Vec<String>> {
    let start = body.find(keyword)? + keyword.len();
    let open = find_open_paren(body, start)?;
    let close = matching_paren(body, open)?;
    Some(split_top_level(&body[open + 1..close]))
}

fn strip_outer_parens(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('(') && trimmed.ends_with(')') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn parse_f64_list(text: &str) -> Option<Vec<f64>> {
    let inner = strip_outer_parens(text);
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok())
        .collect()
}

fn parse_usize_list(text: &str) -> Option<Vec<usize>> {
    let inner = strip_outer_parens(text);
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<usize>().ok())
        .collect()
}

fn expand_knots(multiplicities: &[usize], values: &[f64]) -> Option<Vec<f64>> {
    if multiplicities.len() != values.len() {
        return None;
    }
    let mut knots = Vec::new();
    for (&count, &value) in multiplicities.iter().zip(values.iter()) {
        for _ in 0..count {
            knots.push(value);
        }
    }
    Some(knots)
}

fn ref_ids(text: &str) -> Vec<usize> {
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
            if let Ok(id) = digits.parse::<usize>() {
                refs.push(id);
            }
        }
    }
    refs
}

fn step_bool(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case(".T.")
}

fn parse_step_string(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let inner = trimmed.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("''", "'"))
}

fn parse_cartesian_point(body: &str) -> Option<Vec3> {
    let args = step_keyword_args(body, "CARTESIAN_POINT")?;
    let coords = strip_outer_parens(args.get(1)?);
    let values: Vec<f64> = coords
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();
    match values.len() {
        0 => None,
        1 => Some(Vec3::new(values[0], 0.0, 0.0)),
        2 => Some(Vec3::new(values[0], values[1], 0.0)),
        _ => Some(Vec3::new(values[0], values[1], values[2])),
    }
}

fn parse_nurbs_curve(body: &str, points: &HashMap<usize, Vec3>) -> Option<NurbsCurve> {
    let args = step_keyword_args(body, "B_SPLINE_CURVE_WITH_KNOTS")?;
    if args.len() < 8 {
        return None;
    }
    let degree: usize = args[1].trim().parse().ok()?;
    let point_ids = ref_ids(&args[2]);
    let closed = step_bool(&args[4]);
    let knots = expand_knots(&parse_usize_list(&args[6])?, &parse_f64_list(&args[7])?)?;
    let weights = match step_keyword_args(body, "RATIONAL_B_SPLINE_CURVE") {
        Some(weight_args) => parse_f64_list(weight_args.first()?)?,
        None => Vec::new(),
    };
    if !weights.is_empty() && weights.len() != point_ids.len() {
        return None;
    }
    let mut control_points = Vec::with_capacity(point_ids.len());
    for (index, id) in point_ids.iter().enumerate() {
        let pos = *points.get(id)?;
        let weight = weights.get(index).copied().unwrap_or(1.0);
        control_points.push(ControlPoint::new(pos, weight));
    }
    NurbsCurve::new(degree, knots, control_points, closed).ok()
}

fn parse_weight_rows(body: &str) -> Option<Vec<Vec<f64>>> {
    let args = step_keyword_args(body, "RATIONAL_B_SPLINE_SURFACE")?;
    let outer = strip_outer_parens(args.first()?);
    split_top_level(outer)
        .iter()
        .map(|row| parse_f64_list(row))
        .collect()
}

fn parse_nurbs_surface(body: &str, points: &HashMap<usize, Vec3>) -> Option<NurbsSurface> {
    let args = step_keyword_args(body, "B_SPLINE_SURFACE_WITH_KNOTS")?;
    if args.len() < 12 {
        return None;
    }
    let degree_u: usize = args[1].trim().parse().ok()?;
    let degree_v: usize = args[2].trim().parse().ok()?;
    let row_groups = split_top_level(strip_outer_parens(&args[3]));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for group in &row_groups {
        rows.push(ref_ids(group));
    }
    let num_u = rows.len();
    let num_v = rows.first().map(|row| row.len()).unwrap_or(0);
    if num_u == 0 || num_v == 0 || rows.iter().any(|row| row.len() != num_v) {
        return None;
    }
    let knots_u = expand_knots(&parse_usize_list(&args[8])?, &parse_f64_list(&args[9])?)?;
    let knots_v = expand_knots(&parse_usize_list(&args[10])?, &parse_f64_list(&args[11])?)?;
    let weights = parse_weight_rows(body).unwrap_or_default();
    if !weights.is_empty()
        && (weights.len() != num_u || weights.iter().any(|row| row.len() != num_v))
    {
        return None;
    }
    let mut control_points = Vec::with_capacity(num_u * num_v);
    for (iu, row) in rows.iter().enumerate() {
        for (iv, id) in row.iter().enumerate() {
            let pos = *points.get(id)?;
            let weight = weights
                .get(iu)
                .and_then(|weight_row| weight_row.get(iv))
                .copied()
                .unwrap_or(1.0);
            control_points.push(ControlPoint::new(pos, weight));
        }
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u,
        knots_v,
        num_u,
        num_v,
        control_points,
    )
    .ok()
}

fn parse_oriented_edge(
    entities: &HashMap<usize, String>,
    id: usize,
) -> Option<(usize, bool)> {
    let body = entities.get(&id)?;
    if body.starts_with("ORIENTED_EDGE") {
        let args = step_keyword_args(body, "ORIENTED_EDGE")?;
        let edge_id = ref_ids(args.get(3)?).first().copied()?;
        let orientation = args.get(4).map(|text| step_bool(text)).unwrap_or(true);
        Some((edge_id, orientation))
    } else if body.starts_with("EDGE_CURVE") {
        Some((id, true))
    } else {
        None
    }
}

fn parse_edge_curve(
    entities: &HashMap<usize, String>,
    id: usize,
) -> Option<(usize, bool)> {
    let body = entities.get(&id)?;
    if !body.starts_with("EDGE_CURVE") {
        return None;
    }
    let args = step_keyword_args(body, "EDGE_CURVE")?;
    let curve_id = ref_ids(args.get(3)?).first().copied()?;
    let same_sense = args.get(4).map(|text| step_bool(text)).unwrap_or(true);
    Some((curve_id, same_sense))
}

fn parse_trim_loop(
    entities: &HashMap<usize, String>,
    curves: &HashMap<usize, NurbsCurve>,
    loop_id: usize,
) -> Option<TrimLoop> {
    let body = entities.get(&loop_id)?;
    let args = step_keyword_args(body, "EDGE_LOOP")?;
    let mut edges = Vec::new();
    for oriented_id in ref_ids(args.get(1)?) {
        let Some((edge_id, orientation)) = parse_oriented_edge(entities, oriented_id) else {
            continue;
        };
        let Some((curve_id, same_sense)) = parse_edge_curve(entities, edge_id) else {
            continue;
        };
        let Some(curve) = curves.get(&curve_id) else {
            continue;
        };
        edges.push(BrepEdge {
            curve: curve.clone(),
            reversed: orientation != same_sense,
        });
    }
    if edges.is_empty() {
        None
    } else {
        Some(TrimLoop { edges, closed: true })
    }
}

fn parse_bound_loop(entities: &HashMap<usize, String>, bound_id: usize) -> Option<usize> {
    let body = entities.get(&bound_id)?;
    let keyword = if body.starts_with("FACE_OUTER_BOUND") {
        "FACE_OUTER_BOUND"
    } else if body.starts_with("FACE_BOUND") {
        "FACE_BOUND"
    } else {
        return None;
    };
    let args = step_keyword_args(body, keyword)?;
    ref_ids(args.get(1)?).first().copied()
}

fn parse_advanced_face(
    entities: &HashMap<usize, String>,
    curves: &HashMap<usize, NurbsCurve>,
    face_id: usize,
) -> Option<(usize, bool, Vec<TrimLoop>)> {
    let body = entities.get(&face_id)?;
    let args = step_keyword_args(body, "ADVANCED_FACE")?;
    let surface_id = ref_ids(args.get(2)?).first().copied()?;
    let same_sense = args.get(3).map(|text| step_bool(text)).unwrap_or(true);
    let mut loops = Vec::new();
    for bound_id in ref_ids(args.get(1)?) {
        if let Some(loop_id) = parse_bound_loop(entities, bound_id) {
            if let Some(trim) = parse_trim_loop(entities, curves, loop_id) {
                loops.push(trim);
            }
        }
    }
    Some((surface_id, same_sense, loops))
}

fn shell_faces(
    entities: &HashMap<usize, String>,
    shell_id: usize,
) -> Option<(bool, Vec<usize>)> {
    let body = entities.get(&shell_id)?;
    let (closed, keyword) = if body.starts_with("CLOSED_SHELL") {
        (true, "CLOSED_SHELL")
    } else if body.starts_with("OPEN_SHELL") {
        (false, "OPEN_SHELL")
    } else {
        return None;
    };
    let args = step_keyword_args(body, keyword)?;
    Some((closed, ref_ids(args.get(1)?)))
}

/// Shell entity id -> product name, following
/// `SHAPE_DEFINITION_REPRESENTATION` -> `PROPERTY_DEFINITION` ->
/// `PRODUCT_FORMATION` -> `PRODUCT`.
fn step_shell_names(entities: &HashMap<usize, String>) -> HashMap<usize, String> {
    let ids = sorted_ids(entities);
    let mut products: HashMap<usize, String> = HashMap::new();
    let mut formations: HashMap<usize, usize> = HashMap::new();
    let mut properties: HashMap<usize, usize> = HashMap::new();
    let mut representations: HashMap<usize, usize> = HashMap::new();
    for &id in &ids {
        let Some(body) = entities.get(&id) else {
            continue;
        };
        if body.starts_with("PRODUCT(") {
            if let Some(args) = step_keyword_args(body, "PRODUCT") {
                if let Some(name) = args.get(1).and_then(|text| parse_step_string(text)) {
                    products.insert(id, name);
                }
            }
        } else if body.starts_with("PRODUCT_FORMATION(") {
            if let Some(args) = step_keyword_args(body, "PRODUCT_FORMATION") {
                if let Some(product_id) = args.get(2).and_then(|text| ref_ids(text).first().copied()) {
                    formations.insert(id, product_id);
                }
            }
        } else if body.starts_with("PROPERTY_DEFINITION(") {
            if let Some(args) = step_keyword_args(body, "PROPERTY_DEFINITION") {
                if let Some(formation_id) = args.get(2).and_then(|text| ref_ids(text).first().copied()) {
                    properties.insert(id, formation_id);
                }
            }
        } else if body.starts_with("SHAPE_DEFINITION_REPRESENTATION(") {
            if let Some(args) = step_keyword_args(body, "SHAPE_DEFINITION_REPRESENTATION") {
                if let (Some(property_id), Some(representation_id)) = (
                    args.first().and_then(|text| ref_ids(text).first().copied()),
                    args.get(1).and_then(|text| ref_ids(text).first().copied()),
                ) {
                    representations.insert(representation_id, property_id);
                }
            }
        }
    }
    let mut names = HashMap::new();
    for &representation_id in &ids {
        let Some(property_id) = representations.get(&representation_id) else {
            continue;
        };
        let Some(formation_id) = properties.get(property_id) else {
            continue;
        };
        let Some(product_id) = formations.get(formation_id) else {
            continue;
        };
        let Some(name) = products.get(product_id) else {
            continue;
        };
        let Some(body) = entities.get(&representation_id) else {
            continue;
        };
        for reference in ref_ids(body) {
            if let Some(target) = entities.get(&reference) {
                if target.starts_with("CLOSED_SHELL") || target.starts_with("OPEN_SHELL") {
                    names.insert(reference, name.clone());
                }
            }
        }
    }
    names
}

/// Parses ISO 10303-21 STEP AP214 text into exact NURBS solids,
/// surfaces and curves.  Tolerates unknown entities: anything that is
/// not a supported NURBS entity is skipped.
pub fn parse_step_nurbs_string(text: &str) -> NurbsResult<StepNurbsImport> {
    if !text.contains("DATA;") && !text.contains("DATA ;") {
        return Err(NurbsError::Invalid(
            "STEP text has no DATA section".to_string(),
        ));
    }
    let entities = step_entities(text);
    let ids = sorted_ids(&entities);

    let mut points: HashMap<usize, Vec3> = HashMap::new();
    for &id in &ids {
        if let Some(body) = entities.get(&id) {
            if body.starts_with("CARTESIAN_POINT") {
                if let Some(point) = parse_cartesian_point(body) {
                    points.insert(id, point);
                }
            }
        }
    }

    let mut curves_by_id: HashMap<usize, NurbsCurve> = HashMap::new();
    let mut curves: Vec<NurbsCurve> = Vec::new();
    for &id in &ids {
        let Some(body) = entities.get(&id) else {
            continue;
        };
        if body.contains("B_SPLINE_CURVE_WITH_KNOTS") {
            if let Some(curve) = parse_nurbs_curve(body, &points) {
                curves_by_id.insert(id, curve.clone());
                curves.push(curve);
            }
        }
    }

    let mut surfaces_by_id: HashMap<usize, NurbsSurface> = HashMap::new();
    let mut surfaces: Vec<NurbsSurface> = Vec::new();
    for &id in &ids {
        let Some(body) = entities.get(&id) else {
            continue;
        };
        if body.contains("B_SPLINE_SURFACE_WITH_KNOTS") {
            if let Some(surface) = parse_nurbs_surface(body, &points) {
                surfaces_by_id.insert(id, surface.clone());
                surfaces.push(surface);
            }
        }
    }

    let face_ids: Vec<usize> = ids
        .iter()
        .copied()
        .filter(|id| {
            entities
                .get(id)
                .map(|body| body.starts_with("ADVANCED_FACE"))
                .unwrap_or(false)
        })
        .collect();
    let shell_names = step_shell_names(&entities);
    let mut used_faces: HashSet<usize> = HashSet::new();
    let mut solids: Vec<BrepSolid> = Vec::new();
    for &shell_id in &ids {
        let Some((closed, shell_face_ids)) = shell_faces(&entities, shell_id) else {
            continue;
        };
        let mut faces = Vec::new();
        for face_id in shell_face_ids {
            let Some((surface_id, same_sense, loops)) =
                parse_advanced_face(&entities, &curves_by_id, face_id)
            else {
                continue;
            };
            let Some(surface) = surfaces_by_id.get(&surface_id) else {
                continue;
            };
            used_faces.insert(face_id);
            faces.push(BrepFace {
                surface: surface.clone(),
                loops,
                reversed: !same_sense,
                uv_loops: Vec::new(),
            });
        }
        if faces.is_empty() {
            continue;
        }
        let name = shell_names
            .get(&shell_id)
            .cloned()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("STEP Solid {}", solids.len() + 1));
        solids.push(BrepSolid {
            name,
            faces,
            closed,
        });
    }

    // Faces outside any shell still form one open solid.
    let mut loose_faces = Vec::new();
    for &face_id in &face_ids {
        if used_faces.contains(&face_id) {
            continue;
        }
        let Some((surface_id, same_sense, loops)) =
            parse_advanced_face(&entities, &curves_by_id, face_id)
        else {
            continue;
        };
        let Some(surface) = surfaces_by_id.get(&surface_id) else {
            continue;
        };
        loose_faces.push(BrepFace {
            surface: surface.clone(),
            loops,
            reversed: !same_sense,
            uv_loops: Vec::new(),
        });
    }
    if !loose_faces.is_empty() {
        solids.push(BrepSolid {
            name: format!("STEP Solid {}", solids.len() + 1),
            faces: loose_faces,
            closed: false,
        });
    }

    Ok(StepNurbsImport {
        solids,
        surfaces,
        curves,
    })
}

/// Reads and parses a STEP AP214 file at `path`.
pub fn import_step_nurbs(path: &Path) -> NurbsResult<StepNurbsImport> {
    let text = std::fs::read_to_string(path)?;
    parse_step_nurbs_string(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::BrepSolid;
    use crate::curve::NurbsCurve;
    use tomo_geom::Plane;

    fn manual_line(a: Vec3, b: Vec3) -> NurbsCurve {
        NurbsCurve {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            control_points: vec![
                ControlPoint { pos: a, weight: 1.0 },
                ControlPoint { pos: b, weight: 1.0 },
            ],
            closed: false,
        }
    }

    #[test]
    fn box_step_contains_advanced_brep_structure() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        let text = to_step_nurbs_string(&[solid], &[]);
        assert!(text.starts_with("ISO-10303-21;"));
        assert!(text.contains("AUTOMOTIVE_DESIGN"));
        for needle in [
            "B_SPLINE_SURFACE_WITH_KNOTS",
            "ADVANCED_FACE",
            "CLOSED_SHELL",
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            "FACE_OUTER_BOUND",
            "EDGE_LOOP",
            "EDGE_CURVE",
            "END-ISO-10303-21;",
        ] {
            assert!(text.contains(needle), "missing {needle}");
        }
        // Six planar faces share the twelve box edges.
        assert_eq!(text.matches("EDGE_CURVE").count(), 12);
        assert_eq!(text.matches("ADVANCED_FACE").count(), 6);
        // Planar box faces are non-rational.
        assert!(!text.contains("RATIONAL_B_SPLINE_SURFACE"));
        assert!(!text.contains("#0"));
    }

    #[test]
    fn rational_surfaces_and_curves_are_emitted() {
        let cylinder = BrepSolid::cylinder(Vec3::zero(), 2.0, 3.0);
        let sphere = BrepSolid::sphere(Vec3::new(5.0, 0.0, 0.0), 1.0);
        let line = manual_line(Vec3::zero(), Vec3::new(1.0, 2.0, 3.0));
        let text = to_step_nurbs_string(&[cylinder, sphere], &[line]);
        assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
        assert!(text.contains("RATIONAL_B_SPLINE_SURFACE"));
        assert!(text.contains("B_SPLINE_CURVE_WITH_KNOTS"));
        assert!(text.contains("GEOMETRIC_CURVE_SET"));
        assert_eq!(text.matches("MANIFOLD_SURFACE_SHAPE_REPRESENTATION").count(), 2);
    }

    #[test]
    fn open_shell_for_single_surface() {
        let solid =
            BrepSolid::from_surface(NurbsSurface::plane(
                tomo_geom::Plane::xy(),
                1.0,
                1.0,
            ), "Sheet");
        let text = to_step_nurbs_string(&[solid], &[]);
        assert!(text.contains("OPEN_SHELL"));
        assert!(!text.contains("CLOSED_SHELL"));
    }

    #[test]
    fn empty_input_is_a_valid_empty_file() {
        let text = to_step_nurbs_string(&[], &[]);
        assert!(text.starts_with("ISO-10303-21;"));
        assert!(text.contains("DATA;"));
        assert!(text.ends_with("END-ISO-10303-21;\n"));
        assert!(!text.contains("ADVANCED_FACE"));
    }

    #[test]
    fn export_writes_the_same_string() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 1.0, 1.0, 1.0);
        let line = manual_line(Vec3::zero(), Vec3::unit_x());
        let path = std::env::temp_dir().join(format!(
            "tomo_nurbs_step_test_{}.step",
            std::process::id()
        ));
        export_brep_step_nurbs(&[solid.clone()], &[line], &path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(written, to_step_nurbs_string(&[solid], &[manual_line(Vec3::zero(), Vec3::unit_x())]));
        assert!(written.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
    }

    #[test]
    fn export_trimmed_holed_shell_step() {
        use crate::brep::BrepFace;
        use tomo_geom::Plane;

        let outer = NurbsCurve::circle(Plane::xy(), 2.0);
        let hole_plane = Plane::from_origin_normal(Vec3::new(0.5, 0.0, 0.0), Vec3::unit_z());
        let hole = NurbsCurve::circle(hole_plane, 0.5);
        let face = BrepFace::planar_trimmed(&outer, &[hole], 32).expect("trimmed face");
        let shell =
            BrepSolid::offset_trimmed_shell(&face, 0.25, "Trimmed Holed Shell").expect("shell");

        let text = to_step_nurbs_string(&[shell], &[]);
        assert!(text.starts_with("ISO-10303-21;"));
        assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
        assert!(text.contains("ADVANCED_FACE"));
        assert!(text.contains("FACE_OUTER_BOUND"));
        assert!(text.contains("FACE_BOUND"));
        assert_eq!(
            text.matches("FACETED_BREP").count(),
            0,
            "trimmed holed shell must stay exact NURBS"
        );
        assert!(text.ends_with("END-ISO-10303-21;\n"));
    }

    #[test]
    fn entity_ids_are_sequential_and_unique() {
        let solid = BrepSolid::cylinder(Vec3::zero(), 1.0, 2.0);
        let text = to_step_nurbs_string(&[solid], &[]);
        let mut seen = std::collections::HashSet::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix('#') {
                let id: usize = rest
                    .split('=')
                    .next()
                    .unwrap()
                    .trim()
                    .parse()
                    .expect("entity id parses");
                assert!(seen.insert(id), "duplicate entity id {id}");
            }
        }
        let max_id = *seen.iter().max().unwrap();
        assert_eq!(seen.len(), max_id);
        assert_eq!(*seen.iter().min().unwrap(), 1);
    }

    // --- STEP NURBS import round-trips --------------------------------

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-8 * (1.0 + a.abs().max(b.abs()))
    }

    fn assert_curve_close(original: &NurbsCurve, imported: &NurbsCurve) {
        assert_eq!(original.degree, imported.degree);
        assert_eq!(original.closed, imported.closed);
        assert_eq!(original.knots.len(), imported.knots.len());
        for (a, b) in original.knots.iter().zip(imported.knots.iter()) {
            assert!(approx_eq(*a, *b), "knot {a} != {b}");
        }
        assert_eq!(original.control_points.len(), imported.control_points.len());
        for (a, b) in original
            .control_points
            .iter()
            .zip(imported.control_points.iter())
        {
            assert!(approx_eq(a.pos.x, b.pos.x), "x {} != {}", a.pos.x, b.pos.x);
            assert!(approx_eq(a.pos.y, b.pos.y), "y {} != {}", a.pos.y, b.pos.y);
            assert!(approx_eq(a.pos.z, b.pos.z), "z {} != {}", a.pos.z, b.pos.z);
            assert!(
                approx_eq(a.weight, b.weight),
                "weight {} != {}",
                a.weight,
                b.weight
            );
        }
    }

    fn assert_surface_close(original: &NurbsSurface, imported: &NurbsSurface) {
        assert_eq!(original.degree_u, imported.degree_u);
        assert_eq!(original.degree_v, imported.degree_v);
        assert_eq!(original.num_u, imported.num_u);
        assert_eq!(original.num_v, imported.num_v);
        assert_eq!(original.knots_u.len(), imported.knots_u.len());
        assert_eq!(original.knots_v.len(), imported.knots_v.len());
        for (a, b) in original.knots_u.iter().zip(imported.knots_u.iter()) {
            assert!(approx_eq(*a, *b), "u knot {a} != {b}");
        }
        for (a, b) in original.knots_v.iter().zip(imported.knots_v.iter()) {
            assert!(approx_eq(*a, *b), "v knot {a} != {b}");
        }
        for (a, b) in original
            .control_points
            .iter()
            .zip(imported.control_points.iter())
        {
            assert!(approx_eq(a.pos.x, b.pos.x));
            assert!(approx_eq(a.pos.y, b.pos.y));
            assert!(approx_eq(a.pos.z, b.pos.z));
            assert!(approx_eq(a.weight, b.weight));
        }
    }

    fn unique_temp_path(stem: &str) -> std::path::PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "tomo_nurbs_import_{}_{}_{}.step",
            std::process::id(),
            stem,
            stamp
        ))
    }

    #[test]
    fn import_non_rational_cubic_curve_roundtrips() {
        let curve = NurbsCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                ControlPoint::unweighted(Vec3::new(0.0, 0.0, 0.0)),
                ControlPoint::unweighted(Vec3::new(1.0, 2.0, 0.0)),
                ControlPoint::unweighted(Vec3::new(3.0, 2.0, 0.0)),
                ControlPoint::unweighted(Vec3::new(4.0, 0.0, 1.0)),
            ],
            false,
        )
        .unwrap();
        let text = to_step_nurbs_string(&[], std::slice::from_ref(&curve));
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.curves.len(), 1);
        assert!(imported.solids.is_empty());
        assert!(imported.surfaces.is_empty());
        assert_curve_close(&curve, &imported.curves[0]);
    }

    #[test]
    fn import_rational_circle_curve_roundtrips() {
        let curve = NurbsCurve::circle(Plane::xy(), 2.0);
        assert!(curve
            .control_points
            .iter()
            .any(|point| (point.weight - 1.0).abs() > 1e-9));
        let text = to_step_nurbs_string(&[], std::slice::from_ref(&curve));
        assert!(text.contains("RATIONAL_B_SPLINE_CURVE"));
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.curves.len(), 1);
        assert_curve_close(&curve, &imported.curves[0]);
    }

    #[test]
    fn natural_boundary_independent_weighted_archive_matches_step_byte_for_byte() {
        use crate::brep::v2::{migrate::migrate_solid_json, BodyId, Surface3D};

        // Legacy archive payload without trim records, constructed independently
        // of the natural-boundary helper. The opposite, asymmetric 3-by-2 axes
        // exercise preserved knot domains, weight order and reversed uses.
        let archive = r#"{
            "name": "Weighted Legacy Sheet", "closed": false, "faces": [{
                "surface": {
                    "degree_u": 2, "degree_v": 1,
                    "knots_u": [2, 2, 2, 5, 5, 5], "knots_v": [-3, -3, 1, 1],
                    "num_u": 3, "num_v": 2,
                    "control_points": [
                        {"pos":{"x":0,"y":0,"z":0},"weight":1},
                        {"pos":{"x":0,"y":2,"z":0},"weight":0.75},
                        {"pos":{"x":2,"y":0,"z":1},"weight":1.25},
                        {"pos":{"x":2,"y":2,"z":2},"weight":0.625},
                        {"pos":{"x":4,"y":0,"z":0},"weight":1.5},
                        {"pos":{"x":4,"y":2,"z":1},"weight":1}
                    ]
                },
                "loops": [], "reversed": false
            }]
        }"#;
        let fallback: BrepSolid = serde_json::from_str(archive).unwrap();
        let surface = &fallback.faces[0].surface;
        let edge = |degree, knots, ids: &[usize], reversed| {
            BrepEdge::new(
                NurbsCurve {
                    degree,
                    knots,
                    control_points: ids.iter().map(|&i| surface.control_points[i]).collect(),
                    closed: false,
                },
                reversed,
            )
        };
        let u = || vec![2., 2., 2., 5., 5., 5.];
        let v = || vec![-3., -3., 1., 1.];
        let expected = vec![
            edge(2, u(), &[0, 2, 4], false),
            edge(1, v(), &[4, 5], false),
            edge(2, u(), &[1, 3, 5], true),
            edge(1, v(), &[0, 1], true),
        ];
        assert_eq!(BrepFace::new(surface.clone()).loops[0].edges, expected);
        assert_eq!(face_loops(&fallback.faces[0]), vec![expected.clone()]);

        let mut authored = fallback.clone();
        authored.faces[0].loops = vec![TrimLoop::new(expected)];
        let step = to_step_nurbs_string(std::slice::from_ref(&authored), &[]);
        assert_eq!(
            to_step_nurbs_string(std::slice::from_ref(&fallback), &[]),
            step
        );
        assert!(step.contains("RATIONAL_B_SPLINE_SURFACE"));
        assert!(step.contains("RATIONAL_B_SPLINE_CURVE"));
        let imported = parse_step_nurbs_string(&step).unwrap();
        assert_eq!(imported.solids.len(), 1);
        assert!(!imported.solids[0].closed);
        assert_eq!(imported.curves.len(), 4);
        assert_surface_close(surface, &imported.surfaces[0]);

        // Migration requires explicit certified trims; STEP's existing loop
        // fallback is not a reason to expand that strict archive admission.
        let id = || BodyId("legacy-weighted-sheet".into());
        assert!(migrate_solid_json(id(), archive).is_err());
        let stored = serde_json::to_string(&authored).unwrap();
        let migrated = migrate_solid_json(id(), &stored).unwrap();
        assert_eq!(migrated.name, authored.name);
        assert_eq!(migrated.body.edges.len(), 4);
        assert_eq!(
            migrated.body.faces[0].surface,
            Surface3D::NurbsSurface {
                surface: surface.clone(),
            }
        );
    }

    #[test]
    fn natural_boundary_periodic_and_collapsed_domains_retain_legacy_step() {
        let authored = BrepSolid::cone(Vec3::zero(), 2.0, 3.0);
        let mut fallback = authored.clone();
        for face in &mut fallback.faces {
            face.loops.clear();
        }
        assert_eq!(fallback.faces.len(), 2);
        for (original, rebuilt) in authored.faces.iter().zip(&fallback.faces) {
            let boundary = face_loops(rebuilt);
            // A cone and its fan cap each have a constant control-net
            // boundary; neither may become a zero-length STEP edge.
            assert_eq!(boundary.len(), 1);
            assert_eq!(boundary[0].len(), 3);
            assert_eq!(boundary[0], original.loops[0].edges);
        }
        let step = to_step_nurbs_string(&[authored], &[]);
        assert_eq!(to_step_nurbs_string(&[fallback], &[]), step);
        assert!(step.contains("CLOSED_SHELL"));

        let mut empty = BrepFace::new(NurbsSurface::plane(Plane::xy(), 1.0, 2.0));
        empty.loops.clear();
        empty.surface.num_u = 0;
        assert!(face_loops(&empty).is_empty());
    }

    #[test]
    fn import_nurbs_surface_roundtrips() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 3.0);
        let solid = BrepSolid::from_surface(surface.clone(), "Sheet");
        let text = to_step_nurbs_string(&[solid], &[]);
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.surfaces.len(), 1);
        assert_surface_close(&surface, &imported.surfaces[0]);
        assert_eq!(imported.solids.len(), 1);
        assert!(!imported.solids[0].closed);
        assert_eq!(imported.solids[0].faces.len(), 1);
    }

    #[test]
    fn import_box_solid_roundtrips() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        let text = to_step_nurbs_string(&[solid], &[]);
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.solids.len(), 1);
        let imported_solid = &imported.solids[0];
        assert!(imported_solid.closed);
        assert_eq!(imported_solid.faces.len(), 6);
        assert_eq!(imported.surfaces.len(), 6);
        assert_eq!(imported.curves.len(), 12);
        // Every face loop is a closed four-edge box boundary.
        for face in &imported_solid.faces {
            assert_eq!(face.loops.len(), 1);
            assert_eq!(face.loops[0].edges.len(), 4);
        }
        let bbox = imported_solid.bounding_box();
        assert!(approx_eq(bbox.min.x, -1.0));
        assert!(approx_eq(bbox.max.x, 1.0));
        assert!(approx_eq(bbox.min.y, -1.5));
        assert!(approx_eq(bbox.max.y, 1.5));
        assert!(approx_eq(bbox.min.z, -2.0));
        assert!(approx_eq(bbox.max.z, 2.0));
    }

    #[test]
    fn import_curved_solid_roundtrips() {
        let solid = BrepSolid::cylinder(Vec3::zero(), 2.0, 3.0);
        let text = to_step_nurbs_string(&[solid], &[]);
        assert!(text.contains("RATIONAL_B_SPLINE_SURFACE"));
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.solids.len(), 1);
        let imported_solid = &imported.solids[0];
        assert!(imported_solid.closed);
        assert_eq!(imported_solid.faces.len(), 3);
        assert_eq!(imported.surfaces.len(), 3);
        assert!(!imported.curves.is_empty());
        assert!(imported
            .surfaces
            .iter()
            .any(|surface| surface
                .control_points
                .iter()
                .any(|point| (point.weight - 1.0).abs() > 1e-9)));
        let bbox = imported_solid.bounding_box();
        assert!(approx_eq(bbox.min.x, -2.0));
        assert!(approx_eq(bbox.max.x, 2.0));
        assert!(approx_eq(bbox.min.z, 0.0));
        assert!(approx_eq(bbox.max.z, 3.0));
    }

    #[test]
    fn import_open_shell_solid_roundtrips() {
        let solid = BrepSolid::from_surface(
            NurbsSurface::plane(Plane::xy(), 1.0, 1.0),
            "Open Sheet",
        );
        let text = to_step_nurbs_string(&[solid], &[]);
        assert!(text.contains("OPEN_SHELL"));
        let imported = parse_step_nurbs_string(&text).unwrap();
        assert_eq!(imported.solids.len(), 1);
        assert!(!imported.solids[0].closed);
        assert_eq!(imported.solids[0].faces.len(), 1);
    }

    #[test]
    fn import_step_file_roundtrips() {
        let solid = BrepSolid::box_solid(Vec3::new(1.0, 2.0, 3.0), 1.0, 1.0, 1.0);
        let path = unique_temp_path("file");
        export_brep_step_nurbs(&[solid.clone()], &[], &path).unwrap();
        let imported = import_step_nurbs(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.solids.len(), 1);
        assert_eq!(imported.solids[0].faces.len(), 6);
        let original = solid.bounding_box();
        let roundtrip = imported.solids[0].bounding_box();
        assert!(approx_eq(original.min.x, roundtrip.min.x));
        assert!(approx_eq(original.max.x, roundtrip.max.x));
        assert!(approx_eq(original.min.y, roundtrip.min.y));
        assert!(approx_eq(original.max.y, roundtrip.max.y));
        assert!(approx_eq(original.min.z, roundtrip.min.z));
        assert!(approx_eq(original.max.z, roundtrip.max.z));
    }

    #[test]
    fn import_ignores_non_nurbs_entities() {
        let text = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n\
                    #1=CARTESIAN_POINT('',(1.,2.,3.));\n\
                    #2=DIRECTION('',(0.,0.,1.));\n\
                    ENDSEC;\nEND-ISO-10303-21;\n";
        let imported = parse_step_nurbs_string(text).unwrap();
        assert!(imported.solids.is_empty());
        assert!(imported.surfaces.is_empty());
        assert!(imported.curves.is_empty());
    }

    #[test]
    fn import_rejects_text_without_data_section() {
        assert!(parse_step_nurbs_string("ISO-10303-21;").is_err());
    }
}
