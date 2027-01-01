//! List & parametric-repetition pure node evaluators.
//!
//! These nodes collapse externally-unrolled graphs (hundreds of copied
//! beam / sweep / array nodes) into a handful of live, data-driven nodes:
//! scalar sequences are generated with `list.range` / `list.series`,
//! reshaped per-element with `list.eval_expr` / `list.remap`, zipped into
//! point lists with `list.make_vec3`, and finally built into geometry in
//! bulk with `list.beams_between` / `list.copy_to_points` /
//! `list.loft_curve_list`.
//!
//! Broadcasting rules (shared by the zipping nodes):
//! - the result length is the longest input length;
//! - a singleton list broadcasts to every index;
//! - a shorter non-empty list repeats its last element;
//! - an empty list reads as zero (floats) / nothing (points);
//! - a scalar `Float`/`Int`/`Vec3`/`Curve` wired into a list pin is
//!   treated as a singleton list.

use tomo_geom::{beam_between, loft_curves, Curve, TriMesh, Vec3};

use super::{clamp_usize, empty_curve, finite_or, merge_two, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

/// Existing capacity of materialized non-numeric collections.
pub(super) const MAX_LIST_COUNT: i64 = 100_000;

pub(super) fn range_steps_count(value: PinValue) -> Option<i64> {
    let steps = match value {
        PinValue::Int(n) => n,
        PinValue::Float(n) if n.fract() == 0.0 && n < i64::MAX as f64 => n as i64,
        _ => return None,
    };
    (steps > 0).then_some(steps)?.checked_add(1)
}

/// Maximum nesting depth accepted by the `list.eval_expr` parser. Bounds
/// recursion on hostile input such as thousands of opening parentheses.
const MAX_EXPR_DEPTH: usize = 100;

fn range_sample(start: f64, end: f64, span: f64, index: f64, steps: f64) -> f64 {
    let sample = start + span * index / steps;
    if sample.is_finite() {
        return sample;
    }
    let t = index / steps;
    if span.is_finite() {
        start + span * t
    } else {
        // The convex combination stays finite even if the full span overflows.
        start * (1.0 - t) + end * t
    }
}

fn series_sample(start: f64, step: f64, index: f64) -> f64 {
    let sample = start + step * index;
    // Preserve ordinary rounding; only fuse the operations when separate
    // multiplication may have overflowed before cancellation against start.
    if sample.is_finite() { sample } else { step.mul_add(index, start) }
}

pub(super) fn point_move(points: &[Vec3], offsets: &[Vec3]) -> Option<Vec<Vec3>> {
    if points.is_empty() || offsets.is_empty() { return Some(Vec::new()); }
    (0..points.len().max(offsets.len())).map(|i| {
        let p = points[i.min(points.len()-1)] + offsets[i.min(offsets.len()-1)];
        (p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).then_some(p)
    }).collect()
}

/// For the stock two-stream, no-null format, a pattern only consumes its
/// named streams. Once one named stream empties, skipping its slots leaves
/// the other stream in its original order.
pub(super) fn stock_weave_points(a: &[Vec3], b: &[Vec3], text: &str) -> Option<Vec<Vec3>> {
    let bits: Vec<_> = text.split(',').map(|part| match part.trim() {
        "0" => Some(0), "1" => Some(1), _ => None,
    }).collect::<Option<_>>()?;
    Some(match (bits.contains(&0), bits.contains(&1)) {
        (true, true) => tomo_geom::weave_lists(a,b,&bits),
        (true, false) => a.to_vec(),
        (false, true) => b.to_vec(),
        _ => Vec::new(),
    })
}

impl<'a> Evaluator<'a> {
    pub(super) fn reserve_numeric_values(&mut self, node: &NodeInstance, count: i64) -> Option<Vec<f64>> {
        let mut values = Vec::new();
        if usize::try_from(count).ok().is_some_and(|count| values.try_reserve_exact(count).is_ok()) {
            return Some(values);
        }
        self.diagnose(Some(&node.id), "error",
            format!("Cannot allocate storage for {count} numeric samples."));
        None
    }


    fn in_float_list(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<f64> {
        match self.resolve_input(node, pin_id) {
            PinValue::FloatList(values) => values,
            PinValue::Float(value) => vec![value],
            PinValue::Int(value) => vec![value as f64],
            _ => Vec::new(),
        }
    }

    fn in_vec3_list(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<Vec3> {
        match self.resolve_input(node, pin_id) {
            PinValue::Vec3List(values) => values,
            PinValue::Vec3(value) => vec![value],
            _ => Vec::new(),
        }
    }

    pub(super) fn in_curve_list(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<Curve> {
        match self.resolve_input(node, pin_id) {
            PinValue::CurveList(values) => values,
            PinValue::Curve(value) => vec![value],
            _ => Vec::new(),
        }
    }

    pub(super) fn compute_list_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- List ---------------------------------------------------
            "list.range" => {
                let start = finite_or(self.in_f64(node, "start"), 0.0);
                let end = finite_or(self.in_f64(node, "end"), 10.0);
                let count = if self.in_bool(node, "count_is_steps") {
                    let steps = self.resolve_input(node, "count");
                    let Some(count) = range_steps_count(steps) else {
                        self.diagnose(Some(&node.id), "error",
                            "list.range: steps must be a positive integer.".into());
                        return Some(Vec::new());
                    };
                    count
                } else {
                    self.in_i64(node, "count").max(0)
                };
                let Some(mut values) = self.reserve_numeric_values(node, count) else {
                    return Some(Vec::new());
                };
                if count == 1 {
                    values.push(start);
                } else if count > 1 {
                    let span = end - start;
                    values.extend((0..count-1).map(|i| range_sample(start, end, span, i as f64, (count - 1) as f64)));
                    values.push(end);
                }
                vec![("values".into(), PinValue::FloatList(values))]
            }
            "list.series" => {
                let start = finite_or(self.in_f64(node, "start"), 0.0);
                let step = finite_or(self.in_f64(node, "step"), 1.0);
                let count = self.in_i64(node, "count").max(0);
                let Some(mut values) = self.reserve_numeric_values(node, count) else {
                    return Some(Vec::new());
                };
                values.extend((0..count).map(|i| series_sample(start, step, i as f64)));
                vec![("values".into(), PinValue::FloatList(values))]
            }
            "list.reverse_float" => {
                let mut values = self.in_float_list(node, "values");
                values.reverse();
                vec![("values".to_string(), PinValue::FloatList(values))]
            }
            "list.length" => {
                let count = match self.resolve_input(node, "values") {
                    PinValue::FloatList(values) => values.len(),
                    PinValue::Vec3List(values) => values.len(),
                    PinValue::CurveList(values) => values.len(),
                    PinValue::GeometryList(values) => values.len(),
                    _ => 0,
                };
                vec![("count".to_string(), PinValue::Int(count as i64))]
            }
            "list.get_float" => {
                let values = self.in_float_list(node, "values");
                let value = if values.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.get_float: values list is empty, returning 0.".to_string(),
                    );
                    0.0
                } else {
                    let len = values.len() as i64;
                    let mut index = self.in_i64(node, "index");
                    if index < 0 {
                        index += len;
                    }
                    index = index.clamp(0, len - 1);
                    values[index as usize]
                };
                vec![("value".to_string(), PinValue::Float(value))]
            }
            "list.remap" => {
                let values = self.in_float_list(node, "values");
                let in_min = finite_or(self.in_f64(node, "in_min"), 0.0);
                let in_max = finite_or(self.in_f64(node, "in_max"), 1.0);
                let out_min = finite_or(self.in_f64(node, "out_min"), 0.0);
                let out_max = finite_or(self.in_f64(node, "out_max"), 1.0);
                let values: Vec<f64> = values
                    .iter()
                    .map(|&v| remap_value(v, in_min, in_max, out_min, out_max))
                    .collect();
                vec![("values".to_string(), PinValue::FloatList(values))]
            }
            "list.eval_expr" => {
                let values = self.in_float_list(node, "values");
                let expr_text = self.in_string(node, "expr");
                let expr_text = if expr_text.trim().is_empty() {
                    "t".to_string()
                } else {
                    expr_text
                };
                let output = match parse_expression(&expr_text) {
                    Ok(ast) => {
                        let (mapped, had_error) = evaluate_expression_list(&ast, &values);
                        if had_error {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                "list.eval_expr: some elements failed to evaluate \
                                 (division by zero, sqrt of a negative, ...) \
                                 and were replaced with 0."
                                    .to_string(),
                            );
                        }
                        mapped
                    }
                    Err(message) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("list.eval_expr: {message}; returning values unchanged."),
                        );
                        values.iter().map(|&v| finite_or(v, 0.0)).collect()
                    }
                };
                vec![("values".to_string(), PinValue::FloatList(output))]
            }
            "list.make_vec3" => {
                let xs = self.in_float_list(node, "xs");
                let ys = self.in_float_list(node, "ys");
                let zs = self.in_float_list(node, "zs");
                let count = xs.len().max(ys.len()).max(zs.len());
                let points: Vec<Vec3> = (0..count)
                    .map(|i| {
                        Vec3::new(
                            broadcast_float(&xs, i),
                            broadcast_float(&ys, i),
                            broadcast_float(&zs, i),
                        )
                    })
                    .collect();
                vec![("points".to_string(), PinValue::Vec3List(points))]
            }
            "list.move_points" => {
                let points = self.in_vec3_list(node, "points");
                let offsets = self.in_vec3_list(node, "offset");
                match point_move(&points, &offsets) {
                    Some(result) => vec![("points".into(), PinValue::Vec3List(result))],
                    None => {
                        self.diagnose(Some(&node.id), "error", "Non-finite translated point.".into());
                        Vec::new()
                    }
                }
            }
            "list.cull_bool_points" => {
                let points = self.in_vec3_list(node, "points");
                let pattern = match self.resolve_input(node, "pattern") {
                    PinValue::BoolList(bits) => bits,
                    PinValue::Bool(bit) => vec![bit],
                    _ => {
                        self.diagnose(Some(&node.id), "error", "Expected a Boolean mask.".into());
                        return Some(Vec::new());
                    }
                };
                let invert = self.in_bool(node, "invert");
                let kept = points.into_iter().zip(pattern.into_iter().cycle())
                    .filter_map(|(point, keep)| (keep ^ invert).then_some(point))
                    .collect();
                vec![("points".into(), PinValue::Vec3List(kept))]
            }
            "list.curve_divide" if self.in_bool(node, "count_is_segments") => {
                let points = match self.stock_divide_points(&node.id) {
                    Ok(points) => points,
                    Err(error) => {
                        self.diagnose(Some(&node.id), "error", error.to_string());
                        PinValue::Vec3List(Vec::new())
                    }
                };
                vec![("points".into(), points)]
            }
            "list.curve_divide" => {
                let curve = self.in_curve(node, "curve");
                let count = clamp_usize(self.in_i64(node, "count"), 1, MAX_LIST_COUNT as usize);
                if curve.points.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.curve_divide: curve is empty.".to_string(),
                    );
                    vec![
                        ("points".to_string(), PinValue::Vec3List(Vec::new())),
                        ("params".to_string(), PinValue::FloatList(Vec::new())),
                    ]
                } else {
                    let points = curve.sample(count);
                    let len = points.len();
                    let params: Vec<f64> = if len <= 1 {
                        vec![0.0; len]
                    } else if curve.closed {
                        // Closed curves wrap: the last point sits at
                        // (len - 1) / len of the loop.
                        (0..len).map(|i| i as f64 / len as f64).collect()
                    } else {
                        (0..len).map(|i| i as f64 / (len - 1) as f64).collect()
                    };
                    vec![
                        ("points".to_string(), PinValue::Vec3List(points)),
                        ("params".to_string(), PinValue::FloatList(params)),
                    ]
                }
            }
            "list.beams_between" => {
                let starts = self.in_vec3_list(node, "starts");
                let ends = self.in_vec3_list(node, "ends");
                let width = positive_or(self.in_f64(node, "width"), 0.2);
                let depth = positive_or(self.in_f64(node, "depth"), 0.2);
                if starts.is_empty() || ends.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.beams_between: starts and ends must be non-empty.".to_string(),
                    );
                    vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]
                } else {
                    let count = starts.len().max(ends.len());
                    let mut merged = TriMesh::new("");
                    let mut failures = 0usize;
                    for i in 0..count {
                        let start = starts[i.min(starts.len() - 1)];
                        let end = ends[i.min(ends.len() - 1)];
                        match beam_between(start, end, width, depth, 0.0, 0.0) {
                            Ok(beam) => merged = merge_two(merged, beam),
                            Err(_) => failures += 1,
                        }
                    }
                    if failures > 0 {
                        // e.g. coincident endpoints. The remaining beams
                        // are still emitted.
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!(
                                "list.beams_between: {failures} beam(s) skipped \
                                 (degenerate or non-finite endpoints)."
                            ),
                        );
                    }
                    vec![("geometry".to_string(), PinValue::Geometry(merged))]
                }
            }
            "list.copy_to_points" => {
                let mesh = self.in_geometry(node, "geometry");
                let points = self.in_vec3_list(node, "points");
                if mesh.positions.is_empty() || points.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.copy_to_points: geometry and points must be non-empty.".to_string(),
                    );
                    vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]
                } else {
                    let mut merged = TriMesh::new("");
                    for point in &points {
                        let mut copy = mesh.clone();
                        copy.translate(*point);
                        merged = merge_two(merged, copy);
                    }
                    vec![("geometry".to_string(), PinValue::Geometry(merged))]
                }
            }
            "list.loft_curve_list" => {
                let cap = self.in_bool(node, "cap");
                let curves: Vec<Curve> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .filter(|c| !c.points.is_empty())
                    .collect();
                if curves.len() < 2 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.loft_curve_list: loft needs at least two non-empty sections."
                            .to_string(),
                    );
                    vec![("geometry".to_string(), PinValue::Geometry(TriMesh::new("")))]
                } else {
                    vec![(
                        "geometry".to_string(),
                        PinValue::Geometry(loft_curves(&curves, cap)),
                    )]
                }
            }
            "list.collect_curves_dynamic" => {
                let mut curves: Vec<Curve> = Vec::new();
                for pin in ["list_a", "list_b"] {
                    curves.extend(
                        self.in_curve_list(node, pin)
                            .into_iter()
                            .filter(|curve| !curve.points.is_empty()),
                    );
                }
                for pin in ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"] {
                    match self.resolve_input(node, pin) {
                        PinValue::Curve(curve) => {
                            if !curve.points.is_empty() {
                                curves.push(curve);
                            }
                        }
                        PinValue::CurveList(list) => {
                            curves.extend(
                                list.into_iter().filter(|curve| !curve.points.is_empty()),
                            );
                        }
                        _ => {}
                    }
                }
                vec![("curves".to_string(), PinValue::CurveList(curves))]
            }
            "list.polyline_from_points" => {
                let points = self.in_vec3_list(node, "points");
                let closed = self.in_bool(node, "closed");
                if points.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.polyline_from_points: points list is empty.".to_string(),
                    );
                    vec![("curve".to_string(), PinValue::Curve(empty_curve()))]
                } else {
                    vec![(
                        "curve".to_string(),
                        PinValue::Curve(Curve::from_polyline(points, closed)),
                    )]
                }
            }
            "list.nurbs_from_points" => {
                let points = self.in_vec3_list(node, "points");
                let closed = self.in_bool(node, "closed");
                let samples = clamp_usize(self.in_i64(node, "samples"), 1, 512);
                let curve = match Curve::nurbs_from_points(points, closed, samples) {
                    Ok(curve) => curve,
                    Err(e) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("list.nurbs_from_points: {e}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

/// Broadcasts one element of a possibly-shorter list: empty reads as 0,
/// singletons and shorter lists repeat/clamp to their last element.
fn broadcast_float(values: &[f64], index: usize) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values[index.min(values.len() - 1)]
    }
}

/// Linear remap identical to `math.remap`: a collapsed input range maps
/// everything to `out_min`.
fn remap_value(value: f64, in_min: f64, in_max: f64, out_min: f64, out_max: f64) -> f64 {
    let range = in_max - in_min;
    let mapped = if range == 0.0 {
        out_min
    } else {
        out_min + (value - in_min) / range * (out_max - out_min)
    };
    finite_or(mapped, out_min)
}

// ---------------------------------------------------------------------------
// list.eval_expr: a small safe expression language.
//
// Grammar (loosest to tightest binding):
//   addition       := multiplication (('+' | '-') multiplication)*
//   multiplication := unary (('*' | '/' | '%') unary | unary)*  // juxtaposition = implicit '*'
//   unary          := ('+' | '-') unary | power
//   power          := primary ('^' unary)?                      // right-associative
//   primary        := number | identifier | call | '(' addition ')'
//
// Variables: `t` / `x` / `v` (the element value), `i` (its index as a
// float), `n` (list length as a float), constants `pi`, `e`, `tau`.
// Functions: single-argument `sin cos tan asin acos atan abs sqrt exp
// ln log log2 log10 floor ceil round sign`, plus `pow(a, b)`,
// `atan2(y, x)`, variadic `min(...)` / `max(...)`, `clamp(v, lo, hi)`
// and `lerp(a, b, t)`. Angles are radians. There is no I/O, allocation
// beyond the AST, or way to name anything outside this grammar.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LeftParen,
    RightParen,
    Comma,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
}

#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    Variable(String),
    Negate(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

fn tokenize_expression(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    while pos < chars.len() {
        let ch = chars[pos];
        if ch.is_whitespace() {
            pos += 1;
            continue;
        }
        match ch {
            '+' => {
                tokens.push(Token::Plus);
                pos += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                pos += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                pos += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                pos += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                pos += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                pos += 1;
            }
            '(' => {
                tokens.push(Token::LeftParen);
                pos += 1;
            }
            ')' => {
                tokens.push(Token::RightParen);
                pos += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                pos += 1;
            }
            _ if ch.is_ascii_digit()
                || (ch == '.' && chars.get(pos + 1).is_some_and(|c| c.is_ascii_digit())) =>
            {
                let start = pos;
                while pos < chars.len() && chars[pos].is_ascii_digit() {
                    pos += 1;
                }
                if pos < chars.len() && chars[pos] == '.' {
                    pos += 1;
                    while pos < chars.len() && chars[pos].is_ascii_digit() {
                        pos += 1;
                    }
                }
                if pos < chars.len() && (chars[pos] == 'e' || chars[pos] == 'E') {
                    let save = pos;
                    pos += 1;
                    if pos < chars.len() && (chars[pos] == '+' || chars[pos] == '-') {
                        pos += 1;
                    }
                    if pos < chars.len() && chars[pos].is_ascii_digit() {
                        while pos < chars.len() && chars[pos].is_ascii_digit() {
                            pos += 1;
                        }
                    } else {
                        pos = save;
                    }
                }
                let text: String = chars[start..pos].iter().collect();
                let value: f64 = text
                    .parse()
                    .map_err(|_| format!("invalid number '{text}'"))?;
                tokens.push(Token::Number(value));
            }
            _ if ch.is_alphabetic() || ch == '_' => {
                let start = pos;
                while pos < chars.len() && (chars[pos].is_alphanumeric() || chars[pos] == '_') {
                    pos += 1;
                }
                let name: String = chars[start..pos].iter().collect::<String>().to_lowercase();
                tokens.push(Token::Ident(name));
            }
            _ => return Err(format!("unexpected character '{ch}'")),
        }
    }
    Ok(tokens)
}

struct ExprParser {
    tokens: Vec<Token>,
    pos: usize,
}

impl ExprParser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn parse(&mut self) -> Result<Expr, String> {
        let expr = self.parse_addition(0)?;
        if self.pos != self.tokens.len() {
            return Err("unexpected trailing tokens in expression".to_string());
        }
        Ok(expr)
    }

    fn check_depth(&self, depth: usize) -> Result<(), String> {
        if depth > MAX_EXPR_DEPTH {
            Err("expression is nested too deeply".to_string())
        } else {
            Ok(())
        }
    }

    fn parse_addition(&mut self, depth: usize) -> Result<Expr, String> {
        self.check_depth(depth)?;
        let mut left = self.parse_multiplication(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_multiplication(depth)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_multiplication(&mut self, depth: usize) -> Result<Expr, String> {
        let mut left = self.parse_unary(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Mod,
                // Implicit multiplication: `2t`, `2pi`, `3(t + 1)`, `(a)(b)`.
                Some(Token::Number(_)) | Some(Token::Ident(_)) | Some(Token::LeftParen) => {
                    BinOp::Mul
                }
                _ => break,
            };
            if !matches!(
                self.peek(),
                Some(Token::Number(_)) | Some(Token::Ident(_)) | Some(Token::LeftParen)
            ) {
                self.bump();
            }
            let right = self.parse_unary(depth)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr, String> {
        self.check_depth(depth)?;
        match self.peek() {
            Some(Token::Minus) => {
                self.bump();
                Ok(Expr::Negate(Box::new(self.parse_unary(depth + 1)?)))
            }
            Some(Token::Plus) => {
                self.bump();
                self.parse_unary(depth + 1)
            }
            _ => self.parse_power(depth),
        }
    }

    fn parse_power(&mut self, depth: usize) -> Result<Expr, String> {
        let base = self.parse_primary(depth)?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.bump();
            // The exponent is a unary expression so `2^-1` parses, and
            // routing back through parse_unary -> parse_power makes
            // `^` right-associative: `2^3^2 == 2^(3^2)`.
            let exponent = self.parse_unary(depth + 1)?;
            Ok(Expr::Binary(BinOp::Pow, Box::new(base), Box::new(exponent)))
        } else {
            Ok(base)
        }
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr, String> {
        match self.bump() {
            Some(Token::Number(value)) => Ok(Expr::Number(value)),
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LeftParen)) {
                    self.bump();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RightParen)) {
                        loop {
                            args.push(self.parse_addition(depth + 1)?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    match self.bump() {
                        Some(Token::RightParen) => Ok(Expr::Call(name, args)),
                        _ => Err(format!("expected ')' after arguments to '{name}'")),
                    }
                } else {
                    Ok(Expr::Variable(name))
                }
            }
            Some(Token::LeftParen) => {
                let expr = self.parse_addition(depth + 1)?;
                match self.bump() {
                    Some(Token::RightParen) => Ok(expr),
                    _ => Err("expected ')' in expression".to_string()),
                }
            }
            Some(_) => Err("unexpected token in expression".to_string()),
            None => Err("unexpected end of expression".to_string()),
        }
    }
}

fn parse_expression(text: &str) -> Result<Expr, String> {
    let tokens = tokenize_expression(text)?;
    if tokens.is_empty() {
        return Err("expression is empty".to_string());
    }
    ExprParser { tokens, pos: 0 }.parse()
}

fn evaluate_expression_list(ast: &Expr, values: &[f64]) -> (Vec<f64>, bool) {
    let mut had_error = false;
    let output: Vec<f64> = values
        .iter()
        .enumerate()
        .map(
            |(index, &t)| match evaluate_expr(ast, t, index, values.len()) {
                Ok(value) if value.is_finite() => value,
                Ok(_) => {
                    had_error = true;
                    0.0
                }
                Err(_) => {
                    had_error = true;
                    0.0
                }
            },
        )
        .collect();
    (output, had_error)
}

fn evaluate_expr(expr: &Expr, t: f64, index: usize, count: usize) -> Result<f64, String> {
    match expr {
        Expr::Number(value) => Ok(*value),
        Expr::Variable(name) => match name.as_str() {
            "t" | "x" | "v" => Ok(t),
            "i" => Ok(index as f64),
            "n" => Ok(count as f64),
            "pi" => Ok(std::f64::consts::PI),
            "e" => Ok(std::f64::consts::E),
            "tau" => Ok(std::f64::consts::TAU),
            _ => Err(format!("unknown variable '{name}'")),
        },
        Expr::Negate(inner) => Ok(-evaluate_expr(inner, t, index, count)?),
        Expr::Binary(op, left, right) => {
            let l = evaluate_expr(left, t, index, count)?;
            let r = evaluate_expr(right, t, index, count)?;
            match op {
                BinOp::Add => Ok(l + r),
                BinOp::Sub => Ok(l - r),
                BinOp::Mul => Ok(l * r),
                BinOp::Div => {
                    if r == 0.0 {
                        Err("division by zero".to_string())
                    } else {
                        Ok(l / r)
                    }
                }
                BinOp::Mod => {
                    if r == 0.0 {
                        Err("modulo by zero".to_string())
                    } else {
                        Ok(l % r)
                    }
                }
                BinOp::Pow => Ok(l.powf(r)),
            }
        }
        Expr::Call(name, arg_exprs) => {
            let mut args = Vec::with_capacity(arg_exprs.len());
            for arg in arg_exprs {
                args.push(evaluate_expr(arg, t, index, count)?);
            }
            apply_function(name, &args)
        }
    }
}

fn apply_function(name: &str, args: &[f64]) -> Result<f64, String> {
    match name {
        "pow" => {
            if args.len() == 2 {
                Ok(args[0].powf(args[1]))
            } else {
                Err(format!("pow expects 2 arguments, got {}", args.len()))
            }
        }
        "atan2" => {
            if args.len() == 2 {
                Ok(args[0].atan2(args[1]))
            } else {
                Err(format!("atan2 expects 2 arguments, got {}", args.len()))
            }
        }
        "min" => {
            if args.is_empty() {
                Err("min expects at least 1 argument".to_string())
            } else {
                Ok(args.iter().copied().fold(f64::INFINITY, f64::min))
            }
        }
        "max" => {
            if args.is_empty() {
                Err("max expects at least 1 argument".to_string())
            } else {
                Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            }
        }
        "clamp" => {
            if args.len() == 3 {
                let (lo, hi) = if args[1] <= args[2] {
                    (args[1], args[2])
                } else {
                    (args[2], args[1])
                };
                // Manual clamp: f64::clamp panics on NaN/inverted bounds.
                Ok(args[0].max(lo).min(hi))
            } else {
                Err(format!("clamp expects 3 arguments, got {}", args.len()))
            }
        }
        "lerp" => {
            if args.len() == 3 {
                Ok(args[0] + (args[1] - args[0]) * args[2])
            } else {
                Err(format!("lerp expects 3 arguments, got {}", args.len()))
            }
        }
        _ => {
            if args.len() != 1 {
                return Err(format!("{name} expects 1 argument, got {}", args.len()));
            }
            apply_single_function(name, args[0]).ok_or_else(|| format!("unknown function '{name}'"))
        }
    }
}

fn apply_single_function(name: &str, value: f64) -> Option<f64> {
    Some(match name {
        "sin" => value.sin(),
        "cos" => value.cos(),
        "tan" => value.tan(),
        "asin" => value.asin(),
        "acos" => value.acos(),
        "atan" => value.atan(),
        "abs" => value.abs(),
        "sqrt" => value.sqrt(),
        "exp" => value.exp(),
        "ln" | "log" => value.ln(),
        "log2" => value.log2(),
        "log10" => value.log10(),
        "floor" => value.floor(),
        "ceil" => value.ceil(),
        "round" => value.round(),
        "sign" => {
            if value > 0.0 {
                1.0
            } else if value < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{evaluate_graph, Evaluator};
    use super::*;
    use crate::graph::{BlueprintGraph, NodeInstance, Wire};
    use tomo_geom::CurveKind;

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            label: None,
        }
    }

    fn wire(id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Wire {
        Wire {
            id: id.to_string(),
            from_node: from_node.to_string(),
            from_pin: from_pin.to_string(),
            to_node: to_node.to_string(),
            to_pin: to_pin.to_string(),
        }
    }

    fn graph(name: &str, nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: name.to_string(),
            description: "List node test".to_string(),
            nodes,
            wires,
        }
    }

    fn output_value(graph: &BlueprintGraph, node_id: &str, pin_id: &str) -> PinValue {
        let mut evaluator = Evaluator::new(graph);
        evaluator.evaluate_output(node_id, pin_id)
    }

    fn float_list_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Vec<f64> {
        match output_value(graph, node_id, pin) {
            PinValue::FloatList(values) => values,
            other => panic!("expected FloatList from '{node_id}.{pin}', got {other:?}"),
        }
    }

    fn vec3_list_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Vec<Vec3> {
        match output_value(graph, node_id, pin) {
            PinValue::Vec3List(values) => values,
            other => panic!("expected Vec3List from '{node_id}.{pin}', got {other:?}"),
        }
    }

    fn curve_output(graph: &BlueprintGraph, node_id: &str) -> Curve {
        match output_value(graph, node_id, "curve") {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve output from '{node_id}', got {other:?}"),
        }
    }

    fn assert_list_approx(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len(), "lengths differ: {actual:?}");
        for (a, e) in actual.iter().zip(expected.iter()) {
            assert!((a - e).abs() < 1e-9, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn gh_range_steps_follow_live_input_without_changing_default_count() {
        let plan = |steps, flags| {
            let mut params = vec![("start", PinValue::Float(0.0)), ("end", PinValue::Float(5.0))];
            if flags {
                params.push(("count_is_steps", PinValue::Bool(true)));
            }
            graph("ranges", vec![
                node("slider", "input.float_slider", vec![("value", PinValue::Float(steps))]),
                node("range", "list.range", params),
            ], vec![wire("wire", "slider", "value", "range", "count")])
        };
        assert_list_approx(&float_list_output(&plan(4.0, true), "range", "values"), &[0.0, 1.25, 2.5, 3.75, 5.0]);
        assert_eq!(float_list_output(&plan(4.0, false), "range", "values").len(), 4);
        assert_list_approx(&float_list_output(&plan(2.0, true), "range", "values"), &[0.0, 2.5, 5.0]);
        let expanded = float_list_output(&plan(100000.0, true), "range", "values");
        assert_eq!(expanded.len(), 100001);
        for (index, sample) in [(0, 0.0), (1, 0.00005), (50000, 2.5), (99999, 4.99995), (100000, 5.0)] {
            assert_eq!(expanded[index], sample);
        }
        for step in [0.0, -2.0, 2.25] {
            let g = plan(step, true);
            let mut e = Evaluator::new(&g);
            assert!(matches!(e.evaluate_output("range", "values"), PinValue::FloatList(values) if values.is_empty()));
            assert!(e.diagnostics.iter().any(|d| d.severity == "error" && d.message.contains("steps must be")));
        }
    }

    #[test]
    fn finite_numeric_samples_preserve_ordinary_rounding_and_signed_zero() {
        for (start, end) in [(-0.0_f64, 0.0_f64), (0.0, -0.0), (-7.3, 2.9), (9.0, -6.0), (1.2e-304, 2.1e-304)] {
            let span = end - start;
            for index in 0..100 {
                let i = f64::from(index);
                assert_eq!(range_sample(start, end, span, i, 100.0).to_bits(),
                    (start + span * i / 100.0).to_bits());
            }
        }
        for (start, step) in [(-0.0_f64, -0.0_f64), (-0.0, 0.0), (4.0, -0.75), (1.0, 0.00001)] {
            for index in 0..101 {
                let i = f64::from(index);
                assert_eq!(series_sample(start, step, i).to_bits(), (start + step * i).to_bits());
            }
        }
        assert!(series_sample(1.6e308, 1.6e308, 2.0).is_infinite());
    }

    fn assert_no_errors(result: &crate::graph::EvaluationResult) {
        let errors: Vec<&crate::graph::EvalDiagnostic> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    fn mesh_is_valid(mesh: &TriMesh) -> bool {
        mesh.triangle_count() > 0
            && mesh.indices.len() % 3 == 0
            && mesh
                .positions
                .iter()
                .all(|p| p.iter().all(|x| x.is_finite()))
            && mesh
                .indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len())
    }

    fn single_mesh(graph: &BlueprintGraph) -> TriMesh {
        let result = evaluate_graph(graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = result.meshes.into_iter().next().unwrap();
        assert!(mesh_is_valid(&mesh), "invalid mesh: {mesh:?}");
        mesh
    }

    fn assert_bbox(mesh: &TriMesh, min: Vec3, max: Vec3) {
        let bbox = mesh.bounding_box();
        for (actual, expected) in [(bbox.min, min), (bbox.max, max)] {
            assert!(
                (actual.x - expected.x).abs() < 1e-4
                    && (actual.y - expected.y).abs() < 1e-4
                    && (actual.z - expected.z).abs() < 1e-4,
                "bbox {actual:?} != {expected:?}"
            );
        }
    }

    fn evaluate_values(values: &[f64], expr: &str) -> Vec<f64> {
        let ast = parse_expression(expr).expect("expression should parse");
        let (output, _) = evaluate_expression_list(&ast, values);
        output
    }

    #[test]
    fn reverse_number_list_preserves_every_ordinal_and_the_empty_branch() {
        for (authored, expected) in [
            (vec![0., 10., 20., 30., 40., 50.], vec![50., 40., 30., 20., 10., 0.]),
            (vec![4., -3., 4., 1.25], vec![1.25, 4., -3., 4.]),
            (vec![3.], vec![3.]),
            (vec![], vec![]),
        ] {
            let graph = graph(
                "Reverse Number List",
                vec![
                    node("input", "input.float_list", vec![("values", PinValue::FloatList(authored.clone()))]),
                    node("reverse", "list.reverse_float", vec![]),
                ],
                vec![wire("list", "input", "values", "reverse", "values")],
            );
            assert_eq!(float_list_output(&graph, "reverse", "values"), expected);
            assert_eq!(float_list_output(&graph, "input", "values"), authored);
        }
    }

    #[test]
    fn range_series_length_get_and_remap() {
        let graph = graph(
            "Scalar Lists",
            vec![
                node(
                    "range",
                    "list.range",
                    vec![
                        ("start", PinValue::Float(2.0)),
                        ("end", PinValue::Float(6.0)),
                        ("count", PinValue::Int(5)),
                    ],
                ),
                node(
                    "range_one",
                    "list.range",
                    vec![
                        ("start", PinValue::Float(7.0)),
                        ("end", PinValue::Float(9.0)),
                        ("count", PinValue::Int(1)),
                    ],
                ),
                node("range_default", "list.range", vec![]),
                node(
                    "series",
                    "list.series",
                    vec![
                        ("start", PinValue::Float(1.0)),
                        ("step", PinValue::Float(2.5)),
                        ("count", PinValue::Int(4)),
                    ],
                ),
                node("length", "list.length", vec![]),
                node(
                    "get",
                    "list.get_float",
                    vec![
                        ("values", PinValue::FloatList(vec![10.0, 20.0, 30.0])),
                        ("index", PinValue::Int(1)),
                    ],
                ),
                node(
                    "get_last",
                    "list.get_float",
                    vec![
                        ("values", PinValue::FloatList(vec![10.0, 20.0, 30.0])),
                        ("index", PinValue::Int(-1)),
                    ],
                ),
                node(
                    "get_clamped",
                    "list.get_float",
                    vec![
                        ("values", PinValue::FloatList(vec![10.0, 20.0, 30.0])),
                        ("index", PinValue::Int(99)),
                    ],
                ),
                node(
                    "remap",
                    "list.remap",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("in_min", PinValue::Float(0.0)),
                        ("in_max", PinValue::Float(10.0)),
                        ("out_min", PinValue::Float(100.0)),
                        ("out_max", PinValue::Float(200.0)),
                    ],
                ),
            ],
            vec![wire("w1", "range", "values", "length", "values")],
        );

        assert_list_approx(
            &float_list_output(&graph, "range", "values"),
            &[2.0, 3.0, 4.0, 5.0, 6.0],
        );
        assert_list_approx(&float_list_output(&graph, "range_one", "values"), &[7.0]);
        assert_list_approx(
            &float_list_output(&graph, "range_default", "values"),
            &[0.0, 2.5, 5.0, 7.5, 10.0],
        );
        assert_list_approx(
            &float_list_output(&graph, "series", "values"),
            &[1.0, 3.5, 6.0, 8.5],
        );
        assert_eq!(output_value(&graph, "length", "count"), PinValue::Int(5));
        assert_eq!(output_value(&graph, "get", "value"), PinValue::Float(20.0));
        assert_eq!(
            output_value(&graph, "get_last", "value"),
            PinValue::Float(30.0)
        );
        assert_eq!(
            output_value(&graph, "get_clamped", "value"),
            PinValue::Float(30.0)
        );
        assert_list_approx(
            &float_list_output(&graph, "remap", "values"),
            &[100.0, 150.0, 200.0],
        );
    }

    #[test]
    fn eval_expr_profiles_variables_and_functions() {
        // The parametric tower profile from the original 2,151-node graph.
        assert_list_approx(
            &evaluate_values(&[0.0, 1.0], "6.25 * (1 - 0.85 * t^0.65)"),
            &[6.25, 0.9375],
        );
        assert_list_approx(&evaluate_values(&[3.0, 4.0], "x^2 + i"), &[9.0, 17.0]);
        assert_list_approx(&evaluate_values(&[0.0], "sin(pi / 2)"), &[1.0]);
        assert_list_approx(&evaluate_values(&[16.0], "sqrt(t) + pow(2, 3)"), &[12.0]);
        assert_list_approx(
            &evaluate_values(&[2.0, -1.0, 0.5], "clamp(t, 0, 1) + lerp(10, 20, t)"),
            &[31.0, 0.0, 15.5],
        );
        assert_list_approx(
            &evaluate_values(&[5.0], "max(1, t, 3) + min(2, abs(-4))"),
            &[7.0],
        );
        // Implicit multiplication and unary minus binding looser than `^`.
        assert_list_approx(&evaluate_values(&[3.0], "2t + 1"), &[7.0]);
        assert_list_approx(&evaluate_values(&[3.0], "-t^2"), &[-9.0]);
        assert_list_approx(&evaluate_values(&[3.0], "2^-1 * t"), &[1.5]);
        // Parse/eval failures are reported, never panicked on.
        assert!(parse_expression("t +").is_err());
        assert!(parse_expression("foo(t)").is_ok());
        assert!(evaluate_expr(&parse_expression("foo(t)").unwrap(), 1.0, 0, 1).is_err());
        assert!(evaluate_expr(&parse_expression("z + 1").unwrap(), 1.0, 0, 1).is_err());
        assert!(parse_expression(&"(".repeat(500)).is_err());

        // Division by zero replaces just that element with 0.
        assert_list_approx(&evaluate_values(&[0.0, 2.0], "1 / t"), &[0.0, 0.5]);

        // Through the graph: an unparseable expression leaves values unchanged.
        let graph = graph(
            "Eval Expr Fallback",
            vec![node(
                "eval",
                "list.eval_expr",
                vec![
                    ("values", PinValue::FloatList(vec![1.0, 2.0])),
                    ("expr", PinValue::String("t +".to_string())),
                ],
            )],
            vec![],
        );
        assert_list_approx(&float_list_output(&graph, "eval", "values"), &[1.0, 2.0]);
    }

    #[test]
    fn make_vec3_broadcasts_and_curve_list_nodes() {
        let graph = graph(
            "Point Lists",
            vec![
                node(
                    "points",
                    "list.make_vec3",
                    vec![
                        ("xs", PinValue::FloatList(vec![0.0, 1.0, 2.0])),
                        ("ys", PinValue::FloatList(vec![5.0])),
                        ("zs", PinValue::FloatList(vec![])),
                    ],
                ),
                node(
                    "polyline",
                    "list.polyline_from_points",
                    vec![
                        (
                            "points",
                            PinValue::Vec3List(vec![
                                Vec3::new(0.0, 0.0, 0.0),
                                Vec3::new(1.0, 0.0, 0.0),
                                Vec3::new(1.0, 1.0, 0.0),
                            ]),
                        ),
                        ("closed", PinValue::Bool(true)),
                    ],
                ),
                node(
                    "nurbs",
                    "list.nurbs_from_points",
                    vec![
                        (
                            "points",
                            PinValue::Vec3List(vec![
                                Vec3::new(0.0, 0.0, 0.0),
                                Vec3::new(2.0, 0.0, 3.0),
                                Vec3::new(5.0, 0.0, 4.0),
                                Vec3::new(8.0, 0.0, 0.0),
                            ]),
                        ),
                        ("samples", PinValue::Int(16)),
                    ],
                ),
                node(
                    "line",
                    "curve.line",
                    vec![
                        ("start", PinValue::Vec3(Vec3::zero())),
                        ("end", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                    ],
                ),
                node(
                    "divide",
                    "list.curve_divide",
                    vec![("count", PinValue::Int(6))],
                ),
            ],
            vec![wire("w1", "line", "curve", "divide", "curve")],
        );

        assert_eq!(
            vec3_list_output(&graph, "points", "points"),
            vec![
                Vec3::new(0.0, 5.0, 0.0),
                Vec3::new(1.0, 5.0, 0.0),
                Vec3::new(2.0, 5.0, 0.0),
            ]
        );

        let polyline = curve_output(&graph, "polyline");
        assert_eq!(polyline.kind, CurveKind::Polyline);
        assert!(polyline.closed);
        assert_eq!(polyline.points.len(), 3);

        let nurbs = curve_output(&graph, "nurbs");
        assert_eq!(nurbs.kind, CurveKind::Nurbs);
        assert_eq!(nurbs.points.len(), 16);

        let divided = vec3_list_output(&graph, "divide", "points");
        assert_eq!(divided.len(), 6);
        assert!((divided[0].x - 0.0).abs() < 1e-9);
        assert!((divided[5].x - 10.0).abs() < 1e-9);
        assert_list_approx(
            &float_list_output(&graph, "divide", "params"),
            &[0.0, 0.2, 0.4, 0.6, 0.8, 1.0],
        );
    }

    #[test]
    fn loft_input_cardinality_is_not_silently_coerced() {
        for (kind, pin, message) in [
            ("solid.loft_sections", "a", "Wire profiles: collect.curves → loft.a"),
            ("list.loft_curve_list", "curves", "at least two"),
        ] {
            let graph = graph(
                "Loft inputs",
                vec![
                    node("bottom", "curve.rectangle", vec![]),
                    node("top", "curve.rectangle", vec![("center", PinValue::Vec3(Vec3::new(0.0, 0.0, 5.0)))]),
                    node("collect", "list.collect_curves", vec![]),
                    node("loft", kind, vec![]),
                    node("vp", "output.viewport", vec![]),
                ],
                {
                    let mut wires = vec![
                        wire("base", "bottom", "curve", "collect", "c0"),
                        wire("profiles", "collect", "curves", "loft", pin),
                        wire("out", "loft", "geometry", "vp", "geometry"),
                    ];
                    if pin == "a" {
                        wires.push(wire("tip", "top", "curve", "loft", "b"));
                    }
                    wires
                },
            );
            let result = evaluate_graph(&graph);
            assert!(result.meshes.iter().all(|m| m.triangle_count() == 0));
            assert!(result.diagnostics.iter().any(|d| d.message.contains(message)));
        }
    }

    #[test]
    fn loft_curve_list_node_lofts_a_curve_list() {
        let square = |half: f64, z: f64| {
            Curve::from_polyline(
                vec![
                    Vec3::new(-half, -half, z),
                    Vec3::new(half, -half, z),
                    Vec3::new(half, half, z),
                    Vec3::new(-half, half, z),
                ],
                true,
            )
        };
        let graph = graph(
            "Loft Curve List",
            vec![
                node(
                    "loft",
                    "list.loft_curve_list",
                    vec![
                        (
                            "curves",
                            PinValue::CurveList(vec![square(1.0, 0.0), square(2.0, 3.0)]),
                        ),
                        ("cap", PinValue::Bool(true)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            vec![wire("w1", "loft", "geometry", "vp", "geometry")],
        );
        let mesh = single_mesh(&graph);
        assert!(mesh.triangle_count() >= 16);
        assert_bbox(&mesh, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));
    }

    #[test]
    fn beams_between_and_copy_to_points() {
        let beams_graph = graph(
            "Beams Between",
            vec![
                node(
                    "beams",
                    "list.beams_between",
                    vec![
                        (
                            "starts",
                            PinValue::Vec3List(vec![
                                Vec3::new(0.0, 0.0, 0.0),
                                Vec3::new(2.0, 0.0, 0.0),
                            ]),
                        ),
                        (
                            "ends",
                            PinValue::Vec3List(vec![
                                Vec3::new(0.0, 0.0, 3.0),
                                Vec3::new(2.0, 0.0, 3.0),
                            ]),
                        ),
                        ("width", PinValue::Float(0.2)),
                        ("depth", PinValue::Float(0.2)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            vec![wire("w1", "beams", "geometry", "vp", "geometry")],
        );
        let mesh = single_mesh(&beams_graph);
        assert_eq!(mesh.triangle_count(), 24);
        assert_bbox(&mesh, Vec3::new(-0.1, -0.1, 0.0), Vec3::new(2.1, 0.1, 3.0));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 0.24).abs() < 1e-4, "volume {volume}");

        // A singleton `ends` list broadcasts against many `starts`.
        let broadcast_graph = graph(
            "Beams Broadcast",
            vec![
                node(
                    "beams",
                    "list.beams_between",
                    vec![
                        (
                            "starts",
                            PinValue::Vec3List(vec![
                                Vec3::new(0.0, 0.0, 0.0),
                                Vec3::new(1.0, 0.0, 0.0),
                            ]),
                        ),
                        ("ends", PinValue::Vec3List(vec![Vec3::new(0.0, 0.0, 2.0)])),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            vec![wire("w1", "beams", "geometry", "vp", "geometry")],
        );
        let mesh = single_mesh(&broadcast_graph);
        assert_eq!(mesh.triangle_count(), 24);

        let copy_graph = graph(
            "Copy To Points",
            vec![
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(1.0)),
                        ("depth", PinValue::Float(1.0)),
                        ("height", PinValue::Float(1.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "copies",
                    "list.copy_to_points",
                    vec![(
                        "points",
                        PinValue::Vec3List(vec![
                            Vec3::new(0.0, 0.0, 0.0),
                            Vec3::new(3.0, 0.0, 0.0),
                            Vec3::new(-3.0, 0.0, 0.0),
                        ]),
                    )],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            vec![
                wire("w1", "box", "geometry", "copies", "geometry"),
                wire("w2", "copies", "geometry", "vp", "geometry"),
            ],
        );
        let mesh = single_mesh(&copy_graph);
        assert_eq!(mesh.triangle_count(), 36);
        assert_bbox(&mesh, Vec3::new(-3.5, -0.5, -0.5), Vec3::new(3.5, 0.5, 0.5));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 3.0).abs() < 1e-4, "volume {volume}");
    }

    #[test]
    fn profile_pipeline_range_expr_vec3_nurbs_sweep() {
        // range -> eval_expr -> make_vec3 -> nurbs_from_points -> sweep_rect:
        // the tower profile curve as ~8 live nodes instead of an unrolled chain.
        let graph = graph(
            "Profile Pipeline",
            vec![
                node(
                    "t_values",
                    "list.range",
                    vec![
                        ("start", PinValue::Float(0.0)),
                        ("end", PinValue::Float(1.0)),
                        ("count", PinValue::Int(9)),
                    ],
                ),
                node(
                    "heights",
                    "list.eval_expr",
                    vec![(
                        "expr",
                        PinValue::String("6.25 * (1 - 0.85 * t^0.65)".to_string()),
                    )],
                ),
                node(
                    "xs",
                    "list.series",
                    vec![
                        ("start", PinValue::Float(0.0)),
                        ("step", PinValue::Float(1.5)),
                        ("count", PinValue::Int(9)),
                    ],
                ),
                node(
                    "ys",
                    "list.series",
                    vec![
                        ("start", PinValue::Float(0.0)),
                        ("step", PinValue::Float(0.0)),
                        ("count", PinValue::Int(1)),
                    ],
                ),
                node("points", "list.make_vec3", vec![]),
                node(
                    "nurbs",
                    "list.nurbs_from_points",
                    vec![
                        ("closed", PinValue::Bool(false)),
                        ("samples", PinValue::Int(32)),
                    ],
                ),
                node(
                    "sweep",
                    "solid.sweep_rect",
                    vec![
                        ("width", PinValue::Float(0.4)),
                        ("depth", PinValue::Float(0.2)),
                        ("up", PinValue::Vec3(Vec3::new(0.0, 1.0, 0.0))),
                    ],
                ),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("ProfileSweep".to_string()))],
                ),
            ],
            vec![
                wire("w1", "t_values", "values", "heights", "values"),
                wire("w2", "xs", "values", "points", "xs"),
                wire("w3", "ys", "values", "points", "ys"),
                wire("w4", "heights", "values", "points", "zs"),
                wire("w5", "points", "points", "nurbs", "points"),
                wire("w6", "nurbs", "curve", "sweep", "curve"),
                wire("w7", "sweep", "geometry", "vp", "geometry"),
            ],
        );

        let heights = float_list_output(&graph, "heights", "values");
        assert_eq!(heights.len(), 9);
        assert!(
            (heights[0] - 6.25).abs() < 1e-9,
            "first height {}",
            heights[0]
        );
        assert!(
            (heights[8] - 0.9375).abs() < 1e-9,
            "last height {}",
            heights[8]
        );

        let points = vec3_list_output(&graph, "points", "points");
        assert_eq!(points.len(), 9);
        assert!((points[0].z - 6.25).abs() < 1e-9);
        assert!((points[8].x - 12.0).abs() < 1e-9);
        assert!((points[8].z - 0.9375).abs() < 1e-9);

        let mesh = single_mesh(&graph);
        assert_eq!(mesh.name, "ProfileSweep");
        let bbox = mesh.bounding_box();
        // The last station sits at x = 12; the 0.4 width extends it in the
        // direction perpendicular to the end tangent (slope dz/dx ~ -0.29
        // there), so only ~0.2 * 0.28 ~ 0.056 of x extent is added:
        // max.x ~ 12.06, not the full half-width 12.2.
        assert!(
            bbox.max.x > 12.0 && bbox.max.x < 12.2,
            "max.x {}",
            bbox.max.x
        );
        assert!((bbox.min.y - (-0.1)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 0.1).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!(bbox.max.z > 6.0 && bbox.max.z < 6.6, "max.z {}", bbox.max.z);
        assert!(bbox.min.z > 0.4 && bbox.min.z < 1.1, "min.z {}", bbox.min.z);
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 0.4 && volume < 2.0, "sweep volume {volume}");
    }

    #[test]
    fn collect_curves_dynamic_concatenates_lists_and_single_pins() {
        let curve = |y: f64, z: f64| {
            Curve::from_polyline(
                vec![
                    Vec3::new(0.0, y, z),
                    Vec3::new(4.0, y, z),
                    Vec3::new(4.0, y + 2.0, z),
                ],
                false,
            )
        };
        let graph = graph(
            "Collect Curves Dynamic",
            vec![node(
                "collect",
                "list.collect_curves_dynamic",
                vec![
                    (
                        "list_a",
                        PinValue::CurveList(vec![curve(0.0, 0.0), curve(2.0, 0.0)]),
                    ),
                    ("list_b", PinValue::CurveList(vec![curve(0.0, 3.0)])),
                    ("c0", PinValue::Curve(curve(1.0, 1.0))),
                    ("c1", PinValue::Curve(Curve {
                        points: Vec::new(),
                        closed: false,
                        kind: CurveKind::Polyline,
                    })),
                    ("c2", PinValue::Curve(curve(3.0, 2.0))),
                ],
            )],
            vec![],
        );

        match output_value(&graph, "collect", "curves") {
            PinValue::CurveList(curves) => {
                // list_a (2) + list_b (1) + c0 + c2 = 5; empty c1 skipped.
                assert_eq!(curves.len(), 5);
                assert!(curves.iter().all(|curve| !curve.points.is_empty()));
            }
            other => panic!("expected CurveList from 'collect.curves', got {other:?}"),
        }
    }
}
