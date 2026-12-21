use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{create_vff, VffCreateOptions};
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2 as Cmd, measure::measure, session::KernelSessionV2,
};
use tomo_skp::{
    inspect_skp_exact_vff, prepare_skp_exact_vff_batch, prepare_skp_exact_vff_batch_with_profile,
    SkpImportOptions,
};
pub fn author(variant: &str) -> Vec<u8> {
    let mut doc = create_vff(VffCreateOptions {
        guid_seed: Some(2026),
        save_time: Some(1730000000),
        definition_time: Some(1730000000),
        model_guid: Some(vec![1; 16]),
    })
    .unwrap();
    let mut leaf = doc
        .add_component_definition("triangle prism", &DefinitionOptions::default())
        .unwrap();
    // Asymmetric 3-4-5 right triangle extruded 2in.
    let v = [
        [0., 0., 0.],
        [4., 0., 0.],
        [0., 3., 0.],
        [0., 0., 2.],
        [4., 0., 2.],
        [0., 3., 2.],
    ];
    for row in [
        &[0, 2, 1][..],
        &[3, 4, 5],
        &[0, 1, 4, 3],
        &[1, 2, 5, 4],
        &[2, 0, 3, 5],
    ] {
        leaf.add_face(
            &row.iter().map(|&i| v[i]).collect::<Vec<_>>(),
            &FaceOptions::default(),
        )
        .unwrap();
    }
    let leaf = leaf.close().unwrap();
    let reflect = Some([-1., 0., 0., 0., 1., 0., 0., 0., 1.]);
    let mut assembly = doc
        .add_component_definition("assembly", &DefinitionOptions::default())
        .unwrap();
    assembly
        .add_instance(
            &leaf,
            &InstanceOptions {
                translation: [4., 0., 0.],
                matrix3x3: if variant == "double-reflection" {
                    reflect
                } else {
                    None
                },
                ..Default::default()
            },
        )
        .unwrap();
    let assembly = assembly.close().unwrap();
    doc.add_instance(
        &assembly,
        &InstanceOptions {
            translation: [0., 0., 8.],
            matrix3x3: if variant == "double-reflection" {
                reflect
            } else {
                None
            },
            ..Default::default()
        },
    )
    .unwrap();
    doc.add_instance(
        &leaf,
        &InstanceOptions {
            translation: [0., 8., 0.],
            matrix3x3: if variant == "proper" { None } else { reflect },
            ..Default::default()
        },
    )
    .unwrap();
    doc.to_bytes().unwrap()
}
fn result<T: serde::Serialize, E: std::fmt::Debug>(v: Result<T, E>) -> Value {
    match v {
        Ok(v) => json!({"ok":v}),
        Err(e) => json!({"error":format!("{e:?}")}),
    }
}
pub fn read(name: &str, bytes: &[u8]) -> Value {
    let opts = SkpImportOptions::default();
    let inspect = result(inspect_skp_exact_vff(bytes, &opts));
    let strict = result(prepare_skp_exact_vff_batch("j2-source", bytes, &opts));
    let opt = prepare_skp_exact_vff_batch_with_profile("j2-source", bytes, &opts, true);
    let prof = match opt {
        Ok(p) => {
            let mut session = KernelSessionV2::new("j2-skp").unwrap();
            let n = p.bodies.len();
            let metrics=p.bodies.iter().map(|b|measure(b).map(|m|json!({"volume":m.volume,"area":m.area,"centroid":m.centroid,"bounds":m.bounds}))).collect::<Result<Vec<_>,_>>().unwrap();
            let r = session
                .import_bodies_atomic_at(0, p.bodies.clone())
                .unwrap();
            let cp = session.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("j2-cold", &cp).unwrap();
            assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
            assert_eq!(cold.entities().count(), n);
            cold.execute(Cmd::Undo {}).unwrap();
            assert_eq!(cold.entities().count(), 0);
            cold.execute(Cmd::Redo {}).unwrap();
            assert_eq!(cold.entities().count(), n);
            json!({"ok":p,"change":r,"checkpoint":cp,"metrics":metrics,"cold":true})
        }
        Err(e) => json!({"error":format!("{e:?}")}),
    };
    json!({"name":name,"inspection":inspect,"strict":strict,"profile":prof})
}

#[cfg(not(target_arch = "wasm32"))]
pub fn native_exports(input: &std::path::Path, out: &std::path::Path) -> Value {
    use tomo_skp::export_skp_exact_body;
    let opts = SkpImportOptions::default();
    let mut rows = vec![];
    for v in ["proper", "reflection", "double-reflection"] {
        let src = std::fs::read(input.join(format!("authored-{v}.skp"))).unwrap();
        let p = prepare_skp_exact_vff_batch_with_profile("j2-export-source", &src, &opts, true)
            .unwrap();
        for (i, b) in p.bodies.iter().enumerate() {
            let raw = export_skp_exact_body(b).unwrap();
            let back = prepare_skp_exact_vff_batch("j2-export-reload", &raw, &opts).unwrap();
            assert_eq!(back.bodies.len(), 1);
            let m = measure(b).unwrap();
            let n = measure(&back.bodies[0]).unwrap();
            assert!(
                (m.volume - n.volume).abs() < 1e-12
                    && (m.area - n.area).abs() < 1e-12
                    && m.centroid.distance(n.centroid) < 1e-9
            );
            let name = format!("tomo-{v}-{i}.skp");
            std::fs::write(out.join(&name), &raw).unwrap();
            rows.push(json!({"name":name,"volume":m.volume,"centroid":m.centroid,"area":m.area,"back":back.sources,"bytes":raw.len()}));
        }
    }
    json!(rows)
}
