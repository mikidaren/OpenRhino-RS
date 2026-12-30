//! Fixed exact native architectural models for industrial acceptance.
//! The three sizes use the identical 100-member floor recipe.
//! Geometry is authored by Rust, never sampled or reconstructed from a mesh.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
    time::Instant,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    measure::measure_with_tolerance,
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentGroupV2, DocumentIdV2,
        DocumentLayerV2, DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2,
        DocumentOwnerV2,
    },
    step_io::{read_workbench_step, write_workbench_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CATEGORIES: [(&str, &str, &str, usize); 8] = [
    ("columns", "Columns", "column", 16),
    ("beams", "Beams", "beam", 24),
    ("slabs", "Slabs", "slab", 1),
    ("walls", "Envelope walls", "wall", 12),
    ("partitions", "Core partitions", "wall", 4),
    ("frames", "Window frames", "member", 36),
    ("service", "Service ducts", "building_element_proxy", 1),
    ("stairs", "Stair flights", "stair_flight", 6),
];
fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("b4000000-0000-4000-8000-{n:012x}"))
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn v(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn xy(p: Vec3) -> Plane {
    Plane {
        origin: p,
        ..Plane::xy()
    }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> [[f64; 2]; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points
        .iter()
        .enumerate()
        .map(|(i, &start)| ProfileSegment::Line {
            start,
            end: points[(i + 1) % points.len()],
        })
        .collect()
}
fn box_body(name: &str, frame: Plane, size: [f64; 3]) -> Result<BrepBodyV2> {
    Ok(create_box(
        BodyId(name.into()),
        RigidPlacement::try_from(frame)?,
        size[0],
        size[1],
        size[2],
    )?)
}
fn prism(
    name: &str,
    frame: Plane,
    outer: &[[f64; 2]],
    holes: &[[[f64; 2]; 4]],
    thick: f64,
) -> Result<BrepBodyV2> {
    let holes = holes
        .iter()
        .map(|p| {
            let mut p = *p;
            p.reverse();
            ring(&p)
        })
        .collect();
    Ok(create_extrude_profile(
        BodyId(name.into()),
        &PlanarProfile {
            frame,
            outer: ring(outer),
            holes,
        },
        frame.normal * thick,
        1e-9,
    )?)
}
fn graph() -> DocumentGraphV2 {
    let layers = CATEGORIES
        .iter()
        .enumerate()
        .map(|(i, (_, name, _, _))| DocumentLayerV2 {
            id: id(10 + i),
            name: (*name).into(),
            parent: None,
            material: None,
            color: [100 + (i as u8) * 12, 140, 160, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        })
        .collect();
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers,
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    }
}
struct Member {
    body: BrepBodyV2,
    category: usize,
    name: String,
    exact_volume: f64,
    faceted: bool,
}
fn floor(f: usize) -> Result<Vec<Member>> {
    let mut rows = Vec::new();
    let z = f as f64 * 3.25;
    let top = z + 0.25;
    // The individual component's stable body ID is independent of output size.
    let mut add = |category: usize, label: &str, frame: Plane, size: [f64; 3]| -> Result<()> {
        let name = format!("floor-{f:03}-{label}");
        let body = box_body(&name, frame, size)?;
        rows.push(Member {
            body,
            category,
            name,
            exact_volume: size.into_iter().product(),
            faceted: false,
        });
        Ok(())
    };
    for r in 0..4 {
        for c in 0..4 {
            add(
                0,
                &format!("column-{r}-{c}"),
                xy(v([4. * c as f64 - 0.1875, 4. * r as f64 - 0.1875, top])),
                [0.375, 0.375, 3.],
            )?;
        }
    }
    for r in 0..4 {
        for c in 0..3 {
            add(
                1,
                &format!("beam-x-{r}-{c}"),
                xy(v([4. * c as f64, 4. * r as f64 - 0.1875, z + 2.75])),
                [4., 0.375, 0.5],
            )?;
        }
    }
    for c in 0..4 {
        for r in 0..3 {
            add(
                1,
                &format!("beam-y-{r}-{c}"),
                xy(v([4. * c as f64 - 0.1875, 4. * r as f64, z + 2.75])),
                [0.375, 4., 0.5],
            )?;
        }
    }
    // Drop closure captures before pushing the perforated slab/walls.
    drop(add);
    let name = format!("floor-{f:03}-slab");
    rows.push(Member {
        body: prism(
            &name,
            xy(v([0., 0., z])),
            &rect(-0.5, -0.5, 13., 13.),
            &[rect(4.125, 4.125, 3.625, 1.625)],
            0.25,
        )?,
        category: 2,
        name,
        exact_volume: (13. * 13. - 3.625 * 1.625) * 0.25,
        faceted: true,
    });
    for (side, origin, axis) in [
        ("south", [0., -0.25, top], [1., 0., 0.]),
        ("east", [12.25, 0., top], [0., 1., 0.]),
        ("north", [12., 12.25, top], [-1., 0., 0.]),
        ("west", [-0.25, 12., top], [0., -1., 0.]),
    ] {
        let u = v(axis);
        let w = Vec3::unit_z();
        let n = u.cross(w);
        for bay in 0..3 {
            let p = v(origin) + u * (4. * bay as f64);
            let frame = Plane {
                origin: p,
                x_axis: u,
                y_axis: w,
                normal: n,
            };
            let name = format!("floor-{f:03}-wall-{side}-{bay}");
            rows.push(Member {
                body: prism(
                    &name,
                    frame,
                    &rect(0., 0., 4., 2.5),
                    &[rect(1., 0.5, 2., 1.5)],
                    0.25,
                )?,
                category: 3,
                name,
                exact_volume: (4. * 2.5 - 2. * 1.5) * 0.25,
                faceted: true,
            });
            for (part, at, size) in [
                ("left", [1., 0.5, 0.0625], [0.125, 1.5, 0.125]),
                ("right", [2.875, 0.5, 0.0625], [0.125, 1.5, 0.125]),
                ("head", [1.125, 1.875, 0.0625], [1.75, 0.125, 0.125]),
            ] {
                let name = format!("floor-{f:03}-frame-{side}-{bay}-{part}");
                let frame = Plane {
                    origin: p + u * at[0] + w * at[1] + n * at[2],
                    ..frame
                };
                rows.push(Member {
                    body: box_body(&name, frame, size)?,
                    category: 5,
                    name,
                    exact_volume: size.into_iter().product(),
                    faceted: false,
                });
            }
        }
    }
    let mut add = |category: usize, label: &str, at: [f64; 3], size: [f64; 3]| -> Result<()> {
        let name = format!("floor-{f:03}-{label}");
        rows.push(Member {
            body: box_body(&name, xy(v(at)), size)?,
            category,
            name,
            exact_volume: size.into_iter().product(),
            faceted: false,
        });
        Ok(())
    };
    for (side, at, dims) in [
        ("south", [4., 4., top], [4., 0.25, 2.5]),
        ("north", [4., 7.75, top], [4., 0.25, 2.5]),
        ("west", [4., 4.25, top], [0.25, 3.5, 2.5]),
        ("east", [7.75, 4.25, top], [0.25, 3.5, 2.5]),
    ] {
        add(4, &format!("partition-{side}"), at, dims)?;
    }
    add(6, "service-duct", [-0.75, -0.75, top], [0.375, 0.375, 3.25])?;
    drop(add);
    // Six independently closed two-step stair segments (12 rises/floor).
    // Exact cardinal section, not a tessellated stair representation.
    // The final short landing is in the upper part of the stair opening.
    for flight in 0..6 {
        let rise = 0.25;
        let tread = 0.25;
        let local = [
            [0., 0.],
            [0.5, 0.],
            [0.5, 0.75],
            [0.25, 0.75],
            [0.25, 0.5],
            [0., 0.5],
        ];
        let frame = Plane {
            origin: v([
                4.25 + flight as f64 * 0.5,
                5.5,
                top + flight as f64 * 2. * rise,
            ]),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_z(),
            normal: -Vec3::unit_y(),
        };
        let name = format!("floor-{f:03}-stairs-{flight}");
        rows.push(Member {
            body: prism(&name, frame, &local, &[], 1.25)?,
            category: 7,
            name,
            exact_volume: (tread * 0.5 + tread * 0.75) * 1.25,
            faceted: true,
        });
    }
    assert_eq!(rows.len(), 100);
    Ok(rows)
}
fn object(n: usize, e: &KernelEntityV2, name: &str, category: usize) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: id(n),
        name: name.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: id(10 + category),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
    }
}
fn build(count: usize) -> Result<(KernelSessionV2, Value, Vec<usize>, f64)> {
    assert!(count >= 100 && count % 100 == 0 && count <= 10000);
    let mut g = graph();
    let mut entities = Vec::with_capacity(count);
    let mut occurrences = Vec::with_capacity(count);
    let mut profiles = Vec::with_capacity(count);
    let mut categories = vec![0; CATEGORIES.len()];
    let mut analytical = 0.;
    let mut spatial = vec![
        json!({"id":"site","uuid":id(100).0,"name":"Synthetic site","parent_id":"project","aggregation_uuid":id(101).0,"kind":"site","world_frame":xy(Vec3::zero())}),
        json!({"id":"building","uuid":id(102).0,"name":"Fixed architectural building","parent_id":"site","aggregation_uuid":id(103).0,"kind":"building","world_frame":xy(Vec3::zero())}),
    ];
    for f in 0..count / 100 {
        spatial.push(json!({"id":format!("floor-{f:03}"),"uuid":id(200+2*f).0,"name":format!("Floor {}",f+1),"parent_id":"building","aggregation_uuid":id(201+2*f).0,"kind":"storey","world_frame":xy(v([0.,0.,f as f64*3.25]))}));
        let mut ids = Vec::with_capacity(100);
        for member in floor(f)? {
            let index = entities.len();
            let body_id = member.body.id.0.clone();
            let category = member.category;
            let m = measure_with_tolerance(&member.body, 1e-9)?;
            assert!(
                (m.volume - member.exact_volume).abs() <= 1e-9,
                "analytic volume for {}",
                member.name
            );
            analytical += member.exact_volume;
            categories[category] += 1;
            let e = KernelEntityV2::Body { body: member.body };
            let o = object(1000 + index, &e, &member.name, category);
            ids.push(o.id.clone());
            occurrences.push(json!({"body_id":body_id,"uuid":o.id.0,"name":o.name,"storey_id":format!("floor-{f:03}"),"containment_uuid":id(200_000+index).0,"class":CATEGORIES[category].2,"material":null,"quantity":null}));
            profiles.push(json!({"body_id":body_id,"profile":if member.faceted{"planar_facets"}else{"strict_default"}}));
            g.objects.push(o);
            entities.push(e);
        }
        g.groups.push(DocumentGroupV2 {
            id: id(100_000 + f),
            name: format!("Floor {}", f + 1),
            members: ids,
        });
    }
    for (i, (_, _, _, per_floor)) in CATEGORIES.iter().enumerate() {
        assert_eq!(categories[i], count / 100 * per_floor);
    }
    let mut session = KernelSessionV2::new("fixed-architectural-building")?;
    session.import_document_atomic_at(0, g, entities)?;
    assert_eq!(session.history_depths(), (1, 0));
    let mapping = json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":session.revision(),"mapping":{"project":{"id":"project","uuid":id(99).0,"name":"Fixed architectural building"},"spatial":spatial,"materials":[],"occurrences":occurrences},"profiles":profiles,"openings":[]});
    Ok((session, mapping, categories, analytical))
}
fn target() -> Result<KernelSessionV2> {
    let e = KernelEntityV2::Body {
        body: box_body(
            "fixed-append-sentinel",
            xy(v([-30., 0., 0.])),
            [0.5, 0.5, 3.],
        )?,
    };
    let mut g = graph();
    g.objects
        .push(object(300_000, &e, "Protected append-target sentinel", 0));
    let mut s = KernelSessionV2::new("fixed-architecture-append-target")?;
    s.import_document_atomic_at(0, g, vec![e])?;
    Ok(s)
}
fn hash(path: &Path) -> Result<(u64, String)> {
    let mut r = BufReader::new(File::open(path)?);
    let size = r.get_ref().metadata()?.len();
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok((
        size,
        sha.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}
fn put(path: &Path, data: &[u8]) -> Result<()> {
    let mut w = BufWriter::new(File::create_new(path)?);
    w.write_all(data)?;
    w.flush()?;
    w.get_ref().sync_all()?;
    Ok(())
}
fn write_json(path: &Path, value: &Value) -> Result<()> {
    let mut w = BufWriter::new(File::create_new(path)?);
    serde_json::to_writer(&mut w, value)?;
    w.flush()?;
    w.get_ref().sync_all()?;
    Ok(())
}
fn compact(session: &KernelSessionV2, path: &Path) -> Result<()> {
    let archive = session.export_checkpoint_json_compact()?;
    put(path, archive.as_bytes())
}
fn open(path: &Path) -> Result<KernelSessionV2> {
    Ok(KernelSessionV2::import_checkpoint_json(
        "fixed-architecture-cold",
        &fs::read_to_string(path)?,
    )?)
}
fn elapsed(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn topology_counts(b: &BrepBodyV2) -> [usize; 4] {
    [
        b.vertices.len(),
        b.edges.len(),
        b.faces.len(),
        b.shells.len(),
    ]
}
fn topo_json(t: [usize; 4]) -> Value {
    json!({"vertices":t[0],"edges":t[1],"faces":t[2],"shells":t[3]})
}
fn measure_rows(session: &KernelSessionV2, detailed: bool) -> Result<(Value, Vec<Value>)> {
    let mut rows = Vec::new();
    let mut topology = [0usize; 4];
    let (mut volume, mut area) = (0., 0.);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut count = 0usize;
    for (id, entity) in session.entities() {
        let b = entity.body().ok_or("fixed fixture body required")?;
        assert!(matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer));
        let m = measure_with_tolerance(b, 1e-9)?;
        let t = topology_counts(b);
        assert!(m.volume > 0. && m.area > 0.);
        for j in 0..4 {
            topology[j] += t[j];
        }
        for j in 0..3 {
            lo[j] = lo[j].min(xyz(m.bounds.min)[j]);
            hi[j] = hi[j].max(xyz(m.bounds.max)[j]);
        }
        volume += m.volume;
        area += m.area;
        count += 1;
        if detailed {
            let positions = b
                .vertices
                .iter()
                .map(|v| b.placement.world_point(v.position).map(xyz))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows.push(json!({"entityId":id.0,"vertices":t[0],"edges":t[1],"faces":t[2],"shells":t[3],"volumeM3":m.volume,"areaM2":m.area,"boundsM":{"min":xyz(m.bounds.min),"max":xyz(m.bounds.max)},"keyCoordinatesM":positions}));
        }
    }
    Ok((
        json!({"count":count,"revision":session.revision(),"historyDepths":session.history_depths(),"topology":topo_json(topology),"volumeM3":volume,"areaM2":area,"boundsM":{"min":lo,"max":hi}}),
        rows,
    ))
}
fn file_fields(path: &Path, s: &KernelSessionV2) -> Result<Value> {
    let (bytes, sha) = hash(path)?;
    Ok(
        json!({"file":path.file_name().unwrap().to_str().unwrap(),"checkpointBytes":bytes,"checkpointSha256":sha,"revision":s.revision(),"count":s.entities().count()}),
    )
}
fn generate(out: &Path, counts: &[usize]) -> Result<Value> {
    fs::create_dir_all(out)?;
    let target = target()?;
    let target_path = out.join("append-target.json");
    compact(&target, &target_path)?;
    let target_row = file_fields(&target_path, &target)?;
    let mut fixtures = Vec::new();
    for &count in counts {
        let start = Instant::now();
        let (s, mapping, categories, analytical) = build(count)?;
        let name = format!("building-{count}");
        let path = out.join(format!("{name}.json"));
        compact(&s, &path)?;
        let measurements = format!("{name}-measurements.json");
        let mapping_name = format!("{name}-ifc-mapping.json");
        write_json(&out.join(&mapping_name), &mapping)?;
        let (mut summary, rows) = measure_rows(&s, true)?;
        assert!((summary["volumeM3"].as_f64().unwrap() - analytical).abs() < 1e-7);
        let body_ids = rows
            .iter()
            .map(|r| r["entityId"].clone())
            .collect::<Vec<_>>();
        write_json(
            &out.join(&measurements),
            &json!({"schema":"tomo.fixed-architecture-measurements/1","rows":rows}),
        )?;
        summary
            .as_object_mut()
            .unwrap()
            .extend(file_fields(&path, &s)?.as_object().unwrap().clone());
        summary["bodyIds"] = json!(body_ids);
        summary["categoryCounts"] = json!(CATEGORIES
            .iter()
            .enumerate()
            .map(|(i, c)| (c.0, categories[i]))
            .collect::<BTreeMap<_, _>>());
        summary["generationMs"] = json!(elapsed(start));
        summary["analyticalVolumeM3"] = json!(analytical);
        summary["measurementsFile"] = json!(measurements);
        summary["ifcMappingFile"] = json!(mapping_name);
        fixtures.push(summary);
    }
    let manifest =
        json!({"schema":"tomo.fixed-architecture-bench/1","target":target_row,"fixtures":fixtures});
    write_json(&out.join("manifest.json"), &manifest)?;
    Ok(manifest)
}
fn cold(path: &Path) -> Result<Value> {
    let t = Instant::now();
    let s = open(path)?;
    let open_ms = elapsed(t);
    let t = Instant::now();
    let (mut r, _) = measure_rows(&s, false)?;
    r["openMs"] = json!(open_ms);
    r["measureMs"] = json!(elapsed(t));
    Ok(r)
}
fn save(input: &Path, out: &Path) -> Result<Value> {
    let t = Instant::now();
    let s = open(input)?;
    let open_ms = elapsed(t);
    let t = Instant::now();
    compact(&s, out)?;
    let save_ms = elapsed(t);
    let (bytes, sha) = hash(out)?;
    Ok(
        json!({"revision":s.revision(),"openMs":open_ms,"saveMs":save_ms,"bytes":bytes,"sha256":sha}),
    )
}
fn step(input: &Path, out: &Path) -> Result<Value> {
    let t = Instant::now();
    let s = open(input)?;
    let open_ms = elapsed(t);
    let t = Instant::now();
    let bytes = write_workbench_step(&s, StepSchema::Ap242)?;
    put(out, &bytes)?;
    drop(bytes);
    let export_ms = elapsed(t);
    let t = Instant::now();
    let (g, entities) = read_workbench_step(&fs::read(out)?)?;
    let mut cold = KernelSessionV2::new("fixed-architecture-step-cold")?;
    cold.import_document_atomic_at(0, g, entities)?;
    assert_eq!(s.entities().count(), cold.entities().count());
    for (id, e) in s.entities() {
        let received = cold.entity(id).ok_or("missing STEP entity")?;
        assert_eq!(e, received);
        validate(received.body().unwrap(), 1e-9)?;
    }
    let (mut r, _) = measure_rows(&cold, false)?;
    let readback_ms = elapsed(t);
    let (bytes, sha) = hash(out)?;
    r["openMs"] = json!(open_ms);
    r["exportMs"] = json!(export_ms);
    r["readbackMs"] = json!(readback_ms);
    r["bytes"] = json!(bytes);
    r["sha256"] = json!(sha);
    r["exactBodies"] = json!(true);
    Ok(r)
}
// These are slices of the pre-existing fixed native graph, not newly modelled
// stand-in bodies. Every floor group travels with its exact 100 original rows.
fn append_sources(input: &Path, out: &Path) -> Result<Value> {
    let source = open(input)?;
    let graph = source
        .document_graph()
        .ok_or("fixed fixture graph missing")?;
    assert_eq!(source.entities().count(), 10_000);
    assert_eq!(graph.objects.len(), 10_000);
    assert_eq!(graph.groups.len(), 100);
    assert!(graph.instances.is_empty() && graph.definitions.is_empty());
    fs::create_dir(out)?;
    let mut sources = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, groups) in graph.groups.chunks_exact(10).enumerate() {
        let members = groups
            .iter()
            .flat_map(|g| &g.members)
            .collect::<BTreeSet<_>>();
        assert_eq!(members.len(), 1000);
        let mut chunk = graph.clone();
        chunk.groups = groups.to_vec();
        chunk.objects.retain(|o| members.contains(&o.id));
        assert_eq!(chunk.objects.len(), 1000);
        let entities = chunk
            .objects
            .iter()
            .map(|o| {
                let DocumentGeometryV2::SessionEntity { id } = &o.geometry else {
                    panic!("expected native session geometry in fixed fixture");
                };
                assert!(seen.insert(id.clone()), "batch slices overlap");
                source.entity(id).unwrap().clone()
            })
            .collect::<Vec<_>>();
        let mut stage = KernelSessionV2::new("fixed-architectural-append-stage")?;
        stage.import_document_atomic_at(0, chunk, entities)?;
        let file = format!("batch-{:02}.json", index + 1);
        let path = out.join(&file);
        compact(&stage, &path)?;
        let (_, sha256) = hash(&path)?;
        sources.push(json!({"path":file,"sha256":sha256,"reuse_definitions":[]}));
    }
    assert_eq!(sources.len(), 10);
    assert_eq!(seen.len(), 10_000);
    let manifest = json!({"schema":"tomo.cli.document-append-batch/1","sources":sources});
    write_json(&out.join("manifest.json"), &manifest)?;
    Ok(manifest)
}

fn check_append_graph(
    actual: &KernelSessionV2,
    initial: &KernelSessionV2,
    source: &KernelSessionV2,
    batches: usize,
) {
    let source_graph = source.document_graph().unwrap();
    let initial_graph = initial.document_graph().unwrap();
    let actual_graph = actual.document_graph().unwrap();
    let n = batches * 1000;
    assert_eq!(actual.entities().count(), n + initial.entities().count());
    assert_eq!(
        &actual_graph.objects[..initial_graph.objects.len()],
        initial_graph.objects
    );
    assert_eq!(
        &actual_graph.objects[initial_graph.objects.len()..],
        &source_graph.objects[..n]
    );
    assert_eq!(actual_graph.groups, source_graph.groups[..batches * 10]);
    assert_eq!(actual_graph.layers, initial_graph.layers);
    assert_eq!(actual_graph.materials, initial_graph.materials);
    assert_eq!(actual_graph.definitions, initial_graph.definitions);
    assert_eq!(actual_graph.instances, initial_graph.instances);
    assert_eq!(
        actual_graph.source_omissions,
        initial_graph.source_omissions
    );
    assert_eq!(actual_graph.schema, initial_graph.schema);
    assert_eq!(actual_graph.unit_system, initial_graph.unit_system);
    assert_eq!(
        actual_graph.metres_per_unit.to_bits(),
        initial_graph.metres_per_unit.to_bits()
    );
    for (id, entity) in initial.entities() {
        assert_eq!(actual.entity(id), Some(entity));
    }
    for object in source_graph.objects.iter().take(n) {
        let DocumentGeometryV2::SessionEntity { id } = &object.geometry else {
            panic!("expected native session geometry in fixed fixture");
        };
        assert_eq!(
            actual.entity(id),
            source.entity(id),
            "different body {}",
            id.0
        );
    }
}

fn append_proof(input: &Path, target: &Path, output: &Path) -> Result<Value> {
    let source = open(input)?;
    let initial = open(target)?;
    let mut result = open(output)?;
    assert_eq!(source.entities().count(), 10_000);
    assert_eq!(result.revision(), initial.revision() + 10);
    let (base, redo) = initial.history_depths();
    assert_eq!(redo, 0);
    assert_eq!(result.history_depths(), (base + 10, 0));
    check_append_graph(&result, &initial, &source, 10);
    let (mut report, _) = measure_rows(&result, false)?;
    for remaining in (0..10).rev() {
        result.execute(KernelCommandV2::Undo {})?;
        assert_eq!(result.history_depths(), (base + remaining, 10 - remaining));
        check_append_graph(&result, &initial, &source, remaining);
    }
    for completed in 1..=10 {
        result.execute(KernelCommandV2::Redo {})?;
        assert_eq!(result.history_depths(), (base + completed, 10 - completed));
        check_append_graph(&result, &initial, &source, completed);
    }
    report["batchesUndone"] = json!(10);
    report["batchesRedone"] = json!(10);
    report["exactBodiesAndObjectGraph"] = json!(true);
    Ok(report)
}

// Portable graph and world coordinates are invariant on 3DM exchange. For
// authored bodies the cold decoder may canonically bake placement; that's
// not checkpoint byte identity. The strict writer separately verifies curves,
// surfaces, orientation, pcurves and all durable topology linkage.
fn exact_3dm_proof(input: &Path, output: &Path, inventory: &Path) -> Result<Value> {
    let source = open(input)?;
    let cold = open(output)?;
    let expected = source
        .document_graph()
        .ok_or("source document graph missing")?;
    let mut actual = cold
        .document_graph()
        .ok_or("cold document graph missing")?
        .clone();
    assert_eq!(
        actual.source_omissions.len(),
        1,
        "unexpected 3DM opaque table"
    );
    let omission = &actual.source_omissions[0];
    assert_eq!((omission.type_code, omission.byte_length), (0x10000026, 12));
    actual.source_omissions = expected.source_omissions.clone();
    assert_eq!(&actual, expected);
    assert_eq!(source.entities().count(), cold.entities().count());

    let (mut report, rows) = measure_rows(&source, true)?;
    let lookup = rows
        .iter()
        .map(|row| (row["entityId"].as_str().unwrap(), row))
        .collect::<BTreeMap<_, _>>();
    let layers = expected
        .layers
        .iter()
        .map(|l| (&l.id, &l.name))
        .collect::<BTreeMap<_, _>>();
    let (mut vertex_delta, mut volume_delta, mut area_delta): (f64, f64, f64) = (0., 0., 0.);
    let mut objects = Vec::with_capacity(expected.objects.len());
    for object in &expected.objects {
        let DocumentGeometryV2::SessionEntity { id } = &object.geometry else {
            return Err("fixed 3DM fixture requires loose native bodies".into());
        };
        let a = source.body(id)?;
        let b = cold.body(id)?;
        validate(b, 1e-9)?;
        assert_eq!(a.id, b.id);
        assert_eq!(a.shells, b.shells);
        assert_eq!(a.loops, b.loops);
        assert_eq!(topology_counts(a), topology_counts(b));
        assert_eq!(a.coedges.len(), b.coedges.len());
        for (av, bv) in a.vertices.iter().zip(&b.vertices) {
            assert_eq!(av.id, bv.id);
            let delta = a
                .placement
                .world_point(av.position)?
                .distance(b.placement.world_point(bv.position)?);
            assert!(delta <= 1e-9, "world vertex {} drifted by {}", id.0, delta);
            vertex_delta = vertex_delta.max(delta);
        }
        for (ae, be) in a.edges.iter().zip(&b.edges) {
            assert_eq!(
                (&ae.id, &ae.start, &ae.end, ae.domain),
                (&be.id, &be.start, &be.end, be.domain)
            );
        }
        for (af, bf) in a.faces.iter().zip(&b.faces) {
            assert_eq!(
                (&af.id, af.orientation, &af.outer_loop, &af.inner_loops),
                (&bf.id, bf.orientation, &bf.outer_loop, &bf.inner_loops)
            );
        }
        for (ac, bc) in a.coedges.iter().zip(&b.coedges) {
            assert_eq!(
                (&ac.id, &ac.edge, &ac.twin, ac.orientation),
                (&bc.id, &bc.edge, &bc.twin, bc.orientation)
            );
        }
        let am = measure_with_tolerance(a, 1e-9)?;
        let bm = measure_with_tolerance(b, 1e-9)?;
        let area = am.area.max(bm.area).max(1.);
        let dv = (am.volume - bm.volume).abs();
        let da = (am.area - bm.area).abs();
        assert!(dv <= 1e-9 * area && da <= 1e-9 * area.sqrt());
        assert!(am.centroid.distance(bm.centroid) <= 1e-9);
        volume_delta = volume_delta.max(dv);
        area_delta = area_delta.max(da);
        let positions = a
            .vertices
            .iter()
            .map(|v| a.placement.world_point(v.position).map(|p| (&v.id, xyz(p))))
            .collect::<std::result::Result<BTreeMap<_, _>, _>>()?;
        let segments = a
            .edges
            .iter()
            .map(|e| [positions[&e.start], positions[&e.end]])
            .collect::<Vec<_>>();
        objects.push(json!({
            "objectId":object.id.0, "name":object.name, "layer":layers[&object.layer],
            "measurement":lookup[id.0.as_str()], "edgeEndpointsM":segments
        }));
    }
    let manifest = json!({
        "schema":"tomo.fixed-architecture-rhino-inventory/1",
        "units":"Meters", "layers":expected.layers.iter().map(|l| &l.name).collect::<Vec<_>>(),
        "objects":objects, "groups":expected.groups.len(),
        "groupRows":expected.groups.iter().map(|g|json!({"name":g.name,"members":g.members})).collect::<Vec<_>>()
    });
    write_json(inventory, &manifest)?;
    report["exactDocumentGraph"] = json!(true);
    report["verifiedObjects"] = json!(expected.objects.len());
    report["maxWorldVertexErrorM"] = json!(vertex_delta);
    report["maxVolumeErrorM3"] = json!(volume_delta);
    report["maxAreaErrorM2"] = json!(area_delta);
    Ok(report)
}

// Four disjoint ranges of the fixed 100-floor benchmark: 1,500 editable
// closed bodies per profession. Each body comes from the original native
// archive and retains identity, exact topology, layer and floor group.
fn profession_sources(input: &Path, out: &Path) -> Result<Value> {
    let source = open(input)?;
    let graph = source
        .document_graph()
        .ok_or("fixed fixture graph missing")?;
    assert_eq!(source.entities().count(), 10_000);
    assert_eq!(graph.groups.len(), 100);
    fs::create_dir(out)?;
    let mut sections = Vec::new();
    let mut seen = BTreeSet::new();
    for (name, groups) in ["planning", "architecture", "landscape", "construction"]
        .into_iter()
        .zip(graph.groups.chunks_exact(15))
    {
        let members = groups
            .iter()
            .flat_map(|g| &g.members)
            .collect::<BTreeSet<_>>();
        assert_eq!(members.len(), 1500);
        let mut chunk = graph.clone();
        chunk.groups = groups.to_vec();
        chunk.objects.retain(|o| members.contains(&o.id));
        assert_eq!(chunk.objects.len(), 1500);
        let entities = chunk
            .objects
            .iter()
            .map(|o| {
                let DocumentGeometryV2::SessionEntity { id } = &o.geometry else {
                    panic!("fixed architecture native session geometry required");
                };
                assert!(seen.insert(id.clone()));
                source.entity(id).unwrap().clone()
            })
            .collect::<Vec<_>>();
        let first = entities[0].id().0.clone();
        let mut stage = KernelSessionV2::new(format!("profession-{}", name))?;
        stage.import_document_atomic_at(0, chunk, entities)?;
        stage.execute(KernelCommandV2::Move {
            body: BodyId(first.clone()),
            world_displacement: Vec3::new(0.5, 0., 0.),
        })?;
        stage.execute(KernelCommandV2::Undo {})?;
        stage.execute(KernelCommandV2::Redo {})?;
        assert_eq!(stage.history_depths(), (2, 0));
        let path = out.join(format!("{name}.json"));
        compact(&stage, &path)?;
        let (mut summary, _) = measure_rows(&stage, false)?;
        summary
            .as_object_mut()
            .unwrap()
            .extend(file_fields(&path, &stage)?.as_object().unwrap().clone());
        summary["profession"] = json!(name);
        summary["editBodyId"] = json!(first);
        sections.push(summary);
    }
    assert_eq!(sections.len(), 4);
    assert_eq!(seen.len(), 6000);
    let result = json!({"schema":"tomo.fixed-profession-sources/1","sections":sections});
    write_json(&out.join("manifest.json"), &result)?;
    Ok(result)
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result =
        match args.as_slice() {
            [op, out, counts @ ..] if op == "generate" => {
                let counts = if counts.is_empty() {
                    vec![200, 1500, 10000]
                } else {
                    counts
                        .iter()
                        .map(|n| n.parse())
                        .collect::<std::result::Result<Vec<usize>, _>>()?
                };
                generate(Path::new(out), &counts)?
            }
            [op, input, out] if op == "profession-sources" => profession_sources(Path::new(input),Path::new(out))?,
            [op, input, out] if op == "append-sources" => append_sources(Path::new(input), Path::new(out))?,
            [op, input, initial, out] if op == "append-proof" => append_proof(Path::new(input), Path::new(initial), Path::new(out))?,
            [op, input, cold, inventory] if op == "3dm-proof" => exact_3dm_proof(Path::new(input), Path::new(cold), Path::new(inventory))?,
            [op, input] if op == "cold" => cold(Path::new(input))?,
            [op, input, out] if op == "save" => save(Path::new(input), Path::new(out))?,
            [op, input, out] if op == "step-export" => step(Path::new(input), Path::new(out))?,
            _ => return Err(
                "expected profession-sources FIXED_10000 OUT, generate OUT [counts], cold INPUT, save INPUT OUT, step-export INPUT OUT, append-sources INPUT OUT, append-proof SOURCE TARGET CHECKPOINT, 3dm-proof SOURCE CHECKPOINT INVENTORY"
                    .into(),
            ),
        };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
