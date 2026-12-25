//! Strict native 3DM document command carriers. No legacy scene/mesh route.
use super::ToolArgs;
use crate::{
    arch_paths::publish_new_directory,
    exact_io::{publish_new, read_limited_bytes, read_limited_utf8, MAX_EXACT_READ_BYTES},
    scene::{extension, CliResult},
};
use serde_json::{json, Value};
use std::path::Path;
use tomo_nurbs::{
    brep::v2::{session::KernelSessionV2, session_document::DocumentGraphV2},
    io_3dm_v2::{
        import_native_3dm_document_at, import_native_3dm_reference_at, write_native_3dm_document,
        Native3dmWriteVersion,
    },
};

const IMPORT_USAGE: &str = "kernel 3dm-import <archive.3dm> --checkpoint-out NEW.json | --reviewed-reference-out NEW_DIRECTORY";
const EXPORT_USAGE: &str =
    "kernel 3dm-export <checkpoint.json> --version 7|8 --expect-revision N --out NEW.3dm";

// The native writer's own required History end marker is exactly this
// empty table. No other unrepresented native content is silently admitted
// by these strict CLI carriers. In particular a user/plugin table is not
// treated as empty merely because of byte length.
fn strict_graph(session: &KernelSessionV2) -> CliResult<&DocumentGraphV2> {
    let g = session
        .document_graph()
        .ok_or("native 3DM requires an explicit document graph")?;
    if g.source_omissions.len() > 1
        || g.source_omissions
            .iter()
            .any(|o| (o.type_code, o.byte_length) != (0x10000026, 12))
    {
        return Err(
            "native 3DM source has opaque or unrepresented table data; strict publication refused"
                .into(),
        );
    }
    Ok(g)
}

fn inventory(session: &KernelSessionV2) -> CliResult<Value> {
    let g = strict_graph(session)?;
    Ok(graph_inventory(session, g))
}

fn graph_inventory(session: &KernelSessionV2, g: &DocumentGraphV2) -> Value {
    json!({
        "unit_system":g.unit_system,
        "metres_per_unit":g.metres_per_unit,
        "layers":g.layers.len(),
        "materials":g.materials.len(),
        "groups":g.groups.len(),
        "definitions":g.definitions.len(),
        "objects":g.objects.len(),
        "instances":g.instances.len(),
        "entity_ids":session.entities().map(|(id,_)|id.clone()).collect::<Vec<_>>(),
        "source_omissions":g.source_omissions,
    })
}

pub(crate) fn run_import(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--checkpoint-out", "--reviewed-reference-out"],
        &[],
        IMPORT_USAGE,
    )?;
    let reference = a.values.contains_key("--reviewed-reference-out");
    if a.values.len() != 1 {
        return Err(IMPORT_USAGE.into());
    }
    let out = Path::new(a.required(if reference {
        "--reviewed-reference-out"
    } else {
        "--checkpoint-out"
    })?);
    if extension(a.path) != "3dm" || (!reference && extension(out) != "json") {
        return Err("native input must be .3dm and strict checkpoint output .json".into());
    }
    let bytes = read_limited_bytes(a.path, MAX_EXACT_READ_BYTES)?;
    let mut session = KernelSessionV2::new("cli-native-3dm-import").map_err(|e| e.to_string())?;
    let (source, receipt, coverage) = if reference {
        let (source, receipt, coverage) =
            import_native_3dm_reference_at(&bytes, &mut session, 0).map_err(|e| e.to_string())?;
        (source, receipt, Some(coverage))
    } else {
        let (source, receipt) =
            import_native_3dm_document_at(&bytes, &mut session, 0).map_err(|e| e.to_string())?;
        (source, receipt, None)
    };
    let graph = if reference {
        let g = session
            .document_graph()
            .ok_or("native reference requires an explicit document graph")?;
        graph_inventory(&session, g)
    } else {
        inventory(&session)?
    };
    let checkpoint = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if checkpoint.len() > MAX_EXACT_READ_BYTES {
        return Err("native 3DM checkpoint exceeds bounded CLI byte intake".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("cli-native-3dm-cold", &checkpoint)
        .map_err(|e| e.to_string())?;
    if cold.revision() != receipt.revision
        || cold.document_graph() != session.document_graph()
        || cold.entities().ne(session.entities())
        || cold.export_checkpoint_json().map_err(|e| e.to_string())? != checkpoint
    {
        return Err("native 3DM cold checkpoint verification failed".into());
    }
    if let Some(coverage) = coverage {
        // No metadata is claimed decoded beyond the coverage ledger. The
        // complete original source travels with the cold-verified geometry;
        // the index is the final no-clobber commit marker.
        let answer = json!({
            "ok":true,"schema":"tomo.native-3dm-geometry-reference/1",
            "command":"kernel 3dm-import","scope":"reviewed_geometry_reference",
            "source_archive_version":source.version,"revision":receipt.revision,
            "input_bytes":bytes.len(),"checkpoint_bytes":checkpoint.len(),
            "source":"original.3dm","checkpoint":"checkpoint.json",
            "original_source_retained":true,"metadata_reconstructed":false,
            "lossless_archive":false,"approximation":false,
            "document":graph,"metadata_coverage":coverage,
        });
        let index = serde_json::to_vec_pretty(&answer).map_err(|e| e.to_string())?;
        publish_new_directory(
            out,
            &[
                ("original.3dm".into(), bytes),
                ("checkpoint.json".into(), checkpoint.into_bytes()),
                ("index.json".into(), index),
            ],
        )
        .map_err(|e| {
            crate::arch_paths::describe_output_io("cannot publish native reference", &e)
        })?;
        return Ok(answer);
    }
    let answer = json!({
        "ok":true, "schema":"tomo.native-3dm-cli/1","command":"kernel 3dm-import",
        "source_archive_version":source.version,
        "input_bytes":bytes.len(),"checkpoint_bytes":checkpoint.len(),
        "revision":receipt.revision,"checkpoint_out":out,
        "document":graph,"approximation":false,"lossless_archive":false,
        "scope":"explicit_native_document_geometry_metadata_occurrences",
    });
    publish_new(out, checkpoint.as_bytes())?;
    Ok(answer)
}

pub(crate) fn run_export(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--version", "--expect-revision", "--out"],
        &[],
        EXPORT_USAGE,
    )?;
    let out = Path::new(a.required("--out")?);
    if extension(a.path) != "json" || extension(out) != "3dm" {
        return Err("native export requires checkpoint .json and output .3dm".into());
    }
    let (version, number) = match a.required("--version")? {
        "7" => (Native3dmWriteVersion::V7, 7),
        "8" => (Native3dmWriteVersion::V8, 8),
        _ => return Err("expected native --version 7 or 8".into()),
    };
    let expected = a
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "expected unsigned revision")?;
    let raw = read_limited_utf8(a.path, MAX_EXACT_READ_BYTES)?;
    let session = KernelSessionV2::import_checkpoint_json("cli-native-3dm-export", &raw)
        .map_err(|e| e.to_string())?;
    if session.revision() != expected {
        return Err("native 3DM checkpoint revision mismatch".into());
    }
    let graph = inventory(&session)?;
    let bytes = write_native_3dm_document(&session, version).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_EXACT_READ_BYTES {
        return Err("native 3DM output exceeds bounded CLI byte intake".into());
    }
    // The native writer itself reopens and compares the complete graph and
    // geometry. Re-import under this CLI's stricter omission admission too.
    let mut cold = KernelSessionV2::new("cli-native-3dm-export-cold").map_err(|e| e.to_string())?;
    let (file, _) =
        import_native_3dm_document_at(&bytes, &mut cold, 0).map_err(|e| e.to_string())?;
    strict_graph(&cold)?;
    if file.version != number * 10 {
        return Err("native 3DM output version mismatch".into());
    }
    let answer = json!({
        "ok":true,"schema":"tomo.native-3dm-cli/1","command":"kernel 3dm-export",
        "version":number,"revision":session.revision(),"bytes":bytes.len(),"out":out,
        "document":graph,"approximation":false,"lossless_archive":false,
        "scope":"explicit_native_document_geometry_metadata_occurrences",
    });
    publish_new(out, &bytes)?;
    Ok(answer)
}
