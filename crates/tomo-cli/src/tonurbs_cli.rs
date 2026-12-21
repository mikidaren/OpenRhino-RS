//! Strict regular limit conversion, never the legacy SubD display fitter.
use super::ToolArgs;
use crate::{
    exact_io::{publish_new, read_limited_utf8, MAX_EXACT_READ_BYTES},
    named_json::Unique,
    scene::CliResult,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    session::KernelSessionV2,
    subd_limit::{regular_subd_limit_sheet, RegularSubdSpan},
    BodyId,
};
use tomo_subd::{regular_limit_patch, SubDMesh};
const USAGE:&str="kernel tonurbs <cage.json> (--face-index N | --face-indices N,N,...) --body-id ID --checkpoint-out NEW.json";
fn point(v: &Value) -> CliResult<Vec3> {
    let p = v.as_object().ok_or("cage vertex requires named XYZ")?;
    if p.len() != 3 {
        return Err("cage vertex requires exactly x,y,z".into());
    }
    let n = |k: &str| -> CliResult<f64> {
        let n = p.get(k).ok_or("missing coordinate")?;
        n.as_f64()
            .filter(|x| {
                x.is_finite()
                    && n.as_i64()
                        .is_none_or(|v| v.unsigned_abs() <= 9_007_199_254_740_991)
                    && n.as_u64().is_none_or(|v| v <= 9_007_199_254_740_991)
            })
            .ok_or_else(|| "invalid or precision-losing coordinate".into())
    };
    Ok(Vec3::new(n("x")?, n("y")?, n("z")?))
}
fn index(v: &Value) -> CliResult<usize> {
    v.as_u64()
        .and_then(|x| usize::try_from(x).ok())
        .ok_or_else(|| "expected nonnegative vertex index".into())
}
fn cage(raw: &str) -> CliResult<SubDMesh> {
    let Unique(v) = serde_json::from_str::<Unique>(raw).map_err(|e| e.to_string())?;
    let m = v.as_object().ok_or("cage must be named object")?;
    if m.len() != 6
        || v["schema"] != "tomo.subd-cage/1"
        || !m.contains_key("reflect_plane")
        || !v["reflect_plane"].is_null()
    {
        return Err("strict cage schema or reflection unsupported".into());
    }
    let name = v["name"]
        .as_str()
        .filter(|x| !x.is_empty() && x.len() <= 255 && !x.chars().any(char::is_control))
        .ok_or("invalid cage name")?
        .to_string();
    let vs = v["vertices"]
        .as_array()
        .filter(|x| !x.is_empty() && x.len() <= 65536)
        .ok_or("cage vertex budget")?;
    let vertices = vs.iter().map(point).collect::<CliResult<Vec<_>>>()?;
    let fs = v["faces"]
        .as_array()
        .filter(|x| !x.is_empty() && x.len() <= 65536)
        .ok_or("cage face budget")?;
    let mut faces = vec![];
    let mut edges = BTreeSet::new();
    for f in fs {
        let q = f
            .as_array()
            .filter(|q| q.len() == 4)
            .ok_or("strict regular cage needs quad faces")?;
        let row = q.iter().map(index).collect::<CliResult<Vec<_>>>()?;
        if row.iter().any(|&i| i >= vertices.len())
            || row.iter().copied().collect::<BTreeSet<_>>().len() != 4
        {
            return Err("invalid distinct quad indices".into());
        }
        for i in 0..4 {
            edges.insert(tomo_subd::edge_key(row[i], row[(i + 1) % 4]));
        }
        faces.push(row);
    }
    let cs = v["creases"]
        .as_array()
        .filter(|x| x.len() <= 262144)
        .ok_or("cage crease budget")?;
    let mut creases = HashMap::new();
    for c in cs {
        let r = c
            .as_array()
            .filter(|v| v.len() == 3)
            .ok_or("crease must be exact index triple")?;
        let a = index(&r[0])?;
        let b = index(&r[1])?;
        let s = r[2]
            .as_f64()
            .filter(|s| (0.0..=1.0).contains(s))
            .ok_or("invalid crease sharpness")?;
        if a >= b || !edges.contains(&(a, b)) || creases.insert((a, b), s).is_some() {
            return Err("invalid canonical crease identity".into());
        }
    }
    Ok(SubDMesh {
        name,
        vertices,
        faces,
        creases,
        reflect_plane: None,
    })
}
pub(super) fn run(args: &[String]) -> CliResult<Value> {
    let x = ToolArgs::new(
        args,
        &[
            "--face-index",
            "--face-indices",
            "--body-id",
            "--checkpoint-out",
        ],
        &[],
        USAGE,
    )?;
    if x.flag("--face-index") == x.flag("--face-indices") {
        return Err("select explicit regular source face indices once".into());
    }
    let selected = x.get("--face-index", x.get("--face-indices", ""));
    let ids = selected
        .split(',')
        .map(|v| {
            v.parse::<usize>()
                .map_err(|_| "invalid source face index".to_string())
        })
        .collect::<CliResult<Vec<_>>>()?;
    let unique = ids.iter().copied().collect::<BTreeSet<_>>();
    if ids.is_empty() || ids.len() > 64 || unique.len() != ids.len() {
        return Err("bounded distinct source face indices required".into());
    }
    let id = x.required("--body-id")?;
    if id.is_empty() || id.len() > 255 || id.trim() != id || id.chars().any(char::is_control) {
        return Err("invalid body ID".into());
    }
    let path = Path::new(x.required("--checkpoint-out")?);
    if crate::scene::extension(path) != "json" {
        return Err("checkpoint requires .json".into());
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => return Err("checkpoint already exists".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let m = cage(&read_limited_utf8(x.path, MAX_EXACT_READ_BYTES)?)?;
    let patches = unique
        .iter()
        .map(|&i| regular_limit_patch(&m, i).map_err(|e| e.to_string()))
        .collect::<CliResult<Vec<_>>>()?;
    let spans: Vec<_> = patches
        .iter()
        .map(|p| {
            let a = p.control_vertex_ids;
            RegularSubdSpan {
                source_face: p.source_face,
                corners: [a[1][1], a[2][1], a[2][2], a[1][2]],
                controls: p.controls,
            }
        })
        .collect();
    let b = regular_subd_limit_sheet(BodyId(id.into()), &spans, 1e-9).map_err(|e| e.to_string())?;
    let mut session = KernelSessionV2::new("cli-exact-subd-limit").map_err(|e| e.to_string())?;
    session
        .import_bodies_atomic_at(0, vec![b])
        .map_err(|e| e.to_string())?;
    let cp = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if cp.len() > MAX_EXACT_READ_BYTES {
        return Err("checkpoint byte limit".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("cli-exact-subd-cold", &cp)
        .map_err(|e| e.to_string())?;
    if cold.revision() != session.revision()
        || cold.history_depths() != session.history_depths()
        || !cold.entities().eq(session.entities())
    {
        return Err("native checkpoint cold validation changed result".into());
    }
    publish_new(path, cp.as_bytes())?;
    Ok(
        json!({"ok":true,"command":"kernel tonurbs","scope":"selected_regular_rectangular_limit_sheet","topology":"open_natural_sheet","approximation":false,"complete_cage":false,"source_face_indices":unique,"source_patches":patches,"omitted_face_indices":(0..m.faces.len()).filter(|f|!unique.contains(f)).collect::<Vec<_>>(),"body_id":id,"revision":session.revision(),"checkpoint_out":path,"source_cage_closed":m.is_closed()}),
    )
}
