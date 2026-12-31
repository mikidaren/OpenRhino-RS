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
        command::{KernelCommandV2, KernelOutputV2},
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
    let mut target = KernelSessionV2::import_checkpoint_json(
        "cli-asset-target",
        std::str::from_utf8(&target_bytes).map_err(|e| e.to_string())?,
    )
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
    let reply = target
        .commit_preview_with_carrier_checkpoint_at(
            expected,
            &lease,
            true,
            |archive, reply| -> CliResult<()> {
                let cold = KernelSessionV2::import_checkpoint_json("cli-asset-cold", archive)
                    .map_err(|e| e.to_string())?;
                if cold.revision() != reply.revision
                    || cold.history_depths() != (depth.0 + 1, 0)
                    || cold.document_graph() != Some(&candidate)
                    || CheckpointCarrier::Compact.export(&cold)? != archive
                {
                    return Err("native asset cold checkpoint verification failed".into());
                }
                output_sha = digest(archive.as_bytes());
                publish_new(out, archive.as_bytes())?;
                Ok(())
            },
        )
        .map_err(|e| e.to_string())??;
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
