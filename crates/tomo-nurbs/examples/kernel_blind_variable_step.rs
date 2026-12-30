use std::path::PathBuf;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
};
fn main() {
    let mut args = std::env::args().skip(1);
    let input = std::fs::read_to_string(args.next().expect("blind log")).unwrap();
    let output = PathBuf::from(args.next().expect("artifact directory"));
    std::fs::create_dir_all(&output).unwrap();
    let mut audit = Vec::new();
    for line in input.lines() {
        let Some((_, line)) = line.split_once("kernel_blind_feature_oracle ") else {
            continue;
        };
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        if row["family"] != "variable_near_limit" {
            continue;
        }
        let index = row["index"].as_u64().unwrap();
        let mut session = KernelSessionV2::new("variable-step").unwrap();
        for j in row["setup"].as_array().unwrap() {
            let setup: KernelCommandV2 = serde_json::from_value(j.clone()).unwrap();
            session.execute(setup).unwrap();
        }
        let cmd: KernelCommandV2 = serde_json::from_value(row["command"].clone()).unwrap();
        let id = EntityIdV2("member".into());
        let revision = session.revision();
        let before = session.export_checkpoint_json().unwrap();
        let stock = session.body(&id).unwrap().clone();
        let KernelOutputV2::Preview { lease, .. } = session
            .execute(KernelCommandV2::Preview {
                owner: "variable-step".into(),
                base_revision: revision,
                edit: Box::new(cmd),
            })
            .unwrap()
            .output
        else {
            panic!("missing true native preview for {index}")
        };
        let preview = session
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        let visual = tessellate(&preview, 0.001).unwrap();
        assert!(
            preview
                .faces
                .iter()
                .all(|f| visual.triangle_face_ids.contains(&f.id)),
            "{index}: missing face pick"
        );
        assert!(
            preview
                .edges
                .iter()
                .all(|e| visual.edge_segment_ids.contains(&e.id)),
            "{index}: missing edge pick"
        );
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        session
            .execute(KernelCommandV2::CommitPreview { lease })
            .unwrap();
        assert_eq!(session.revision(), revision + 1);
        assert_eq!(session.body(&id).unwrap(), &preview);
        let cp = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-variable-step", &cp).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &preview);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &stock);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        let b = cold.body(&id).unwrap();
        assert_eq!(b, &preview);
        eprintln!(
            "variable case {index}: native preview/display/single commit/cold undo+redo exact"
        );
        for (schema, label) in [(StepSchema::Ap214, "AP214"), (StepSchema::Ap242, "AP242")] {
            let file = output.join(format!("variable-{index}-{label}.step"));
            let error = match write_step(b, schema) {
                Ok(text) => {
                    assert!(text.contains("RATIONAL_B_SPLINE_SURFACE"));
                    assert!(
                        !text.contains("FACETED_BREP") && !text.contains("TRIANGULATED_FACE_SET")
                    );
                    std::fs::write(&file, &text).unwrap();
                    match read_step(&text) {
                        Ok(reply) if reply == *b => None,
                        Ok(_) => Some("exact archive differs".to_string()),
                        Err(e) => Some(format!("read: {e}")),
                    }
                }
                Err(e) => Some(format!("write: {e}")),
            };
            audit.push(serde_json::json!({
                "index": index,"schema": label,"file": file,"expected": row["expected"],"error": error
            }));
        }
    }
    assert_eq!(audit.len(), 16);
    println!("{}", serde_json::to_string_pretty(&audit).unwrap());
}
