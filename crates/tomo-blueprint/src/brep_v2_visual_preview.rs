//! Display-only outputs backed by the exact dependency resolver. These are
//! not part of the body Bake catalogue and are never inserted into a session.
use super::{bad, finite_point, longest, native_topology, ExactOutputPin, Resolution, Result};
use std::collections::HashMap;
use crate::{NodeInstance, PinType, PinValue};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelEntityV2},
        BrepBodyV2, Curve3D, ParameterRange,
    },
    NurbsCurve,
};

#[derive(Debug, Clone)]
pub struct ExactPreviewVisual {
    pub pin: ExactOutputPin,
    pub value: ExactPreviewVisualValue,
}
#[derive(Debug, Clone)]
pub enum ExactPreviewVisualValue {
    MassProperties(Vec<super::mass_properties::MassPropertiesRow>),
    Native(KernelEntityV2),
    Curves(Vec<KernelEntityV2>),
    Points(Vec<Vec3>),
    Vectors(Vec<PreviewVector>),
    Mesh { points: Vec<Vec3>, triangles: Vec<[u32;3]>, edges: Vec<[u32;2]> },
    Topology { kind: PreviewTopologyKind, members: Vec<PreviewTopologyMember> },
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct PreviewVector {
    pub base: Vec3,
    pub vector: Vec3,
}

/// Actual graph-local native references. A body is retained once per source
/// member, not once per referenced edge or face. None of these are Bake IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewTopologyKind { Edge, Face, Vertex }
#[derive(Debug, Clone)]
pub struct PreviewTopologyMember {
    pub source_node: String,
    pub source_port: String,
    pub item: usize,
    pub topology_ids: Vec<String>,
    pub body: BrepBodyV2,
}
fn topology(r: &mut Resolution<'_>, pin: &ExactOutputPin) -> Result<Option<ExactPreviewVisualValue>> {
    let kind = match pin.port.as_str() {
        "edges" => PreviewTopologyKind::Edge,
        "faces" => PreviewTopologyKind::Face,
        "vertices" => PreviewTopologyKind::Vertex,
        _ => return Ok(None),
    };
    let Some(refs) = native_topology::references(r, &pin.node, &pin.port)? else { return Ok(None); };
    let mut rows: Vec<PreviewTopologyMember> = Vec::new();
    let mut source_indices: HashMap<(String,String,usize), usize> = HashMap::new();
    for reference in refs {
        let key = (reference.source_node.clone(),reference.source_port.clone(),reference.item);
        if let Some(&i) = source_indices.get(&key) {
            rows[i].topology_ids.push(reference.topology_id);
        } else {
            let body = native_topology::reference_body(r,&reference)?;
            source_indices.insert(key,rows.len());
            rows.push(PreviewTopologyMember { source_node:reference.source_node,
                source_port:reference.source_port,item:reference.item,topology_ids:vec![reference.topology_id],body });
        }
    }
    Ok(Some(ExactPreviewVisualValue::Topology{kind,members:rows}))
}
/// This is a semantic whitelist, not a Vec3-as-point fallback: vector
/// directions are intentionally displayed only by the explicit sink.
fn point_output(kind: &str, port: &str) -> bool {
    matches!(
        (kind, port),
        ("input.vec3" | "math.make_vec3", "vec")
            | ("math.brep_mass_props", "centroid" | "center_of_mass" | "center")
            | ("plane.closest_point", "point")
            | ("plane.deconstruct", "origin")
            | ("list.cross_reference_points", "a" | "b")
            | (
                "list.make_vec3"
                    | "list.move_points"
                    | "list.cull_bool_points"
                    | "list.curve_divide"
                    | "nurbs.perp_frames"
                    | "tree.make_vec3"
                    | "tree.cull_points"
                    | "tree.partition_points"
                    | "tree.flatten_points"
                    | "tree.graft_points"
                    | "tree.simplify_points"
                    | "tree.shift_points"
                    | "tree.replace_point_path_prefix"
                    | "physics.solve"
                    | "physics.mesh_topology"
                    | "physics.grid_mesh",
                "points"
            )
    )
}
pub(super) fn curve_output(kind: &str, port: &str) -> bool {
    port == "curve"
        && matches!(
            kind,
            "curve.line"
                | "curve.circle"
                | "curve.circle_plane"
                | "curve.arc"
                | "curve.arc_plane"
                | "curve.rectangle"
                | "curve.rectangle_plane"
                | "curve.polygon"
                | "curve.polyline"
                | "nurbs.curve_high_degree"
                | "curve.catenary" | "curve.parabola" | "curve.hyperbola"
        )
}
fn plane(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Plane> {
    if n.kind.ends_with("_plane") {
        match r.input(n, "plane", PinType::Plane)? {
            PinValue::Plane(p) => Ok(p),
            _ => Err(bad(&n.id, "expected a construction plane")),
        }
    } else {
        Ok(Plane {
            origin: r.point(n, "center")?,
            ..Plane::xy()
        })
    }
}
fn polyline(n: &NodeInstance, points: &[Vec3]) -> Result<Curve3D> {
    NurbsCurve::polyline(points, true)
        .map(|curve| Curve3D::NurbsCurve { curve })
        .map_err(|e| bad(&n.id, e.to_string()))
}
pub(super) fn curve(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Curve3D> {
    match n.kind.as_str() {
        "curve.catenary" | "curve.parabola" | "curve.hyperbola" => {
            let present = n.params.keys().cloned().chain(r.engine.incoming.keys().filter(|(id,_)| id == &n.id).map(|(_,p)|p.clone())).collect();
            super::super::roof_curves::build(&n.kind,&present,|pin|r.input_value(n,pin).map_err(|e|e.to_string())).map_err(|e|bad(&n.id,e))
        }
        "curve.line" => {
            let (start, end) = (r.point(n, "start")?, r.point(n, "end")?);
            if start == end {
                return Err(bad(&n.id, "zero-length line"));
            }
            Ok(Curve3D::Line { start, end })
        }
        "curve.polyline" | "nurbs.curve_high_degree" => Ok(Curve3D::NurbsCurve {
            curve: r.shape_curve_with_closed(n, true)?,
        }),
        "curve.circle" | "curve.circle_plane" => Ok(Curve3D::Circle {
            frame: plane(r, n)?,
            radius: r.dim(n, "radius")?,
        }),
        "curve.arc" | "curve.arc_plane" => {
            let mut frame = plane(r, n)?;
            let radius = r.dim(n, "radius")?;
            let a = r
                .input(n, "start_deg", PinType::Float)?
                .as_f64()
                .ok_or_else(|| bad(&n.id, "invalid start angle"))?
                .to_radians();
            let b = r
                .input(n, "end_deg", PinType::Float)?
                .as_f64()
                .ok_or_else(|| bad(&n.id, "invalid end angle"))?
                .to_radians();
            let (min, max) = if a <= b {
                (a, b)
            } else {
                // Flipping both Y and normal preserves the true clockwise arc.
                frame.y_axis = frame.y_axis * -1.;
                frame.normal = frame.normal * -1.;
                (-a, -b)
            };
            if !(max - min > 0. && (max - min).is_finite()) {
                return Err(bad(&n.id, "arc sweep must be finite and nonzero"));
            }
            Ok(Curve3D::Arc {
                frame,
                radius,
                angles: ParameterRange { min, max },
            })
        }
        "curve.rectangle" | "curve.rectangle_plane" => {
            let frame = plane(r, n)?;
            let (x, y) = (r.dim(n, "width")? * 0.5, r.dim(n, "depth")? * 0.5);
            polyline(
                n,
                &[
                    frame.point_at(-x, -y),
                    frame.point_at(x, -y),
                    frame.point_at(x, y),
                    frame.point_at(-x, y),
                ],
            )
        }
        "curve.polygon" => {
            let frame = plane(r, n)?;
            let rad = r.dim(n, "radius")?;
            let sides = r
                .input(n, "sides", PinType::Int)?
                .as_i64()
                .ok_or_else(|| bad(&n.id, "invalid polygon sides"))?;
            if !(3..=4096).contains(&sides) {
                return Err(bad(&n.id, "a polygon needs 3 to 4096 sides"));
            }
            let points = (0..sides)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / sides as f64;
                    frame.point_at(rad * a.cos(), rad * a.sin())
                })
                .collect::<Vec<_>>();
            polyline(n, &points)
        }
        _ => Err(bad(&n.id, "unsupported exact preview curve")),
    }
}

pub(super) fn resolve(
    r: &mut Resolution<'_>,
    pin: &ExactOutputPin,
) -> Result<Option<ExactPreviewVisual>> {
    let Some(n) = r.engine.node_clone(&pin.node) else {
        return Ok(None);
    };
    let id = EntityIdV2(pin.body.0.clone());
    let value = if n.kind=="math.brep_mass_props" && pin.port=="quantity_report" {
        r.numeric_source_port(&pin.node,Some(&pin.port))?;
        ExactPreviewVisualValue::MassProperties(r.mass_reports.get(&pin.node).cloned().ok_or_else(||bad(&pin.node,"native quantity report missing"))?)
    } else if let Some(value)=topology(r,pin)? {
        value
    } else if n.kind == "plane.construct" && pin.port == "plane" {
        // Display the evaluator's actual orthonormal frame, not its input
        // hints. Unit axes are a read-only world glyph, never CAD geometry.
        r.numeric_source_port(&pin.node, Some(&pin.port))?;
        let Some(PinValue::Plane(frame)) = r.engine.cache.get(&(pin.node.clone(), pin.port.clone())) else {
            return Err(bad(&pin.node, "expected a native construction plane"));
        };
        ExactPreviewVisualValue::Vectors([frame.x_axis, frame.y_axis, frame.normal].into_iter()
            .map(|vector| PreviewVector { base: frame.origin, vector }).collect())
    } else if point_output(&n.kind, &pin.port) {
        r.numeric_source_port(&pin.node,Some(&pin.port))?;
        let value = r
            .engine
            .cache
            .get(&(pin.node.clone(), pin.port.clone()))
            .cloned()
            .ok_or_else(|| bad(&pin.node, "point output unavailable"))?;
        match value {
            PinValue::Vec3(point) if finite_point(point) => {
                ExactPreviewVisualValue::Native(KernelEntityV2::Point { id, point })
            }
            PinValue::Vec3List(points) => ExactPreviewVisualValue::Points(points),
            PinValue::Vec3Tree(tree) => {
                ExactPreviewVisualValue::Points(tree.into_iter().flat_map(|b| b.items).collect())
            }
            _ => return Err(bad(&pin.node, "expected native points")),
        }
    } else if let Some(value) = super::native_curve::resolve(r, &pin.node, &pin.port)? {
        if value.matched {
            ExactPreviewVisualValue::Curves(value.curves.into_iter().enumerate().map(|(i,curve)|
                KernelEntityV2::Curve { id:EntityIdV2(format!("{}:curve:{i}",pin.body.0)),curve }).collect())
        } else {
            ExactPreviewVisualValue::Native(KernelEntityV2::Curve {
                id,
                curve:value.curves.into_iter().next().ok_or_else(||bad(&pin.node,"missing exact curve"))?,
            })
        }
    } else if n.kind == "physics.mesh_display" && pin.port == "display" {
        let points = r.input_value(&n, "points")?;
        let faces = r.input_value(&n, "faces")?;
        let (mesh, _) = super::super::physics_mesh::read_mesh(points, faces, 0.)
            .map_err(|e| bad(&pin.node, e))?;
        let points = mesh.points.into_iter().map(|[x,y,z]| Vec3::new(x,y,z)).collect();
        ExactPreviewVisualValue::Mesh {points, triangles:mesh.triangles, edges:mesh.edges}
    } else if n.kind == "vector.display" && pin.port == "display" {
        let base = r.point_column(&n, "base")?;
        let vector = r.point_column(&n, "vector")?;
        let count = longest([base.len(), vector.len()]);
        let arrows = (0..count)
            .map(|i| {
                Some(PreviewVector {
                    base: base.item(i)?,
                    vector: vector.item(i)?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| bad(&pin.node, "vector display inputs do not match"))?;
        if arrows.iter().any(|a| !finite_point(a.base + a.vector)) {
            return Err(bad(&pin.node, "vector display endpoint is non-finite"));
        }
        ExactPreviewVisualValue::Vectors(arrows)
    } else {
        return Ok(None);
    };
    Ok(Some(ExactPreviewVisual {
        pin: pin.clone(),
        value,
    }))
}
