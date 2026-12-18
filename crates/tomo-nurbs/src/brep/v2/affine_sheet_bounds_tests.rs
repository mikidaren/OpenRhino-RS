use super::super::migrate::migrate_solid;
use super::*;
use crate::brep::{BrepFace, BrepSolid};
use crate::{ControlPoint, NurbsSurface};

fn inset(variant: bool) -> BrepBodyV2 {
    let p = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64 + 2. * j as f64,
                        3. * j as f64,
                        0.5 + 4. * j as f64,
                    ),
                    1.25,
                )
            })
        })
        .collect();
    let s = NurbsSurface::new(
        2,
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![-3., -3., -3., 5., 5., 5.],
        3,
        3,
        p,
    )
    .unwrap();
    let outer = vec![[3., -1.], [5., -0.5], [4.75, 3.], [3.25, 2.5]];
    let hole = if variant {
        vec![[3.75, 0.5], [3.75, 1.25], [4.25, 1.25], [4.25, 0.5]]
    } else {
        vec![[3.5, 0.], [3.75, 1.75], [4.5, 2.], [4.5, 0.25]]
    };
    let f = BrepFace::from_uv_loops(s, vec![outer, hole], false).unwrap();
    let old = BrepSolid {
        name: "inset skew sheet".into(),
        faces: vec![f],
        closed: false,
    };
    migrate_solid(BodyId("inset".into()), &old).unwrap().body
}

#[test]
fn affine_outer_bounds_use_true_slanted_boundary_under_world_rotation() {
    let mut a = inset(false);
    let mut b = inset(true);
    let p = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -20., 30.),
        x_axis: Vec3::new(3. / 5., 4. / 13., 48. / 65.),
        y_axis: Vec3::new(-4. / 5., 3. / 13., 36. / 65.),
        normal: Vec3::new(0., -12. / 13., 5. / 13.),
    })
    .unwrap();
    a.placement = p;
    b.placement = p;
    let q = spline_bounds(&a, 1e-9, 1e-6).unwrap();
    let other = spline_bounds(&b, 1e-9, 1e-6).unwrap();
    for (i, (want_min, want_max)) in [
        (197. / 20., 257. / 20.),
        (-2389. / 104., -2091. / 104.),
        (4421. / 130., 1073. / 26.),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(q.min_lo[i] - 1e-12 <= want_min && want_min <= q.min_hi[i] + 1e-12);
        assert!(q.max_lo[i] - 1e-12 <= want_max && want_max <= q.max_hi[i] + 1e-12);
        assert!(q.min_hi[i] - q.min_lo[i] <= 1e-6 && q.max_hi[i] - q.max_lo[i] <= 1e-6);
        assert_eq!(
            [q.min_lo[i], q.min_hi[i], q.max_lo[i], q.max_hi[i]],
            [
                other.min_lo[i],
                other.min_hi[i],
                other.max_lo[i],
                other.max_hi[i]
            ]
        );
    }
    assert_ne!(
        spline_area_bounds(&a, 1e-9, 1e-6).unwrap(),
        spline_area_bounds(&b, 1e-9, 1e-6).unwrap()
    );
    let o = 2f64.powi(30);
    let mut remote = inset(false);
    remote.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(o, 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let f = spline_bounds(&remote, 1e-9, 1e-6).unwrap();
    assert!(f.min_lo[0] <= o + 3. && o + 3. <= f.min_hi[0]);
    assert!(f.max_lo[0] <= o + 8.5 && o + 8.5 <= f.max_hi[0]);
    assert!(f.min_hi[0] - f.min_lo[0] <= 1e-6 && f.max_hi[0] - f.max_lo[0] <= 1e-6);
    let document = serde_json::to_string(&remote).unwrap();
    assert_eq!(
        super::super::migrate::decode_v2_json(&document).unwrap(),
        remote
    );

    let mut gap = inset(false);
    let hole = gap.faces[0].inner_loops[0].clone();
    let first = gap.loops.iter().find(|l| l.id == hole).unwrap().coedges[0].clone();
    let c = gap.coedges.iter_mut().find(|c| c.id == first).unwrap();
    let PCurve2D::Line { end, .. } = &mut c.pcurve else {
        unreachable!()
    };
    end[0] += 2f64.powi(-40);
    let document = serde_json::to_string(&gap).unwrap();
    let gap = super::super::migrate::decode_v2_json(&document).unwrap();
    super::super::validate::validate(&gap, 1e-9).unwrap();
    assert!(
        matches!(spline_bounds(&gap,1e-9,1e-6),Err(BrepV2Error::UnsupportedGeometry{operation:"spline_bounds",reason}) if reason.contains("not exactly closed"))
    );
    a.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(2f64.powi(55), 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    assert!(
        matches!(spline_bounds(&a,1e-9,1e-6),Err(BrepV2Error::UnsupportedGeometry{operation:"spline_bounds",reason}) if reason.contains("precision"))
    );
}

#[test]
fn affine_outer_bounds_distinguish_axis_vertex_touch_and_uncertain_ray() {
    let raw = include_str!("fixtures/affine_quad_cutout_mm.stp");
    let b = super::super::step_io::read_step(raw).unwrap();
    let ring = trims(&b, &b.faces[0]).unwrap();
    let hole = &ring[1];
    assert_eq!(affine_vertex_outside_hole([5., 3.], hole), None);
    assert_eq!(affine_vertex_outside_hole([0., 3.], hole), Some(true));
    assert_eq!(
        affine_vertex_outside_hole([4.5, 1.0f64.next_down()], hole),
        None
    );
    assert_eq!(
        affine_vertex_outside_hole([4.5, 1.0f64.next_up()], hole),
        None
    );
    assert_eq!(
        affine_vertex_outside_hole([4.5, 1. - 2f64.powi(-45)], hole),
        Some(true)
    );
    assert_eq!(
        affine_vertex_outside_hole([4.5, 1. + 2f64.powi(-45)], hole),
        Some(false)
    );
}
