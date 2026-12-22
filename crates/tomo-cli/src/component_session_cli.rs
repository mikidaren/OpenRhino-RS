//! Immutable archive successor for explicitly isolated authored components.
//! A caller must select the trusted document, preserve its original archive
//! and choose the output file; this is not a live project writer.
use crate::{
    exact_io::{publish_new, read_limited_utf8},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use tomo_nurbs::brep::v2::session::{
    component::{ColumnGridBindingV1, ComponentRequestV1, ComponentSessionV1, OpeningBindingV1},
    session_document::DocumentIdV2,
};
const ARCHIVE: usize = 12 * 1024 * 1024;
const NATIVE: usize = 4 * 1024 * 1024;
const SEED_SPEC: usize = 64 * 1024;
const REQUEST: usize = 32 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seed {
    document: DocumentIdV2,
    #[serde(default)]
    bindings: Vec<OpeningBindingV1>,
    #[serde(default)]
    grids: Vec<ColumnGridBindingV1>,
}
fn named<T: serde::de::DeserializeOwned>(p: &str, limit: usize) -> CliResult<T> {
    let raw = read_limited_utf8(Path::new(p), limit)?;
    let Unique(v) = serde_json::from_str::<Unique>(&raw)
        .map_err(|_| "invalid or duplicate component request fields")?;
    if !v.is_object() {
        return Err("expected named component request".into());
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}
fn open(p: &str) -> CliResult<ComponentSessionV1> {
    let raw = read_limited_utf8(Path::new(p), ARCHIVE)?;
    ComponentSessionV1::open(&raw).map_err(|e| e.to_string())
}
fn status(s: &ComponentSessionV1) -> Value {
    json!({"schema":"tomo.cli.component-session/1","scope":"isolated_native_archive",
        "document":s.document(),"epoch":s.epoch(),"revision":s.revision(),"bindings":s.bindings(),"grids":s.grids(),"remaining_events":s.remaining_events(),
        "live_authoring_authorized":false,"branching_allowed":true,"authoritative_head":false,"request_deduplicated":false})
}
fn publish(s: &ComponentSessionV1, out: &str) -> CliResult<Value> {
    let raw = s.export().map_err(|e| e.to_string())?;
    publish_new(Path::new(out), raw.as_bytes())?;
    Ok(status(s))
}
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    match args {
        [verb,seed,spec,out] if verb=="init"=>{
            let native=read_limited_utf8(Path::new(seed),NATIVE)?;
            let spec:Seed=named(spec, SEED_SPEC)?;
            let s=ComponentSessionV1::from_seed_with_grids(spec.document,&native,spec.bindings,spec.grids).map_err(|e|e.to_string())?;
            publish(&s,out)
        }
        [verb,input,req,out] if verb=="apply"=>{
            let s=open(input)?;
            let r:ComponentRequestV1=named(req, REQUEST)?;
            let next=s.stage(r).map_err(|e|e.to_string())?;
            publish(&next,out)
        }
        [verb,input] if verb=="status"=>Ok(status(&open(input)?)),
        [verb,input,out] if verb=="extract"=>{
            let s=open(input)?;
            publish_new(Path::new(out),s.native_checkpoint().as_bytes())?;
            let mut out=status(&s);
            out["extracted_native_only"]=json!(true);
            out["component_bindings_persisted_in_output"]=json!(false);
            Ok(out)
        }
        _=>Err("usage: tomo3d kernel component-session init <seed-checkpoint> <binding-json> <new-archive> | apply <archive> <request> <new-archive> | status <archive> | extract <archive> <new-checkpoint>".into())
    }
}
