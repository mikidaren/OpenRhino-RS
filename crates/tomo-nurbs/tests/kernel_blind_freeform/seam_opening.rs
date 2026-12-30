//! Public periodic radial window regression, independently scored from
//! the closed annular-sector integrals rather than the produced BRep.
use std::{
    collections::BTreeSet,
    f64::consts::{PI, TAU},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    tessellate::tessellate,
    validate::validate,
    BodyId, BrepBodyV2, Curve3D, FaceId, ParameterRange, RigidPlacement, ShellKind, Surface3D,
};

fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}

fn oracle(ro: f64, ri: f64, height: f64, a: ParameterRange, h: ParameterRange) -> (f64, f64, Vec3) {
    let full_v = PI * (ro * ro - ri * ri) * height;
    let full_a = 2. * PI * ((ro + ri) * height + ro * ro - ri * ri);
    let aperture_height = height * (h.max - h.min);
    let width = a.max - a.min;
    let sector = (ro * ro - ri * ri) * width * 0.5;
    let removed = sector * aperture_height;
    let volume = full_v - removed;
    let area =
        full_a + 2. * (sector + (ro - ri) * aperture_height) - width * (ro + ri) * aperture_height;
    let f = (ro * ro * ro - ri * ri * ri) * aperture_height / 3.;
    let center = Vec3::new(
        -f * (a.max.sin() - a.min.sin()) / volume,
        -f * (a.min.cos() - a.max.cos()) / volume,
        (full_v * height / 2. - removed * height * (h.max + h.min) / 2.) / volume,
    );
    (volume, area, center)
}

fn check_pickable(b: &BrepBodyV2, height: f64, a: ParameterRange, h: ParameterRange) {
    let visual = tessellate(b, 0.003).unwrap();
    assert_eq!(visual.placement, b.placement);
    assert_eq!(
        visual.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
        b.edges.iter().map(|e| &e.id).collect()
    );
    assert_eq!(
        visual.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
        b.faces.iter().map(|f| &f.id).collect()
    );
    let curved: BTreeSet<_> = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .map(|f| &f.id)
        .collect();
    for (tri, id) in visual
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&visual.triangle_face_ids)
    {
        if !curved.contains(id) {
            continue;
        }
        // BodyDisplay retains local vertices and its separate rigid transform.
        let p = |i: u32| Vec3::from_f32(visual.mesh.positions[i as usize]);
        let mid = (p(tri[0]) + p(tri[1]) + p(tri[2])) * (1. / 3.);
        let half = (a.max - a.min) * 0.5;
        let theta = (mid.y.atan2(mid.x) - (a.min + half) + PI).rem_euclid(TAU) - PI;
        assert!(
            !(theta.abs() < half - 1e-4
                && height * h.min + 1e-4 < mid.z
                && mid.z < height * h.max - 1e-4),
            "display fills real seam window"
        );
    }
}

#[test]
fn native_two_chart_radial_window_preserves_true_arcs_shell_and_history() {
    for i in 0..12 {
        let k = f64::from(i);
        let ro = 5. + k / 8.;
        let ri = ro - 1.;
        let height = 8. + k / 4.;
        let angle = range(-0.25 - k / 128., 0.375 + k / 64.);
        let h = range(0.25, 0.75);
        let place = if i % 2 == 0 {
            RigidPlacement::try_from(Plane::xy()).unwrap()
        } else {
            RigidPlacement::try_from(Plane::from_origin_normal(
                Vec3::new(20. + k, -25., 2.),
                Vec3::new(0.3, 1.7, 3.1),
            ))
            .unwrap()
        };
        let id = BodyId("stock".into());
        let entity = EntityIdV2::from(&id);
        let mut live = KernelSessionV2::new("periodic-cross-seam-blind").unwrap();
        live.execute(Cmd::Tube {
            id: id.clone(),
            placement: place,
            outer_radius: ro,
            inner_radius: ri,
            height,
        })
        .unwrap();
        let before = live.body(&entity).unwrap().clone();
        let checkpoint = live.export_checkpoint_json().unwrap();
        let rev = live.revision();
        let edit = Cmd::CutOpening {
            body: id,
            outer_face: FaceId("side:0:0".into()),
            inner_face: FaceId("side:1:1".into()),
            angle_range: angle,
            sweep_range: h,
        };
        let KernelOutputV2::Preview { lease, .. } = live
            .execute(Cmd::Preview {
                owner: "seam-window".into(),
                base_revision: rev,
                edit: Box::new(edit),
            })
            .unwrap()
            .output
        else {
            panic!("missing real native seam preview")
        };
        assert_eq!(live.export_checkpoint_json().unwrap(), checkpoint);
        let product = live
            .preview_entity(&lease, &entity)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        validate(&product, 1e-9).unwrap();
        assert_eq!(product.placement, place);
        assert!(matches!(product.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
        assert_eq!(
            (
                product.vertices.len(),
                product.edges.len(),
                product.faces.len()
            ),
            (20, 30, 10)
        );
        let chi = product.vertices.len() as isize - product.edges.len() as isize
            + product
                .faces
                .iter()
                .map(|f| 1 - f.inner_loops.len() as isize)
                .sum::<isize>();
        assert_eq!(chi, -2);
        assert_eq!(product.coedges.len(), 60);
        assert!(product.coedges.iter().all(|c| {
            product
                .coedges
                .iter()
                .find(|z| Some(&z.id) == c.twin.as_ref())
                .is_some_and(|z| {
                    z.twin.as_ref() == Some(&c.id)
                        && z.edge == c.edge
                        && z.orientation != c.orientation
                })
        }));
        for f in &before.faces {
            assert_eq!(product.faces.iter().find(|x| x.id == f.id), Some(f));
        }
        assert_eq!(
            before
                .edges
                .iter()
                .filter(|e| product.edges.contains(e))
                .count(),
            before.edges.len() - 2
        );
        let mut traced = [0, 0];
        for e in product
            .edges
            .iter()
            .filter(|e| !before.edges.iter().any(|q| q.id == e.id))
        {
            if let Curve3D::Arc {
                frame,
                radius,
                angles,
            } = e.curve
            {
                let n = if angles == range(angle.min, 0.) {
                    0
                } else {
                    assert_eq!(angles, range(0., angle.max));
                    1
                };
                traced[n] += 1;
                assert_eq!(e.domain, angles);
                assert!(radius == ro || radius == ri);
                assert!(frame.origin.z == h.min * height || frame.origin.z == h.max * height);
            }
        }
        assert_eq!(traced, [4, 4]);
        let (volume, area, center) = oracle(ro, ri, height, angle, h);
        let props = measure(&product).unwrap();
        assert!((props.volume - volume).abs() < 1e-9);
        assert!((props.area - area).abs() < 1e-9);
        assert!(
            props.centroid.distance(
                place.frame().point_at(center.x, center.y) + place.frame().normal * center.z
            ) < 1e-9
        );
        check_pickable(&product, height, angle, h);
        live.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(live.revision(), rev + 1);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-seam",
            &live.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &before);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &product);
    }
    println!(
        "freeform_seam_opening valid=12 accepted_and_analytic=12 topology=closed_euler_minus_2"
    );
}

#[test]
fn opposite_and_negative_side_seam_picks_keep_actual_rails_and_explicit_face_paint() {
    use tomo_nurbs::brep::v2::{
        command::KernelEntityV2,
        extra_primitives::create_tube,
        session::session_document::{
            DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2,
            DocumentLayerV2, DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2,
            DocumentObjectV2, DocumentOwnerV2,
        },
        PCurve2D, TopologyId,
    };
    let uuid = |n| DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"));
    let ro = 0.42;
    let ri = 0.3375;
    let height = 1.6;
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let h = range(0.25, 0.75);
    let id = BodyId("stock".into());
    let entity = EntityIdV2::from(&id);
    let stock = create_tube(id.clone(), placement, ro, ri, height, 1e-9).unwrap();
    let face_ids = ["side:0:0", "side:0:1", "side:1:0", "side:1:1", "top"];
    let angle_variants = [
        (0., -0.25, 0.375, "side:0:1", "side:1:0"),
        (PI, -0.26, 0.32, "side:0:0", "side:1:1"),
        (-PI, -0.23, 0.31, "side:0:1", "side:1:0"),
        (TAU, -0.21, 0.34, "side:0:1", "side:1:0"),
    ];
    for (phase, lo, hi, outer, inner) in angle_variants {
        let angle = range(phase + lo, phase + hi);
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            groups: vec![],
            definitions: vec![],
            instances: vec![],
            layers: vec![DocumentLayerV2 {
                id: uuid(1),
                name: "Tube finishes".into(),
                parent: None,
                material: None,
                color: [30, 110, 140, 0],
                plot_color: [0; 4],
                plot_weight_mm: 0.25,
                visible: true,
                locked: false,
                expanded: true,
            }],
            materials: vec![DocumentMaterialV2 {
                id: uuid(3),
                name: "Original tube coating".into(),
                face_bindings: face_ids.iter().map(|id| (uuid(2), (*id).into())).collect(),
                ambient: [0; 4],
                diffuse: [149, 73, 41, 0],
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
                plugin_id: None,
                render_material_id: None,
                use_texture_alpha: false,
            }],
            objects: vec![DocumentObjectV2 {
                id: uuid(2),
                name: "Painted tube".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: uuid(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: entity.clone() },
            }],
        };
        let mut live = KernelSessionV2::new("painted-meridian-window").unwrap();
        live.import_document_atomic_at(
            0,
            graph,
            vec![KernelEntityV2::Body {
                body: stock.clone(),
            }],
        )
        .unwrap();
        let graph = live.document_graph().unwrap().clone();
        let initial = live.export_checkpoint_json().unwrap();
        let revision = live.revision();
        let edit = Cmd::CutOpening {
            body: id.clone(),
            outer_face: FaceId(outer.into()),
            inner_face: FaceId(inner.into()),
            angle_range: angle,
            sweep_range: h,
        };
        let KernelOutputV2::Preview { lease, change } = live
            .execute(Cmd::Preview {
                owner: "seam-with-original-paint".into(),
                base_revision: revision,
                edit: Box::new(edit),
            })
            .unwrap()
            .output
        else {
            panic!("missing native meridian preview for {phase}")
        };
        assert_eq!(live.preview_document_graph(&lease).unwrap(), Some(&graph));
        assert_eq!(live.export_checkpoint_json().unwrap(), initial);
        assert_eq!(
            change
                .topology
                .split
                .iter()
                .filter(|p| matches!(p.from.entity, TopologyId::Edge(_)))
                .count(),
            2
        );
        assert_eq!(
            change
                .topology
                .split
                .iter()
                .filter(|p| matches!(p.from.entity, TopologyId::Coedge(_)))
                .count(),
            4
        );
        for face in face_ids {
            assert!(change
                .topology
                .preserved
                .iter()
                .any(|p| p.from.entity == TopologyId::Face(FaceId(face.into())) && p.from == p.to));
        }
        let b = live
            .preview_entity(&lease, &entity)
            .unwrap()
            .unwrap()
            .body()
            .unwrap();
        for e in stock.edges.iter().filter(
            |e| matches!(e.curve, Curve3D::Line { start, .. } if start.x * phase.cos() < 0.),
        ) {
            assert!(b.edges.contains(e), "the opposite original seam changed");
        }
        for lineage in &change.topology.split {
            match &lineage.from.entity {
                TopologyId::Edge(id) => {
                    let source = stock.edges.iter().find(|e| &e.id == id).unwrap();
                    let Curve3D::Line { start: master, .. } = source.curve else {
                        panic!("source meridian is not a line")
                    };
                    for child in &lineage.into {
                        let TopologyId::Edge(id) = &child.entity else {
                            panic!("lost edge lineage")
                        };
                        let e = b.edges.iter().find(|e| &e.id == id).unwrap();
                        let Curve3D::Line { start, end } = e.curve else {
                            panic!("lost physical meridian")
                        };
                        assert_eq!(
                            (start.x, start.y, end.x, end.y),
                            (master.x, master.y, master.x, master.y)
                        );
                    }
                }
                TopologyId::Coedge(id) => {
                    let old = stock.coedges.iter().find(|c| &c.id == id).unwrap();
                    let PCurve2D::Line { start, .. } = old.pcurve else {
                        panic!("lost source chart")
                    };
                    let mut intervals = Vec::new();
                    for child in &lineage.into {
                        let TopologyId::Coedge(id) = &child.entity else {
                            panic!("lost chart lineage")
                        };
                        let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
                        let PCurve2D::Line {
                            start: a,
                            end: z,
                            domain,
                        } = c.pcurve
                        else {
                            panic!("lost actual chart trim")
                        };
                        assert_eq!(c.orientation, old.orientation);
                        assert_eq!(domain, range(0., 1.));
                        assert_eq!((a[0], z[0]), (start[0], start[0]));
                        intervals.push((a[1].min(z[1]), a[1].max(z[1])));
                    }
                    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                    assert_eq!(intervals, [(0., h.min), (h.max, 1.)]);
                }
                _ => panic!("an inherited painted face was split or deleted"),
            }
        }
        let (volume, area, center) = oracle(ro, ri, height, angle, h);
        let props = measure(b).unwrap();
        assert!((props.volume - volume).abs() < 1e-11);
        assert!((props.area - area).abs() < 1e-11);
        assert!(props.centroid.distance(center) < 1e-11);
        check_pickable(b, height, angle, h);
        let expected = b.clone();
        live.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(live.body(&entity).unwrap(), &expected);
        assert_eq!(live.document_graph(), Some(&graph));
        let archive = live.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-painted-seam", &archive).unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &stock);
        assert_eq!(cold.document_graph(), Some(&graph));
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &expected);
        assert_eq!(cold.document_graph(), Some(&graph));
    }
    println!(
        "freeform_meridian_paint valid=4 accepted_and_analytic=4 original_face_paint=preserved"
    );
}
