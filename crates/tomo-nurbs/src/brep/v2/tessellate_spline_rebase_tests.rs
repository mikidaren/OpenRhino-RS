//! Public entry-point regressions for precision lost before f32 packing.
use crate::brep::v2::{
    sweep_extrude::create_loft, tessellate::tessellate, validate::validate, BodyId, BrepBodyV2,
    BrepV2Error, Curve3D, Orientation, Surface3D,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::BTreeSet;
use tomo_geom::Vec3;

const A: f64 = 36_028_797_018_963_968.; // 2^55, exactly representable in f64 and f32.
const GEOM_TOL: f64 = 1e-9;
const CHORD_TOL: f64 = 1e-3;
const KNOTS: [f64; 4] = [0., 0., 1., 1.];

fn patch(right_x: f64) -> BrepBodyV2 {
    let sections = [
        NurbsCurve::line(Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.)),
        NurbsCurve::line(Vec3::new(1., 0., 1.), Vec3::new(0., 1., 1.)),
    ];
    let mut body = create_loft(BodyId("display rebase proof".into()), &sections, GEOM_TOL).unwrap();

    // Keep the valid public constructor's topology/trim IDs, but supply a native
    // body-sized exact surface that its small-coordinate authoring gate excludes.
    let lift = |p: Vec3| {
        if p.y == 0. {
            Vec3::new(A, 0., p.z * A)
        } else {
            Vec3::new(right_x, A, p.z * A)
        }
    };
    for vertex in &mut body.vertices {
        vertex.position = lift(vertex.position);
    }
    let mut reversed = BTreeSet::new();
    for edge in &mut body.edges {
        let Curve3D::Line { start, end } = edge.curve else {
            panic!("loft of affine two-point sections must use linear boundaries");
        };
        let (mut start, mut end) = (lift(start), lift(end));
        // Aim both cross-width line bases from small x toward large x.
        // Endpoint extraction is then exact even for lerp = start+(end-start)*t.
        if start.x > end.x {
            std::mem::swap(&mut start, &mut end);
            std::mem::swap(&mut edge.start, &mut edge.end);
            reversed.insert(edge.id.clone());
        }
        edge.curve = Curve3D::Line { start, end };
    }
    for coedge in &mut body.coedges {
        if reversed.contains(&coedge.edge) {
            coedge.orientation = match coedge.orientation {
                Orientation::Forward => Orientation::Reversed,
                Orientation::Reversed => Orientation::Forward,
            };
        }
    }
    let controls = [
        Vec3::new(A, 0., 0.),
        Vec3::new(A, 0., A),
        Vec3::new(right_x, A, 0.),
        Vec3::new(right_x, A, A),
    ]
    .map(|p| ControlPoint::new(p, 1.))
    .to_vec();
    body.faces[0].surface = Surface3D::NurbsSurface {
        surface: NurbsSurface::new(1, 1, KNOTS.to_vec(), KNOTS.to_vec(), 2, 2, controls).unwrap(),
    };
    validate(&body, GEOM_TOL).expect("regular YZ projection, with exact natural boundaries");
    body
}

#[test]
fn spline_display_refuses_a_lost_control_rebase_residual() {
    assert_eq!(1. - A, -A);
    assert_eq!(A + (1. - A), 0.);
    let model = patch(1.);
    let display = tessellate(&model, CHORD_TOL);
    assert!(
        matches!(&display, Err(BrepV2Error::UnsupportedDegeneracy { operation: "tessellate", reason }) if reason == "spline control rebasing exceeds chord tolerance budget"),
        "display must refuse the lost 1 m rebasing residual, not certify the altered mesh; \
         exact center is 1/(2√2) m from the erroneous plane x+y=A; result={display:?}"
    );
}

#[test]
fn spline_display_preserves_exact_rebase_at_the_same_scale() {
    let model = patch(0.);
    let display = tessellate(&model, CHORD_TOL).expect("all control rebasing residuals are zero");
    assert_eq!(display.mesh.indices.len(), 6);
    assert_eq!(display.mesh.positions.len(), 4);
    assert_eq!(display.edge_segment_ids.len(), 4);
    assert!(display
        .mesh
        .positions
        .iter()
        .all(|p| f64::from(p[0]) == A - f64::from(p[1])));
    assert!(display.mesh.positions.contains(&[0., A as f32, A as f32]));
}
