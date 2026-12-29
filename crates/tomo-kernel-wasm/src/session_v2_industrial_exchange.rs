//! Passive engineering file exchange over the existing pinned session route.
use super::{ExportRequest, MAX_FILE};
#[path = "session_v2_ifc.rs"]
mod bim;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    session::KernelSessionV2,
    step_io::{self, StepSchema},
    workbench_exchange::export_scope,
};
use tomo_nurbs::io_3dm_v2::{write_native_3dm_document, Native3dmWriteVersion};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ExchangeUnit {
    Mm,
    Cm,
    M,
    Ft,
    In,
}
impl ExchangeUnit {
    fn value(self) -> u32 {
        match self {
            Self::Mm => 2,
            Self::Cm => 3,
            Self::M => 4,
            Self::Ft => 9,
            Self::In => 8,
        }
    }
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ExchangeSchema {
    Ap214,
    Ap242,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum StepAssemblyMode { Geometry }
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ImportFormat {
    #[serde(rename = "3dm")]
    Rhino,
    Step,
    Ifc,
    Skp,
}

fn file(format: &str, bytes: Vec<u8>, omitted: Vec<Value>) -> Result<Value, String> {
    if bytes.is_empty() || bytes.len() > MAX_FILE {
        return Err("Export file is empty or exceeds 32 MiB.".into());
    }
    let mut r = json!({"op":"export_exact","format":format,"byteLength":bytes.len(),"bytesBase64":STANDARD.encode(bytes)});
    if !omitted.is_empty() {
        r["omitted"] = json!(omitted)
    }
    Ok(r)
}
fn version(v: Option<u8>) -> Result<Native3dmWriteVersion, String> {
    match v.unwrap_or(8) {
        7 => Ok(Native3dmWriteVersion::V7),
        8 => Ok(Native3dmWriteVersion::V8),
        _ => Err("Choose Rhino archive version 7 or 8.".into()),
    }
}
pub(super) fn exchange(session: &KernelSessionV2, request: ExportRequest) -> Result<Value, String> {
    match request {
        ExportRequest::Rhino {
            version: v,
            ids,
            unit,
        } => {
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            file(
                "3dm",
                write_native_3dm_document(&scoped, version(v)?).map_err(|e| e.to_string())?,
                vec![],
            )
        }
        ExportRequest::Step { schema, ids, unit, assembly } => {
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            let schema = match schema.unwrap_or(ExchangeSchema::Ap242) {
                ExchangeSchema::Ap214 => StepSchema::Ap214,
                ExchangeSchema::Ap242 => StepSchema::Ap242,
            };
            if matches!(assembly,Some(StepAssemblyMode::Geometry)) {
                let (bytes,projection)=step_io::write_workbench_step_geometry(&scoped,schema).map_err(|e|e.to_string())?;
                let omitted=projection.omitted.iter().map(|o|json!({"entityId":o.entity_id,"reason":o.reason})).collect();
                let mut result=file("step",bytes,omitted)?;
                result["assemblyProjection"]=serde_json::to_value(projection).map_err(|e|e.to_string())?;
                Ok(result)
            }else{file(
                "step",
                step_io::write_workbench_step(&scoped, schema).map_err(|e| e.to_string())?,
                vec![],
            )}
        }
        ExportRequest::Ifc { ids, unit, bim_source, bim_sources } => {
            if let Some(source) = bim_sources.or_else(||bim_source.map(|s|vec![s])) {
                if ids.is_some() || unit.is_some() || source.iter().map(String::len).sum::<usize>()>MAX_FILE {
                    return Err("BIM requires a bounded full-document export".into());
                }
                return file("ifc", bim::write(session, &source)?, vec![]);
            }
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            file(
                "ifc",
                tomo_cad::ifc4::workbench::write_workbench_ifc(&scoped)
                    .map_err(|e| e.to_string())?,
                vec![],
            )
        }
        ExportRequest::Skp { ids, unit } => {
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            let r = tomo_skp::write_workbench_skp(&scoped).map_err(|e| e.to_string())?;
            file(
                "skp",
                r.bytes,
                r.omitted
                    .into_iter()
                    .map(|o| json!({"entityId":o.entity_id,"reason":o.reason}))
                    .collect(),
            )
        }
        ExportRequest::PrepareImport {
            source_format,
            bytes_base64,
        } => {
            if bytes_base64.len() > 4 * ((MAX_FILE + 2) / 3) {
                return Err("Choose a file up to 32 MiB.".into());
            }
            let bytes = STANDARD.decode(bytes_base64).map_err(|e| e.to_string())?;
            if bytes.is_empty() || bytes.len() > MAX_FILE {
                return Err("Choose a nonempty file up to 32 MiB.".into());
            }
            let lint = if matches!(source_format,ImportFormat::Ifc) {
                let report=tomo_cad::ifc4::lint_ifc(std::str::from_utf8(&bytes).map_err(|e|e.to_string())?);
                Some(json!({"status":report.status,"issues":report.issues.iter().take(256).collect::<Vec<_>>(),"count":report.issues.len()}))
            } else {None};
            let (graph, entities) = match source_format {
                ImportFormat::Rhino => tomo_nurbs::io_3dm_v2::prepare_native_3dm_document(&bytes)
                    .map_err(|e| e.to_string())?,
                ImportFormat::Step => {
                    step_io::read_workbench_step(&bytes).map_err(|e| e.to_string())?
                }
                ImportFormat::Ifc => bim::read(&bytes)?,
                ImportFormat::Skp => {
                    tomo_skp::read_workbench_skp(&bytes).map_err(|e| e.to_string())?
                }
            };
            // Validate the complete prepared graph before returning it; the live
            // transaction revalidates at the original document revision.
            let mut probe = KernelSessionV2::new("prepared-exchange").map_err(|e| e.to_string())?;
            let command = KernelCommandV2::ImportExchangeDocument { graph, entities };
            probe
                .execute_at(0, command.clone())
                .map_err(|e| e.to_string())?;
            let mut prepared=json!({"op":"export_exact","format":"prepare_import","command":command});
            if let Some(lint)=lint {prepared["lint"]=lint;}
            Ok(prepared)
        }
        _ => unreachable!("industrial route only"),
    }
}
