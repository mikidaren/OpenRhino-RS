//! Generic native architectural facade fixture specifically exceeding the
//! historical aggregate triangle/ring budget below the old 4096 body cap.
//! No display mesh is authored or imported.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    measure::measure_with_tolerance,
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2, DocumentLayerV2,
        DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, ShellKind,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLOORS: usize = 35;
const BAYS: usize = 25;
const COUNT: usize = FLOORS * BAYS * 4;
const DIMENSIONS: [f64; 3] = [4., 3., 0.25];

fn id(i: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("b4100000-0000-4000-8000-{i:012x}"))
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn rect(x: f64, y: f64, w: f64, h: f64, hole: bool) -> Vec<ProfileSegment> {
    let mut corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    if hole {
        corners.reverse();
    }
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect()
}

fn build() -> Result<KernelSessionV2> {
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Two-opening facade".into(),
            parent: None,
            material: None,
            color: [160, 140, 120, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    let mut entities = Vec::with_capacity(COUNT);
    let width = BAYS as f64 * DIMENSIONS[0];
    let sides = [
        (Vec3::new(0., 0., 0.), Vec3::unit_x()),
        (Vec3::new(width, 0., 0.), Vec3::unit_y()),
        (Vec3::new(width, width, 0.), -Vec3::unit_x()),
        (Vec3::new(0., width, 0.), -Vec3::unit_y()),
    ];
    for floor in 0..FLOORS {
        for (side, (at, u)) in sides.into_iter().enumerate() {
            for bay in 0..BAYS {
                let frame = Plane {
                    origin: at
                        + u * (DIMENSIONS[0] * bay as f64)
                        + Vec3::unit_z() * (3.25 * floor as f64),
                    x_axis: u,
                    y_axis: Vec3::unit_z(),
                    normal: u.cross(Vec3::unit_z()),
                };
                let name = format!("floor-{floor:03}-side-{side}-bay-{bay:03}");
                let body = create_extrude_profile(
                    BodyId(name.clone()),
                    &PlanarProfile {
                        frame,
                        outer: rect(0., 0., DIMENSIONS[0], DIMENSIONS[1], false),
                        holes: vec![
                            rect(0.5, 0.75, 1., 1.5, true),
                            rect(2.5, 0.75, 1., 1.5, true),
                        ],
                    },
                    frame.normal * DIMENSIONS[2],
                    1e-9,
                )?;
                let m = measure_with_tolerance(&body, 1e-9)?;
                assert!((m.volume - 2.25).abs() < 1e-9);
                assert_eq!(
                    (body.vertices.len(), body.edges.len(), body.faces.len()),
                    (24, 36, 14)
                );
                let entity = KernelEntityV2::Body { body };
                graph.objects.push(DocumentObjectV2 {
                    id: id(100 + entities.len()),
                    name,
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer: id(1),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity { id: entity.id() },
                });
                entities.push(entity);
            }
        }
    }
    let mut session = KernelSessionV2::new("pack10-dense-native-facade")?;
    session.import_document_atomic_at(0, graph, entities)?;
    assert_eq!(session.history_depths(), (1, 0));
    Ok(session)
}

fn measurements(session: &KernelSessionV2, detailed: bool) -> Result<(Value, Vec<Value>)> {
    let mut rows = Vec::new();
    let mut topo = [0usize; 4];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let (mut volume, mut area) = (0., 0.);
    let mut count = 0;
    for (id, entity) in session.entities() {
        let body = entity.body().ok_or("facade fixture body required")?;
        validate(body, 1e-9)?;
        assert!(matches!(body.shells.as_slice(), [s] if s.kind==ShellKind::Outer));
        let t = [
            body.vertices.len(),
            body.edges.len(),
            body.faces.len(),
            body.shells.len(),
        ];
        assert_eq!(t, [24, 36, 14, 1]);
        topo.iter_mut().zip(t).for_each(|(a, b)| *a += b);
        let m = measure_with_tolerance(body, 1e-9)?;
        assert!((m.volume - 2.25).abs() < 1e-9);
        let min = xyz(m.bounds.min);
        let max = xyz(m.bounds.max);
        for i in 0..3 {
            lo[i] = lo[i].min(min[i]);
            hi[i] = hi[i].max(max[i]);
        }
        volume += m.volume;
        area += m.area;
        count += 1;
        if detailed {
            let positions = body
                .vertices
                .iter()
                .map(|v| body.placement.world_point(v.position).map(xyz))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows.push(
                json!({"entityId":id.0,"vertices":t[0],"edges":t[1],"faces":t[2],
                "shells":t[3],"volumeM3":m.volume,"areaM2":m.area,"boundsM":{"min":min,"max":max},
                "keyCoordinatesM":positions}),
            );
        }
    }
    assert_eq!(count, COUNT);
    assert!((volume - 2.25 * COUNT as f64).abs() < 1e-7);
    Ok((
        json!({"count":count,"topology":{"vertices":topo[0],"edges":topo[1],"faces":topo[2],"shells":topo[3]},
        "boundsM":{"min":lo,"max":hi},"revision":session.revision(),"historyDepths":session.history_depths(),
        "volumeM3":volume,"areaM2":area,"innerRingCount":4*COUNT}),
        rows,
    ))
}

fn identity(path: &Path) -> Result<(u64, String)> {
    let mut f = BufReader::new(File::open(path)?);
    let mut sha = Sha256::new();
    let mut b = [0u8; 65536];
    let mut n = 0u64;
    loop {
        let size = f.read(&mut b)?;
        if size == 0 {
            break;
        }
        n += size as u64;
        sha.update(&b[..size]);
    }
    Ok((
        n,
        sha.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}
fn write_json(path: &Path, v: &Value) -> Result<()> {
    let mut w = BufWriter::new(File::create_new(path)?);
    serde_json::to_writer(&mut w, v)?;
    w.flush()?;
    Ok(())
}
fn generate(out: &Path) -> Result<Value> {
    fs::create_dir_all(out)?;
    let session = build()?;
    let path = out.join("facade-3500.json");
    let json = session.export_checkpoint_json_compact()?;
    let mut f = BufWriter::new(File::create_new(&path)?);
    f.write_all(json.as_bytes())?;
    f.flush()?;
    let (mut summary, rows) = measurements(&session, true)?;
    let (bytes, sha) = identity(&path)?;
    summary["file"] = json!("facade-3500.json");
    summary["measurementsFile"] = json!("facade-3500-measurements.json");
    summary["checkpointBytes"] = json!(bytes);
    summary["checkpointSha256"] = json!(sha);
    write_json(
        &out.join("facade-3500-measurements.json"),
        &json!({"rows":rows}),
    )?;
    write_json(&out.join("manifest.json"), &summary)?;
    Ok(summary)
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [op, out] if op == "generate" => generate(Path::new(out))?,
        [op, input] if op == "cold" => {
            let s = KernelSessionV2::import_checkpoint_json(
                "pack10-facade-cold",
                &fs::read_to_string(input)?,
            )?;
            measurements(&s, false)?.0
        }
        _ => return Err("expected generate OUT or cold INPUT".into()),
    };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
