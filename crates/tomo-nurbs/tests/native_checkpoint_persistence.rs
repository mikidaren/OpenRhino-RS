//! Generic native architectural history, not a synthetic graph or a contest scene.
//! Default CI exercises both history directions from an undone cursor. For
//! phase-isolated before/after scale measurements see bench/CHECKPOINT_HISTORY.md.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::Instant,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
    primitives::create_box,
    session::{
        session_batch_types::{BatchTargetV2, BatchTransformV2},
        KernelSessionV2,
    },
    session_document::*,
    transform::move_body,
    BodyId, BrepBodyV2, RigidPlacement,
};

const FLOORS: usize = 5;
const KINDS: [(&str, [f64; 3]); 4] = [
    ("Column", [0.375, 0.375, 3.5]),
    ("Beam", [5.75, 0.375, 0.625]),
    ("Window", [1.5, 0.25, 1.25]),
    ("Infill wall", [5.75, 0.25, 3.5]),
];
const PROTOTYPES: usize = FLOORS * KINDS.len();
const FORMAT: &str = "tomo-native-checkpoint-history-bench/1";
const CHECKPOINT: &str = "building.native.json";
const WITNESS: &str = "timeline.json";
const OLD_WASM_LIMIT: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Workload {
    bodies: usize,
    instances: usize,
    design_edits: usize,
}
impl Workload {
    fn scenario(name: &str) -> Self {
        let (bodies, instances, design_edits) = match name {
            "smoke" => (20, 50, 10),
            "5k" => (1_500, 5_000, 50),
            "10k" => (1_500, 10_000, 100),
            _ => panic!("unknown persistence workload: {name}"),
        };
        Self {
            bodies,
            instances,
            design_edits,
        }
    }
}

fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("181f125a-f35e-4f2d-8d91-{n:012x}"))
}
fn object_id(n: usize) -> DocumentIdV2 {
    id(100 + n)
}
fn loose_entity(n: usize) -> EntityIdV2 {
    EntityIdV2(format!("independent-body-{n}"))
}
fn prototype_entity(n: usize) -> BodyId {
    BodyId(format!("shared-component-{n}"))
}
fn prototype_object(n: usize) -> DocumentIdV2 {
    id(2_000 + n)
}
fn definition_id(n: usize) -> DocumentIdV2 {
    id(3_000 + n)
}
fn instance_id(n: usize) -> DocumentIdV2 {
    id(10_000 + n)
}
fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1_000.
}

fn layer(n: usize, name: &str, color: [u8; 4], material: Option<DocumentIdV2>) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: name.into(),
        parent: (n != 1).then(|| id(1)),
        material,
        color,
        plot_color: color,
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}

fn material(n: usize, name: &str, color: [u8; 4]) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: vec![],
        id: id(n),
        name: name.into(),
        plugin_id: None,
        ambient: color,
        diffuse: color,
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.,
        render_material_id: None,
        use_texture_alpha: false,
    }
}

fn box_at(body_id: BodyId, origin: Vec3, [w, d, h]: [f64; 3]) -> BrepBodyV2 {
    let mut plane = Plane::xy();
    plane.origin = origin;
    create_box(body_id, RigidPlacement::try_from(plane).unwrap(), w, d, h).unwrap()
}

fn model_row(object: DocumentIdV2, name: String, layer: DocumentIdV2, entity: EntityIdV2) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: object,
        name,
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer,
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: entity },
    }
}

fn seed(w: Workload) -> (DocumentGraphV2, Vec<KernelEntityV2>, BrepBodyV2) {
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![
            layer(1, "Building", [157, 152, 142, 0], None),
            layer(2, "Independent structural wing", [176, 171, 160, 0], Some(id(10))),
            layer(3, "Linked blocks", [105, 145, 164, 0], Some(id(11))),
        ],
        materials: vec![
            material(10, "Concrete", [176, 171, 160, 0]),
            material(11, "Aluminium", [105, 145, 164, 0]),
        ],
        groups: vec![],
        definitions: vec![],
        instances: vec![],
        objects: vec![],
    };
    let mut entities = Vec::with_capacity(w.bodies + PROTOTYPES);
    for n in 0..w.bodies {
        // Separate wings avoid artificial coincidence. Independent solids have
        // their own exact bodies and stable topology IDs, not copied meshes.
        let wings = ["Footing", "Column", "Beam", "Slab"];
        let size = [
            [2., 2., 0.5],
            [0.5, 0.5, 3.5],
            [5.75, 0.5, 0.625],
            [5.75, 5.75, 0.25],
        ][n % 4];
        let floor = n % FLOORS;
        let bay = n / FLOORS;
        let body = box_at(
            BodyId(loose_entity(n).0),
            Vec3::new(-250. + (bay % 20) as f64 * 6., (bay / 20) as f64 * 6., floor as f64 * 4.),
            size,
        );
        graph.objects.push(model_row(
            object_id(n), format!("Wing {} {n}", wings[n % 4]), id(2), EntityIdV2::from(&body.id),
        ));
        entities.push(KernelEntityV2::Body { body });
    }
    // Each floor has its own four exact component definitions, later
    // bound to the respective linked instances by the native command.
    let mut first = None;
    for n in 0..PROTOTYPES {
        let (name, size) = KINDS[n % KINDS.len()];
        let body = box_at(prototype_entity(n), Vec3::zero(), size);
        if n == 0 {
            first = Some(body.clone());
        }
        graph.objects.push(model_row(
            prototype_object(n), format!("Floor {} {name}", n / KINDS.len() + 1), id(3), EntityIdV2::from(&body.id),
        ));
        entities.push(KernelEntityV2::Body { body });
    }
    (graph, entities, first.unwrap())
}

fn assemble_floor(w: Workload, floor: usize) -> DocumentEditV2 {
    let per_floor = w.instances / FLOORS;
    let members = (0..per_floor)
        .map(|n| instance_id(floor * per_floor + n))
        .chain((floor..w.bodies).step_by(FLOORS).map(object_id))
        .collect();
    let blocks = KINDS.into_iter().enumerate().map(|(kind, (name, _))| {
        let prototype = floor * KINDS.len() + kind;
        let definition = DocumentDefinitionV2 {
            id: definition_id(prototype),
            name: format!("Floor {} {name} type", floor + 1),
            description: "Shared exact building component".into(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members: vec![prototype_object(prototype)],
        };
        let instances = (kind..per_floor).step_by(KINDS.len()).map(|n| {
            let (sin, cos) = if n % 17 == 0 {
                std::f64::consts::FRAC_PI_6.sin_cos()
            } else {
                (0., 1.)
            };
            let at = [
                [cos, -sin, 0., (n % 50) as f64 * 6.],
                [sin, cos, 0., (n / 50) as f64 * 6.],
                [0., 0., 1., floor as f64 * 4.],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: instance_id(floor * per_floor + n),
                name: format!("Level {} {name} {n}", floor + 1),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: definition.id.clone(),
                layer: id(3),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: at,
                metre_transform: at,
            }
        }).collect();
        BlockAssemblyEntryV2 { model_objects: definition.members.clone(), definition, instances }
    }).collect();
    DocumentEditV2::Block(BlockEditV2::AssembleBlocks {
        blocks,
        groups: vec![DocumentGroupV2 {
            id: id(21_000 + floor),
            name: format!("Floor {} coordination", floor + 1),
            members,
        }],
    })
}

fn document(edit: DocumentEditV2) -> KernelCommandV2 {
    KernelCommandV2::DocumentEdit { edit }
}

fn design_edit(s: &KernelSessionV2, w: Workload, i: usize, shared: &mut BrepBodyV2) -> KernelCommandV2 {
    let root = i * 3 % w.bodies;
    match i % 10 {
        0 | 4 | 8 => KernelCommandV2::TransformBatch {
            targets: vec![
                BatchTargetV2::Entity { id: loose_entity(root) },
                BatchTargetV2::Instance { id: instance_id((i * 137) % w.instances) },
            ],
            transform: BatchTransformV2::Move { world_displacement: Vec3::new(0.125, 0.25, 0.) },
        },
        1 | 5 => document(DocumentEditV2::Layer(vec![LayerEditV2::Rename {
            id: id(2), name: format!("Independent structural wing / revision {}", i + 1),
        }])),
        2 | 6 => document(DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetMaterial {
            target: object_id(root),
            binding: DocumentMaterialBindingV2::Object { material: id(11) },
        }])),
        3 | 7 => {
            let definition = definition_id(0);
            let expected_instances = s.document_graph().unwrap().instances.iter()
                .filter(|instance| instance.definition == definition)
                .map(|instance| instance.id.clone()).collect();
            *shared = move_body(shared, Vec3::new(0., 0., 0.125), 1e-9).unwrap().body;
            document(DocumentEditV2::Block(BlockEditV2::EditDefinitionGeometries {
                definition, expected_instances,
                members: vec![BlockGeometryReplacementV2 {
                    object: prototype_object(0),
                    expected_entity: EntityIdV2::from(&shared.id),
                    replacement: KernelEntityV2::Body { body: shared.clone() },
                }],
            }))
        }
        9 => document(DocumentEditV2::Group(GroupEditV2::Group {
            id: id(22_000 + i),
            name: format!("Review selection {}", i + 1),
            members: vec![object_id(root), instance_id(i * 13 % w.instances)],
        })),
        _ => unreachable!(),
    }
}

fn execute(s: &mut KernelSessionV2, command: KernelCommandV2, step: &str) -> f64 {
    let prior = s.revision();
    let start = Instant::now();
    let reply = s.execute_at(prior, command).unwrap_or_else(|e| panic!("{step}: {e:?}"));
    let ms = elapsed_ms(start);
    assert_eq!(reply.base_revision, prior, "{step}");
    assert_eq!(reply.revision, prior + 1, "{step}");
    assert_eq!(s.revision(), prior + 1, "{step}");
    assert!(matches!(reply.output, KernelOutputV2::Edited { .. }), "{step}");
    ms
}

#[derive(Default)]
struct DigestWriter(Sha256);
impl Write for DigestWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
impl DigestWriter {
    fn add(&mut self, value: &impl Serialize) {
        serde_json::to_writer(&mut *self, value).unwrap();
        self.0.update([0u8]);
    }
}

// Both halves retain the same entire native timeline, making each entity
// address immutable for that half of this run. The cache is not shared between
// independently opened sessions nor used across discarded history branches.
#[derive(Default)]
struct StateDigests(BTreeMap<usize, [u8; 32]>);
impl StateDigests {
    fn hash(&mut self, s: &KernelSessionV2) -> String {
        let mut out = DigestWriter::default();
        out.add(&s.document_graph());
        for (id, entity) in s.entities() {
            let digest = self.0.entry(entity as *const KernelEntityV2 as usize).or_insert_with(|| {
                let mut writer = DigestWriter::default();
                writer.add(entity);
                writer.0.finalize().into()
            });
            out.add(&(id, digest));
        }
        out.0.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Witness {
    format: String,
    workload: Workload,
    states: Vec<String>,
    cursor: usize,
    revision: u64,
    archive_sha256: String,
}
fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn record(s: &KernelSessionV2, states: &mut Vec<String>, digest: &mut StateDigests) {
    let cursor = states.len();
    assert_eq!(s.revision(), cursor as u64);
    assert_eq!(s.history_depths(), (cursor, 0));
    states.push(digest.hash(s));
}

fn save(w: Workload, smoke: bool) -> (String, Witness, Value) {
    let mut s = KernelSessionV2::new("persistence-live").unwrap();
    let mut digests = StateDigests::default();
    let mut states = Vec::new();
    record(&s, &mut states, &mut digests);
    let seed_start = Instant::now();
    let (graph, entities, mut shared_body) = seed(w);
    s.import_document_atomic_at(0, graph, entities).unwrap();
    let seed_ms = elapsed_ms(seed_start);
    record(&s, &mut states, &mut digests);
    let mut assembly_ms = 0.;
    for floor in 0..FLOORS {
        assembly_ms += execute(&mut s, document(assemble_floor(w, floor)), "assemble floor");
        assert_eq!(s.document_graph().unwrap().instances.len(), (floor + 1) * w.instances / FLOORS);
        record(&s, &mut states, &mut digests);
    }
    let mut edit_ms = 0.;
    for i in 0..w.design_edits {
        let command = design_edit(&s, w, i, &mut shared_body);
        edit_ms += execute(&mut s, command, &format!("design edit {i}"));
        record(&s, &mut states, &mut digests);
    }
    let g = s.document_graph().unwrap();
    assert_eq!(g.objects.len(), w.bodies + PROTOTYPES);
    assert_eq!(g.definitions.len(), PROTOTYPES);
    assert_eq!(g.instances.len(), w.instances);
    assert_eq!(s.entities().count(), w.bodies);
    assert!(s.entities().all(|(_, e)| e.body().is_some()));
    if smoke {
        // The ordinary test also cold-opens a saved, nonempty redo suffix.
        for _ in 0..3 {
            execute(&mut s, KernelCommandV2::Undo {}, "prepare saved redo cursor");
        }
    }
    let cursor = s.history_depths().0;
    assert_eq!(digests.hash(&s), states[cursor]);
    let started = Instant::now();
    let raw = s.export_checkpoint_json().unwrap();
    let serialize_ms = elapsed_ms(started);
    let witness = Witness {
        format: FORMAT.into(), workload: w, states, cursor, revision: s.revision(),
        archive_sha256: sha(raw.as_bytes()),
    };
    let schema = raw.strip_prefix("{\"schema\":\"").and_then(|s| s.split('"').next()).unwrap_or("unknown");
    let stats = json!({
        "phase":"save", "workload":w, "schema":schema,
        "revision":witness.revision,"cursor":cursor, "history_edits":witness.states.len()-1,
        "fixture_import_ms":seed_ms, "assemble_ms":assembly_ms, "design_edit_ms_total":edit_ms,
        "archive_bytes":raw.len(), "serialize_ms":serialize_ms,
        "exceeds_old_wasm_128_mib":raw.len()>OLD_WASM_LIMIT,
        "archive_sha256":witness.archive_sha256,
        "saved_state_sha256":witness.states[cursor],
    });
    (raw, witness, stats)
}

fn assert_state(s: &KernelSessionV2, w: &Witness, cursor: usize, revision: u64, digest: &mut StateDigests) {
    assert_eq!(s.revision(), revision, "revision at cursor {cursor}");
    assert_eq!(s.history_depths(), (cursor, w.states.len() - 1 - cursor));
    assert_eq!(digest.hash(s), w.states[cursor], "full native state changed at cursor {cursor}");
}

fn samples_ms(samples: &[f64]) -> Value {
    assert!(!samples.is_empty());
    let mut ordered = samples.to_vec();
    ordered.sort_by(f64::total_cmp);
    let nearest = |p: usize| ordered[(ordered.len() * p).div_ceil(100) - 1];
    json!({
        "count":samples.len(), "first_ms":samples[0], "total_ms":samples.iter().sum::<f64>(),
        "p50_ms":nearest(50), "p95_ms":nearest(95), "max_ms":ordered[ordered.len()-1]
    })
}

fn reopen(w: &Witness, archive: &str, smoke: bool) -> Value {
    assert_eq!(w.format, FORMAT);
    assert_eq!(sha(archive.as_bytes()), w.archive_sha256);
    let started = Instant::now();
    let mut s = KernelSessionV2::import_checkpoint_json("persistence-cold", archive).unwrap();
    let import_ms = elapsed_ms(started);
    let mut digests = StateDigests::default();
    let mut revision = w.revision;
    assert_state(&s, w, w.cursor, revision, &mut digests);
    if smoke {
        assert_eq!(s.export_checkpoint_json().unwrap(), archive);
    }
    let mut undo = Vec::new();
    for cursor in (0..w.cursor).rev() {
        undo.push(execute(&mut s, KernelCommandV2::Undo {}, "cold undo"));
        revision += 1;
        assert_state(&s, w, cursor, revision, &mut digests);
    }
    let mut redo = Vec::new();
    for cursor in 1..w.states.len() {
        redo.push(execute(&mut s, KernelCommandV2::Redo {}, "cold redo"));
        revision += 1;
        assert_state(&s, w, cursor, revision, &mut digests);
    }
    let graph = s.document_graph().unwrap();
    assert_eq!(graph.instances.len(), w.workload.instances);
    assert_eq!(s.entities().count(), w.workload.bodies);
    json!({
        "phase":"cold", "workload":w.workload, "import_ms":import_ms,
        "undo":samples_ms(&undo), "redo":samples_ms(&redo),
        "archive_sha256":w.archive_sha256,
        "saved_state_sha256":w.states[w.cursor],
        "final_state_sha256":w.states.last(),
        "verified_state_checks":undo.len()+redo.len()+1,
        "final_revision":revision,
    })
}

fn print_stats(stats: Value) {
    println!("TOMO_PERSISTENCE {stats}");
}

#[test]
fn native_checkpoint_persistence() {
    let Ok(phase) = std::env::var("TOMO_HISTORY_BENCH_PHASE") else {
        let (archive, manifest, _) = save(Workload::scenario("smoke"), true);
        let _ = reopen(&manifest, &archive, true);
        return;
    };
    let scenario = std::env::var("TOMO_HISTORY_BENCH_CASE").unwrap();
    let workload = Workload::scenario(&scenario);
    let folder = std::env::var("TOMO_HISTORY_BENCH_DIR").unwrap();
    let folder = Path::new(&folder);
    match phase.as_str() {
        "save" => {
            fs::create_dir_all(folder).unwrap();
            let (archive, manifest, mut stats) = save(workload, false);
            let started = Instant::now();
            let mut file = File::create(folder.join(CHECKPOINT)).unwrap();
            file.write_all(archive.as_bytes()).unwrap();
            file.sync_all().unwrap();
            let write_ms = elapsed_ms(started);
            fs::write(folder.join(WITNESS), serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
            stats["disk_write_sync_ms"] = json!(write_ms);
            stats["save_ms"] = json!(stats["serialize_ms"].as_f64().unwrap() + write_ms);
            print_stats(stats);
        }
        "cold" => {
            let manifest: Witness = serde_json::from_slice(&fs::read(folder.join(WITNESS)).unwrap()).unwrap();
            assert_eq!(manifest.workload, workload);
            let started = Instant::now();
            let archive = fs::read_to_string(folder.join(CHECKPOINT)).unwrap();
            let read_ms = elapsed_ms(started);
            let mut stats = reopen(&manifest, &archive, false);
            stats["disk_read_ms"] = json!(read_ms);
            stats["cold_reopen_ms"] = json!(stats["import_ms"].as_f64().unwrap() + read_ms);
            print_stats(stats);
        }
        _ => panic!("unknown persistence phase {phase}"),
    }
}
