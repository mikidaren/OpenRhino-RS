use std::path::PathBuf;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
};
fn main() {
    let mut args = std::env::args().skip(1);
    let rows = std::fs::read_to_string(args.next().expect("frozen shell witness log")).unwrap();
    let output = PathBuf::from(args.next().expect("artifact directory"));
    std::fs::create_dir_all(&output).unwrap();
    let mut audit = Vec::new();
    for line in rows.lines() {
        let Some((_, line)) = line.split_once("kernel_blind_shell_oracle ") else {
            continue;
        };
        let r: serde_json::Value = serde_json::Deserializer::from_str(line)
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        if r["class"] != "perforated_shell_open" {
            continue;
        }
        let index = r["index"].as_u64().unwrap();
        let cmds: Vec<KernelCommandV2> = serde_json::from_value(r["commands"].clone()).unwrap();
        let (command, setup) = cmds.split_last().unwrap();
        let mut s = KernelSessionV2::new("annular-open-audit").unwrap();
        for cmd in setup {
            s.execute(cmd.clone()).unwrap();
        }
        let id = EntityIdV2("stock".into());
        let stock = s.body(&id).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let KernelOutputV2::Preview { lease, change } = s
            .execute(KernelCommandV2::Preview {
                owner: "annular-open".into(),
                base_revision: revision,
                edit: Box::new(command.clone()),
            })
            .unwrap_or_else(|e| panic!("seed {index}: native preview refused: {e}"))
            .output
        else {
            panic!("seed {index}: missing native preview");
        };
        assert_eq!(change.topology.split.len(), 1);
        assert_eq!(change.topology.split[0].into.len(), 2);
        let preview = s
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        let view = tessellate(&preview, 0.001).unwrap_or_else(|e| panic!("seed {index}: {e}"));
        assert!(preview
            .faces
            .iter()
            .all(|f| view.triangle_face_ids.contains(&f.id)));
        assert!(preview
            .edges
            .iter()
            .all(|e| view.edge_segment_ids.contains(&e.id)));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(s.revision(), revision + 1);
        assert_eq!(s.body(&id).unwrap(), &preview);
        let cold = s.export_checkpoint_json().unwrap();
        let mut s = KernelSessionV2::import_checkpoint_json("annular-open-cold", &cold).unwrap();
        assert_eq!(s.body(&id).unwrap(), &preview);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&id).unwrap(), &stock);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        let b = s.body(&id).unwrap();
        assert_eq!(b, &preview);
        eprintln!("seed {index}: true preview, all native topology picks, one commit, cold undo/redo exact");

        for (schema, label) in [(StepSchema::Ap214, "AP214"), (StepSchema::Ap242, "AP242")] {
            let file = output.join(format!("annular-open-{index}-{label}.step"));
            let (written, error) = match write_step(b, schema) {
                Ok(text) => {
                    assert!(text.contains("MANIFOLD_SOLID_BREP"));
                    assert!(
                        !text.contains("FACETED_BREP") && !text.contains("TRIANGULATED_FACE_SET")
                    );
                    std::fs::write(&file, &text).unwrap();
                    let error = match read_step(&text) {
                        Ok(reply) if reply == *b => None,
                        Ok(_) => Some("exact archive differs".into()),
                        Err(e) => Some(format!("read: {e}")),
                    };
                    (true, error)
                }
                Err(e) => (false, Some(format!("write: {e}"))),
            };
            let mut expected = r["expected"].clone();
            expected["euler"] = r["euler"].clone();
            audit.push(serde_json::json!({
                "index":index,"schema":label,"file":file,"written":written,"expected":expected,"error":error,
            }));
        }
    }
    assert_eq!(audit.len(), 24);
    println!("{}", serde_json::to_string_pretty(&audit).unwrap());
}
