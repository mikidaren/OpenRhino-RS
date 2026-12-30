use std::{collections::BTreeSet, fs, path::PathBuf};

use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    validate::validate,
    BrepBodyV2, ShellKind,
};

fn check_body(body: &BrepBodyV2, row: &Value) {
    validate(body, 1e-9).unwrap();
    assert!(body.shells.iter().all(|s| s.kind != ShellKind::Open));
    assert_eq!(
        body.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Void)
            .count() as u64,
        row["voids"].as_u64().unwrap()
    );
    let chi = body.vertices.len() as i64 - body.edges.len() as i64
        + body
            .faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as i64)
            .sum::<i64>();
    assert_eq!(chi, row["euler"].as_i64().unwrap());
    let mp = measure(body).unwrap();
    let e = &row["expected"];
    assert!((mp.volume - e["volume"].as_f64().unwrap()).abs() < 2e-8);
    assert!((mp.area - e["area"].as_f64().unwrap()).abs() < 2e-8);
    assert!(
        mp.centroid
            .distance(serde_json::from_value(e["centroid"].clone()).unwrap())
            < 2e-8
    );
}

fn exercise(row: &Value, folder: &PathBuf) -> Value {
    let class = row["class"].as_str().unwrap();
    let index = row["index"].as_u64().unwrap();
    let id = EntityIdV2("stock".into());
    let mut cmds = row["commands"].as_array().unwrap().clone();
    let edit: Cmd = serde_json::from_value(cmds.pop().unwrap()).unwrap();
    let mut live = KernelSessionV2::new("pack2c-perforated-witness").unwrap();
    for command in cmds {
        live.execute(serde_json::from_value(command).unwrap())
            .unwrap();
    }
    let stock = live.body(&id).unwrap().clone();
    let cp = live.export_checkpoint_json().unwrap();
    let rev = live.revision();
    let preview = live.execute(Cmd::Preview {
        owner: "pack2c-perforated-witness".into(),
        base_revision: rev,
        edit: Box::new(edit),
    });
    assert_eq!(live.export_checkpoint_json().unwrap(), cp);
    let preview = match preview {
        Ok(value) => value,
        Err(e) => return json!({"class":class,"index":index,"preview":e.to_string()}),
    };
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        panic!("expected native preview for {class} {index}");
    };
    let product = live
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    check_body(&product, row);
    let display = match tessellate(&product, 0.001) {
        Ok(display) => {
            let faces: BTreeSet<_> = display.triangle_face_ids.iter().collect();
            let edges: BTreeSet<_> = display.edge_segment_ids.iter().collect();
            let missing_faces: Vec<_> = product
                .faces
                .iter()
                .filter(|f| !faces.contains(&f.id))
                .map(|f| &f.id)
                .collect();
            let missing_edges: Vec<_> = product
                .edges
                .iter()
                .filter(|e| !edges.contains(&e.id))
                .map(|e| &e.id)
                .collect();
            if missing_faces.is_empty() && missing_edges.is_empty() {
                json!("all_native_faces_and_edges_pickable")
            } else {
                json!({"missing_faces": missing_faces,"missing_edges":missing_edges})
            }
        }
        Err(e) => json!({"error":e.to_string()}),
    };
    live.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(live.revision(), rev + 1);
    assert_eq!(live.body(&id).unwrap(), &product);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "pack2c-perforated-cold",
        &live.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    assert_eq!(cold.body(&id).unwrap(), &product);
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &stock);
    cold.execute(Cmd::Redo {}).unwrap();
    let solid = cold.body(&id).unwrap();
    assert_eq!(solid, &product);
    let mut steps = vec![];
    for (label, schema) in [("AP214", StepSchema::Ap214), ("AP242", StepSchema::Ap242)] {
        let result = match write_step(solid, schema) {
            Ok(text) => {
                assert!(!text.contains("FACETED_BREP") && !text.contains("TRIANGULATED_FACE_SET"));
                let file = folder.join(format!("{class}-{index}-{label}.step"));
                match read_step(&text) {
                    Ok(read) => {
                        check_body(&read, row);
                        let exact = read == *solid;
                        let archive_equal = serde_json::to_vec(&read).unwrap()
                            == serde_json::to_vec(solid).unwrap();
                        let step_equal = write_step(&read, schema)
                            .is_ok_and(|again| again.as_bytes() == text.as_bytes());
                        if exact && archive_equal && step_equal {
                            fs::write(&file, &text).unwrap();
                            json!({"file":file,"native_mass_topology_readback":"passed","exact_archive":true,
                                "native_json_bytes_equal":true,"step_reexport_bytes_equal":true})
                        } else {
                            json!({"read_error":"native archive or STEP re-export bytes differ"})
                        }
                    }
                    Err(e) => json!({"read_error":e.to_string()}),
                }
            }
            Err(e) => json!({"write_error":e.to_string()}),
        };
        steps.push(json!({"schema":label,"result":result}));
    }
    json!({"class":class,"index":index,"preview":"passed","display":display,
        "atomic_cold_history":"passed","steps":steps})
}

fn main() {
    let mut args = std::env::args().skip(1);
    let log = fs::read_to_string(args.next().expect("serialized blind rows path")).unwrap();
    let folder = PathBuf::from(args.next().expect("STEP artifact directory"));
    assert!(args.next().is_none(), "expected ORACLE_LOG NEW_OUTPUT_DIR");
    fs::create_dir(&folder).unwrap();
    let mut count = 0;
    for line in log.lines() {
        let Some((_, payload)) = line.split_once("kernel_blind_shell_oracle ") else {
            continue;
        };
        let row: Value = serde_json::from_str(payload).unwrap();
        if !matches!(row["class"].as_str(), Some("perforated_shell_sealed")) {
            continue;
        }
        println!("{}", exercise(&row, &folder));
        count += 1;
    }
    assert_eq!(count, 12, "missing seeded sealed-perforated witness rows");
}
