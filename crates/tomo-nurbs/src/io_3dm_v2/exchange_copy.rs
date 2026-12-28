//! Explicit boundary-equivalent exchange copy. Source archive and history are
//! never edited. Standard 3DM UUID geometry handles and representation charts
//! are distinct from native TOMO identities; return their mapping explicitly.
use super::*;
use crate::brep::placement::RigidPlacement;
use crate::brep::v2::{
    self,
    command::{EntityIdV2, KernelEntityV2},
    session_document::*,
};
use crate::brep::v2::{
    BodyId, BrepBodyV2, CoedgeId, EdgeId, FaceId, LoopId, Orientation, PCurve2D, ParameterRange,
    ShellId, ShellKind, SurfaceDomain, VertexId,
};
use crate::{ControlPoint, NurbsSurface};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Plane;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const UNIT_PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
fn err(s: &str) -> BrepV2Error {
    unsupported(s)
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn canonical_body(src: &BrepBodyV2, uuid: &DocumentIdV2) -> R<BrepBodyV2> {
    v2::validate::validate(src, 1e-9)?;
    if (
        src.vertices.len(),
        src.edges.len(),
        src.coedges.len(),
        src.loops.len(),
        src.faces.len(),
    ) != (8, 12, 24, 6, 6)
        || !matches!(src.shells.as_slice(),[s]if s.kind==ShellKind::Outer)
        || src
            .faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }) || !f.inner_loops.is_empty())
    {
        return Err(err("exchange-copy initial profile requires an actual closed convex planar quadrilateral shell"));
    }
    let prefix = write_document::entity_text(write_document::uuid(uuid)?);
    let key = |k: &str, i: usize| format!("{prefix}:{k}:{i}");
    let vi: BTreeMap<_, _> = src
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (&v.id, i))
        .collect();
    let ei: BTreeMap<_, _> = src
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (&e.id, i))
        .collect();
    let ci: BTreeMap<_, _> = src
        .coedges
        .iter()
        .enumerate()
        .map(|(i, c)| (&c.id, i))
        .collect();
    let li: BTreeMap<_, _> = src
        .loops
        .iter()
        .enumerate()
        .map(|(i, l)| (&l.id, i))
        .collect();
    let mut b = src.clone();
    b.id = BodyId(prefix.clone());
    b.placement = RigidPlacement::try_from(Plane::xy())?;
    for (i, v) in b.vertices.iter_mut().enumerate() {
        v.id = VertexId(key("v", i));
    }
    for (i, e) in b.edges.iter_mut().enumerate() {
        let (a, z) = (vi[&e.start], vi[&e.end]);
        if e.domain != UNIT
            || e.curve
                != (Curve3D::Line {
                    start: src.vertices[a].position,
                    end: src.vertices[z].position,
                })
        {
            return Err(err("exchange-copy does not resample master edges"));
        }
        e.id = EdgeId(key("e", i));
        e.start = VertexId(key("v", a));
        e.end = VertexId(key("v", z));
    }
    for (i, c) in b.coedges.iter_mut().enumerate() {
        if !matches!(c.pcurve,PCurve2D::Line{domain,..}if domain==UNIT) {
            return Err(err("exchange-copy requires authored linear trims"));
        }
        c.id = CoedgeId(key("t", i));
        c.edge = EdgeId(key("e", ei[&c.edge]));
        c.twin = Some(CoedgeId(key(
            "t",
            ci[c.twin.as_ref().ok_or_else(|| err("open trim"))?],
        )));
    }
    for (i, l) in b.loops.iter_mut().enumerate() {
        l.id = LoopId(key("l", i));
        for c in &mut l.coedges {
            *c = CoedgeId(key("t", ci[c]));
        }
    }
    for (i, f) in b.faces.iter_mut().enumerate() {
        let original = &src.faces[i];
        let l = li[original
            .outer_loop
            .as_ref()
            .ok_or_else(|| err("missing outer ring"))?];
        let cs: [usize; 4] = src.loops[l]
            .coedges
            .iter()
            .map(|c| ci[c])
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| err("nonquadrilateral face"))?;
        let pts = cs.map(|j| {
            let c = &src.coedges[j];
            let e = &src.edges[ei[&c.edge]];
            src.vertices[vi[if c.orientation == Orientation::Forward {
                &e.start
            } else {
                &e.end
            }]]
            .position
        });
        // An axis-parallel affine quad is encoded as an exact cardinal plane
        // with origin at the fixed coordinate and zero in both varying axes.
        let cardinal = (0..3).find(|&k| pts.iter().all(|p| xyz(*p)[k] == xyz(pts[0])[k]));
        let affine =
            super::write_geometry::exact_bilinear_affine([pts[0], pts[3], pts[1], pts[2]])?;
        let (surface, domain, uv) = if affine {
            let k = cardinal
                .ok_or_else(|| err("exchange-copy does not round tilted affine plane charts"))?;
            let axes = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
            let raw = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
            let sign = xyz(raw)[k].signum();
            if sign == 0. {
                return Err(err("degenerate planar face"));
            }
            let normal = axes[k] * sign;
            let x = axes[(k + 1) % 3];
            let y = normal.cross(x);
            let frame = Plane {
                origin: axes[k] * xyz(pts[0])[k],
                x_axis: x,
                y_axis: y,
                normal,
            };
            let uv = pts.map(|p| [p.dot(x), p.dot(y)]);
            let span = |j| ParameterRange {
                min: uv.iter().map(|q| q[j]).fold(f64::INFINITY, f64::min),
                max: uv.iter().map(|q| q[j]).fold(f64::NEG_INFINITY, f64::max),
            };
            (
                Surface3D::Plane { frame },
                SurfaceDomain {
                    u: span(0),
                    v: span(1),
                },
                uv,
            )
        } else {
            let cp = [pts[0], pts[3], pts[1], pts[2]].map(|p| ControlPoint::new(p, 1.));
            let knots = vec![0., 0., 1., 1.];
            let surface = NurbsSurface::new(1, 1, knots.clone(), knots, 2, 2, cp.to_vec())?;
            (
                Surface3D::NurbsSurface { surface },
                UNIT_PATCH,
                [[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            )
        };
        f.id = FaceId(key("f", i));
        f.surface = surface;
        f.domain = domain;
        f.orientation = Orientation::Forward;
        f.outer_loop = Some(LoopId(key("l", l)));
        for j in 0..4 {
            b.coedges[cs[j]].pcurve = PCurve2D::Line {
                start: uv[j],
                end: uv[(j + 1) % 4],
                domain: UNIT,
            };
        }
    }
    b.shells[0].id = ShellId(key("s", 0));
    b.shells[0].faces = b.faces.iter().map(|f| f.id.clone()).collect();
    v2::validate::validate(&b, 1e-9)?;
    v2::validate::certify_convex_quad_boundary(&b)?;
    Ok(b)
}
#[derive(Debug, serde::Serialize)]
pub struct ExchangeCopyIdentity {
    pub original_object: DocumentIdV2,
    pub original_entity: EntityIdV2,
    pub geometry_object: DocumentIdV2,
    pub placement_definition: Option<DocumentIdV2>,
    pub original_placement: RigidPlacement,
    pub original_vertices: Vec<VertexId>,
    pub original_edges: Vec<EdgeId>,
    pub original_coedges: Vec<CoedgeId>,
    pub original_loops: Vec<LoopId>,
    pub original_faces: Vec<FaceId>,
    pub original_shells: Vec<ShellId>,
}
pub struct ExchangeCopyResult {
    pub bytes: Vec<u8>,
    pub identities: Vec<ExchangeCopyIdentity>,
    pub added_placement_definitions: usize,
}
fn allocate(ids: &mut BTreeSet<DocumentIdV2>, seq: &mut usize) -> DocumentIdV2 {
    loop {
        *seq += 1;
        let id = DocumentIdV2(format!("fffffffe-ffff-4fff-bfff-{:012x}", *seq));
        if ids.insert(id.clone()) {
            return id;
        }
    }
}
fn translation(p: Vec3) -> [[f64; 4]; 4] {
    [
        [1., 0., 0., p.x],
        [0., 1., 0., p.y],
        [0., 0., 1., p.z],
        [0., 0., 0., 1.],
    ]
}
/// Export a new standard exchange copy of explicitly admitted native metre
/// documents. All original raw material vertices/edges and original instance
/// transforms are retained; nonzero body placements stay factorized as a
/// new nested instance (not rounded into local vertex positions).
pub fn write_native_3dm_exchange_copy(
    session: &KernelSessionV2,
    version: Native3dmWriteVersion,
) -> R<ExchangeCopyResult> {
    let mut g = session
        .document_graph()
        .ok_or_else(|| err("exchange-copy needs explicit document graph"))?
        .clone();
    if g.unit_system != 4 || g.metres_per_unit != 1. || !g.source_omissions.is_empty() {
        return Err(err(
            "exchange-copy initial profile requires metres and no opaque source tables",
        ));
    }
    if g.objects.len() > 2048 {
        return Err(err("exchange-copy body budget exceeded"));
    }
    let mut ids = g
        .layers
        .iter()
        .map(|r| r.id.clone())
        .chain(g.materials.iter().map(|r| r.id.clone()))
        .chain(g.groups.iter().map(|r| r.id.clone()))
        .chain(g.definitions.iter().map(|r| r.id.clone()))
        .chain(g.objects.iter().map(|r| r.id.clone()))
        .chain(g.instances.iter().map(|r| r.id.clone()))
        .collect::<BTreeSet<_>>();
    let (mut seq, mut added) = (0, 0);
    let mut mapped = Vec::new();
    let mut roots = Vec::new();
    let mut model_seen = BTreeSet::new();
    let original = std::mem::take(&mut g.objects);
    for row in original {
        let entity = match &row.geometry {
            DocumentGeometryV2::SessionEntity { id } => {
                model_seen.insert(id.clone());
                session
                    .entity(id)
                    .ok_or_else(|| err("missing source model entity"))?
            }
            DocumentGeometryV2::DefinitionEntity { entity } => entity.as_ref(),
        };
        let src = entity
            .body()
            .ok_or_else(|| err("exchange-copy initial profile is planar closed bodies only"))?;
        let frame = src.placement.frame();
        if frame.x_axis != Vec3::unit_x()
            || frame.y_axis != Vec3::unit_y()
            || frame.normal != Vec3::unit_z()
        {
            return Err(err(
                "exchange-copy initial profile requires translation-only body placement",
            ));
        }
        let placed = frame.origin != Vec3::zero();
        let geom = if placed {
            allocate(&mut ids, &mut seq)
        } else {
            row.id.clone()
        };
        let canonical = canonical_body(src, &geom)?;
        let def = if placed {
            Some(allocate(&mut ids, &mut seq))
        } else {
            None
        };
        mapped.push(ExchangeCopyIdentity {
            original_object: row.id.clone(),
            original_entity: entity.id(),
            geometry_object: geom.clone(),
            placement_definition: def.clone(),
            original_placement: src.placement,
            original_vertices: src.vertices.iter().map(|v| v.id.clone()).collect(),
            original_edges: src.edges.iter().map(|e| e.id.clone()).collect(),
            original_coedges: src.coedges.iter().map(|c| c.id.clone()).collect(),
            original_loops: src.loops.iter().map(|l| l.id.clone()).collect(),
            original_faces: src.faces.iter().map(|f| f.id.clone()).collect(),
            original_shells: src.shells.iter().map(|s| s.id.clone()).collect(),
        });
        let replacement = KernelEntityV2::Body { body: canonical };
        if let Some(def) = def {
            added += 1;
            let name = format!("TOMO exchange placement {}", def.0);
            g.definitions.push(DocumentDefinitionV2 {
                id: def.clone(),
                name,
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 4,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![geom.clone()],
            });
            let mut leaf = row.clone();
            leaf.id = geom;
            leaf.owner = DocumentOwnerV2::Definition { id: def.clone() };
            leaf.mode = DocumentObjectModeV2::DefinitionMember;
            leaf.geometry = DocumentGeometryV2::DefinitionEntity {
                entity: replacement.into(),
            };
            let matrix = translation(frame.origin);
            g.instances.push(DocumentInstanceV2 {
                id: row.id,
                name: row.name,
                owner: row.owner,
                mode: row.mode,
                definition: def,
                layer: row.layer,
                material: row.material,
                material_source: row.material_source,
                native_transform: matrix,
                metre_transform: matrix,
            });
            g.objects.push(leaf);
        } else {
            let mut leaf = row;
            leaf.geometry = match leaf.owner {
                DocumentOwnerV2::Model => {
                    let id = replacement.id();
                    roots.push(replacement);
                    DocumentGeometryV2::SessionEntity { id }
                }
                DocumentOwnerV2::Definition { .. } => DocumentGeometryV2::DefinitionEntity {
                    entity: replacement.into(),
                },
            };
            g.objects.push(leaf);
        }
    }
    if model_seen != session.entities().map(|(id, _)| id.clone()).collect() {
        return Err(err("unmapped source model geometry"));
    }
    if g.objects.len() + g.instances.len() > MAX_DOCUMENT_OBJECT_RECORDS {
        return Err(err("exchange-copy nested native object budget exceeded"));
    }
    let mut copy =
        KernelSessionV2::new("native-standard-exchange-copy").map_err(|e| bad(&e.to_string()))?;
    copy.import_document_atomic_at(0, g, roots)
        .map_err(|e| bad(&e.to_string()))?;
    let bytes = write_native_3dm_document(&copy, version)?;
    Ok(ExchangeCopyResult {
        bytes,
        identities: mapped,
        added_placement_definitions: added,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::command::KernelCommandV2;
    fn id(x: u64) -> DocumentIdV2 {
        DocumentIdV2(format!("12345678-9abc-4def-8234-{x:012x}"))
    }
    #[test]
    fn native_exchange_copy_keeps_placed_tapered_quad_geometry_and_source() {
        let mut geo = KernelSessionV2::new("tapered-source").unwrap();
        let create = serde_json::json!({"type":"box_bounds_mm","id":"source-body","min_mm":[1250,250,0],"max_mm":[2250,1250,2000]});
        geo.execute(serde_json::from_value::<KernelCommandV2>(create).unwrap())
            .unwrap();
        let scale = serde_json::json!({"type":"transform_subobject","target":{"kind":"face","body":"source-body","face":"f1"},"transform":{"kind":"scale","factors":{"x":0.5,"y":0.5,"z":1.},"world_pivot":{"x":0.,"y":0.,"z":2.}}});
        geo.execute(serde_json::from_value::<KernelCommandV2>(scale).unwrap())
            .unwrap();
        let move_body = serde_json::json!({"type":"move","body":"source-body","world_displacement":{"x":0.125,"y":1.,"z":0.}});
        geo.execute(serde_json::from_value::<KernelCommandV2>(move_body).unwrap())
            .unwrap();
        let src = geo
            .entity(&EntityIdV2("source-body".into()))
            .unwrap()
            .clone();
        let b = src.body().unwrap();
        assert_ne!(b.placement.frame().origin, Vec3::zero());
        let l = DocumentLayerV2 {
            id: id(1),
            name: "Geometry".into(),
            parent: None,
            material: None,
            color: [8, 16, 64, 0],
            plot_color: [8, 16, 64, 0],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        };
        let g = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![l],
            materials: vec![],
            groups: vec![],
            definitions: vec![],
            instances: vec![],
            objects: vec![DocumentObjectV2 {
                id: id(2),
                name: "tapered solid".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: src.id() },
            }],
        };
        let mut source = KernelSessionV2::new("source-document").unwrap();
        source
            .import_document_atomic_at(0, g, vec![src.clone()])
            .unwrap();
        let before = source.export_checkpoint_json().unwrap();
        // Editable 3DM can now preserve the genuine rigidly placed face edit
        // as a world-space B-Rep, without fabricating a Block or tessellation.
        let bytes=write_native_3dm_document(&source,Native3dmWriteVersion::V8).unwrap();
        let mut direct=KernelSessionV2::new("direct-cold").unwrap();
        import_native_3dm_document_at(&bytes,&mut direct,0).unwrap();
        let direct_body=direct.body(&src.id()).unwrap();
        let world=super::super::authored_identity::to_world(b).unwrap();
        crate::brep::v2::validate::validate(direct_body,1e-9).unwrap();
        assert_eq!(direct.document_graph().unwrap().objects,source.document_graph().unwrap().objects);
        assert_eq!(direct_body.vertices.iter().map(|v|&v.id).collect::<Vec<_>>(),world.vertices.iter().map(|v|&v.id).collect::<Vec<_>>());
        let actual_world=super::super::authored_identity::to_world(direct_body).unwrap();
        for (a,z) in actual_world.vertices.iter().zip(&world.vertices){assert!(a.position.distance(z.position)<1e-9);}
        assert!((crate::brep::v2::measure::measure(direct_body).unwrap().volume-crate::brep::v2::measure::measure(b).unwrap().volume).abs()<1e-9);
        let out = write_native_3dm_exchange_copy(&source, Native3dmWriteVersion::V8).unwrap();
        assert_eq!(out.added_placement_definitions, 1);
        assert_eq!(out.identities.len(), 1);
        assert_eq!(source.export_checkpoint_json().unwrap(), before);
        let mut cold = KernelSessionV2::new("exchange-cold").unwrap();
        import_native_3dm_document_at(&out.bytes, &mut cold, 0).unwrap();
        let g = cold.document_graph().unwrap();
        assert_eq!(g.instances[0].id, id(2));
        assert_eq!(
            g.instances[0].metre_transform,
            translation(b.placement.frame().origin)
        );
        assert_eq!(g.definitions.len(), 1);
        assert_eq!(g.objects.len(), 1);
        let DocumentGeometryV2::DefinitionEntity { entity } = &g.objects[0].geometry else {
            panic!()
        };
        let copy = entity.body().unwrap();
        assert_eq!(
            copy.vertices.iter().map(|v| v.position).collect::<Vec<_>>(),
            b.vertices.iter().map(|v| v.position).collect::<Vec<_>>()
        );
        assert_eq!(
            copy.placement,
            RigidPlacement::try_from(Plane::xy()).unwrap()
        );
        assert_eq!(
            copy.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .count(),
            4
        );
        let mut forged = copy.clone();
        let f = forged
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap();
        let Surface3D::NurbsSurface { surface } = &mut f.surface else {
            unreachable!()
        };
        surface.control_points[0].pos.x += 0.125;
        assert!(v2::validate::validate(&forged, 1e-9).is_err());
    }
}
