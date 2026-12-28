//! Passive native pole and Greville lattice inspection; no model mutation.
use super::command::KernelEntityV2;
use super::native_curve_controls::{canonical_control_index, curve_controls, greville_parameter};
use super::{BrepBodyV2, Curve3D, Face, ShellKind, Surface3D};
use crate::NurbsSurface;
use serde::Serialize;
use tomo_geom::Vec3;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlLattice {
    entity_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    face_id: Option<String>,
    kind: &'static str,
    dimensions: Vec<usize>,
    degree: Vec<usize>,
    knots: Vec<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    closed: Option<bool>,
    controls: Vec<LatticePoint>,
    source: &'static str,
    editable: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LatticePoint {
    index: usize,
    u_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    v_index: Option<usize>,
    position: [f64; 3],
    weight: f64,
    greville: GrevillePoint,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    aliases: Vec<usize>,
}
#[derive(Serialize)]
struct GrevillePoint {
    parameter: Vec<f64>,
    position: [f64; 3],
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn greville(knots: &[f64], degree: usize, index: usize) -> f64 {
    if degree == 0 {
        knots[index]
    } else {
        knots[index + 1..=index + degree].iter().sum::<f64>() / degree as f64
    }
}

fn curve_lattice(id: String, source: &Curve3D) -> Option<ControlLattice> {
    let curve = curve_controls(source).ok()?;
    let n = curve.control_points.len();
    let mut aliases = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for i in 0..n {
        aliases
            .entry(canonical_control_index(&curve, i))
            .or_default()
            .push(i);
    }
    let controls = curve
        .control_points
        .iter()
        .enumerate()
        .map(|(i, cp)| {
            let canonical = canonical_control_index(&curve, i);
            let u = greville_parameter(&curve, canonical);
            LatticePoint {
                index: i,
                u_index: i,
                v_index: None,
                position: xyz(cp.pos),
                weight: cp.weight,
                greville: GrevillePoint {
                    parameter: vec![u],
                    position: xyz(curve.evaluate(u)),
                },
                aliases: aliases[&canonical]
                    .iter()
                    .copied()
                    .filter(|j| *j != i)
                    .collect(),
            }
        })
        .collect();
    Some(ControlLattice {
        entity_id: id,
        face_id: None,
        kind: "curve",
        dimensions: vec![n],
        degree: vec![curve.degree],
        knots: vec![curve.knots],
        closed: Some(curve.closed),
        controls,
        source: if matches!(source, Curve3D::NurbsCurve { .. }) {
            "stored_nurbs"
        } else {
            "analytic_derived"
        },
        editable: true,
    })
}

fn surface_lattice(
    body: &BrepBodyV2,
    face: &Face,
    surface: NurbsSurface,
    derived: bool,
    editable: bool,
) -> Option<ControlLattice> {
    let (nu, nv) = (surface.num_u, surface.num_v);
    let mut controls = Vec::with_capacity(nu * nv);
    for i in 0..nu {
        let u = greville(&surface.knots_u, surface.degree_u, i);
        for j in 0..nv {
            let v = greville(&surface.knots_v, surface.degree_v, j);
            let index = i * nv + j;
            let cp = surface.control_points.get(index)?;
            controls.push(LatticePoint {
                index,
                u_index: i,
                v_index: Some(j),
                weight: cp.weight,
                position: xyz(body.placement.world_point(cp.pos).ok()?),
                greville: GrevillePoint {
                    parameter: vec![u, v],
                    position: xyz(body.placement.world_point(surface.evaluate(u, v)).ok()?),
                },
                aliases: vec![],
            });
        }
    }
    Some(ControlLattice {
        entity_id: body.id.0.clone(),
        face_id: Some(face.id.0.clone()),
        kind: "surface",
        dimensions: vec![nu, nv],
        degree: vec![surface.degree_u, surface.degree_v],
        knots: vec![surface.knots_u, surface.knots_v],
        closed: None,
        controls,
        source: if derived {
            "analytic_derived"
        } else {
            "stored_nurbs"
        },
        editable,
    })
}

pub fn read_control_lattices(entity: &KernelEntityV2) -> Vec<ControlLattice> {
    match entity {
        KernelEntityV2::Curve{id,curve}=>curve_lattice(id.0.clone(),curve).into_iter().collect(),
        // SubD chart control points are not independent editable NURBS poles.
        KernelEntityV2::Body{body} if super::native_subd::candidate(body)=>Vec::new(),
        KernelEntityV2::Body{body}=>body.faces.iter().filter_map(|face|{
            // An analytic quad gets its certified native equivalent; other
            // trimmed stored carriers may be inspected without authoring.
            let supported=if matches!(body.shells.as_slice(),[shell] if shell.kind==ShellKind::Open) &&
                body.faces.len()==1 && face.outer_loop.is_some() {
                super::extra_surface_ops::wave5_local_surface(body).ok()
            } else {None};
            match &face.surface {
                Surface3D::NurbsSurface{surface}=>surface_lattice(body,face,surface.clone(),false,
                    supported.is_some()&&body.faces.len()==1),
                Surface3D::Plane{..} if body.faces.len()==1=>surface_lattice(body,face,supported?,true,true),
                _=>None,
            }
        }).collect(),
        _=>vec![],
    }
}
