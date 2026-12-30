use std::{collections::BTreeSet, env, fs, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    BrepBodyV2, ShellKind, Surface3D,
};

fn step(body: &BrepBodyV2, schema: StepSchema, path: &Path) -> Result<(), String> {
    let bytes = write_step(body, schema).map_err(|e| e.to_string())?;
    if !bytes.contains("CLOSED_SHELL") || bytes.contains("FACETED_BREP")
        || bytes.contains("TRIANGULATED_FACE_SET") { return Err("not a closed analytic STEP body".into()); }
    let cold = read_step(&bytes).map_err(|e| e.to_string())?;
    if cold != *body { return Err("cold native B-Rep differs".into()); }
    if write_step(&cold, schema).map_err(|e| e.to_string())? != bytes {
        return Err("re-exported STEP differs".into());
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let out = Path::new(&args[2]);
    fs::create_dir_all(out).unwrap();
    let mut report = Vec::new();
    let mut preview_count = 0;
    let mut negative_count = 0;
    let input = fs::read_to_string(&args[1]).unwrap();
    for line in input.lines() {
        let Some((_, raw)) = line.split_once("kernel_blind_feature_oracle ") else { continue; };
        let row: serde_json::Value = serde_json::from_str(raw).unwrap();
        let family = row["family"].as_str().unwrap();
        if !matches!(family, "chamfer_unequal_rail_star" | "chamfer_equal_star_miter") { continue; }
        let idx = row["index"].as_u64().unwrap();
        let setup: Vec<Cmd> = serde_json::from_value(row["setup"].clone()).unwrap();
        let edit: Cmd = serde_json::from_value(row["command"].clone()).unwrap();
        let Cmd::ChamferEdgeStar {body, members, corner_face} = &edit else { unreachable!(); };
        let id = EntityIdV2::from(body);
        let named_faces: BTreeSet<_> = members.iter().map(|m| m.new_face.clone())
            .chain(corner_face.iter().cloned()).collect();
        let rails: BTreeSet<_> = members.iter().map(|m| m.edge.clone()).collect();
        let mut session = KernelSessionV2::new("native-chamfer-step-probe").unwrap();
        for cmd in setup { session.execute(cmd).unwrap(); }
        let stock = session.body(&id).unwrap().clone();
        let before = session.export_checkpoint_json().unwrap();
        let history = session.history_depths();
        let revision = session.revision();
        let preview_result = session.execute(Cmd::Preview {
            owner: "chamfer-native-step-probe".into(),
            base_revision: revision,
            edit: Box::new(edit.clone()),
        });
        if row["status"] == "refusal" {
            assert_eq!(family, "chamfer_unequal_rail_star");
            assert!(idx >= 6);
            let a = preview_result.unwrap_err().to_string();
            let b = session.execute(edit).unwrap_err().to_string();
            assert!(a.contains("no certified exact binary64 witness") && a == b);
            assert_eq!(session.export_checkpoint_json().unwrap(), before);
            assert_eq!(session.history_depths(), history);
            eprintln!("{family}[{idx}]: preview/execute refused with unchanged exact session");
            negative_count += 1;
            continue;
        }
        let KernelOutputV2::Preview { lease, .. } = preview_result.unwrap().output
            else { panic!("{family}[{idx}] missing native preview") };
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        assert_eq!(session.history_depths(), history);
        let staged = session.preview_entity(&lease, &id).unwrap().unwrap().body().unwrap().clone();
        assert_eq!(staged.placement, stock.placement);
        assert!(matches!(staged.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
        assert!(staged.faces.iter().all(|f| matches!(f.surface, Surface3D::Plane {..})));
        assert_eq!(staged.faces.len(), stock.faces.len() + named_faces.len());
        assert!(named_faces.iter().all(|id| staged.faces.iter().any(|f| &f.id == id)));
        assert!(staged.edges.iter().all(|e| !rails.contains(&e.id)));
        let display = tessellate(&staged, 0.002).unwrap();
        assert_eq!(display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            staged.faces.iter().map(|f| &f.id).collect());
        assert_eq!(display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            staged.edges.iter().map(|e| &e.id).collect());
        let receipt = session.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(receipt.revision, revision + 1);
        assert_eq!(session.history_depths(), (history.0 + 1, 0));
        assert_eq!(session.body(&id).unwrap(), &staged);
        let saved = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-native-chamfer-step", &saved).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
        assert_eq!(cold.body(&id).unwrap(), &staged);
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &stock);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &staged);
        eprintln!("{family}[{idx}]: native preview/real face and edge picking/one commit/cold UndoRedo verified");
        preview_count += 1;
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let label = format!("{family}-{idx}-{schema:?}");
            let path = out.join(format!("{label}.step"));
            step(&staged, schema, &path).unwrap_or_else(|err| panic!("{label}: {err}"));
            let mass = measure(&staged).unwrap();
            report.push(serde_json::json!({
                "family":family, "index":idx, "schema":format!("{schema:?}"), "path":path,
                "mode":"world", "expected":row["expected"], "pose":row["setup"][0]["placement"],
                "native":{"volume":mass.volume,"area":mass.area,"centroid":mass.centroid},
                "status":"exact",
            }));
        }
    }
    assert_eq!((preview_count, negative_count, report.len()), (14, 2, 28));
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
