//! Dispatch for exact headless tools. Legacy CLI routes remain explicit.
use crate::exact_io::{load_bodies, publish_new, ExactIntakeError, InputFormat};
use crate::scene::CliResult;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use tomo_nurbs::brep::v2::{step_io, BrepBodyV2};

struct ToolArgs<'a> {
    path: &'a Path,
    values: BTreeMap<&'a str, &'a str>,
}

impl<'a> ToolArgs<'a> {
    fn new(args: &'a [String], allowed: &[&str], boolean: &[&str], usage: &str) -> CliResult<Self> {
        let (input, mut rest) = args
            .split_first()
            .filter(|(input, _)| !input.is_empty() && !input.starts_with("--"))
            .ok_or_else(|| usage.to_string())?;
        let mut values = BTreeMap::new();
        while let Some((name, tail)) = rest.split_first() {
            let name = name.as_str();
            let (value, tail) = if boolean.contains(&name) {
                ("true", tail)
            } else if allowed.contains(&name) {
                let (value, tail) = tail
                    .split_first()
                    .filter(|(value, _)| !value.is_empty() && !value.starts_with("--"))
                    .ok_or_else(|| format!("missing value for {name}"))?;
                (value.as_str(), tail)
            } else {
                return Err(format!("unknown exact option {name:?}"));
            };
            if values.insert(name, value).is_some() {
                return Err(format!("duplicate exact option {name}"));
            }
            rest = tail;
        }
        Ok(Self {
            path: Path::new(input),
            values,
        })
    }

    fn required(&self, name: &str) -> CliResult<&'a str> {
        self.values
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing required {name}"))
    }

    fn get(&self, name: &str, fallback: &'a str) -> &'a str {
        self.values.get(name).copied().unwrap_or(fallback)
    }

    fn format(&self) -> CliResult<InputFormat> {
        InputFormat::parse(self.get("--input-format", "checkpoint"))
    }

    fn positive(&self, name: &str, fallback: &'a str) -> CliResult<f64> {
        self.get(name, fallback)
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.)
            .ok_or_else(|| format!("{name} needs a finite positive value in metres"))
    }

    fn bounded_count(&self, name: &str, fallback: &'a str) -> CliResult<u32> {
        self.get(name, fallback)
            .parse::<u32>()
            .ok()
            .filter(|n| (8..=4096).contains(n))
            .ok_or_else(|| format!("{name} needs an integer from 8 to 4096"))
    }

    fn bodies(&self) -> CliResult<Vec<BrepBodyV2>> {
        load_bodies(self.path, self.format()?).map_err(|err| err.to_string())
    }

    fn flag(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }
}

pub(crate) fn run_exact_step(args: &[String]) -> CliResult<Value> {
    let options = ToolArgs::new(
        args,
        &["--input-format", "--body-id", "--schema", "--out"],
        &[],
        "kernel step <input> --out <new.step> [--body-id ID] [--schema ap214|ap242]",
    )?;
    let schema_name = options.get("--schema", "ap242");
    let schema = match schema_name {
        "ap214" => step_io::StepSchema::Ap214,
        "ap242" => step_io::StepSchema::Ap242,
        _ => return Err("STEP schema must be ap214 or ap242".into()),
    };
    let output = Path::new(options.required("--out")?);
    if !matches!(crate::scene::extension(output).as_str(), "step" | "stp") {
        return Err("exact STEP output requires a .step or .stp file".into());
    }
    let bodies = options.bodies()?;
    let body = match options.values.get("--body-id") {
        Some(id) => bodies
            .iter()
            .find(|body| body.id.0 == *id)
            .ok_or("exact STEP body ID was not found")?,
        None if bodies.len() == 1 => &bodies[0],
        None => return Err("multiple exact bodies; use --body-id explicitly".into()),
    };
    let step = step_io::write_step(body, schema).map_err(|error| error.to_string())?;
    if step.len() > 16 * 1024 * 1024 {
        return Err("exact STEP exceeds the CLI output byte cap".into());
    }
    publish_new(output, step.as_bytes())?;
    Ok(json!({
        "ok":true, "command":"kernel step", "schema":schema_name, "body_id":body.id,
        "bytes":step.len(),"out":output
    }))
}

/// Native SketchUp geometry-only output; never the legacy display-mesh exporter.
/// The library independently validates native face-loop geometry before publication.
pub(crate) fn run_skp_export(args: &[String]) -> CliResult<Value> {
    let options = ToolArgs::new(
        args,
        &["--input-format", "--body-id", "--out"],
        &[],
        "kernel skp-export <input> --out <new.skp> [--body-id ID]",
    )?;
    let output = Path::new(options.required("--out")?);
    if crate::scene::extension(output) != "skp" {
        return Err("exact SKP output requires a .skp file".into());
    }
    let bodies = options.bodies()?;
    let body = match options.values.get("--body-id") {
        Some(id) => bodies
            .iter()
            .find(|body| body.id.0 == *id)
            .ok_or("exact SKP body ID was not found")?,
        None if bodies.len() == 1 => &bodies[0],
        None => return Err("multiple exact bodies; use --body-id explicitly".into()),
    };
    let bytes = tomo_skp::export_skp_exact_body(body).map_err(|error| error.to_string())?;
    if bytes.len() > crate::exact_io::MAX_EXACT_READ_BYTES {
        return Err("exact SKP exceeds the CLI input/output byte cap".into());
    }
    publish_new(output, &bytes)?;
    Ok(json!({
        "ok":true, "command":"kernel skp-export", "scope":"single-closed-planar-body",
        "format":"native-vff", "geometry_only":true, "body_id":body.id,
        "bytes":bytes.len(), "out":output
    }))
}

/// Decode source-level native SKP face loops and promote all reachable exact
/// geometry as one undoable transaction into a fresh strict v2 checkpoint.
/// Source IDs are returned alongside topology lineage; appearance and scene
/// document graph editing are not covered by this geometry-only route.
pub(crate) fn run_skp_import(args: &[String]) -> CliResult<Value> {
    use tomo_nurbs::brep::v2::session::KernelSessionV2;
    let options = ToolArgs::new(
        args,
        &["--namespace", "--checkpoint-out"],
        &[],
        "kernel skp-import <native.skp> --checkpoint-out <new.json> [--namespace ID]",
    )?;
    if crate::scene::extension(options.path) != "skp" {
        return Err("exact SKP import requires a .skp input file".into());
    }
    let bytes =
        crate::exact_io::read_limited_bytes(options.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let output = Path::new(options.required("--checkpoint-out")?);
    let namespace = options.get("--namespace", "cli-native-skp");
    let import_options = tomo_skp::SkpImportOptions {
        include_hidden_layers: true,
        ..Default::default()
    };
    let plan = tomo_skp::prepare_skp_exact_vff_batch(namespace, &bytes, &import_options)
        .map_err(|error| error.to_string())?;
    if plan.bodies.is_empty() {
        return Err("exact SKP contains no supported reachable solid bodies".into());
    }
    let mut session =
        KernelSessionV2::new("cli-native-skp-import").map_err(|error| error.to_string())?;
    let body_count = plan.bodies.len();
    let sources = plan.sources;
    session
        .import_bodies_atomic_at(0, plan.bodies)
        .map_err(|error| error.to_string())?;
    let checkpoint = session
        .export_checkpoint_json()
        .map_err(|error| error.to_string())?;
    if checkpoint.len() > crate::exact_io::MAX_EXACT_READ_BYTES {
        return Err("exact SKP checkpoint exceeds the CLI input/output byte cap".into());
    }
    let reopened = KernelSessionV2::import_checkpoint_json("cli-native-skp-cold-read", &checkpoint)
        .map_err(|error| error.to_string())?;
    if reopened.revision() != session.revision()
        || reopened.history_depths() != session.history_depths()
        || !reopened.entities().eq(session.entities())
        || reopened.document_graph() != session.document_graph()
    {
        return Err("new SKP checkpoint did not preserve the exact session".into());
    }
    publish_new(output, checkpoint.as_bytes())?;
    Ok(json!({
        "ok":true, "command":"kernel skp-import", "scope":"exact-reachable-geometry",
        "format":"native-vff", "geometry_only":true, "revision":session.revision(),
        "body_count":body_count, "sources":sources, "checkpoint_out":output
    }))
}

pub(crate) fn run_lint(args: &[String]) -> CliResult<Value> {
    let options = ToolArgs::new(
        args,
        &["--input-format", "--tol-m", "--min-wall-m"],
        &["--require-closed", "--check-intersections"],
        "lint <input> [--input-format checkpoint|brep-v2|step-v2] [--min-wall-m metres]",
    )?;
    let lint = crate::lint_v2::LintOptions {
        tolerance_m: options.positive("--tol-m", "1e-9")?,
        min_wall_m: if options.values.contains_key("--min-wall-m") {
            Some(options.positive("--min-wall-m", "")?)
        } else {
            None
        },
        require_closed: options.flag("--require-closed"),
        check_intersections: options.flag("--check-intersections"),
    };
    match load_bodies(options.path, options.format()?) {
        Ok(bodies) => {
            let bodies: Vec<_> = bodies.iter().collect();
            Ok(crate::lint_v2::lint_bodies(&bodies, lint))
        }
        Err(ExactIntakeError::Geometry(error)) => {
            Ok(crate::lint_v2::lint_input_error(&error, lint))
        }
        Err(ExactIntakeError::UnsupportedScene(reason)) => Ok(crate::lint_v2::lint_input_error(
            &tomo_nurbs::brep::v2::BrepV2Error::UnsupportedGeometry {
                operation: "lint",
                reason: reason.into(),
            },
            lint,
        )),
        Err(ExactIntakeError::Input(message)) => Err(message),
    }
}

pub(crate) fn run_render(args: &[String]) -> CliResult<Value> {
    use crate::render::{
        exact::{render_exact_bodies, ExactRasterOptions, ExactView},
        Bg,
    };
    let options = ToolArgs::new(
        args,
        &[
            "--input-format",
            "--out",
            "--views",
            "--width",
            "--height",
            "--chord-m",
            "--bg",
        ],
        &[],
        "render-exact <input> --out <new.png> [--views 4view|front|top|right|iso]",
    )?;
    let output = Path::new(options.required("--out")?);
    if crate::scene::extension(output) != "png" {
        return Err("exact CPU preview requires a .png output path".into());
    }
    let view_name = options.get("--views", "4view");
    let view = ExactView::parse(match view_name {
        "quad" => "4view",
        "isometric" => "iso",
        other => other,
    })?;
    let background = match options.get("--bg", "light") {
        "light" => Bg::Light,
        "dark" => Bg::Dark,
        _ => return Err("background must be light or dark".into()),
    };
    let chord_tolerance = options.positive("--chord-m", "0.001")?;
    let width = options.bounded_count("--width", "1200")?;
    let height = options.bounded_count("--height", "600")?;
    let bodies = options.bodies()?;
    let references: Vec<_> = bodies.iter().collect();
    let raster = render_exact_bodies(
        &references,
        ExactRasterOptions {
            width,
            height,
            view,
            chord_tolerance,
            background,
        },
    )?;
    publish_new(output, &raster.png)?;
    Ok(json!({
        "ok":true, "command":"render-exact", "out":output,
        "views":view.name(), "width":width, "height":height, "bytes":raster.png.len(),
        "body_count":bodies.len(), "chord_tolerance_m":chord_tolerance,
        "triangle_count_for_display":raster.triangle_count,
        "edge_segment_count_for_display":raster.edge_segment_count,
        "raster_visit_budget_used":raster.projection_visit_budget, "gpu":false,
    }))
}
