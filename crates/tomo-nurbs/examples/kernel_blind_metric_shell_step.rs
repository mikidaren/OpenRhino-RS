use serde_json::{json, Value};
use std::{env, fs, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
};
fn main() {
    let args: Vec<_> = env::args().collect();
    assert_eq!(
        args.len(),
        3,
        "kernel_blind_metric_shell_step ORACLE_LOG NEW_OUTPUT_DIR"
    );
    let out = Path::new(&args[2]);
    fs::create_dir(out).unwrap();
    let mut results = Vec::new();
    for line in fs::read_to_string(&args[1]).unwrap().lines() {
        let Some((_, payload)) = line.split_once("kernel_blind_shell_oracle ") else {
            continue;
        };
        let row: Value = serde_json::Deserializer::from_str(payload)
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        let kind = row["class"].as_str().unwrap();
        let affine = kind == "affine_shell_batch"
            && row["index"] == 0
            && row["commands"].as_array().unwrap().last().unwrap()["members"][0]["boundary"]
                ["opening_faces"]
                == json!(["f1", "f5"]);
        if !affine && !matches!(kind, "oblique_l_shell" | "oblique_l_offset") {
            continue;
        }
        let i = row["index"].as_u64().unwrap();
        let cmds: Vec<KernelCommandV2> = serde_json::from_value(row["commands"].clone()).unwrap();
        let mut s = KernelSessionV2::new("skew-l-audit").unwrap();
        for c in cmds {
            s.execute(c).unwrap();
        }
        let b = s.body(&EntityIdV2("stock".into())).unwrap();
        let n = measure(b).unwrap();
        let file = out.join(format!("{kind}-{i}.native.json"));
        let body_bytes = serde_json::to_vec_pretty(b).unwrap();
        fs::write(&file, &body_bytes).unwrap();
        let boards=[StepSchema::Ap214,StepSchema::Ap242].map(|schema|match write_step(b,schema){
   Err(e)=>json!({"status":"refused","schema":format!("{schema:?}"),"error":e.to_string()}),
   Ok(txt)=>match read_step(&txt){
    Err(e)=>json!({"status":"readback_error","schema":format!("{schema:?}"),"error":e.to_string()}),
    Ok(cold)=>{
     let res=if serde_json::to_vec_pretty(&cold).unwrap()!=body_bytes{"record_mismatch"}
       else if write_step(&cold,schema).ok().as_deref()!=Some(txt.as_str()){"reexport_mismatch"}
       else {"exact"};
     let path=out.join(format!("{kind}-{i}-{schema:?}.step"));if res=="exact"{fs::write(&path,txt).unwrap();}
     json!({"status":res,"schema":format!("{schema:?}"),"step_path":path})
    }
   }
  });
        results.push(json!({"index":i,"family":kind,"native_path":file,"vertices":b.vertices.len(),"edges":b.edges.len(),"faces":b.faces.len(),"loops":b.loops.len(),"expected":row["expected"],"euler":row["euler"],"native":{"volume":n.volume,"area":n.area,"centroid":n.centroid},"schema":boards}));
    }
    assert_eq!(results.len(), 25);
    println!("{}", serde_json::to_string_pretty(&results).unwrap());
    if results
        .iter()
        .flat_map(|r| r["schema"].as_array().unwrap())
        .any(|s| s["status"] != "exact")
    {
        std::process::exit(1);
    }
}
