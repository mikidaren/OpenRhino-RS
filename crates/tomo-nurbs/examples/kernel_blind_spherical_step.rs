use std::{collections::{BTreeMap, BTreeSet}, env, fs, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    Surface3D,
};

fn main() {
    let args: Vec<_> = env::args().collect();
    let out = Path::new(&args[2]);
    fs::create_dir_all(out).unwrap();
    let mut report = Vec::new();
    let input = fs::read_to_string(&args[1]).unwrap();
    for line in input.lines() {
        let Some((_, raw)) = line.split_once("kernel_blind_feature_oracle ") else { continue; };
        let row: serde_json::Value = serde_json::Deserializer::from_str(raw)
            .into_iter().next().unwrap().unwrap();
        if row["family"] != "fillet_three_rail_sphere" { continue; }
        let i = row["index"].as_u64().unwrap();
        let setup: Vec<KernelCommandV2> = serde_json::from_value(row["setup"].clone()).unwrap();
        let edit: KernelCommandV2 = serde_json::from_value(row["command"].clone()).unwrap();
        let id = EntityIdV2(row["command"]["body"].as_str().unwrap().into());
        let mut s = KernelSessionV2::new("native-spherical-step-probe").unwrap();
        for cmd in setup { s.execute(cmd).unwrap(); }
        let stock = s.body(&id).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let KernelOutputV2::Preview { lease, .. } = s.execute(KernelCommandV2::Preview {
            owner: "native-step-probe".into(), base_revision: revision, edit: Box::new(edit),
        }).unwrap().output else { panic!("missing true preview") };
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let preview = s.preview_entity(&lease, &id).unwrap().unwrap().body().unwrap().clone();
        let pose = preview.placement;
        assert_eq!(pose, stock.placement);
        let d = tessellate(&preview, 0.002).unwrap();
        assert_eq!(d.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            preview.faces.iter().map(|f| &f.id).collect());
        assert_eq!(d.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            preview.edges.iter().map(|e| &e.id).collect());
        let mut pairs = BTreeMap::new();
        for tri in d.mesh.indices.chunks_exact(3) {
            for (a,b) in [(tri[0],tri[1]),(tri[1],tri[2]),(tri[2],tri[0])] {
                let [a,b] = [a,b].map(|i| d.mesh.positions[i as usize]
                    .map(|v| if v == 0. { 0 } else { v.to_bits() }));
                assert_ne!(a, b);
                let (key, which) = if a < b { ([a,b],0) } else { ([b,a],1) };
                pairs.entry(key).or_insert([0_u32;2])[which] += 1;
            }
        }
        assert!(pairs.values().all(|x| *x == [1,1]));
        s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(s.revision(), revision+1);
        assert_eq!(s.body(&id).unwrap(), &preview);
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-native-step", &s.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &preview);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &stock);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &preview);
        let mut stations=vec![];
        for f in &preview.faces {
            if let Surface3D::Cylinder { .. } = f.surface {
                stations.push(f.domain.v.min);
            }
        }
        assert_eq!(stations.len(),3);
        eprintln!("spherical-star[{i}] native preview/display/packed boundary/cold history verified; axial minima {stations:?}");
        let body = &preview;
        let m = measure(body).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let path = out.join(format!("spherical-star-{i}-{schema:?}.step"));
            let proof = (|| {
                let bytes = write_step(body, schema).map_err(|e| e.to_string())?;
                let cold = read_step(&bytes).map_err(|e| e.to_string())?;
                if cold != *body { return Err("cold native B-Rep differs".to_string()); }
                if write_step(&cold, schema).map_err(|e| e.to_string())? != bytes {
                    return Err("re-exported STEP differs".to_string());
                }
                fs::write(&path, &bytes).unwrap();
                Ok(())
            })();
            let mut result = serde_json::json!({"index":i,"schema":format!("{schema:?}"),"path":path,"expected":row["expected"],
                "native": {"volume":m.volume,"area":m.area,"centroid":m.centroid}});
            match proof {
                Ok(()) => { result["status"] = "exact".into(); }
                Err(e) => { result["status"] = "refused".into(); result["error"] = e.into(); }
            }
            report.push(result);
        }
    }
    assert_eq!(report.len(), 16);
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
