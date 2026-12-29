//! Read-only exact section query with bounded input and atomic export.
use super::ToolArgs;
use crate::{
    exact_io::{publish_new, read_limited_utf8, MAX_NATIVE_CHECKPOINT_BYTES},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    exact_drafting_export::{export_exact_section_dxf_query, export_exact_section_svg_query},
    model::CadUnits,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    section_v2::{
        background::section_background,
        hatch::{hatch_query, HatchDirection, HatchQuery, HatchSpec},
        section_body,
    },
    session::KernelSessionV2,
};
const USAGE:&str="tomo3d section <checkpoint> --body-id ID --expect-revision N (--local-axis x|y|z --offset-m M | --local-frame JSON) [--hatch-spacing-m M --hatch-phase-m M (--hatch-angle-deg 0|90 | --hatch-direction-x X --hatch-direction-y Y) --cross-hatch] [--tol-m M] [--background] [--out NEW.json|NEW.svg|NEW.dxf]";
const SCHEMA: &str = "tomo.section-exact/1";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    origin: Point,
    x_axis: Point,
    y_axis: Point,
    normal: Point,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    x: f64,
    y: f64,
    z: f64,
}
impl Point {
    fn vec(self) -> CliResult<Vec3> {
        if [self.x, self.y, self.z].into_iter().all(f64::is_finite) {
            Ok(Vec3::new(self.x, self.y, self.z))
        } else {
            Err("nonfinite section frame".into())
        }
    }
}
impl Frame {
    fn plane(self) -> CliResult<Plane> {
        Ok(Plane {
            origin: self.origin.vec()?,
            x_axis: self.x_axis.vec()?,
            y_axis: self.y_axis.vec()?,
            normal: self.normal.vec()?,
        })
    }
}
fn named_frame(v: &Value) -> bool {
    let Some(f) = v.as_object() else { return false };
    if f.len() != 4 {
        return false;
    }
    ["origin", "x_axis", "y_axis", "normal"].iter().all(|k| {
        let Some(p) = f.get(*k).and_then(Value::as_object) else {
            return false;
        };
        p.len() == 3
            && ["x", "y", "z"].iter().all(|c| {
                let Some(n) = p.get(*c) else { return false };
                n.as_f64().is_some_and(f64::is_finite)
                    && n.as_i64()
                        .is_none_or(|v| v.unsigned_abs() <= 9_007_199_254_740_991)
                    && n.as_u64().is_none_or(|v| v <= 9_007_199_254_740_991)
            })
    })
}
fn num(s: &str) -> CliResult<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "expected finite section parameter".into())
}
fn evaluate(
    checkpoint: &str,
    id: &str,
    revision: u64,
    plane: Plane,
    tol: f64,
    hatch: Option<HatchQuery>,
    format: &str,
    background: bool,
) -> CliResult<(Value, Option<String>)> {
    if id.is_empty() || id.len() > 255 || id.trim() != id || id.chars().any(char::is_control) {
        return Err("invalid body ID".into());
    }
    let session = KernelSessionV2::import_checkpoint_json("cli-section", checkpoint)
        .map_err(|e| e.to_string())?;
    if session.revision() != revision {
        return Err("exact checkpoint revision mismatch".into());
    }
    if session.document_graph().is_some_and(|g| {
        !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
    }) {
        return Err("section cannot silently omit document occurrences".into());
    }
    let b = session
        .body(&EntityIdV2(id.into()))
        .map_err(|e| e.to_string())?;
    if b.id.0 != id
        || b.faces.len() > 128
        || b.edges.len() > 384
        || b.vertices.len() > 128
        || b.coedges.len() > 768
        || b.loops.len() > 256
    {
        return Err("section source identity or topology budget".into());
    }
    let s = section_body(b, plane, tol).map_err(|e| e.to_string())?;
    let strokes = hatch
        .map(|spec| hatch_query(&s, spec))
        .transpose()
        .map_err(|e| e.to_string())?;
    let bg = if background {
        if session.entities().count() > 16 {
            return Err("section background body budget".into());
        }
        let bodies = session
            .entities()
            .map(|(_, e)| match e {
                KernelEntityV2::Body { body } => Ok(body.clone()),
                _ => Err("background cannot omit standalone curves"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Some(section_background(&bodies, &s, tol).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let artifact = match format {
        "json" => None,
        "svg" => Some(
            export_exact_section_svg_query(&s, hatch, bg.as_ref()).map_err(|e| e.to_string())?,
        ),
        "dxf" => Some(
            export_exact_section_dxf_query(&s, hatch, CadUnits::Meters, bg.as_ref())
                .map_err(|e| e.to_string())?,
        ),
        _ => return Err("section format must be json, svg or dxf".into()),
    };
    let mut response = json!({"schema":SCHEMA,"command":"section","ok":true,"source_body_id":s.body(),"source_revision":revision,"coordinate_space":"body_local","plane":s.plane(),"placement":s.placement(),"area_m2":s.area_m2(),"loops":s.loops(),"hatch":strokes,"background":bg.as_ref().map(|v|v.receipt()).unwrap_or(json!("not_computed"))});
    if let Some(bounds) = s.area_bounds_m2() {
        response["area_bounds_m2"] = json!(bounds);
        response["area_kind"] = json!("certified_interval_midpoint");
    }
    if let Some(c) = s.affine_conic() {
        response["affine_conic"] = json!(c);
        response["hatch_coordinate_space"] = json!("physical_paper_m");
    }
    if let Some(HatchQuery::Direction(h)) = hatch {
        response["hatch_direction"] = json!(h);
        response["hatch_coordinate_space"] = json!("physical_paper_m");
    }
    if serde_json::to_vec(&response)
        .map_err(|e| e.to_string())?
        .len()
        > 1024 * 1024
    {
        return Err("section response exceeds byte budget".into());
    }
    Ok((response, artifact))
}
pub(super) fn run(args: &[String]) -> CliResult<Value> {
    let x = ToolArgs::new(
        args,
        &[
            "--body-id",
            "--expect-revision",
            "--local-axis",
            "--offset-m",
            "--local-frame",
            "--hatch-spacing-m",
            "--hatch-phase-m",
            "--hatch-angle-deg",
            "--hatch-direction-x",
            "--hatch-direction-y",
            "--tol-m",
            "--out",
        ],
        &["--background", "--cross-hatch"],
        USAGE,
    )?;
    let revision = x
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "invalid expected revision")?;
    let p = if let Some(frame) = x.values.get("--local-frame") {
        if x.flag("--local-axis") || x.flag("--offset-m") {
            return Err("choose one local plane definition".into());
        }
        let Unique(v) =
            serde_json::from_str(frame).map_err(|e| format!("invalid local frame: {e}"))?;
        if !named_frame(&v) {
            return Err("section frame requires four named finite XYZ vectors".into());
        }
        serde_json::from_value::<Frame>(v)
            .map_err(|e| e.to_string())?
            .plane()?
    } else {
        let m = num(x.required("--offset-m")?)?;
        match x.required("--local-axis")? {
            "z" => Plane {
                origin: Vec3::new(0., 0., m),
                ..Plane::xy()
            },
            "x" => Plane {
                origin: Vec3::new(m, 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            },
            "y" => Plane {
                origin: Vec3::new(0., m, 0.),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_z(),
                normal: -Vec3::unit_y(),
            },
            _ => return Err("local axis must be x, y or z".into()),
        }
    };
    let direction = x.flag("--hatch-direction-x") || x.flag("--hatch-direction-y");
    let hatch = if x.flag("--hatch-spacing-m") {
        let spacing_m = x.positive("--hatch-spacing-m", "1")?;
        let phase_m = num(x.required("--hatch-phase-m")?)?;
        let cross = x.flag("--cross-hatch");
        if direction {
            if x.flag("--hatch-angle-deg") {
                return Err("choose direction vector or cardinal angle".into());
            }
            Some(HatchQuery::Direction(HatchDirection {
                spacing_m,
                phase_m,
                cross,
                direction: [
                    num(x.required("--hatch-direction-x")?)?,
                    num(x.required("--hatch-direction-y")?)?,
                ],
            }))
        } else {
            Some(HatchQuery::Cardinal(HatchSpec {
                spacing_m,
                phase_m,
                cross,
                angle_deg: x
                    .get("--hatch-angle-deg", "0")
                    .parse()
                    .map_err(|_| "invalid hatch angle")?,
            }))
        }
    } else if x.flag("--hatch-phase-m")
        || x.flag("--hatch-angle-deg")
        || direction
        || x.flag("--cross-hatch")
    {
        return Err("hatch phase requires spacing".into());
    } else {
        None
    };
    let output = x.values.get("--out").map(Path::new);
    if let Some(path) = output {
        match std::fs::symlink_metadata(path) {
            Ok(_) => return Err("exact output already exists; refusing overwrite".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    let fmt = output
        .map(crate::scene::extension)
        .unwrap_or_else(|| "json".into());
    let checkpoint = read_limited_utf8(x.path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let (mut r, artifact) = evaluate(
        &checkpoint,
        x.required("--body-id")?,
        revision,
        p,
        x.positive("--tol-m", "1e-9")?,
        hatch,
        &fmt,
        x.flag("--background"),
    )?;
    if let Some(path) = output {
        let bytes = match artifact {
            Some(s) => s.into_bytes(),
            None => serde_json::to_vec(&r).map_err(|e| e.to_string())?,
        };
        publish_new(path, &bytes)?;
        r["out"] = json!(path);
        r["bytes"] = json!(bytes.len());
    }
    Ok(r)
}
const TOOL: &str = "tomo3d_section";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: String,
    checkpoint: String,
    body_id: String,
    expected_revision: u64,
    local_frame: Frame,
    tolerance_m: f64,
    #[serde(default)]
    hatch: Option<Hatch>,
    #[serde(default = "default_format")]
    format: String,
    #[serde(default)]
    background: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hatch {
    spacing_m: f64,
    phase_m: f64,
    #[serde(default)]
    angle_deg: Option<i32>,
    #[serde(default)]
    direction_x: Option<f64>,
    #[serde(default)]
    direction_y: Option<f64>,
    #[serde(default)]
    cross: bool,
}
fn default_format() -> String {
    "json".into()
}
pub(crate) fn mcp_descriptor() -> Value {
    json!({"name":TOOL,"description":"Read a bounded exact checkpoint and return a certified body-local section, optional clipped hatch and native drawing. Background is opt-in for certified planar solids sharing the section placement. No file writes.","inputSchema":{"type":"object","required":["schema","checkpoint","body_id","expected_revision","local_frame","tolerance_m"],"additionalProperties":false,"properties":{"schema":{"const":"tomo.section-request/1"},"checkpoint":{"type":"string","maxLength":49152},"body_id":{"type":"string"},"expected_revision":{"type":"integer","minimum":0},"local_frame":{"type":"object","required":["origin","x_axis","y_axis","normal"],"additionalProperties":false,"properties":{"origin":{"type":"object"},"x_axis":{"type":"object"},"y_axis":{"type":"object"},"normal":{"type":"object"}}},"tolerance_m":{"type":"number","exclusiveMinimum":0},"hatch":{"type":"object","required":["spacing_m","phase_m"],"additionalProperties":false,"properties":{"spacing_m":{"type":"number","exclusiveMinimum":0},"phase_m":{"type":"number"},"angle_deg":{"type":"integer"},"direction_x":{"type":"number"},"direction_y":{"type":"number"},"cross":{"type":"boolean"}}},"format":{"enum":["json","svg","dxf"]},"background":{"type":"boolean"}}}})
}
pub(crate) fn mcp_section(v: &Value) -> Result<Value, &'static str> {
    if !v.is_object()
        || !named_frame(&v["local_frame"])
        || v.get("hatch").is_some_and(|h| !h.is_object())
    {
        return Err("invalid_parameters");
    }
    let q: Request = serde_json::from_value(v.clone()).map_err(|_| "invalid_parameters")?;
    if q.schema != "tomo.section-request/1" || q.checkpoint.is_empty() || q.checkpoint.len() > 49152
    {
        return Err("invalid_parameters");
    };
    let p = q.local_frame.plane().map_err(|_| "invalid_parameters")?;
    Ok(
        match evaluate(
            &q.checkpoint,
            &q.body_id,
            q.expected_revision,
            p,
            q.tolerance_m,
            q.hatch
                .map(|h| match (h.direction_x, h.direction_y, h.angle_deg) {
                    (Some(x), Some(y), None) => Ok(HatchQuery::Direction(HatchDirection {
                        spacing_m: h.spacing_m,
                        phase_m: h.phase_m,
                        direction: [x, y],
                        cross: h.cross,
                    })),
                    (None, None, a) => Ok(HatchQuery::Cardinal(HatchSpec {
                        spacing_m: h.spacing_m,
                        phase_m: h.phase_m,
                        angle_deg: a.unwrap_or(0),
                        cross: h.cross,
                    })),
                    _ => Err("invalid_parameters"),
                })
                .transpose()?,
            &q.format,
            q.background,
        ) {
            Ok((mut r, artifact)) => {
                if let Some(a) = artifact {
                    r["drawing"] = json!(a);
                }
                json!({"schema":SCHEMA,"status":"ok","section":r})
            }
            Err(e) => json!({"schema":SCHEMA,"status":"error","error":e}),
        },
    )
}
