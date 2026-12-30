//! Optional native STEP replay of the frozen oblique Boolean oracle rows.
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
};
type J = serde_json::Value;
fn main() {
    let mut args = std::env::args().skip(1);
    let source = args.next().expect("original native oracle rows");
    let out = args.next().expect("output directory");
    std::fs::create_dir_all(&out).unwrap();
    let mut index = Vec::new();
    for line in std::fs::read_to_string(source).unwrap().lines() {
        let Some((_, json)) = line.split_once("kernel_blind_curved_oracle ") else {
            continue;
        };
        let v: J = serde_json::from_str(json).unwrap();
        let case = v["case"].as_str().unwrap();
        if !case.starts_with("cylinder-oblique-") {
            continue;
        }
        let mut session = KernelSessionV2::new("oblique-step-batch").unwrap();
        let b = v["cut_bodies"].as_array().unwrap();
        for solid in b {
            session
                .execute(KernelCommandV2::ImportBrep {
                    archive: solid.to_string(),
                })
                .unwrap();
        }
        let op = v["operation"].as_str().unwrap();
        let cmd: KernelCommandV2 = serde_json::from_value(serde_json::json!({
            "type":"boolean","operation":op,"left":b[0]["id"],"right":b[1]["id"],
        }))
        .unwrap();
        session.execute(cmd).unwrap();
        let bodies: Vec<_> = session.entities().filter_map(|(_, e)| e.body()).collect();
        let [body] = bodies.as_slice() else {
            panic!("expected one exact output for {case}/{op}")
        };
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            match write_step(body, schema) {
                Ok(output) => {
                    assert_eq!(read_step(&output).unwrap(), **body);
                    let path = format!("{out}/{case}-{op}-{schema:?}.step");
                    std::fs::write(&path, output).unwrap();
                    index.push(serde_json::json!({
                        "case":case,"operation":op,"schema":format!("{schema:?}"),
                        "status":"exact","path":path,"expected":v["expected"],
                    }));
                }
                Err(e) => index.push(serde_json::json!({
                    "case":case,"operation":op,"schema":format!("{schema:?}"),
                    "status":"refused","error":e.to_string(),
                })),
            }
        }
    }
    assert_eq!(index.len(), 48);
    println!("{}", serde_json::to_string_pretty(&index).unwrap());
    assert!(
        index.iter().all(|row| row["status"] == "exact"),
        "all 48 native STEP outputs must round-trip"
    );
}
