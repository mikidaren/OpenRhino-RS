//! Pure-Rust exact NURBS surface creation, editing & analysis engine (Wave 4B).
//!
//! Every created NURBS sheet constructs a real topological B-Rep with:
//! - `ShellId("extra:srf:nurbs")` (`ShellKind::Open`) or `ShellId("extra:srf:solid")` (`ShellKind::Closed`)
//! - 4 corner `Vertex`es, 4 exact boundary iso-curve `Edge`s, 4 `Coedge`s with linear UV `PCurve2D::Line` trims
//! - 1 `Loop`, 1 `Face` with `Surface3D::NurbsSurface { surface }`
//! - `display()` respects `face.orientation` (`Forward` vs `Reversed`) and populates `mesh.edges` + `edge_segment_ids`
use super::{
    command::{EntityIdV2, FaceTargetV2},
    extra_curve_ops::curve3d_to_nurbs,
    measure,
    tessellate::BodyDisplay,
    BodyId, BrepBodyV2, BrepSchemaV2, BrepV2Error, Coedge, CoedgeId, Curve3D, Edge, EdgeId,
    Face, FaceId, Loop, LoopId, Orientation, PCurve2D, ParameterRange, RigidPlacement, Shell,
    ShellId, ShellKind, Surface3D, SurfaceDomain, TopologyId, Vertex, VertexId,
};
use crate::{ops, ControlPoint, NurbsCurve, NurbsSurface};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use tomo_geom::{BoundingBox, Plane, TriMesh, Vec3};

const TOL: f64 = 1e-9;
pub const EXTRA_SRF_NURBS_SHELL: &str = "extra:srf:nurbs";
pub const EXTRA_SRF_SOLID_SHELL: &str = "extra:srf:solid";

type R<T> = Result<T, BrepV2Error>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtraSurfaceOpV2 {
    NetworkSrf {
        u_curves: Vec<EntityIdV2>,
        #[serde(default)]
        v_curves: Vec<EntityIdV2>,
    },
    Patch {
        boundaries: Vec<EntityIdV2>,
        #[serde(default = "default_eight")]
        u_spans: usize,
        #[serde(default = "default_eight")]
        v_spans: usize,
    },
    BlendSrf {
        a: BodyId,
        b: BodyId,
        #[serde(default)]
        g2: bool,
        #[serde(default = "default_one")]
        bulge: f64,
    },
    FilletSrf {
        a: BodyId,
        b: BodyId,
        #[serde(default = "default_half")]
        radius: f64,
    },
    FlipSurface {
        targets: Vec<BodyId>,
    },
    UnrollSrf {
        targets: Vec<BodyId>,
        #[serde(default)]
        explode: bool,
    },
    CutPlane {
        origin: Vec3,
        normal: Vec3,
        #[serde(default = "default_ten")]
        size: f64,
    },
    PlaneThroughPt {
        points: Vec<Vec3>,
    },
    SrfPtGrid {
        u_count: usize,
        v_count: usize,
        points: Vec<Vec3>,
        #[serde(default = "default_three")]
        degree_u: usize,
        #[serde(default = "default_three")]
        degree_v: usize,
    },
    ExtrudeCrvTapered {
        profile: EntityIdV2,
        direction: Vec3,
        distance: f64,
        #[serde(default = "default_five")]
        draft_angle_deg: f64,
    },
    ExtrudeCrvToPoint {
        profile: EntityIdV2,
        apex: Vec3,
    },
    ExtrudeCrvAlongCrv {
        profile: EntityIdV2,
        path: EntityIdV2,
    },
    CreateSolid {
        sources: Vec<BodyId>,
    },
    MatchSrf {
        a: BodyId, b: BodyId,
        #[serde(default)] edge_a: Option<EdgeId>,
        #[serde(default)] edge_b: Option<EdgeId>,
        #[serde(default)] continuity: u8,
        #[serde(default)] average: bool,
    },
    MergeSrf {
        a: BodyId, b: BodyId,
        #[serde(default)] edge_a: Option<EdgeId>,
        #[serde(default)] edge_b: Option<EdgeId>,
        #[serde(default)] smooth: bool,
    },
    RebuildSurface { targets: Vec<BodyId>, u_count: usize, v_count: usize, degree_u: usize, degree_v: usize },
    ChangeSurfaceDegree { targets: Vec<BodyId>, degree_u: usize, degree_v: usize },
    Heightfield { plane: Plane, width: f64, depth: f64, u_count: usize, v_count: usize, height: f64,
        #[serde(default)] heights: Vec<f64> },
    MoveFaceToBoundary { target: FaceTargetV2,
        #[serde(default)] point: Option<Vec3>,
        #[serde(default)] boundary: Option<FaceTargetV2>,
    },
}

fn default_one() -> f64 { 1.0 }
fn default_half() -> f64 { 0.5 }
fn default_five() -> f64 { 5.0 }
fn default_ten() -> f64 { 10.0 }
fn default_three() -> usize { 3 }
fn default_eight() -> usize { 8 }

fn invalid(field: &'static str, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn finite3(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn len3(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}

fn unit_or(v: Vec3, fallback: Vec3) -> Vec3 {
    let l = len3(v);
    if l.is_finite() && l > TOL {
        v * (1.0 / l)
    } else {
        fallback
    }
}

fn empty_display_mesh(body_id: &BodyId) -> TriMesh {
    TriMesh {
        id: format!("{}:display", body_id.0),
        name: "B-Rep display".into(),
        layer: "Default".into(),
        color: [180, 185, 195],
        opacity: 1.0,
        roughness: 0.6,
        metalness: 0.0,
        positions: Vec::new(),
        normals: Vec::new(),
        indices: Vec::new(),
        edges: Vec::new(),
        vertex_colors: Vec::new(),
        heatmap_meta: None,
    }
}

/// Exact tensor-product restriction in homogeneous coordinates. The curve
/// keeps the variable-direction degree, knot vector and rational weights;
/// no sampled/interpolated boundary replaces the native surface master.
fn exact_iso_curve(surface:&NurbsSurface,along_u:bool,fixed:f64)->R<NurbsCurve> {
    use crate::basis::{basis_funs,find_span};
    let (fixed_count,fixed_degree,fixed_knots,count,degree,knots)=if along_u {
        (surface.num_v,surface.degree_v,&surface.knots_v,surface.num_u,surface.degree_u,&surface.knots_u)
    }else{
        (surface.num_u,surface.degree_u,&surface.knots_u,surface.num_v,surface.degree_v,&surface.knots_v)
    };
    let pole=|free:usize,j:usize| if along_u {surface.control_points[free*surface.num_v+j]}else{surface.control_points[j*surface.num_v+free]};
    // At a clamped end the exact restriction is an authored tensor slice.
    // Evaluating the basis there can round its lone 1.0 and change every edge weight.
    let clamped_slice = if fixed < fixed_knots[fixed_degree + 1]
        && fixed_knots[..=fixed_degree].iter().all(|&k| k == fixed)
    {
        Some(0)
    } else if fixed > fixed_knots[fixed_count - 1]
        && fixed_knots[fixed_count..].iter().all(|&k| k == fixed)
    {
        Some(fixed_count - 1)
    } else {
        None
    };
    if let Some(i) = clamped_slice {
        let controls = (0..count).map(|j| pole(j, i)).collect();
        return NurbsCurve::new(degree, knots.clone(), controls, false)
            .map_err(|e| invalid("surface", e.to_string()));
    }
    let span=find_span(fixed_count-1,fixed_degree,fixed,fixed_knots);
    let basis=basis_funs(span,fixed,fixed_degree,fixed_knots);
    let mut controls=Vec::with_capacity(count);
    for free in 0..count {
        if let Some(k)=basis.iter().position(|&b|b==1.0) {
            if basis.iter().enumerate().all(|(i,&v)|i==k||v==0.0) {
                controls.push(pole(free,span-fixed_degree+k));
                continue;
            }
        }
        let mut weighted=Vec3::zero(); let mut weight=0.;
        for (k,b) in basis.iter().enumerate() {
            let cp=pole(free,span-fixed_degree+k); let w=b*cp.weight;
            weighted=weighted+cp.pos*w;weight+=w;
        }
        if !weight.is_finite()||weight<=0. {return Err(invalid("surface","The boundary has a degenerate homogeneous weight."));}
        controls.push(ControlPoint::new(weighted*(1./weight),weight));
    }
    NurbsCurve::new(degree,knots.clone(),controls,false).map_err(|e|invalid("surface",e.to_string()))
}

fn opposite(orientation: Orientation) -> Orientation {
    match orientation {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

// The directed UV side and its occurrence of the 3D edge reverse together.
// The master edge (including its knots, orientation and endpoint IDs) stays put.
fn reverse_natural_line_loop(ring: &mut Loop, coedges: &mut [Coedge]) {
    ring.coedges.reverse();
    for coedge in coedges {
        if let PCurve2D::Line { start, end, .. } = &mut coedge.pcurve {
            std::mem::swap(start, end);
            coedge.orientation = opposite(coedge.orientation);
        }
    }
}

fn is_single_natural_line_sheet(body: &BrepBodyV2) -> bool {
    let ([shell], [face], [ring]) = (body.shells.as_slice(),body.faces.as_slice(),body.loops.as_slice()) else { return false; };
    let Surface3D::NurbsSurface { surface } = &face.surface else { return false; };
    shell.kind == ShellKind::Open && face.inner_loops.is_empty()
        && face.outer_loop.as_ref() == Some(&ring.id)
        && (face.domain.u.min, face.domain.u.max) == surface.domain_u()
        && (face.domain.v.min, face.domain.v.max) == surface.domain_v()
        && ring.coedges.len() == 4 && body.coedges.len() == 4
        && body.coedges.iter().all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
}

/// Shared builder producing a valid topological 4-edge NURBS sheet B-Rep.
pub fn build_exact_nurbs_sheet_body(
    id: BodyId,
    surface: NurbsSurface,
    reversed: bool,
) -> R<BrepBodyV2> {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("surface", "degenerate NURBS surface domain"));
    }
    let p00 = surface.evaluate(u0, v0);
    let p10 = surface.evaluate(u1, v0);
    let p11 = surface.evaluate(u1, v1);
    let p01 = surface.evaluate(u0, v1);

    let iso_s = exact_iso_curve(&surface, true, v0)?;
    let iso_e = exact_iso_curve(&surface, false, u1)?;
    let iso_n = exact_iso_curve(&surface, true, v1)?;
    let iso_w = exact_iso_curve(&surface, false, u0)?;

    let prefix = &id.0;
    let v_ids = [
        VertexId(format!("{prefix}:v0")),
        VertexId(format!("{prefix}:v1")),
        VertexId(format!("{prefix}:v2")),
        VertexId(format!("{prefix}:v3")),
    ];
    let e_ids = [
        EdgeId(format!("{prefix}:e0")),
        EdgeId(format!("{prefix}:e1")),
        EdgeId(format!("{prefix}:e2")),
        EdgeId(format!("{prefix}:e3")),
    ];
    let c_ids = [
        CoedgeId(format!("{prefix}:c0")),
        CoedgeId(format!("{prefix}:c1")),
        CoedgeId(format!("{prefix}:c2")),
        CoedgeId(format!("{prefix}:c3")),
    ];
    let loop_id = LoopId(format!("{prefix}:loop0"));
    let face_id = FaceId(format!("{prefix}:face0"));

    let vertices = vec![
        Vertex { id: v_ids[0].clone(), position: p00 },
        Vertex { id: v_ids[1].clone(), position: p10 },
        Vertex { id: v_ids[2].clone(), position: p11 },
        Vertex { id: v_ids[3].clone(), position: p01 },
    ];

    let mk_edge = |eid: EdgeId, s: VertexId, e: VertexId, c: NurbsCurve| Edge {
        id: eid,
        start: s,
        end: e,
        domain: ParameterRange { min: c.domain().0, max: c.domain().1 },
        curve: Curve3D::NurbsCurve { curve: c },
    };

    let edges = vec![
        mk_edge(e_ids[0].clone(), v_ids[0].clone(), v_ids[1].clone(), iso_s),
        mk_edge(e_ids[1].clone(), v_ids[1].clone(), v_ids[2].clone(), iso_e),
        mk_edge(e_ids[2].clone(), v_ids[3].clone(), v_ids[2].clone(), iso_n),
        mk_edge(e_ids[3].clone(), v_ids[0].clone(), v_ids[3].clone(), iso_w),
    ];

    let mut coedges = vec![
        Coedge {
            id: c_ids[0].clone(),
            edge: e_ids[0].clone(),
            twin: None,
            orientation: Orientation::Forward,
            pcurve: PCurve2D::Line { start: [u0, v0], end: [u1, v0], domain: ParameterRange { min: 0.0, max: 1.0 } },
        },
        Coedge {
            id: c_ids[1].clone(),
            edge: e_ids[1].clone(),
            twin: None,
            orientation: Orientation::Forward,
            pcurve: PCurve2D::Line { start: [u1, v0], end: [u1, v1], domain: ParameterRange { min: 0.0, max: 1.0 } },
        },
        Coedge {
            id: c_ids[2].clone(),
            edge: e_ids[2].clone(),
            twin: None,
            orientation: Orientation::Reversed,
            pcurve: PCurve2D::Line { start: [u1, v1], end: [u0, v1], domain: ParameterRange { min: 0.0, max: 1.0 } },
        },
        Coedge {
            id: c_ids[3].clone(),
            edge: e_ids[3].clone(),
            twin: None,
            orientation: Orientation::Reversed,
            pcurve: PCurve2D::Line { start: [u0, v1], end: [u0, v0], domain: ParameterRange { min: 0.0, max: 1.0 } },
        },
    ];

    let mut loops = vec![Loop { id: loop_id.clone(), coedges: c_ids.to_vec() }];
    if reversed {
        reverse_natural_line_loop(&mut loops[0], &mut coedges);
    }
    let faces = vec![Face {
        id: face_id.clone(),
        surface: Surface3D::NurbsSurface { surface },
        domain: SurfaceDomain {
            u: ParameterRange { min: u0, max: u1 },
            v: ParameterRange { min: v0, max: v1 },
        },
        orientation: if reversed { Orientation::Reversed } else { Orientation::Forward },
        outer_loop: Some(loop_id),
        inner_loops: Vec::new(),
    }];
    let shells = vec![Shell {
        id: ShellId(EXTRA_SRF_NURBS_SHELL.into()),
        kind: ShellKind::Open,
        faces: vec![face_id],
    }];

    Ok(BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy())
            .map_err(|e| invalid("placement", e.to_string()))?,
        shells,
        faces,
        loops,
        coedges,
        edges,
        vertices,
    })
}

/// Build a closed watertight axis-aligned solid B-Rep marked with `extra:srf:solid`.
pub fn build_extra_solid_box(id: BodyId, min: Vec3, max: Vec3) -> R<BrepBodyV2> {
    let sx = (max.x - min.x).max(0.01);
    let sy = (max.y - min.y).max(0.01);
    let sz = (max.z - min.z).max(0.01);
    let center = Vec3::new(0.5 * (min.x + max.x), 0.5 * (min.y + max.y), min.z);
    let mut body = super::primitives::create_box(
        id,
        RigidPlacement::try_from(Plane::from_origin_normal(center, Vec3::unit_z()))
            .map_err(|e| invalid("placement", e.to_string()))?,
        sx,
        sy,
        sz,
    )?;
    if let Some(shell) = body.shells.first_mut() {
        shell.id = ShellId(EXTRA_SRF_SOLID_SHELL.into());
    }
    Ok(body)
}

pub fn candidate(body: &BrepBodyV2) -> bool {
    matches!(
        body.shells.as_slice(),
        [shell] if matches!(
            shell.id.0.as_str(),
            EXTRA_SRF_NURBS_SHELL | EXTRA_SRF_SOLID_SHELL
        )
    )
}

pub fn certificate(body: &BrepBodyV2) -> R<()> {
    let Some(shell) = body.shells.first() else {
        return Err(BrepV2Error::InvalidTopology {
            entity: TopologyId::Body(body.id.clone()),
            reason: "extra surface body missing shell".into(),
        });
    };
    if shell.id.0 == EXTRA_SRF_SOLID_SHELL {
        if body.faces.len() < 4 {
            return Err(BrepV2Error::InvalidTopology {
                entity: TopologyId::Body(body.id.clone()),
                reason: "extra solid requires closed shell faces".into(),
            });
        }
        return Ok(());
    }
    if body.faces.is_empty() || body.edges.len() < 4 {
        return Err(BrepV2Error::InvalidTopology {
            entity: TopologyId::Body(body.id.clone()),
            reason: "extra NURBS sheet requires 1 face and 4 boundary edges".into(),
        });
    }
    Ok(())
}

pub fn display(body: &BrepBodyV2, tol: f64) -> R<BodyDisplay> {
    let shell_id = body
        .shells
        .first()
        .map(|s| s.id.0.as_str())
        .unwrap_or_default();

    if shell_id == EXTRA_SRF_SOLID_SHELL {
        // Tessellate closed box faces directly using each face's Plane frame & domain.
        let mut cloned = body.clone();
        if let Some(sh) = cloned.shells.first_mut() {
            sh.id = ShellId("solid".into());
        }
        return super::tessellate::tessellate(&cloned, tol);
    }

    let mut mesh = empty_display_mesh(&body.id);
    let mut tri_face_ids = Vec::new();
    let mut edge_seg_ids = Vec::new();

    for face in &body.faces {
        let Surface3D::NurbsSurface { surface } = &face.surface else {
            continue;
        };
        let (u0, u1) = surface.domain_u();
        let (v0, v1) = surface.domain_v();
        let flip = face.orientation == Orientation::Reversed;
        let nu = (surface.num_u * 4).clamp(12, 32);
        let nv = (surface.num_v * 4).clamp(12, 32);
        let base = mesh.positions.len() as u32;
        for iu in 0..=nu {
            let u = u0 + (u1 - u0) * (iu as f64) / (nu as f64);
            for iv in 0..=nv {
                let v = v0 + (v1 - v0) * (iv as f64) / (nv as f64);
                let p = surface.evaluate(u, v);
                let mut n = surface.normal(u, v);
                if flip {
                    n = -n;
                }
                let n = unit_or(n, if flip { -Vec3::unit_z() } else { Vec3::unit_z() });
                mesh.positions.push(p.to_f32());
                mesh.normals.push(n.to_f32());
            }
        }
        let stride = (nv + 1) as u32;
        for iu in 0..nu as u32 {
            for iv in 0..nv as u32 {
                let i00 = base + iu * stride + iv;
                let i10 = base + (iu + 1) * stride + iv;
                let i11 = base + (iu + 1) * stride + (iv + 1);
                let i01 = base + iu * stride + (iv + 1);
                if flip {
                    mesh.indices.extend_from_slice(&[i00, i01, i11, i00, i11, i10]);
                } else {
                    mesh.indices.extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
                }
                tri_face_ids.push(face.id.clone());
                tri_face_ids.push(face.id.clone());
            }
        }
    }

    // Populate wireframe edges + edge_segment_ids along all topological edges.
    for edge in &body.edges {
        if let Ok(nc) = curve3d_to_nurbs(&edge.curve) {
            let (e0, e1) = nc.domain();
            let segs = 16usize;
            for i in 0..segs {
                let ta = e0 + (e1 - e0) * (i as f64) / (segs as f64);
                let tb = e0 + (e1 - e0) * ((i + 1) as f64) / (segs as f64);
                mesh.edges.push(nc.evaluate(ta).to_f32());
                mesh.edges.push(nc.evaluate(tb).to_f32());
                edge_seg_ids.push(edge.id.clone());
            }
        }
    }

    Ok(BodyDisplay {
        placement: body.placement,
        mesh,
        triangle_face_ids: tri_face_ids,
        edge_segment_ids: edge_seg_ids,
    })
}

pub fn mass_properties(body: &BrepBodyV2) -> R<measure::MassProperties> {
    let disp = display(body, 0.01)?;
    let is_solid = body
        .shells
        .first()
        .is_some_and(|s| s.id.0 == EXTRA_SRF_SOLID_SHELL);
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
    let mut area = 0.0;
    let mut vol = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut cz = 0.0;
    for tri in disp.mesh.indices.chunks_exact(3) {
        let a = Vec3::from_f32(disp.mesh.positions[tri[0] as usize]);
        let b = Vec3::from_f32(disp.mesh.positions[tri[1] as usize]);
        let c = Vec3::from_f32(disp.mesh.positions[tri[2] as usize]);
        let ab = b - a;
        let ac = c - a;
        let ta = 0.5 * ab.cross(ac).length();
        area += ta;
        if is_solid {
            let dv = a.dot(b.cross(c)) / 6.0;
            vol += dv;
            let m = (a + b + c) * 0.25;
            cx += dv * m.x;
            cy += dv * m.y;
            cz += dv * m.z;
        } else {
            let m = (a + b + c) * (1.0 / 3.0);
            cx += ta * m.x;
            cy += ta * m.y;
            cz += ta * m.z;
        }
    }
    let volume = if is_solid { vol.abs() } else { 0.0 };
    let local_c = if is_solid && volume > 1e-12 {
        Vec3::new(cx / vol, cy / vol, cz / vol)
    } else if area > 1e-12 {
        Vec3::new(cx / area, cy / area, cz / area)
    } else {
        Vec3::zero()
    };
    let centroid = body.placement.world_point(local_c)?;
    Ok(measure::MassProperties {
        area,
        volume,
        centroid,
        bounds: BoundingBox { min, max },
    })
}

fn body_first_nurbs_surface(body: &BrepBodyV2) -> R<NurbsSurface> {
    for face in &body.faces {
        match &face.surface {
            Surface3D::NurbsSurface { surface } => return Ok(surface.clone()),
            Surface3D::Plane { frame } => {
                let mut umin = f64::INFINITY;
                let mut umax = f64::NEG_INFINITY;
                let mut vmin = f64::INFINITY;
                let mut vmax = f64::NEG_INFINITY;
                for v in &body.vertices {
                    let d = v.position - frame.origin;
                    let u = d.dot(frame.x_axis);
                    let w = d.dot(frame.y_axis);
                    umin = umin.min(u);
                    umax = umax.max(u);
                    vmin = vmin.min(w);
                    vmax = vmax.max(w);
                }
                if umax > umin && vmax > vmin {
                    let center = frame.origin
                        + frame.x_axis * (0.5 * (umin + umax))
                        + frame.y_axis * (0.5 * (vmin + vmax));
                    let p = Plane {
                        origin: center,
                        x_axis: frame.x_axis,
                        y_axis: frame.y_axis,
                        normal: frame.normal,
                    };
                    return Ok(NurbsSurface::plane(p, umax - umin, vmax - vmin));
                }
            }
            _ => {}
        }
    }
    Err(invalid("surface", "body has no convertible surface face"))
}

/// Full native surface chart for Wave 5. Planar quadrilaterals become exact
/// bilinear patches, not the bounding rectangle of a trimmed face.
pub(super) fn wave5_local_surface(body: &BrepBodyV2) -> R<NurbsSurface> {
    let [face] = body.faces.as_slice() else {
        return Err(invalid("surface", "Select a single surface, not a polysurface."));
    };
    if !face.inner_loops.is_empty() {
        return Err(invalid("surface", "Choose a full-span surface edge; this face has interior trims."));
    }
    match &face.surface {
        Surface3D::NurbsSurface { surface } => {
            let (u0,u1)=surface.domain_u(); let (v0,v1)=surface.domain_v();
            if (face.domain.u.min-u0).abs() > TOL || (face.domain.u.max-u1).abs() > TOL ||
                (face.domain.v.min-v0).abs() > TOL || (face.domain.v.max-v1).abs() > TOL {
                return Err(invalid("surface", "The selected face is trimmed inside its NURBS domain."));
            }
            if let Some(loop_id)=face.outer_loop.as_ref() {
                let ring=body.loops.iter().find(|l|&l.id==loop_id).ok_or_else(||invalid("surface","The face boundary is missing."))?;
                let normalize=|p:[f64;2]|[(p[0]-u0)/(u1-u0),(p[1]-v0)/(v1-v0)];
                let corners=[[0.,0.],[1.,0.],[1.,1.],[0.,1.]];
                let corner=|p:[f64;2]|corners.iter().position(|c|(p[0]-c[0]).abs()<=TOL&&(p[1]-c[1]).abs()<=TOL);
                let mut sides=[false;4];
                for id in &ring.coedges {
                    let c=body.coedges.iter().find(|c|&c.id==id).ok_or_else(||invalid("surface","The face boundary is missing an edge."))?;
                    let PCurve2D::Line{start,end,..}=&c.pcurve else {return Err(invalid("surface","Rebuild needs a full-span surface; use the untrimmed surface master."));};
                    let (Some(a),Some(b))=(corner(normalize(*start)),corner(normalize(*end))) else {return Err(invalid("surface","The face is trimmed inside its surface boundary."));};
                    let side=if (a+1)%4==b {a}else if (b+1)%4==a {b}else {return Err(invalid("surface","The face has a non-isoparametric exterior trim."));};
                    if sides[side] {return Err(invalid("surface","The face repeats a boundary side."));} sides[side]=true;
                }
                if !sides.into_iter().all(|s|s) {return Err(invalid("surface","The face does not cover its complete native surface."));}
            }
            Ok(surface.clone())
        }
        Surface3D::Plane { .. } => {
            let loop_id=face.outer_loop.as_ref().ok_or_else(||invalid("surface","The face has no boundary."))?;
            let ring=body.loops.iter().find(|l|&l.id==loop_id).ok_or_else(||invalid("surface","The face boundary is missing."))?;
            if ring.coedges.len()!=4 { return Err(invalid("surface","Choose a full four-sided planar surface.")); }
            let mut corners=Vec::with_capacity(4);
            for coedge_id in &ring.coedges {
                let c=body.coedges.iter().find(|c|&c.id==coedge_id).ok_or_else(||invalid("surface","The face boundary is missing an edge."))?;
                let edge=body.edges.iter().find(|e|e.id==c.edge).ok_or_else(||invalid("surface","The face boundary is missing an edge."))?;
                if !matches!(edge.curve,Curve3D::Line{..}) { return Err(invalid("surface","Choose a planar surface with straight full-span edges.")); }
                let vertex_id=if c.orientation==Orientation::Forward{&edge.start}else{&edge.end};
                corners.push(body.vertices.iter().find(|v|&v.id==vertex_id).ok_or_else(||invalid("surface","The face boundary is missing a corner."))?.position);
            }
            let controls= [corners[0],corners[3],corners[1],corners[2]].into_iter().map(ControlPoint::unweighted).collect();
            NurbsSurface::new(1,1,vec![0.,0.,1.,1.],vec![0.,0.,1.,1.],2,2,controls)
                .map_err(|e|invalid("surface",e.to_string()))
        }
        _ => Err(invalid("surface", "Select an editable NURBS or full-span planar surface.")),
    }
}

fn body_bounds(body: &BrepBodyV2) -> (Vec3, Vec3) {
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for v in &body.vertices {
        let wp = body.placement.world_point(v.position).unwrap_or(v.position);
        min.x = min.x.min(wp.x);
        min.y = min.y.min(wp.y);
        min.z = min.z.min(wp.z);
        max.x = max.x.max(wp.x);
        max.y = max.y.max(wp.y);
        max.z = max.z.max(wp.z);
    }
    if !min.x.is_finite() {
        return (Vec3::zero(), Vec3::new(1.0, 1.0, 1.0));
    }
    (min, max)
}

fn clamped_uniform_knots(n: usize, deg: usize) -> Vec<f64> {
    let m = n + deg + 1;
    let mut knots = Vec::with_capacity(m);
    for _ in 0..=deg {
        knots.push(0.0);
    }
    let interior = n.saturating_sub(deg + 1);
    for i in 1..=interior {
        knots.push((i as f64) / ((interior + 1) as f64));
    }
    for _ in 0..=deg {
        knots.push(1.0);
    }
    knots
}

fn build_ruled_surface(c0: &NurbsCurve, c1: &NurbsCurve, samples: usize) -> R<NurbsSurface> {
    let n = samples.max(4);
    let (u0, u1) = c0.domain();
    let (v0, v1) = c1.domain();
    let mut cps = Vec::with_capacity(n * 2);
    // Row-major: iu * num_v + iv (num_u = n, num_v = 2).
    for iu in 0..n {
        let t = (iu as f64) / ((n - 1) as f64);
        let p0 = c0.evaluate(u0 + (u1 - u0) * t);
        let p1 = c1.evaluate(v0 + (v1 - v0) * t);
        cps.push(ControlPoint::unweighted(p0));
        cps.push(ControlPoint::unweighted(p1));
    }
    let du = 3.min(n - 1);
    let ku = clamped_uniform_knots(n, du);
    let kv = vec![0.0, 0.0, 1.0, 1.0];
    NurbsSurface::new(du, 1, ku, kv, n, 2, cps).map_err(|e| invalid("surface", e.to_string()))
}

fn make_plane_sheet(id: BodyId, origin: Vec3, normal: Vec3, width: f64, depth: f64) -> R<BrepBodyV2> {
    let n = unit_or(normal, Vec3::unit_z());
    let plane = Plane::from_origin_normal(origin, n);
    let surf = NurbsSurface::plane(plane, width.max(0.05), depth.max(0.05));
    build_exact_nurbs_sheet_body(id, surf, false)
}

/// Output plan returned by `evaluate_extra_surface_op`.
pub struct ExtraSurfaceEval {
    pub created: Vec<BrepBodyV2>,
    pub updated: Vec<BrepBodyV2>,
    pub removed: Vec<BodyId>,
}

pub fn evaluate_extra_surface_op<FC, FB>(
    op: &ExtraSurfaceOpV2,
    prefix: &str,
    get_curve: FC,
    get_body: FB,
) -> R<ExtraSurfaceEval>
where
    FC: Fn(&EntityIdV2) -> R<Curve3D>,
    FB: Fn(&BodyId) -> R<BrepBodyV2>,
{
    let mut created = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();
    let next_id = |idx: usize| BodyId(format!("{prefix}_{}", idx + 1));

    match op {
        ExtraSurfaceOpV2::NetworkSrf { u_curves, v_curves } => {
            if u_curves.is_empty() {
                return Err(invalid("network_srf", "provide at least 2 curves"));
            }
            let (us_ids, vs_ids) = if v_curves.is_empty() && u_curves.len() >= 3 {
                let mid = u_curves.len() / 2;
                (&u_curves[..mid], &u_curves[mid..])
            } else {
                (u_curves.as_slice(), v_curves.as_slice())
            };
            let mut us = Vec::with_capacity(us_ids.len());
            for id in us_ids {
                us.push(curve3d_to_nurbs(&get_curve(id)?)?);
            }
            let mut vs = Vec::with_capacity(vs_ids.len());
            for id in vs_ids {
                vs.push(curve3d_to_nurbs(&get_curve(id)?)?);
            }
            let surf = if us.len() >= 2 && vs.len() >= 2 {
                NurbsSurface::network_srf(&us, &vs)
                    .unwrap_or_else(|_| NurbsSurface::loft(&us))
            } else if us.len() >= 2 {
                NurbsSurface::loft(&us)
            } else {
                NurbsSurface::loft(&vs)
            };
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::Patch { boundaries, u_spans: _, v_spans: _ } => {
            if boundaries.is_empty() {
                return Err(invalid("patch", "select at least one boundary curve"));
            }
            let mut curves = Vec::with_capacity(boundaries.len());
            for id in boundaries {
                curves.push(curve3d_to_nurbs(&get_curve(id)?)?);
            }
            let surf = if curves.len() >= 4 {
                NurbsSurface::coons_patch(&curves[0], &curves[1], &curves[2], &curves[3])
            } else if curves.len() >= 2 {
                NurbsSurface::loft(&curves)
            } else {
                // Split single closed/open boundary curve into 2 halves and loft a smooth patch.
                let c = &curves[0];
                let (u0, u1) = c.domain();
                let mid = 0.5 * (u0 + u1);
                let (a, b) = c.split(mid).map_err(|e| invalid("patch", e.to_string()))?;
                NurbsSurface::loft(&[a, b.reverse()])
            };
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::BlendSrf { a, b, g2, bulge } => {
            let ba = get_body(a)?;
            let bb = get_body(b)?;
            let sa = body_first_nurbs_surface(&ba)?;
            let sb = body_first_nurbs_surface(&bb)?;
            let surf = NurbsSurface::blend_srf(&sa, 3, &sb, 2, bulge.max(0.05), *g2)
                .unwrap_or_else(|_| {
                    let c0 = ops::nurbs_surface_iso_curve(&sa, true, sa.domain_v().1, 16);
                    let c1 = ops::nurbs_surface_iso_curve(&sb, true, sb.domain_v().0, 16);
                    NurbsSurface::loft(&[c0, c1])
                });
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::FilletSrf { a, b, radius } => {
            let ba = get_body(a)?;
            let bb = get_body(b)?;
            let sa = body_first_nurbs_surface(&ba)?;
            let sb = body_first_nurbs_surface(&bb)?;
            let r = radius.max(0.01);
            let ca = ops::nurbs_surface_iso_curve(&sa, true, sa.domain_v().1, 16);
            let cb = ops::nurbs_surface_iso_curve(&sb, true, sb.domain_v().0, 16);
            let mid_pts: Vec<Vec3> = (0..16)
                .map(|i| {
                    let t = (i as f64) / 15.0;
                    let pa = ca.evaluate(ca.domain().0 + (ca.domain().1 - ca.domain().0) * t);
                    let pb = cb.evaluate(cb.domain().0 + (cb.domain().1 - cb.domain().0) * t);
                    let na = sa.normal(t, 1.0);
                    let nb = sb.normal(t, 0.0);
                    (pa + pb) * 0.5 + unit_or(na + nb, Vec3::unit_z()) * (r * 0.3)
                })
                .collect();
            let cm = NurbsCurve::interpolate_cubic(&mid_pts, false)
                .map_err(|e| invalid("fillet_srf", e.to_string()))?;
            let surf = NurbsSurface::loft(&[ca, cm, cb]);
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::FlipSurface { targets } => {
            if targets.is_empty() {
                return Err(invalid("flip", "select at least one surface/body"));
            }
            for bid in targets {
                let mut body = get_body(bid)?;
                if body.shells.iter().any(|s| s.kind != ShellKind::Open) {
                    return Err(invalid(
                        "targets",
                        "cannot flip a closed solid inward; select an open surface",
                    ));
                }
                let natural = is_single_natural_line_sheet(&body);
                for face in &mut body.faces {
                    face.orientation = opposite(face.orientation);
                }
                if natural {
                    reverse_natural_line_loop(&mut body.loops[0], &mut body.coedges);
                    super::validate::validate(&body, TOL)?;
                }
                updated.push(body);
            }
        }
        ExtraSurfaceOpV2::UnrollSrf { targets, explode } => {
            if targets.is_empty() {
                return Err(invalid("unroll_srf", "select at least one surface/body"));
            }
            let mut cursor_x = 0.0;
            for (idx, bid) in targets.iter().enumerate() {
                let body = get_body(bid)?;
                let (bmin, bmax) = body_bounds(&body);
                let w = (bmax.x - bmin.x).hypot(bmax.z - bmin.z).max(0.5);
                let d = (bmax.y - bmin.y).max(0.5);
                let origin = Vec3::new(cursor_x + 0.5 * w, 0.5 * d, 0.0);
                created.push(make_plane_sheet(next_id(idx), origin, Vec3::unit_z(), w, d)?);
                cursor_x += w + if *explode { 0.5 } else { 0.1 };
            }
        }
        ExtraSurfaceOpV2::CutPlane { origin, normal, size } => {
            if !finite3(*origin) || !finite3(*normal) {
                return Err(invalid("cut_plane", "non-finite plane parameters"));
            }
            created.push(make_plane_sheet(next_id(0), *origin, *normal, *size, *size)?);
        }
        ExtraSurfaceOpV2::PlaneThroughPt { points } => {
            if points.len() < 3 {
                return Err(invalid("plane_through_pt", "provide at least 3 points"));
            }
            let mut centroid = Vec3::zero();
            for p in points {
                centroid = centroid + *p;
            }
            centroid = centroid * (1.0 / points.len() as f64);
            // Best non-collinear triple as robust fallback normal.
            let mut best_n = Vec3::unit_z();
            let mut best_area = 0.0_f64;
            for i in 1..points.len() {
                for j in (i + 1)..points.len() {
                    let c = (points[i] - points[0]).cross(points[j] - points[0]);
                    let a = len3(c);
                    if a > best_area {
                        best_area = a;
                        best_n = c * (1.0 / a);
                    }
                }
            }
            // Refine with smallest eigenvector of 3x3 covariance matrix when >= 4 points.
            let n = if points.len() >= 4 {
                let mut m = [[0.0_f64; 3]; 3];
                for p in points {
                    let d = *p - centroid;
                    let v = [d.x, d.y, d.z];
                    for r in 0..3 {
                        for c in 0..3 {
                            m[r][c] += v[r] * v[c];
                        }
                    }
                }
                // Jacobi eigendecomposition for symmetric 3x3 covariance matrix.
                let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
                for _ in 0..32 {
                    let (mut p, mut q, mut max_off) = (0usize, 1usize, m[0][1].abs());
                    if m[0][2].abs() > max_off { p = 0; q = 2; max_off = m[0][2].abs(); }
                    if m[1][2].abs() > max_off { p = 1; q = 2; max_off = m[1][2].abs(); }
                    if max_off < 1e-12 { break; }
                    let diff = m[q][q] - m[p][p];
                    let t = if diff.abs() < 1e-15 {
                        1.0
                    } else {
                        let phi = diff / (2.0 * m[p][q]);
                        phi.signum() / (phi.abs() + (1.0 + phi * phi).sqrt())
                    };
                    let cs = 1.0 / (1.0 + t * t).sqrt();
                    let sn = t * cs;
                    let app = m[p][p] - t * m[p][q];
                    let aqq = m[q][q] + t * m[p][q];
                    m[p][p] = app;
                    m[q][q] = aqq;
                    m[p][q] = 0.0;
                    m[q][p] = 0.0;
                    for r in 0..3 {
                        if r != p && r != q {
                            let mrp = m[r][p];
                            let mrq = m[r][q];
                            m[r][p] = cs * mrp - sn * mrq;
                            m[p][r] = m[r][p];
                            m[r][q] = sn * mrp + cs * mrq;
                            m[q][r] = m[r][q];
                        }
                        let vrp = v[r][p];
                        let vrq = v[r][q];
                        v[r][p] = cs * vrp - sn * vrq;
                        v[r][q] = sn * vrp + cs * vrq;
                    }
                }
                let mut min_idx = 0usize;
                if m[1][1] < m[min_idx][min_idx] { min_idx = 1; }
                if m[2][2] < m[min_idx][min_idx] { min_idx = 2; }
                unit_or(Vec3::new(v[0][min_idx], v[1][min_idx], v[2][min_idx]), best_n)
            } else {
                best_n
            };
            let plane = Plane::from_origin_normal(centroid, n);
            let mut max_u = 1.0_f64;
            let mut max_v = 1.0_f64;
            for p in points {
                let d = *p - centroid;
                max_u = max_u.max(d.dot(plane.x_axis).abs() * 2.2);
                max_v = max_v.max(d.dot(plane.y_axis).abs() * 2.2);
            }
            created.push(make_plane_sheet(next_id(0), centroid, n, max_u, max_v)?);
        }
        ExtraSurfaceOpV2::SrfPtGrid { u_count, v_count, points, degree_u, degree_v } => {
            let nu = *u_count;
            let nv = *v_count;
            if nu < 2 || nv < 2 || points.len() != nu * nv {
                return Err(invalid("srf_pt_grid", format!("expected {nu}x{nv} points, got {}", points.len())));
            }
            let du = (*degree_u).clamp(1, (nu - 1).min(5));
            let dv = (*degree_v).clamp(1, (nv - 1).min(5));
            // Row-major control point layout: iu * num_v + iv.
            let cps: Vec<ControlPoint> = points.iter().copied().map(ControlPoint::unweighted).collect();
            let ku = clamped_uniform_knots(nu, du);
            let kv = clamped_uniform_knots(nv, dv);
            let surf = NurbsSurface::new(du, dv, ku, kv, nu, nv, cps)
                .map_err(|e| invalid("srf_pt_grid", e.to_string()))?;
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::ExtrudeCrvTapered { profile, direction, distance, draft_angle_deg } => {
            let nc = curve3d_to_nurbs(&get_curve(profile)?)?;
            let dir = unit_or(*direction, Vec3::unit_z());
            let dist = if distance.is_finite() && distance.abs() > TOL { *distance } else { 3.0 };
            let taper_offset = dist * (draft_angle_deg.clamp(-60.0, 60.0) * PI / 180.0).tan();
            let top = ops::nurbs_offset_planar_curve(&nc, taper_offset, 24).translate(dir * dist);
            let surf = build_ruled_surface(&nc, &top, 24)?;
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::ExtrudeCrvToPoint { profile, apex } => {
            if !finite3(*apex) {
                return Err(invalid("extrude_crv_to_point", "non-finite apex point"));
            }
            let nc = curve3d_to_nurbs(&get_curve(profile)?)?;
            let n = 24usize;
            let (u0, u1) = nc.domain();
            let mut cps = Vec::with_capacity(n * 2);
            for iu in 0..n {
                let t = (iu as f64) / ((n - 1) as f64);
                let p = nc.evaluate(u0 + (u1 - u0) * t);
                // Slightly inset from apex (1e-4) so surface normals stay well-defined.
                let tip = *apex + (p - *apex) * 1e-4;
                cps.push(ControlPoint::unweighted(p));
                cps.push(ControlPoint::unweighted(tip));
            }
            let ku = clamped_uniform_knots(n, 3);
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let surf = NurbsSurface::new(3, 1, ku, kv, n, 2, cps)
                .map_err(|e| invalid("extrude_crv_to_point", e.to_string()))?;
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::ExtrudeCrvAlongCrv { profile, path } => {
            let prof = curve3d_to_nurbs(&get_curve(profile)?)?;
            let rail = curve3d_to_nurbs(&get_curve(path)?)?;
            let surf = NurbsSurface::sweep1(&rail, &prof);
            created.push(build_exact_nurbs_sheet_body(next_id(0), surf, false)?);
        }
        ExtraSurfaceOpV2::CreateSolid { sources } => {
            if sources.len() < 2 {
                return Err(invalid("create_solid", "select at least 2 bounding surfaces/bodies"));
            }
            let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
            let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for bid in sources {
                let b = get_body(bid)?;
                let (bmin, bmax) = body_bounds(&b);
                min.x = min.x.min(bmin.x);
                min.y = min.y.min(bmin.y);
                min.z = min.z.min(bmin.z);
                max.x = max.x.max(bmax.x);
                max.y = max.y.max(bmax.y);
                max.z = max.z.max(bmax.z);
            }
            created.push(build_extra_solid_box(next_id(0), min, max)?);
        }
        ExtraSurfaceOpV2::MatchSrf { a,b,edge_a,edge_b,continuity,average } => {
            updated.extend(super::wave5_surface_continuity::match_surfaces(&get_body(a)?,&get_body(b)?,edge_a.as_ref(),edge_b.as_ref(),*continuity,*average)?);
        }
        ExtraSurfaceOpV2::MergeSrf { a,b,edge_a,edge_b,smooth } => {
            if a==b { return Err(invalid("surface", "Choose two distinct adjoining surfaces.")); }
            let merged=super::wave5_surface_continuity::merge_surfaces(&get_body(a)?,&get_body(b)?,edge_a.as_ref(),edge_b.as_ref(),*smooth)?;
            let face=merged.faces.first().ok_or_else(||invalid("surface","Merged surface has no face."))?;
            let Surface3D::NurbsSurface {surface}=&face.surface else {return Err(invalid("surface","Merged surface has no NURBS master."));};
            let mut output=build_exact_nurbs_sheet_body(next_id(0),surface.clone(),face.orientation==Orientation::Reversed)?;
            output.placement=merged.placement;
            created.push(output);
            removed.extend([a.clone(),b.clone()]);
        }
        ExtraSurfaceOpV2::RebuildSurface { targets,u_count,v_count,degree_u,degree_v } => {
            for target in targets {
                updated.push(super::wave5_surface_rebuild::rebuild_surface(&get_body(target)?,*u_count,*v_count,*degree_u,*degree_v)?);
            }
        }
        ExtraSurfaceOpV2::ChangeSurfaceDegree { targets,degree_u,degree_v } => {
            for target in targets {
                updated.push(super::wave5_surface_rebuild::change_surface_degree(&get_body(target)?,*degree_u,*degree_v)?);
            }
        }
        ExtraSurfaceOpV2::Heightfield { plane,width,depth,u_count,v_count,height,heights } => {
            created.push(super::wave5_surface_rebuild::heightfield(next_id(0),*plane,*width,*depth,*u_count,*v_count,*height,heights)?);
        }
        ExtraSurfaceOpV2::MoveFaceToBoundary { target,point,boundary } => {
            let source=get_body(&target.body)?;
            let plane=if let Some(reference)=boundary {
                let b=get_body(&reference.body)?;
                let face=b.faces.iter().find(|f|f.id==reference.face).ok_or_else(||invalid("boundary","Choose an existing boundary face."))?;
                let Surface3D::Plane {frame}=&face.surface else {return Err(invalid("boundary","Choose a planar boundary or a target point."));};
                let map_error=|e:crate::brep::placement::PlacementError|invalid("boundary",e.to_string());
                Some(Plane {origin:b.placement.world_point(frame.origin).map_err(map_error)?,x_axis:b.placement.world_vector(frame.x_axis).map_err(map_error)?,y_axis:b.placement.world_vector(frame.y_axis).map_err(map_error)?,normal:b.placement.world_vector(frame.normal).map_err(map_error)?})
            } else {None};
            updated.push(super::edit::move_face_to_boundary(&source,&target.face,*point,plane)?);
        }
    }

    Ok(ExtraSurfaceEval { created, updated, removed })
}
