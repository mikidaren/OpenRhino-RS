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

use crate::brep::{BrepEdge, BrepFace, BrepSolid};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::NurbsResult;
use openrhino_geom::Vec3;
use std::collections::HashMap;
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

fn curve_is_degenerate(curve: &NurbsCurve) -> bool {
    match curve.control_points.first() {
        None => true,
        Some(first) => curve
            .control_points
            .iter()
            .all(|point| point.pos.distance(first.pos) < 1e-9),
    }
}

fn surface_u_curve(surface: &NurbsSurface, iv: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_u,
        knots: surface.knots_u.clone(),
        control_points: (0..surface.num_u)
            .map(|iu| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

fn surface_v_curve(surface: &NurbsSurface, iu: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_v,
        knots: surface.knots_v.clone(),
        control_points: (0..surface.num_v)
            .map(|iv| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

/// Face loops as edge lists, falling back to the surface boundary
/// rectangle when a caller-supplied face carries no loops.
fn face_loops(face: &BrepFace) -> Vec<Vec<BrepEdge>> {
    if !face.loops.is_empty() {
        return face.loops.iter().map(|trim| trim.edges.clone()).collect();
    }
    let surface = &face.surface;
    if surface.num_u == 0 || surface.num_v == 0 {
        return Vec::new();
    }
    let last_u = surface.num_u - 1;
    let last_v = surface.num_v - 1;
    let mut edges = Vec::new();
    for (curve, reversed) in [
        (surface_u_curve(surface, 0), false),
        (surface_v_curve(surface, last_u), false),
        (surface_u_curve(surface, last_v), true),
        (surface_v_curve(surface, 0), true),
    ] {
        if !curve_is_degenerate(&curve) {
            edges.push(BrepEdge { curve, reversed });
        }
    }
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
            "(BOUNDED_CURVE()B_SPLINE_CURVE_WITH_KNOTS('',{},{},.UNSPECIFIED.,{},.F.,({}),({}),.UNSPECIFIED.)",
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
    output.push_str("FILE_DESCRIPTION(('OpenRhino NURBS B-Rep'),'2;1');\n");
    output.push_str(
        "FILE_NAME('openrhino_nurbs.step','2026-12-10T00:00:00',('OpenRhino'),('OpenRhino'),'OpenRhino','OpenRhino','');\n",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::BrepSolid;
    use crate::curve::NurbsCurve;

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
                openrhino_geom::Plane::xy(),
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
            "openrhino_nurbs_step_test_{}.step",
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
        use openrhino_geom::Plane;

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
}
