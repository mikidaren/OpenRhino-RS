//! Native, continuous strip solids. Stations share analytic edges; a slope
//! break is an authored planar boundary, never a sampled curved surface.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f64::consts::TAU};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{
        PlanarProfile, ProfileSegment, create_extrude_profile, validate_profile_rings,
    },
    validate::validate,
    *,
};
const T: f64 = 1e-9;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinearBuildingRecipe {
    pub id: String,
    pub path: LinearBuildingPath,
    pub thickness: f64,
    pub height: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LinearBuildingPath {
    Polyline {
        #[serde(deserialize_with = "points_2_or_3")]
        points: Vec<[f64; 3]>,
    },
    Arc {
        center: [f64; 3],
        radius: f64,
        start_angle: f64,
        sweep_angle: f64,
    },
}
fn points_2_or_3<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<[f64; 3]>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum P {
        Three([f64; 3]),
        Two([f64; 2]),
    }
    Ok(Vec::<P>::deserialize(d)?
        .into_iter()
        .map(|p| match p {
            P::Three(p) => p,
            P::Two([x, y]) => [x, y, 0.],
        })
        .collect())
}
fn vec([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
fn xy(p: Vec3) -> [f64; 2] {
    [p.x, p.y]
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].into_iter().all(f64::is_finite)
}
fn profile(points: &[Vec3]) -> Vec<ProfileSegment> {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&p, &q)| ProfileSegment::Line {
            start: xy(p),
            end: xy(q),
        })
        .collect()
}
fn area(points: &[Vec3]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(p, q)| p.x * q.y - p.y * q.x)
        .sum::<f64>()
        * 0.5
}
fn checked(body: BrepBodyV2, volume: f64) -> Result<BrepBodyV2, String> {
    validate(&body, T).map_err(|e| e.to_string())?;
    let v = measure(&body).map_err(|e| e.to_string())?.volume;
    if !v.is_finite() || v <= 0. || (v - volume).abs() > T * volume.max(1.) {
        return Err("native strip volume does not reconcile with its authored plan area and vertical height".into());
    }
    Ok(body)
}
pub fn build_linear_building(r: &LinearBuildingRecipe) -> Result<BrepBodyV2, String> {
    if !r.thickness.is_finite() || r.thickness <= T || !r.height.is_finite() || r.height <= T {
        return Err("strip thickness and height must be positive finite metre dimensions".into());
    }
    match &r.path {
        LinearBuildingPath::Arc {
            center,
            radius,
            start_angle,
            sweep_angle,
        } => arc(r, vec(*center), *radius, *start_angle, *sweep_angle),
        LinearBuildingPath::Polyline { points } => linear(r, points),
    }
}
fn pose(origin: Vec3) -> Result<RigidPlacement, String> {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(|e| e.to_string())
}
fn arc(
    r: &LinearBuildingRecipe,
    origin: Vec3,
    radius: f64,
    start: f64,
    sweep: f64,
) -> Result<BrepBodyV2, String> {
    let a = radius + r.thickness * 0.5;
    let b = radius - r.thickness * 0.5;
    if !finite(origin)
        || !a.is_finite()
        || b <= T
        || !start.is_finite()
        || !sweep.is_finite()
        || sweep.abs() > TAU
        || sweep.abs() * b <= T
    {
        return Err("arc needs a valid centre, nonzero sweep up to one revolution, and positive inner radius".into());
    }
    let start = start.rem_euclid(TAU);
    let p = |radius: f64, u: f64| [radius * u.cos(), radius * u.sin()];
    let seg = |radius, start_angle, sweep_angle| ProfileSegment::Arc {
        center: [0., 0.],
        radius,
        start_angle,
        sweep_angle,
    };
    let end = start + sweep;
    let (outer, holes) = if sweep.abs() == TAU {
        (vec![seg(a, start, TAU)], vec![vec![seg(b, start, -TAU)]])
    } else {
        (
            vec![
                seg(a, start, sweep),
                ProfileSegment::Line {
                    start: p(a, end),
                    end: p(b, end),
                },
                seg(b, end, -sweep),
                ProfileSegment::Line {
                    start: p(b, start),
                    end: p(a, start),
                },
            ],
            vec![],
        )
    };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer,
        holes,
    };
    let mut body =
        create_extrude_profile(BodyId(r.id.clone()), &profile, Vec3::unit_z() * r.height, T)
            .map_err(|e| e.to_string())?;
    body.placement = pose(origin)?;
    checked(body, sweep.abs() * radius * r.thickness * r.height)
}
fn linear(r: &LinearBuildingRecipe, points: &[[f64; 3]]) -> Result<BrepBodyV2, String> {
    let origin = points.first().map(|p| vec(*p)).ok_or("empty strip path")?;
    if points.len() < 2 || !points.iter().all(|p| finite(vec(*p))) {
        return Err("strip path needs at least two finite points".into());
    }
    let closed = points.first() == points.last();
    let pts: Vec<_> = points[..points.len() - usize::from(closed)]
        .iter()
        .map(|p| vec(*p) - origin)
        .collect();
    let n = pts.len();
    if n < 2 || closed && n < 3 {
        return Err("closed strip path needs three distinct stations".into());
    }
    let count = n - 1 + usize::from(closed);
    let normals = (0..count)
        .map(|i| {
            let v = pts[(i + 1) % n] - pts[i];
            let length = v.x.hypot(v.y);
            if length <= T || !length.is_finite() {
                Err("strip segments must have a nonzero plan length")
            } else {
                Ok(Vec3::new(-v.y / length, v.x / length, 0.))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for (i, &p) in pts.iter().enumerate() {
        let off = if !closed && i == 0 {
            normals[0]
        } else if !closed && i == n - 1 {
            normals[count - 1]
        } else {
            let a = normals[(i + count - 1) % count];
            let b = normals[i % count];
            let k = 1. + a.dot(b);
            if k <= f64::EPSILON {
                return Err("a reversing strip corner has no finite miter".into());
            }
            (a + b) * (1. / k)
        } * (r.thickness * 0.5);
        left.push(p + off);
        right.push(p - off);
    }
    let (outer, holes, a) = if closed {
        let (a, b) = if area(&left).abs() > area(&right).abs() {
            (&left, &right)
        } else {
            (&right, &left)
        };
        (profile(a), vec![profile(b)], area(a).abs() - area(b).abs())
    } else {
        let ring = left
            .iter()
            .chain(right.iter().rev())
            .copied()
            .collect::<Vec<_>>();
        (profile(&ring), vec![], area(&ring).abs())
    };
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer,
        holes,
    };
    validate_profile_rings(&p, T).map_err(|e| e.to_string())?;
    let id = BodyId(r.id.clone());
    let placement = pose(origin)?;
    let body = if pts.iter().all(|p| p.z == 0.) {
        let mut b = create_extrude_profile(id, &p, Vec3::unit_z() * r.height, T)
            .map_err(|e| e.to_string())?;
        b.placement = placement;
        b
    } else {
        // Explicit shared station boundaries. Where a miter on a grade
        // change gives a nonplanar deck, two exact planes meet at an authored
        // diagonal. Top uses the same break translated by the wall height.
        let mut xyz = Vec::with_capacity(4 * n);
        for i in 0..n {
            let dz = Vec3::unit_z() * r.height;
            xyz.extend([left[i], right[i], left[i] + dz, right[i] + dz]);
        }
        let mut faces = vec![];
        for i in 0..count {
            let j = (i + 1) % n;
            let a = 4 * i;
            let b = 4 * j;
            let deck = [a, b, b + 1, a + 1];
            let e = xyz[deck[1]] - xyz[deck[0]];
            let f = xyz[deck[2]] - xyz[deck[0]];
            let normal = e.cross(f);
            if normal.length() <= T * T {
                return Err("strip deck collapses at a miter".into());
            }
            if (xyz[deck[3]] - xyz[deck[0]]).dot(normal.normalize()).abs() > T {
                for tri in [[deck[0], deck[1], deck[2]], [deck[0], deck[2], deck[3]]] {
                    faces.push(tri.to_vec());
                    faces.push(tri.into_iter().rev().map(|i| i + 2).collect());
                }
            } else {
                faces.push(deck.to_vec());
                faces.push(deck.into_iter().rev().map(|i| i + 2).collect());
            }
            faces.extend([vec![a, a + 2, b + 2, b], vec![a + 1, b + 1, b + 3, a + 3]]);
        }
        if !closed {
            let j = 4 * (n - 1);
            faces.extend([vec![1, 3, 2, 0], vec![j, j + 2, j + 3, j + 1]]);
        }
        authored_shell(id, placement, &faces, &xyz)?
    };
    checked(body, a * r.height)
}
/// Assemble the authored shared station graph. The Boolean fragment stitcher
/// requires a dyadic-exact lifting certificate for independently classified
/// fragments; these rails already share a single authored vertex identity.
/// Use ordinary native topology/geometry validation (1 nm), not proximity sewing.
fn authored_shell(
    id: BodyId,
    placement: RigidPlacement,
    polygons: &[Vec<usize>],
    xyz: &[Vec3],
) -> Result<BrepBodyV2, String> {
    let vertex_id = |i| VertexId(format!("station-{i}"));
    let mut body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId("strip-shell".into()),
            kind: ShellKind::Outer,
            faces: vec![],
        }],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: xyz
            .iter()
            .enumerate()
            .map(|(i, &position)| Vertex {
                id: vertex_id(i),
                position,
            })
            .collect(),
    };
    let mut rails = BTreeMap::<(usize, usize), usize>::new();
    let mut first_use = BTreeMap::<(usize, usize), usize>::new();
    for (i, ids) in polygons.iter().enumerate() {
        let origin = xyz[ids[0]];
        let x = (xyz[ids[1]] - origin).normalize();
        let normal = ids[2..]
            .iter()
            .map(|q| x.cross(xyz[*q] - origin))
            .find(|v| v.length() > T)
            .ok_or("degenerate strip face")?
            .normalize();
        let y = normal.cross(x);
        let uv = |q: usize| {
            let p = xyz[q] - origin;
            [p.dot(x), p.dot(y)]
        };
        let range = |k: usize| {
            ids.iter().map(|&q| uv(q)[k]).fold(
                ParameterRange {
                    min: f64::INFINITY,
                    max: f64::NEG_INFINITY,
                },
                |a, x| ParameterRange {
                    min: a.min.min(x),
                    max: a.max.max(x),
                },
            )
        };
        let face = FaceId(format!("strip-face-{i}"));
        let lid = LoopId(format!("strip-loop-{i}"));
        let mut members = vec![];
        for (j, (&p, &q)) in ids.iter().zip(ids.iter().cycle().skip(1)).enumerate() {
            let key = (p.min(q), p.max(q));
            let (lo, hi) = key;
            let index = *rails.entry(key).or_insert_with(|| {
                let index = body.edges.len();
                body.edges.push(Edge {
                    id: EdgeId(format!("edge-{lo}-{hi}")),
                    start: vertex_id(lo),
                    end: vertex_id(hi),
                    curve: Curve3D::Line {
                        start: xyz[lo],
                        end: xyz[hi],
                    },
                    domain: UNIT,
                });
                index
            });
            let cid = CoedgeId(format!("strip-coedge-{i}-{j}"));
            let orientation = if p < q {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            let mut twin = None;
            if let Some(&other) = first_use.get(&key) {
                let c = &mut body.coedges[other];
                if c.twin.is_some() || c.orientation == orientation {
                    return Err("strip station edge does not have two opposite uses".into());
                }
                twin = Some(c.id.clone());
                c.twin = Some(cid.clone());
            } else {
                first_use.insert(key, body.coedges.len());
            }
            body.coedges.push(Coedge {
                id: cid.clone(),
                edge: body.edges[index].id.clone(),
                twin,
                orientation,
                pcurve: PCurve2D::Line {
                    start: uv(p),
                    end: uv(q),
                    domain: UNIT,
                },
            });
            members.push(cid);
        }
        body.shells[0].faces.push(face.clone());
        body.faces.push(Face {
            id: face,
            surface: Surface3D::Plane {
                frame: Plane {
                    origin,
                    x_axis: x,
                    y_axis: y,
                    normal,
                },
            },
            domain: SurfaceDomain {
                u: range(0),
                v: range(1),
            },
            orientation: Orientation::Forward,
            outer_loop: Some(lid.clone()),
            inner_loops: vec![],
        });
        body.loops.push(Loop {
            id: lid,
            coedges: members,
        });
    }
    Ok(body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_mitered_and_sloped_strips() {
        for (pts, thickness, height, volume) in [
            (
                vec![[0.15, 0.23, 1.], [4.15, 0.23, 1.], [4.15, 3.23, 1.]],
                0.2,
                3.,
                4.2,
            ),
            (
                vec![[0., 0., 0.], [2., 0., 0.], [4., 0., 1.], [6., 0., 1.]],
                0.15,
                1.1,
                0.99,
            ),
            (
                vec![[0., 0., 0.], [3., 0., 0.6], [3., 3., 1.2]],
                0.2,
                1.,
                1.2,
            ),
            (
                vec![
                    [35.15, 0.23, 0.125],
                    [38.15, 0.23, 1.32],
                    [38.15, 2.23, 1.32],
                ],
                0.065,
                1.1,
                0.3575,
            ),
        ] {
            let body = build_linear_building(&LinearBuildingRecipe {
                id: "strip".into(),
                path: LinearBuildingPath::Polyline { points: pts },
                thickness,
                height,
            })
            .unwrap();
            assert!((measure(&body).unwrap().volume - volume).abs() < 1e-9);
            assert_eq!(body.shells.len(), 1);
        }
    }
    #[test]
    fn analytic_curved_and_closed_annular_strip() {
        for sweep in [std::f64::consts::FRAC_PI_2, -1.9, TAU] {
            let body = build_linear_building(&LinearBuildingRecipe {
                id: "arc".into(),
                path: LinearBuildingPath::Arc {
                    center: [0.15, 0.23, 0.05],
                    radius: 4.,
                    start_angle: 0.37,
                    sweep_angle: sweep,
                },
                thickness: 0.2,
                height: 3.,
            })
            .unwrap();
            assert!(
                body.edges
                    .iter()
                    .any(|e| matches!(e.curve, Curve3D::Arc { .. }))
            );
            assert!((measure(&body).unwrap().volume - sweep.abs() * 2.4).abs() < 1e-9);
        }
    }
}
