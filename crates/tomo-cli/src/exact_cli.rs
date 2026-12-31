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

#[path = "ifc_cli.rs"]
mod ifc_cli;
/// Read-only exact room extraction for world-XY source rings. Input order
/// does not dictate room order; the kernel returns canonical containment order.
pub(crate) fn run_room_areas(args: &[String]) -> CliResult<Value> {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelLocalPlaneV2};
    let args = ToolArgs::new(
        args,
        &["--rings", "--expect-revision"],
        &[],
        "usage: tomo3d kernel room-areas <checkpoint> --rings ID,ID --expect-revision N",
    )?;
    let ids = args
        .required("--rings")?
        .split(',')
        .map(|s| EntityIdV2(s.to_string()))
        .collect::<Vec<_>>();
    if ids.is_empty() || ids.len() > 256 || ids.iter().any(|id| id.0.is_empty()) {
        return Err("expected 1..256 comma-separated nonempty ring IDs".into());
    }
    let revision = args
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "invalid revision".to_string())?;
    let session = crate::exact_io::load_checkpoint(args.path)?;
    if session.revision() != revision {
        return Err("checkpoint revision mismatch".into());
    }
    let plane = KernelLocalPlaneV2 {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    };
    let cert = session
        .room_area_certificates(&ids, plane)
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"revision":revision,"chart":"world_xy","area_unit":"m2","regions":cert.iter().map(|c|
        json!({"lower":c.lower,"upper":c.upper,"midpoint":c.midpoint()})).collect::<Vec<_>>() }),
    )
}

pub(crate) fn run_ifc_export(args: &[String]) -> CliResult<Value> {
    ifc_cli::run(args)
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
    let bodies = if options.format()? == InputFormat::Checkpoint {
        if let Some(id) = options.values.get("--body-id") {
            vec![crate::exact_io::selected_step_body(options.path, id).map_err(|e| e.to_string())?]
        } else {
            options.bodies()?
        }
    } else {
        options.bodies()?
    };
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

/// Bounded read-only diagnostic inventory. A complete recognised decode is
/// not the same as a certified promotable closed solid.
pub(crate) fn run_skp_inspect(args: &[String]) -> CliResult<Value> {
    let options = ToolArgs::new(
        args,
        &[],
        &["--include-hidden"],
        "kernel skp-inspect-exact <native.skp> [--include-hidden]",
    )?;
    if crate::scene::extension(options.path) != "skp" {
        return Err("native .skp input required".into());
    }
    let bytes =
        crate::exact_io::read_limited_bytes(options.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let opts = tomo_skp::SkpImportOptions {
        include_hidden_layers: options.flag("--include-hidden"),
        ..Default::default()
    };
    let doc = tomo_skp::inspect_skp_exact_vff(&bytes, &opts).map_err(|e| e.to_string())?;
    let describe = |d: &tomo_skp::SkpExactDefinition| {
        json!({"name":d.name,"guid":d.guid,"is_group":d.is_group,
        "vertices":d.vertices_m.len(),"edges":d.edges.len(),"faces":d.faces.len(),
        "instances":d.instances,"complete_source_geometry":d.complete_source_geometry})
    };
    let result = json!({"inspection_only":true,"recognized_inventory_only":true,"version":doc.version,
      "root":describe(&doc.root),"definitions":doc.definitions.iter().map(|(id,d)|json!({"source_id":id,"record":describe(d)})).collect::<Vec<_>>(),
      "diagnostics":doc.diagnostics,"recognized_complete":doc.diagnostics.is_empty()&&doc.root.complete_source_geometry&&doc.definitions.values().all(|d|d.complete_source_geometry)});
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > 1024 * 1024
    {
        return Err("SKP diagnostic report exceeds 1 MiB output budget".into());
    }
    Ok(result)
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
        &["--allow-cardinal-reflection"],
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
    let plan = tomo_skp::prepare_skp_exact_vff_batch_with_profile(
        namespace,
        &bytes,
        &import_options,
        options.flag("--allow-cardinal-reflection"),
    )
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
    if checkpoint.len() > crate::exact_io::MAX_NATIVE_CHECKPOINT_BYTES {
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
        &["--input-format", "--tol-m", "--min-wall-m", "--pair-budget"],
        &["--require-closed", "--check-intersections"],
        "lint <input> [--input-format checkpoint|brep-v2|step-v2] [--min-wall-m metres]",
    )?;
    let pair_budget = if let Some(raw) = options.values.get("--pair-budget") {
        if !options.flag("--check-intersections") {
            return Err("--pair-budget requires --check-intersections".into());
        }
        Some(
            raw.parse::<usize>()
                .ok()
                .filter(|n| (1..=crate::lint_v2::MAX_EXPLICIT_PAIRS).contains(n))
                .ok_or("--pair-budget must be an integer from 1 to 128")?,
        )
    } else {
        None
    };
    let lint = crate::lint_v2::LintOptions {
        tolerance_m: options.positive("--tol-m", "1e-9")?,
        min_wall_m: if options.values.contains_key("--min-wall-m") {
            Some(options.positive("--min-wall-m", "")?)
        } else {
            None
        },
        require_closed: options.flag("--require-closed"),
        check_intersections: options.flag("--check-intersections"),
        pair_budget,
    };
    let report = match options.format()? {
        InputFormat::Checkpoint => crate::lint_v2::lint_checkpoint(options.path, lint),
        format => load_bodies(options.path, format).map(|bodies| {
            let bodies: Vec<_> = bodies.iter().collect();
            crate::lint_v2::lint_bodies(&bodies, lint)
        }),
    };
    match report {
        Ok(report) => Ok(report),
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

/// Read-only pair of explicitly named world-cardinal rectangular solids.
pub(crate) fn run_clearance(args: &[String]) -> CliResult<Value> {
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    let options = ToolArgs::new(
        args,
        &["--a", "--b", "--min-m", "--tol-m", "--expect-revision"],
        &[],
        "clearance <checkpoint> --a ID --b ID --min-m metres [--expect-revision N]",
    )?;
    let (a, b) = (options.required("--a")?, options.required("--b")?);
    if a == b || a.trim().is_empty() || b.trim().is_empty() {
        return Err("clearance needs two distinct nonempty live body IDs".into());
    }
    let minimum = options.positive("--min-m", "")?;
    let tolerance = options.positive("--tol-m", "1e-9")?;
    let session = crate::exact_io::load_checkpoint(options.path)?;
    if let Some(expected) = options.values.get("--expect-revision") {
        let expected: u64 = expected.parse().map_err(|_| "invalid expected revision")?;
        if expected != session.revision() {
            return Err("clearance checkpoint revision mismatch".into());
        }
    }
    if session.document_graph().is_some_and(|g| {
        !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
    }) {
        return Ok(json!({"schema":"tomo.clearance/1","command":"clearance",
            "ok":false,"status":"unverified","scope":"explicit_body_pair",
            "revision":session.revision(),"a":a,"b":b,"minimum_m":minimum,
            "diagnostic":{"code":"unsupported_scene",
                "reason":"definitions, instances or source omissions are outside flat pair scope"}}));
    }
    let a = session
        .body(&EntityIdV2(a.into()))
        .map_err(|e| e.to_string())?;
    let b = session
        .body(&EntityIdV2(b.into()))
        .map_err(|e| e.to_string())?;
    let mut report = crate::lint_v2::clearance_pair(a, b, minimum, tolerance);
    report["revision"] = json!(session.revision());
    Ok(report)
}

/// Explicit single-body parallel-ray footprint on world horizontal receiver.
/// No inferred sun direction, time, sky, union, scene visibility or 3D envelope.
pub(crate) fn run_shadow(args: &[String]) -> CliResult<Value> {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::placement::PlacementError;
    use tomo_nurbs::brep::v2::{
        boolean::classify::PointLocation, command::EntityIdV2,
        projection::directional_shadow_on_horizontal_plane, BrepV2Error,
    };
    const SOURCE_VERTEX_CAP: usize = 128;
    const SOURCE_ID_BYTES: usize = 128 * 1024;
    fn finite(raw: &str, field: &str) -> CliResult<f64> {
        raw.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{field} requires finite numeric values"))
    }
    fn tuple<const N: usize>(raw: &str, field: &str) -> CliResult<[f64; N]> {
        let mut result = [0.; N];
        let mut fields = raw.split(',');
        for v in &mut result {
            *v = finite(
                fields
                    .next()
                    .ok_or_else(|| format!("{field} requires {N} comma-delimited values"))?,
                field,
            )?;
        }
        if fields.next().is_some() {
            return Err(format!("{field} requires {N} comma-delimited values"));
        }
        Ok(result)
    }
    let options = ToolArgs::new(
        args,
        &[
            "--body-id",
            "--receiver-z-m",
            "--ray",
            "--point-xy-m",
            "--tol-m",
            "--expect-revision",
        ],
        &[],
        "shadow-exact <checkpoint> --body-id ID --receiver-z-m Z --ray DX,DY,DZ [--point-xy-m X,Y]",
    )?;
    let id = options.required("--body-id")?;
    if id.trim().is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
        return Err("shadow-exact requires one bounded explicit live body ID".into());
    }
    let z = finite(options.required("--receiver-z-m")?, "--receiver-z-m")?;
    let ray = tuple::<3>(options.required("--ray")?, "--ray")?;
    let point = options
        .values
        .get("--point-xy-m")
        .map(|v| tuple::<2>(v, "--point-xy-m"))
        .transpose()?;
    let tolerance = options.positive("--tol-m", "1e-9")?;
    let session = crate::exact_io::load_checkpoint(options.path)?;
    if let Some(expected) = options.values.get("--expect-revision") {
        let expected: u64 = expected.parse().map_err(|_| "invalid expected revision")?;
        if expected != session.revision() {
            return Err("shadow-exact checkpoint revision mismatch".into());
        }
    }
    let mut report = json!({"schema":"tomo.directional-shadow/1","command":"shadow-exact",
        "ok":false,"status":"unverified","scope":"single_body_parallel_directional_projection",
        "revision":session.revision(),"body_id":id,"receiver_plane":"world_horizontal",
        "receiver_z_m":z,"ray_direction":ray,"tolerance_m":tolerance,
        "astronomical_model":false,"scene_union":false,"ring":null,"point":null});
    let refusal = |mut r: Value, status: &str, code: &str, reason: String| {
        r["status"] = json!(status);
        r["diagnostic"] = json!({"code":code,"reason":reason});
        r
    };
    let proof_error = |r: Value, e: BrepV2Error| {
        let (status, code) = match &e {
            BrepV2Error::UnsupportedGeometry { .. } => ("unverified", "unsupported_geometry"),
            BrepV2Error::UnsupportedDegeneracy { .. } => ("unverified", "uncertified_degeneracy"),
            BrepV2Error::UnsupportedInterchange(_) => ("unverified", "unsupported_exchange"),
            BrepV2Error::Placement(PlacementError::PrecisionLoss) => {
                ("unverified", "world_precision")
            }
            BrepV2Error::InvalidParameter { .. } => ("invalid", "invalid_parameter"),
            _ => ("invalid", "invalid_geometry"),
        };
        refusal(r, status, code, e.to_string())
    };
    if session.document_graph().is_some_and(|g| {
        !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
    }) {
        return Ok(refusal(
            report,
            "unverified",
            "unsupported_scene",
            "instances, definitions or source omissions outside the flat single-body scope".into(),
        ));
    }
    let body = session
        .body(&EntityIdV2(id.into()))
        .map_err(|e| e.to_string())?;
    let id_bytes = body
        .vertices
        .iter()
        .fold(body.id.0.len(), |n, v| n.saturating_add(v.id.0.len()));
    if body.vertices.len() > SOURCE_VERTEX_CAP || id_bytes > SOURCE_ID_BYTES {
        return Ok(refusal(
            report,
            "unverified",
            "source_budget",
            "source vertices or IDs exceed the CLI query budget".into(),
        ));
    }
    let footprint = match directional_shadow_on_horizontal_plane(
        body,
        z,
        Vec3::new(ray[0], ray[1], ray[2]),
        tolerance,
    ) {
        Ok(h) => h,
        Err(e) => return Ok(proof_error(report, e)),
    };
    let classification = match point {
        Some(xy) => match footprint.classify_xy(xy) {
            Ok(location) => Some(json!({"xy_m":xy,"classification":match location{
                PointLocation::Inside=>"inside", PointLocation::Boundary=>"boundary",PointLocation::Outside=>"outside",
            }})),
            Err(e) => return Ok(proof_error(report, e)),
        },
        None => None,
    };
    report["body_id"] = json!(footprint.body());
    report["receiver_z_m"] = json!(footprint.receiver_z());
    report["proof"] = json!("certified_convex_planar_line_solid_projection");
    report["ring_order"] = json!("ccw_no_duplicate_closure");
    report["ring"] = json!(footprint
        .ring()
        .iter()
        .map(|v| json!({"xy_m":v.xy,"source_vertex_ids":v.sources}))
        .collect::<Vec<_>>());
    report["point"] = json!(classification);
    report["status"] = json!("verified");
    report["ok"] = json!(true);
    Ok(report)
}

pub(crate) fn run_render(args: &[String]) -> CliResult<Value> {
    use crate::render::{
        environment::SceneRenderOptions,
        exact::{
            render_exact_assembly, render_exact_assembly_with_batch_limit, render_exact_bodies,
            render_exact_curves, ExactRasterOptions, ExactStyle, ExactView,
        },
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
            "--style",
            "--scene",
            "--assembly-batch-bodies",
        ],
        &["--assembly-view"],
        "render-exact <input> --out <new.png> [--views 4view|front|top|right|iso|low-iso|ground|camera] [--scene scene.json] [--style edges|shaded] [--assembly-view] [--assembly-batch-bodies 1024]",
    )?;
    let output = Path::new(options.required("--out")?);
    if crate::scene::extension(output) != "png" {
        return Err("exact CPU preview requires a .png output path".into());
    }
    let environment = options
        .values
        .get("--scene")
        .map(|path| {
            let input = crate::exact_io::read_limited_utf8(
                Path::new(path),
                crate::exact_io::MAX_EXACT_READ_BYTES,
            )?;
            SceneRenderOptions::parse(&input)
        })
        .transpose()?;
    let explicit_camera = environment.and_then(|e| e.camera).is_some();
    let view_name = options.get("--views", if explicit_camera { "camera" } else { "4view" });
    let view = ExactView::parse(match view_name {
        "quad" => "4view",
        "isometric" => "iso",
        other => other,
    })?;
    if (view == ExactView::Camera) != explicit_camera {
        return Err(
            "camera view requires a scene camera, and a scene camera requires camera view".into(),
        );
    }
    let background = match options.get("--bg", "light") {
        "light" => Bg::Light,
        "dark" => Bg::Dark,
        _ => return Err("background must be light or dark".into()),
    };
    let chord_tolerance = options.positive("--chord-m", "0.001")?;
    let width = options.bounded_count("--width", "1200")?;
    let height = options.bounded_count("--height", "600")?;
    let style = ExactStyle::parse(options.get("--style", "edges"))?;
    let ro = ExactRasterOptions {
        width,
        height,
        view,
        chord_tolerance,
        background,
        style,
        environment,
    };
    use tomo_nurbs::brep::v2::{command::KernelEntityV2, Curve3D};
    let assembly = options.values.contains_key("--assembly-view");
    if assembly && options.format()? != InputFormat::Checkpoint {
        return Err("assembly view requires a native checkpoint".into());
    }
    if !assembly && options.values.contains_key("--assembly-batch-bodies") {
        return Err("--assembly-batch-bodies requires --assembly-view".into());
    }
    let batch_limit = options
        .get("--assembly-batch-bodies", "1024")
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=crate::render::exact::MAX_RENDER_ASSEMBLY_BODIES).contains(n))
        .ok_or_else(|| {
            format!(
                "--assembly-batch-bodies needs an integer from 1 to {}",
                crate::render::exact::MAX_RENDER_ASSEMBLY_BODIES
            )
        })?;
    let bodies = if options.format()? == InputFormat::Checkpoint {
        let session = if assembly {
            crate::exact_io::load_selected_checkpoint(options.path)?
        } else {
            crate::exact_io::flat_render_checkpoint(options.path).map_err(|e| e.to_string())?
        };
        if assembly && session.document_graph().is_some() {
            let (raster, inventory) = if options.flag("--assembly-batch-bodies") {
                crate::render::exact::render_document_assembly_with_batch_limit(
                    &session,
                    ro,
                    batch_limit,
                )?
            } else {
                crate::render::exact::render_document_assembly(&session, ro)?
            };
            publish_new(output, &raster.png)?;
            let profile = if inventory.affine_occurrence_body_count > 0 {
                "bounded_native_document_affine_assembly"
            } else {
                "bounded_native_document_translation_assembly"
            };
            let mut receipt = json!({"ok":true,"command":"render-exact","out":output,"views":view.name(),"width":width,"height":height,"bytes":raster.png.len(),"body_count":inventory.model_body_count+inventory.occurrence_body_count-inventory.hidden_body_count,"profile":profile,"assembly":inventory,"chord_tolerance_m":chord_tolerance,"triangle_count_for_display":raster.triangle_count,"edge_segment_count_for_display":raster.edge_segment_count,"raster_visit_budget_used":raster.projection_visit_budget,"gpu":false});
            if let Some(partition) = raster.assembly_partition {
                receipt["assembly_partition"] = partition;
            }
            if let Some(scene) = environment {
                receipt["scene"] = json!(scene);
            }
            if let Some(shadow) = raster.directional_shadow {
                receipt["directional_shadow"] = shadow;
            }
            if let Some(camera) = raster.camera {
                receipt["camera"] = camera;
            }
            if let Some(projection) = raster.orthographic_projection {
                receipt["orthographic_projection"] = projection;
            }
            if style == ExactStyle::Shaded {
                receipt["display_style"] = json!("shaded");
            }
            return Ok(receipt);
        }
        if session
            .entities()
            .any(|(_, e)| matches!(e, KernelEntityV2::Curve { .. }))
        {
            if assembly {
                return Err("assembly view requires all native bodies; use standalone curve preview separately".into());
            }
            if environment.and_then(|e| e.sun).is_some() {
                return Err("scene sunlight requires native body surfaces".into());
            }
            let mut rows = Vec::new();
            let (mut line_count, mut circle_count) = (0usize, 0usize);
            for (id, e) in session.entities() {
                if rows.len() == 1024 {
                    return Err("exact curve render count exceeded".into());
                }
                let KernelEntityV2::Curve { curve, .. } = e else {
                    return Err("exact render refuses mixed body/point and curve checkpoint".into());
                };
                match curve {
                    Curve3D::Line { .. } => line_count += 1,
                    Curve3D::Circle { .. } => circle_count += 1,
                    _ => {
                        return Err(
                            "exact render curve profile admits only native Line and Circle".into(),
                        );
                    }
                };
                rows.push((id, curve));
            }
            let raster = render_exact_curves(&rows, ro)?;
            publish_new(output, &raster.png)?;
            let mut receipt = json!({"ok":true,"command":"render-exact","out":output,"views":view.name(),"width":width,"height":height,"bytes":raster.png.len(),
                "body_count":0,"curve_count":rows.len(),"line_count":line_count,"circle_count":circle_count,"profile":"curve_only_line_circle",
                "chord_tolerance_m":chord_tolerance,"triangle_count_for_display":0,"edge_segment_count_for_display":raster.edge_segment_count,
                "raster_visit_budget_used":raster.projection_visit_budget,"gpu":false});
            if let Some(scene) = environment {
                receipt["scene"] = json!(scene);
            }
            if let Some(shadow) = raster.directional_shadow {
                receipt["directional_shadow"] = shadow;
            }
            if let Some(camera) = raster.camera {
                receipt["camera"] = camera;
            }
            if let Some(projection) = raster.orthographic_projection {
                receipt["orthographic_projection"] = projection;
            }
            return Ok(receipt);
        }
        if assembly {
            // Keep the authoritative session live and borrow its B-Reps. The
            // renderer materializes only its bounded display partitions.
            let references =
                crate::exact_io::assembly_bodies(&session).map_err(|e| e.to_string())?;
            let raster = if options.flag("--assembly-batch-bodies") {
                render_exact_assembly_with_batch_limit(&references, ro, batch_limit)?
            } else {
                render_exact_assembly(&references, ro)?
            };
            publish_new(output, &raster.png)?;
            let mut receipt = json!({
                "ok":true, "command":"render-exact", "out":output,
                "views":view.name(), "width":width, "height":height, "bytes":raster.png.len(),
                "body_count":references.len(), "chord_tolerance_m":chord_tolerance,
                "triangle_count_for_display":raster.triangle_count,
                "edge_segment_count_for_display":raster.edge_segment_count,
                "raster_visit_budget_used":raster.projection_visit_budget,
                "profile":"bounded_all_body_assembly", "gpu":false,
            });
            if let Some(partition) = raster.assembly_partition {
                receipt["assembly_partition"] = partition;
            }
            if let Some(scene) = environment {
                receipt["scene"] = json!(scene);
            }
            if let Some(shadow) = raster.directional_shadow {
                receipt["directional_shadow"] = shadow;
            }
            if let Some(camera) = raster.camera {
                receipt["camera"] = camera;
            }
            if let Some(projection) = raster.orthographic_projection {
                receipt["orthographic_projection"] = projection;
            }
            if style == ExactStyle::Shaded {
                receipt["display_style"] = json!("shaded");
            }
            return Ok(receipt);
        }
        crate::exact_io::checkpoint_bodies(&session).map_err(|e| e.to_string())?
    } else {
        options.bodies()?
    };
    let references: Vec<_> = bodies.iter().collect();
    let raster = render_exact_bodies(&references, ro)?;
    publish_new(output, &raster.png)?;
    let mut receipt = json!({
        "ok":true, "command":"render-exact", "out":output,
        "views":view.name(), "width":width, "height":height, "bytes":raster.png.len(),
        "body_count":bodies.len(), "chord_tolerance_m":chord_tolerance,
        "triangle_count_for_display":raster.triangle_count,
        "edge_segment_count_for_display":raster.edge_segment_count,
        "raster_visit_budget_used":raster.projection_visit_budget, "gpu":false,
    });
    if let Some(scene) = environment {
        receipt["scene"] = json!(scene);
    }
    if let Some(shadow) = raster.directional_shadow {
        receipt["directional_shadow"] = shadow;
    }
    if let Some(camera) = raster.camera {
        receipt["camera"] = camera;
    }
    if let Some(projection) = raster.orthographic_projection {
        receipt["orthographic_projection"] = projection;
    }
    if style == ExactStyle::Shaded {
        receipt["display_style"] = json!("shaded");
    }
    Ok(receipt)
}
#[path = "section_cli.rs"]
mod section_cli;
pub(crate) use section_cli::{mcp_descriptor as section_descriptor, mcp_section};
pub(crate) fn run_section(args: &[String]) -> CliResult<Value> {
    section_cli::run(args)
}
#[path = "tonurbs_cli.rs"]
mod tonurbs_cli;
pub(crate) fn run_tonurbs(args: &[String]) -> CliResult<Value> {
    tonurbs_cli::run(args)
}

pub(crate) use tonurbs_cli::{mcp_closed as mcp_closed_subd, mcp_descriptor as subd_descriptor};
pub(crate) fn run_subd_refinement(args: &[String]) -> CliResult<Value> {
    tonurbs_cli::run_refinement(args)
}

pub(crate) fn run_ifc_export_model(args: &[String]) -> CliResult<Value> {
    ifc_cli::run_model(args)
}

#[cfg(test)]
mod j1_room_tests {
    use super::*;
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelEntityV2},
        session::KernelSessionV2,
        Curve3D,
    };
    #[test]
    fn room_area_cli_cold_checkpoint_exact_and_unchanged() {
        let mut s = KernelSessionV2::new("room-cli").unwrap();
        let records = [("outer", 4.), ("hole", 2.), ("island", 1.)]
            .into_iter()
            .map(|(name, radius)| KernelEntityV2::Curve {
                id: EntityIdV2(name.into()),
                curve: Curve3D::Circle {
                    frame: Plane {
                        origin: Vec3::new(500_000., 4_000_000., 0.),
                        ..Plane::xy()
                    },
                    radius,
                },
            })
            .collect();
        s.import_entities_atomic_at(0, records).unwrap();
        let cp = s.export_checkpoint_json().unwrap();
        let path = std::env::temp_dir().join(format!("tomo-j1-room-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(&path, &cp).unwrap();
        let args = vec![
            path.to_string_lossy().into_owned(),
            "--rings".into(),
            "island,hole,outer".into(),
            "--expect-revision".into(),
            "1".into(),
        ];
        let out = run_room_areas(&args).unwrap();
        let areas = out["regions"].as_array().unwrap();
        assert_eq!(areas.len(), 2);
        for (region, expected) in areas
            .iter()
            .zip([12. * std::f64::consts::PI, std::f64::consts::PI])
        {
            assert!(region["lower"].as_f64().unwrap() <= expected);
            assert!(region["upper"].as_f64().unwrap() >= expected);
            assert!((region["midpoint"].as_f64().unwrap() - expected).abs() < 1e-6);
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), cp);
        let mut stale = args.clone();
        *stale.last_mut().unwrap() = "2".into();
        assert!(run_room_areas(&stale).is_err());
        std::fs::remove_file(path).unwrap();
    }
}

#[path = "native_3dm_cli.rs"]
mod native_3dm_cli;
pub(crate) use native_3dm_cli::{run_export as run_3dm_export, run_import as run_3dm_import};

#[path = "native_dwg_reference_cli.rs"]
mod native_dwg_reference_cli;
pub(crate) use native_dwg_reference_cli::{
    import as run_dwg_reference_import, inspect as run_dwg_reference_inspect,
    project as run_dwg_reference_project,
};
#[path = "dxf_architectural_cli.rs"]
mod dxf_architectural_cli;
#[path = "native_dxf_cli.rs"]
mod native_dxf_cli;
pub(crate) use dxf_architectural_cli::{
    building_evidence as run_dxf_building_evidence, line_loops as run_dxf_line_loops,
    source_evidence as run_dxf_architectural_evidence,
};
pub(crate) use native_dxf_cli::{
    attributed_review as run_dxf_attributed_review, import as run_dxf_import,
    inspect as run_dxf_inspect, inspect_attributed_review as run_dxf_attributed_inspect,
    label_locators as run_dxf_label_locators, prepare_source_pages as run_dxf_prepare_source_pages,
    source_audit as run_dxf_source_audit,
};

pub(crate) fn run_3dm_metadata(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &[], &[], "kernel 3dm-metadata <input.3dm>")?;
    if crate::scene::extension(a.path) != "3dm" {
        return Err("native .3dm required".into());
    }
    let bytes = crate::exact_io::read_limited_bytes(a.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let report =
        tomo_nurbs::io_3dm_v2::read_native_3dm_metadata(&bytes).map_err(|e| e.to_string())?;
    let out = json!({"inspection_only":true,"metadata_profile":"standard_units_text_dot","report":report});
    if serde_json::to_vec(&out).map_err(|e| e.to_string())?.len()
        > crate::exact_io::MAX_EXACT_READ_BYTES
    {
        return Err("native metadata report exceeds budget".into());
    }
    Ok(out)
}
/// Opt-in inspection only; serde intentionally omits keys and values.
pub(crate) fn run_3dm_standard_userstrings(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &[],
        &[],
        "kernel 3dm-standard-userstrings <input.3dm>",
    )?;
    if crate::scene::extension(a.path) != "3dm" {
        return Err("native .3dm required".into());
    }
    let bytes = crate::exact_io::read_limited_bytes(a.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let report = tomo_nurbs::io_3dm_v2::read_native_3dm_standard_user_strings(&bytes)
        .map_err(|e| e.to_string())?;
    let out = json!({"inspection_only":true,"native_import_verified":false,"write_authorized":false,"metadata_profile":"standard_user_strings_owner_counts","report":report});
    if serde_json::to_vec(&out).map_err(|e| e.to_string())?.len()
        > crate::exact_io::MAX_EXACT_READ_BYTES
    {
        return Err("native metadata report exceeds budget".into());
    }
    Ok(out)
}
/// Read-only framing coverage for selected archive tables. Not import admission.
pub(crate) fn run_3dm_table_coverage(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &[], &[], "kernel 3dm-table-coverage <input.3dm>")?;
    if crate::scene::extension(a.path) != "3dm" {
        return Err("native .3dm required".into());
    }
    let bytes = crate::exact_io::read_limited_bytes(a.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let report = tomo_nurbs::io_3dm_v2::inspect_native_3dm_table_coverage(&bytes)
        .map_err(|e| e.to_string())?;
    let out = json!({"inspection_only":true,"native_import_verified":false,"write_authorized":false,"metadata_profile":"table_record_coverage","report":report});
    if serde_json::to_vec(&out).map_err(|e| e.to_string())?.len()
        > crate::exact_io::MAX_EXACT_READ_BYTES
    {
        return Err("native table coverage report exceeds budget".into());
    }
    Ok(out)
}
/// Count raw archive-coordinate reference views only for observed standard
/// object-attribute owners; never a complete import, object selector or write.
pub(crate) fn run_3dm_reference_view_summary(args: &[String]) -> CliResult<Value> {
    use tomo_nurbs::brep::v2::BrepV2Error;
    use tomo_nurbs::io_3dm_v2::{
        open_native_3dm_local_reference, ArchiveLocal3dmGeometry, Native3dmUserStringOwner,
    };
    let a = ToolArgs::new(
        args,
        &[],
        &[],
        "kernel 3dm-reference-view-summary <input.3dm>",
    )?;
    if crate::scene::extension(a.path) != "3dm" {
        return Err("native .3dm required".into());
    }
    let bytes = crate::exact_io::read_limited_bytes(a.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
    let source_size = bytes.len();
    let local = open_native_3dm_local_reference(bytes).map_err(|e| e.to_string())?;
    let owners: Vec<_> = local
        .standard_text_owner_counts()
        .filter(|(o, _)| o.kind == Native3dmUserStringOwner::ObjectAttributes)
        .take(257)
        .collect();
    if owners.len() > 256
        || source_size
            .checked_mul(owners.len())
            .is_none_or(|n| n > 256 * 1024 * 1024)
    {
        return Err("reference view summary owner/scan budget exceeded".into());
    }
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut refused = BTreeMap::<&str, usize>::new();
    for (owner, _) in &owners {
        match local.peek_archive_local_geometry(owner.id) {
            Ok(view) => {
                let category = match view.geometry {
                    ArchiveLocal3dmGeometry::Line { .. } => "line",
                    ArchiveLocal3dmGeometry::Polyline { closed: true, .. } => "closed_polyline",
                    ArchiveLocal3dmGeometry::Polyline { closed: false, .. } => "open_polyline",
                    ArchiveLocal3dmGeometry::NurbsSurface { .. } => "polynomial_nurbs_surface",
                };
                *counts.entry(category).or_default() += 1;
            }
            Err(BrepV2Error::UnsupportedInterchange(_)) => {
                *refused.entry("unsupported_profile").or_default() += 1
            }
            Err(_) => *refused.entry("invalid_or_unverified").or_default() += 1,
        }
    }
    Ok(
        json!({"inspection_only":true,"native_import_verified":false,"write_authorized":false,
        "source_coordinates_only":true,"coverage":"standard_object_attribute_owners_only",
        "observed_owner_count":owners.len(),"view_counts":counts,"refused_counts":refused,
        "archive_version":local.archive_version(),"project_coordinates_verified":false}),
    )
}
pub(crate) fn run_3dm_occurrences(args: &[String]) -> CliResult<Value> {
    use tomo_nurbs::brep::v2::{session::KernelSessionV2, session_document::DocumentIdV2};
    let a = ToolArgs::new(
        args,
        &["--root", "--expect-revision", "--limit"],
        &["--factorized"],
        "kernel 3dm-occurrences <checkpoint|archive.3dm> --root UUID --expect-revision N [--limit N] [--factorized]",
    )?;
    let revision = a
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "invalid revision".to_string())?;
    let limit = a
        .get("--limit", "4096")
        .parse::<usize>()
        .map_err(|_| "invalid leaf budget".to_string())?;
    let session = if crate::scene::extension(a.path) == "3dm" {
        let bytes =
            crate::exact_io::read_limited_bytes(a.path, crate::exact_io::MAX_EXACT_READ_BYTES)?;
        let mut s = KernelSessionV2::new("native-occurrence-query").map_err(|e| e.to_string())?;
        tomo_nurbs::io_3dm_v2::import_native_3dm_document_at(&bytes, &mut s, 0)
            .map_err(|e| e.to_string())?;
        s
    } else {
        // A selected native occurrence may live in a large valid history.
        // Reuse the existing bounded native checkpoint intake; raw .3dm and
        // returned inspection JSON retain the smaller exact tool budget.
        crate::exact_io::load_selected_checkpoint(a.path)?
    };
    if session.revision() != revision {
        return Err("native occurrence revision mismatch".into());
    }
    let root = DocumentIdV2(a.required("--root")?.into());
    let out = if a.get("--factorized", "false") == "true" {
        let leaves = session
            .resolve_document_occurrence_factors(&root, limit)
            .map_err(|e| e.to_string())?;
        json!({"inspection_only":true,"revision":revision,"leaves":leaves,"representation":"factorized_metre_affine_chain","source_omissions":session.document_graph().map(|g|&g.source_omissions)})
    } else {
        let leaves = session
            .resolve_document_occurrence_leaves(&root, limit)
            .map_err(|e| e.to_string())?;
        json!({"inspection_only":true,"revision":revision,"leaves":leaves,"source_omissions":session.document_graph().map(|g|&g.source_omissions)})
    };
    if serde_json::to_vec(&out).map_err(|e| e.to_string())?.len()
        > crate::exact_io::MAX_EXACT_READ_BYTES
    {
        return Err("native occurrence report exceeds budget".into());
    }
    Ok(out)
}

#[path = "wall_thickness_cli.rs"]
mod wall_thickness_cli;
pub(crate) use wall_thickness_cli::run_wall_thickness;

#[path = "append_document_cli.rs"]
mod append_document_cli;
pub(crate) use append_document_cli::run as run_append_document;
#[path = "native_asset_cli.rs"]
mod native_asset_cli;
pub(crate) use native_asset_cli::run as run_place_asset;
#[path = "append_document_batch_cli.rs"]
mod append_document_batch_cli;
pub(crate) use append_document_batch_cli::run as run_append_document_batch;

#[path = "checkpoint_context_cli.rs"]
mod checkpoint_context_cli;
pub(crate) use checkpoint_context_cli::run as run_checkpoint_context;
