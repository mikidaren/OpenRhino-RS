//! Native SketchUp workbench exchange (VFF). Bodies are real planar faces,
//! named components and native group placements, never display triangles.
//! Metadata dictionaries preserve TOMO-only identities and organization;
//! import obtains every vertex, loop and placement from the actual SKP model.
#[path = "workbench_skp_geometry.rs"]
mod geo;
use crate::{
    inspect_skp_exact_vff, SkpError, SkpExactDefinition, SkpImportOptions, METRES_PER_INCH,
};
use geo::{body_rings, err, geometry, inch, TOL};
use openskp::{
    create::{
        AttributeDict, DefinitionOptions, FaceOptions, GroupOptions, InstanceOptions,
        PolylineOptions,
    },
    create_vff::{check_integrity, create_vff, DefinitionHandle, VffBuilder, VffCreateOptions},
    model::{
        AttributeValue, Definition as RawDefinition, Instance as RawInstance, OrderedAttributeDict,
        ParsedAttrDictionaries, ParsedAttribute, SkpModel,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    measure::measure,
    session::{session_document::*, KernelSessionV2},
    Curve3D, RigidPlacement,
};

const DICT: &str = "TOMO3DWorkbench";
const IDENTITY: [[f64; 4]; 4] = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchSkpOmission {
    pub entity_id: String,
    pub reason: String,
}
#[derive(Debug)]
pub struct WorkbenchSkpExport {
    pub bytes: Vec<u8>,
    pub omitted: Vec<WorkbenchSkpOmission>,
}
#[derive(Default, Serialize, Deserialize)]
struct Meta {
    unit_system: u32,
    groups: Vec<DocumentGroupV2>,
    // VFF's material XML does not retain arbitrary per-material dictionaries
    // in all readers. Bind source identity to a real emitted material name;
    // opacity/RGB and face assignment still come exclusively from native SKP.
    #[serde(default)]
    material_ids: BTreeMap<String, (DocumentIdV2, String)>,
    // SketchUp tags have no native layer-material association. Keep that
    // source binding and tag identity against the actual emitted tag name.
    #[serde(default)]
    layer_ids: BTreeMap<String, DocumentLayerV2>,
}
fn write_err(e: impl std::fmt::Display) -> SkpError {
    SkpError::WriteFailed(e.to_string())
}
fn attr(entries: &[(&str, &str)]) -> AttributeDict {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), AttributeValue::String(v.to_string())))
        .collect()
}
fn dict(entries: &[(&str, &str)]) -> OrderedAttributeDict {
    OrderedAttributeDict {
        name: DICT.into(),
        entries: attr(entries).into_iter().collect(),
    }
}
fn get<'a>(d: &'a ParsedAttrDictionaries, k: &str) -> Option<&'a str> {
    match d.get(DICT)?.get(k)? {
        ParsedAttribute::String(s) => Some(s),
        _ => None,
    }
}
fn mode(m: DocumentObjectModeV2) -> &'static str {
    match m {
        DocumentObjectModeV2::Hidden => "hidden",
        DocumentObjectModeV2::Locked => "locked",
        _ => "normal",
    }
}
fn material_kind(m: DocumentMaterialSourceV2) -> &'static str {
    match m {
        DocumentMaterialSourceV2::Object => "object",
        DocumentMaterialSourceV2::Parent => "parent",
        _ => "layer",
    }
}
fn unit_factor(n: u32) -> Option<f64> {
    match n {
        1 => Some(1e-6),
        2 => Some(0.001),
        3 => Some(0.01),
        4 => Some(1.),
        5 => Some(1000.),
        8 => Some(0.0254),
        9 => Some(0.3048),
        _ => None,
    }
}
fn source_unit(raw: &SkpModel) -> u32 {
    match raw
        .units
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "millimeter" | "millimeters" => 2,
        "centimeter" | "centimeters" => 3,
        "meter" | "meters" => 4,
        "feet" | "foot" => 9,
        _ => 8,
    }
}
fn transform(m: [[f64; 4]; 4]) -> ([f64; 3], [f64; 9]) {
    (
        [
            m[0][3] / METRES_PER_INCH,
            m[1][3] / METRES_PER_INCH,
            m[2][3] / METRES_PER_INCH,
        ],
        [
            m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
        ],
    )
}
fn placement_matrix(p: RigidPlacement) -> [[f64; 4]; 4] {
    let f = p.frame();
    [
        [f.x_axis.x, f.y_axis.x, f.normal.x, f.origin.x],
        [f.x_axis.y, f.y_axis.y, f.normal.y, f.origin.y],
        [f.x_axis.z, f.y_axis.z, f.normal.z, f.origin.z],
        [0., 0., 0., 1.],
    ]
}
fn native_matrix(raw: &RawInstance) -> Result<[[f64; 4]; 4], SkpError> {
    if raw.matrix.is_empty() {
        return Ok(IDENTITY);
    }
    let m = &raw.matrix;
    if m.len() != 13 || m.iter().any(|v| !v.is_finite()) || m[12] == 0. {
        return Err(err("invalid native instance matrix"));
    }
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            if i == 3 {
                if j == 3 {
                    1.
                } else {
                    0.
                }
            } else if j == 3 {
                m[9 + i] * m[12]
            } else {
                m[3 * i + j] * m[12]
            }
        })
    }))
}
fn metre_matrix(raw: &RawInstance) -> Result<[[f64; 4]; 4], SkpError> {
    let mut m = native_matrix(raw)?;
    for r in &mut m[..3] {
        r[3] *= METRES_PER_INCH;
    }
    Ok(m)
}
fn rigid(m: [[f64; 4]; 4]) -> Option<RigidPlacement> {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(m[0][3], m[1][3], m[2][3]),
        x_axis: Vec3::new(m[0][0], m[1][0], m[2][0]),
        y_axis: Vec3::new(m[0][1], m[1][1], m[2][1]),
        normal: Vec3::new(m[0][2], m[1][2], m[2][2]),
    })
    .ok()
}
fn point(m: [[f64; 4]; 4], p: Vec3) -> Vec3 {
    let f = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z + m[i][3];
    Vec3::new(f(0), f(1), f(2))
}
fn place_geometry(entity: &mut KernelEntityV2, m: [[f64; 4]; 4]) -> Result<(), SkpError> {
    match entity {
        KernelEntityV2::Body { body } => {
            body.placement = rigid(m)
                .ok_or_else(|| err("native body wrapper no longer has a rigid transform"))?;
        }
        KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        } => {
            *start = point(m, *start);
            *end = point(m, *end);
        }
        _ => return Err(err("unsupported native component geometry")),
    }
    Ok(())
}

#[derive(Clone)]
struct Placed {
    handle: DefinitionHandle,
    options: InstanceOptions,
}
fn options(
    id: &str,
    name: &str,
    m: [[f64; 4]; 4],
    layer: Option<i32>,
    material: Option<i32>,
    object_mode: DocumentObjectModeV2,
    source: DocumentMaterialSourceV2,
) -> InstanceOptions {
    let (t, r) = transform(m);
    InstanceOptions {
        name: Some(name.into()),
        translation: t,
        matrix3x3: Some(r),
        layer,
        material,
        hidden: object_mode == DocumentObjectModeV2::Hidden,
        attributes: attr(&[
            ("id", id),
            ("mode", mode(object_mode)),
            ("materialSource", material_kind(source)),
        ]),
        attribute_dict_name: DICT.into(),
        ..Default::default()
    }
}
fn layer_material(
    g: Option<&DocumentGraphV2>,
    layer: Option<&DocumentIdV2>,
    material: Option<&DocumentIdV2>,
    source: DocumentMaterialSourceV2,
) -> Option<DocumentIdV2> {
    match source {
        DocumentMaterialSourceV2::Object => material.cloned(),
        DocumentMaterialSourceV2::Layer => g?
            .layers
            .iter()
            .find(|l| Some(&l.id) == layer)?
            .material
            .clone(),
        DocumentMaterialSourceV2::Parent => None,
    }
}
struct Tables {
    layers: BTreeMap<DocumentIdV2, i32>,
    materials: BTreeMap<DocumentIdV2, i32>,
    material_ids: BTreeMap<String, (DocumentIdV2, String)>,
    layer_ids: BTreeMap<String, DocumentLayerV2>,
}
fn tables(w: &mut VffBuilder, g: Option<&DocumentGraphV2>) -> Result<Tables, SkpError> {
    let (mut layers, mut materials) = (BTreeMap::new(), BTreeMap::new());
    let mut names = BTreeSet::new();
    let mut mn = BTreeSet::new();
    let mut material_ids = BTreeMap::new();
    let mut layer_ids = BTreeMap::new();
    if let Some(g) = g {
        for m in &g.materials {
            let mut name = m.name.clone();
            if name.is_empty() || !mn.insert(name.clone()) {
                name = format!("{} [{}]", m.name, m.id.0);
                mn.insert(name.clone());
            }
            let mm = w
                .add_material(
                    &name,
                    &[m.diffuse[0], m.diffuse[1], m.diffuse[2]],
                    Some((1. - m.transparency).clamp(0., 1.)),
                    &[dict(&[("id", &m.id.0), ("name", &m.name)])],
                )
                .map_err(write_err)?;
            materials.insert(m.id.clone(), mm);
            material_ids.insert(name, (m.id.clone(), m.name.clone()));
        }
        for l in &g.layers {
            let mut name = l.name.clone();
            if name.is_empty() || name == "Layer0" || !names.insert(name.clone()) {
                name = format!("{} [{}]", l.name, l.id.0);
                names.insert(name.clone());
            }
            let id = w
                .add_layer(
                    &name,
                    Some(&l.color[..3]),
                    !l.visible,
                    &[dict(&[
                        ("id", &l.id.0),
                        ("name", &l.name),
                        (
                            "parent",
                            l.parent.as_ref().map(|x| x.0.as_str()).unwrap_or(""),
                        ),
                        (
                            "material",
                            l.material.as_ref().map(|x| x.0.as_str()).unwrap_or(""),
                        ),
                        ("locked", if l.locked { "yes" } else { "no" }),
                    ])],
                )
                .map_err(write_err)?;
            layers.insert(l.id.clone(), id);
            layer_ids.insert(name, l.clone());
        }
    }
    Ok(Tables {
        layers,
        materials,
        material_ids,
        layer_ids,
    })
}
fn emit(
    w: &mut VffBuilder,
    e: &KernelEntityV2,
    object: Option<&DocumentObjectV2>,
    g: Option<&DocumentGraphV2>,
    t: &Tables,
) -> Result<Placed, SkpError> {
    let eid = e.id().0;
    let oid = object.map(|o| o.id.0.as_str()).unwrap_or(&eid);
    let name = object
        .map(|o| o.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(&eid);
    let layer = object.and_then(|o| t.layers.get(&o.layer).copied());
    let source = object
        .map(|o| o.material_source)
        .unwrap_or(DocumentMaterialSourceV2::Layer);
    let material_id = layer_material(
        g,
        object.map(|o| &o.layer),
        object.and_then(|o| o.material.as_ref()),
        source,
    );
    let material = material_id
        .as_ref()
        .and_then(|id| t.materials.get(id).copied());
    // Entire geometry is checked before opening a new VFF definition. Unsupported
    // analytic geometry is an omission, not a broken half-written component.
    let rings = match e {
        KernelEntityV2::Body { body } => Some(body_rings(body)?),
        KernelEntityV2::Curve {
            curve: Curve3D::Line { .. },
            ..
        } => None,
        _ => {
            return Err(err(
                "SKP cannot preserve this exact curve or analytic geometry",
            ))
        }
    };
    let mut b = w
        .add_component_definition(
            name,
            &DefinitionOptions {
                attributes: attr(&[("kind", "bodyWrapper"), ("entityId", &eid)]),
                attribute_dict_name: DICT.into(),
                ..Default::default()
            },
        )
        .map_err(write_err)?;
    let m = if let KernelEntityV2::Body { body } = e {
        for (face, rs) in rings.unwrap() {
            let mut rs = rs.into_iter();
            let outer = rs.next().ok_or_else(|| err("missing outer loop"))?;
            let paint = g
                .and_then(|g| {
                    g.materials.iter().find(|m| {
                        m.face_bindings
                            .iter()
                            .any(|(o, f)| o.0 == oid && f == &face)
                    })
                })
                .and_then(|m| t.materials.get(&m.id).copied());
            b.add_face(
                &outer,
                &FaceOptions {
                    holes: rs.collect(),
                    material: paint,
                    auto_triangulate: false,
                    ..Default::default()
                },
            )
            .map_err(write_err)?;
        }
        placement_matrix(body.placement)
    } else if let KernelEntityV2::Curve {
        curve: Curve3D::Line { start, end },
        ..
    } = e
    {
        b.add_polyline(&[inch(*start), inch(*end)], &PolylineOptions::default())
            .map_err(write_err)?;
        IDENTITY
    } else {
        unreachable!()
    };
    let handle = b.close().map_err(write_err)?;
    Ok(Placed {
        handle,
        options: options(
            oid,
            name,
            m,
            layer,
            material,
            object
                .map(|o| o.mode)
                .unwrap_or(DocumentObjectModeV2::Normal),
            source,
        ),
    })
}
fn instance(
    i: &DocumentInstanceV2,
    handle: DefinitionHandle,
    g: &DocumentGraphV2,
    t: &Tables,
) -> Placed {
    let mat = layer_material(
        Some(g),
        Some(&i.layer),
        i.material.as_ref(),
        i.material_source,
    )
    .and_then(|id| t.materials.get(&id).copied());
    Placed {
        handle,
        options: options(
            &i.id.0,
            &i.name,
            i.metre_transform,
            t.layers.get(&i.layer).copied(),
            mat,
            i.mode,
            i.material_source,
        ),
    }
}

/// Retain a nested/overlapping source group only when a represented root
/// remains reachable. Prune omitted or unselected members, not sibling groups.
fn retained_groups(
    groups: &[DocumentGroupV2],
    roots: &BTreeSet<DocumentIdV2>,
) -> Vec<DocumentGroupV2> {
    let mut kept = BTreeSet::new();
    loop {
        let old = kept.len();
        for g in groups {
            if g.members
                .iter()
                .any(|id| roots.contains(id) || kept.contains(id))
            {
                kept.insert(g.id.clone());
            }
        }
        if kept.len() == old {
            break;
        }
    }
    groups
        .iter()
        .filter(|g| kept.contains(&g.id))
        .map(|g| DocumentGroupV2 {
            id: g.id.clone(),
            name: g.name.clone(),
            members: g
                .members
                .iter()
                .filter(|id| roots.contains(*id) || kept.contains(*id))
                .cloned()
                .collect(),
        })
        .collect()
}
pub fn write_workbench_skp(session: &KernelSessionV2) -> Result<WorkbenchSkpExport, SkpError> {
    let g = session.document_graph();
    // VFF's unseeded writer calls wall-clock SystemTime, which traps in
    // browser WASM. Match the existing seeded exact exporter, deriving the
    // seed from the actual scoped document rather than the host session ID.
    let mut seed = 2166136261u32;
    let mut hash = |bytes: &[u8]| {
        for &byte in bytes {
            seed = (seed ^ u32::from(byte)).wrapping_mul(16777619);
        }
    };
    hash(&serde_json::to_vec(&g).map_err(write_err)?);
    for (id, entity) in session.entities() {
        hash(id.0.as_bytes());
        hash(&serde_json::to_vec(entity).map_err(write_err)?);
    }
    let mut w = create_vff(VffCreateOptions {
        guid_seed: Some(seed.max(1)),
        save_time: Some(946684800),
        definition_time: Some(946684800),
        ..Default::default()
    })
    .map_err(write_err)?;
    let t = tables(&mut w, g)?;
    let mut ready: BTreeMap<DocumentIdV2, Placed> = BTreeMap::new();
    let mut roots = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut omitted = Vec::new();
    let mut add = |e: &KernelEntityV2,
                   o: Option<&DocumentObjectV2>,
                   w: &mut VffBuilder,
                   ready: &mut BTreeMap<DocumentIdV2, Placed>,
                   roots: &mut BTreeSet<DocumentIdV2>|
     -> Result<(), SkpError> {
        let id = o
            .map(|x| x.id.clone())
            .unwrap_or_else(|| DocumentIdV2(e.id().0));
        match emit(w, e, o, g, &t) {
            Ok(p) => {
                ready.insert(id.clone(), p);
                if o.is_none_or(|o| o.owner == DocumentOwnerV2::Model) {
                    roots.insert(id);
                }
            }
            Err(SkpError::InvalidSkp(reason)) => omitted.push(WorkbenchSkpOmission {
                entity_id: e.id().0,
                reason,
            }),
            Err(e) => return Err(e),
        }
        Ok(())
    };
    if let Some(g) = g {
        for o in &g.objects {
            let e = match &o.geometry {
                DocumentGeometryV2::SessionEntity { id } => {
                    seen.insert(id.clone());
                    session
                        .entity(id)
                        .ok_or_else(|| err("missing graph entity"))?
                }
                DocumentGeometryV2::DefinitionEntity { entity } => entity.as_ref(),
            };
            add(e, Some(o), &mut w, &mut ready, &mut roots)?;
        }
    }
    for (id, e) in session.entities() {
        if !seen.contains(id) {
            add(e, None, &mut w, &mut ready, &mut roots)?;
        }
    }
    drop(add);
    if let Some(g) = g {
        let mut done: BTreeMap<DocumentIdV2, Option<DefinitionHandle>> = BTreeMap::new();
        let mut remaining: BTreeSet<_> = g.definitions.iter().map(|d| d.id.clone()).collect();
        while !remaining.is_empty() {
            let mut progress = false;
            for d in &g.definitions {
                if !remaining.contains(&d.id) {
                    continue;
                }
                let child: Vec<_> = g
                    .instances
                    .iter()
                    .filter(|i| i.owner == DocumentOwnerV2::Definition { id: d.id.clone() })
                    .collect();
                if child.iter().any(|i| !done.contains_key(&i.definition)) {
                    continue;
                }
                let mut members = Vec::new();
                for id in &d.members {
                    if let Some(p) = ready.get(id) {
                        members.push(p.clone());
                    } else if let Some(i) = child.iter().find(|i| &i.id == id) {
                        if let Some(h) = done[&i.definition].clone() {
                            members.push(instance(i, h, g, &t));
                        }
                    }
                }
                let handle = if members.is_empty() {
                    None
                } else {
                    let mut builder = w
                        .add_component_definition(
                            &d.name,
                            &DefinitionOptions {
                                attributes: attr(&[("kind", "block"), ("id", &d.id.0)]),
                                attribute_dict_name: DICT.into(),
                                ..Default::default()
                            },
                        )
                        .map_err(write_err)?;
                    for p in members {
                        builder
                            .add_instance(&p.handle, &p.options)
                            .map_err(write_err)?;
                    }
                    Some(builder.close().map_err(write_err)?)
                };
                done.insert(d.id.clone(), handle);
                remaining.remove(&d.id);
                progress = true;
            }
            if !progress {
                return Err(err("cyclic block definitions"));
            }
        }
        for i in g
            .instances
            .iter()
            .filter(|i| i.owner == DocumentOwnerV2::Model)
        {
            if let Some(h) = done.get(&i.definition).cloned().flatten() {
                ready.insert(i.id.clone(), instance(i, h, g, &t));
                roots.insert(i.id.clone());
            } else {
                omitted.push(WorkbenchSkpOmission {
                    entity_id: i.id.0.clone(),
                    reason: "SKP component contains no representable exact geometry".into(),
                });
            }
        }
    }
    if roots.is_empty() {
        return Err(write_err(format!(
            "no representable exact SketchUp roots ({} omitted): {}",
            omitted.len(),
            omitted
                .first()
                .map(|o| o.reason.as_str())
                .unwrap_or("no geometry in scope")
        )));
    }
    // The source Group metadata may overlap, while native SKP groups have one
    // parent. Write real disjoint group containers and retain the remaining
    // source membership as model metadata (no duplicated geometry).
    let all_roots = roots.clone();
    let groups = g
        .map(|g| retained_groups(&g.groups, &all_roots))
        .unwrap_or_default();
    for group in &groups {
        let members = group.members.clone();
        let actual: Vec<_> = members
            .into_iter()
            .filter(|id| roots.contains(id))
            .collect();
        if actual.len() < 2 {
            continue;
        }
        let mut builder = w
            .add_group(&GroupOptions {
                name: Some(group.name.clone()),
                attributes: attr(&[("kind", "groupWrapper"), ("id", &group.id.0)]),
                attribute_dict_name: DICT.into(),
                ..Default::default()
            })
            .map_err(write_err)?;
        for id in actual {
            let p = &ready[&id];
            builder
                .add_instance(&p.handle, &p.options)
                .map_err(write_err)?;
            roots.remove(&id);
        }
        builder.close().map_err(write_err)?;
    }
    for id in roots {
        let p = &ready[&id];
        w.add_instance(&p.handle, &p.options).map_err(write_err)?;
    }
    let meta = serde_json::to_string(&Meta {
        unit_system: g.map(|g| g.unit_system).unwrap_or(4),
        groups,
        material_ids: t.material_ids.clone(),
        layer_ids: t.layer_ids.clone(),
    })
    .map_err(write_err)?;
    w.set_model_attributes(&[dict(&[("metadata", &meta)])])
        .map_err(write_err)?;
    let bytes = w.to_bytes().map_err(write_err)?;
    if !check_integrity(&bytes).map_err(write_err)? {
        return Err(write_err("SKP native integrity check failed"));
    }
    // Independent parse and original SI kernel validation, including the
    // actual loop/instance tree; no checkpoint or display derived geometry.
    let (cold, entities) = read_workbench_skp(&bytes)?;
    let root_count = cold
        .objects
        .iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
        .count()
        + cold
            .instances
            .iter()
            .filter(|i| i.owner == DocumentOwnerV2::Model)
            .count();
    if root_count != all_roots.len() {
        return Err(write_err(format!(
            "cold SKP changed physical root count: expected {}, received {root_count}",
            all_roots.len()
        )));
    }
    let expected: BTreeMap<_, _> = session
        .entities()
        .map(|(_, e)| (e.id().0, e))
        .chain(
            g.into_iter()
                .flat_map(|g| g.objects.iter())
                .filter_map(|o| match &o.geometry {
                    DocumentGeometryV2::DefinitionEntity { entity } => {
                        Some((entity.id().0, entity.as_ref()))
                    }
                    _ => None,
                }),
        )
        .collect();
    for e in entities
        .iter()
        .chain(cold.objects.iter().filter_map(|o| match &o.geometry {
            DocumentGeometryV2::DefinitionEntity { entity } => Some(entity.as_ref()),
            _ => None,
        }))
    {
        let old = expected
            .get(&e.id().0)
            .ok_or_else(|| write_err("cold SKP lost the source entity identity"))?;
        verify_geometry(old, e)?;
    }
    Ok(WorkbenchSkpExport { bytes, omitted })
}

struct Ids {
    used: BTreeSet<DocumentIdV2>,
    next: u64,
}
impl Ids {
    fn new() -> Self {
        Self {
            used: BTreeSet::new(),
            next: 0,
        }
    }
    fn take(&mut self, desired: Option<&str>) -> DocumentIdV2 {
        if let Some(d) = desired.filter(|d| {
            d.len() == 36
                && d.bytes().enumerate().all(|(i, b)| {
                    if [8, 13, 18, 23].contains(&i) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                })
        }) {
            let id = DocumentIdV2(d.to_ascii_lowercase());
            if id.0 != "00000000-0000-0000-0000-000000000000" && self.used.insert(id.clone()) {
                return id;
            }
        }
        loop {
            self.next += 1;
            let id = DocumentIdV2(format!("534b5000-0000-4000-8000-{:012x}", self.next));
            if self.used.insert(id.clone()) {
                return id;
            }
        }
    }
}
/// Compare actual native cold geometry with the original authoritative body.
/// The geometric tolerance is in metre coordinates; loop orientation and closed
/// topology are independently validated by the cold importer.
fn verify_geometry(a: &KernelEntityV2, b: &KernelEntityV2) -> Result<(), SkpError> {
    match (a, b) {
        (KernelEntityV2::Body { body: a }, KernelEntityV2::Body { body: b }) => {
            if (
                a.vertices.len(),
                a.edges.len(),
                a.faces.len(),
                a.loops.len(),
            ) != (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.loops.len(),
            ) {
                return Err(write_err("cold SKP changed body topology cardinality"));
            }
            let vertices = |body: &tomo_nurbs::brep::v2::BrepBodyV2| {
                body.vertices
                    .iter()
                    .map(|v| body.placement.world_point(v.position).map_err(write_err))
                    .collect::<Result<Vec<_>, _>>()
            };
            let (x, y) = (vertices(a)?, vertices(b)?);
            if x.iter().any(|p| !y.iter().any(|q| p.distance(*q) <= TOL))
                || y.iter().any(|p| !x.iter().any(|q| p.distance(*q) <= TOL))
            {
                return Err(write_err("cold SKP changed an authored world vertex"));
            }
            let (x, y) = (
                measure(a).map_err(write_err)?,
                measure(b).map_err(write_err)?,
            );
            for (a, b) in [(x.area, y.area), (x.volume, y.volume)] {
                if (a - b).abs() > TOL * a.abs().max(1.) {
                    return Err(write_err("cold SKP changed authored area or volume"));
                }
            }
        }
        (
            KernelEntityV2::Curve {
                curve: Curve3D::Line { start: a, end: b },
                ..
            },
            KernelEntityV2::Curve {
                curve: Curve3D::Line { start: c, end: d },
                ..
            },
        ) => {
            if !((a.distance(*c) <= TOL && b.distance(*d) <= TOL)
                || (a.distance(*d) <= TOL && b.distance(*c) <= TOL))
            {
                return Err(write_err("cold SKP changed a straight curve endpoint"));
            }
        }
        _ => return Err(write_err("cold SKP changed source entity type")),
    }
    Ok(())
}
fn graph_layer(
    id: DocumentIdV2,
    name: String,
    color: [u8; 3],
    visible: bool,
    locked: bool,
) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id,
        name,
        parent: None,
        material: None,
        color: [color[0], color[1], color[2], 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible,
        locked,
        expanded: true,
    }
}
fn graph_material(
    id: DocumentIdV2,
    name: String,
    color: [u8; 4],
    opacity: f64,
) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        id,
        name,
        face_bindings: vec![],
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [color[0], color[1], color[2], 255 - color[3]],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.,
        shine: 0.,
        transparency: 1. - opacity,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        render_material_id: None,
        use_texture_alpha: false,
    }
}
struct Read<'a> {
    raw: &'a SkpModel,
    source: &'a crate::SkpExactImport,
    graph: DocumentGraphV2,
    entities: Vec<KernelEntityV2>,
    ids: Ids,
    entityids: BTreeSet<String>,
    layers: BTreeMap<String, DocumentIdV2>,
    materials: BTreeMap<i64, DocumentIdV2>,
    defs: BTreeMap<i64, DocumentIdV2>,
    visiting: BTreeSet<i64>,
}
impl Read<'_> {
    fn layer(&self, name: &str) -> DocumentIdV2 {
        self.layers
            .get(name)
            .or_else(|| self.layers.get("Layer0"))
            .unwrap()
            .clone()
    }
    fn eid(&mut self, source: Option<&str>, fallback: &str) -> String {
        let seed = source
            .filter(|x| !x.trim().is_empty() && x.len() <= 200)
            .unwrap_or(fallback);
        let mut name = seed.to_owned();
        let mut n = 0;
        while !self.entityids.insert(name.clone()) {
            n += 1;
            name = format!("{seed}:{n}");
        }
        name
    }
    fn mat(&self, i: &RawInstance) -> (Option<DocumentIdV2>, DocumentMaterialSourceV2) {
        let m = i
            .material_id
            .and_then(|id| self.materials.get(&id).cloned());
        let kind = match get(&i.attribute_dictionaries, "materialSource") {
            Some("layer") => DocumentMaterialSourceV2::Layer,
            Some("parent") => DocumentMaterialSourceV2::Parent,
            Some("object") => DocumentMaterialSourceV2::Object,
            _ if m.is_some() => DocumentMaterialSourceV2::Object,
            _ => DocumentMaterialSourceV2::Layer,
        };
        (
            if kind == DocumentMaterialSourceV2::Object {
                m
            } else {
                None
            },
            kind,
        )
    }
    fn add_geometry(
        &mut self,
        def: &SkpExactDefinition,
        raw_def: &RawDefinition,
        i: Option<&RawInstance>,
        owner: DocumentOwnerV2,
    ) -> Result<Option<DocumentIdV2>, SkpError> {
        let oid = self
            .ids
            .take(i.and_then(|i| get(&i.attribute_dictionaries, "id")));
        let fallback = format!("skp-object:{}", oid.0);
        let eid = self.eid(get(&raw_def.parsed_dictionaries, "entityId"), &fallback);
        let Some(mut e) = geometry(def, &eid)? else {
            return Ok(None);
        };
        if let Some(i) = i {
            place_geometry(&mut e, metre_matrix(i)?)?;
        }
        let (name, layer, material, material_source, hidden, locked) = if let Some(i) = i {
            let (m, k) = self.mat(i);
            (
                i.name.clone(),
                self.layer(&i.layer),
                m,
                k,
                i.hidden,
                get(&i.attribute_dictionaries, "mode") == Some("locked"),
            )
        } else {
            (
                raw_def.name.clone(),
                self.layer("Layer0"),
                None,
                DocumentMaterialSourceV2::Layer,
                false,
                false,
            )
        };
        let mode = if owner == DocumentOwnerV2::Model {
            if hidden {
                DocumentObjectModeV2::Hidden
            } else if locked {
                DocumentObjectModeV2::Locked
            } else {
                DocumentObjectModeV2::Normal
            }
        } else {
            DocumentObjectModeV2::DefinitionMember
        };
        if let KernelEntityV2::Body { body } = &e {
            for (&fi, f) in &raw_def.faces {
                if let Some(m) = f.material_id.and_then(|id| self.materials.get(&id)) {
                    let new = format!("skp-f{fi}");
                    if body.faces.iter().any(|f| f.id.0 == new) {
                        if let Some(row) = self.graph.materials.iter_mut().find(|r| &r.id == m) {
                            row.face_bindings.push((oid.clone(), new));
                        }
                    }
                }
            }
        }
        let geometry = if owner == DocumentOwnerV2::Model {
            self.entities.push(e);
            DocumentGeometryV2::SessionEntity {
                id: EntityIdV2(eid),
            }
        } else {
            DocumentGeometryV2::DefinitionEntity { entity: e.into() }
        };
        self.graph.objects.push(DocumentObjectV2 {
            id: oid.clone(),
            name,
            owner,
            mode,
            layer,
            material,
            material_source,
            geometry,
        });
        Ok(Some(oid))
    }
    fn definition(&mut self, key: i64) -> Result<DocumentIdV2, SkpError> {
        if let Some(id) = self.defs.get(&key) {
            return Ok(id.clone());
        }
        if !self.visiting.insert(key) {
            return Err(err("cyclic SKP definition"));
        }
        let rd = self
            .raw
            .definitions
            .get(&key)
            .ok_or_else(|| err("missing native SKP definition"))?;
        let def = self
            .source
            .definitions
            .get(&key)
            .ok_or_else(|| err("missing exact source definition"))?;
        let id = self.ids.take(get(&rd.parsed_dictionaries, "id"));
        let owner = DocumentOwnerV2::Definition { id: id.clone() };
        let mut members = Vec::new();
        if let Some(o) = self.add_geometry(def, rd, None, owner.clone())? {
            members.push(o);
        }
        for i in &rd.instances {
            members.extend(self.placement(i, owner.clone())?);
        }
        if members.is_empty() {
            return Err(err("empty native component"));
        }
        self.graph.definitions.push(DocumentDefinitionV2 {
            id: id.clone(),
            name: rd.name.clone(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: self.graph.unit_system,
            metres_per_unit: self.graph.metres_per_unit,
            custom_unit_name: String::new(),
            members,
        });
        self.defs.insert(key, id.clone());
        self.visiting.remove(&key);
        Ok(id)
    }
    fn placement(
        &mut self,
        i: &RawInstance,
        owner: DocumentOwnerV2,
    ) -> Result<Vec<DocumentIdV2>, SkpError> {
        let key = i
            .ref_idx
            .ok_or_else(|| err("unresolved native component"))?;
        let rd = self
            .raw
            .definitions
            .get(&key)
            .ok_or_else(|| err("missing native component"))?;
        let d = self
            .source
            .definitions
            .get(&key)
            .ok_or_else(|| err("missing exact source component"))?;
        let kind = get(&rd.parsed_dictionaries, "kind");
        // The native group wrapper is an organizational container, not a copied
        // loose body. Retain its actual children and source membership.
        if owner == DocumentOwnerV2::Model
            && get(&i.attribute_dictionaries, "kind") == Some("groupWrapper")
            && metre_matrix(i)? == IDENTITY
            && rd.faces.is_empty()
            && rd.edges.is_empty()
        {
            let mut members = Vec::new();
            for child in &rd.instances {
                members.extend(self.placement(child, owner.clone())?);
            }
            if !members.is_empty() {
                let gid = self.ids.take(get(&i.attribute_dictionaries, "id"));
                self.graph.groups.push(DocumentGroupV2 {
                    id: gid,
                    name: i.name.clone(),
                    members: members.clone(),
                });
            }
            return Ok(members);
        }
        if kind == Some("bodyWrapper")
            && rd.instances.is_empty()
            && rigid(metre_matrix(i)?).is_some()
        {
            return Ok(self
                .add_geometry(d, rd, Some(i), owner)?
                .into_iter()
                .collect());
        }
        let definition = self.definition(key)?;
        let id = self.ids.take(get(&i.attribute_dictionaries, "id"));
        let native = native_matrix(i)?;
        let mut metre = native;
        for r in &mut metre[..3] {
            r[3] *= METRES_PER_INCH;
        }
        // The parser gives authored inches. Native graph's source unit can be
        // restored from metadata, so build an exactly paired transform.
        let mut native = metre;
        for r in &mut native[..3] {
            r[3] /= self.graph.metres_per_unit;
        }
        let mut metre = native;
        for r in &mut metre[..3] {
            r[3] *= self.graph.metres_per_unit;
        }
        let (material, material_source) = self.mat(i);
        let mode = if owner == DocumentOwnerV2::Model {
            if i.hidden {
                DocumentObjectModeV2::Hidden
            } else if get(&i.attribute_dictionaries, "mode") == Some("locked") {
                DocumentObjectModeV2::Locked
            } else {
                DocumentObjectModeV2::Normal
            }
        } else {
            DocumentObjectModeV2::DefinitionMember
        };
        self.graph.instances.push(DocumentInstanceV2 {
            id: id.clone(),
            name: i.name.clone(),
            owner,
            mode,
            definition,
            layer: self.layer(&i.layer),
            material,
            material_source,
            native_transform: native,
            metre_transform: metre,
        });
        Ok(vec![id])
    }
}

pub fn read_workbench_skp(
    bytes: &[u8],
) -> Result<(DocumentGraphV2, Vec<KernelEntityV2>), SkpError> {
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
        return Err(err("SKP file must be 1 byte to 32 MiB"));
    }
    let source = inspect_skp_exact_vff(
        bytes,
        &SkpImportOptions {
            include_hidden_layers: true,
            ..Default::default()
        },
    )?;
    let raw =
        openskp::parse_skp(bytes, &openskp::observability::ParseOptions::default()).map_err(err)?;
    if !source.diagnostics.is_empty() {
        return Err(err(format!(
            "SKP source contains unsupported geometry or diagnostics: {:?}",
            source.diagnostics.first()
        )));
    }
    let meta = get(&raw.attribute_dictionaries, "metadata")
        .and_then(|s| serde_json::from_str::<Meta>(s).ok());
    let us = meta
        .as_ref()
        .map(|m| m.unit_system)
        .filter(|u| unit_factor(*u).is_some())
        .unwrap_or_else(|| source_unit(&raw));
    let mut r = Read {
        raw: &raw,
        source: &source,
        graph: DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: us,
            metres_per_unit: unit_factor(us).unwrap(),
            source_omissions: vec![],
            layers: vec![],
            materials: vec![],
            groups: vec![],
            definitions: vec![],
            objects: vec![],
            instances: vec![],
        },
        entities: vec![],
        ids: Ids::new(),
        entityids: BTreeSet::new(),
        layers: BTreeMap::new(),
        materials: BTreeMap::new(),
        defs: BTreeMap::new(),
        visiting: BTreeSet::new(),
    };
    for m in &raw.materials {
        let saved = meta
            .as_ref()
            .and_then(|meta| meta.material_ids.get(&m.name));
        let id = r.ids.take(
            get(&m.attribute_dictionaries, "id").or_else(|| saved.map(|(id, _)| id.0.as_str())),
        );
        if let Some(n) = m.id {
            r.materials.insert(n, id.clone());
        }
        r.graph.materials.push(graph_material(
            id,
            get(&m.attribute_dictionaries, "name")
                .or_else(|| saved.map(|(_, name)| name.as_str()))
                .unwrap_or(&m.name)
                .into(),
            m.color,
            m.transparency,
        ));
    }
    let default = r.ids.take(None);
    r.layers.insert("Layer0".into(), default.clone());
    r.layers.insert("".into(), default.clone());
    r.graph.layers.push(graph_layer(
        default,
        "Layer0".into(),
        [200, 200, 200],
        true,
        false,
    ));
    let mut extras = Vec::new();
    for l in &raw.layers {
        if l.name == "Layer0" {
            continue;
        }
        let saved = meta.as_ref().and_then(|meta| meta.layer_ids.get(&l.name));
        let id = r
            .ids
            .take(get(&l.parsed_dictionaries, "id").or_else(|| saved.map(|l| l.id.0.as_str())));
        r.layers.insert(l.name.clone(), id.clone());
        extras.push((
            id.clone(),
            get(&l.parsed_dictionaries, "parent")
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| saved.and_then(|l| l.parent.as_ref().map(|id| id.0.clone()))),
            get(&l.parsed_dictionaries, "material")
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| saved.and_then(|l| l.material.as_ref().map(|id| id.0.clone()))),
        ));
        let mut row = graph_layer(
            id,
            get(&l.parsed_dictionaries, "name")
                .or_else(|| saved.map(|l| l.name.as_str()))
                .unwrap_or(&l.name)
                .into(),
            l.color,
            !l.hidden,
            get(&l.parsed_dictionaries, "locked")
                .map(|x| x == "yes")
                .unwrap_or_else(|| saved.is_some_and(|l| l.locked)),
        );
        if let Some(saved) = saved {
            row.plot_color = saved.plot_color;
            row.plot_weight_mm = saved.plot_weight_mm;
            row.expanded = saved.expanded;
        }
        r.graph.layers.push(row);
    }
    let valid_layers: BTreeSet<_> = r.graph.layers.iter().map(|l| l.id.clone()).collect();
    let valid_materials: BTreeSet<_> = r.graph.materials.iter().map(|m| m.id.clone()).collect();
    for (id, p, m) in extras {
        let l = r.graph.layers.iter_mut().find(|x| x.id == id).unwrap();
        l.parent = p.map(DocumentIdV2).filter(|p| valid_layers.contains(p));
        l.material = m.map(DocumentIdV2).filter(|m| valid_materials.contains(m));
    }
    r.add_geometry(&source.root, raw.root(), None, DocumentOwnerV2::Model)?;
    for i in &raw.root().instances {
        r.placement(i, DocumentOwnerV2::Model)?;
    }
    if let Some(meta) = meta {
        let roots: BTreeSet<_> = r
            .graph
            .objects
            .iter()
            .filter(|o| o.owner == DocumentOwnerV2::Model)
            .map(|o| o.id.clone())
            .chain(
                r.graph
                    .instances
                    .iter()
                    .filter(|i| i.owner == DocumentOwnerV2::Model)
                    .map(|i| i.id.clone()),
            )
            .collect();
        let groups = retained_groups(&meta.groups, &roots);
        let mut ids = BTreeMap::new();
        for g in &groups {
            let actual = if r.graph.groups.iter().any(|x| x.id == g.id) {
                g.id.clone()
            } else {
                r.ids.take(Some(&g.id.0))
            };
            ids.insert(g.id.clone(), actual);
        }
        for g in groups {
            let id = ids[&g.id].clone();
            let members = g
                .members
                .iter()
                .map(|m| ids.get(m).unwrap_or(m).clone())
                .collect();
            if let Some(row) = r.graph.groups.iter_mut().find(|x| x.id == id) {
                row.members = members;
            } else {
                r.graph.groups.push(DocumentGroupV2 {
                    id,
                    name: g.name,
                    members,
                });
            }
        }
    }
    let mut verifier = KernelSessionV2::new("skp-verify").map_err(err)?;
    verifier
        .execute_at(
            0,
            KernelCommandV2::ImportExchangeDocument {
                graph: r.graph.clone(),
                entities: r.entities.clone(),
            },
        )
        .map_err(err)?;
    Ok((r.graph, r.entities))
}
