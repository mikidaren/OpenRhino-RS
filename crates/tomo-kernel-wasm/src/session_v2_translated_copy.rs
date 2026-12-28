//! Prepare copies from authoritative live bodies, never from client geometry.
use serde::Deserialize;
use std::collections::BTreeSet;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    transform::{copy_body, move_body},
    BodyId,
};

pub(super) const MAX_TRANSFERS: usize = 512;
// Transport staging for KernelCommandV2::ImportBrepBatch, not project history.
const MAX_BREP_BATCH_BYTES: usize = 64 * 1024 * 1024;

// The Rust session validates again when it prepares ImportBrepBatch.
const TOLERANCE: f64 = 1e-9;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Transfer {
    source_id: EntityIdV2,
    new_body_id: BodyId,
    displacement: WorldDelta,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldDelta {
    x: f64,
    y: f64,
    z: f64,
}

pub(super) fn prepare(session: &KernelSessionV2, transfers: Vec<Transfer>) -> Result<KernelCommandV2, String> {
    if session.document_graph().is_some() {
        return Err("Translated copy does not yet preserve native graph object metadata.".into());
    }
    if session.active_preview().is_some() {
        return Err("Finish the active preview before copying bodies.".into());
    }
    if !(1..=MAX_TRANSFERS).contains(&transfers.len()) {
        return Err("Expected one to 512 exact body copies.".into());
    }
    let mut destinations = BTreeSet::new();
    for t in &transfers {
        let id = &t.new_body_id.0;
        if id.is_empty() || id.len() > 128 || id.trim() != id || id.chars().any(char::is_control)
            || !destinations.insert(id)
            || session.entity(&EntityIdV2::from(&t.new_body_id)).is_some()
            || ![t.displacement.x, t.displacement.y, t.displacement.z].iter().all(|v| v.is_finite())
        {
            return Err("Every copy needs a distinct fresh ID and a finite world displacement.".into());
        }
        session.body(&t.source_id).map_err(|e| e.to_string())?;
    }

    let mut bytes = 0usize;
    let mut archives = Vec::with_capacity(transfers.len());
    for t in transfers {
        let body = session.body(&t.source_id).map_err(|e| e.to_string())?;
        let copy = copy_body(body, t.new_body_id, TOLERANCE).map_err(|e| e.to_string())?;
        let delta = Vec3::new(t.displacement.x, t.displacement.y, t.displacement.z);
        let placed = move_body(&copy.body, delta, TOLERANCE).map_err(|e| e.to_string())?;
        let archive = serde_json::to_string(&placed.body).map_err(|e| e.to_string())?;
        bytes = bytes.checked_add(archive.len()).filter(|n| *n <= MAX_BREP_BATCH_BYTES)
            .ok_or_else(|| "The exact copy batch exceeds the native B-Rep batch budget.".to_owned())?;
        archives.push(archive);
    }
    Ok(KernelCommandV2::ImportBrepBatch { archives })
}

#[cfg(test)]
mod tests {
    use crate::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
    use serde_json::{json,Value};
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::RigidPlacement;

    fn rpc(registry: &mut KernelDocumentRegistryV2, data: Value) -> Value {
        let request = data.to_string();
        let response = run_session_command_v2(registry, &request);
        println!("COPY_WIRE {}", json!([request, response]));
        serde_json::from_str(&response).unwrap()
    }
    fn request(registry:&mut KernelDocumentRegistryV2, mut body:Value) -> Value {
        body["protocolVersion"]=json!(2);
        body["documentId"]=json!("copy-document");
        rpc(registry,body)
    }
    fn execute(registry:&mut KernelDocumentRegistryV2, expected:u64, command:Value) -> Value {
        request(registry,json!({"op":"execute","expectedRevision":expected,"command":command}))
    }
    fn read(registry:&mut KernelDocumentRegistryV2, expected:u64) -> Value {
        let reply=request(registry,json!({"op":"read","expectedRevision":expected,"chordTolerance":0.001}));
        assert_eq!(reply["ok"],true,"{reply}");
        reply["result"].clone()
    }
    fn copy(registry:&mut KernelDocumentRegistryV2, expected:u64, transfers:Value) -> Value {
        request(registry,json!({"op":"copy_bodies_translated","expectedRevision":expected,"transfers":transfers}))
    }
    fn entry(source:&str,destination:&str,x:f64) -> Value {
        json!({"sourceId":source,"newBodyId":destination,"displacement":{"x":x,"y":0.,"z":0.}})
    }
    fn create() -> KernelDocumentRegistryV2 {
        let mut registry=KernelDocumentRegistryV2::default();
        assert_eq!(request(&mut registry,json!({"op":"open"}))["ok"],true);
        let placement=RigidPlacement::try_from(Plane::xy()).unwrap();
        let body=execute(&mut registry,0,json!({"type":"box","id":"source","placement":placement,"width":2.,"depth":3.,"height":4.}));
        assert_eq!(body["revision"],1,"{body}");
        registry
    }
    #[test]
    fn translated_copy_batch_has_one_authoritative_edit_and_one_undo() {
        let mut registry=create();
        let before=read(&mut registry,1);
        let reply=copy(&mut registry,1,json!([entry("source","first",4.),entry("source","second",-8.)]));
        assert_eq!(reply["revision"],2,"{reply}");
        assert_eq!(reply["result"]["reply"]["output"]["change"]["upserted"],json!(["first","second"]));
        assert_eq!(reply["result"]["reply"]["output"]["change"]["removed"],json!([]));
        let after=read(&mut registry,2);
        assert_eq!(after["undoDepth"],2);
        let views=after["views"].as_array().unwrap();
        let view=|id:&str| views.iter().find(|row|row["entityId"]==id).unwrap();
        let source=view("source");
        assert_eq!(source,&before["views"][0]);
        assert_eq!(source["display"]["positions"],view("first")["display"]["positions"]);
        assert_ne!(source["display"]["triangleFaceIds"],view("first")["display"]["triangleFaceIds"]);
        assert_eq!(view("first")["display"]["placement"]["origin"]["x"],4.);
        assert_eq!(view("second")["display"]["placement"]["origin"]["x"],-8.);
        assert_eq!(execute(&mut registry,2,json!({"type":"undo"}))["revision"],3);
        let undone=read(&mut registry,3);
        assert_eq!(undone["undoDepth"],1);
        assert_eq!(undone["views"],before["views"]);
    }
    #[test]
    fn translated_copy_batch_never_publishes_a_partial_or_stale_command() {
        let mut registry=create();
        let before=read(&mut registry,1);
        let transfers=json!([entry("source","first",2.),entry("missing","second",4.)]);
        assert_eq!(copy(&mut registry,1,transfers)["error"]["code"],"translatedCopyRejected");
        assert_eq!(copy(&mut registry,0,json!([entry("source","first",2.)]))["error"]["code"],"staleRevision");
        assert_eq!(copy(&mut registry,1,json!([entry("source","first",0.),entry("source","first",4.)]))["error"]["code"],"translatedCopyRejected");
        let mut malformed=entry("source","first",2.);
        malformed["authoredMesh"] = json!([]);
        assert_eq!(copy(&mut registry,1,json!([malformed]))["error"]["code"],"invalidRequest");
        assert_eq!(read(&mut registry,1),before);
        // A rejected batch did not consume its otherwise-legal destination.
        assert_eq!(copy(&mut registry,1,json!([entry("source","first",0.)]))["revision"],2);
    }
}
