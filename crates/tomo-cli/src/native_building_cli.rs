//! Generate native, editable architectural components and their explicit IFC4
//! bindings in a single no-clobber publication.
use crate::{
    arch_paths::publish_new_directory, exact_io::read_limited_utf8, named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tomo_cad::{
    ifc4::{
        ifc_guid, read_ifc_local_file, write_ifc4_mixed, Ifc4Assembly, Ifc4ElementClass,
        Ifc4Material, Ifc4Model, Ifc4Occurrence, Ifc4OccurrenceProfile, Ifc4ProfileBinding,
        Ifc4Project, Ifc4Spatial, MAX_IFC4_PRODUCTS, MAX_IFC4_SPF_BYTES,
    },
    native_building_linear::{build_linear_building, LinearBuildingRecipe},
    native_building_solid::{build_foundation, build_roof_panel, FoundationSpec, RoofPanelSpec},
    native_building_stair::{build_stair, StairRecipe},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
    BodyId, BrepBodyV2, Curve3D, Surface3D,
};

const MAX_PLAN_BYTES: usize = 16 * 1024 * 1024;
const PLAN_SCHEMA: &str = "tomo.architectural-components/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    project: Ifc4Project,
    spatial: Vec<Ifc4Spatial>,
    #[serde(default)]
    materials: Vec<Ifc4Material>,
    components: Vec<Component>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Component {
    Foundation {
        occurrence: Ifc4Occurrence,
        spec: FoundationSpec,
    },
    Roof {
        occurrence: Ifc4Occurrence,
        spec: RoofPanelSpec,
    },
    Stair {
        assembly: Ifc4Assembly,
        occurrences: Vec<Ifc4Occurrence>,
        spec: StairRecipe,
    },
    Rail {
        occurrence: Ifc4Occurrence,
        spec: LinearBuildingRecipe,
    },
    Curtain {
        occurrence: Ifc4Occurrence,
        spec: LinearBuildingRecipe,
    },
}

#[derive(Default)]
struct Built {
    bodies: Vec<BrepBodyV2>,
    occurrences: Vec<Ifc4Occurrence>,
    profiles: Vec<Ifc4ProfileBinding>,
    assemblies: Vec<Ifc4Assembly>,
    summaries: Vec<Value>,
}

fn volume(body: &BrepBodyV2) -> CliResult<f64> {
    let v = measure(body).map_err(|e| e.to_string())?.volume;
    if v.is_finite() && v > 0. {
        Ok(v)
    } else {
        Err(format!(
            "{}: expected a positive finite native solid volume",
            body.id.0
        ))
    }
}

impl Built {
    fn add(
        &mut self,
        body: BrepBodyV2,
        occurrence: Ifc4Occurrence,
        class: Ifc4ElementClass,
    ) -> CliResult<Value> {
        if body.id != occurrence.body_id || occurrence.class != class {
            return Err(format!(
                "{}: authored IFC body ID or class does not match this component",
                occurrence.body_id.0
            ));
        }
        let profile = if body.faces.iter().any(|f| {
            matches!(
                &f.surface,
                Surface3D::ExtrudedSurface {
                    profile: Curve3D::Arc { .. },
                    ..
                } | Surface3D::Cylinder { .. }
            )
        }) {
            Ifc4OccurrenceProfile::AnalyticSweep
        } else {
            Ifc4OccurrenceProfile::PlanarFacets
        };
        let result = json!({"body_id": body.id, "uuid": occurrence.uuid,
            "class": occurrence.class, "predefined_type": occurrence.predefined_type,
            "profile": profile, "volume_m3": volume(&body)?});
        self.profiles.push(Ifc4ProfileBinding {
            body_id: body.id.clone(),
            profile,
        });
        self.bodies.push(body);
        self.occurrences.push(occurrence);
        Ok(result)
    }

    fn component(&mut self, item: Component) -> CliResult<()> {
        let (kind, part) = match item {
            Component::Foundation { occurrence, spec } => {
                let body = build_foundation(occurrence.body_id.clone(), &spec)
                    .map_err(|e| e.to_string())?;
                (
                    "foundation",
                    self.add(body, occurrence, Ifc4ElementClass::Footing)?,
                )
            }
            Component::Roof { occurrence, spec } => {
                let body = build_roof_panel(occurrence.body_id.clone(), &spec)
                    .map_err(|e| e.to_string())?;
                ("roof", self.add(body, occurrence, Ifc4ElementClass::Roof)?)
            }
            Component::Rail { occurrence, spec } => {
                let body = build_linear_building(&spec)?;
                (
                    "rail",
                    self.add(body, occurrence, Ifc4ElementClass::Railing)?,
                )
            }
            Component::Curtain { occurrence, spec } => {
                let body = build_linear_building(&spec)?;
                (
                    "curtain",
                    self.add(body, occurrence, Ifc4ElementClass::CurtainWall)?,
                )
            }
            Component::Stair {
                assembly,
                occurrences,
                spec,
            } => {
                if assembly.class != Ifc4ElementClass::Stair {
                    return Err("stair assembly metadata must declare IfcStair".into());
                }
                let authored = build_stair(&spec).map_err(|e| e.to_string())?;
                let member_uuids = occurrences
                    .iter()
                    .map(|o| o.uuid.as_str())
                    .collect::<BTreeSet<_>>();
                if authored.bodies.len() != occurrences.len()
                    || member_uuids.len() != occurrences.len()
                    || member_uuids
                        != assembly
                            .member_uuids
                            .iter()
                            .map(String::as_str)
                            .collect::<BTreeSet<_>>()
                    || assembly.member_uuids.len() != occurrences.len()
                {
                    return Err("the stair assembly must bind every independently authored flight and landing exactly once".into());
                }
                let mut by_id = occurrences
                    .into_iter()
                    .map(|o| (o.body_id.clone(), o))
                    .collect::<BTreeMap<_, _>>();
                let mut members = Vec::new();
                for (body, part) in authored.bodies.into_iter().zip(authored.components) {
                    let occurrence = by_id.remove(&part.body_id).ok_or_else(|| {
                        format!(
                            "missing explicit IFC occurrence for native stair member {}",
                            part.body_id.0
                        )
                    })?;
                    if occurrence.predefined_type.as_deref() != Some(part.predefined_type.as_str())
                        || occurrence.storey_id != assembly.storey_id
                    {
                        return Err(format!(
                            "{}: stair member must be typed {} and share the stair's storey",
                            part.body_id.0, part.predefined_type
                        ));
                    }
                    members.push(self.add(body, occurrence, part.class)?);
                }
                let part = json!({"uuid": assembly.uuid, "members": members, "contacts": authored.contacts});
                self.assemblies.push(assembly);
                ("stair", part)
            }
        };
        self.summaries.push(json!({"kind":kind,"native":part}));
        if self.bodies.len() > MAX_IFC4_PRODUCTS {
            return Err("architectural components exceed the local IFC4 product bound".into());
        }
        Ok(())
    }
}

fn verify_checkpoint(text: &str, source: &KernelSessionV2, ids: &[BodyId]) -> CliResult<()> {
    let mut cold = KernelSessionV2::import_checkpoint_json("architectural-components-cold", text)
        .map_err(|e| format!("native cold reopen: {e}"))?;
    if cold.export_checkpoint_json().map_err(|e| e.to_string())? != text {
        return Err("native cold checkpoint is not byte-stable".into());
    }
    cold.execute(KernelCommandV2::Undo {})
        .map_err(|e| e.to_string())?;
    if cold.entities().next().is_some() {
        return Err("one native Undo must remove the whole architectural batch".into());
    }
    cold.execute(KernelCommandV2::Redo {})
        .map_err(|e| e.to_string())?;
    for id in ids {
        let id = EntityIdV2(id.0.clone());
        let actual = cold.body(&id).map_err(|e| e.to_string())?;
        if actual != source.body(&id).map_err(|e| e.to_string())? {
            return Err(format!(
                "native redo did not restore original body {}",
                id.0
            ));
        }
    }
    Ok(())
}

fn predefined(kind: &Option<String>) -> Option<&str> {
    kind.as_deref().filter(|&value| value != "NOTDEFINED")
}

fn verify_ifc(text: &str, model: &Ifc4Model, native: &KernelSessionV2) -> CliResult<()> {
    let (_, cold, _) = read_ifc_local_file(text).map_err(|e| format!("IFC4 cold reopen: {e}"))?;
    if cold.bodies.len() != model.occurrences.len()
        || cold.model.occurrences.len() != model.occurrences.len()
        || cold.model.assemblies.len() != model.assemblies.len()
        || !cold.openings.is_empty()
    {
        return Err("IFC4 cold reopen changed native occurrence or assembly coverage".into());
    }
    let bodies = cold
        .bodies
        .iter()
        .map(|b| (&b.id, b))
        .collect::<BTreeMap<_, _>>();
    let occurrences = cold
        .model
        .occurrences
        .iter()
        .map(|o| (&o.body_id, o))
        .collect::<BTreeMap<_, _>>();
    for src in &model.occurrences {
        let id = BodyId(format!(
            "ifc4:{}",
            ifc_guid(&src.uuid).map_err(|e| e.to_string())?
        ));
        let o = occurrences
            .get(&id)
            .ok_or_else(|| format!("IFC4 reopen omitted product {}", src.uuid))?;
        let b = bodies
            .get(&id)
            .ok_or_else(|| format!("IFC4 reopen omitted geometry {}", src.uuid))?;
        let before = volume(
            native
                .body(&EntityIdV2(src.body_id.0.clone()))
                .map_err(|e| e.to_string())?,
        )?;
        if (before - volume(b)?).abs() > 1e-8 * before.max(1.)
            || src.class != o.class
            || predefined(&src.predefined_type) != predefined(&o.predefined_type)
            || src.object_type != o.object_type
            || src.name != o.name
        {
            return Err(format!(
                "IFC4 cold equivalence failed for {} ({})",
                src.name, src.uuid
            ));
        }
    }
    for src in &model.assemblies {
        let Some(reopened) = cold.model.assemblies.iter().find(|a| a.uuid == src.uuid) else {
            return Err(format!("IFC4 cold reopen omitted assembly {}", src.uuid));
        };
        if src.class != reopened.class
            || predefined(&src.predefined_type) != predefined(&reopened.predefined_type)
            || src.object_type != reopened.object_type
            || src.name != reopened.name
            || src.member_uuids.iter().collect::<BTreeSet<_>>()
                != reopened.member_uuids.iter().collect::<BTreeSet<_>>()
        {
            return Err(format!("IFC4 cold reopen changed assembly {}", src.uuid));
        }
    }
    Ok(())
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let [input, flag, output] = args else {
        return Err(
            "usage: tomo3d kernel architectural-components PLAN.json --out NEW_DIRECTORY".into(),
        );
    };
    if flag != "--out" {
        return Err(
            "usage: tomo3d kernel architectural-components PLAN.json --out NEW_DIRECTORY".into(),
        );
    }
    let text = read_limited_utf8(Path::new(input), MAX_PLAN_BYTES)?;
    let Unique(value) = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let plan: Plan = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if plan.schema != PLAN_SCHEMA || plan.components.is_empty() {
        return Err(format!(
            "provide nonempty authored components using {PLAN_SCHEMA}"
        ));
    }
    let mut built = Built::default();
    for item in plan.components {
        built.component(item)?;
    }
    // The authored plan may include a project material palette. IFC's
    // physical material records describe actual assignments only, so don't
    // emit unused palette rows for this generated component subset.
    let used_materials = built
        .occurrences
        .iter()
        .filter_map(|o| o.material.as_ref().map(|m| m.material_id.as_str()))
        .collect::<BTreeSet<_>>();
    let materials = plan
        .materials
        .into_iter()
        .filter(|m| used_materials.contains(m.id.as_str()))
        .collect();
    let model = Ifc4Model {
        project: plan.project,
        spatial: plan.spatial,
        materials,
        occurrences: built.occurrences,
        assemblies: built.assemblies,
    };
    let mut native = KernelSessionV2::new("architectural-components").map_err(|e| e.to_string())?;
    native
        .import_bodies_atomic_at(0, built.bodies)
        .map_err(|e| e.to_string())?;
    let revision = native.revision();
    let checkpoint = native.export_checkpoint_json().map_err(|e| e.to_string())?;
    let ids: Vec<_> = model
        .occurrences
        .iter()
        .map(|o| o.body_id.clone())
        .collect();
    verify_checkpoint(&checkpoint, &native, &ids)?;
    let bodies = native
        .entities()
        .map(|(id, _)| native.body(id).map_err(|e| e.to_string()))
        .collect::<CliResult<Vec<_>>>()?;
    let export =
        write_ifc4_mixed(&model, &bodies, &built.profiles, &[]).map_err(|e| e.to_string())?;
    if export.text.len() > MAX_IFC4_SPF_BYTES || export.occurrences.len() != bodies.len() {
        return Err(
            "IFC output does not cover the native architectural batch inside the exchange bound"
                .into(),
        );
    }
    verify_ifc(&export.text, &model, &native)?;
    let mapping = json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":revision,
        "mapping":model,"profiles":built.profiles,"openings":[]});
    let index = json!({
        "schema":"tomo.architectural-components-result/1","ok":true,"complete":true,
        "native_checkpoint":"native.json","native_revision":revision,"native_body_count":bodies.len(),
        "components":built.summaries,"ifc_mapping_complete":true,"ifc_omissions":[],
        "ifc_checkpoint":"native.json","ifc_mapping":"mapping.json","ifc_file":"model.ifc",
        "ifc_product_count":export.occurrences.len(),"ifc_assembly_count":model.assemblies.len(),
    });
    let files = [
        ("native.json".into(), checkpoint.into_bytes()),
        (
            "mapping.json".into(),
            serde_json::to_vec_pretty(&mapping).map_err(|e| e.to_string())?,
        ),
        ("model.ifc".into(), export.text.into_bytes()),
        (
            "index.json".into(),
            serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?,
        ),
    ];
    publish_new_directory(Path::new(output), &files)
        .map_err(|e| format!("publish {output}: {e}"))?;
    Ok(index)
}
