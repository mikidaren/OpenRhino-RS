use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    BrepBodyV2, Coedge, Curve3D, Edge, EdgeId, FaceId, ShellKind, Surface3D, TopologyId,
};

fn write_exchange(body: &BrepBodyV2, schema: StepSchema, path: &Path) -> Result<(), String> {
    let bytes = write_step(body, schema).map_err(|e| e.to_string())?;
    if !bytes.contains("CLOSED_SHELL")
        || bytes.contains("FACETED_BREP")
        || bytes.contains("TRIANGULATED_FACE_SET")
    {
        return Err("not a closed analytic STEP body".into());
    }
    let cold = read_step(&bytes).map_err(|e| e.to_string())?;
    if cold != *body {
        return Err("cold native B-Rep differs".into());
    }
    if write_step(&cold, schema).map_err(|e| e.to_string())? != bytes {
        return Err("re-exported STEP differs".into());
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn stations(e: &Edge) -> [f64; 2] {
    let Curve3D::Line { start, end } = e.curve else {
        panic!("nonlinear border")
    };
    [start.z.min(end.z), start.z.max(end.z)]
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let out = Path::new(&args[2]);
    fs::create_dir_all(out).unwrap();
    let mut report = Vec::new();
    let (mut success, mut refused) = (0, 0);
    let input = fs::read_to_string(&args[1]).unwrap();
    for line in input.lines() {
        let Some((_, raw)) = line.split_once("kernel_blind_feature_oracle ") else {
            continue;
        };
        let row: serde_json::Value = serde_json::from_str(raw).unwrap();
        if row["family"] != "chamfer_straight_chain" {
            continue;
        }
        let idx = row["index"].as_u64().unwrap();
        let setup: Vec<Cmd> = serde_json::from_value(row["setup"].clone()).unwrap();
        let edit: Cmd = serde_json::from_value(row["command"].clone()).unwrap();
        let Cmd::ChamferEdges { members } = &edit else {
            unreachable!();
        };
        let id = EntityIdV2::from(&members[0].target.body);
        let named_faces: BTreeMap<_, _> = members
            .iter()
            .map(|m| (m.new_face.clone(), m.target.edge.clone()))
            .collect();
        let mut s = KernelSessionV2::new("native-segmented-chamfer-step").unwrap();
        for cmd in setup {
            s.execute(cmd).unwrap();
        }
        let stock = s.body(&id).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let history = s.history_depths();
        let revision = s.revision();
        let preview_result = s.execute(Cmd::Preview {
            owner: "segmented-native-step-probe".into(),
            base_revision: revision,
            edit: Box::new(edit.clone()),
        });
        if row["status"] == "refusal" {
            let a = preview_result.unwrap_err().to_string();
            assert_eq!(s.execute(edit).unwrap_err().to_string(), a);
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
            assert_eq!(s.history_depths(), history);
            eprintln!("segmented-bevel[{idx}]: exact zero-write refusal: {a}");
            refused += 1;
            continue;
        }
        let KernelOutputV2::Preview { lease, .. } = preview_result.unwrap().output else {
            panic!("case {idx}: missing native preview")
        };
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.history_depths(), history);
        let staged = s
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        assert_eq!(staged.placement, stock.placement);
        assert!(matches!(staged.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
        assert_eq!(
            staged.vertices.len() + staged.faces.len() - staged.edges.len(),
            2
        );
        assert_eq!(staged.faces.len(), stock.faces.len() + named_faces.len());
        let mut actual_faces = BTreeMap::<FaceId, BTreeSet<EdgeId>>::new();
        let mut twin_owner = BTreeMap::new();
        let coedges: BTreeMap<_, &Coedge> = staged.coedges.iter().map(|c| (&c.id, c)).collect();
        let mut frame = None;
        for (f, _) in &named_faces {
            let face = staged.faces.iter().find(|p| &p.id == f).unwrap();
            let Surface3D::Plane { frame: fr } = face.surface else {
                panic!("not a true planar bevel");
            };
            assert_eq!(*frame.get_or_insert(fr), fr);
            let wire = staged
                .loops
                .iter()
                .find(|l| Some(&l.id) == face.outer_loop.as_ref())
                .unwrap();
            assert_eq!(wire.coedges.len(), 4);
            for id in &wire.coedges {
                let c = coedges[id];
                let twin = coedges[c.twin.as_ref().unwrap()];
                assert_eq!(twin.twin.as_ref(), Some(&c.id));
                assert_ne!(twin.orientation, c.orientation);
                actual_faces
                    .entry(f.clone())
                    .or_default()
                    .insert(c.edge.clone());
                twin_owner
                    .entry(c.edge.clone())
                    .or_insert_with(Vec::new)
                    .push(f);
            }
        }
        let seams = twin_owner.values().filter(|v| v.len() == 2).count();
        assert_eq!(seams, named_faces.len() - 1);
        let display = tessellate(&staged, 0.002).unwrap();
        assert_eq!(
            display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            staged.faces.iter().map(|f| &f.id).collect()
        );
        assert_eq!(
            display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            staged.edges.iter().map(|e| &e.id).collect()
        );
        let receipt = s.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(receipt.revision, revision + 1);
        assert_eq!(s.history_depths(), (history.0 + 1, 0));
        let KernelOutputV2::Edited { change } = receipt.output else {
            panic!("native commit missing")
        };
        assert_eq!(change.topology.split.len(), named_faces.len());
        let mut all_descendants = BTreeSet::new();
        for (f, e) in &named_faces {
            let source = stock.edges.iter().find(|v| &v.id == e).unwrap();
            let split = change
                .topology
                .split
                .iter()
                .find(|r| r.from.entity == TopologyId::Edge(e.clone()))
                .unwrap();
            assert_eq!(split.into.len(), 2);
            for r in &split.into {
                let TopologyId::Edge(id) = &r.entity else {
                    panic!("non-edge evolution")
                };
                assert!(all_descendants.insert(id));
                assert!(actual_faces[f].contains(id));
                let v = staged.edges.iter().find(|x| &x.id == id).unwrap();
                assert_eq!(stations(v), stations(source));
            }
        }
        assert_eq!(s.body(&id).unwrap(), &staged);
        let archive = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-segmented-bevel", &archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &stock);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &staged);
        eprintln!("segmented-bevel[{idx}]: {} genuine named co-planar faces, {seams} reciprocal seams, {} distinct descendants; native preview + all pick IDs + one commit + cold history",named_faces.len(),all_descendants.len());
        success += 1;
        let m = measure(&staged).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let p = out.join(format!("segmented-bevel-{idx}-{schema:?}.step"));
            let result = write_exchange(&staged, schema, &p);
            report.push(serde_json::json!({
                "index":idx,"schema":format!("{schema:?}"),"path":p,
                "expected":row["expected"],"native":{"volume":m.volume,"area":m.area,"centroid":m.centroid},
                "face_count":staged.faces.len(),"status":if result.is_ok() {"exact"} else {"refused"},
                "error":result.err(),
            }));
        }
    }
    assert_eq!(success + refused, 8);
    assert_eq!(report.len(), 2 * success);
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
