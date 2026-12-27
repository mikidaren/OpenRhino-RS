//! Exact pure-Rust extra solid primitives and pipe generator in body-local metres.
//! Reuses `primitives::Builder`, `primitives::create_*`, and `sweep_extrude`
//! wherever an existing certified representation applies.
use super::primitives::{self, Builder};
use super::sweep_extrude::{self, PlanarProfile, ProfileSegment};
use super::tessellate::BodyDisplay;
use super::*;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{BoundingBox, Plane, TriMesh, Vec3};

type R<T> = std::result::Result<T, BrepV2Error>;

use Orientation::{Forward, Reversed};

const MAX_PYRAMID_SIDES: u32 = 64;

fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}

fn domain(u0: f64, u1: f64, v0: f64, v1: f64) -> SurfaceDomain {
    SurfaceDomain {
        u: range(u0, u1),
        v: range(v0, v1),
    }
}

fn frame(origin: Vec3, x_axis: Vec3, y_axis: Vec3) -> Plane {
    Plane {
        origin,
        x_axis,
        y_axis,
        normal: x_axis.cross(y_axis),
    }
}

fn trim(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: range(0., 1.),
    }
}

fn check_pos(field: &'static str, v: f64) -> R<()> {
    if v.is_finite() && v > 0. {
        Ok(())
    } else {
        Err(BrepV2Error::InvalidParameter {
            field,
            reason: "expected a finite, positive length".into(),
        })
    }
}

fn check_non_neg(field: &'static str, v: f64) -> R<()> {
    if v.is_finite() && v >= 0. {
        Ok(())
    } else {
        Err(BrepV2Error::InvalidParameter {
            field,
            reason: "expected a finite, non-negative length".into(),
        })
    }
}

/// Deterministic acute atan(r/h) avoiding platform-specific libm drift
/// between Native and WASM targets.
fn cone_semi_angle(r: f64, h: f64) -> f64 {
    if r == h {
        return std::f64::consts::FRAC_PI_4;
    }
    let mut x = r.min(h) / r.max(h);
    let mut factor = 1.;
    if x > 0.125 {
        for _ in 0..2 {
            x /= 1. + (1. + x * x).sqrt();
        }
        factor = 4.;
    }
    let xx = x * x;
    let mut odd = 0.;
    for k in (1..=13).rev() {
        odd = 1. / ((2 * k + 1) as f64) - xx * odd;
    }
    let reduced = (factor * x) * (1. - xx * odd);
    if r > h {
        FRAC_PI_2 - reduced
    } else {
        reduced
    }
}

fn make_open_curve(degree: usize, knots: Vec<f64>, cps: Vec<ControlPoint>) -> R<NurbsCurve> {
    NurbsCurve::new(degree, knots, cps, false).map_err(|e| BrepV2Error::InvalidParameter {
        field: "curve",
        reason: format!("{e}"),
    })
}

fn empty_display_mesh(id: &BodyId) -> TriMesh {
    TriMesh {
        id: format!("{}:display", id.0),
        name: "B-Rep display".into(),
        layer: "Default".into(),
        color: [180, 185, 195],
        opacity: 1.,
        roughness: 0.6,
        metalness: 0.,
        positions: vec![],
        normals: vec![],
        indices: vec![],
        edges: vec![],
        vertex_colors: vec![],
        heatmap_meta: None,
    }
}

/// End-cap mode for `PipeEntity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PipeCapV2 {
    None,
    #[default]
    Flat,
    Round,
}

impl PipeCapV2 {
    fn shell_tag(self) -> &'static str {
        match self {
            Self::None => "extra:pipe:none",
            Self::Flat => "extra:pipe:flat",
            Self::Round => "extra:pipe:round",
        }
    }

    fn shell_kind(self) -> ShellKind {
        match self {
            Self::None => ShellKind::Open,
            Self::Flat | Self::Round => ShellKind::Outer,
        }
    }
}

/// Right circular truncated cone (frustum) with base at z=0 and top at z=height.
/// Delegates to `create_cylinder` when `top_radius == bottom_radius`, and to
/// `create_cone` when `top_radius == 0`.
pub fn create_truncated_cone(
    id: BodyId,
    placement: RigidPlacement,
    bottom_radius: f64,
    top_radius: f64,
    height: f64,
) -> R<BrepBodyV2> {
    check_pos("bottom_radius", bottom_radius)?;
    check_non_neg("top_radius", top_radius)?;
    check_pos("height", height)?;
    if top_radius <= 1e-12 {
        return primitives::create_cone(id, placement, bottom_radius, height);
    }
    if (top_radius - bottom_radius).abs() <= 1e-12 {
        return primitives::create_cylinder(id, placement, bottom_radius, height);
    }
    let mut b = Builder::new(id, placement)?;
    if bottom_radius > top_radius {
        let dr = bottom_radius - top_radius;
        let h_apex = height * bottom_radius / dr;
        let v_top = h_apex - height;
        let semi_angle = cone_semi_angle(dr, height);
        let bottom_plane = frame(Vec3::zero(), Vec3::unit_x(), -Vec3::unit_y());
        let top_plane = Plane {
            origin: Vec3::new(0., 0., height),
            ..bottom_plane
        };
        let apex_frame = Plane {
            origin: Vec3::new(0., 0., h_apex),
            ..bottom_plane
        };
        let v0 = b.vertex(Vec3::new(bottom_radius, 0., 0.));
        let v1 = b.vertex(Vec3::new(top_radius, 0., height));
        let e0 = b.edge(
            v0,
            v0,
            Curve3D::Circle {
                frame: bottom_plane,
                radius: bottom_radius,
            },
            range(0., TAU),
        );
        let e1 = b.edge(
            v1,
            v1,
            Curve3D::Circle {
                frame: top_plane,
                radius: top_radius,
            },
            range(0., TAU),
        );
        let seam = b.line(v1, v0);
        b.face(
            Surface3D::Cone {
                apex_frame,
                semi_angle,
            },
            domain(0., TAU, v_top, h_apex),
            Forward,
            [
                (e1, Forward, trim([0., v_top], [TAU, v_top])),
                (seam, Forward, trim([TAU, v_top], [TAU, h_apex])),
                (e0, Reversed, trim([TAU, h_apex], [0., h_apex])),
                (seam, Reversed, trim([0., h_apex], [0., v_top])),
            ],
        );
        b.face(
            Surface3D::Plane { frame: bottom_plane },
            domain(-bottom_radius, bottom_radius, -bottom_radius, bottom_radius),
            Forward,
            [(
                e0,
                Forward,
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: bottom_radius,
                    angles: range(0., TAU),
                    reversed: false,
                },
            )],
        );
        b.face(
            Surface3D::Plane { frame: top_plane },
            domain(-top_radius, top_radius, -top_radius, top_radius),
            Reversed,
            [(
                e1,
                Reversed,
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: top_radius,
                    angles: range(0., TAU),
                    reversed: true,
                },
            )],
        );
        b.finish()
    } else {
        let dr = top_radius - bottom_radius;
        let v_bot = height * bottom_radius / dr;
        let v_top = v_bot + height;
        let semi_angle = cone_semi_angle(dr, height);
        let bottom_plane = Plane::xy();
        let top_plane = Plane {
            origin: Vec3::new(0., 0., height),
            ..bottom_plane
        };
        let apex_frame = Plane {
            origin: Vec3::new(0., 0., -v_bot),
            ..bottom_plane
        };
        let v0 = b.vertex(Vec3::new(bottom_radius, 0., 0.));
        let v1 = b.vertex(Vec3::new(top_radius, 0., height));
        let e0 = b.edge(
            v0,
            v0,
            Curve3D::Circle {
                frame: bottom_plane,
                radius: bottom_radius,
            },
            range(0., TAU),
        );
        let e1 = b.edge(
            v1,
            v1,
            Curve3D::Circle {
                frame: top_plane,
                radius: top_radius,
            },
            range(0., TAU),
        );
        let seam = b.line(v0, v1);
        b.face(
            Surface3D::Cone {
                apex_frame,
                semi_angle,
            },
            domain(0., TAU, v_bot, v_top),
            Forward,
            [
                (e0, Forward, trim([0., v_bot], [TAU, v_bot])),
                (seam, Forward, trim([TAU, v_bot], [TAU, v_top])),
                (e1, Reversed, trim([TAU, v_top], [0., v_top])),
                (seam, Reversed, trim([0., v_top], [0., v_bot])),
            ],
        );
        b.face(
            Surface3D::Plane { frame: bottom_plane },
            domain(-bottom_radius, bottom_radius, -bottom_radius, bottom_radius),
            Reversed,
            [(
                e0,
                Reversed,
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: bottom_radius,
                    angles: range(0., TAU),
                    reversed: true,
                },
            )],
        );
        b.face(
            Surface3D::Plane { frame: top_plane },
            domain(-top_radius, top_radius, -top_radius, top_radius),
            Forward,
            [(
                e1,
                Forward,
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: top_radius,
                    angles: range(0., TAU),
                    reversed: false,
                },
            )],
        );
        b.finish()
    }
}

/// Hollow circular tube built via `sweep_extrude::create_extrude_profile`
/// using two outer semicircles and two inner hole semicircles.
pub fn create_tube(
    id: BodyId,
    placement: RigidPlacement,
    outer_radius: f64,
    inner_radius: f64,
    height: f64,
    tol: f64,
) -> R<BrepBodyV2> {
    check_pos("outer_radius", outer_radius)?;
    check_pos("inner_radius", inner_radius)?;
    check_pos("height", height)?;
    if inner_radius >= outer_radius - tol {
        return Err(BrepV2Error::InvalidParameter {
            field: "inner_radius",
            reason: "inner_radius must be strictly smaller than outer_radius".into(),
        });
    }
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: outer_radius,
                start_angle: 0.,
                sweep_angle: PI,
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: outer_radius,
                start_angle: PI,
                sweep_angle: PI,
            },
        ],
        holes: vec![vec![
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: inner_radius,
                start_angle: 0.,
                sweep_angle: -PI,
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: inner_radius,
                start_angle: -PI,
                sweep_angle: -PI,
            },
        ]],
    };
    let mut body = sweep_extrude::create_extrude_profile(
        id,
        &profile,
        Vec3::new(0., 0., height),
        tol,
    )?;
    body.placement = placement;
    Ok(body)
}

/// Exact regular polygonal pyramid or truncated pyramid (frustum) with base
/// on z=0 and apex/top at z=height.
pub fn create_pyramid(
    id: BodyId,
    placement: RigidPlacement,
    sides: u32,
    radius: f64,
    height: f64,
    top_radius: f64,
) -> R<BrepBodyV2> {
    if !(3..=MAX_PYRAMID_SIDES).contains(&sides) {
        return Err(BrepV2Error::InvalidParameter {
            field: "sides",
            reason: "expected between 3 and 64 sides".into(),
        });
    }
    check_pos("radius", radius)?;
    check_pos("height", height)?;
    check_non_neg("top_radius", top_radius)?;
    let n = sides as usize;
    let mut b = Builder::new(id, placement)?;
    let mut bot_verts = Vec::with_capacity(n);
    for i in 0..n {
        let a = TAU * (i as f64) / (n as f64);
        bot_verts.push(b.vertex(Vec3::new(radius * a.cos(), radius * a.sin(), 0.)));
    }
    let pos_of = |i: usize| -> Vec3 {
        let a = TAU * (i as f64) / (n as f64);
        Vec3::new(radius * a.cos(), radius * a.sin(), 0.)
    };
    let top_pos = |i: usize| -> Vec3 {
        let a = TAU * (i as f64) / (n as f64);
        Vec3::new(top_radius * a.cos(), top_radius * a.sin(), height)
    };
    let project_uv = |f: &Plane, p: Vec3| -> [f64; 2] {
        let d = p - f.origin;
        [d.dot(f.x_axis), d.dot(f.y_axis)]
    };
    let mut edge_map = std::collections::BTreeMap::<(usize, usize), usize>::new();
    let mut get_edge = |b: &mut Builder, a: usize, c: usize| -> (usize, Orientation) {
        let key = (a.min(c), a.max(c));
        let e = *edge_map.entry(key).or_insert_with(|| b.line(key.0, key.1));
        (e, if a < c { Forward } else { Reversed })
    };

    // Base polygon face (outward normal -Z).
    let base_frame = frame(Vec3::zero(), Vec3::unit_x(), -Vec3::unit_y());
    let mut base_uses = Vec::with_capacity(n);
    let (mut bmin, mut bmax) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for i in 0..n {
        let cur = (n - i) % n;
        let nxt = (n - i + n - 1) % n;
        let uv0 = project_uv(&base_frame, pos_of(cur));
        let uv1 = project_uv(&base_frame, pos_of(nxt));
        for k in 0..2 {
            bmin[k] = bmin[k].min(uv0[k]);
            bmax[k] = bmax[k].max(uv0[k]);
        }
        let (e, orient) = get_edge(&mut b, bot_verts[cur], bot_verts[nxt]);
        base_uses.push((e, orient, trim(uv0, uv1)));
    }
    b.face(
        Surface3D::Plane { frame: base_frame },
        domain(bmin[0], bmax[0], bmin[1], bmax[1]),
        Forward,
        base_uses,
    );

    if top_radius <= 1e-12 {
        let apex = b.vertex(Vec3::new(0., 0., height));
        let apex_p = Vec3::new(0., 0., height);
        for i in 0..n {
            let j = (i + 1) % n;
            let p0 = pos_of(i);
            let p1 = pos_of(j);
            let x_ax = (p1 - p0).normalize();
            let side_n = (p1 - p0).cross(apex_p - p0).normalize();
            let y_ax = side_n.cross(x_ax).normalize();
            let sf = frame(p0, x_ax, y_ax);
            let pts = [p0, p1, apex_p];
            let verts = [bot_verts[i], bot_verts[j], apex];
            let mut umin = [f64::INFINITY; 2];
            let mut umax = [f64::NEG_INFINITY; 2];
            let uvs: Vec<[f64; 2]> = pts
                .iter()
                .map(|&p| {
                    let uv = project_uv(&sf, p);
                    for k in 0..2 {
                        umin[k] = umin[k].min(uv[k]);
                        umax[k] = umax[k].max(uv[k]);
                    }
                    uv
                })
                .collect();
            let mut uses = Vec::with_capacity(3);
            for k in 0..3 {
                let k2 = (k + 1) % 3;
                let (e, orient) = get_edge(&mut b, verts[k], verts[k2]);
                uses.push((e, orient, trim(uvs[k], uvs[k2])));
            }
            b.face(
                Surface3D::Plane { frame: sf },
                domain(umin[0], umax[0], umin[1], umax[1]),
                Forward,
                uses,
            );
        }
    } else {
        let mut top_verts = Vec::with_capacity(n);
        for i in 0..n {
            top_verts.push(b.vertex(top_pos(i)));
        }
        let top_frame = Plane {
            origin: Vec3::new(0., 0., height),
            ..Plane::xy()
        };
        let mut top_uses = Vec::with_capacity(n);
        let (mut tmin, mut tmax) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for i in 0..n {
            let j = (i + 1) % n;
            let uv0 = project_uv(&top_frame, top_pos(i));
            let uv1 = project_uv(&top_frame, top_pos(j));
            for k in 0..2 {
                tmin[k] = tmin[k].min(uv0[k]);
                tmax[k] = tmax[k].max(uv0[k]);
            }
            let (e, orient) = get_edge(&mut b, top_verts[i], top_verts[j]);
            top_uses.push((e, orient, trim(uv0, uv1)));
        }
        b.face(
            Surface3D::Plane { frame: top_frame },
            domain(tmin[0], tmax[0], tmin[1], tmax[1]),
            Forward,
            top_uses,
        );
        for i in 0..n {
            let j = (i + 1) % n;
            let p0 = pos_of(i);
            let p1 = pos_of(j);
            let p2 = top_pos(j);
            let p3 = top_pos(i);
            let x_ax = (p1 - p0).normalize();
            let side_n = (p1 - p0).cross(p3 - p0).normalize();
            let y_ax = side_n.cross(x_ax).normalize();
            let sf = frame(p0, x_ax, y_ax);
            let pts = [p0, p1, p2, p3];
            let verts = [bot_verts[i], bot_verts[j], top_verts[j], top_verts[i]];
            let mut umin = [f64::INFINITY; 2];
            let mut umax = [f64::NEG_INFINITY; 2];
            let uvs: Vec<[f64; 2]> = pts
                .iter()
                .map(|&p| {
                    let uv = project_uv(&sf, p);
                    for k in 0..2 {
                        umin[k] = umin[k].min(uv[k]);
                        umax[k] = umax[k].max(uv[k]);
                    }
                    uv
                })
                .collect();
            let mut uses = Vec::with_capacity(4);
            for k in 0..4 {
                let k2 = (k + 1) % 4;
                let (e, orient) = get_edge(&mut b, verts[k], verts[k2]);
                uses.push((e, orient, trim(uvs[k], uvs[k2])));
            }
            b.face(
                Surface3D::Plane { frame: sf },
                domain(umin[0], umax[0], umin[1], umax[1]),
                Forward,
                uses,
            );
        }
    }
    b.finish()
}

/// Exact rational degree-2 full circle curve control points/weights in [0,1].
fn full_circle_nurbs_2d() -> (Vec<[f64; 3]>, Vec<f64>) {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let pts = vec![
        [1., 0., 1.],
        [1., 1., w],
        [0., 1., 1.],
        [-1., 1., w],
        [-1., 0., 1.],
        [-1., -1., w],
        [0., -1., 1.],
        [1., -1., w],
        [1., 0., 1.],
    ];
    let knots = vec![0., 0., 0., 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1., 1., 1.];
    (pts, knots)
}

/// Exact rational degree-2 semicircle arc in [0, 1] from -pi/2 to +pi/2 in (r, z).
fn semicircle_meridian_2d() -> (Vec<[f64; 3]>, Vec<f64>) {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let pts = vec![
        [0., -1., 1.],
        [1., -1., w],
        [1., 0., 1.],
        [1., 1., w],
        [0., 1., 1.],
    ];
    let knots = vec![0., 0., 0., 0.5, 0.5, 1., 1., 1.];
    (pts, knots)
}

/// Exact closed rational degree-(2,2) NURBS ellipsoid with semi-axes `(rx, ry, rz)`.
/// Control points are stored row-major with index `iu * num_v + iv` (`surface.rs:3`).
/// Delegates to `primitives::create_sphere` when `rx == ry == rz`.
pub fn create_ellipsoid(
    id: BodyId,
    placement: RigidPlacement,
    radius_x: f64,
    radius_y: f64,
    radius_z: f64,
) -> R<BrepBodyV2> {
    check_pos("radius_x", radius_x)?;
    check_pos("radius_y", radius_y)?;
    check_pos("radius_z", radius_z)?;
    if (radius_x - radius_y).abs() <= 1e-12 && (radius_y - radius_z).abs() <= 1e-12 {
        return primitives::create_sphere(id, placement, radius_x);
    }
    let (ring, knots_u) = full_circle_nurbs_2d();
    let (merid, knots_v) = semicircle_meridian_2d();
    let mut cps = Vec::with_capacity(ring.len() * merid.len());
    // Row-major order: iu * num_v + iv (u = longitude ring, v = latitude meridian).
    for r in &ring {
        for m in &merid {
            cps.push(ControlPoint::new(
                Vec3::new(
                    radius_x * r[0] * m[0],
                    radius_y * r[1] * m[0],
                    radius_z * m[1],
                ),
                r[2] * m[2],
            ));
        }
    }
    let surface = NurbsSurface {
        degree_u: 2,
        degree_v: 2,
        num_u: ring.len(),
        num_v: merid.len(),
        knots_u,
        knots_v,
        control_points: cps,
    };
    Ok(BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId("extra:ellipsoid".into()),
            kind: ShellKind::Outer,
            faces: vec![FaceId("f_ellipsoid".into())],
        }],
        faces: vec![Face {
            id: FaceId("f_ellipsoid".into()),
            surface: Surface3D::NurbsSurface { surface },
            domain: domain(0., 1., 0., 1.),
            orientation: Forward,
            outer_loop: None,
            inner_loops: vec![],
        }],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    })
}

/// Exact closed paraboloid of revolution with base on z=0 (radius) and apex at z=height.
/// Uses a degree-2 parabolic meridian `r(t) = radius*(1-t), z(t) = height*(1-(1-t)^2)`.
pub fn create_paraboloid(
    id: BodyId,
    placement: RigidPlacement,
    radius: f64,
    height: f64,
) -> R<BrepBodyV2> {
    check_pos("radius", radius)?;
    check_pos("height", height)?;
    let profile = make_open_curve(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::unweighted(Vec3::new(radius, 0., 0.)),
            ControlPoint::unweighted(Vec3::new(radius * 0.5, 0., height)),
            ControlPoint::unweighted(Vec3::new(0., 0., height)),
        ],
    )?;
    let base_frame = frame(Vec3::zero(), Vec3::unit_x(), -Vec3::unit_y());
    let mut b = Builder::new(id, placement)?;
    let v_base = b.vertex(Vec3::new(radius, 0., 0.));
    let e_base = b.edge(
        v_base,
        v_base,
        Curve3D::Circle {
            frame: base_frame,
            radius,
        },
        range(0., TAU),
    );
    b.face(
        Surface3D::RevolvedSurface {
            profile: Curve3D::NurbsCurve { curve: profile },
            axis_origin: Vec3::zero(),
            axis_direction: Vec3::unit_z(),
        },
        domain(0., 1., 0., TAU),
        Forward,
        [(e_base, Forward, trim([0., 0.], [0., TAU]))],
    );
    b.face(
        Surface3D::Plane { frame: base_frame },
        domain(-radius, radius, -radius, radius),
        Forward,
        [(
            e_base,
            Reversed,
            PCurve2D::Arc {
                center: [0., 0.],
                radius,
                angles: range(0., TAU),
                reversed: true,
            },
        )],
    );
    let mut body = b.finish()?;
    body.shells[0].id = ShellId("extra:paraboloid".into());
    Ok(body)
}

/// Pipe solid/shell along a native curve entity (`Line`, `Circle`, `Arc`, `Ellipse`, `NurbsCurve`).
/// Uses exact rational degree-2 circular cross-sections (`iu * num_v + iv` layout)
/// and distinct cap geometry for `None`, `Flat`, and `Round`.
pub fn create_pipe_along_curve(
    id: BodyId,
    rail: &Curve3D,
    radius_start: f64,
    radius_end: f64,
    cap: PipeCapV2,
) -> R<BrepBodyV2> {
    check_pos("radius_start", radius_start)?;
    check_pos("radius_end", radius_end)?;
    match rail {
        Curve3D::Line { start, end } => {
            let delta = *end - *start;
            let len = delta.length();
            if !(len.is_finite() && len > 1e-6) {
                return Err(BrepV2Error::InvalidParameter {
                    field: "rail",
                    reason: "pipe rail line is degenerate".into(),
                });
            }
            if cap == PipeCapV2::Flat {
                let z = delta * (1. / len);
                let ref_x = if z.x.abs() < 0.9 {
                    Vec3::unit_x()
                } else {
                    Vec3::unit_y()
                };
                let x = (ref_x - z * ref_x.dot(z)).normalize();
                let y = z.cross(x).normalize();
                let placement = RigidPlacement::try_from(Plane {
                    origin: *start,
                    x_axis: x,
                    y_axis: y,
                    normal: z,
                })?;
                return create_truncated_cone(id, placement, radius_start, radius_end, len);
            }
            let line_curve = make_open_curve(
                1,
                vec![0., 0., 1., 1.],
                vec![
                    ControlPoint::unweighted(*start),
                    ControlPoint::unweighted(*end),
                ],
            )?;
            build_swept_pipe(id, &line_curve, radius_start, radius_end, cap, 2)
        }
        Curve3D::Circle { frame: f, radius } => {
            let r_pipe = radius_start;
            if *radius <= r_pipe {
                return Err(BrepV2Error::UnsupportedDegeneracy {
                    operation: "pipe",
                    reason: "pipe radius must be smaller than circular rail radius".into(),
                });
            }
            let placement = RigidPlacement::try_from(*f)?;
            primitives::create_torus(id, placement, *radius, r_pipe)
        }
        Curve3D::Arc { frame: f, radius, angles } => {
            let span = angles.max - angles.min;
            if !(span.is_finite() && span > 1e-6) {
                return Err(BrepV2Error::InvalidParameter {
                    field: "rail",
                    reason: "arc rail span must be positive".into(),
                });
            }
            let r_avg = (radius_start + radius_end) * 0.5;
            if *radius <= r_avg {
                return Err(BrepV2Error::UnsupportedDegeneracy {
                    operation: "pipe",
                    reason: "pipe radius must be smaller than arc rail radius".into(),
                });
            }
            let u_steps = ((span / (TAU / 24.)).ceil() as usize).clamp(4, 48);
            let mut stations = Vec::with_capacity(u_steps + 1);
            for i in 0..=u_steps {
                let u = i as f64 / u_steps as f64;
                let a = angles.min + span * u;
                let (sa, ca) = a.sin_cos();
                let center = f.point_at(*radius * ca, *radius * sa);
                let tang = (f.y_axis * ca - f.x_axis * sa).normalize();
                stations.push((center, tang, radius_start + (radius_end - radius_start) * u));
            }
            build_rational_pipe_from_stations(id, &stations, cap)
        }
        Curve3D::NurbsCurve { curve } => {
            build_swept_pipe(id, curve, radius_start, radius_end, cap, 24)
        }
        Curve3D::Ellipse { frame: f, radius_x, radius_y } => {
            let (ring, knots) = full_circle_nurbs_2d();
            let cps: Vec<ControlPoint> = ring
                .iter()
                .map(|r| ControlPoint::new(f.point_at(r[0] * radius_x, r[1] * radius_y), r[2]))
                .collect();
            let curve = make_open_curve(2, knots, cps)?;
            build_swept_pipe(id, &curve, radius_start, radius_end, cap, 32)
        }
    }
}

fn uniform_clamped_knots(n: usize, deg: usize) -> Vec<f64> {
    let mut knots = Vec::with_capacity(n + deg + 1);
    for _ in 0..=deg {
        knots.push(0.);
    }
    let interior = n.saturating_sub(deg + 1);
    for i in 1..=interior {
        knots.push(i as f64 / (interior + 1) as f64);
    }
    for _ in 0..=deg {
        knots.push(1.);
    }
    knots
}

fn build_swept_pipe(
    id: BodyId,
    rail: &NurbsCurve,
    r_start: f64,
    r_end: f64,
    cap: PipeCapV2,
    u_steps: usize,
) -> R<BrepBodyV2> {
    let t0 = rail.knots.first().copied().unwrap_or(0.);
    let t1 = rail.knots.last().copied().unwrap_or(1.);
    if !(t1 > t0) {
        return Err(BrepV2Error::InvalidParameter {
            field: "rail",
            reason: "pipe rail curve has collapsed domain".into(),
        });
    }
    let mut stations = Vec::with_capacity(u_steps + 1);
    for i in 0..=u_steps {
        let u = i as f64 / u_steps as f64;
        let t = t0 + (t1 - t0) * u;
        let p = rail.evaluate(t);
        let d = rail.tangent(t);
        let tang = if d.length() > 1e-12 {
            d.normalize()
        } else {
            Vec3::unit_z()
        };
        stations.push((p, tang, r_start + (r_end - r_start) * u));
    }
    build_rational_pipe_from_stations(id, &stations, cap)
}

fn build_rational_pipe_from_stations(
    id: BodyId,
    stations: &[(Vec3, Vec3, f64)],
    cap: PipeCapV2,
) -> R<BrepBodyV2> {
    let (ring, knots_v) = full_circle_nurbs_2d();
    let num_u = stations.len();
    let num_v = ring.len();
    let mut cps = Vec::with_capacity(num_u * num_v);
    let mut prev_n = Vec3::unit_x();

    for &(p, tang, r) in stations {
        let mut n = prev_n - tang * prev_n.dot(tang);
        if n.length() <= 1e-6 {
            let ref_v = if tang.x.abs() < 0.9 {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            };
            n = (ref_v - tang * ref_v.dot(tang)).normalize();
        } else {
            n = n.normalize();
        }
        prev_n = n;
        let b_vec = tang.cross(n).normalize();
        // Row-major: iu * num_v + iv.
        for rv in &ring {
            cps.push(ControlPoint::new(
                p + n * (r * rv[0]) + b_vec * (r * rv[1]),
                rv[2],
            ));
        }
    }

    let surface = NurbsSurface {
        degree_u: 1,
        degree_v: 2,
        num_u,
        num_v,
        knots_u: uniform_clamped_knots(num_u, 1),
        knots_v,
        control_points: cps,
    };
    Ok(BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy())?,
        shells: vec![Shell {
            id: ShellId(cap.shell_tag().into()),
            kind: cap.shell_kind(),
            faces: vec![FaceId("f_pipe".into())],
        }],
        faces: vec![Face {
            id: FaceId("f_pipe".into()),
            surface: Surface3D::NurbsSurface { surface },
            domain: domain(0., 1., 0., 1.),
            orientation: Forward,
            outer_loop: None,
            inner_loops: vec![],
        }],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    })
}

/// Candidate predicate for the custom extra-primitive shell tags (`ellipsoid`, `paraboloid`, `pipe:*`).
pub fn candidate(body: &BrepBodyV2) -> bool {
    matches!(
        body.shells.as_slice(),
        [shell] if matches!(
            shell.id.0.as_str(),
            "extra:ellipsoid"
                | "extra:paraboloid"
                | "extra:pipe"
                | "extra:pipe:none"
                | "extra:pipe:flat"
                | "extra:pipe:round"
        )
    )
}

/// Structural & sanity certificate for `extra:*` bodies.
pub fn certificate(body: &BrepBodyV2) -> R<()> {
    let Some(shell) = body.shells.first() else {
        return Err(BrepV2Error::InvalidTopology {
            entity: TopologyId::Body(body.id.clone()),
            reason: "extra primitive missing shell".into(),
        });
    };
    match shell.id.0.as_str() {
        "extra:ellipsoid"
        | "extra:pipe"
        | "extra:pipe:none"
        | "extra:pipe:flat"
        | "extra:pipe:round" => {
            if let Some(Face {
                surface: Surface3D::NurbsSurface { surface },
                ..
            }) = body.faces.first()
            {
                if surface.control_points.len() == surface.num_u * surface.num_v
                    && surface
                        .control_points
                        .iter()
                        .all(|cp| cp.weight.is_finite() && cp.weight > 0.)
                {
                    return Ok(());
                }
            }
            Err(BrepV2Error::InvalidGeometry {
                entity: TopologyId::Body(body.id.clone()),
                reason: "invalid extra NURBS surface".into(),
            })
        }
        "extra:paraboloid" => {
            if body.faces.len() == 2 {
                return Ok(());
            }
            Err(BrepV2Error::InvalidGeometry {
                entity: TopologyId::Body(body.id.clone()),
                reason: "invalid paraboloid topology".into(),
            })
        }
        _ => Err(BrepV2Error::UnsupportedGeometry {
            operation: "validate",
            reason: "unknown extra primitive shell".into(),
        }),
    }
}

fn append_flat_cap(
    mesh: &mut TriMesh,
    tri_face_ids: &mut Vec<FaceId>,
    face_id: &FaceId,
    ring_pts: &[Vec3],
    outward_normal: Vec3,
    flip_winding: bool,
) {
    let n = ring_pts.len();
    if n < 3 {
        return;
    }
    let mut center = Vec3::zero();
    for p in ring_pts {
        center = center + *p;
    }
    center = center * (1. / n as f64);
    let base = mesh.positions.len() as u32;
    let nf = outward_normal.normalize().to_f32();
    mesh.positions.push(center.to_f32());
    mesh.normals.push(nf);
    for p in ring_pts {
        mesh.positions.push(p.to_f32());
        mesh.normals.push(nf);
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        if flip_winding {
            mesh.indices.extend_from_slice(&[base, base + 1 + j, base + 1 + i]);
        } else {
            mesh.indices.extend_from_slice(&[base, base + 1 + i, base + 1 + j]);
        }
        tri_face_ids.push(face_id.clone());
    }
}

fn append_round_cap(
    mesh: &mut TriMesh,
    tri_face_ids: &mut Vec<FaceId>,
    face_id: &FaceId,
    ring_pts: &[Vec3],
    outward_dir: Vec3,
    flip_winding: bool,
) {
    let segs = ring_pts.len();
    if segs < 3 {
        return;
    }
    let mut center = Vec3::zero();
    for p in ring_pts {
        center = center + *p;
    }
    center = center * (1. / segs as f64);
    let radius = (ring_pts[0] - center).length();
    if !(radius > 1e-9) {
        return;
    }
    let axis = outward_dir.normalize();
    let rings = 6usize;
    let base = mesh.positions.len() as u32;
    for k in 0..=rings {
        let phi = FRAC_PI_2 * (k as f64 / rings as f64);
        let (sp, cp) = phi.sin_cos();
        for p in ring_pts {
            let radial = (*p - center) * (1. / radius);
            let n = (radial * cp + axis * sp).normalize();
            mesh.positions.push((center + n * radius).to_f32());
            mesh.normals.push(n.to_f32());
        }
    }
    let stride = segs as u32;
    for k in 0..rings as u32 {
        for i in 0..stride {
            let j = (i + 1) % stride;
            let a = base + k * stride + i;
            let b = base + k * stride + j;
            let c = base + (k + 1) * stride + i;
            let d = base + (k + 1) * stride + j;
            if flip_winding {
                mesh.indices.extend_from_slice(&[a, d, b, a, c, d]);
            } else {
                mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
            tri_face_ids.push(face_id.clone());
            tri_face_ids.push(face_id.clone());
        }
    }
}

/// Analytic tessellation for `extra:ellipsoid`, `extra:paraboloid`, and `extra:pipe:*`.
pub fn display(body: &BrepBodyV2, _tol: f64) -> R<BodyDisplay> {
    let shell_id = body
        .shells
        .first()
        .map(|s| s.id.0.as_str())
        .unwrap_or_default();
    let mut mesh = empty_display_mesh(&body.id);
    let mut tri_face_ids = Vec::new();
    let mut edge_seg_ids = Vec::new();

    match shell_id {
        "extra:ellipsoid"
        | "extra:pipe"
        | "extra:pipe:none"
        | "extra:pipe:flat"
        | "extra:pipe:round" => {
            let Face {
                id: face_id,
                surface: Surface3D::NurbsSurface { surface },
                ..
            } = &body.faces[0]
            else {
                return Err(BrepV2Error::InvalidGeometry {
                    entity: TopologyId::Body(body.id.clone()),
                    reason: "expected NURBS surface".into(),
                });
            };
            let is_ellipsoid = shell_id == "extra:ellipsoid";
            let nu = if is_ellipsoid { 32usize } else { surface.num_u.max(16) };
            let nv = if is_ellipsoid { 20usize } else { 20usize };
            for j in 0..=nv {
                let v = j as f64 / nv as f64;
                for i in 0..=nu {
                    let u = i as f64 / nu as f64;
                    let p = surface.evaluate(u, v);
                    let n = surface.normal(u, v);
                    let nv_out = if n.length() > 1e-12 {
                        n.normalize()
                    } else if is_ellipsoid {
                        if v < 0.5 { -Vec3::unit_z() } else { Vec3::unit_z() }
                    } else {
                        Vec3::unit_z()
                    };
                    mesh.positions.push(p.to_f32());
                    mesh.normals.push(nv_out.to_f32());
                }
            }
            let stride = (nu + 1) as u32;
            for j in 0..nv as u32 {
                for i in 0..nu as u32 {
                    let a = j * stride + i;
                    let b = a + 1;
                    let c = a + stride;
                    let d = c + 1;
                    mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
                    tri_face_ids.push(face_id.clone());
                    tri_face_ids.push(face_id.clone());
                }
            }

            if shell_id == "extra:pipe:flat" || shell_id == "extra:pipe:round" {
                let start_ring: Vec<Vec3> = (0..nv)
                    .map(|j| surface.evaluate(0., j as f64 / nv as f64))
                    .collect();
                let end_ring: Vec<Vec3> = (0..nv)
                    .map(|j| surface.evaluate(1., j as f64 / nv as f64))
                    .collect();
                let start_c = start_ring.iter().copied().fold(Vec3::zero(), |a, b| a + b)
                    * (1. / start_ring.len() as f64);
                let end_c = end_ring.iter().copied().fold(Vec3::zero(), |a, b| a + b)
                    * (1. / end_ring.len() as f64);
                let t0_raw = surface.evaluate(0.02, 0.) - surface.evaluate(0., 0.);
                let t1_raw = surface.evaluate(1., 0.) - surface.evaluate(0.98, 0.);
                let d_start = if t0_raw.length() > 1e-12 {
                    -t0_raw.normalize()
                } else {
                    (start_c - end_c).normalize()
                };
                let d_end = if t1_raw.length() > 1e-12 {
                    t1_raw.normalize()
                } else {
                    (end_c - start_c).normalize()
                };
                if shell_id == "extra:pipe:flat" {
                    append_flat_cap(&mut mesh, &mut tri_face_ids, face_id, &start_ring, d_start, true);
                    append_flat_cap(&mut mesh, &mut tri_face_ids, face_id, &end_ring, d_end, false);
                } else {
                    append_round_cap(&mut mesh, &mut tri_face_ids, face_id, &start_ring, d_start, true);
                    append_round_cap(&mut mesh, &mut tri_face_ids, face_id, &end_ring, d_end, false);
                }
            }
        }
        "extra:paraboloid" => {
            let rev_face = &body.faces[0];
            let cap_face = &body.faces[1];
            let Surface3D::RevolvedSurface {
                profile: Curve3D::NurbsCurve { curve },
                ..
            } = &rev_face.surface
            else {
                return Err(BrepV2Error::InvalidGeometry {
                    entity: TopologyId::Body(body.id.clone()),
                    reason: "expected revolved parabola".into(),
                });
            };
            let nu = 32usize;
            let nv = 16usize;
            for j in 0..=nv {
                let t = j as f64 / nv as f64;
                let pt = curve.evaluate(t);
                let r = pt.x.max(0.);
                let z = pt.z;
                for i in 0..=nu {
                    let a = TAU * (i as f64 / nu as f64);
                    let (sa, ca) = a.sin_cos();
                    let p = Vec3::new(r * ca, r * sa, z);
                    let d = curve.tangent(t);
                    let nr = if d.length() > 1e-12 { -d.z } else { 0. };
                    let nz = if d.length() > 1e-12 { d.x } else { 1. };
                    let n = if r <= 1e-9 {
                        Vec3::unit_z()
                    } else {
                        Vec3::new(nr * ca, nr * sa, nz).normalize()
                    };
                    mesh.positions.push(p.to_f32());
                    mesh.normals.push(n.to_f32());
                }
            }
            let stride = (nu + 1) as u32;
            for j in 0..nv as u32 {
                for i in 0..nu as u32 {
                    let a = j * stride + i;
                    let b = a + 1;
                    let c = a + stride;
                    let d = c + 1;
                    mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
                    tri_face_ids.push(rev_face.id.clone());
                    tri_face_ids.push(rev_face.id.clone());
                }
            }
            let base_idx = mesh.positions.len() as u32;
            let r_base = curve.evaluate(0.).x;
            mesh.positions.push([0., 0., 0.]);
            mesh.normals.push([0., 0., -1.]);
            for i in 0..nu {
                let a = TAU * (i as f64 / nu as f64);
                mesh.positions
                    .push([(r_base * a.cos()) as f32, (r_base * a.sin()) as f32, 0.]);
                mesh.normals.push([0., 0., -1.]);
            }
            for i in 0..nu as u32 {
                let next = (i + 1) % nu as u32;
                mesh.indices
                    .extend_from_slice(&[base_idx, base_idx + 1 + next, base_idx + 1 + i]);
                tri_face_ids.push(cap_face.id.clone());
            }
            if let Some(edge) = body.edges.first() {
                for i in 0..nu {
                    let a0 = TAU * (i as f64 / nu as f64);
                    let a1 = TAU * ((i + 1) as f64 / nu as f64);
                    mesh.edges
                        .push([(r_base * a0.cos()) as f32, (r_base * a0.sin()) as f32, 0.]);
                    mesh.edges
                        .push([(r_base * a1.cos()) as f32, (r_base * a1.sin()) as f32, 0.]);
                    edge_seg_ids.push(edge.id.clone());
                }
            }
        }
        _ => {
            return Err(BrepV2Error::UnsupportedGeometry {
                operation: "tessellate",
                reason: "unknown extra primitive shell".into(),
            });
        }
    }

    Ok(BodyDisplay {
        placement: body.placement,
        mesh,
        triangle_face_ids: tri_face_ids,
        edge_segment_ids: edge_seg_ids,
    })
}

/// Analytic/mesh-based mass properties for `extra:*` bodies.
pub fn mass_properties(body: &BrepBodyV2) -> R<measure::MassProperties> {
    let disp = display(body, 0.01)?;
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &disp.mesh.positions {
        let wp = body.placement.world_point(Vec3::from_f32(*p))?;
        min.x = min.x.min(wp.x);
        min.y = min.y.min(wp.y);
        min.z = min.z.min(wp.z);
        max.x = max.x.max(wp.x);
        max.y = max.y.max(wp.y);
        max.z = max.z.max(wp.z);
    }
    let mut area = 0.;
    let mut vol = 0.;
    let mut cx = 0.;
    let mut cy = 0.;
    let mut cz = 0.;
    for tri in disp.mesh.indices.chunks_exact(3) {
        let a = Vec3::from_f32(disp.mesh.positions[tri[0] as usize]);
        let b = Vec3::from_f32(disp.mesh.positions[tri[1] as usize]);
        let c = Vec3::from_f32(disp.mesh.positions[tri[2] as usize]);
        let ab = b - a;
        let ac = c - a;
        area += 0.5 * ab.cross(ac).length();
        let dv = a.dot(b.cross(c)) / 6.;
        vol += dv;
        let m = (a + b + c) * 0.25;
        cx += dv * m.x;
        cy += dv * m.y;
        cz += dv * m.z;
    }
    let abs_v = vol.abs();
    let local_c = if abs_v > 1e-12 {
        Vec3::new(cx / vol, cy / vol, cz / vol)
    } else {
        Vec3::zero()
    };
    let centroid = body.placement.world_point(local_c)?;
    Ok(measure::MassProperties {
        area,
        volume: abs_v,
        centroid,
        bounds: BoundingBox { min, max },
    })
}

#[cfg(test)]
#[path = "extra_primitives_tests.rs"]
mod tests;
