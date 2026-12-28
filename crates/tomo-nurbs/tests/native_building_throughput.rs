//! Generic native architectural authoring fixtures, not contest scenes.
//! Run ordinary tests for smoke coverage, or TOMO_BUILDING_BENCH=1
//! cargo test -p tomo-nurbs --test native_building_throughput -- --nocapture
//! for the full series. Timings are observations, never pass/fail thresholds.
use std::time::Instant;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    fillet::planar_wall_opening::PlanarWallOpeningMmV2,
    measure::measure,
    session::KernelSessionV2,
    session_document::{
        AuthoredLayerCreateBatchV2, AuthoredLayerCreateV2, AuthoredLayerObjectV2,
        AuthoredPrimitiveV2, AuthoredProfileV2, DocumentEditV2, DocumentIdV2, DocumentLayerV2,
    },
    sweep_extrude::ProfileSegment,
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind, Surface3D,
};

fn uid(i: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("a172baf1-0b3f-4041-a5f0-{i:012x}"))
}

fn session(name: &str) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new(name).unwrap();
    doc(
        &mut s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(1),
            name: "Architecture".into(),
            parent: None,
            material: None,
            color: [128, 128, 128, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    s
}

fn execute(s: &mut KernelSessionV2, command: KernelCommandV2) {
    let before = s.revision();
    let reply = s.execute_at(before, command).unwrap();
    assert_eq!(reply.revision, before + 1);
    assert!(matches!(reply.output, KernelOutputV2::Edited { .. }));
}

fn doc(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    execute(s, KernelCommandV2::DocumentEdit { edit });
}

fn authored(s: &mut KernelSessionV2, object: usize, geometry: AuthoredPrimitiveV2) {
    doc(
        s,
        DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2 {
            layer: uid(1),
            object_id: uid(object),
            geometry,
        }),
    );
}

fn rect_mm([u0, v0, u1, v1]: [i64; 4]) -> [[i64; 2]; 4] {
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}
fn ring(rect: [i64; 4]) -> Vec<ProfileSegment> {
    let points = rect_mm(rect).map(|p| p.map(|v| v as f64 / 1000.));
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: points[i],
            end: points[(i + 1) % 4],
        })
        .collect()
}

fn assert_solid(body: &BrepBodyV2, expected_volume: f64) {
    validate(body, 1e-9).unwrap();
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    assert!(
        (measure(body).unwrap().volume - expected_volume).abs() < 1e-8,
        "unexpected volume, body {:?}",
        body.id
    );
}

fn assert_wall(body: &BrepBodyV2, holes: usize, volume: f64) {
    assert_solid(body, volume);
    assert_eq!(body.faces.len(), 6 + 4 * holes);
    assert_eq!(body.coedges.len(), 24 + 24 * holes);
    assert_eq!(
        body.faces
            .iter()
            .map(|f| f.inner_loops.len())
            .sum::<usize>(),
        2 * holes
    );
}

fn wall_fixture(count: usize, thickness: i64) {
    let id = BodyId("wall".into());
    let entity = EntityIdV2::from(&id);
    let depth = 2000 * count as i64 + 2000;
    let height = 3200;
    let window_rects: Vec<_> = (0..count)
        .map(|i| {
            let u = 1000 + 2000 * i as i64;
            [u, 900, u + 1200, 2100]
        })
        .collect();
    let expected = thickness as f64 / 1000.
        * ((depth as f64 / 1000.) * (height as f64 / 1000.) - count as f64 * 1.44);
    let frame = RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();

    // New wall: one authored object with real internal profile holes.
    let mut new = session("new-wall");
    let command = AuthoredPrimitiveV2::ExtrudeProfile {
        id: id.clone(),
        profile: AuthoredProfileV2 {
            frame,
            outer: ring([0, 0, depth, height]),
            holes: window_rects.iter().copied().map(ring).collect(),
        },
        displacement: Vec3::new(thickness as f64 / 1000., 0., 0.),
    };
    let started = Instant::now();
    authored(&mut new, 2, command);
    let new_ms = started.elapsed().as_secs_f64() * 1000.;
    let final_new = new.body(&entity).unwrap().clone();
    assert_wall(&final_new, count, expected);
    let started = Instant::now();
    let archive_new = new.export_checkpoint_json().unwrap();
    let new_save_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let mut cold_new =
        KernelSessionV2::import_checkpoint_json("cold-new-wall", &archive_new).unwrap();
    let new_reopen_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_new.body(&entity).unwrap(), &final_new);
    let started = Instant::now();
    execute(&mut cold_new, KernelCommandV2::Undo {});
    let new_undo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert!(cold_new.body(&entity).is_err());
    let started = Instant::now();
    execute(&mut cold_new, KernelCommandV2::Redo {});
    let new_redo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_new.body(&entity).unwrap(), &final_new);

    // Existing authored wall: cut each window in its canonical mm entry chart.
    let mut existing = session("existing-wall");
    let started = Instant::now();
    authored(
        &mut existing,
        2,
        AuthoredPrimitiveV2::BoxMm {
            id: id.clone(),
            origin_mm: [0, 0, 0],
            size_mm: [thickness, depth, height],
        },
    );
    let stock_ms = started.elapsed().as_secs_f64() * 1000.;
    let stock = existing.body(&entity).unwrap().clone();
    let face = |axis| {
        stock
            .faces
            .iter()
            .find(|f| matches!(&f.surface, Surface3D::Plane { frame } if frame.normal == axis))
            .unwrap()
            .id
            .clone()
    };
    let entry = face(Vec3::unit_x());
    let exit = face(-Vec3::unit_x());
    let stock_archive = existing.export_checkpoint_json().unwrap();
    let mut rims = Vec::new();
    let started = Instant::now();
    for (i, rect) in window_rects.iter().copied().enumerate() {
        let rim = tomo_nurbs::brep::v2::LoopId(format!("window-{i}"));
        execute(
            &mut existing,
            KernelCommandV2::CutPlanarWallOpeningMm {
                body: id.clone(),
                entry_face: entry.clone(),
                exit_face: exit.clone(),
                profile_mm: rect_mm(rect).to_vec(),
                new_outer_rim: rim.clone(),
            },
        );
        rims.push(rim);
    }
    let edits_ms = started.elapsed().as_secs_f64() * 1000.;
    let final_existing = existing.body(&entity).unwrap().clone();
    assert_wall(&final_existing, count, expected);
    assert_eq!(
        final_existing
            .faces
            .iter()
            .find(|f| f.id == entry)
            .unwrap()
            .inner_loops,
        rims
    );
    assert_eq!(final_existing.id, stock.id);
    assert!(final_existing.vertices.starts_with(&stock.vertices));
    assert!(final_existing.edges.starts_with(&stock.edges));
    assert!(final_existing.coedges.starts_with(&stock.coedges));
    let started = Instant::now();
    let archive_existing = existing.export_checkpoint_json().unwrap();
    let cut_save_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let mut cold_existing =
        KernelSessionV2::import_checkpoint_json("cold-existing-wall", &archive_existing).unwrap();
    let cut_reopen_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_existing.body(&entity).unwrap(), &final_existing);
    let started = Instant::now();
    for _ in 0..count {
        execute(&mut cold_existing, KernelCommandV2::Undo {});
    }
    let cut_undo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_existing.body(&entity).unwrap(), &stock);
    let started = Instant::now();
    for _ in 0..count {
        execute(&mut cold_existing, KernelCommandV2::Redo {});
    }
    let cut_redo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_existing.body(&entity).unwrap(), &final_existing);

    // Same authored stock and one native history item. Verify complete
    // geometric equality against the ordered sequential cut, not just volume.
    let mut batch = KernelSessionV2::import_checkpoint_json("batch-wall", &stock_archive).unwrap();
    let openings: Vec<_> = window_rects
        .iter()
        .copied()
        .enumerate()
        .map(|(i, rect)| PlanarWallOpeningMmV2 {
            profile_mm: rect_mm(rect).to_vec(),
            new_outer_rim: rims[i].clone(),
        })
        .collect();
    let command = |openings| KernelCommandV2::CutPlanarWallOpeningsMm {
        body: id.clone(),
        entry_face: entry.clone(),
        exit_face: exit.clone(),
        openings,
    };
    let mut overlap = openings.clone();
    overlap[1].profile_mm = overlap[0].profile_mm.clone();
    let mut duplicate = openings.clone();
    duplicate[1].new_outer_rim = duplicate[0].new_outer_rim.clone();
    let mut touches = openings.clone();
    touches[1].profile_mm = rect_mm([2200, 900, 3400, 2100]).to_vec();
    for bad in [overlap, duplicate, touches] {
        let before = batch.export_checkpoint_json().unwrap();
        assert!(batch.execute(command(bad)).is_err());
        assert_eq!(batch.export_checkpoint_json().unwrap(), before);
    }
    let wire = serde_json::to_string(&command(openings.clone())).unwrap();
    let parsed: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), wire);
    let started = Instant::now();
    execute(&mut batch, parsed);
    let batch_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(batch.body(&entity).unwrap(), &final_existing);
    let started = Instant::now();
    let archive_batch = batch.export_checkpoint_json().unwrap();
    let batch_save_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let mut cold_batch =
        KernelSessionV2::import_checkpoint_json("cold-batch-wall", &archive_batch).unwrap();
    let batch_reopen_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_batch.body(&entity).unwrap(), &final_existing);
    let started = Instant::now();
    execute(&mut cold_batch, KernelCommandV2::Undo {});
    let batch_undo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_batch.body(&entity).unwrap(), &stock);
    let before = cold_batch.export_checkpoint_json().unwrap();
    assert!(
        cold_batch.execute(command(openings.clone())).is_err(),
        "retired topology must not be recycled"
    );
    assert_eq!(cold_batch.export_checkpoint_json().unwrap(), before);
    let started = Instant::now();
    execute(&mut cold_batch, KernelCommandV2::Redo {});
    let batch_redo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold_batch.body(&entity).unwrap(), &final_existing);
    assert_eq!(cold_batch.document_graph(), existing.document_graph());
    println!("wall batch holes={count} thickness_mm={thickness} author_ms={batch_ms:.3} archive_bytes={} save_ms={batch_save_ms:.3} reopen_ms={batch_reopen_ms:.3} undo_ms={batch_undo_ms:.3} redo_ms={batch_redo_ms:.3}",archive_batch.len());

    // A pre-existing rim is part of the common original stock, too.
    let mut partial =
        KernelSessionV2::import_checkpoint_json("partial-wall", &stock_archive).unwrap();
    execute(&mut partial, command(vec![openings[0].clone()]));
    let before = partial.export_checkpoint_json().unwrap();
    let mut overlap_old = openings[0].clone();
    overlap_old.new_outer_rim = tomo_nurbs::brep::v2::LoopId("new-overlap".into());
    assert!(partial.execute(command(vec![overlap_old])).is_err());
    assert_eq!(partial.export_checkpoint_json().unwrap(), before);
    execute(&mut partial, command(openings[1..].to_vec()));
    assert_eq!(partial.body(&entity).unwrap(), &final_existing);

    println!("wall holes={count} thickness_mm={thickness} new_ms={new_ms:.3} stock_ms={stock_ms:.3} cuts_ms={edits_ms:.3} new_archive_bytes={} cut_archive_bytes={} new_save_ms={new_save_ms:.3} cut_save_ms={cut_save_ms:.3} new_reopen_ms={new_reopen_ms:.3} cut_reopen_ms={cut_reopen_ms:.3} new_undo_ms={new_undo_ms:.3} cut_undo_all_ms={cut_undo_ms:.3} new_redo_ms={new_redo_ms:.3} cut_redo_all_ms={cut_redo_ms:.3}",
        archive_new.len(),archive_existing.len());
}

#[test]
fn authored_new_vs_sequential_existing_wall() {
    let cases = if std::env::var_os("TOMO_BUILDING_BENCH").is_some() {
        vec![(10, 120), (20, 150), (30, 240)]
    } else {
        vec![(10, 120)]
    };
    for (count, thickness) in cases {
        wall_fixture(count, thickness);
    }
}

fn repeated_prisms(count: usize, batched: bool) {
    let mut s = session("prisms");
    let specs = [
        ("column", [240, 240, 3200]),
        ("beam", [6000, 240, 150]),
        ("slab", [6000, 6000, 120]),
    ];
    let mut volumes = Vec::with_capacity(count);
    let objects: Vec<_> = (0..count)
        .map(|i| {
            let (role, dim) = specs[i % 3];
            let id = format!("{role}-{i}");
            let station = (i / 3) as i64;
            let origin = [
                station % 20 * 8000,
                station / 20 * 8000,
                match i % 3 {
                    0 => 0,
                    1 => 3200,
                    _ => 3350,
                },
            ];
            volumes.push((
                EntityIdV2(id.clone()),
                dim.into_iter().map(|v| v as f64 / 1000.).product::<f64>(),
            ));
            AuthoredLayerObjectV2 {
                object_id: uid(2 + i),
                geometry: AuthoredPrimitiveV2::BoxMm {
                    id: BodyId(id),
                    origin_mm: origin,
                    size_mm: dim,
                },
            }
        })
        .collect();
    let started = Instant::now();
    if batched {
        doc(
            &mut s,
            DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 {
                layer: uid(1),
                objects,
            }),
        );
    } else {
        for object in objects {
            doc(
                &mut s,
                DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2 {
                    layer: uid(1),
                    object_id: object.object_id,
                    geometry: object.geometry,
                }),
            );
        }
    }
    let author_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(s.entities().count(), count);
    assert_eq!(s.document_graph().unwrap().objects.len(), count);
    for (id, volume) in &volumes {
        assert_solid(s.body(id).unwrap(), *volume);
    }
    let final_graph = s.document_graph().unwrap().clone();
    let original: Vec<_> = volumes
        .iter()
        .map(|(id, _)| s.body(id).unwrap().clone())
        .collect();
    let started = Instant::now();
    let archive = s.export_checkpoint_json().unwrap();
    let save_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-prisms", &archive).unwrap();
    let reopen_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph().unwrap(), &final_graph);
    for ((id, _), body) in volumes.iter().zip(&original) {
        assert_eq!(cold.body(id).unwrap(), body);
    }
    let steps = if batched { 1 } else { count };
    let started = Instant::now();
    for _ in 0..steps {
        execute(&mut cold, KernelCommandV2::Undo {});
    }
    let undo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.entities().count(), 0);
    assert!(cold.document_graph().unwrap().objects.is_empty());
    let started = Instant::now();
    for _ in 0..steps {
        execute(&mut cold, KernelCommandV2::Redo {});
    }
    let redo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph().unwrap(), &final_graph);
    for ((id, _), body) in volumes.iter().zip(&original) {
        assert_eq!(cold.body(id).unwrap(), body);
    }
    println!("prisms count={count} batched={batched} author_ms={author_ms:.3} archive_bytes={} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3} undo_all_ms={undo_ms:.3} redo_all_ms={redo_ms:.3}",archive.len());
}

#[test]
fn authored_native_column_beam_slab_batch() {
    let full = std::env::var_os("TOMO_BUILDING_BENCH").is_some();
    for count in if full { vec![100, 500, 1000] } else { vec![12] } {
        repeated_prisms(count, true);
    }
    // Large sequential graph histories would measure the archive limit rather
    // than primitive authoring. Keep the one-by-one comparison at 100 items.
    repeated_prisms(if full { 100 } else { 12 }, false);
}

#[test]
fn authored_rotated_wall_batch_preserves_its_local_mm_chart() {
    let mut s = session("rotated-wall");
    let id = BodyId("rotated-wall".into());
    let entity = EntityIdV2::from(&id);
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(22.1234, -8.2515, 3.0001),
        x_axis: Vec3::new(cos, sin, 0.),
        y_axis: Vec3::new(-sin, cos, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    authored(
        &mut s,
        2,
        AuthoredPrimitiveV2::Box {
            id: id.clone(),
            placement,
            width: 0.15,
            depth: 8.,
            height: 3.2,
        },
    );
    let stock = s.body(&entity).unwrap().clone();
    let face = |axis| {
        stock
            .faces
            .iter()
            .find(|f| matches!(&f.surface, Surface3D::Plane { frame } if frame.normal == axis))
            .unwrap()
            .id
            .clone()
    };
    let command = KernelCommandV2::CutPlanarWallOpeningsMm {
        body: id,
        entry_face: face(Vec3::unit_x()),
        exit_face: face(-Vec3::unit_x()),
        openings: (0..3)
            .map(|i| {
                let u = 1000 + 2000 * i;
                PlanarWallOpeningMmV2 {
                    profile_mm: rect_mm([u, 900, u + 1200, 2100]).to_vec(),
                    new_outer_rim: tomo_nurbs::brep::v2::LoopId(format!("rotated-window-{i}")),
                }
            })
            .collect(),
    };
    execute(&mut s, command);
    let result = s.body(&entity).unwrap().clone();
    assert_eq!(result.placement, placement);
    assert_wall(&result, 3, 0.15 * (8. * 3.2 - 3. * 1.44));
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-rotated-wall", &archive).unwrap();
    assert_eq!(cold.body(&entity).unwrap(), &result);
    execute(&mut cold, KernelCommandV2::Undo {});
    assert_eq!(cold.body(&entity).unwrap(), &stock);
    execute(&mut cold, KernelCommandV2::Redo {});
    assert_eq!(cold.body(&entity).unwrap(), &result);
}

#[test]
fn authored_rotated_grid_and_sloping_beam_batch_keep_decimal_dimensions() {
    let mut s = session("rotated-structural-batch");
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    let x = Vec3::new(cos, sin, 0.);
    let y = Vec3::new(-sin, cos, 0.);
    let z = Vec3::unit_z();
    let (slope_sin, slope_cos) = 15_f64.to_radians().sin_cos();
    let inclined = x * slope_cos + z * slope_sin;
    let inclined_normal = inclined.cross(y);
    let origin = Vec3::new(0.15, 0.23, 0.);
    let specs = [
        ("grid-column", origin, x, y, z, [0.24, 0.24, 3.2]),
        // The column top and the beam base share the exact same plane.
        ("grid-beam", origin + z * 3.2, x, y, z, [6., 0.24, 0.15]),
        ("grid-slab", origin + z * 3.35, x, y, z, [6., 6., 0.12]),
        (
            "inclined-beam",
            origin + x * 9.,
            inclined,
            y,
            inclined_normal,
            [6., 0.24, 0.15],
        ),
    ];
    let rows: Vec<_> = specs
        .iter()
        .enumerate()
        .map(|(i, (name, origin, x, y, z, dim))| {
            let placement = RigidPlacement::try_from(Plane {
                origin: *origin,
                x_axis: *x,
                y_axis: *y,
                normal: *z,
            })
            .unwrap();
            AuthoredLayerObjectV2 {
                object_id: uid(2 + i),
                geometry: AuthoredPrimitiveV2::Box {
                    id: BodyId((*name).into()),
                    placement,
                    width: dim[0],
                    depth: dim[1],
                    height: dim[2],
                },
            }
        })
        .collect();
    let command = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 {
            layer: uid(1),
            objects: rows,
        }),
    };
    execute(
        &mut s,
        serde_json::from_str(&serde_json::to_string(&command).unwrap()).unwrap(),
    );
    let graph = s.document_graph().unwrap().clone();
    let bodies: Vec<_> = specs
        .iter()
        .map(|(name, origin, x, y, z, dim)| {
            let body = s.body(&EntityIdV2((*name).into())).unwrap();
            assert_solid(body, dim.iter().product());
            let expected = RigidPlacement::try_from(Plane {
                origin: *origin,
                x_axis: *x,
                y_axis: *y,
                normal: *z,
            })
            .unwrap();
            assert_eq!(body.placement, expected);
            body.clone()
        })
        .collect();
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-rotated-structural", &archive).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
    for body in &bodies {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
    execute(&mut cold, KernelCommandV2::Undo {});
    assert_eq!(cold.entities().count(), 0);
    execute(&mut cold, KernelCommandV2::Redo {});
    assert_eq!(cold.document_graph(), Some(&graph));
    for body in &bodies {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
}
