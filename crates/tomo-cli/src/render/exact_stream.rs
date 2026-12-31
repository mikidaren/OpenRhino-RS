//! Bounded native assembly display partitions. Every occurrence is admitted
//! and tessellated by the existing exact kernel. One global camera and one
//! shared frame-depth buffer make batch boundaries invisible, including ties
//! in the original stable body/triangle order. CAD rails are tested against
//! the complete surface depth, not the depth of their own partition.
use super::*;
use std::ops::Range;

// Independent aggregate accounting limits bound the repeated display work;
// the existing working-set bounds remain enforced on every partition.
const MAX_ASSEMBLY_TRIANGLES: usize = 4_000_000;
const MAX_ASSEMBLY_POSITIONS: usize = 8_000_000;
const MAX_ASSEMBLY_RAILS: usize = 8_000_000;
const MAX_ASSEMBLY_RING_WORK: usize = 128_000_000;

struct Partition {
    range: Range<usize>,
    budget: Admission,
}
struct Plan {
    admissions: Vec<Admission>,
    partitions: Vec<Partition>,
    origin: Vec3,
    requested_max: usize,
}
impl Plan {
    fn new(rows: &[DisplayBody<'_>], tol: f64, max_batch_bodies: usize) -> CliResult<Self> {
        if !(1..=MAX_RENDER_ASSEMBLY_BODIES).contains(&rows.len()) {
            return Err(bad(&format!(
                "expected 1..={MAX_RENDER_ASSEMBLY_BODIES} visible native display bodies"
            )));
        }
        if !(1..=MAX_RENDER_ASSEMBLY_BODIES).contains(&max_batch_bodies) {
            return Err(bad(&format!(
                "assembly batch bodies must be 1..={MAX_RENDER_ASSEMBLY_BODIES}"
            )));
        }
        let mut admissions = reserve(rows.len())?;
        let mut partitions = Vec::new();
        let mut budget = Admission::default();
        let mut total = Admission::default();
        let mut start = 0;
        for (i, row) in rows.iter().enumerate() {
            let next = admitted(row.body, row.local_tolerance(tol)?)?;
            next.check()
                .map_err(|reason| format!("{} (body {})", reason, row.body.id.0))?;
            total = total.sum(next)?;
            for (dimension, actual, limit) in [
                ("triangles", total.triangles, MAX_ASSEMBLY_TRIANGLES),
                ("points", total.points, MAX_ASSEMBLY_POSITIONS),
                ("wire_segments", total.wire_segments, MAX_ASSEMBLY_RAILS),
                ("ring_work", total.ring_work, MAX_ASSEMBLY_RING_WORK),
            ] {
                if actual > limit {
                    return Err(bad(&format!(
                        "assembly display geometry budget exceeded: {dimension}={actual} limit={limit}"
                    )));
                }
            }
            if i > start && (i - start >= max_batch_bodies || budget.sum(next)?.check().is_err()) {
                partitions.push(Partition {
                    range: start..i,
                    budget,
                });
                start = i;
                budget = Admission::default();
            }
            budget.add(next)?;
            admissions.push(next);
        }
        partitions.push(Partition {
            range: start..rows.len(),
            budget,
        });
        let origin = rows[0].placed_origin(tol)?;
        Ok(Self {
            admissions,
            partitions,
            origin,
            requested_max: max_batch_bodies,
        })
    }
    fn display(
        &self,
        rows: &[DisplayBody<'_>],
        partition: &Partition,
        tol: f64,
    ) -> CliResult<Display> {
        let r = partition.range.clone();
        display_planned_rows(
            &rows[r.clone()],
            &self.admissions[r],
            tol,
            self.origin,
            partition.range.start,
        )
    }
    fn receipt(
        &self,
        triangles: usize,
        rails: usize,
        passes: usize,
        cached_rails: bool,
    ) -> serde_json::Value {
        let mut peak = Admission::default();
        let mut max_bodies = 0;
        for p in &self.partitions {
            let b = p.budget;
            peak.triangles = peak.triangles.max(b.triangles);
            peak.points = peak.points.max(b.points);
            peak.wire_segments = peak.wire_segments.max(b.wire_segments);
            peak.ring_work = peak.ring_work.max(b.ring_work);
            max_bodies = max_bodies.max(p.range.len());
        }
        serde_json::json!({
            "schema":"tomo.render-assembly-partition/1",
            "body_count":self.admissions.len(),
            "partition_count":self.partitions.len(),
            "requested_max_batch_bodies":self.requested_max,
            "max_bodies_per_partition":max_bodies,
            "peak_admitted_triangles":peak.triangles,
            "peak_admitted_points":peak.points,
            "peak_admitted_wire_segments":peak.wire_segments,
            "peak_admitted_ring_work":peak.ring_work,
            "total_triangles":triangles,
            "total_semantic_rails":rails,
            "native_display_passes":passes,
            "bounded_rail_cache":cached_rails,
            "raster_visit_budget_limit":MAX_ASSEMBLY_PIXEL_VISITS,
            "camera_fit":"whole_model_actual_display_vertices",
            "depth_composition":"shared_global_depth",
            "edge_composition":"after_all_triangle_depth"
        })
    }
}

fn fit(rows: &[DisplayBody<'_>], plan: &Plan, o: ExactRasterOptions) -> CliResult<Vec<View>> {
    if let Some(view) = explicit_camera_view(o, plan.origin) {
        return Ok(vec![view]);
    }
    let ground = if o.view == ExactView::Ground {
        let mut bounds = DisplayBounds::new();
        for partition in &plan.partitions {
            let d = plan.display(rows, partition, o.chord_tolerance)?;
            for p in &d.points {
                bounds.observe(p.p);
            }
        }
        Some(bounds)
    } else {
        None
    };
    let mut fits = render_panels(o)
        .into_iter()
        .map(|p| ViewFit::new(p, ground.as_ref()))
        .collect::<Vec<_>>();
    for partition in &plan.partitions {
        let d = plan.display(rows, partition, o.chord_tolerance)?;
        for p in &d.points {
            for fit in &mut fits {
                fit.observe(p.p)?;
            }
        }
    }
    fits.into_iter().map(|f| f.finish(false)).collect()
}

pub(super) fn render_rows(
    rows: &[DisplayBody<'_>],
    o: ExactRasterOptions,
    n: usize,
    max_batch_bodies: usize,
) -> CliResult<ExactRaster> {
    render_rows_with_rail_limit(rows, o, n, max_batch_bodies, MAX_RAIL_SEGMENTS)
}
fn render_rows_with_rail_limit(
    rows: &[DisplayBody<'_>],
    o: ExactRasterOptions,
    n: usize,
    max_batch_bodies: usize,
    max_cached_rails: usize,
) -> CliResult<ExactRaster> {
    let plan = Plan::new(rows, o.chord_tolerance, max_batch_bodies)?;
    if plan.partitions.len() == 1 {
        // Preserve the exact one-shot path for small assemblies: no repeat
        // tessellation, identical camera and painter arithmetic.
        let d = plan.display(rows, &plan.partitions[0], o.chord_tolerance)?;
        let panels = views(o, &d)?;
        let mut visited = 0;
        work_into(&panels, &d, &mut visited, MAX_ASSEMBLY_PIXEL_VISITS)?;
        let mut frame = reserve(n)?;
        frame.resize(n, o.background.rgb());
        sky_background(&mut frame, &panels, o, plan.origin);
        let mut depth = reserve(n)?;
        depth.resize(n, f64::NEG_INFINITY);
        let shadow = single_shadow(&d, o)?;
        let image = paint_with_shadow(&d, &panels, o, frame, depth, shadow.as_ref())?;
        let mut meta = plan.receipt(
            d.triangles.len(),
            d.rails.len(),
            1,
            o.style == ExactStyle::Edges,
        );
        if o.view == ExactView::Camera {
            meta["camera_fit"] = serde_json::json!("explicit_world_eye_target_fov");
        }
        return raster_result(
            o,
            &panels,
            plan.origin,
            d.triangles.len(),
            d.rails.len(),
            visited,
            image,
            Some(meta),
            shadow.as_ref().map(ShadowIndex::receipt),
        );
    }
    // Establish the same camera from actual tessellated native points over
    // the complete body inventory before painting any partition.
    let panels = fit(rows, &plan, o)?;
    let mut shadow = new_shadow(o);
    if let Some(index) = shadow.as_mut() {
        // A separate original-display pass builds one world-space caster
        // index even when the view clips every caster.
        for partition in &plan.partitions {
            let d = plan.display(rows, partition, o.chord_tolerance)?;
            index.add(&d)?;
        }
        index.finish()?;
    }
    let mut frame = reserve(n)?;
    frame.resize(n, o.background.rgb());
    sky_background(&mut frame, &panels, o, plan.origin);
    let mut depth = reserve(n)?;
    depth.resize(n, f64::NEG_INFINITY);
    let mut translucent = Vec::new();
    let (mut triangles, mut rails, mut visits) = (0_usize, 0_usize, 0_u64);
    // The common architectural case avoids a third native pass using a
    // bounded rail-only cache. If it would exceed the working-set limit
    // discard the entire cache and stream ALL rails in a final bounded pass.
    let mut rail_cache = (o.style == ExactStyle::Edges).then(Vec::<[Vec3; 2]>::new);
    for partition in &plan.partitions {
        let d = plan.display(rows, partition, o.chord_tolerance)?;
        triangles += d.triangles.len();
        rails += d.rails.len();
        work_into(&panels, &d, &mut visits, MAX_ASSEMBLY_PIXEL_VISITS)?;
        for view in &panels {
            paint_surfaces(
                &d,
                view,
                o,
                &mut frame,
                &mut depth,
                &mut translucent,
                shadow.as_ref(),
            )?;
        }
        if let Some(cache) = rail_cache.as_mut() {
            if cache.len() + d.rails.len() > max_cached_rails {
                rail_cache = None;
            } else {
                cache
                    .try_reserve_exact(d.rails.len())
                    .map_err(|_| bad("assembly bounded rail cache allocation budget"))?;
                cache.extend_from_slice(&d.rails);
            }
        }
    }
    composite_translucent(&mut translucent, &mut frame, &mut depth);
    let mut passes = match o.view {
        ExactView::Ground => 3,
        ExactView::Camera => 1,
        _ => 2,
    };
    if shadow.is_some() {
        passes += 1;
    }
    let cached_rails = rail_cache.is_some();
    if o.style == ExactStyle::Edges {
        if let Some(cache) = rail_cache {
            for view in &panels {
                paint_rails(&cache, false, view, o, &mut frame, &depth);
            }
        } else {
            passes += 1;
            for partition in &plan.partitions {
                let d = plan.display(rows, partition, o.chord_tolerance)?;
                for view in &panels {
                    paint_rails(&d.rails, false, view, o, &mut frame, &depth);
                }
            }
        }
    }
    finish_labels(&mut frame, &panels, o);
    let mut meta = plan.receipt(triangles, rails, passes, cached_rails);
    if o.view == ExactView::Camera {
        meta["camera_fit"] = serde_json::json!("explicit_world_eye_target_fov");
    }
    raster_result(
        o,
        &panels,
        plan.origin,
        triangles,
        rails,
        visits,
        frame,
        Some(meta),
        shadow.as_ref().map(ShadowIndex::receipt),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{primitives::create_box, BodyId};

    fn box_at(id: &str, origin: Vec3) -> BrepBodyV2 {
        create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(Plane {
                origin,
                ..Plane::xy()
            })
            .unwrap(),
            1.,
            1.5,
            2.,
        )
        .unwrap()
    }
    fn opts(view: ExactView, style: ExactStyle) -> ExactRasterOptions {
        ExactRasterOptions {
            width: 320,
            height: 240,
            view,
            chord_tolerance: 0.001,
            background: Bg::Light,
            style,
            environment: None,
        }
    }
    #[test]
    fn native_sun_off_camera_caster_changes_receiver_not_partition() {
        let ground = create_box(
            BodyId("ground".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(-4., -2., -0.2),
                ..Plane::xy()
            })
            .unwrap(),
            8.,
            4.,
            0.2,
        )
        .unwrap();
        let caster = box_at("caster", Vec3::zero());
        let rows = [
            DisplayBody {
                body: &ground,
                translation: Vec3::zero(),
                transform: None,
                color: None,
            },
            DisplayBody {
                body: &caster,
                translation: Vec3::zero(),
                transform: None,
                color: None,
            },
        ];
        let mut o = opts(ExactView::Camera, ExactStyle::Shaded);
        let camera = crate::render::environment::CameraScene {
            eye: Vec3::new(-1.2, 0.25, 2.5),
            target: Vec3::new(-1.2, 0.25, 0.),
            up: Vec3::unit_y(),
            fov_deg: 20.,
            near_m: 0.05,
        };
        let mut sun = SunLight {
            direction: Vec3::new(1., 0., 1.).normalize(),
            altitude_deg: 45.,
            bearing_deg: 90.,
            site: None,
            intensity: 1.,
            ambient: 0.2,
            shadows: true,
        };
        o.environment = Some(SceneRenderOptions {
            sun: Some(sun),
            camera: Some(camera),
            ..Default::default()
        });
        let n = pixels(o).unwrap();
        let plan = Plan::new(&rows, o.chord_tolerance, 2).unwrap();
        let d = plan
            .display(&rows, &plan.partitions[0], o.chord_tolerance)
            .unwrap();
        let v = views(o, &d).unwrap();
        let clipped = camera_display(&d, &v[0]).unwrap().unwrap();
        assert!(!clipped.triangles.is_empty());
        assert!(clipped.points.iter().all(|v| v.body == 0));
        let full = render_rows(&rows, o, n, 2).unwrap();
        let split = render_rows(&rows, o, n, 1).unwrap();
        assert_eq!(full.png, split.png);
        assert_eq!(full.directional_shadow, split.directional_shadow);
        sun.shadows = false;
        o.environment = Some(SceneRenderOptions {
            sun: Some(sun),
            camera: Some(camera),
            ..Default::default()
        });
        let off = render_rows(&rows, o, n, 1).unwrap();
        assert!(off.directional_shadow.is_none());
        assert!(full.png != off.png);
    }
    #[test]
    fn real_native_global_camera_depth_and_rails_are_partition_invariant() {
        let boxes = [
            box_at("a", Vec3::new(1., -1., 0.)),
            box_at("b", Vec3::new(1.5, -1.5, 0.5)),
            box_at("c", Vec3::new(9., -3., 4.)),
            box_at("d", Vec3::new(-7., 2., 0.)),
            box_at("e", Vec3::new(1., -1., 0.)),
        ];
        let refs = boxes.iter().rev().collect::<Vec<_>>();
        for view in [
            ExactView::Iso,
            ExactView::Quad,
            ExactView::Top,
            ExactView::Ground,
        ] {
            for style in [ExactStyle::Edges, ExactStyle::Shaded] {
                let o = opts(view, style);
                let legacy = render_exact_bodies(&refs, o).unwrap();
                let single = render_exact_assembly_with_batch_limit(&refs, o, 5).unwrap();
                let streamed = render_exact_assembly_with_batch_limit(&refs, o, 1).unwrap();
                assert_eq!(legacy.png, single.png, "{view:?} {style:?}");
                assert_eq!(legacy.png, streamed.png, "{view:?} {style:?}");
                assert_eq!(
                    legacy.orthographic_projection,
                    streamed.orthographic_projection
                );
                assert_eq!(legacy.camera, streamed.camera);
                assert_eq!(legacy.triangle_count, streamed.triangle_count);
                assert_eq!(legacy.edge_segment_count, streamed.edge_segment_count);
                assert_eq!(
                    legacy.projection_visit_budget,
                    streamed.projection_visit_budget
                );
                let receipt = streamed.assembly_partition.unwrap();
                assert_eq!(receipt["partition_count"], 5);
                assert_eq!(receipt["body_count"], 5);
                assert_eq!(receipt["max_bodies_per_partition"], 1);
                assert!(receipt["total_semantic_rails"].as_u64().unwrap() > 0);
            }
        }
    }

    #[test]
    fn explicit_camera_clips_behind_and_near_bodies_across_partitions() {
        let boxes = [
            box_at("ahead", Vec3::new(0., 4., 0.)),
            box_at("through-near", Vec3::new(0., 0., 0.)),
            box_at("behind", Vec3::new(0., -6., 0.)),
        ];
        let refs = boxes.iter().collect::<Vec<_>>();
        let mut o = opts(ExactView::Camera, ExactStyle::Edges);
        o.environment = Some(SceneRenderOptions {
            sun: None,
            camera: Some(crate::render::environment::CameraScene {
                eye: Vec3::new(0., 0., 1.),
                target: Vec3::new(0., 5., 1.),
                up: Vec3::unit_z(),
                fov_deg: 60.,
                near_m: 0.2,
            }),
            ..Default::default()
        });
        let legacy = render_exact_bodies(&refs, o).unwrap();
        let streamed = render_exact_assembly_with_batch_limit(&refs, o, 1).unwrap();
        assert_eq!(legacy.png, streamed.png);
        assert_eq!(legacy.camera, streamed.camera);
        assert_eq!(legacy.triangle_count, streamed.triangle_count);
        assert_eq!(
            streamed.assembly_partition.unwrap()["camera_fit"],
            "explicit_world_eye_target_fov"
        );
    }
    #[test]
    fn transparent_native_bodies_compose_across_partitions() {
        let body = box_at("native", Vec3::zero());
        let rows = [
            DisplayBody {
                body: &body,
                translation: Vec3::new(0., 0., 0.),
                transform: None,
                color: Some(Diffuse {
                    rgb: [220, 60, 30],
                    opacity: 1.,
                }),
            },
            DisplayBody {
                body: &body,
                translation: Vec3::new(0.2, 0.1, 2.5),
                transform: None,
                color: Some(Diffuse {
                    rgb: [40, 160, 230],
                    opacity: 0.34,
                }),
            },
            DisplayBody {
                body: &body,
                translation: Vec3::new(0.6, 0., 5.),
                transform: None,
                color: Some(Diffuse {
                    rgb: [100, 220, 120],
                    opacity: 0.5,
                }),
            },
        ];
        let o = opts(ExactView::Top, ExactStyle::Shaded);
        let n = pixels(o).unwrap();
        let one = render_rows(&rows, o, n, 3).unwrap();
        let streamed = render_rows(&rows, o, n, 1).unwrap();
        assert_eq!(one.png, streamed.png);
        let opaque = rows.map(|mut row| {
            row.color.as_mut().unwrap().opacity = 1.;
            row
        });
        assert_ne!(one.png, render_rows(&opaque, o, n, 1).unwrap().png);
    }

    #[test]
    fn translucent_fragments_obey_opaque_depth_and_do_not_double_seams() {
        let far = Fragment {
            pixel: 0,
            z: 1.,
            body: 0,
            rgb: [255, 255, 255],
            opacity: 0.5,
        };
        let middle = Fragment {
            pixel: 0,
            z: 3.,
            body: 1,
            rgb: [255, 0, 0],
            opacity: 0.5,
        };
        let front = Fragment {
            pixel: 0,
            z: 4.,
            body: 2,
            rgb: [0, 255, 0],
            opacity: 0.5,
        };
        for mut fragments in [
            vec![front, far, middle, middle],
            vec![middle, middle, far, front],
        ] {
            let mut frame = [[0, 0, 255]];
            let mut depth = [2.];
            composite_translucent(&mut fragments, &mut frame, &mut depth);
            assert_eq!(frame, [[64, 128, 64]]);
            assert_eq!(depth, [4.]);
        }
    }

    #[test]
    fn bounded_rail_cache_fallback_keeps_every_real_occurrence_and_depth() {
        let definition = box_at("shared", Vec3::new(0., 0., 0.));
        let rows = [
            DisplayBody {
                body: &definition,
                translation: Vec3::new(2., 0., 0.),
                transform: None,
                color: Some(Diffuse {
                    rgb: [201, 12, 40],
                    opacity: 1.,
                }),
            },
            DisplayBody {
                body: &definition,
                translation: Vec3::new(2.5, -1., 0.5),
                transform: None,
                color: Some(Diffuse {
                    rgb: [13, 190, 70],
                    opacity: 1.,
                }),
            },
            DisplayBody {
                body: &definition,
                translation: Vec3::new(-5., 3., 0.5),
                transform: None,
                color: Some(Diffuse {
                    rgb: [20, 30, 210],
                    opacity: 1.,
                }),
            },
        ];
        let o = opts(ExactView::Quad, ExactStyle::Edges);
        let n = pixels(o).unwrap();
        let legacy =
            render_display(display_rows(&rows, o.chord_tolerance, 3).unwrap(), o, n).unwrap();
        let cached = render_rows(&rows, o, n, 1).unwrap();
        let fallback = render_rows_with_rail_limit(&rows, o, n, 1, 0).unwrap();
        assert_eq!(legacy.png, cached.png);
        assert_eq!(legacy.png, fallback.png);
        assert_eq!(legacy.edge_segment_count, fallback.edge_segment_count);
        assert_eq!(
            fallback.assembly_partition.as_ref().unwrap()["bounded_rail_cache"],
            false
        );
        assert_eq!(
            fallback.assembly_partition.unwrap()["native_display_passes"],
            3
        );
    }

    #[test]
    fn native_assembly_exceeds_old_body_cap_without_invented_geometry() {
        let count = 4097;
        let boxes = (0..count)
            .map(|i| {
                box_at(
                    &format!("box-{i:05}"),
                    Vec3::new((i % 79) as f64 * 2., (i / 79) as f64 * 2., 0.),
                )
            })
            .collect::<Vec<_>>();
        let refs = boxes.iter().collect::<Vec<_>>();
        let o = opts(ExactView::Quad, ExactStyle::Shaded);
        let raster = render_exact_assembly_with_batch_limit(&refs, o, 1024).unwrap();
        assert_eq!(raster.triangle_count, 12 * count);
        let receipt = raster.assembly_partition.unwrap();
        assert_eq!(receipt["body_count"], count);
        assert_eq!(receipt["partition_count"], 5);
        assert_eq!(receipt["total_semantic_rails"], 12 * count);
        assert_eq!(receipt["depth_composition"], "shared_global_depth");
        assert!(raster.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn native_admission_distinguishes_each_working_set_dimension() {
        for (value, name, limit) in [
            (
                Admission {
                    triangles: MAX_TRIANGLES + 1,
                    ..Default::default()
                },
                "triangles",
                MAX_TRIANGLES,
            ),
            (
                Admission {
                    points: MAX_POSITIONS + 1,
                    ..Default::default()
                },
                "points",
                MAX_POSITIONS,
            ),
            (
                Admission {
                    wire_segments: MAX_RAIL_SEGMENTS + 1,
                    ..Default::default()
                },
                "wire_segments",
                MAX_RAIL_SEGMENTS,
            ),
            (
                Admission {
                    ring_work: MAX_PLANAR_RING_WORK + 1,
                    ..Default::default()
                },
                "ring_work",
                MAX_PLANAR_RING_WORK,
            ),
        ] {
            let error = value.check().unwrap_err();
            assert!(
                error.contains(&format!("{name}={} limit={limit}", limit + 1)),
                "{error}"
            );
        }
    }

    #[test]
    fn admission_numeric_sum_preserves_single_body_carrier_flags() {
        let mut budget = Admission {
            arc_profile: true,
            ..Default::default()
        };
        budget
            .add(Admission {
                triangles: 17,
                points: 21,
                annulus: true,
                ..Default::default()
            })
            .unwrap();
        assert!(budget.arc_profile, "native arc-profile flag lost");
        assert!(
            !budget.annulus,
            "source flags must not cross body boundaries"
        );
        assert_eq!(budget.triangles, 17);
        assert_eq!(budget.points, 21);
    }

    #[test]
    fn source_topology_diagnostics_report_actual_numeric_counts() {
        // A valid body as the source shape. Deliberately exceed the source
        // table budget before the validator sees the malformed expansion.
        let mut b = box_at("source", Vec3::new(0., 0., 0.));
        b.faces.resize(257, b.faces[0].clone());
        let err = admitted(&b, 0.01).unwrap_err();
        assert!(err.contains("faces=257 limit=256"), "{err}");
        let mut b = box_at("source", Vec3::new(0., 0., 0.));
        b.edges.resize(4097, b.edges[0].clone());
        let err = admitted(&b, 0.01).unwrap_err();
        assert!(err.contains("edges=4097 limit=4096"), "{err}");
    }
}
