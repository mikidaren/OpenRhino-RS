use super::*;
use crate::brep::v2::{
    command::{FaceTargetV2, KernelOutputV2},
    sweep_extrude::create_heightfield_solid,
};

#[test]
fn waveb_curved_closed_cap_moved_finite_cut_and_cold_timeline() {
    // Local stock is 8×12m, a y=6 cut. The body frame is spatially
    // translated and rotated, and the cutter's *local* chart itself
    // starts at (8,6,-2) with permuted and reversed chart axes.
    let world = Plane {
        origin: Vec3::new(12., -4., 7.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let k = vec![0., 0., 0., 1., 1., 1.];
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        6. * j as f64,
                        3. + i as f64 + (i == 1 && j == 1) as u8 as f64,
                    ),
                    1.,
                )
            })
        })
        .collect();
    let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    let stock = create_heightfield_solid(id("moving-cut-stock"), world, 8., 12., &s, TOL).unwrap();
    let placement = RigidPlacement::try_from(world).unwrap();
    let frame = Plane {
        origin: Vec3::new(8., 6., -2.),
        x_axis: Vec3::unit_z(),
        y_axis: -Vec3::unit_x(),
        normal: -Vec3::unit_y(),
    };
    let make_cutter = |name, min| {
        let uv = [[min, 0.], [11., 0.], [11., 8.], [min, 8.]];
        let profile = PlanarProfile {
            frame,
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: uv[i],
                    end: uv[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        };
        let mut b = create_planar_srf(id(name), &profile, TOL).unwrap();
        b.placement = placement;
        b
    };
    let full = make_cutter("bounded-full", 0.);
    let dz = 2f64.powi(-41);
    let short = make_cutter("bounded-short", 2. + dz);
    // Both cutters contain the entire roof intersection. Only the short
    // one fails to cover the source solid's floor. A geometric tolerance
    // or a roof-only proof must not manufacture the missing floor portion.
    for cutter in [&full, &short] {
        validate(cutter, TOL).unwrap();
        let hit = intersect_nurbs_plane(&s, frame, cutter.faces[0].domain)
            .unwrap()
            .unwrap();
        assert_eq!(hit.plane_side, PlaneSeamDirection::VMaxToVMin);
        assert_eq!(hit.cut_parameter, 0.5);
    }
    let result = cut_closed(&stock, &full).unwrap().unwrap();
    assert!(
        matches!(cut_closed(&stock,&short),Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason.contains("does not cover the complete material cap"))
    );
    let src = stock
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap();
    let mk = |cutter: &BrepBodyV2, outputs| KernelCommandV2::SplitHeightfieldByPlane {
        roof: FaceTargetV2 {
            body: stock.id.clone(),
            face: src.id.clone(),
        },
        cutter: FaceTargetV2 {
            body: cutter.id.clone(),
            face: cutter.faces[0].id.clone(),
        },
        outputs,
    };
    let mut living = KernelSessionV2::new("full-cut-initial").unwrap();
    living
        .import_bodies_atomic_at(0, vec![stock.clone(), full.clone(), short.clone()])
        .unwrap();
    let receipt = living
        .execute_at(1, mk(&full, result.bodies.each_ref().map(|b| b.id.clone())))
        .unwrap();
    let KernelOutputV2::Edited { change } = receipt.output else {
        panic!("loss of journal edit")
    };
    assert_eq!(change.topology, result.evolution);
    living.execute(KernelCommandV2::Undo {}).unwrap();
    let checkpoint = living.export_checkpoint_json().unwrap();
    assert!(living
        .execute(mk(&short, [id("unused-low"), id("unused-high")]))
        .is_err());
    assert_eq!(living.export_checkpoint_json().unwrap(), checkpoint);
    let mut cold = KernelSessionV2::import_checkpoint_json("full-cut-cold", &checkpoint).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(&stock.id)).unwrap(), &stock);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(cold.entity(&EntityIdV2::from(&stock.id)).is_none());
    for b in [&full, &short, &result.bodies[0], &result.bodies[1]] {
        assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(), b);
    }

    // Tamper only a body stored on the REDO side of the archive, not one
    // currently live. Parsing all snapshots plus topology must reject it.
    let mut forged: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
    let altered = forged["snapshots"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find_map(|entry| {
            let archive = entry.get_mut("archive")?;
            let mut b: BrepBodyV2 = serde_json::from_str(archive.as_str()?).ok()?;
            if b.id != result.bodies[0].id {
                return None;
            }
            let cap = b
                .coedges
                .iter_mut()
                .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))?;
            assert!(cap.twin.take().is_some());
            *archive = serde_json::Value::String(serde_json::to_string(&b).unwrap());
            Some(())
        });
    assert_eq!(altered, Some(()));
    assert!(
        KernelSessionV2::import_checkpoint_json("broken-redo-twin", &forged.to_string()).is_err()
    );
}
