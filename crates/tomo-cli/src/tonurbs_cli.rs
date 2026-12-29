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
    subd_limit::{regular_subd_limit_closed,regular_subd_limit_sheet, RegularSubdSpan},
    BodyId,
};
use tomo_subd::{regular_closed_limit_patches,regular_limit_patch,RegularLimitPatch, SubDMesh};
const USAGE:&str="kernel tonurbs <cage.json> (--face-index N | --face-indices N,N,... | --closed-regular) --body-id ID --checkpoint-out NEW.json";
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
        &["--closed-regular"],
        USAGE,
    )?;
    let closed=x.flag("--closed-regular");
    if closed {
        if x.flag("--face-index")||x.flag("--face-indices"){return Err("choose explicit selected open faces or --closed-regular".into());}
    } else if x.flag("--face-index")==x.flag("--face-indices") {
        return Err("select explicit regular source face indices once".into());
    }
    let selected = x.get("--face-index", x.get("--face-indices", ""));
    let ids=if closed{vec![]}else{selected
        .split(',')
        .map(|v| {
            v.parse::<usize>()
                .map_err(|_| "invalid source face index".to_string())
        })
        .collect::<CliResult<Vec<_>>>()?};
    let mut unique = ids.iter().copied().collect::<BTreeSet<_>>();
    if !closed && (ids.is_empty() || ids.len() > 64 || unique.len() != ids.len()) {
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
    let patches = if closed{
        let p=regular_closed_limit_patches(&m).map_err(|e|e.to_string())?;
        unique=(0..m.faces.len()).collect::<BTreeSet<_>>();
        p
    }else{unique
        .iter()
        .map(|&i| regular_limit_patch(&m, i).map_err(|e| e.to_string()))
        .collect::<CliResult<Vec<_>>>()?};
    let b=converted_body(id,&patches,closed)?;
    let (cp,revision)=prepared_checkpoint(b)?;
    publish_new(path, cp.as_bytes())?;
    Ok(
        json!({"ok":true,"command":"kernel tonurbs","scope":if closed{"closed_regular_periodic_limit_solid"}else{"selected_regular_rectangular_limit_sheet"},"topology":if closed{"closed_periodic_outer_shell"}else{"open_natural_sheet"},"approximation":false,"complete_cage":closed,"source_face_indices":unique,"source_patches":patches,"omitted_face_indices":(0..m.faces.len()).filter(|f|!unique.contains(f)).collect::<Vec<_>>(),"body_id":id,"revision":revision,"checkpoint_out":path,"source_cage_closed":m.is_closed()}),
    )
}

fn converted_body(id:&str,patches:&[RegularLimitPatch],closed:bool)->CliResult<tomo_nurbs::brep::v2::BrepBodyV2>{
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
    let b=if closed{regular_subd_limit_closed(BodyId(id.into()),&spans,1e-9)}
        else{regular_subd_limit_sheet(BodyId(id.into()),&spans,1e-9)}.map_err(|e|e.to_string())?;
    if b.faces.len()!=patches.len()||!matches!(b.shells.as_slice(),[s] if s.kind==if closed{tomo_nurbs::brep::v2::ShellKind::Outer}else{tomo_nurbs::brep::v2::ShellKind::Open}){
        return Err("source coverage or resulting shell kind mismatch".into());
    }
    Ok(b)
}
fn prepared_checkpoint(b:tomo_nurbs::brep::v2::BrepBodyV2)->CliResult<(String,u64)>{
    let mut session = KernelSessionV2::new("cli-exact-subd-limit").map_err(|e| e.to_string())?;
    session
        .import_bodies_atomic_at(0, vec![b])
        .map_err(|e| e.to_string())?;
    let cp = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if cp.len() > crate::exact_io::MAX_NATIVE_CHECKPOINT_BYTES {
        return Err("checkpoint byte limit".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("cli-exact-subd-cold", &cp)
        .map_err(|e| e.to_string())?;
    if cold.revision() != session.revision()
        || cold.history_depths() != session.history_depths()
        || !cold.entities().eq(session.entities())
        || cold.export_checkpoint_json().map_err(|e|e.to_string())?!=cp
    {
        return Err("native checkpoint cold validation changed result".into());
    }
    Ok((cp,session.revision()))
}

pub(super) fn run_refinement(args:&[String])->CliResult<Value>{
    let x=ToolArgs::new(args,&["--target-m","--max-level"],&[],"kernel subd-refinement-bound <cage.json> --target-m M --max-level N")?;
    let target=x.required("--target-m")?.parse::<f64>().map_err(|_|"invalid target bound")?;
    let level=x.required("--max-level")?.parse::<usize>().map_err(|_|"invalid maximum refinement level")?;
    let m=cage(&read_limited_utf8(x.path,MAX_EXACT_READ_BYTES)?)?;
    let r=tomo_subd::refinement_bound::certified_refinement(&m,target,level).map_err(|e|e.to_string())?;
    Ok(json!({"ok":true,"command":"kernel subd-refinement-bound","schema":"tomo.subd-refinement-bound/1","scope":"finite_approximation_positional_bound_only","exact_brep":false,"target_m":target,"target_reached":r.reached,"receipt":r}))
}
pub(crate) fn mcp_descriptor()->Value{
    json!({"name":"tomo3d_closed_regular_limit","description":"Convert a complete certified smooth regular periodic SubD cage to a native exact B-Rep checkpoint. Unsupported and extraordinary cages are refused."
        ,"inputSchema":{"type":"object","properties":{"schema":{"const":"tomo.subd-closed-limit-request/1"},"cage_json":{"type":"string","maxLength":49152},"body_id":{"type":"string","minLength":1,"maxLength":255},"closed_regular":{"const":true}},"required":["schema","cage_json","body_id","closed_regular"],"additionalProperties":false}})
}
pub(crate) fn mcp_closed(v:&Value)->Result<Value, &'static str>{
    let a=v.as_object().ok_or("requires object")?;
    if a.len()!=4||a.get("schema").and_then(Value::as_str)!=Some("tomo.subd-closed-limit-request/1")||a.get("closed_regular").and_then(Value::as_bool)!=Some(true){return Err("invalid closed regular request");}
    let source=a.get("cage_json").and_then(Value::as_str).filter(|s|s.len()<=49152).ok_or("cage byte budget")?;
    let id=a.get("body_id").and_then(Value::as_str).filter(|s|!s.is_empty()&&s.len()<=255&&s.trim()==*s&&!s.chars().any(char::is_control)).ok_or("invalid body ID")?;
    let wrapped=(||->CliResult<Value>{
        let m=cage(source)?;
        let patches=regular_closed_limit_patches(&m).map_err(|e|e.to_string())?;
        let body=converted_body(id,&patches,true)?;
        let (cp,revision)=prepared_checkpoint(body)?;
        Ok(json!({"schema":"tomo.subd-closed-limit/1","status":"ok","scope":"closed_regular_periodic_limit_solid","topology":"closed_periodic_outer_shell","source_cage_closed":true,"complete_cage":true,"approximation":false,
            "source_face_indices":(0..m.faces.len()).collect::<Vec<_>>(),"source_patches":patches,"omitted_face_indices":[],"body_id":id,"revision":revision,"checkpoint":cp}))
    })();
    Ok(match wrapped {Ok(v)=>v,Err(e)=>json!({"schema":"tomo.subd-closed-limit/1","status":"error","error":e})})
}
