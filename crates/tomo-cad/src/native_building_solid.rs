//! Native solid recipes for linear-plan foundations and sloping roof panels.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepSchemaV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop,
    LoopId, Orientation, PCurve2D, ParameterRange, RigidPlacement, Shell, ShellId, ShellKind,
    Surface3D, SurfaceDomain, Vertex, VertexId,
};

const T: f64 = 1e-9;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FoundationSpec {
    /// Width/depth pairs about the common vertical centreline.
    Tapered {
        origin: [f64; 3],
        rotation_degrees: f64,
        lower: [f64; 2],
        upper: [f64; 2],
        height: f64,
    },
    Stepped {
        origin: [f64; 3],
        rotation_degrees: f64,
        lower: [f64; 2],
        upper: [f64; 2],
        lower_height: f64,
        upper_height: f64,
    },
    Strip {
        origin: [f64; 3],
        rotation_degrees: f64,
        footprint: Vec<[f64; 2]>,
        height: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoofPanelSpec {
    pub origin: [f64; 3],
    pub rotation_degrees: f64,
    pub footprint: Vec<[f64; 2]>,
    pub rise_per_x: f64,
    pub rise_per_y: f64,
    /// Physical thickness perpendicular to the sloping upper face.
    pub thickness: f64,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct BuildingSolidError(String);
type Result<T> = std::result::Result<T, BuildingSolidError>;
fn err(e: impl ToString) -> BuildingSolidError {
    BuildingSolidError(e.to_string())
}
fn positive(v: f64) -> bool {
    v.is_finite() && v > T
}

fn placement(origin: [f64; 3], rotation_degrees: f64) -> Result<RigidPlacement> {
    let (s, c) = rotation_degrees.to_radians().sin_cos();
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(origin[0], origin[1], origin[2]),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    })
    .map_err(err)
}
fn certify(
    body: BrepBodyV2,
    origin: [f64; 3],
    rotation: f64,
    expected: f64,
) -> Result<BrepBodyV2> {
    certify_placed(body, placement(origin, rotation)?, expected)
}
fn certify_placed(
    mut body: BrepBodyV2,
    frame: RigidPlacement,
    expected: f64,
) -> Result<BrepBodyV2> {
    body.placement = frame;
    validate(&body, T).map_err(err)?;
    let native = measure(&body).map_err(err)?.volume;
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || !native.is_finite()
        || native <= 0.
        || !expected.is_finite()
        || (native - expected).abs() > T * expected.abs().max(1.)
    {
        return Err(err(format!(
            "native closed solid volume {native} differs from authored volume {expected}"
        )));
    }
    Ok(body)
}
fn footprint(p: &[[f64; 2]]) -> Result<f64> {
    if p.len() < 3 || p.iter().flatten().any(|x| !x.is_finite()) {
        return Err(err("provide at least three finite footprint points"));
    }
    let [x, y] = p[0];
    Ok(0.5
        * p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| (a[0] - x) * (b[1] - y) - (a[1] - y) * (b[0] - x))
            .sum::<f64>()
            .abs())
}
fn profile(p: &[[f64; 2]], frame: Plane) -> PlanarProfile {
    PlanarProfile {
        frame,
        outer: p
            .iter()
            .copied()
            .zip(p.iter().copied().cycle().skip(1))
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect(),
        holes: vec![],
    }
}
fn ring([x, y]: [f64; 2], z: f64) -> [Vec3; 4] {
    [
        Vec3::new(-x / 2., -y / 2., z),
        Vec3::new(x / 2., -y / 2., z),
        Vec3::new(x / 2., y / 2., z),
        Vec3::new(-x / 2., y / 2., z),
    ]
}
fn side_faces(a: usize, b: usize) -> impl Iterator<Item = Vec<Vec<usize>>> {
    (0..4).map(move |i| {
        let j = (i + 1) % 4;
        vec![vec![a + i, a + j, b + j, b + i]]
    })
}

/// One analytic planar B-Rep shell. Face loops reference the same real edges;
/// a ledge is an annular planar face, not two touching boxes or tessellation.
fn closed_faces(id: BodyId, points: Vec<Vec3>, rings: Vec<Vec<Vec<usize>>>) -> BrepBodyV2 {
    let vertices: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, &position)| Vertex {
            id: VertexId(format!("{}:v{i}", id.0)),
            position,
        })
        .collect();
    let mut edges: Vec<Edge> = vec![];
    let mut coedges: Vec<Coedge> = vec![];
    let mut loops = vec![];
    let mut faces = vec![];
    let mut shared = BTreeMap::new();
    for (f, face_rings) in rings.into_iter().enumerate() {
        let boundary = &face_rings[0];
        let origin = points[boundary[0]];
        let x = (points[boundary[1]] - origin).normalize();
        let n = x.cross(points[boundary[2]] - origin).normalize();
        let y = n.cross(x);
        let uv = |i: usize| {
            let d = points[i] - origin;
            [d.dot(x), d.dot(y)]
        };
        let mut bounds = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
        let mut face_loop_ids = vec![];
        for (l, boundary) in face_rings.into_iter().enumerate() {
            let loop_id = LoopId(format!("{}:f{f}:l{l}", id.0));
            let mut loop_coedges = vec![];
            for (&a, &b) in boundary.iter().zip(boundary.iter().cycle().skip(1)) {
                let start = uv(a);
                let end = uv(b);
                for k in 0..2 {
                    bounds[k][0] = bounds[k][0].min(start[k]);
                    bounds[k][1] = bounds[k][1].max(start[k]);
                }
                let coedge_id = CoedgeId(format!("{}:c{}", id.0, coedges.len()));
                let key = (a.min(b), a.max(b));
                let (e, twin) = if let Some(&(e, previous)) = shared.get(&key) {
                    let previous: usize = previous;
                    coedges[previous].twin = Some(coedge_id.clone());
                    (e, Some(coedges[previous].id.clone()))
                } else {
                    let e = edges.len();
                    edges.push(Edge {
                        id: EdgeId(format!("{}:e{e}", id.0)),
                        start: vertices[key.0].id.clone(),
                        end: vertices[key.1].id.clone(),
                        curve: Curve3D::Line {
                            start: points[key.0],
                            end: points[key.1],
                        },
                        domain: UNIT,
                    });
                    shared.insert(key, (e, coedges.len()));
                    (e, None)
                };
                coedges.push(Coedge {
                    id: coedge_id.clone(),
                    edge: edges[e].id.clone(),
                    twin,
                    orientation: if a < b {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    },
                    pcurve: PCurve2D::Line {
                        start,
                        end,
                        domain: UNIT,
                    },
                });
                loop_coedges.push(coedge_id);
            }
            face_loop_ids.push(loop_id.clone());
            loops.push(Loop {
                id: loop_id,
                coedges: loop_coedges,
            });
        }
        let [u, v] = bounds.map(|b| ParameterRange {
            min: b[0],
            max: b[1],
        });
        faces.push(Face {
            id: FaceId(format!("{}:f{f}", id.0)),
            surface: Surface3D::Plane {
                frame: Plane {
                    origin,
                    x_axis: x,
                    y_axis: y,
                    normal: n,
                },
            },
            domain: SurfaceDomain { u, v },
            orientation: Orientation::Forward,
            outer_loop: Some(face_loop_ids.remove(0)),
            inner_loops: face_loop_ids,
        });
    }
    let shells = vec![Shell {
        id: ShellId(format!("{}:s0", id.0)),
        kind: ShellKind::Outer,
        faces: faces.iter().map(|f| f.id.clone()).collect(),
    }];
    BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy()).expect("canonical XY frame"),
        shells,
        faces,
        loops,
        coedges,
        edges,
        vertices,
    }
}

fn taper(id: BodyId, lower: [f64; 2], upper: [f64; 2], height: f64) -> (BrepBodyV2, f64) {
    let points = ring(lower, 0.)
        .into_iter()
        .chain(ring(upper, height))
        .collect();
    let mut faces = vec![vec![vec![0, 3, 2, 1]], vec![vec![4, 5, 6, 7]]];
    faces.extend(side_faces(0, 4));
    let [dx, dy] = [upper[0] - lower[0], upper[1] - lower[1]];
    let volume =
        height * (lower[0] * lower[1] + 0.5 * (lower[0] * dy + lower[1] * dx) + dx * dy / 3.);
    (closed_faces(id, points, faces), volume)
}

pub fn build_foundation(id: BodyId, spec: &FoundationSpec) -> Result<BrepBodyV2> {
    match *spec {
        FoundationSpec::Tapered {
            origin,
            rotation_degrees,
            lower,
            upper,
            height,
        } => {
            if !positive(height) || !lower.into_iter().chain(upper).all(positive) {
                return Err(err("provide positive finite foundation dimensions"));
            }
            let (body, volume) = taper(id, lower, upper, height);
            certify(body, origin, rotation_degrees, volume)
        }
        FoundationSpec::Stepped {
            origin,
            rotation_degrees,
            lower,
            upper,
            lower_height,
            upper_height,
        } => {
            if !positive(lower_height)
                || !positive(upper_height)
                || !lower.into_iter().chain(upper).all(positive)
                || upper[0] > lower[0]
                || upper[1] > lower[1]
            {
                return Err(err(
                    "provide positive finite tiers with the upper tier inside the lower tier",
                ));
            }
            let total = lower_height + upper_height;
            if lower == upper {
                let (body, volume) = taper(id, lower, upper, total);
                return certify(body, origin, rotation_degrees, volume);
            }
            let mut rings = vec![vec![vec![0, 3, 2, 1]], vec![vec![12, 13, 14, 15]]];
            let mut points = Vec::from(ring(lower, 0.));
            // A full inset has one annular ledge. If two walls coincide, use a
            // continuous wall polygon and put the ledge only on the other walls.
            if lower[0] != upper[0] && lower[1] != upper[1] {
                points.extend(ring(lower, lower_height));
                points.extend(ring(upper, lower_height));
                points.extend(ring(upper, total));
                rings.push(vec![vec![4, 5, 6, 7], vec![8, 11, 10, 9]]);
                rings.extend(side_faces(0, 4));
                rings.extend(side_faces(8, 12));
            } else {
                points.extend(ring(lower, lower_height));
                points.extend(ring(upper, lower_height));
                points.extend(ring(upper, total));
                let parallel_to_x = lower[1] == upper[1];
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    if (i % 2 == 0) == parallel_to_x {
                        rings.push(vec![vec![i, j, 4 + j, 8 + j, 12 + j, 12 + i, 8 + i, 4 + i]]);
                    } else {
                        rings.push(vec![vec![i, j, 4 + j, 4 + i]]);
                        rings.push(vec![vec![4 + i, 4 + j, 8 + j, 8 + i]]);
                        rings.push(vec![vec![8 + i, 8 + j, 12 + j, 12 + i]]);
                    }
                }
            }
            let volume = lower[0] * lower[1] * lower_height + upper[0] * upper[1] * upper_height;
            certify(
                closed_faces(id, points, rings),
                origin,
                rotation_degrees,
                volume,
            )
        }
        FoundationSpec::Strip {
            origin,
            rotation_degrees,
            ref footprint,
            height,
        } => {
            if !positive(height) {
                return Err(err("provide a positive strip foundation height"));
            }
            let expected = self::footprint(footprint)? * height;
            let body = create_extrude_profile(
                id,
                &profile(footprint, Plane::xy()),
                Vec3::unit_z() * height,
                T,
            )
            .map_err(err)?;
            certify(body, origin, rotation_degrees, expected)
        }
    }
}

pub fn build_roof_panel(id: BodyId, spec: &RoofPanelSpec) -> Result<BrepBodyV2> {
    if !positive(spec.thickness) || !spec.rise_per_x.is_finite() || !spec.rise_per_y.is_finite() {
        return Err(err(
            "provide a finite roof slope and positive normal thickness",
        ));
    }
    let area = footprint(&spec.footprint)?;
    let sx = spec.rise_per_x;
    let sy = spec.rise_per_y;
    let up = Vec3::new(-sx, -sy, 1.);
    let n = up.normalize();
    let x = Vec3::new(1., 0., sx).normalize();
    let y = n.cross(x);
    let p: Vec<_> = spec
        .footprint
        .iter()
        .map(|&[a, b]| {
            let q = Vec3::new(a, b, sx * a + sy * b);
            [q.dot(x), q.dot(y)]
        })
        .collect();
    // Preserve existing single-slope charts. With both slope components,
    // baking the oblique basis into each vertex separately can round shared
    // line endpoints differently. Author in a planar roof-local chart and
    // carry the rigid slope/world orientation once in the placement.
    if sx != 0. && sy != 0. {
        let azimuth = placement(spec.origin, spec.rotation_degrees)?;
        let world_x = azimuth.world_vector(x).map_err(err)?;
        let world_n = azimuth.world_vector(n).map_err(err)?;
        let roof_frame = RigidPlacement::try_from(Plane {
            origin: azimuth.frame().origin,
            x_axis: world_x,
            y_axis: world_n.cross(world_x),
            normal: world_n,
        }).map_err(err)?;
        let body = create_extrude_profile(
            id, &profile(&p, Plane::xy()), -Vec3::unit_z() * spec.thickness, T,
        ).map_err(err)?;
        return certify_placed(body, roof_frame, area * up.length() * spec.thickness);
    }
    let frame = Plane {
        origin: Vec3::zero(),
        x_axis: x,
        y_axis: y,
        normal: n,
    };
    let body =
        create_extrude_profile(id, &profile(&p, frame), -n * spec.thickness, T).map_err(err)?;
    certify(
        body,
        spec.origin,
        spec.rotation_degrees,
        area * up.length() * spec.thickness,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body_id(id: &str) -> BodyId {
        BodyId(id.into())
    }
    #[test]
    fn rotated_tapered_and_stepped_footings_are_independent_closed_native_solids() {
        let origin = [0.15, -0.23, -2.03];
        let taper = build_foundation(
            body_id("taper"),
            &FoundationSpec::Tapered {
                origin,
                rotation_degrees: 30.,
                lower: [2.4, 1.8],
                upper: [1.5, 1.1],
                height: 0.6,
            },
        )
        .unwrap();
        assert_eq!(taper.faces.len(), 6);
        let tier = |upper| {
            build_foundation(
                body_id("step"),
                &FoundationSpec::Stepped {
                    origin,
                    rotation_degrees: 30.,
                    lower: [2.4, 1.8],
                    upper,
                    lower_height: 0.3,
                    upper_height: 0.6,
                },
            )
            .unwrap()
        };
        let regular = tier([1.5, 1.1]);
        assert_eq!(
            regular
                .faces
                .iter()
                .filter(|f| f.inner_loops.len() == 1)
                .count(),
            1
        );
        assert_eq!(regular.faces.len(), 11);
        let full_width = tier([1.5, 1.8]);
        assert_eq!(full_width.faces.len(), 10);
    }

    #[test]
    fn concave_strip_and_opposite_roof_planes_have_authored_volumes() {
        let footprint = vec![[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 2.], [0., 2.]];
        let strip = build_foundation(
            body_id("strip"),
            &FoundationSpec::Strip {
                origin: [0.15, -0.23, -2.03],
                rotation_degrees: 30.,
                footprint: footprint.clone(),
                height: 0.3,
            },
        )
        .unwrap();
        assert!((measure(&strip).unwrap().volume - 1.2).abs() < T);
        for slope in [-0.35, 0.35] {
            let roof = build_roof_panel(
                body_id("roof"),
                &RoofPanelSpec {
                    origin: [0.15, -0.23, 3.001],
                    rotation_degrees: 30.,
                    footprint: footprint.clone(),
                    rise_per_x: slope,
                    rise_per_y: 0.07,
                    thickness: 0.2,
                },
            )
            .unwrap();
            assert!(
                (measure(&roof).unwrap().volume
                    - 0.8 * (1. + slope * slope + 0.07_f64.powi(2)).sqrt())
                .abs()
                    < T
            );
        }
    }
}
