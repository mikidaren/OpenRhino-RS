//! Standalone P2F witness. Input: frozen deterministic blind-oracle log.
//! Output directory must be new or empty; only successful public artifacts
//! are written. Prints machine-readable index even if a model refuses.
use serde_json::{json, Value};
use std::{collections::BTreeSet, env, fs, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    validate::validate,
    BrepBodyV2, ShellKind,
};

type Result<T> = std::result::Result<T, String>;

fn need(ok: bool, because: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(because.into())
    }
}

fn native_bytes(b: &BrepBodyV2) -> Result<Vec<u8>> {
    serde_json::to_vec(b).map_err(|e| e.to_string())
}

fn authored(row: &Value) -> Result<BrepBodyV2> {
    let setup: Vec<Cmd> =
        serde_json::from_value(row["setup"].clone()).map_err(|e| e.to_string())?;
    let edit: Cmd = serde_json::from_value(row["command"].clone()).map_err(|e| e.to_string())?;
    let id = match &edit {
        Cmd::FilletEdge { target, .. } | Cmd::ChamferEdge { target, .. } => {
            EntityIdV2::from(&target.body)
        }
        _ => return Err("not a native slanted fillet or bevel edit".into()),
    };
    let mut s = KernelSessionV2::new("p2f-public-step").map_err(|e| e.to_string())?;
    for c in setup {
        s.execute(c).map_err(|e| e.to_string())?;
    }
    let stock = s.body(&id).map_err(|e| e.to_string())?.clone();
    let rev = s.revision();
    let checkpoint = s.export_checkpoint_json().map_err(|e| e.to_string())?;
    let out = s
        .execute(Cmd::Preview {
            owner: "p2f-public".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .map_err(|e| e.to_string())?
        .output;
    let KernelOutputV2::Preview { lease, .. } = out else {
        return Err("expected native preview".into());
    };
    need(
        s.export_checkpoint_json().map_err(|e| e.to_string())? == checkpoint,
        "preview wrote native archive",
    )?;
    let b = s
        .preview_entity(&lease, &id)
        .map_err(|e| e.to_string())?
        .ok_or("missing native preview entity")?
        .body()
        .ok_or("missing preview body")?
        .clone();
    need(b.placement == stock.placement, "preview placement drift")?;
    need(
        matches!(b.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer),
        "not one closed outer shell",
    )?;
    need(
        (b.vertices.len(), b.edges.len(), b.faces.len()) == (10, 15, 7),
        "unexpected native incidence census",
    )?;
    validate(&b, 1e-9).map_err(|e| e.to_string())?;
    let view = tessellate(&b, 0.002).map_err(|e| e.to_string())?;
    need(
        view.triangle_face_ids.iter().collect::<BTreeSet<_>>()
            == b.faces.iter().map(|f| &f.id).collect(),
        "face picking changed",
    )?;
    need(
        view.edge_segment_ids.iter().collect::<BTreeSet<_>>()
            == b.edges.iter().map(|e| &e.id).collect(),
        "edge picking changed",
    )?;
    s.execute(Cmd::CommitPreview { lease })
        .map_err(|e| e.to_string())?;
    need(s.revision() == rev + 1, "expected one commit")?;
    let body_bytes = native_bytes(&b)?;
    need(
        native_bytes(s.body(&id).map_err(|e| e.to_string())?)? == body_bytes,
        "preview/commit changed persisted body",
    )?;
    let archived = s.export_checkpoint_json().map_err(|e| e.to_string())?;
    let mut cold = KernelSessionV2::import_checkpoint_json("p2f-cold", &archived)
        .map_err(|e| e.to_string())?;
    need(
        cold.export_checkpoint_json().map_err(|e| e.to_string())? == archived,
        "cold checkpoint bytes differ",
    )?;
    cold.execute(Cmd::Undo {}).map_err(|e| e.to_string())?;
    need(
        native_bytes(cold.body(&id).map_err(|e| e.to_string())?)? == native_bytes(&stock)?,
        "cold undo body differs",
    )?;
    cold.execute(Cmd::Redo {}).map_err(|e| e.to_string())?;
    need(
        native_bytes(cold.body(&id).map_err(|e| e.to_string())?)? == body_bytes,
        "cold redo body differs",
    )?;
    Ok(b)
}

fn exchange(b: &BrepBodyV2, schema: StepSchema, path: &Path) -> Result<usize> {
    let text = write_step(b, schema).map_err(|e| e.to_string())?;
    need(
        text.contains("MANIFOLD_SOLID_BREP(")
            && text.contains("CLOSED_SHELL(")
            && !text.contains("FACETED_BREP")
            && !text.contains("TRIANGULATED_FACE_SET"),
        "expected actual analytic closed STEP",
    )?;
    let cold = read_step(&text).map_err(|e| e.to_string())?;
    need(cold == *b, "STEP cold persisted body differs")?;
    let authored = native_bytes(b)?;
    let reopened = native_bytes(&cold)?;
    if authored != reopened {
        let i = authored
            .iter()
            .zip(&reopened)
            .position(|(a, z)| a != z)
            .unwrap_or(authored.len().min(reopened.len()));
        let show = |s: &[u8]| {
            String::from_utf8_lossy(&s[i.saturating_sub(28)..s.len().min(i + 38)]).into_owned()
        };
        return Err(format!(
            "STEP cold native JSON bytes differ at {i}: authored {:?}, reopened {:?}",
            show(&authored),
            show(&reopened)
        ));
    }
    need(
        write_step(&cold, schema).map_err(|e| e.to_string())? == text,
        "STEP byte re-export differs",
    )?;
    fs::write(path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(text.matches("TOMO3D chart archive v1:").count())
}

fn main() {
    let args: Vec<_> = env::args().collect();
    assert_eq!(
        args.len(),
        3,
        "kernel_blind_slanted_step ORACLE_LOG NEW_OR_EMPTY_OUTPUT_DIR"
    );
    let out = Path::new(&args[2]);
    fs::create_dir_all(out).unwrap();
    assert_eq!(
        fs::read_dir(out).unwrap().count(),
        0,
        "refuse stale output files"
    );
    let mut report = Vec::new();
    let mut inputs = BTreeSet::new();
    for line in fs::read_to_string(&args[1]).unwrap().lines() {
        let Some((_, raw)) = line.split_once("kernel_blind_feature_oracle ") else {
            continue;
        };
        let row: Value = serde_json::Deserializer::from_str(raw)
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        let kind = row["family"].as_str().unwrap_or("");
        if !matches!(
            kind,
            "fillet_slanted_extrusion" | "chamfer_slanted_extrusion"
        ) {
            continue;
        }
        let i = row["index"].as_u64().unwrap();
        assert!(
            i < 8 && inputs.insert((kind.to_owned(), i)),
            "duplicate/not-frozen input row"
        );
        let local = authored(&row).and_then(|b| {
            let m = measure(&b).map_err(|e| e.to_string())?;
            let native = json!({"volume":m.volume,"area":m.area,"centroid":m.centroid});
            Ok((b, native))
        });
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let path = out.join(format!("{kind}-{i}-{schema:?}.step"));
            let mut record = json!({"family":kind,"index":i,"schema":format!("{schema:?}"),"path":path,
                "expected":row["expected"],"face_count":7});
            match &local {
                Ok((b, native)) => {
                    record["native"] = native.clone();
                    match exchange(b, schema, &path) {
                        Ok(labels) => {
                            record["status"] = "exact".into();
                            record["archive_comments"] = labels.into();
                        }
                        Err(e) => {
                            record["status"] = "refused".into();
                            record["error"] = e.into();
                        }
                    }
                }
                Err(e) => {
                    record["status"] = "native_edit_error".into();
                    record["error"] = e.to_owned().into();
                }
            }
            report.push(record);
        }
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    if inputs.len() != 16 || report.len() != 32 || report.iter().any(|r| r["status"] != "exact") {
        std::process::exit(1);
    }
}
