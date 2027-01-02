//! Place one exact local native asset as a linked reusable definition. The
//! source stays read-only; the target receives one ordinary native Undo edit.
use super::{ToolArgs, append_document_cli::digest};
use crate::{
    checkpoint_carrier::CheckpointCarrier,
    exact_io::{
        MAX_EXACT_READ_BYTES, MAX_NATIVE_CHECKPOINT_BYTES, publish_new, read_limited_bytes,
    },
    scene::{CliResult, extension},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tomo_nurbs::{
    brep::v2::{
        command::{KernelCommandV2, KernelOutputV2, KernelReplyV2},
        session::KernelSessionV2,
        session_document::*,
        workbench_exchange::export_scope,
    },
    io_3dm_v2::{MAX_NATIVE_3DM_DOCUMENT_BYTES, import_native_3dm_document_at},
};

const USAGE: &str = "kernel place-asset <manifest.json> --checkpoint-in TARGET.json --expect-revision N --checkpoint-out NEW.json\n\
  Manifest: {\"schema\":\"tomo.cli.native-asset-placement/1\",\"source\":\"asset.3dm\",\"name\":\"Asset\",\"base_m\":[0,0,0],\"placements\":[{\"name\":\"A\",\"position_m\":[2,3,0],\"rotation_z_deg\":0,\"scale\":1}]}";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    source: PathBuf,
    name: String,
    #[serde(default)]
    base_m: [f64; 3],
    /// Root occurrence layer from the source native document. With no explicit
    /// choice, use the first source model row's existing layer.
    layer_id: Option<DocumentIdV2>,
    placements: Vec<Placement>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    name: String,
    position_m: [f64; 3],
    #[serde(default)]
    rotation_z_deg: f64,
    #[serde(default = "one")]
    scale: f64,
}

fn one() -> f64 {
    1.
}
fn fresh_id() -> DocumentIdV2 {
    DocumentIdV2(uuid::Uuid::new_v4().to_string())
}

fn load_source(path: &Path) -> CliResult<(KernelSessionV2, String)> {
    match extension(path).as_str() {
        "3dm" => {
            let bytes = read_limited_bytes(path, MAX_NATIVE_3DM_DOCUMENT_BYTES)?;
            let mut session =
                KernelSessionV2::new("cli-asset-source").map_err(|e| e.to_string())?;
            import_native_3dm_document_at(&bytes, &mut session, 0).map_err(|e| e.to_string())?;
            Ok((session, digest(&bytes)))
        }
        "json" => {
            let bytes = read_limited_bytes(path, MAX_NATIVE_CHECKPOINT_BYTES)?;
            let session = KernelSessionV2::import_checkpoint_json(
                "cli-asset-source",
                std::str::from_utf8(&bytes).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok((session, digest(&bytes)))
        }
        _ => Err("asset source must be a native .3dm or checkpoint .json".into()),
    }
}

fn matrices(
    p: &Placement,
    base: [f64; 3],
    factor: f64,
) -> CliResult<([[f64; 4]; 4], [[f64; 4]; 4])> {
    if p.name.trim().is_empty()
        || !p.scale.is_finite()
        || p.scale <= 0.
        || !p.rotation_z_deg.is_finite()
        || !p.position_m.iter().chain(&base).all(|v| v.is_finite())
    {
        return Err(
            "asset placement requires a name, finite position/rotation and positive scale".into(),
        );
    }
    let angle = p.rotation_z_deg.rem_euclid(360.);
    // Preserve exact cardinal transforms when explicitly authored, rather
    // than introduce trigonometric epsilon into repeated architectural rows.
    let (s, c) = match angle {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        _ => angle.to_radians().sin_cos(),
    };
    let k = p.scale;
    let mut si = [
        [c * k, -s * k, 0., 0.],
        [s * k, c * k, 0., 0.],
        [0., 0., k, 0.],
        [0., 0., 0., 1.],
    ];
    let mut native = si;
    for i in 0..3 {
        let translation = p.position_m[i] - (0..3).map(|j| si[i][j] * base[j]).sum::<f64>();
        native[i][3] = translation / factor;
        si[i][3] = native[i][3] * factor;
    }
    // Kernel's existing affine validator owns actual transform admission.
    Ok((native, si))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--checkpoint-in", "--expect-revision", "--checkpoint-out"],
        &[],
        USAGE,
    )?;
    let target_path = Path::new(a.required("--checkpoint-in")?);
    let out = Path::new(a.required("--checkpoint-out")?);
    let expected: u64 = a
        .required("--expect-revision")?
        .parse()
        .map_err(|_| "invalid expected revision")?;
    let manifest: Manifest =
        serde_json::from_slice(&read_limited_bytes(a.path, MAX_EXACT_READ_BYTES)?)
            .map_err(|e| e.to_string())?;
    if manifest.schema != "tomo.cli.native-asset-placement/1"
        || manifest.name.trim().is_empty()
        || manifest.placements.is_empty()
    {
        return Err(
            "expected tomo.cli.native-asset-placement/1, named asset and nonempty placements"
                .into(),
        );
    }
    let source_path = a
        .path
        .parent()
        .unwrap_or(Path::new("."))
        .join(&manifest.source);
    let (source, source_sha) = load_source(&source_path)?;
    let source_unit = source.document_graph().map(|g| g.unit_system);
    let target_bytes = read_limited_bytes(target_path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let target_sha = digest(&target_bytes);
    let target_archive=std::str::from_utf8(&target_bytes).map_err(|e| e.to_string())?;
    let carrier=match CheckpointCarrier::detect(target_archive) {
        CheckpointCarrier::Derived=>CheckpointCarrier::Derived,
        _=>CheckpointCarrier::Compact,
    };
    let mut target=KernelSessionV2::import_checkpoint_json("cli-asset-target",target_archive)
        .map_err(|e| e.to_string())?;
    drop(target_bytes);
    if target.revision() != expected {
        return Err("asset target revision mismatch".into());
    }
    let unit = target.document_graph().map_or(4, |g| g.unit_system);
    // Existing exchange scope preserves exact SI geometry and resource/owner
    // closure while reframing only native display units and instance metadata.
    let mut staged = export_scope(&source, None, Some(unit)).map_err(|e| e.to_string())?;
    drop(source);
    let graph = staged
        .document_graph()
        .ok_or("asset source lacks native document graph")?;
    let factor = graph.metres_per_unit;
    let roots = graph
        .objects
        .iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
        .map(|o| (&o.id, &o.layer))
        .chain(
            graph
                .instances
                .iter()
                .filter(|i| i.owner == DocumentOwnerV2::Model)
                .map(|i| (&i.id, &i.layer)),
        )
        .collect::<Vec<_>>();
    let first = roots.first().ok_or("asset source has no model geometry")?;
    let layer = manifest.layer_id.clone().unwrap_or_else(|| first.1.clone());
    let members = roots
        .iter()
        .map(|(id, _)| (*id).clone())
        .collect::<Vec<_>>();
    let definition = DocumentDefinitionV2 {
        id: fresh_id(),
        name: manifest.name,
        description: format!("Native asset source SHA-256: {source_sha}"),
        url: String::new(),
        url_tag: String::new(),
        units: unit,
        metres_per_unit: factor,
        custom_unit_name: String::new(),
        members: members.clone(),
    };
    let instances = manifest
        .placements
        .iter()
        .map(|p| -> CliResult<_> {
            let (native_transform, metre_transform) = matrices(p, manifest.base_m, factor)?;
            Ok(DocumentInstanceV2 {
                id: fresh_id(),
                name: p.name.clone(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: definition.id.clone(),
                layer: layer.clone(),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform,
                metre_transform,
            })
        })
        .collect::<CliResult<Vec<_>>>()?;
    // Use the existing atomic assembly command: native members become one
    // definition (including nested native instances) without geometry copying.
    staged
        .execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Block(BlockEditV2::AssembleBlocks {
                blocks: vec![BlockAssemblyEntryV2 {
                    definition: definition.clone(),
                    model_objects: members,
                    instances: instances.clone(),
                }],
                groups: vec![],
            }),
        })
        .map_err(|e| e.to_string())?;
    let depth = target.history_depths();
    let preview = target
        .preview_append_document_at("cli-asset-place".into(), expected, &staged)
        .map_err(|e| e.to_string())?;
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        return Err("asset append missing native lease".into());
    };
    let candidate = target
        .preview_document_graph(&lease)
        .map_err(|e| e.to_string())?
        .ok_or("asset append missing candidate graph")?
        .clone();
    let mut output_sha = String::new();
    let persist=|archive:&str, reply:&KernelReplyV2| -> CliResult<()> {
        if archive.len()>MAX_NATIVE_CHECKPOINT_BYTES {
            return Err("native asset output exceeds the checkpoint byte budget; no project was written".into());
        }
        let cold = KernelSessionV2::import_checkpoint_json("cli-asset-cold", archive)
            .map_err(|e| e.to_string())?;
        if cold.revision() != reply.revision
            || cold.history_depths() != (depth.0 + 1, 0)
            || cold.document_graph() != Some(&candidate)
            || carrier.export(&cold)? != archive
        {
            return Err("native asset cold checkpoint verification failed".into());
        }
        output_sha = digest(archive.as_bytes());
        publish_new(out, archive.as_bytes())?;
        Ok(())
    };
    let reply=match carrier {
        CheckpointCarrier::Derived=>target.commit_preview_with_derived_checkpoint_at(expected,&lease,persist),
        _=>target.commit_preview_with_carrier_checkpoint_at(expected,&lease,true,persist),
    }.map_err(|e| e.to_string())??;
    Ok(
        json!({"ok":true,"schema":"tomo.cli.native-asset-placement-receipt/1","revision":reply.revision,
        "base_revision":expected,"source_sha256":source_sha,"target_sha256":target_sha,"checkpoint_sha256":output_sha,
        "source_unit_system":source_unit,"target_unit_system":unit,"definition":definition,"instances":instances,
        "checkpoint_out":out,"approximation":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tomo_geom::Plane;
    use tomo_nurbs::{
        brep::v2::{
            BodyId, RigidPlacement, command::KernelEntityV2, primitives::create_box,
            spatial_bounds::entity_bounds,
        },
        io_3dm_v2::{Native3dmWriteVersion, write_native_3dm_document},
    };

    fn fixture(unit: u32, factor: f64, name: &str, dims: [f64; 3]) -> KernelSessionV2 {
        let layer = fresh_id();
        let object = fresh_id();
        let body = KernelEntityV2::Body {
            body: create_box(
                BodyId(object.0.clone()),
                RigidPlacement::try_from(Plane::xy()).unwrap(),
                dims[0],
                dims[1],
                dims[2],
            )
            .unwrap(),
        };
        let material = fresh_id();
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: unit,
            metres_per_unit: factor,
            source_omissions: vec![],
            groups: vec![],
            definitions: vec![],
            instances: vec![],
            layers: vec![DocumentLayerV2 {
                id: layer.clone(),
                name: name.into(),
                parent: None,
                material: Some(material.clone()),
                color: [64, 128, 32, 0],
                plot_color: [0; 4],
                plot_weight_mm: 0.25,
                visible: true,
                locked: false,
                expanded: true,
            }],
            materials: vec![DocumentMaterialV2 {
                id: material.clone(),
                name: format!("{name} finish"),
                face_bindings: vec![],
                plugin_id: None,
                ambient: [0; 4],
                diffuse: [50, 120, 60, 0],
                emission: [0; 4],
                specular: [0; 4],
                reflection: [0; 4],
                transparent: [0; 4],
                ior: 1.5,
                reflectivity: 0.,
                shine: 0.,
                transparency: 0.,
                shareable: true,
                disable_lighting: false,
                fresnel: false,
                reflection_glossiness: 0.,
                refraction_glossiness: 0.,
                fresnel_ior: 1.5,
                render_material_id: None,
                use_texture_alpha: false,
            }],
            objects: vec![DocumentObjectV2 {
                id: object,
                name: name.into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer,
                material: Some(material),
                material_source: DocumentMaterialSourceV2::Object,
                geometry: DocumentGeometryV2::SessionEntity { id: body.id() },
            }],
        };
        let mut s = KernelSessionV2::new("asset-fixture").unwrap();
        s.import_document_atomic_at(0, graph, vec![body]).unwrap();
        s
    }

    #[test]
    fn exact_asset_3dm_mm_into_metre_target_repeated_native_occurrences_and_cold_undo() {
        let retained = std::env::var_os("TOMO_ASSET_PLACEMENT_PROOF_OUT").map(PathBuf::from);
        let dir = retained.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("tomo-asset-place-{}", uuid::Uuid::new_v4()))
        });
        fs::create_dir(&dir).unwrap();
        let asset = dir.join("lamp.3dm");
        let target_path = dir.join("site.json");
        let manifest = dir.join("placement.json");
        let out = dir.join("new.json");
        let original = fixture(2, 0.001, "Lamp", [1., 0.5, 3.]);
        let source_bytes = write_native_3dm_document(&original, Native3dmWriteVersion::V8).unwrap();
        fs::write(&asset, &source_bytes).unwrap();
        let (source, _) = load_source(&asset).unwrap();
        assert_eq!(source.document_graph().unwrap().unit_system, 2);
        let parent = fixture(4, 1., "Site", [10., 10., 0.2]);
        let parent_cp = parent.export_checkpoint_json().unwrap();
        fs::write(&target_path, &parent_cp).unwrap();
        fs::write(&manifest,serde_json::to_vec(&json!({"schema":"tomo.cli.native-asset-placement/1","source":"lamp.3dm","name":"Site lamp",
            "base_m":[0.,0.,0.],"placements":[{"name":"A","position_m":[2.,2.,0.2]}, {"name":"B","position_m":[8.,2.,0.2],"rotation_z_deg":90.}, {"name":"C","position_m":[2.,8.,0.2],"rotation_z_deg":37.,"scale":0.5}]})).unwrap()).unwrap();
        let run_args = vec![
            manifest.display().to_string(),
            "--checkpoint-in".into(),
            target_path.display().to_string(),
            "--expect-revision".into(),
            "1".into(),
            "--checkpoint-out".into(),
            out.display().to_string(),
        ];
        let reply = run(&run_args).unwrap();
        assert_eq!(reply["revision"], 2);
        assert_eq!(fs::read(&asset).unwrap(), source_bytes);
        assert_eq!(fs::read_to_string(&target_path).unwrap(), parent_cp);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "asset-output",
            &fs::read_to_string(&out).unwrap(),
        )
        .unwrap();
        let after = cold.document_graph().unwrap().clone();
        let sg = source.document_graph().unwrap();
        assert_eq!(after.unit_system, 4);
        assert_eq!(after.definitions.len(), 1);
        assert!(
            after.definitions[0]
                .description
                .contains(&digest(&source_bytes))
        );
        assert_eq!(after.instances.len(), 3);
        assert_eq!(cold.entities().count(), 1);
        assert_eq!(
            after.layers.iter().find(|l| l.id == sg.layers[0].id),
            Some(&sg.layers[0])
        );
        assert_eq!(
            after.materials.iter().find(|m| m.id == sg.materials[0].id),
            Some(&sg.materials[0])
        );
        let member = after
            .objects
            .iter()
            .find(|o| o.id == sg.objects[0].id)
            .unwrap();
        let DocumentGeometryV2::DefinitionEntity { entity } = &member.geometry else {
            panic!("asset geometry was not embedded");
        };
        assert_eq!(source.entity(&entity.id()), Some(entity.as_ref()));
        let bounds = entity_bounds(entity).unwrap();
        for (axis, length) in [1., 0.5, 3.].iter().enumerate() {
            assert!((bounds.max[axis] - bounds.min[axis] - length).abs() < 1e-8);
        }
        let (s, c) = 37_f64.to_radians().sin_cos();
        let expected = [
            [[2., 2., 0.2], [3., 2.5, 3.2]],
            [[7.5, 2., 0.2], [8., 3., 3.2]],
            [
                [2. - 0.25 * s, 8., 0.2],
                [2. + 0.5 * c, 8. + 0.5 * s + 0.25 * c, 1.7],
            ],
        ];
        for (instance, want) in after.instances.iter().zip(expected) {
            assert_eq!(instance.definition, after.definitions[0].id);
            let leaves = cold
                .resolve_document_occurrence_factors(&instance.id, 8)
                .unwrap();
            assert_eq!(leaves.len(), 1);
            assert_eq!(leaves[0].object_id, member.id);
            // entity_bounds already includes the source body's native frame.
            // Keep the actual occurrence matrix as a factor; do not require a
            // rounded flattened affine product for a legitimate placement.
            assert_eq!(
                leaves[0].instance_metre_transforms,
                vec![instance.metre_transform]
            );
            let m = leaves[0].instance_metre_transforms[0];
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for i in 0..8 {
                let p = std::array::from_fn::<_, 3, _>(|j| {
                    if i & (1 << j) == 0 {
                        bounds.min[j]
                    } else {
                        bounds.max[j]
                    }
                });
                for j in 0..3 {
                    let v = (0..3).map(|k| m[j][k] * p[k]).sum::<f64>() + m[j][3];
                    lo[j] = lo[j].min(v);
                    hi[j] = hi[j].max(v);
                }
            }
            for j in 0..3 {
                assert!((lo[j] - want[0][j]).abs() < 1e-8 && (hi[j] - want[1][j]).abs() < 1e-8);
            }
        }
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), parent.document_graph());
        assert!(cold.entities().eq(parent.entities()));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&after));
        if retained.is_none() {
            for path in [asset, target_path, manifest, out] {
                fs::remove_file(path).unwrap();
            }
            fs::remove_dir(dir).unwrap();
        }
    }
}

#[cfg(test)]
mod derived_carrier_tests {
    use super::*;
    use std::fs;
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        BodyId, RigidPlacement,
        command::{EntityIdV2, KernelEntityV2},
        primitives::create_box,
        session::session_batch_types::{BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2},
    };

    fn id(station:usize,i:usize)->String {
        format!("00000000-00{station:02}-4000-8000-{i:012x}")
    }

    fn input_target(count:usize)->(String,u64) {
        let mut document=KernelSessionV2::new("asset-carrier-target").unwrap();
        document.import_bodies_atomic_at(0,(0..count).map(|i| {
            let pose=Plane { origin:Vec3::new((i%64) as f64*3.,(i/64) as f64*4.,0.), ..Plane::xy() };
            create_box(BodyId(id(0,i)),RigidPlacement::try_from(pose).unwrap(),2.,1.,3.).unwrap()
        }).collect()).unwrap();
        if count>1{
            let targets=(0..count).map(|i| BatchTargetV2::Entity{id:EntityIdV2(id(0,i))}).collect();
            let outputs=(1..=2).flat_map(|s|(0..count).map(move |i|BatchDestinationV2::Entity {
                entity_id:EntityIdV2(id(s,i)),object_id:None,
            })).collect();
            let command=KernelCommandV2::ArrayBatch{targets,outputs,
                pattern:BatchArrayPatternV2::Translations {world_displacements:vec![
                    Vec3::new(200.,2.,0.),Vec3::new(400.,4.,0.),
                ]}};
            document.execute_copy_batch_summary_at(1,command).unwrap();
            assert_eq!(document.entities().count(),count*3);
        }
        let derived=document.export_checkpoint_json_derived_reservations().unwrap();
        assert!(derived.starts_with(r#"{"schema":"tomo.session-history/8""#));
        assert!(derived.len()<MAX_NATIVE_CHECKPOINT_BYTES,"derived actual bytes {}",derived.len());
        (derived,document.revision())
    }

    fn exercise(count:usize){
        struct Temp(PathBuf);
        impl Drop for Temp { fn drop(&mut self){let _=fs::remove_dir_all(&self.0);} }
        let directory=Temp(std::env::temp_dir().join(format!("tomo-asset-derived-{}",uuid::Uuid::new_v4())));
        fs::create_dir(&directory.0).unwrap();
        let source=directory.0.join("asset.json");
        let target=directory.0.join("large.json");
        let out=directory.0.join("placed.json");
        let manifest=directory.0.join("placement.json");
        let origin=RigidPlacement::try_from(Plane::xy()).unwrap();
        let mut asset=KernelSessionV2::new("single-real-native-asset").unwrap();
        let layer=DocumentIdV2(id(8,1));
        let oid=DocumentIdV2(id(8,2));
        let body=KernelEntityV2::Body{body:create_box(BodyId(id(8,2)),origin,1.,1.,1.).unwrap()};
        let doc=DocumentGraphV2{
            schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
            layers:vec![DocumentLayerV2{id:layer.clone(),name:"Asset layer".into(),
                parent:None,material:None,color:[1,2,3,0],plot_color:[0;4],plot_weight_mm:0.25,
                visible:true,locked:false,expanded:true}],
            materials:vec![],groups:vec![],definitions:vec![],instances:vec![],
            objects:vec![DocumentObjectV2{id:oid,name:"Lamp".into(),owner:DocumentOwnerV2::Model,
                mode:DocumentObjectModeV2::Normal,layer,material:None,
                material_source:DocumentMaterialSourceV2::Layer,
                geometry:DocumentGeometryV2::SessionEntity{id:body.id()}}],
        };
        asset.import_document_atomic_at(0,doc,vec![body]).unwrap();
        fs::write(&source,asset.export_checkpoint_json().unwrap()).unwrap();
        let (original,rev)=input_target(count);
        let before=digest(original.as_bytes());let before_len=original.len();
        fs::write(&target,original).unwrap();
        fs::write(&manifest,serde_json::to_vec(&json!({"schema":"tomo.cli.native-asset-placement/1",
            "source":"asset.json","name":"Test lamp","placements":[{
                "name":"A","position_m":[0,0,4],"rotation_z_deg":30,"scale":1
            }]})).unwrap()).unwrap();
        let args=vec![manifest.display().to_string(),"--checkpoint-in".into(),
            target.display().to_string(),"--expect-revision".into(),rev.to_string(),
            "--checkpoint-out".into(),out.display().to_string()];
        let result=run(&args).unwrap();
        assert_eq!(result["revision"],rev+1);
        assert_eq!(digest(&fs::read(&target).unwrap()),before);
        let written=fs::read_to_string(&out).unwrap();
        let input_acceptable=read_limited_bytes(&out,MAX_NATIVE_CHECKPOINT_BYTES).is_ok();
        println!("NATIVE_ASSET_DERIVED count={count} original={before_len} output={} intake={input_acceptable} schema={}",
            written.len(),written.split('"').nth(3).unwrap_or("missing"));
        assert!(input_acceptable,"a published CLI asset output must pass the ordinary 192 MiB CLI intake");
        assert!(written.starts_with(r#"{"schema":"tomo.session-history/8""#),"a /8 asset target must preserve /8");
        let mut cold=KernelSessionV2::import_checkpoint_json("placed-cold",&written).unwrap();
        assert_eq!(cold.revision(),rev+1);
        assert_eq!(cold.document_graph().unwrap().instances.len(),1);
        assert_eq!(cold.entities().count(),if count>1{count*3}else{count});
        assert_eq!(cold.export_checkpoint_json_derived_reservations().unwrap(),written);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph().map(|g|g.instances.len()).unwrap_or(0),0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph().unwrap().instances.len(),1);
        if count==1 {
            let frozen=fs::read(&out).unwrap();
            assert!(run(&args).is_err(),"must not overwrite an existing destination");
            assert_eq!(fs::read(&out).unwrap(),frozen);
            assert_eq!(digest(&fs::read(&target).unwrap()),before);
        }
    }

    #[test]
    fn small_existing_derived_target_remains_derived_after_real_asset_placement() { exercise(1); }
    #[test]
    #[ignore="production-sized 12,288-body native CLI soak (run explicitly)"]
    fn production_existing_derived_target_places_asset_without_publishing_unreadable_archive() {
        exercise(4096);
    }
}
